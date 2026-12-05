//! Weighted Average Life (WAL) calculator for bonds.

use crate::bond::Bond;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Calculates Weighted Average Life (WAL) for bonds.
///
/// WAL measures the average time until principal is repaid, weighted by the
/// amount of principal returned at each date. For bullet bonds WAL equals
/// the time to maturity; for amortizing bonds it is shorter.
///
/// # Formula
///
/// ```text
/// WAL = Σ(Principal_i × Time_i) / Σ(Principal_i)
/// ```
///
/// where `Principal_i` is the principal repayment at date `i` and `Time_i` is
/// the year fraction from the valuation date to that payment using ACT/365F.
///
/// # Principal Flow Selection
///
/// The calculator uses the bond's full internal cashflow schedule and
/// selects only `CFKind::Amortization` and positive `CFKind::Notional` flows.
/// This correctly excludes coupons, PIK accruals, and the initial negative
/// notional draw, giving an accurate principal-only WAL.
///
/// This differs from `CashFlowSchedule::wal`, which also counts prepayments
/// and revolver repayments and times each repayment at its balance-effective
/// date with its par amount. Here each flow is timed at its cash payment date
/// with its cash amount, so the two disagree under a payment lag or a
/// premium/OID redemption.
pub(crate) struct BondWalCalculator;

impl MetricCalculator for BondWalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let schedule = bond.full_cashflow_schedule(&context.curves, context.as_of)?;

        let mut weighted_sum = 0.0;
        let mut total_principal = 0.0;

        for cf in schedule.get_flows() {
            if cf.get_date() <= context.as_of {
                continue;
            }

            let principal = match cf.get_kind() {
                CFKind::Amortization => cf.get_amount().amount(),
                CFKind::Notional if cf.get_amount().amount() > 0.0 => cf.get_amount().amount(),
                _ => continue,
            };

            if principal <= 0.0 {
                continue;
            }

            // Propagate day-count failures: a silent 0.0 would zero-weight the
            // flow and understate WAL with no diagnostic.
            let years = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
                context.as_of,
                cf.get_date(),
                finstack_quant_core::dates::DayCountContext::default(),
            )?;

            weighted_sum += principal * years;
            total_principal += principal;
        }

        if total_principal > 0.0 {
            Ok(weighted_sum / total_principal)
        } else {
            Ok(0.0)
        }
    }
}
