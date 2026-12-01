//! Weighted average cost metric for revolving credit facilities.

use crate::revolving_credit::RevolvingCredit;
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
/// forward over the remaining payment periods (one point per period), so the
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
                crate::revolving_credit::schedule_projection::fixed_rate_at(
                    facility,
                    *rate,
                    context.as_of,
                )
            }
            finstack_quant_cashflows::builder::RateSpec::Floating(spec) => {
                let fwd = context.curves.get_forward(spec.forward_curve_id.as_str())?;
                let index_rate = average_forward_rate(&fwd, facility, context.as_of)?;
                let params = crate::revolving_credit::schedule_projection::floating_params_at(
                    facility,
                    spec,
                    context.as_of,
                )?;
                finstack_quant_cashflows::builder::calculate_floating_rate(index_rate, &params)
            }
        };

        let as_of = context.as_of;
        let commitment = facility.commitment_at(as_of).amount();

        if commitment == 0.0 {
            return Ok(0.0);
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

/// Time-weighted average of the contractual index rate over remaining payment
/// periods. Each sample uses the later of valuation and accrual start on the
/// curve clock, annualized on the full contractual coupon; remaining calendar
/// time supplies its weight. Matured facilities have no remaining interest cost.
fn average_forward_rate(
    forward: &ForwardCurve,
    facility: &RevolvingCredit,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if as_of >= facility.maturity {
        return Ok(0.0);
    }
    let periods = crate::revolving_credit::schedule_projection::build_payment_periods(facility)?;
    let (mut weighted, mut weight) = (0.0, 0.0);
    for period in periods.iter().filter(|period| period.accrual_end > as_of) {
        let remaining_start = period.accrual_start.max(as_of);
        let dt = DayCount::Act365F.year_fraction(
            remaining_start,
            period.accrual_end,
            DayCountContext::default(),
        )?;
        let rate = finstack_quant_cashflows::builder::project_index_rate(
            remaining_start,
            forward,
            period.accrual_start,
            period.accrual_end,
            period.accrual_year_fraction,
        )?;
        weighted += rate * dt;
        weight += dt;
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
        let facility = RevolvingCredit::builder()
            .id("RC-COST-BASIS".into())
            .commitment(Money::from((1_000_000_i64, Currency::USD)))
            .drawn(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: 0.04 })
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
        // The curve is based inside the first coupon: annualization must
        // retain its full contractual dates even when the start is historical.
        // Construct identical discount factors across clocks so both periods
        // project a 4% simple ACT/360 rate regardless of curve day count.
        let as_of = date!(2025 - 02 - 03);
        let q1_end = date!(2025 - 04 - 02);
        let q2_end = date!(2025 - 07 - 02);
        let f1_full = 1.0_f64 + 0.04 * 90.0 / 360.0;
        let df_q1_end = f1_full.powf(-(58.0 / 90.0));
        let df_q2_end = df_q1_end / (1.0 + 0.04 * 91.0 / 360.0);
        for day_count in [DayCount::Act360, DayCount::Act365F] {
            let curve = ForwardCurve::from_dates(
                "TERM",
                as_of,
                &[(as_of, 1.0), (q1_end, df_q1_end), (q2_end, df_q2_end)],
                day_count,
                finstack_quant_core::math::interp::InterpStyle::LogLinear,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                None,
            )
            .expect("forward curve");
            let projected = average_forward_rate(&curve, &facility, as_of).expect("average rate");
            assert!(
                (projected - 0.04).abs() < 1e-14,
                "{day_count:?}: {projected}"
            );
            assert_eq!(
                average_forward_rate(&curve, &facility, end).expect("matured"),
                0.0
            );
        }
    }
}
