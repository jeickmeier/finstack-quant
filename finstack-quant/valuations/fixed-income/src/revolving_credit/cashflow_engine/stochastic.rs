//! Three-factor stochastic path cashflow schedule builder for [`CashflowEngine`].

use super::super::types::OveradvancePolicy;
use super::fees::{FeeAccrual, FeeBalances};
use super::{CashflowEngine, ThreeFactorPathData};
use finstack_quant_cashflows::builder::{CashFlowSchedule, RateSpec};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hw1f::Hw1fTermForward;
use rust_decimal::Decimal;

impl<'a> CashflowEngine<'a> {
    /// Build cashflow schedule from 3-factor path trajectory.
    ///
    /// Uses held funded dollar balances across each dated observation
    /// sub-interval and applies eligible simulated balance updates at the
    /// right endpoint (Record 10 §8, Record 11 §2). Overnight coupons consume
    /// the same original-parent cumulative growth law as the deterministic
    /// engine (Record 10 §5). Stochastic Hull-White term-index fixings use the
    /// conditional discount-bond ratio with deterministic multiplicative index
    /// basis (Record 11 §4).
    pub(super) fn build_path_schedule(
        &self,
        path: &ThreeFactorPathData,
    ) -> Result<CashFlowSchedule> {
        let observation_index = |date: Date| -> Result<usize> {
            path.payment_dates.binary_search(&date).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit path observation grid does not contain the date {date}"
                ))
            })
        };
        let mut flows = Vec::new();
        let ccy = self.facility.commitment.currency();

        let super::engine::StochasticRateCurves {
            overnight_fwd,
            hw_term_curves,
            deterministic_fwd,
        } = self.resolve_rate_curves(path.bank_discounts.is_some())?;

        let hw_term_forward = hw_term_curves
            .as_ref()
            .map(|(_, disc, hw)| Hw1fTermForward::new(hw.clone(), disc.as_ref(), self.as_of))
            .transpose()?;

        // Add initial draw at issue_date (from lender perspective: negative cashflow)
        if self.facility.issue_date > self.as_of && !self.facility.drawn.amount_decimal().is_zero()
        {
            flows.push(Self::notional_flow(
                self.facility.issue_date,
                self.facility.drawn.checked_neg(),
            )?);
        }

        let anchor = self.facility.issue_date.max(self.as_of);
        self.check_anchor_capacity(anchor, self.facility.drawn)?;

        // Exact held funded dollar balance, updated at each eligible right endpoint.
        let mut drawn = self.facility.drawn;
        let resets = self.reset_dates.as_deref().unwrap_or_default();

        for period in self.payment_periods.iter() {
            let period_start = period.get_accrual_start();
            let period_end = period.get_accrual_end();
            let accrual_context = self.period_day_count_context(period_start, period_end);
            let payment_date = period.get_payment_date();
            let idx_start = observation_index(period_start)?;
            let idx_end = observation_index(period_end)?;

            let mut interest = Money::from((0_i64, ccy));
            let mut fees = FeeAccrual::new(ccy);
            let mut accrual = 0.0;
            let mut weighted_rate = 0.0;
            let mut first_fixing: Option<Date> = None;

            let full_period_dt =
                self.day_count
                    .year_fraction(period_start, period_end, accrual_context)?;
            let mut overnight_parent = match (&self.facility.rate, overnight_fwd.as_ref()) {
                (RateSpec::Floating(spec), Some((fwd, compounding))) => Some(
                    super::super::schedule_projection::OvernightParentAccrual::prepare(
                        super::super::schedule_projection::RevolverOvernightProjection {
                            compounding: *compounding,
                            published_today: self.market.is_some_and(|market| {
                                market.get_fixing_published(spec.index_id.as_str(), self.as_of)
                            }),
                            accrual_start: period_start,
                            accrual_end: period_end,
                            as_of: self.as_of,
                            spec,
                            fwd: fwd.as_ref(),
                            margin_delta_bp: 0.0,
                            fixings: self.fixing_series,
                        },
                        full_period_dt,
                        None,
                    )?,
                ),
                _ => None,
            };
            let mut uniform_overnight_state: Option<(Money, f64)> = None;
            let mut overnight_state_varied = false;

            for k in idx_start..idx_end {
                let sub_start = path.payment_dates[k];
                let sub_end = path.payment_dates[k + 1];
                let sub_dt = self
                    .day_count
                    .year_fraction(sub_start, sub_end, accrual_context)?;

                let u_start = path.utilization_path[k];
                let u_end = path.utilization_path[k + 1];
                if !u_start.is_finite()
                    || !(0.0..=1.0).contains(&u_start)
                    || !u_end.is_finite()
                    || !(0.0..=1.0).contains(&u_end)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit path utilization must be finite and in [0, 1], \
                         got ({u_start}, {u_end}) on [{sub_start}, {sub_end}]"
                    )));
                }

                // Exact incoming contractual terms in force over [sub_start, sub_end).
                let commitment = self.facility.commitment_at(sub_start);
                let effective_limit = self.facility.effective_limit_at(sub_start);
                let lc_outstanding = self.facility.lc_outstanding_at(sub_start)?;
                let drawn_balance = drawn;
                let usage = drawn_balance.checked_sum_exact([lc_outstanding])?;
                if usage.amount_decimal() > effective_limit.amount_decimal() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit held balance {} plus LC {} exceeds effective limit {} \
                         on {sub_start}",
                        drawn_balance, lc_outstanding, effective_limit
                    )));
                }
                let undrawn_balance = commitment.checked_sum_exact([usage.checked_neg()])?;
                let tier_utilization = if commitment.amount_decimal() > Decimal::ZERO {
                    let ratio = usage.amount() / commitment.amount();
                    if !ratio.is_finite() || !(0.0..=1.0 + 1e-12).contains(&ratio) {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "RevolvingCredit tier utilization out of [0, 1] on {sub_start}: {ratio}"
                        )));
                    }
                    Some(ratio.min(1.0))
                } else {
                    if !usage.amount_decimal().is_zero() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "RevolvingCredit nonzero usage {} at zero commitment on {sub_start}",
                            usage
                        )));
                    }
                    None
                };

                let coupon_rate = match &self.facility.rate {
                    RateSpec::Fixed { rate } => {
                        let r = super::super::schedule_projection::fixed_rate_at(
                            self.facility,
                            rate.as_f64(),
                            sub_start,
                        );
                        interest =
                            interest.checked_add(drawn_balance.checked_mul_f64(r * sub_dt)?)?;
                        r
                    }
                    RateSpec::Floating(spec) => {
                        let reset_effective = self.reset_effective_at(sub_start);
                        let fixing_date = super::super::schedule_projection::floating_fixing_date(
                            spec,
                            reset_effective,
                            self.facility,
                        )?;
                        first_fixing.get_or_insert(fixing_date);
                        if let Some(parent) = overnight_parent.as_mut() {
                            let margin_delta_bp = self.facility.margin_delta_bp_at(sub_start);
                            match uniform_overnight_state {
                                None => {
                                    uniform_overnight_state =
                                        Some((drawn_balance, margin_delta_bp));
                                }
                                Some((bal, marg))
                                    if bal != drawn_balance
                                        || marg.to_bits() != margin_delta_bp.to_bits() =>
                                {
                                    overnight_state_varied = true;
                                }
                                _ => {}
                            }
                            if parent.has_period_nonlinear_bounds() {
                                if overnight_state_varied {
                                    return Err(finstack_quant_core::Error::Validation(
                                        "overnight revolver with intra-period balance or margin \
                                         changes cannot apply whole-period nonlinear rate bounds"
                                            .into(),
                                    ));
                                }
                                parent.full_period_all_in_rate(margin_delta_bp)?
                            } else {
                                let (per_unit, annualized) =
                                    parent.advance_slice(sub_end, sub_dt, margin_delta_bp)?;
                                interest = interest
                                    .checked_add(drawn_balance.checked_mul_f64(per_unit)?)?;
                                annualized
                            }
                        } else {
                            let params = super::super::schedule_projection::floating_params_at(
                                self.facility,
                                spec,
                                sub_start,
                            )?;
                            let base_rate = match self.observed_fixing(spec, fixing_date)? {
                                Some(fixing) => fixing,
                                None => match (hw_term_curves.as_ref(), hw_term_forward.as_ref()) {
                                    (Some((fwd, _, _)), Some(recon)) => {
                                        // Conditional discount-bond ratio with multiplicative
                                        // index basis on actual index value dates (Record 11 §4).
                                        let (idx_start, idx_end, idx_accrual, contractual_index) =
                                            super::super::schedule_projection::project_term_index_interval(
                                                self.facility,
                                                spec,
                                                fwd.as_ref(),
                                                &self.index_periods,
                                                resets,
                                                reset_effective,
                                            )?;
                                        let obs_date = fixing_date.max(self.as_of);
                                        let obs_idx = if path
                                            .payment_dates
                                            .binary_search(&obs_date)
                                            .is_ok()
                                        {
                                            observation_index(obs_date)?
                                        } else {
                                            observation_index(reset_effective)?
                                        };
                                        let r_obs = path.short_rate_path[obs_idx];
                                        let fixing_t =
                                            model_time(self.as_of, path.payment_dates[obs_idx])
                                                .max(0.0);
                                        let start_t =
                                            model_time(self.as_of, idx_start).max(fixing_t);
                                        let end_t = model_time(self.as_of, idx_end);
                                        let gross_factor = 1.0 + contractual_index * idx_accrual;
                                        let coeffs = recon.projected_period(
                                            fixing_t,
                                            start_t,
                                            end_t,
                                            idx_accrual,
                                            (gross_factor, 1.0),
                                        )?;
                                        coeffs.simple_forward(r_obs)?
                                    }
                                    _ if path.bank_discounts.is_some() => {
                                        return Err(finstack_quant_core::Error::Validation(
                                            format!(
                                                "RevolvingCredit '{}': stochastic term-index projection with \
                                                 pathwise bank discounts requires InterestRateProcessSpec::HullWhite1F",
                                                self.facility.id
                                            ),
                                        ));
                                    }
                                    _ => {
                                        let simulated = path.short_rate_path
                                            [observation_index(reset_effective)?];
                                        match deterministic_fwd.as_ref() {
                                            Some(fwd) => {
                                                let contractual_index = self.term_index_rate(
                                                    spec,
                                                    fwd.as_ref(),
                                                    reset_effective,
                                                )?;
                                                let reset_time =
                                                    fwd.day_count().signed_year_fraction(
                                                        fwd.base_date(),
                                                        reset_effective,
                                                        fwd.day_count_context(),
                                                    )?;
                                                simulated + contractual_index
                                                    - fwd.instantaneous_forward(
                                                        reset_time.max(0.0),
                                                    )?
                                            }
                                            None => simulated,
                                        }
                                    }
                                },
                            };
                            let r = finstack_quant_cashflows::builder::calculate_floating_rate(
                                base_rate, &params,
                            )?
                            .as_f64();
                            interest =
                                interest.checked_add(drawn_balance.checked_mul_f64(r * sub_dt)?)?;
                            r
                        }
                    }
                };

                weighted_rate += coupon_rate * sub_dt;
                accrual += sub_dt;

                fees.accrue(
                    self.facility,
                    tier_utilization,
                    sub_start,
                    &FeeBalances {
                        drawn: drawn_balance,
                        undrawn: undrawn_balance,
                        commitment,
                        lc_outstanding,
                    },
                    sub_dt,
                )?;

                // Apply eligible modeled funding change at right endpoint `sub_end`,
                // strictly after `anchor` and strictly before `effective_maturity`
                // (closing phase suppresses discretionary modeled updates on the
                // terminal boundary; Record 10 §8 & Record 11 §2).
                if sub_end > anchor && sub_end < self.effective_maturity {
                    let next_commitment = self.facility.commitment_at(sub_end);
                    let next_limit = self.facility.effective_limit_at(sub_end);
                    let next_lc = self.facility.lc_outstanding_at(sub_end)?;
                    if next_lc.amount_decimal() > next_limit.amount_decimal() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "RevolvingCredit '{}': LC outstanding {} exceeds effective limit {} \
                             on {sub_end}",
                            self.facility.id, next_lc, next_limit
                        )));
                    }
                    let next_avail = next_limit.checked_sum_exact([next_lc.checked_neg()])?;
                    let target = if next_commitment.amount_decimal() > Decimal::ZERO {
                        let candidate = next_commitment.checked_mul_f64(u_end)?;
                        if candidate.amount_decimal() > next_avail.amount_decimal() {
                            next_avail
                        } else {
                            candidate
                        }
                    } else {
                        Money::zero(ccy)
                    };
                    // Validate contractual phase feasibility when limit/LC changed.
                    if next_limit != effective_limit || next_lc != lc_outstanding {
                        let incoming_avail =
                            effective_limit.checked_sum_exact([lc_outstanding.checked_neg()])?;
                        if target.amount_decimal() > next_avail.amount_decimal() {
                            match self.facility.overadvance_policy {
                                OveradvancePolicy::Error => {
                                    return Err(finstack_quant_core::Error::Validation(format!(
                                        "RevolvingCredit '{}': balance {} plus LC {} exceeds \
                                         effective limit {} on {sub_end}",
                                        self.facility.id, target, next_lc, next_limit
                                    )));
                                }
                                OveradvancePolicy::AutoPaydown => {
                                    let pre_cure = if target.amount_decimal()
                                        > incoming_avail.amount_decimal()
                                    {
                                        incoming_avail
                                    } else {
                                        target
                                    };
                                    Self::post_path_balance(
                                        &mut flows, &mut drawn, pre_cure, sub_end,
                                    )?;
                                    if drawn.amount_decimal() > next_avail.amount_decimal() {
                                        let cure =
                                            drawn.checked_sum_exact([next_avail.checked_neg()])?;
                                        flows.push(
                                            CashFlowParams::new(
                                                sub_end,
                                                None,
                                                cure,
                                                CFKind::PrePayment,
                                                0.0,
                                                None,
                                            )
                                            .with_principal(cure.checked_neg(), sub_end)
                                            .build()?,
                                        );
                                        drawn = next_avail;
                                    }
                                }
                            }
                        } else if drawn.amount_decimal() > next_avail.amount_decimal()
                            && self.facility.overadvance_policy == OveradvancePolicy::AutoPaydown
                        {
                            // Incoming balance breached the stepped-down capacity and
                            // `path_generator` already capped `u_end` to `next_avail / C_new`:
                            // book the mandatory cure as `CFKind::PrePayment` and any further
                            // discretionary reduction as `CFKind::Notional`.
                            let cure = drawn.checked_sum_exact([next_avail.checked_neg()])?;
                            flows.push(
                                CashFlowParams::new(
                                    sub_end,
                                    None,
                                    cure,
                                    CFKind::PrePayment,
                                    0.0,
                                    None,
                                )
                                .with_principal(cure.checked_neg(), sub_end)
                                .build()?,
                            );
                            drawn = next_avail;
                            Self::post_path_balance(&mut flows, &mut drawn, target, sub_end)?;
                        } else {
                            Self::post_path_balance(&mut flows, &mut drawn, target, sub_end)?;
                        }
                    } else {
                        Self::post_path_balance(&mut flows, &mut drawn, target, sub_end)?;
                    }
                }
            }
            if let (Some(parent), Some((bal, marg))) =
                (overnight_parent.as_ref(), uniform_overnight_state)
                && parent.has_period_nonlinear_bounds()
            {
                let rate = parent.full_period_all_in_rate(marg)?;
                interest = bal.checked_mul_f64(rate * full_period_dt)?;
            }

            if payment_date > self.as_of {
                if !interest.amount_decimal().is_zero() {
                    flows.push(
                        CashFlowParams::new(
                            payment_date,
                            first_fixing,
                            interest,
                            match &self.facility.rate {
                                RateSpec::Fixed { .. } => CFKind::Fixed,
                                RateSpec::Floating(_) => CFKind::Floating,
                            },
                            accrual,
                            (accrual > 0.0).then(|| weighted_rate / accrual),
                        )
                        .with_accrual(finstack_quant_core::cashflow::CashFlowAccrual::new(
                            period_start,
                            period_end,
                            self.day_count,
                            None,
                            accrual_context.try_into()?,
                        )?)
                        .build()?,
                    );
                }
                fees.emit(&mut flows, payment_date, accrual)?;
            }
        }

        self.push_scheduled_fees(&mut flows)?;

        self.push_terminal_repayment(&mut flows, drawn)?;

        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            flows,
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: self.as_of,
                balance: if self.facility.issue_date <= self.as_of {
                    self.facility.drawn
                } else {
                    Money::zero(ccy)
                },
                through_date: self.facility.maturity.max(self.as_of),
            }),
            self.schedule_meta(),
        )
    }

    /// Book the exact lender cash needed to move between two simulated drawn stocks.
    fn post_path_balance(
        flows: &mut Vec<CashFlow>,
        drawn: &mut Money,
        target: Money,
        date: Date,
    ) -> Result<()> {
        if *drawn != target {
            let cash = drawn.checked_sum_exact([target.checked_neg()])?;
            flows.push(Self::notional_flow(date, cash)?);
            *drawn = target;
        }
        Ok(())
    }
}
