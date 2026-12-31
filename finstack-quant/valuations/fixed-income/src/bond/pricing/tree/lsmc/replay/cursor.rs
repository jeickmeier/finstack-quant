//! Live path cursor stepping and checkpointing for bond hazard LSMC.

use super::super::state::*;
use crate::bond::Bond;
use finstack_quant_cashflows::builder::{FloatingCouponReplayState, OvernightRateSource};
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditPathState;
use smallvec::SmallVec;

impl OvernightCoupon {
    fn quote(
        &self,
        date: Date,
        path: &[RatesCreditPathState],
    ) -> Result<(f64, OvernightRateSource)> {
        let source = self.sources.get(&date).ok_or_else(|| {
            Error::Internal(format!(
                "bond hazard LSMC has no overnight source for {date}"
            ))
        })?;
        let role = match source {
            ObservedRateSource::Conditional(_) => OvernightRateSource::Scenario,
            ObservedRateSource::Fixed(_) if self.projected.contains(&date) => {
                OvernightRateSource::Projected
            }
            ObservedRateSource::Fixed(_) => OvernightRateSource::Observed,
        };
        Ok((source.rate(path)?, role))
    }
}

impl FloatingCoupon {
    /// Resolve full settlement on a copy, preserving the live accrual endpoint.
    pub(in super::super) fn settlement(
        &self,
        state: &FloatingCouponReplayState,
        path: &[RatesCreditPathState],
    ) -> Result<finstack_quant_cashflows::builder::FloatingCouponSettlement> {
        let mut settlement_state = state.clone();
        if let FloatingRateModel::Overnight(overnight) = &self.rate_model {
            self.compiled.advance_overnight(
                &mut settlement_state,
                self.compiled.get_period().get_accrual_end(),
                |slice| overnight.quote(slice.observation_date, path),
            )?;
        }
        self.compiled.get_settlement(&settlement_state)
    }
}

impl ReplayCursor {
    pub(in super::super) fn new(template: &ReplayTemplate) -> Result<Self> {
        let mut floating = Vec::with_capacity(template.floating.len());
        for coupon in &template.floating {
            let mut state = coupon.compiled.new_state();
            if let Some(rate) = coupon.initial_term_rate.clone() {
                coupon.compiled.observe_term(&mut state, rate)?;
            }
            if let Some(notional) = coupon.initial_notional {
                coupon.compiled.capture_notional(&mut state, notional)?;
            }
            floating.push(state);
        }
        Ok(Self {
            floating_cash: None,
            outstanding: template.initial_outstanding,
            cumulative_distribution_cash: template.historical_distribution_cash,
            cumulative_distribution_target_pv: template.historical_distribution_target_pv,
            floating,
        })
    }

    pub(in super::super) fn from_checkpoint(
        template: &ReplayTemplate,
        checkpoint: &ProductCheckpoint,
    ) -> Result<Self> {
        let mut floating: Vec<_> = template
            .floating
            .iter()
            .map(|c| c.compiled.new_state())
            .collect();
        for live in &checkpoint.live_floating {
            let slot = floating.get_mut(live.coupon_id).ok_or_else(|| {
                Error::Internal(
                    "bond hazard LSMC checkpoint has an invalid floating coupon id".into(),
                )
            })?;
            template.floating[live.coupon_id]
                .compiled
                .validate_state(&live.state)?;
            *slot = live.state.clone();
        }
        Ok(Self {
            floating_cash: None,
            outstanding: checkpoint.outstanding,
            cumulative_distribution_cash: checkpoint.cumulative_distribution_cash,
            cumulative_distribution_target_pv: checkpoint.cumulative_distribution_target_pv,
            floating,
        })
    }

    pub(in super::super) fn checkpoint(&self) -> ProductCheckpoint {
        let live_floating = self
            .floating
            .iter()
            .enumerate()
            .filter(|(_, state)| {
                state.get_notional().is_some()
                    || state.get_term_observation().is_some()
                    || state.get_overnight_source().is_some()
            })
            .map(|(coupon_id, state)| LiveFloatingCheckpoint {
                coupon_id,
                state: state.clone(),
            })
            .collect::<SmallVec<_>>();
        ProductCheckpoint {
            outstanding: self.outstanding,
            cumulative_distribution_cash: self.cumulative_distribution_cash,
            cumulative_distribution_target_pv: self.cumulative_distribution_target_pv,
            live_floating,
        }
    }

    pub(in super::super) fn advance_overnight(
        &mut self,
        template: &ReplayTemplate,
        path: &[RatesCreditPathState],
        coupon_id: usize,
        end: Date,
    ) -> Result<()> {
        let coupon = template.floating.get(coupon_id).ok_or_else(|| {
            Error::Internal(
                "bond hazard LSMC overnight coupon id is outside the replay template".into(),
            )
        })?;
        let FloatingRateModel::Overnight(overnight) = &coupon.rate_model else {
            return Ok(());
        };
        let state = self.floating.get_mut(coupon_id).ok_or_else(|| {
            Error::Internal(
                "bond hazard LSMC overnight coupon state is outside the replay cursor".into(),
            )
        })?;
        coupon.compiled.advance_overnight(state, end, |slice| {
            overnight.quote(slice.observation_date, path)
        })?;
        Ok(())
    }

    /// Settle the locked full coupon without changing its cash or balance dates.
    fn floating_settlement(
        &self,
        template: &ReplayTemplate,
        path: &[RatesCreditPathState],
        coupon_id: usize,
    ) -> Result<finstack_quant_cashflows::builder::FloatingCouponSettlement> {
        let coupon = &template.floating[coupon_id];
        // Early payment requires every remaining fixing to be known, which
        // template construction checks before replay starts.
        coupon.settlement(&self.floating[coupon_id], path)
    }

    pub(in super::super) fn advance_step(
        &mut self,
        template: &ReplayTemplate,
        bond: &Bond,
        path: &[RatesCreditPathState],
        step: usize,
    ) -> Result<StepReplay> {
        if let Some(date) = template.step_dates.get(step).copied().flatten() {
            for coupon_id in 0..template.floating.len() {
                let coupon = &template.floating[coupon_id];
                if self.floating[coupon_id].get_notional().is_some()
                    && matches!(coupon.rate_model, FloatingRateModel::Overnight(_))
                {
                    self.advance_overnight(
                        template,
                        path,
                        coupon_id,
                        date.min(coupon.compiled.get_period().get_accrual_end()),
                    )?;
                }
            }
        }

        let mut current_cash = 0.0;
        let mut reference_cash = 0.0;
        for event in &template.static_cash[step] {
            current_cash += event.amount_at_step;
            reference_cash += event.amount_at_step;
        }
        for distribution in &template.static_distributions[step] {
            self.cumulative_distribution_cash += distribution.amount;
            if let Some(floor) = template.return_floor {
                self.cumulative_distribution_target_pv +=
                    floor.target_pv(distribution.date, distribution.amount)?;
            }
        }
        for &coupon_id in &template.floating_payment_ids[step] {
            let settlement = self.floating_settlement(template, path, coupon_id)?;
            let coupon = &template.floating[coupon_id];
            let cash_coupon = settlement.cash_amount.amount();
            if let Some(payments) = self.floating_cash.as_mut() {
                payments.push(cash_coupon);
            }
            current_cash += cash_coupon;
            reference_cash += cash_coupon;
            self.cumulative_distribution_cash += cash_coupon.max(0.0);
            if let Some(floor) = template.return_floor {
                self.cumulative_distribution_target_pv += floor.target_pv(
                    coupon.compiled.get_period().get_payment_date(),
                    cash_coupon.max(0.0),
                )?;
            }
        }
        let mut pik_to_add = SmallVec::<[_; 2]>::new();
        for &coupon_id in &template.floating_balance_ids[step] {
            pik_to_add.push(
                self.floating_settlement(template, path, coupon_id)?
                    .pik_delta,
            );
        }
        self.outstanding = self.outstanding.checked_sum_exact(pik_to_add)?;
        self.outstanding = self.outstanding.checked_sum_exact(
            template.balance_events[step]
                .iter()
                .map(|event| event.delta),
        )?;
        for &coupon_id in template.floating_payment_ids[step]
            .iter()
            .chain(&template.floating_balance_ids[step])
        {
            let coupon = &template.floating[coupon_id];
            let final_step = if coupon.capitalizes {
                coupon.payment_step.max(coupon.effective_end_step)
            } else {
                coupon.payment_step
            };
            if step == final_step {
                self.floating[coupon_id] = coupon.compiled.new_state();
            }
        }
        if self.outstanding.amount_decimal() < rust_decimal::Decimal::ZERO {
            return Err(Error::Validation(format!(
                "Bond '{}' hazard LSMC replay produced invalid outstanding principal {} at step {step}",
                bond.id.as_str(),
                self.outstanding
            )));
        }
        for &coupon_id in &template.floating_reset_ids[step] {
            let coupon = &template.floating[coupon_id];
            let state = &mut self.floating[coupon_id];
            match &coupon.rate_model {
                FloatingRateModel::Term(source) => {
                    let index_rate = source.rate(path)?;
                    let obs = coupon.compiled.get_model_observation(
                        template.step_dates[step].ok_or_else(|| {
                            Error::Validation("term reset needs an exact day".into())
                        })?,
                        index_rate,
                    )?;
                    coupon.compiled.observe_term(state, obs)?;
                }
                FloatingRateModel::Overnight(_) => {
                    return Err(Error::Internal(
                        "bond hazard LSMC overnight coupon has a term reset event".into(),
                    ));
                }
            }
        }
        for &coupon_id in &template.floating_accrual_start_ids[step] {
            let coupon = &template.floating[coupon_id];
            coupon
                .compiled
                .capture_notional(&mut self.floating[coupon_id], self.outstanding)?;
        }
        if let Some(date) = template.step_dates.get(step).copied().flatten() {
            for &coupon_id in &template.floating_accrual_start_ids[step] {
                let coupon = &template.floating[coupon_id];
                if matches!(coupon.rate_model, FloatingRateModel::Overnight(_)) {
                    self.advance_overnight(
                        template,
                        path,
                        coupon_id,
                        date.min(coupon.compiled.get_period().get_accrual_end()),
                    )?;
                }
            }
        }
        Ok(StepReplay {
            current_cash,
            reference_cash,
            outstanding: self.outstanding.amount(),
            cumulative_distribution_cash: self.cumulative_distribution_cash,
            cumulative_distribution_target_pv: self.cumulative_distribution_target_pv,
        })
    }
}
