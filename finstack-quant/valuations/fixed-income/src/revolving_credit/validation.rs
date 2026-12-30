//! Structural validation of a [`RevolvingCredit`] contract.
//!
//! `RevolvingCredit::validate` runs on every builder `build()` and on
//! `Instrument::validate_invariants`; it checks amounts, dates, dated step
//! schedules, fee tiers, the coupon specification and the draw/repay or
//! stochastic utilization specification.

use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use rust_decimal::Decimal;

use super::types::{CreditSpreadProcessSpec, DrawRepaySpec, RevolvingCredit, UtilizationProcess};
use crate::loan_terms::UpfrontFee;
use finstack_quant_cashflows::builder::FeeTier;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::validation;

/// Validate a dated step schedule: strictly increasing, after the commitment
/// date and, depending on `allow_maturity`, on or strictly before maturity.
fn validate_step_dates(
    dates: impl Iterator<Item = Date>,
    context: &str,
    issue_date: Date,
    maturity: Date,
    allow_maturity: bool,
) -> finstack_quant_core::Result<()> {
    let mut previous: Option<Date> = None;
    for (index, date) in dates.enumerate() {
        let inside = date > issue_date
            && if allow_maturity {
                date <= maturity
            } else {
                date < maturity
            };
        validation::require_with(inside, || {
            format!(
                "RevolvingCredit {context}[{index}] dated {date} must lie after the commitment \
                 date {issue_date} and {} maturity {maturity}",
                if allow_maturity {
                    "on or before"
                } else {
                    "before"
                }
            )
        })?;
        if let Some(prev) = previous {
            validation::require_with(date > prev, || {
                format!(
                    "RevolvingCredit {context} dates must be strictly increasing: [{index}] \
                     {date} <= [{}] {prev}",
                    index - 1
                )
            })?;
        }
        previous = Some(date);
    }
    Ok(())
}

/// Validate that fee tiers are sorted by threshold in strictly ascending order.
///
/// Fee tier evaluation picks the highest tier where utilization >= threshold,
/// so tiers must be strictly ascending for the algorithm to work correctly.
/// Duplicate thresholds are rejected because the first would be unreachable.
fn validate_fee_tier_ordering(tiers: &[FeeTier], context: &str) -> finstack_quant_core::Result<()> {
    for (index, tier) in tiers.iter().enumerate() {
        if !(Decimal::ZERO..=Decimal::ONE).contains(&tier.threshold) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit {context}[{index}].threshold must be in [0, 1], got {}",
                tier.threshold
            )));
        }
        if tier.bp < Decimal::ZERO {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit {context}[{index}].bp must be non-negative, got {}",
                tier.bp
            )));
        }
    }
    for i in 1..tiers.len() {
        if tiers[i].threshold <= tiers[i - 1].threshold {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit {} must be sorted by threshold strictly ascending: \
                 tier[{}].threshold ({}) <= tier[{}].threshold ({})",
                context,
                i,
                tiers[i].threshold,
                i - 1,
                tiers[i - 1].threshold
            )));
        }
    }
    Ok(())
}

impl RevolvingCredit {
    /// Validate all structural invariants of the revolving credit facility.
    ///
    /// Checks:
    /// - Commitment amount is positive
    /// - Drawn amount does not exceed commitment
    /// - Currency consistency between drawn and commitment amounts
    /// - Commitment date is before maturity date
    /// - Recovery rate is finite and in [0, 1]
    /// - Fee tiers are sorted by threshold ascending
    /// - Base rate fixed rate is finite
    ///
    /// # Errors
    ///
    /// Returns a validation error describing the first failed check.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use super::MAX_RECOVERY_RATE;

        self.pricing_model_override()?;

        // Commitment amount must be positive
        validation::validate_money_gt(self.commitment, 0.into(), "RevolvingCredit commitment")?;

        // Currency consistency must precede magnitude comparisons so
        // cross-currency inputs report a currency mismatch instead of a
        // misleading notional error.
        validation::validate_money_currency(
            self.drawn,
            self.commitment.currency(),
            "RevolvingCredit drawn currency must match commitment",
        )?;

        // Drawn amount must be non-negative (check before relationship check
        // so a negative drawn is reported clearly rather than passing
        // the drawn <= commitment check vacuously)
        validation::require_with(self.drawn.amount_decimal() >= Decimal::ZERO, || {
            format!(
                "RevolvingCredit drawn must be non-negative, got {}",
                self.drawn
            )
        })?;

        // Drawn amount must not exceed commitment
        validation::require_with(
            self.drawn.amount_decimal() <= self.commitment.amount_decimal(),
            || {
                format!(
                    "RevolvingCredit drawn ({}) must not exceed commitment ({})",
                    self.drawn, self.commitment
                )
            },
        )?;

        // Date ordering: commitment must be before maturity
        validation::require_with(self.maturity > self.issue_date, || {
            format!(
                "RevolvingCredit issue_date ({}) must be before maturity ({})",
                self.issue_date, self.maturity
            )
        })?;

        // Recovery is an explicit decimal fraction. Downstream hazard mappings
        // handle the full-recovery boundary without changing the stored input.
        validation::require_with(
            self.recovery_rate.is_finite()
                && self.recovery_rate >= 0.0
                && self.recovery_rate <= MAX_RECOVERY_RATE,
            || {
                format!(
                    "RevolvingCredit recovery_rate must be a finite decimal in [0, {}], got {}",
                    MAX_RECOVERY_RATE, self.recovery_rate
                )
            },
        )?;

        validation::require_with(
            self.leq.is_finite() && (0.0..=1.0).contains(&self.leq),
            || {
                format!(
                    "RevolvingCredit leq must be a finite decimal in [0, 1], got {}",
                    self.leq
                )
            },
        )?;

        if let Some(calendar_id) = self.calendar_id.as_deref() {
            calendar_by_id_strict(calendar_id)?;
        }

        validate_step_dates(
            self.commitment_steps.iter().map(|step| step.date),
            "commitment_steps",
            self.issue_date,
            self.maturity,
            true,
        )?;
        for (index, step) in self.commitment_steps.iter().enumerate() {
            validation::require_with(step.amount.amount() >= 0.0, || {
                format!(
                    "RevolvingCredit commitment_steps[{index}].amount must be non-negative \
                     (zero ends availability), got {}",
                    step.amount
                )
            })?;
            validation::validate_money_currency(
                step.amount,
                self.commitment.currency(),
                "RevolvingCredit commitment_steps amount currency",
            )?;
            if step.reduction_fee_bp < Decimal::ZERO {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit commitment_steps[{index}].reduction_fee_bp must be \
                     non-negative, got {}",
                    step.reduction_fee_bp
                )));
            }
        }
        if let Some(lc) = &self.lc {
            self.validate_lc(lc)?;
        }

        // Validate optional corporate ABL borrowing base and term-out terms.
        if let Some(borrowing_base) = &self.borrowing_base {
            borrowing_base.validate(self.commitment.currency(), self.issue_date, self.maturity)?;
        }
        if let Some(term_out) = &self.term_out {
            term_out.validate(self.commitment, self.issue_date, self.maturity)?;
            validation::require_with(
                matches!(self.draw_repay_spec, DrawRepaySpec::Deterministic(_)),
                || {
                    format!(
                        "RevolvingCredit {}: term_out requires DrawRepaySpec::Deterministic",
                        self.id
                    )
                },
            )?;
        }

        // Opening drawn + LC must fit inside the effective limit in force at origination.
        let opening_limit = self.effective_limit_at(self.issue_date);
        let opening_lc = self.lc_outstanding_at(self.issue_date);
        validation::validate_money_currency(
            opening_limit,
            self.commitment.currency(),
            "RevolvingCredit opening effective limit currency must match commitment",
        )?;
        validation::validate_money_currency(
            opening_lc,
            self.commitment.currency(),
            "RevolvingCredit opening LC outstanding currency must match commitment",
        )?;
        validation::require_with(
            self.drawn.amount_decimal() + opening_lc.amount_decimal()
                <= opening_limit.amount_decimal(),
            || {
                format!(
                    "RevolvingCredit drawn ({}) plus lc.outstanding ({}) exceeds effective limit \
                     ({}) in force at issue_date ({})",
                    self.drawn, opening_lc, opening_limit, self.issue_date
                )
            },
        )?;

        validate_step_dates(
            self.margin_steps.iter().map(|step| step.date),
            "margin_steps",
            self.issue_date,
            self.maturity,
            false,
        )?;
        self.validate_fees()?;
        self.validate_rate()?;
        self.validate_draw_repay()?;

        Ok(())
    }

    fn validate_lc(
        &self,
        lc: &crate::loan_terms::LetterOfCreditSpec,
    ) -> finstack_quant_core::Result<()> {
        validation::validate_money_currency(
            lc.sublimit,
            self.commitment.currency(),
            "RevolvingCredit lc.sublimit currency",
        )?;
        validation::validate_money_gt(lc.sublimit, 0.into(), "RevolvingCredit lc.sublimit")?;
        validation::validate_money_currency(
            lc.outstanding,
            self.commitment.currency(),
            "RevolvingCredit lc.outstanding currency",
        )?;
        validation::require_with(
            lc.outstanding.amount_decimal() >= Decimal::ZERO
                && lc.outstanding.amount_decimal() <= lc.sublimit.amount_decimal(),
            || {
                format!(
                    "RevolvingCredit lc.outstanding ({}) must lie in [0, sublimit {}]",
                    lc.outstanding, lc.sublimit
                )
            },
        )?;
        validation::require_with(
            self.drawn.amount_decimal() + lc.outstanding.amount_decimal()
                <= self.commitment.amount_decimal(),
            || {
                format!(
                    "RevolvingCredit drawn ({}) plus lc.outstanding ({}) must not \
                     exceed commitment ({})",
                    self.drawn, lc.outstanding, self.commitment
                )
            },
        )?;
        validation::require_with(lc.leq.is_finite() && (0.0..=1.0).contains(&lc.leq), || {
            format!(
                "RevolvingCredit lc.leq must be a finite decimal in [0, 1], got {}",
                lc.leq
            )
        })?;
        validation::validate_f64_non_negative(
            lc.fronting_fee_bp,
            "RevolvingCredit lc.fronting_fee_bp",
        )?;
        match (lc.fee_bp, &self.rate) {
            (Some(fee_bp), _) => {
                validation::validate_f64_non_negative(fee_bp, "RevolvingCredit lc.fee_bp")?;
            }
            (None, RateSpec::Fixed { .. }) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit {}: lc.fee_bp is required on a fixed-rate facility (no \
                     floating margin to default to)",
                    self.id
                )));
            }
            (None, RateSpec::Floating(_)) => {}
        }
        let mut outstanding = lc.outstanding.amount_decimal();
        let mut previous: Option<Date> = None;
        for (index, event) in lc.events.iter().enumerate() {
            validation::require_with(
                event.date > self.issue_date && event.date <= self.maturity,
                || {
                    format!(
                        "RevolvingCredit lc.events[{index}] dated {} must be after the \
                         commitment date and on or before maturity",
                        event.date
                    )
                },
            )?;
            if let Some(prev) = previous {
                validation::require_with(event.date >= prev, || {
                    format!(
                        "RevolvingCredit lc.events must be sorted by date: [{index}] {} < {prev}",
                        event.date
                    )
                })?;
            }
            previous = Some(event.date);
            validation::validate_money_currency(
                event.amount,
                self.commitment.currency(),
                "RevolvingCredit lc.events amount currency",
            )?;
            validation::validate_money_gt(
                event.amount,
                0.into(),
                "RevolvingCredit lc.events amount",
            )?;
            outstanding += if event.is_issue {
                event.amount.amount_decimal()
            } else {
                -event.amount.amount_decimal()
            };
            validation::require_with(
                outstanding >= Decimal::ZERO && outstanding <= lc.sublimit.amount_decimal(),
                || {
                    format!(
                        "RevolvingCredit lc.events[{index}] on {} takes the LC outstanding to {}, \
                         outside [0, sublimit {}]",
                        event.date, outstanding, lc.sublimit
                    )
                },
            )?;
        }
        Ok(())
    }

    fn validate_fees(&self) -> finstack_quant_core::Result<()> {
        validate_step_dates(
            self.fees.steps.iter().map(|step| step.date),
            "fees.steps",
            self.issue_date,
            self.maturity,
            false,
        )?;
        for (index, step) in self.fees.steps.iter().enumerate() {
            for (name, value) in [
                ("commitment_delta_bp", step.commitment_delta_bp),
                ("usage_delta_bp", step.usage_delta_bp),
                ("facility_delta_bp", step.facility_delta_bp),
            ] {
                validation::validate_f64_finite(
                    value,
                    &format!("RevolvingCredit fees.steps[{index}].{name}"),
                )?;
            }
        }

        // Validate fee tier ordering: thresholds must be strictly ascending
        validate_fee_tier_ordering(&self.fees.commitment_fee_tiers, "commitment_fee_tiers")?;
        validate_fee_tier_ordering(&self.fees.usage_fee_tiers, "usage_fee_tiers")?;

        match &self.fees.upfront_fee {
            Some(UpfrontFee::Amount(upfront_fee)) => {
                validation::validate_money_currency(
                    *upfront_fee,
                    self.commitment.currency(),
                    "RevolvingCredit upfront_fee currency",
                )?;
                validation::require_with(upfront_fee.amount() >= 0.0, || {
                    format!(
                        "RevolvingCredit upfront_fee must be non-negative, got {}",
                        upfront_fee
                    )
                })?;
            }
            Some(UpfrontFee::FractionOfCommitment(fraction)) => {
                validation::require_with(
                    fraction.is_finite() && (0.0..=1.0).contains(fraction),
                    || {
                        format!(
                            "fees.upfront_fee.fraction_of_commitment must be a finite decimal in \
                         [0, 1], got {fraction}"
                        )
                    },
                )?;
            }
            None => {}
        }

        for (index, fee) in self.scheduled_fees.iter().enumerate() {
            validation::require_with(
                fee.date > self.issue_date && fee.date <= self.maturity,
                || {
                    format!(
                        "RevolvingCredit scheduled_fees[{index}] dated {} must lie after the \
                         commitment date and on or before maturity",
                        fee.date
                    )
                },
            )?;
            validation::validate_money_currency(
                fee.amount,
                self.commitment.currency(),
                "RevolvingCredit scheduled_fees amount currency",
            )?;
            validation::require_with(fee.amount.amount() >= 0.0, || {
                format!(
                    "RevolvingCredit scheduled_fees[{index}] must be non-negative, got {}",
                    fee.amount
                )
            })?;
        }

        // Validate facility fee is non-negative
        validation::validate_f64_non_negative(
            self.fees.facility_fee_bp,
            "RevolvingCredit facility_fee_bp",
        )?;
        Ok(())
    }

    fn validate_rate(&self) -> finstack_quant_core::Result<()> {
        // Validate the complete coupon specification through the same canonical
        // conversion used by the cashflow engine. This keeps the public
        // validation/JSON boundary aligned with pricing for gearing, decimal
        // conversion, and index/all-in floor-cap ordering.
        match &self.rate {
            RateSpec::Fixed { rate } => {
                validation::validate_f64_finite(*rate, "RevolvingCredit fixed base rate")?;
            }
            RateSpec::Floating(spec) => {
                validation::require_with(spec.gearing > Decimal::ZERO, || {
                    format!(
                        "RevolvingCredit floating gearing must be positive, got {}",
                        spec.gearing
                    )
                })?;
                if let (Some(floor), Some(cap)) = (spec.index_floor_bp, spec.index_cap_bp) {
                    validation::require_with(floor <= cap, || {
                        format!(
                            "RevolvingCredit index_floor_bp ({floor}) must not exceed index_cap_bp ({cap})"
                        )
                    })?;
                }
                if let (Some(floor), Some(cap)) = (spec.all_in_floor_bp, spec.all_in_cap_bp) {
                    validation::require_with(floor <= cap, || {
                        format!(
                            "RevolvingCredit all_in_floor_bp ({floor}) must not exceed all_in_cap_bp ({cap})"
                        )
                    })?;
                }
                // The revolver projects every reset from the forward curve
                // and has no fallback path; reject fields it would ignore.
                validation::require_with(spec.index_tenor.is_none(), || {
                    "RevolvingCredit does not support index_tenor: resets use the \
                     forward curve's own tenor"
                        .to_string()
                })?;
                let _ = finstack_quant_cashflows::builder::FloatingRateParams::try_from(spec)?;
                let _ = crate::revolving_credit::schedule_projection::resolved_overnight_compounding_for_index(
                    spec.forward_curve_id.as_str(),
                    spec.compounding.as_ref(),
                )?;
            }
        }
        Ok(())
    }

    fn validate_draw_repay(&self) -> finstack_quant_core::Result<()> {
        match &self.draw_repay_spec {
            DrawRepaySpec::Deterministic(events) => {
                let mut sorted_events = events.iter().collect::<Vec<_>>();
                sorted_events.sort_by_key(|event| event.date);
                for event in &sorted_events {
                    validation::require_with(
                        event.date > self.issue_date && event.date <= self.maturity,
                        || {
                            format!(
                                "RevolvingCredit draw/repay event dated {} must be after \
                                 commitment ({}) and on or before maturity ({})",
                                event.date, self.issue_date, self.maturity
                            )
                        },
                    )?;
                    if event.is_draw
                        && let Some(term_out) = &self.term_out
                    {
                        validation::require_with(event.date <= term_out.conversion_date, || {
                            format!(
                                "RevolvingCredit draw on {} is after term_out.conversion_date {}",
                                event.date, term_out.conversion_date
                            )
                        })?;
                    }
                    validation::validate_money_gt(
                        event.amount,
                        0.into(),
                        "RevolvingCredit draw/repay amount",
                    )?;
                    validation::validate_money_currency(
                        event.amount,
                        self.commitment.currency(),
                        "RevolvingCredit draw/repay amount currency",
                    )?;
                }
                let revolving_end = self
                    .term_out
                    .as_ref()
                    .map_or(self.maturity, |t| t.conversion_date);
                // Replay draws, repayments, commitment steps, borrowing-base
                // changes, and LC events through the revolving period. Under
                // OveradvancePolicy::Error this rejects any commitment step-down
                // or borrowing-base contraction below drawn + LC; under
                // AutoPaydown it emits mandatory cures while still rejecting
                // invalid draws, over-repayments, and LC overadvances.
                let _ = self.replay_deterministic_trajectory(
                    sorted_events.iter().copied(),
                    self.issue_date,
                    revolving_end,
                )?;
            }
            DrawRepaySpec::Stochastic(spec) => {
                let run = super::types::RevolvingCreditMcRun::resolve(
                    &self.id,
                    &self.instrument_pricing_overrides.model_config,
                )?;
                validation::require_with(run.num_paths >= 2, || {
                    format!(
                        "RevolvingCredit stochastic pricing needs at least 2 independent \
                         estimators (instrument_pricing_overrides.model_config.mc_paths), got {}",
                        run.num_paths
                    )
                })?;
                match &spec.utilization_process {
                    UtilizationProcess::MeanReverting {
                        theta,
                        kappa,
                        sigma,
                        spread_sensitivity,
                    } => {
                        validation::require_with(
                            theta.is_finite() && (0.0..=1.0).contains(theta),
                            || {
                                format!(
                                    "RevolvingCredit draw_repay_spec.stochastic.utilization_process.mean_reverting.theta \
                                     must be finite and in [0, 1], got {theta}"
                                )
                            },
                        )?;
                        validation::validate_f64_positive(
                            *kappa,
                            "RevolvingCredit draw_repay_spec.stochastic.utilization_process.mean_reverting.kappa",
                        )?;
                        validation::validate_f64_non_negative(
                            *sigma,
                            "RevolvingCredit draw_repay_spec.stochastic.utilization_process.mean_reverting.sigma",
                        )?;
                        validation::require_with(spread_sensitivity.is_finite(), || {
                            format!(
                                "RevolvingCredit utilization spread_sensitivity must be finite, \
                                 got {spread_sensitivity}"
                            )
                        })?;
                    }
                }
                if let Some(mc_config) = &spec.mc_config {
                    mc_config.validate()?;
                    // A hazard curve on the facility is both the CS01 bump
                    // target and the anchor for pathwise survival. Any other
                    // spread process ignores the curve, so a hazard bump would
                    // reprice to the same PV and report a silent zero CS01.
                    if let Some(curve) = &self.credit_curve_id {
                        match &mc_config.credit_spread_process {
                            CreditSpreadProcessSpec::MarketAnchored {
                                credit_curve_id, ..
                            } if credit_curve_id == curve => {}
                            CreditSpreadProcessSpec::MarketAnchored {
                                credit_curve_id, ..
                            } => {
                                return Err(finstack_quant_core::Error::Validation(format!(
                                    "RevolvingCredit {}: McConfig market-anchored credit curve \
                                     '{}' must equal the facility credit_curve_id '{}'",
                                    self.id, credit_curve_id, curve
                                )));
                            }
                            other => {
                                return Err(finstack_quant_core::Error::Validation(format!(
                                    "RevolvingCredit {}: credit_curve_id '{}' requires \
                                     CreditSpreadProcessSpec::MarketAnchored on that curve; the \
                                     supplied '{}' process ignores the curve, so hazard CS01 \
                                     would silently report zero. Drop credit_curve_id to price \
                                     on an explicit spread process",
                                    self.id,
                                    curve,
                                    other.kind()
                                )));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    #[test]
    fn cross_currency_drawn_exceeding_commitment_reports_currency_mismatch() {
        let mut facility = RevolvingCredit::example().expect("example revolver");
        facility.commitment = Money::new(100.0, Currency::USD).expect("usd commitment");
        facility.drawn = Money::new(200.0, Currency::EUR).expect("eur drawn");
        let err = facility
            .validate()
            .expect_err("cross-currency drawn must fail");
        assert!(
            err.to_string().contains("currency"),
            "expected currency mismatch error before magnitude check, got: {err}"
        );
    }
}
