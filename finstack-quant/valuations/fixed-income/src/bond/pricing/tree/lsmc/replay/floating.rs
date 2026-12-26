//! Dynamic floating-coupon extraction and rate-model compilation for `ReplayTemplate`.

use super::super::build::*;
use super::super::state::*;
use finstack_quant_cashflows::builder::{
    CompiledFloatingCoupon, FloatingCouponEconomics, FloatingCouponPeriod, FloatingRateObservation,
    observed_index_fixing,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::calendar_by_id_strict;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

use super::TemplateInputs;

type FloatingGroups = (BTreeMap<(Date, Date), FloatingBuild>, BTreeSet<usize>);

impl ReplayTemplate {
    /// Floating coupons re-fixed on the sampled rate path, and the schedule
    /// indices they replace.
    pub(super) fn build_floating(
        inputs: &TemplateInputs<'_>,
        include_as_of_option_cash: bool,
    ) -> Result<(Vec<FloatingCoupon>, BTreeSet<usize>)> {
        let TemplateInputs {
            tree,
            bond,
            market,
            as_of,
            times,
            schedule,
            discount,
            final_redemption_date,
        } = *inputs;
        let floating_spec = bond.cashflow_spec.floating_coupon_spec();
        let (dynamic_groups, dynamic_flow_indices) =
            Self::group_floating_flows(inputs, floating_spec, include_as_of_option_cash)?;

        let (cash_fraction, pik_fraction) = floating_spec
            .map(|spec| coupon_fractions(spec.coupon_type))
            .transpose()?
            .unwrap_or((0.0, 0.0));
        let params = floating_spec
            .map(|spec| {
                finstack_quant_cashflows::builder::FloatingRateParams::try_from(&spec.rate_spec)
            })
            .transpose()?
            .unwrap_or_default();
        params.validate()?;

        let mut floating = Vec::with_capacity(dynamic_groups.len());
        for group in dynamic_groups.into_values() {
            let reset = required_date(group.reset, "reset")?;
            let start = required_date(group.start, "accrual start")?;
            let end = required_date(group.end, "accrual end")?;
            let payment = required_date(group.payment, "payment")?;
            let day_count = group.day_count.ok_or_else(|| {
                Error::Validation("floating coupon is missing day-count metadata".to_string())
            })?;
            if !group.accrual.is_finite() || group.accrual <= 0.0 {
                return Err(Error::Validation(format!(
                    "Bond '{}' floating coupon {} to {} has invalid accrual factor {}",
                    bond.id.as_str(),
                    start,
                    end,
                    group.accrual
                )));
            }
            let reset_step = exact_grid_step(times, as_of, reset)?;
            let accrual_start_step = exact_grid_step(times, as_of, start)?;
            let payment_step = exact_grid_step(times, as_of, payment)?;
            if accrual_start_step >= payment_step {
                return Err(Error::Validation(format!(
                    "Bond '{}' floating coupon accruing {} to {} (paid {}) maps accrual start and payment to step {}; use a daily rates-credit grid through the adjusted payment date",
                    bond.id.as_str(),
                    start,
                    end,
                    payment,
                    accrual_start_step
                )));
            }
            let spec = floating_spec.ok_or_else(|| {
                Error::Internal(
                    "bond hazard LSMC dynamic floating coupon has no specification".into(),
                )
            })?;
            let base_index_rate = group.base_index_rate.ok_or_else(|| {
                Error::Validation(format!(
                    "Bond '{}' floating coupon {} to {} is missing projected_index_rate metadata required by hazard LSMC",
                    bond.id.as_str(), start, end
                ))
            })?;
            let (rate_model, observation) = if spec
                .rate_spec
                .compounding
                .is_some_and(|method| method.is_overnight())
            {
                let (overnight_model, overnight_observation) = build_overnight_coupon(
                    tree,
                    market,
                    discount.as_ref(),
                    as_of,
                    times,
                    (start, end),
                    spec,
                )?;
                (
                    FloatingRateModel::Overnight(overnight_model),
                    overnight_observation,
                )
            } else {
                let source = Self::compile_term_rate_source(
                    inputs,
                    spec,
                    (reset, start, end, group.accrual),
                    reset_step,
                    base_index_rate,
                )?;
                (
                    FloatingRateModel::Term(source),
                    FloatingRateObservation::Term { reset_date: reset },
                )
            };
            let compiled = CompiledFloatingCoupon::compile(
                FloatingCouponPeriod {
                    accrual_start: start,
                    accrual_end: end,
                    payment_date: payment,
                    day_count,
                    day_count_context: group.day_count_context.ok_or_else(|| {
                        Error::Internal("floating coupon is missing day-count context".into())
                    })?,
                    accrual_factor: group.accrual,
                },
                FloatingCouponEconomics {
                    cash_fraction,
                    pik_fraction,
                    rate_params: params.clone(),
                },
                observation,
                group.nominal_dates,
            )?;
            if let FloatingRateModel::Overnight(overnight) = &rate_model {
                Self::validate_overnight_release(bond, spec, overnight, payment, group.has_cash)?;
            }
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
            let initial_term_rate = match &rate_model {
                FloatingRateModel::Term(ObservedRateSource::Fixed(rate)) if reset <= as_of => {
                    Some(*rate)
                }
                _ => None,
            };
            floating.push(FloatingCoupon {
                reset_step,
                accrual_start_step,
                payment_step,
                effective_end_step: if end < as_of {
                    0
                } else {
                    exact_grid_step(times, as_of, end)?
                },
                pays_cash: group.has_cash && cash_fraction > 0.0,
                capitalizes: group.has_pik && pik_fraction > 0.0,
                compiled,
                rate_model,
                initial_notional,
                initial_term_rate,
            });
        }

        Ok((floating, dynamic_flow_indices))
    }

    fn group_floating_flows(
        inputs: &TemplateInputs<'_>,
        floating_spec: Option<&finstack_quant_cashflows::builder::FloatingCouponSpec>,
        include_as_of_option_cash: bool,
    ) -> Result<FloatingGroups> {
        let TemplateInputs {
            tree,
            bond,
            market,
            as_of,
            times,
            schedule,
            discount,
            ..
        } = *inputs;
        // One group per accrual interval: a split coupon's cash row and its
        // PIK row share the interval, and the PIK row is dated at its
        // capitalization rather than the cash payment.
        let mut dynamic_groups = BTreeMap::<(Date, Date), FloatingBuild>::new();
        let mut dynamic_flow_indices = BTreeSet::new();
        if let Some(spec) = floating_spec {
            for (flow_index, flow) in schedule.get_flows().iter().enumerate() {
                if !matches!(flow.get_kind(), CFKind::Floating | CFKind::Pik) {
                    continue;
                }
                let Some(accrual) = &flow.get_accrual() else {
                    continue;
                };
                let dynamic = flow.get_date() > as_of
                    || (flow.get_date() == as_of && include_as_of_option_cash);
                if !dynamic {
                    if flow.get_kind() == CFKind::Pik
                        && flow
                            .get_balance_date()
                            .is_some_and(|balance| balance >= as_of)
                        && spec
                            .rate_spec
                            .compounding
                            .is_some_and(|method| method.is_overnight())
                    {
                        // Excluding settled cash at or before the origin does
                        // not make future PIK fixing risk deterministic. Retain
                        // static PIK only for observed or carry-determined rates.
                        let (overnight, _) = build_overnight_coupon(
                            tree,
                            market,
                            discount.as_ref(),
                            as_of,
                            times,
                            (accrual.get_start(), accrual.get_end()),
                            spec,
                        )?;
                        if overnight
                            .sources
                            .values()
                            .any(|source| matches!(source, ObservedRateSource::Conditional(_)))
                        {
                            return Err(Error::Validation(format!(
                                "Bond '{}' overnight PIK capitalizing on {} still requires unobserved fixings",
                                bond.id.as_str(),
                                flow.get_date(),
                            )));
                        }
                    }
                    continue;
                }
                if accrual.get_projected_index_rate().is_none() {
                    continue;
                }
                let reset = match flow.get_reset_date() {
                    Some(reset) => reset,
                    None => contractual_reset_date(accrual.get_start(), spec)?,
                };
                let key = (accrual.get_start(), accrual.get_end());
                let entry = dynamic_groups.entry(key).or_default();
                entry.reset = Some(reset);
                entry.start = Some(accrual.get_start());
                entry.end = Some(accrual.get_end());
                // The cash row's date is the coupon payment; a PIK-only coupon
                // has no cash settlement and pays nothing before capitalizing.
                if flow.get_kind() != CFKind::Pik || entry.payment.is_none() {
                    entry.payment = Some(flow.get_date());
                }
                // Only the shares still ahead of the origin replay: a cash
                // share settled before it is not paid again at capitalization,
                // and a capitalized PIK share is not added again.
                if flow.get_kind() == CFKind::Pik {
                    entry.has_pik = true;
                } else {
                    entry.has_cash = true;
                }
                entry.day_count = Some(accrual.get_day_count());
                entry.nominal_dates = accrual.get_nominal_dates().to_vec();
                entry.day_count_context = Some(DayCountContext {
                    calendar: Some(calendar_by_id_strict(
                        accrual
                            .get_context()
                            .get_calendar_id()
                            .unwrap_or(&spec.schedule.calendar_id),
                    )?),
                    frequency: accrual
                        .get_context()
                        .get_frequency()
                        .or(Some(spec.schedule.frequency)),
                    bus_basis: None,
                    coupon_period: accrual.get_context().get_coupon_period(),
                    end_is_termination_date: accrual.get_context().get_end_is_termination_date(),
                });
                entry.accrual = flow.get_accrual_factor();
                entry.base_index_rate = accrual.get_projected_index_rate();
                dynamic_flow_indices.insert(flow_index);
            }
        }

        if floating_spec.is_some_and(|spec| {
            spec.rate_spec
                .compounding
                .is_some_and(|method| method.is_overnight())
        }) {
            let mut periods_by_payment = BTreeMap::<Date, usize>::new();
            for payment in dynamic_groups.values().filter_map(|group| group.payment) {
                *periods_by_payment.entry(payment).or_default() += 1;
            }
            if let Some((&payment, _)) = periods_by_payment.iter().find(|(_, count)| **count > 1) {
                return Err(Error::Validation(format!(
                    "Bond '{}' segmented overnight coupon paid {} cannot be replayed without its original full-period observation and constraint scope",
                    bond.id.as_str(),
                    payment,
                )));
            }
        }

        Ok((dynamic_groups, dynamic_flow_indices))
    }

    fn compile_term_rate_source(
        inputs: &TemplateInputs<'_>,
        spec: &finstack_quant_cashflows::builder::FloatingCouponSpec,
        (reset, start, end, accrual): (Date, Date, Date, f64),
        reset_step: usize,
        base_index_rate: f64,
    ) -> Result<ObservedRateSource> {
        let TemplateInputs {
            tree,
            bond,
            market,
            as_of,
            times,
            discount,
            ..
        } = *inputs;
        let fixing_id = fixing_series_id(spec.rate_spec.index_id.as_str());
        let fixings = market.get_series(&fixing_id).ok();
        if let Some(fixing) = observed_index_fixing(
            reset,
            fixings,
            spec.rate_spec.index_id.as_str(),
            as_of,
            market.get_fixing_published(spec.rate_spec.index_id.as_str(), as_of),
        )? {
            return Ok(ObservedRateSource::Fixed(fixing));
        }
        let calendar = calendar_by_id_strict(spec.rate_spec.get_fixing_calendar_id()?)?;
        let (effective, maturity, index_accrual) =
            finstack_quant_cashflows::builder::term_index_interval(
                spec.rate_spec.index_id.as_str(),
                spec.rate_spec.index_tenor,
                spec.rate_spec.index_day_count,
                reset,
                (start, end, accrual),
                calendar,
            )?;
        let effective_step = exact_grid_step(times, as_of, effective)?;
        let maturity_step = exact_grid_step(times, as_of, maturity)?;
        if effective_step < reset_step || maturity_step <= effective_step {
            return Err(Error::Validation(format!(
                "Bond '{}' term-index dates {effective} to {maturity} must form a positive model interval after the fixing on {reset}",
                bond.id.as_str()
            )));
        }
        let mut conditional = tree.conditional_discount_factors(reset_step, maturity_step)?;
        if effective_step > reset_step {
            let start_dfs = tree.conditional_discount_factors(reset_step, effective_step)?;
            for (ratio, start_df) in conditional.iter_mut().zip(start_dfs) {
                *ratio /= start_df;
            }
        }
        let base_df = discount.df_between_dates(effective, maturity)?;
        Ok(ObservedRateSource::Conditional(ConditionalRate {
            observation_step: reset_step,
            accrual: index_accrual,
            base_index_rate,
            base_discount_forward: (1.0 / base_df - 1.0) / index_accrual,
            conditional_discount_factors: conditional,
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
            if matches!(source, ObservedRateSource::Conditional(_)) {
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
