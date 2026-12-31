//! Dynamic floating-coupon extraction and rate-model compilation for `ReplayTemplate`.

use super::super::build::*;
use super::super::state::*;
use finstack_quant_cashflows::builder::{
    BuildPeriodsParams, CompiledFloatingCoupon, TermObservation, build_periods,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

use super::TemplateInputs;

impl ReplayTemplate {
    /// Select rows to replace, retaining the contractual schedule as sole period authority.
    pub(super) fn build_floating(
        inputs: &TemplateInputs<'_>,
        include_as_of_option_cash: bool,
    ) -> Result<(Vec<FloatingCoupon>, BTreeSet<usize>)> {
        let TemplateInputs {
            tree,
            bond,
            as_of,
            times,
            schedule,
            discount,
            final_redemption_date,
            ..
        } = *inputs;
        let Some(spec) = bond.cashflow_spec.floating_coupon_spec() else {
            return Ok((Vec::new(), BTreeSet::new()));
        };
        let periods = build_periods(BuildPeriodsParams::from_schedule(
            &spec.schedule,
            bond.issue_date,
            bond.maturity,
            None,
            None,
            Some(true),
        ))?;
        let mut parents = periods
            .into_iter()
            .map(|period| {
                (
                    (period.get_accrual_start(), period.get_accrual_end()),
                    period,
                )
            })
            .collect::<BTreeMap<_, _>>();
        let ex_coupon = bond.ex_terms();
        let currency = bond.notional.currency();
        let mut floating = Vec::new();
        // Composite cash and PIK rows need the original parent's identity. Match
        // each row once in ledger order, preserving coincident settlements.
        let mut indices = BTreeSet::new();
        for (ordinal, (flow, parent)) in schedule
            .get_flows()
            .iter()
            .zip(schedule.get_coupon_parent_indices()?)
            .enumerate()
        {
            if parent.is_none() {
                continue;
            }
            let active = match flow.get_kind() {
                CFKind::Pik => flow.get_balance_date().is_some_and(|date| date >= as_of),
                CFKind::Floating => {
                    let detached = ex_coupon
                        .map(|rule| rule.is_detached(flow.get_date(), as_of))
                        .transpose()?
                        .unwrap_or(false);
                    !detached
                        && (flow.get_date() > as_of
                            || (flow.get_date() == as_of && include_as_of_option_cash))
                }
                _ => {
                    return Err(Error::Validation(
                        "unexpected row in a floating bond's coupon ledger".into(),
                    ));
                }
            };
            if active {
                indices.insert(ordinal);
            }
        }
        for calculation in &schedule.get_meta().coupon_calculations {
            let start = calculation.accrual.get_start();
            let end = calculation.accrual.get_end();
            let period = parents
                .remove(&(start, end))
                .ok_or_else(|| Error::Validation("unmatched floating coupon calculation".into()))?;
            let payment = period.get_payment_date();
            if calculation.payment_date != payment
                || calculation.coupon_type != spec.coupon_type
                || calculation.floating.is_none()
            {
                return Err(Error::Validation(
                    "floating parent payment or coupon terms disagree with schedule".into(),
                ));
            }
            let detached = ex_coupon
                .map(|rule| rule.is_detached(payment, as_of))
                .transpose()?
                .unwrap_or(false);
            let pays_cash = !spec.coupon_type.get_cash_fraction().is_zero()
                && !detached
                && (payment > as_of || (payment == as_of && include_as_of_option_cash));
            let capitalizes = !spec.coupon_type.get_pik_fraction().is_zero() && end >= as_of;
            if !pays_cash && !capitalizes {
                continue;
            }
            if calculation.contributions.len() != 1 {
                let mode = if spec.rate_spec.compounding.is_overnight() {
                    "overnight"
                } else {
                    "term"
                };
                return Err(Error::Validation(format!(
                    "segmented {mode} coupon is unsupported by constant-principal bond replay"
                )));
            }
            if calculation.deferral.is_some() {
                return Err(Error::Validation(
                    "bond replay does not support deferred cash interest".into(),
                ));
            }
            if pays_cash && payment <= start {
                return Err(Error::Validation(
                    "bond replay cannot pay before post-capture principal is available".into(),
                ));
            }
            let compiled = CompiledFloatingCoupon::compile(
                period,
                spec.rate_spec.clone(),
                spec.coupon_type,
                currency,
                calculation.fixing_convention,
            )?;
            let accrual_start_step = exact_grid_step(times, as_of, start)?;
            let payment_step =
                exact_grid_step(times, as_of, if pays_cash { payment } else { end })?;
            let effective_end_step = exact_grid_step(times, as_of, end)?;
            let (rate_model, reset_step, initial_term_rate) =
                if let Some(blocks) = compiled.get_overnight_schedule() {
                    let frozen = schedule
                        .get_meta()
                        .overnight_coupons
                        .iter()
                        .find(|o| {
                            o.accrual.get_start() == start
                                && o.accrual.get_end() == end
                                && o.payment_date == payment
                                && o.currency == currency
                        })
                        .ok_or_else(|| {
                            Error::Validation(
                                "missing frozen overnight observations for bond replay".into(),
                            )
                        })?;
                    let overnight = build_overnight_coupon(
                        tree,
                        &frozen.observations,
                        discount.as_ref(),
                        as_of,
                        times,
                        blocks,
                        spec,
                    )?;
                    Self::validate_overnight_release(bond, spec, &overnight, payment, pays_cash)?;
                    (
                        FloatingRateModel::Overnight(overnight),
                        accrual_start_step,
                        None,
                    )
                } else {
                    let observation = calculation.term.clone().ok_or_else(|| {
                        Error::Validation("missing term observation on floating parent".into())
                    })?;
                    compiled.validate_observation(&observation)?;
                    if observation.as_of != as_of {
                        return Err(Error::Validation(
                            "term observation snapshot differs from replay origin".into(),
                        ));
                    }
                    let reset_step = exact_grid_step(times, as_of, observation.fixing_date)?;
                    let (source, initial) = if observation.fixing_date <= as_of {
                        (
                            ObservedRateSource::Fixed(observation.raw_rate),
                            Some(observation),
                        )
                    } else {
                        (
                            Self::compile_term_rate_source(inputs, &observation, reset_step)?,
                            None,
                        )
                    };
                    (FloatingRateModel::Term(source), reset_step, initial)
                };
            let initial_notional = (start < as_of)
                .then(|| {
                    scheduled_outstanding_after(
                        bond,
                        schedule.get_flows(),
                        start,
                        final_redemption_date,
                    )
                })
                .transpose()?;
            floating.push(FloatingCoupon {
                reset_step,
                accrual_start_step,
                payment_step,
                effective_end_step,
                pays_cash,
                capitalizes,
                compiled,
                rate_model,
                initial_notional,
                initial_term_rate,
            });
        }
        if !parents.is_empty() {
            return Err(Error::Validation(
                "missing builder parent for bond replay".into(),
            ));
        }
        Ok((floating, indices))
    }

    fn compile_term_rate_source(
        inputs: &TemplateInputs<'_>,
        observation: &TermObservation,
        reset_step: usize,
    ) -> Result<ObservedRateSource> {
        let TemplateInputs {
            tree,
            bond,
            as_of,
            times,
            ..
        } = *inputs;
        let TermObservation {
            start: effective,
            end: maturity,
            fixing_date: reset,
            alpha: index_accrual,
            raw_rate: base_index_rate,
            ..
        } = *observation;
        let effective_step = exact_grid_step(times, as_of, effective)?;
        let maturity_step = exact_grid_step(times, as_of, maturity)?;
        if effective_step < reset_step || maturity_step <= effective_step {
            return Err(Error::Validation(format!(
                "Bond '{}' term-index dates {effective} to {maturity} must form a positive model interval after the fixing on {reset}",
                bond.id.as_str()
            )));
        }
        let rates = tree.term_index_rates(
            reset_step,
            effective_step,
            maturity_step,
            index_accrual,
            base_index_rate,
        )?;
        Ok(ObservedRateSource::Conditional(ConditionalRate {
            observation_step: reset_step,
            accrual: index_accrual,
            base_index_rate,
            rates,
        }))
    }

    fn validate_overnight_release(
        bond: &crate::bond::Bond,
        spec: &finstack_quant_cashflows::builder::FloatingCouponSpec,
        overnight: &OvernightCoupon,
        payment: Date,
        has_cash: bool,
    ) -> Result<()> {
        for (&value_date, source) in &overnight.sources {
            if matches!(source, ObservedRateSource::Conditional(_))
                || overnight.projected.contains(&value_date)
            {
                let release = finstack_quant_cashflows::builder::rate_publication_date(
                    spec.rate_spec.index_id.as_str(),
                    value_date,
                )?;
                if has_cash && release > payment {
                    return Err(Error::Validation(format!(
                        "Bond '{}' overnight coupon paid {payment} requires an observation after payment (release on {release}); adjust the observation convention or payment lag",
                        bond.id.as_str()
                    )));
                }
            }
        }
        Ok(())
    }
}
