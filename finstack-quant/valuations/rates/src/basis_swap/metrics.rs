//! Basis swap specific metrics.
//!
//! Provides calculators for leg present values, discounted accrual sums (annuities),
//! DV01s, and par spread calculations for basis swap instruments.

use crate::basis_swap::types::BasisSwap;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry,
};
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Registers all basis swap metrics in the standard metric registry.
///
/// This function adds the basis swap specific metric calculators to the provided
/// registry, making them available for use in valuation calculations.
///
/// # Arguments
/// * `registry` — The metric registry to register the calculators with
pub(crate) fn register_basis_swap_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::BasisSwap,
        metrics: [
            // Leg-specific metrics with primary/reference constructors.
            (AnnuityPrimary, AnnuityCalculator::primary()),
            (AnnuityReference, AnnuityCalculator::reference()),
            (PvPrimary, PvCalculator::primary()),
            (PvReference, PvCalculator::reference()),
            // Combined DV01 sums every curve (discount, primary forward, reference
            // forward); per-curve risk is reported separately as `pv01::{curve}`
            // (matching IRS and XCCY).
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (Pv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_per_curve()
                .with_series_id(MetricId::Pv01))),
            (BasisParSpread, ParSpreadCalculator),
            (IncrementalParSpread, IncrementalParSpreadCalculator),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }
    Ok(())
}

/// Calculator for the discounted accrual sum (annuity) of a basis swap leg.
///
/// The annuity represents the sum of discounted year fractions for a leg,
/// which is used in DV01 calculations and par spread computations.
///
/// See unit tests and `examples/` for usage.
pub(crate) struct AnnuityCalculator {
    /// Whether this calculator is for the primary leg (true) or reference leg (false).
    pub(crate) is_primary: bool,
}

impl AnnuityCalculator {
    /// Creates a calculator for the primary leg.
    pub(crate) const fn primary() -> Self {
        Self { is_primary: true }
    }

    /// Creates a calculator for the reference leg.
    pub(crate) const fn reference() -> Self {
        Self { is_primary: false }
    }
}

impl MetricCalculator for AnnuityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<BasisSwap>()?;
        let curves = std::sync::Arc::clone(&context.curves);

        let leg = if self.is_primary {
            &swap.primary_leg
        } else {
            &swap.reference_leg
        };

        swap.annuity_for_leg(leg, curves.as_ref(), context.as_of)
    }
}

/// Calculator for the present value of a basis swap leg.
///
/// This calculator computes the present value of either the primary or reference
/// leg of a basis swap, including the spread and forward rate components.
///
/// See unit tests and `examples/` for usage.
pub(crate) struct PvCalculator {
    /// Whether this calculator is for the primary leg (true) or reference leg (false).
    pub(crate) is_primary: bool,
}

impl PvCalculator {
    /// Creates a calculator for the primary leg.
    pub(crate) const fn primary() -> Self {
        Self { is_primary: true }
    }

    /// Creates a calculator for the reference leg.
    pub(crate) const fn reference() -> Self {
        Self { is_primary: false }
    }
}

impl MetricCalculator for PvCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let swap = context.instrument_as::<BasisSwap>()?;
        let curves = std::sync::Arc::clone(&context.curves);
        let as_of = context.as_of;

        let leg = if self.is_primary {
            &swap.primary_leg
        } else {
            &swap.reference_leg
        };

        let pv = swap.pv_float_leg(leg, curves.as_ref(), as_of)?;
        Ok(pv.amount())
    }
}

/// Calculator for the **absolute** par spread on the primary leg that sets NPV to zero.
///
/// # Output Interpretation
///
/// The par spread is the spread that would make the basis swap have zero net present value,
/// calculated by solving for the spread that equates the present values of both legs.
///
/// **Important**: This calculator returns the **absolute** par spread (what the spread should be
/// for zero NPV), not the **incremental** spread needed from the current position.
///
/// # Example
///
/// If a swap has:
/// - Current primary leg spread: 5bp
/// - Computed par spread: 8bp
///
/// The swap is **out of the money** by 3bp × annuity × notional. To close the position
/// at fair value, an additional 3bp would be required (use [`IncrementalParSpreadCalculator`]
/// for this calculation).
///
/// # Formula
///
/// ```text
/// par_spread = (PV_reference - PV_primary_no_spread) / (notional × annuity)
/// ```
///
/// Where `PV_primary_no_spread` is the primary leg PV with zero spread.
///
/// # Output Units
///
/// Returns the par spread in **basis points** (e.g., 5.0 for 5bp).
///
/// See unit tests and `examples/` for usage.
pub(crate) struct ParSpreadCalculator;

/// Calculator for the **incremental** par spread from the current spread position.
///
/// # Output Interpretation
///
/// Returns the additional spread (in basis points) needed on top of the current spread
/// to bring the basis swap NPV to zero. This is useful for:
/// - Understanding how far out of the money a position is
/// - Calculating unwind costs
/// - Hedge ratio adjustments
///
/// # Formula
///
/// ```text
/// incremental_par_spread = absolute_par_spread - current_spread
/// ```
///
/// # Example
///
/// If a swap has:
/// - Current primary leg spread: 5bp
/// - Computed absolute par spread: 8bp
/// - **Incremental par spread: 3bp**
///
/// This means the position would require 3bp additional spread to be at par.
///
/// # Sign Convention
///
/// - **Positive**: Current spread is below par (primary leg receiver is losing)
/// - **Negative**: Current spread is above par (primary leg receiver is gaining)
/// - **Zero**: Swap is at par
///
/// # Output Units
///
/// Returns the incremental spread in **basis points** (e.g., 3.0 for 3bp).
pub(crate) struct IncrementalParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::AnnuityPrimary]
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        // Retrieve the pre-computed annuity dependency; fail if missing to avoid silent errors
        let annuity = context
            .computed
            .get(&MetricId::AnnuityPrimary)
            .copied()
            .ok_or_else(|| {
                Error::Validation(
                    "BasisParSpread requires AnnuityPrimary dependency to be computed first"
                        .to_string(),
                )
            })?;

        if !annuity.is_finite() || annuity == 0.0 {
            return Err(Error::Validation(format!(
                "Cannot compute par spread: annuity ({annuity:.2e}) must be finite and non-zero"
            )));
        }

        let swap = context.instrument_as::<BasisSwap>()?;

        let notional = swap.notional.amount();
        if !notional.is_finite() || notional == 0.0 {
            return Err(Error::Validation(format!(
                "Cannot compute par spread: notional ({notional}) must be finite and non-zero"
            )));
        }

        let curves = std::sync::Arc::clone(&context.curves);
        let as_of = context.as_of;

        // PV of reference leg
        let pv_ref = swap
            .pv_float_leg(&swap.reference_leg, curves.as_ref(), as_of)?
            .amount();

        // Solve for this same contract: only the quoted spread changes.
        let mut primary_leg_no_spread = swap.primary_leg.clone();
        primary_leg_no_spread.spread_bp = rust_decimal::Decimal::ZERO;
        let pv_primary_no_spread = swap
            .pv_float_leg(&primary_leg_no_spread, curves.as_ref(), as_of)?
            .amount();

        // Solve for s (decimal). Convert to bp.
        // Formula: par_spread = (PV_reference - PV_primary_no_spread) / (notional × annuity)
        let denom = finstack_quant_core::validation::require_finite_f64(
            notional * annuity,
            "BasisSwap par_spread denominator",
        )?;
        if denom == 0.0 {
            return Err(Error::Validation(
                "Cannot compute par spread: notional × annuity underflowed to zero".to_string(),
            ));
        }
        let s_decimal = (pv_ref - pv_primary_no_spread) / denom;
        let par_spread_bp = finstack_quant_core::validation::require_finite_f64(
            s_decimal * 1e4,
            "BasisSwap par_spread_bp",
        )?;

        // Verify the represented replacement par spread by repricing on the same cash basis.
        let mut primary_at_par = swap.primary_leg.clone();
        primary_at_par.spread_bp = finstack_quant_core::decimal::f64_to_decimal(par_spread_bp)?;
        let pv_primary_at_par = swap
            .pv_float_leg(&primary_at_par, curves.as_ref(), as_of)?
            .amount();
        let residual = pv_primary_at_par - pv_ref;
        let scale = notional.abs().max(1.0);
        if !residual.is_finite() || residual.abs() > 1e-8 * scale {
            return Err(Error::Validation(format!(
                "BasisSwap '{}' par_spread {par_spread_bp} bp failed repricing residual check: {residual}",
                swap.id
            )));
        }

        Ok(par_spread_bp)
    }
}

impl MetricCalculator for IncrementalParSpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        // Depends on the absolute par spread being computed first
        &[MetricId::BasisParSpread]
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        // Retrieve the pre-computed absolute par spread
        let absolute_par_spread_bp = context
            .computed
            .get(&MetricId::BasisParSpread)
            .copied()
            .ok_or_else(|| {
                Error::Validation(
                    "IncrementalParSpread requires BasisParSpread dependency to be computed first"
                        .to_string(),
                )
            })?;

        let swap = context.instrument_as::<BasisSwap>()?;

        // Current spread in bp (convert Decimal to f64 at arithmetic boundary)
        let current_spread_bp = swap.primary_leg.spread_bp.as_f64();

        // Incremental = absolute par spread - current spread
        Ok(absolute_par_spread_bp - current_spread_bp)
    }
}
