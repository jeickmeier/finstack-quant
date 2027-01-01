//! Metric registration and calculators.

use super::Inflation01Calculator;
use super::inflation01::bumped_inflation_market;
use crate::inflation_linked_bond::{InflationLinkedBond, RealYieldConvention};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register all ILB metrics with the registry
pub(crate) fn register_ilb_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::InflationLinkedBond,
        metrics: [
            (RealYield, RealYieldCalculator),
            (IndexRatio, IndexRatioCalculator),
            (RealDuration, RealDurationCalculator),
            (BreakevenInflation, BreakevenInflationCalculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            // Custom metric: projected inflation-rate sensitivity per 1bp.
            (Inflation01, Inflation01Calculator),
            // Custom metric: InflationConvexity (second-order inflation sensitivity)
            (InflationConvexity, InflationConvexityCalculator),
        ]
    };
    Ok(())
}

/// Breakeven inflation calculator for ILB (Rec 05 §4).
///
/// Requires an explicitly identified comparable nominal coupon bond via
/// `InflationLinkedBond::nominal_benchmark_bond` carrying its own clean quote
/// (`quoted_clean_price_pct`). Never extracts a nominal curve zero rate to
/// maturity as a proxy.
pub(crate) struct BreakevenInflationCalculator;

impl MetricCalculator for BreakevenInflationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ilb: &InflationLinkedBond = context.instrument_as()?;
        let benchmark = ilb.nominal_benchmark_bond.as_deref().ok_or_else(|| {
            Error::Validation(format!(
                "InflationLinkedBond '{}': breakeven_inflation metric requires an explicitly \
                 identified comparable nominal coupon bond in nominal_benchmark_bond (Rec 05 §4)",
                ilb.id
            ))
        })?;
        let nominal_clean = benchmark
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
            .ok_or_else(|| {
                Error::Validation(format!(
                    "InflationLinkedBond '{}': nominal_benchmark_bond '{}' requires \
                     quoted_clean_price_pct for breakeven_inflation",
                    ilb.id, benchmark.id
                ))
            })?;
        ilb.breakeven_inflation_vs_bond(
            benchmark,
            nominal_clean,
            context.curves.as_ref(),
            context.as_of,
        )
    }
}

/// Index ratio calculator for ILB (Rec 05 §5).
///
/// Requires an explicit contractual or settlement reference date via
/// `InflationLinkedBond::index_ratio_reference_date` (decoupled from `as_of`
/// and the fixing-snapshot knowledge cutoff). Observed anchors apply legal
/// issue precision; projected anchors return the unrounded projection ratio.
pub(crate) struct IndexRatioCalculator;

impl MetricCalculator for IndexRatioCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ilb: &InflationLinkedBond = context.instrument_as()?;
        let reference_date = ilb.index_ratio_reference_date.ok_or_else(|| {
            Error::Validation(format!(
                "InflationLinkedBond '{}': index_ratio metric requires an explicit \
                 index_ratio_reference_date (decoupled from valuation as_of / knowledge cut, Rec 05 §5)",
                ilb.id
            ))
        })?;
        ilb.index_ratio_for_metric(reference_date, context.curves.as_ref())
    }
}

/// Calculates inflation convexity for inflation-linked bonds.
///
/// Calculates the **raw dollar second derivative** `d²PV/dπ²` of the bond
/// value with respect to parallel inflation curve shifts (π in decimal) —
/// the `InflationConvexity` MetricId convention shared with the inflation
/// swap producer and consumed by P&L attribution as
/// `½ × InflationConvexity × (Δi_decimal)²` with no P₀ factor. The former
/// `(1/P)`-normalized figure understated ILB inflation convexity P&L by a
/// factor of ~P₀.
///
/// Uses numerical differentiation with 1bp bumps to the inflation curve.
pub(crate) struct InflationConvexityCalculator;

impl MetricCalculator for InflationConvexityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &InflationLinkedBond = context.instrument_as()?;
        let as_of = context.as_of;

        let base_pv = context.base_value.amount();

        // Bump size: 1bp (decimal 0.0001) for numerical convexity
        let bump = ONE_BASIS_POINT;

        let bump_spec_up = BumpSpec::inflation_shift_pct(bump * 100.0); // decimal -> percent
        let curves_up =
            bumped_inflation_market(context.curves.as_ref(), bond, as_of, bump_spec_up)?;
        let pv_up = bond.value(&curves_up, as_of)?.amount();

        let bump_spec_down = BumpSpec::inflation_shift_pct(-bump * 100.0);
        let curves_down =
            bumped_inflation_market(context.curves.as_ref(), bond, as_of, bump_spec_down)?;
        let pv_down = bond.value(&curves_down, as_of)?.amount();

        // InflationConvexity = (PV_up + PV_down - 2×PV_base) / bump²
        // — the raw dollar second derivative d²PV/dπ² ($ per decimal²),
        // matching the inflation swap producer and the attribution consumer
        // (one MetricId = one unit).
        let inflation_convexity = (pv_up + pv_down - 2.0 * base_pv) / (bump * bump);

        Ok(inflation_convexity)
    }
}

/// Real duration calculator for ILB (Rec 05 §2, §3).
///
/// Computes exact analytic `-P'(y) / P(y)` under `ilb.real_yield_convention`
/// without any finite-difference bump step or price floor.
pub(crate) struct RealDurationCalculator;

impl MetricCalculator for RealDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ilb: &InflationLinkedBond = context.instrument_as()?;
        if ilb.real_yield_convention == RealYieldConvention::UkDmo3Month
            && ilb.is_redemption_index_known(context.curves.as_ref())?
        {
            return Err(Error::Validation(format!(
                "InflationLinkedBond '{}': UK DMO 3-month gilt is past its redemption-determining \
                 RPI fixing; post-fixing DMO quotes do not supply a market real duration",
                ilb.id
            )));
        }
        ilb.real_duration(context.as_of)
    }
}

/// Real yield calculator for ILB (Rec 05 §2, §3).
///
/// Honors `ilb.real_yield_convention` and validates UK DMO 3-month pre-fixing
/// eligibility against the active market snapshot.
pub(crate) struct RealYieldCalculator;

impl MetricCalculator for RealYieldCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ilb: &InflationLinkedBond = context.instrument_as()?;
        let clean_price = ilb.quoted_clean_price_pct("Real yield")?;
        match ilb.real_yield_convention {
            RealYieldConvention::Street => {
                if let Some(controls) = ilb.real_yield_solver_controls {
                    ilb.real_yield_with_convention(
                        clean_price,
                        context.as_of,
                        RealYieldConvention::Street,
                        controls,
                    )
                } else {
                    ilb.real_yield(clean_price, context.as_of)
                }
            }
            convention => {
                let controls = ilb.real_yield_solver_controls.ok_or_else(|| {
                    Error::Validation(format!(
                        "InflationLinkedBond '{}': RealYield ({convention:?}) requires explicit \
                         real_yield_solver_controls",
                        ilb.id
                    ))
                })?;
                ilb.real_yield_with_convention_in_market(
                    clean_price,
                    context.as_of,
                    convention,
                    controls,
                    context.curves.as_ref(),
                )
            }
        }
    }
}
