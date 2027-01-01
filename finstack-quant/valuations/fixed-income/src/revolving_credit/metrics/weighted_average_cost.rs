//! Weighted average cost metric for revolving credit facilities (Record 12 §4).

use crate::revolving_credit::{RevolvingCredit, schedule_projection};
#[cfg(test)]
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

use super::{drawn_at, undrawn_at};

/// Resolve an explicit positive reporting horizon from `facility.attributes.meta`:
/// `"reporting_horizon_date"` (ISO `YYYY-MM-DD`) or `"reporting_horizon_days"`
/// (positive integer calendar days from `as_of`).
fn resolve_reporting_horizon(
    facility: &RevolvingCredit,
    as_of: Date,
) -> finstack_quant_core::Result<Date> {
    if let Some(raw_date) = facility.attributes.get_meta("reporting_horizon_date") {
        let format = time::format_description::well_known::Iso8601::DEFAULT;
        let date = Date::parse(raw_date.trim(), &format).map_err(|err| {
            finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': invalid reporting_horizon_date '{raw_date}': {err}",
                facility.id
            ))
        })?;
        return Ok(date);
    }
    if let Some(raw_days) = facility.attributes.get_meta("reporting_horizon_days") {
        let days: i64 = raw_days.trim().parse().map_err(|err| {
            finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': invalid reporting_horizon_days '{raw_days}': {err}",
                facility.id
            ))
        })?;
        if days <= 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': reporting_horizon_days must be positive, got {days}",
                facility.id
            )));
        }
        return Ok(as_of + time::Duration::days(days));
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "RevolvingCredit '{}': weighted_average_cost requires an explicit reporting horizon \
         (set attributes.meta[\"reporting_horizon_date\"] or \
         attributes.meta[\"reporting_horizon_days\"])",
        facility.id
    )))
}

/// Frozen-state weighted average cost per unit of commitment over an explicit
/// positive reporting horizon `(as_of, horizon_end]` (Record 12 §4).
///
/// Holds commitment, funded balance, eligible LC stock, margin, and running fee
/// rates/tiers frozen at `as_of`. Synthetic interest and running fees accrue on
/// each contractual period overlapping `(as_of, horizon_end]` using the facility's
/// contractual `day_count`, and the complete synthetic accrued amount is divided
/// by `commitment * ACT/365F(as_of, horizon_end)`.
///
/// # Arguments
///
/// * `facility` - Revolving credit facility whose frozen state at `as_of` is evaluated.
/// * `market` - Market context supplying forward curves and historical fixings for floating rates.
/// * `as_of` - State cut date; must lie strictly before `horizon_end` and `facility.maturity`.
/// * `horizon_end` - Explicit reporting horizon end date; must satisfy `as_of < horizon_end <= facility.maturity`.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when `commitment <= 0.0`,
/// `horizon_end <= as_of`, `horizon_end > facility.maturity`, or any underlying
/// fee/rate evaluation fails.
pub fn weighted_average_cost_over_horizon(
    facility: &RevolvingCredit,
    market: &MarketContext,
    as_of: Date,
    horizon_end: Date,
) -> finstack_quant_core::Result<f64> {
    let commitment = facility.commitment_at(as_of).amount();
    if commitment <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': weighted_average_cost requires a positive commitment at \
             {as_of}, got {commitment}",
            facility.id
        )));
    }
    if horizon_end <= as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': weighted_average_cost reporting horizon {horizon_end} must \
             be strictly after {as_of}",
            facility.id
        )));
    }
    if horizon_end > facility.maturity {
        return Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit '{}': weighted_average_cost reporting horizon {horizon_end} exceeds \
             facility maturity {}",
            facility.id, facility.maturity
        )));
    }

    let drawn_amt = drawn_at(facility, as_of, as_of)?.amount();
    let lc_amt = facility.lc_outstanding_at(as_of)?.amount();
    let undrawn_amt = undrawn_at(facility, as_of, drawn_amt)?;
    let utilization = (drawn_amt + lc_amt) / commitment;

    let commitment_rate = facility.fees.commitment_fee_bp_at(utilization, as_of)? * 1e-4;
    let usage_rate = facility.fees.usage_fee_bp_at(utilization, as_of)? * 1e-4;
    let facility_rate = facility.fees.facility_fee_bp_at(as_of)? * 1e-4;
    let lc_rate = (facility.lc_fee_bp_at(as_of)? + facility.fronting_fee_bp()) * 1e-4;

    let periods = schedule_projection::build_payment_periods(facility)?;
    let resets = schedule_projection::build_reset_dates(facility)?.unwrap_or_default();
    let fixings = schedule_projection::resolve_fixings(facility, market)?;

    let mut total_accrued = 0.0;
    for period in &periods {
        let p_start = period.get_accrual_start();
        let p_end = period.get_accrual_end();
        let seg_start = p_start.max(as_of);
        let seg_end = p_end.min(horizon_end);
        if seg_end <= seg_start {
            continue;
        }
        let ctx = schedule_projection::accrual_context(
            facility.day_count,
            facility.frequency,
            (p_start, p_end),
        );
        let dt = facility.day_count.year_fraction(seg_start, seg_end, ctx)?;

        // Frozen running fee accrual on contractual day count.
        let fee_accrued = (undrawn_amt * commitment_rate
            + drawn_amt * usage_rate
            + commitment * facility_rate
            + lc_amt * lc_rate)
            * dt;

        // Frozen interest accrual using contractual context & observations/projections.
        let interest_rate = match &facility.rate {
            RateSpec::Fixed { rate } => {
                schedule_projection::fixed_rate_at(facility, rate.as_f64(), as_of)
            }
            RateSpec::Floating(spec) => {
                let fwd = market.get_forward(spec.get_forward_curve_id()?.as_str())?;
                if let Some(compounding) =
                    schedule_projection::resolved_overnight_compounding(spec)?
                {
                    let margin_delta_bp = facility.margin_delta_bp_at(as_of);
                    schedule_projection::project_revolver_overnight_rate(
                        schedule_projection::RevolverOvernightProjection {
                            compounding,
                            published_today: market
                                .get_fixing_published(spec.index_id.as_str(), as_of),
                            accrual_start: p_start,
                            accrual_end: p_end,
                            as_of,
                            spec,
                            fwd: fwd.as_ref(),
                            margin_delta_bp,
                            fixings,
                        },
                        None,
                    )?
                } else {
                    let params = schedule_projection::floating_params_at(facility, spec, as_of)?;
                    let reset = resets
                        .iter()
                        .rev()
                        .find(|&&d| d <= seg_start)
                        .copied()
                        .unwrap_or(p_start);
                    let fixing_date =
                        schedule_projection::floating_fixing_date(spec, reset, facility)?;
                    let cutoff = market.get_information_date(as_of);
                    let published_today =
                        market.get_fixing_published(spec.index_id.as_str(), cutoff);
                    let index_rate = match finstack_quant_cashflows::builder::observed_index_fixing(
                        fixing_date,
                        fixings,
                        spec.index_id.as_str(),
                        cutoff,
                        published_today,
                    )? {
                        Some(obs) => obs,
                        None => schedule_projection::project_term_index(
                            facility,
                            spec,
                            fwd.as_ref(),
                            &periods,
                            &resets,
                            reset,
                        )?,
                    };
                    finstack_quant_cashflows::builder::calculate_floating_rate(index_rate, &params)?
                        .as_f64()
                }
            }
        };

        total_accrued += drawn_amt * interest_rate * dt + fee_accrued;
    }

    let report_length =
        DayCount::Act365F.year_fraction(as_of, horizon_end, DayCountContext::default())?;
    Ok(total_accrued / (commitment * report_length))
}

/// Calculator for frozen-state weighted average cost across all running fees
/// and interest over an explicit positive reporting horizon (Record 12 §4).
///
/// Requires `attributes.meta["reporting_horizon_date"]` (ISO `YYYY-MM-DD`) or
/// `attributes.meta["reporting_horizon_days"]` (positive integer days).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ApproxWeightedAverageCostCalculator;

impl MetricCalculator for ApproxWeightedAverageCostCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let commitment = facility.commitment_at(as_of).amount();
        if commitment <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': weighted_average_cost requires a positive commitment at \
                 {as_of}, got {commitment}",
                facility.id
            )));
        }
        let horizon_end = resolve_reporting_horizon(facility, as_of)?;
        weighted_average_cost_over_horizon(facility, &context.curves, as_of, horizon_end)
    }
}

/// Time-weighted average of the contractual index rate over the remaining life.
///
/// Retained as a unit-tested forward-clock helper.
#[cfg(test)]
fn average_forward_rate(
    forward: &ForwardCurve,
    facility: &RevolvingCredit,
    spec: &FloatingRateSpec,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if as_of >= facility.maturity {
        return Ok(0.0);
    }
    let periods = schedule_projection::build_payment_periods(facility)?;
    let (mut weighted, mut weight) = (0.0, 0.0);
    let mut sample = |start: Date, end: Date, rate: f64| -> finstack_quant_core::Result<()> {
        let dt =
            DayCount::Act365F.year_fraction(start.max(as_of), end, DayCountContext::default())?;
        weighted += rate * dt;
        weight += dt;
        Ok(())
    };
    if schedule_projection::resolved_overnight_compounding(spec)?.is_some() {
        for period in periods
            .iter()
            .filter(|period| period.get_accrual_end() > as_of)
        {
            let rate = finstack_quant_cashflows::builder::project_index_rate(
                forward,
                period.get_accrual_start(),
                period.get_accrual_end(),
                period.get_accrual_year_fraction(),
            )?;
            sample(period.get_accrual_start(), period.get_accrual_end(), rate)?;
        }
    } else {
        let resets = schedule_projection::build_reset_dates(facility)?.unwrap_or_default();
        for (index, &start) in resets.iter().enumerate() {
            let end = resets.get(index + 1).copied().unwrap_or(facility.maturity);
            if end > as_of {
                let rate = schedule_projection::project_term_index(
                    facility, spec, forward, &periods, &resets, start,
                )?;
                sample(start, end, rate)?;
            }
        }
    }
    Ok(if weight > 0.0 { weighted / weight } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::revolving_credit::{DrawRepaySpec, RevolvingCreditFees};
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Tenor};
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn average_rate_preserves_economics_across_curve_clocks() {
        let start = date!(2025 - 01 - 02);
        let end = date!(2025 - 07 - 02);
        let spec: FloatingRateSpec = serde_json::from_value(serde_json::json!({
            "index_id": "TERM",
            "forward_curve_id": "TERM", "spread_bp": "0",
            "gearing": "1", "gearing_includes_spread": true, "compounding": "simple", "reset_lag_days": 0
        }))
        .expect("term specification");
        let facility = RevolvingCredit::builder()
            .id("RC-COST-BASIS".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Floating(spec.clone()))
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .business_day_convention(BusinessDayConvention::Unadjusted)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .build()
            .expect("facility");
        // Offline 48-digit Decimal factors for 4% simple ACT/360 on the
        // 90- and 91-day quarters. February 3 leaves 58 days of the first
        // log-linear segment. Both curve clocks use these same dated quotes.
        let as_of = date!(2025 - 02 - 03);
        let q1_end = date!(2025 - 04 - 02);
        let q2_end = date!(2025 - 07 - 02);
        for day_count in [DayCount::Act360, DayCount::Act365F] {
            let curve = ForwardCurve::from_dates(
                "TERM",
                as_of,
                &[
                    (as_of, 1.0),
                    (q1_end, 0.993_608_080_349_939_5),
                    (q2_end, 0.983_662_162_924_810_9),
                ],
                day_count,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("forward curve");
            let projected =
                average_forward_rate(&curve, &facility, &spec, as_of).expect("average rate");
            assert!(
                (projected - 0.04).abs() < 1e-14,
                "{day_count:?}: {projected}"
            );
            assert_eq!(
                average_forward_rate(&curve, &facility, &spec, end).expect("matured"),
                0.0
            );
        }
    }
}
