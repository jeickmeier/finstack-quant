//! Weighted average cost metric for revolving credit facilities.

use crate::revolving_credit::{RevolvingCredit, schedule_projection};
use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

use super::{drawn_at, undrawn_at};

/// Calculator for approximate weighted average cost across all fees and interest.
///
/// Computes a quick proxy for the effective annualized cost combining:
/// - Base interest rate on drawn amounts
/// - Commitment fee on undrawn
/// - Usage fee on drawn
/// - Facility fee on total commitment
///
/// **Note**: This is an approximation that assumes constant balances and flat fees.
/// Floating facilities are projected at the time-weighted average of the index
/// forward over the remaining resets (one point per fixing), so the
/// curve's term structure enters only through that average. It ignores:
/// - Intra-period event effects
/// - Fee tiering (uses current utilization only)
///
/// Returns the weighted average as a rate (decimal).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ApproxWeightedAverageCostCalculator;

impl MetricCalculator for ApproxWeightedAverageCostCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;

        let base_rate = match &facility.rate {
            finstack_quant_cashflows::builder::RateSpec::Fixed { rate } => {
                schedule_projection::fixed_rate_at(facility, rate.as_f64(), context.as_of)
            }
            finstack_quant_cashflows::builder::RateSpec::Floating(spec) => {
                let fwd = context
                    .curves
                    .get_forward(spec.get_forward_curve_id()?.as_str())?;
                let index_rate = average_forward_rate(&fwd, facility, spec, context.as_of)?;
                let params =
                    schedule_projection::floating_params_at(facility, spec, context.as_of)?;
                finstack_quant_cashflows::builder::calculate_floating_rate(index_rate, &params)?
                    .as_f64()
            }
        };

        let as_of = context.as_of;
        let commitment = facility.commitment_at(as_of).amount();

        if commitment <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': weighted_average_cost requires a positive commitment at {as_of}, got {commitment}",
                facility.id
            )));
        }

        let drawn_amt = drawn_at(facility, context.as_of, context.as_of)?.amount();
        let lc_amt = facility.lc_outstanding_at(as_of).amount();
        let undrawn_amt = undrawn_at(facility, as_of, drawn_amt);

        // Interest on drawn
        let interest_cost = drawn_amt * base_rate;

        // Commitment fee on undrawn (evaluating tiers at current utilization)
        let utilization = if commitment > 0.0 {
            (drawn_amt + lc_amt) / commitment
        } else {
            0.0
        };
        let commitment_cost =
            undrawn_amt * (facility.fees.commitment_fee_bp_at(utilization, as_of)? * 1e-4);

        // Usage fee on drawn (evaluating tiers at current utilization)
        let usage_cost = drawn_amt * (facility.fees.usage_fee_bp_at(utilization, as_of)? * 1e-4);

        // Facility fee on total commitment
        let facility_cost = commitment * (facility.fees.facility_fee_bp_at(as_of) * 1e-4);

        // Letter-of-credit and fronting fees on the LC face
        let lc_cost = lc_amt * ((facility.lc_fee_bp_at(as_of) + facility.fronting_fee_bp()) * 1e-4);

        // Total annual cost
        let total_cost = interest_cost + commitment_cost + usage_cost + facility_cost + lc_cost;

        // Weighted average as a percentage of commitment
        let weighted_avg_cost = total_cost / commitment;

        Ok(weighted_avg_cost)
    }
}

/// Time-weighted average of the contractual index rate over the remaining life.
///
/// A term index is sampled once per reset, for the time that fixing is in force.
/// An overnight index is annualized on each full contractual coupon. Remaining
/// calendar time supplies the weights. Matured facilities have no remaining
/// interest cost.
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
