//! Metric registration and calculators.

use crate::cds_option::CdsOption;
use crate::cds_option::bloomberg_quadrature;
use crate::cds_option::pricer;
use crate::cds_option::pricer::resolve_sigma;
use crate::cds_option::pricer::synthetic_underlying_cds;
use crate::constants::bloomberg_cdso;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    GenericThetaAny, theta_period,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry,
};

/// Per-deal CS01 conventions for `CdsOption`.
///
/// Drives the generic credit CS01 calculator
/// ([`crate::cs01::CreditParallelCs01`]). The CDS
/// option does not carry its own doc clause / valuation convention; CS01 is a
/// quote-spread risk measured against the *synthetic underlying CDS*, so the
/// conventions are read off `synthetic_underlying_cds`.
///
/// `cs01_precheck` short-circuits CS01 to `0.0` once the option has expired
/// (no spread risk remains). Before expiry, standard CS01 requires a lossless
/// hazard calibration recipe and measures a par-spread bump with hazard
/// re-bootstrap. Directly specified hazard curves are rejected rather than
/// silently interpreted as quote-spread risk.
///
impl crate::cs01::CdsCs01Conventions for crate::cds_option::CdsOption {
    fn cs01_bootstrap_convention(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(
        finstack_quant_valuations_core::market::conventions::ids::CdsDocClause,
        finstack_quant_valuations_core::market::conventions::CdsValuationConvention,
    )> {
        // CS01 is a quote-spread risk measured against the synthetic
        // underlying CDS; its doc clause and valuation convention drive the
        // hazard re-bootstrap.
        let synthetic = crate::cds_option::pricer::synthetic_underlying_cds(self, as_of)?;
        Ok((
            crate::cds::metrics::market_doc_clause(&synthetic),
            synthetic.valuation_convention,
        ))
    }

    fn cs01_precheck(
        &self,
        context: &finstack_quant_valuations_core::metrics::MetricContext,
        _hazard_id: &finstack_quant_core::types::CurveId,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let as_of = context.as_of;
        pricer::ensure_valuation_not_after_expiry(self, as_of)?;
        if as_of >= self.expiry {
            tracing::debug!(
                instrument_id = %self.id,
                as_of = %as_of,
                expiry = %self.expiry,
                "CDS Option CS01: Cash-settled option at expiry, returning 0.0"
            );
            return Ok(Some(0.0));
        }

        // The shared standard-CS01 engine enforces the lossless replay-recipe
        // requirement for live options.
        Ok(None)
    }
}

/// Register all CDS Option metrics with the registry
pub(crate) fn register_cds_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CdsOption,
        metrics: [
            (Delta, super::delta::DeltaCalculator),
            (Gamma, super::gamma::GammaCalculator),
            (Vega, VegaCalculator),
            (Cs01, crate::cs01::CreditParallelCs01::<
                crate::cds_option::CdsOption,
            >::default()),
            (BucketedCs01, crate::cs01::CreditBucketedCs01::<
                crate::cds_option::CdsOption,
            >::default()),
            (Dv01, super::dv01::CdsOptionDv01Calculator(false)),
            // CDSO shortens only the integrand's maturity by 1/365.25.
            // A calendar-date roll has a different financial basis.
            (Theta, ThetaCalculator, PositionOnly),
            (ParSpread, ParSpreadCalculator),
            (ImpliedVol, ImpliedVolCalculator),
            (BucketedDv01, super::dv01::CdsOptionDv01Calculator(true)),
            // Recovery01 (custom metric - recovery rate sensitivity)
            (Recovery01, super::recovery01::Recovery01Calculator),
        ]
    }
    Ok(())
}

/// Implied volatility metric for credit options on CDS spreads.
///
/// Computes the Black-on-spreads implied volatility that matches the observed
/// option premium in `instrument_pricing_overrides.market_quotes.quoted_premium`
/// using the CDS option pricer and core math solvers (HybridSolver).
pub(crate) struct ImpliedVolCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for ImpliedVolCalculator {
    fn calculate(
        &self,
        context: &mut finstack_quant_valuations_core::metrics::MetricContext,
    ) -> finstack_quant_core::Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        let target_price = option
            .instrument_pricing_overrides
            .market_quotes
            .required_quoted_premium()?;
        option.implied_vol(&context.curves, context.as_of, target_price, None)
    }
}

/// Black forward CDS spread in basis points.
pub(crate) struct ParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        pricer::forward_spread_bp(option, &context.curves, context.as_of)
    }
}

/// Daily CDSO theta shortens only the exercise clock. Other requested
/// horizons require the market-held calendar roll.
pub(crate) struct ThetaCalculator;

impl MetricCalculator for ThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        if theta_period(context) != Tenor::daily() {
            return GenericThetaAny.calculate(context);
        }
        let option: &CdsOption = context.instrument_as()?;
        let theta = pricer::theta(option, &context.curves, context.as_of)?;
        // A CDSO day removes 1/365.25 from an ACT/365F exercise clock.
        // Calendar time, the settlement state and every cash date stay fixed.
        let days = if context.as_of < option.expiry {
            bloomberg_cdso::G_DAYS_IN_YEAR / bloomberg_cdso::THETA_DAYS_IN_YEAR
        } else {
            0.0
        };
        context.computed.insert(MetricId::ThetaCarry, 0.0);
        context.computed.insert(MetricId::ThetaRollDown, theta);
        context.computed.insert(MetricId::ThetaPeriodDays, days);
        Ok(theta)
    }
}

pub(super) const VEGA_VOL_BUMP: f64 = 0.01;

/// Vega calculator for credit options on CDS spreads.
///
/// Vega(1%) is the change in option premium for a `+0.01` (one absolute
/// percentage point) shift in the lognormal spread volatility, computed
/// as a one-sided forward difference through the canonical Bloomberg
/// CDSO numerical-quadrature pricer (DOCS 2055833 §2.5).
pub(crate) struct VegaCalculator;

impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        vega(option, &context.curves, context.as_of)
    }
}

/// Bloomberg CDSO Vega(1%) — one-sided forward difference of the
/// canonical Bloomberg quadrature NPV on a `+0.01` lognormal-vol bump.
pub(crate) fn vega(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    pricer::ensure_valuation_not_after_expiry(option, as_of)?;
    if option.expiry <= as_of {
        return Ok(0.0);
    }
    let base_sigma = resolve_sigma(option, curves, as_of)?;
    let bumped_sigma = base_sigma + VEGA_VOL_BUMP;
    if bumped_sigma > super::super::types::MAX_IMPLIED_VOL {
        return Err(finstack_quant_core::Error::Validation(format!(
            "vega bump pushes implied vol above ceiling: base={base_sigma} bumped={bumped_sigma}"
        )));
    }
    let cds = synthetic_underlying_cds(option, as_of)?;
    let pv_base = bloomberg_quadrature::npv(option, &cds, curves, base_sigma, as_of)?.amount();
    let pv_bumped = bloomberg_quadrature::npv(option, &cds, curves, bumped_sigma, as_of)?.amount();
    Ok(pv_bumped - pv_base)
}
