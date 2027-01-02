use super::context::MetricsContext;
use super::shifts::{note_twist, rate_curve_abs_shift_bp};
use super::{note_warning, push_first_order_step, push_second_order_step};
use crate::pnl_support::*;
use crate::{MoveUnit, PnlAttribution};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_valuations::metrics::MetricId;

// Large Move Warning Thresholds
//
// These thresholds define when market moves are large enough that second-order
// Taylor expansion may produce significant approximation errors (>5% relative).
//
// Beyond these thresholds, consider using parallel or waterfall attribution
// for more accurate results.

/// Maximum rate shift (in basis points) before warning about approximation accuracy.
/// Beyond ~100bp, third-order and higher terms become significant.
const LARGE_RATE_MOVE_THRESHOLD_BP: f64 = 100.0;

pub(super) fn apply(
    inputs: &MetricsContext<'_>,
    attribution: &mut PnlAttribution,
    non_finite_detected: &mut bool,
) {
    // 2. Rates curves attribution (DV01)
    //
    // METRIC DEFINITION:
    // - DV01: Dollar value of 1 basis point ($ / bp)
    // - BucketedDv01: Per-curve / per-tenor DV01 sensitivities
    // - Formula: PnL = Σ(DV01_i × Shift_i) for each curve/tenor i
    //
    // Accuracy ladder (best first):
    //   (a) key-rate aware: Σ_curve Σ_tenor DV01_{curve,tenor} × Δr_{curve,tenor}.
    //       Correct for non-parallel (steepener / twist) curve moves.
    //   (b) aggregate: DV01_total × avg(Δr), a parallel-move approximation.

    let curve_ids = &inputs.rates_curve_ids;
    let keyrate_dv01 = &inputs.rate_keyrates;
    let has_keyrate = !keyrate_dv01.is_empty();
    // Average rate shift used for the rates convexity / large-move blocks.
    // - Key-rate / bucketed branches: average only over curves with data.
    // - Fallback branch: preamble average over all rates curves with a
    //   measurable shift.
    let mut convexity_avg_shift_bp: Option<f64> = None;

    if has_keyrate {
        // KEY-RATE AWARE: pair per-tenor DV01 with the per-tenor curve shift
        // so a steepener is not collapsed to average-shift × parallel-DV01.
        //
        // Input construction has validated complete declared-curve coverage.
        let mut rates_acc = NeumaierAccumulator::new();
        let mut rates_valid = true;
        let mut curves_with_data = 0usize;
        for curve_id in curve_ids {
            let Some(buckets) = keyrate_dv01.get(curve_id) else {
                continue;
            };
            let mut curve_acc = NeumaierAccumulator::new();
            let mut curve_valid = true;
            for (_, dv01, shift) in buckets {
                let term = dv01 * shift;
                if rates_acc.add(term).is_err() {
                    rates_valid = false;
                }
                if curve_acc.add(term).is_err() {
                    curve_valid = false;
                }
            }
            curves_with_data += 1;
            let curve_pnl = if curve_valid {
                curve_acc.get_total().unwrap_or_else(|_| {
                    *non_finite_detected = true;
                    f64::NAN
                })
            } else {
                *non_finite_detected = true;
                f64::NAN
            };
            push_first_order_step(
                attribution,
                &format!("Rates:{curve_id}"),
                FactorWorking::KeyRate {
                    unit: MoveUnit::BasisPoint,
                    buckets: buckets.clone(),
                },
                curve_pnl,
            );
        }
        let rates_pnl = if rates_valid {
            rates_acc.get_total().unwrap_or_else(|_| {
                *non_finite_detected = true;
                f64::NAN
            })
        } else {
            *non_finite_detected = true;
            f64::NAN
        };
        attribution.rates_curves_pnl = inputs.money(
            rates_pnl,
            "rates curves P&L (key-rate)",
            attribution,
            non_finite_detected,
        );

        convexity_avg_shift_bp = super::shifts::convexity_move_bp(
            curve_ids
                .iter()
                .filter_map(|id| keyrate_dv01.get(id))
                .flatten()
                .map(|&(_, dv01, movement)| (dv01, movement)),
            true,
        )
        .unwrap_or_else(|_| {
            *non_finite_detected = true;
            Some(f64::NAN)
        });
        if curves_with_data > 0 {
            attribution.meta.notes.push(format!(
                "Rates attribution computed using key-rate (per-tenor) DV01 across {} curve(s); \
                     non-parallel curve moves are attributed per tenor",
                curves_with_data
            ));
        }
    } else if let Some(dv01) = inputs.val_t0.get_measures().get(MetricId::Dv01.as_str()) {
        // Fallback: use aggregate DV01 with the preamble's average shift.
        let avg_shift = if let Some(avg_shift) = inputs.shifts.avg_rate_shift_bp {
            avg_shift
        } else {
            note_warning(
                attribution,
                "Rates attribution has DV01 but no measurable discount-curve shift; rates P&L set to zero",
                inputs.instrument.id(),
                "rates_curves",
            );
            0.0
        };
        let rates_pnl = dv01 * avg_shift;
        convexity_avg_shift_bp = inputs.shifts.avg_rate_shift_bp;
        push_first_order_step(
            attribution,
            "Rates",
            FactorWorking::Scalar {
                unit: MoveUnit::BasisPoint,
                sensitivity: *dv01,
                market_move: avg_shift,
            },
            rates_pnl,
        );

        attribution.rates_curves_pnl = inputs.money(
            rates_pnl,
            "rates curves P&L (aggregate dv01)",
            attribution,
            non_finite_detected,
        );

        // Add note about averaging limitation
        if inputs.shifts.rate_curves_measured > 1 {
            attribution.meta.notes.push(format!(
                "Rates attribution uses aggregate DV01 with average shift across {} curves; \
                     provide BucketedDv01 metric for more accurate per-curve attribution",
                inputs.shifts.rate_curves_measured
            ));
        }
    } else if inputs
        .shifts
        .avg_rate_shift_bp
        .is_some_and(|s| s.abs() > 0.0)
    {
        // No DV01 metric at all while the curves measurably moved: the rates
        // P&L stays zero and the move lands in the residual. Note it for
        // symmetric diagnosability with the carry block.
        note_warning(
            attribution,
            "Rates attribution skipped: no Dv01/BucketedDv01 metric in the T0 valuation \
                 while the rates curves moved; rates P&L set to zero (move flows to residual)",
            inputs.instrument.id(),
            "rates_curves",
        );
    }

    // 2b. Rates curves convexity (second-order)
    //
    // UNIT CONTRACT:
    // - `measure_discount_curve_shift` returns a shift in BASIS POINTS.
    // - `Convexity` / `IrConvexity` are percentage second-derivative metrics (dimensionless).
    // - P&L formula: ½ × P₀ × Convexity × (Δr_decimal)², where Δr_decimal = shift_bp / 10_000.
    //
    // LIMITATION: Assumes parallel/average shifts and small moves; for large or non-parallel
    // moves, use bump-and-reprice curve gamma when available.
    //
    // TWIST GUARD: if the signed average is much smaller than
    // the L1 (absolute) average, the curves were twisted (e.g. short-end +50bp,
    // long-end −50bp averages to ~0). In that regime the scalar convexity term
    // `½·γ·avg²` collapses to ≈0 even though the true second-order
    // contribution `½·Δrᵀ·H·Δr` is non-trivial. Emit a note so the consumer
    // knows the convexity number is *not* a real upper bound.
    if let Some(avg_shift) = convexity_avg_shift_bp {
        // Preserve nonzero sensitivities regardless of units or notional.
        // The two convexity MetricIds have DIFFERENT producer units and must
        // not be merged :
        //
        // - `Convexity` (bond producer) is *street convexity*:
        //   `(1/P)·d²P/dy² / 100` (Bloomberg YAS convention, golden-verified
        //   in valuations). P&L term: ½ × P₀ × Convexity × 100 × (Δy)².
        // - `IrConvexity` (IRS producer) is the *raw dollar second
        //   derivative* `d²PV/dr²` (no P normalization — a near-par swap has
        //   PV ≈ 0 but real gamma). P&L term: ½ × IrConvexity × (Δy)².
        let street_convexity = inputs
            .val_t0
            .get_measures()
            .get(MetricId::Convexity.as_str())
            .filter(|&&v| v != 0.0);
        let dollar_convexity = inputs
            .val_t0
            .get_measures()
            .get(MetricId::IrConvexity.as_str())
            .filter(|&&v| v != 0.0);

        let shift_decimal = avg_shift / 10_000.0;
        let convexity_pnl_opt = match (street_convexity, dollar_convexity) {
            (Some(&convexity), _) => {
                // Street convexity: ½ × P₀ × C × 100 × (Δy)².
                debug_assert!(
                    convexity.is_finite(),
                    "Convexity metric must be finite for P&L attribution, got {convexity}"
                );
                let p0 = inputs.val_t0.value.amount();
                Some(0.5 * p0 * convexity * 100.0 * shift_decimal * shift_decimal)
            }
            (None, Some(&ir_convexity)) => {
                // Dollar convexity: ½ × d²PV/dr² × (Δy)² — no P₀ factor.
                debug_assert!(
                    ir_convexity.is_finite(),
                    "IrConvexity metric must be finite for P&L attribution, got {ir_convexity}"
                );
                Some(0.5 * ir_convexity * shift_decimal * shift_decimal)
            }
            (None, None) => None,
        };

        if let Some(convexity_pnl) = convexity_pnl_opt {
            push_second_order_step(
                attribution,
                "RatesConvexity",
                MoveUnit::BasisPoint,
                avg_shift,
                convexity_pnl,
            );
            attribution.rates_curves_pnl = inputs.money(
                attribution.rates_curves_pnl.amount() + convexity_pnl,
                "rates convexity P&L",
                attribution,
                non_finite_detected,
            );
        }

        // Check for large rate moves that may exceed approximation accuracy
        if avg_shift.abs() > LARGE_RATE_MOVE_THRESHOLD_BP {
            attribution.meta.notes.push(format!(
                "Warning: Large rate move ({:.0}bp) exceeds {}bp threshold; \
                     third-order+ effects ignored, consider parallel/waterfall attribution \
                     for more accurate results",
                avg_shift.abs(),
                LARGE_RATE_MOVE_THRESHOLD_BP
            ));
        }

        // Twist-domination warning.
        note_twist(
            &mut attribution.meta.notes,
            "Rates convexity",
            avg_shift,
            &inputs.rates_curves,
            |(id, family)| {
                rate_curve_abs_shift_bp(
                    id.as_str(),
                    *family,
                    &inputs.market_t0_rolled,
                    inputs.market_t1,
                )
            },
        );
    }
}
