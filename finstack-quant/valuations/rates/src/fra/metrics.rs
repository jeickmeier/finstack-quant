//! FRA quote risk and direct curve sensitivities. Market-quote replay is
//! explicit opt-in via `ForwardRateAgreement::use_quote_replay`. When enabled
//! with short-rate quotes, PV01 moves the separate term cash and basis quotes
//! (BR01), while DV01 and gamma move primary quotes and refit projection.
//! All `dv01` and `pv01` signs report the PV change for a **+1 bp** rate
//! increase. Forward PV01 and bucketed DV01 always describe direct curve shifts.

use crate::fra::ForwardRateAgreement;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricRegistry, ShockBasis,
};
use finstack_quant_valuations_core::metrics::{
    sensitivities::bump_config, sensitivity_central_diff,
};
use finstack_quant_valuations_core::recalibration::{
    RateMarketRecalibrationRequest, ShortRateAxis,
};
use std::sync::Arc;

/// Registers all FRA metrics to a registry.
///
/// Each metric is registered with the "FRA" instrument type to ensure
/// proper applicability filtering.
pub(crate) fn register_fra_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    // Standard metrics using macro
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Fra,
        metrics: [
            (Dv01, FraRisk::Combined),
            (Pv01, FraRisk::Basis),
            (Gamma, FraRisk::Gamma),
            (ForwardPv01, FraRisk::Projection),
            (ParRate, FraParRateCalculator),
            (BucketedDv01, FraRisk::Bucketed),
        ]
    }
    Ok(())
}

enum FraRisk {
    Projection,
    Basis,
    Combined,
    Gamma,
    Bucketed,
}

impl FraRisk {
    fn quote_axis(
        &self,
        fra: &ForwardRateAgreement,
        market: &MarketContext,
    ) -> Result<Option<ShortRateAxis>> {
        if !fra.use_quote_replay || matches!(self, Self::Projection | Self::Bucketed) {
            return Ok(None);
        }
        let forward = market.get_forward(&fra.forward_curve_id)?;
        let quotes = forward.short_rate_quotes().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "FRA '{}' has use_quote_replay=true but forward curve '{}' carries no short_rate_quotes",
                fra.id, fra.forward_curve_id
            ))
        })?;
        match self {
            Self::Combined | Self::Gamma => Ok(Some(ShortRateAxis::Primary)),
            Self::Basis if quotes.basis.is_some() => Ok(Some(ShortRateAxis::Basis)),
            // Per 02-fra.md §§144-147, single-curve FRAs with `use_quote_replay=true`
            // carry primary short-rate quotes for `dv01`/`gamma` without a separate
            // basis curve quote; `pv01` then uses direct `ShockBasis::ForwardRate`.
            Self::Basis | Self::Projection | Self::Bucketed => Ok(None),
        }
    }

    fn quoted(
        &self,
        context: &MetricContext,
        fra: &ForwardRateAgreement,
        axis: ShortRateAxis,
    ) -> Result<f64> {
        let forward = context.curves.get_forward(&fra.forward_curve_id)?;
        if forward
            .short_rate_quotes()
            .is_some_and(|q| q.currency != fra.notional.currency())
        {
            return Err(finstack_quant_core::Error::Validation(
                "short rate quote currency differs from FRA notional".into(),
            ));
        }
        let reprice = |bump_bp| {
            let request = RateMarketRecalibrationRequest::ShortRate {
                market: Arc::clone(&context.curves),
                discount_curve_id: fra.discount_curve_id.clone(),
                forward_curve_id: fra.forward_curve_id.clone(),
                axis,
                bump_bp,
            };
            let market =
                crate::rate_recalibration::rebuild_rate_market(context, request, "FRA quote risk")?;
            context.reprice_raw(&market, context.as_of)
        };
        let h = bump_config::resolve(context)?.rate_bump_bp;
        let (up, down) = (reprice(h)?, reprice(-h)?);
        if matches!(self, Self::Gamma) {
            return curvature(reprice(0.0)?, up, down, h);
        }
        // Unified sign convention (Decision #8B): signed PV change per +1 bp rate increase.
        sensitivity_central_diff(up, down, h)
    }
}

fn curvature(center: f64, up: f64, down: f64, h: f64) -> Result<f64> {
    finstack_quant_core::validation::require_finite_f64(
        ((up - center) + (down - center)) / (h * h),
        "FRA gamma",
    )
}

impl MetricCalculator for FraRisk {
    fn rate_shock_basis(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
    ) -> Option<ShockBasis> {
        let fra = instrument.as_any().downcast_ref::<ForwardRateAgreement>()?;
        let has_basis_quote = market
            .curve(&fra.forward_curve_id)
            .and_then(|c| c.forward())
            .and_then(|f| f.short_rate_quotes())
            .is_some_and(|q| q.basis.is_some());
        Some(match self {
            Self::Combined | Self::Gamma if fra.use_quote_replay => ShockBasis::RateQuote,
            Self::Basis if fra.use_quote_replay && has_basis_quote => ShockBasis::RateQuote,
            Self::Projection | Self::Bucketed | Self::Basis => ShockBasis::ForwardRate,
            Self::Combined | Self::Gamma => ShockBasis::DirectRate,
        })
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let fra: &ForwardRateAgreement = context.instrument_as()?;
        fra.validate()?;
        if context.as_of >= fra.start_date {
            return Ok(0.0);
        }
        let projected =
            fra.is_projected(&context.curves, context.as_of, fra.resolved_fixing_date()?)?;
        if !projected && matches!(self, Self::Projection | Self::Basis) {
            return Ok(0.0);
        }
        if let Some(axis) = self.quote_axis(fra, &context.curves)? {
            return self.quoted(context, fra, axis);
        }

        // For markets supplied as factors, bump active curves directly.
        // After publication only discount risk survives.
        let config = match (self, projected) {
            (Self::Projection | Self::Basis, _) => Dv01CalculatorConfig::parallel_forward_only(),
            (Self::Combined | Self::Gamma, false) => Dv01CalculatorConfig::parallel_discount_only(),
            (Self::Combined | Self::Gamma, true) => Dv01CalculatorConfig::parallel_combined(),
            (Self::Bucketed, false) => Dv01CalculatorConfig::triangular_discount_only(),
            (Self::Bucketed, true) => Dv01CalculatorConfig::triangular_key_rate(),
        };
        let direct =
            UnifiedDv01Calculator::new(config).with_last_exposure(fra.start_date, fra.maturity);
        if matches!(self, Self::Gamma) {
            let h = bump_config::resolve(context)?.rate_bump_bp;
            let curves = direct.collect_curves(fra, &context.curves)?;
            let (up, down) = direct.parallel_prices(context, &curves, h)?;
            let center = context.reprice_raw(&context.curves, context.as_of)?;
            return curvature(center, up, down, h);
        }
        direct.calculate(context)
    }
}

/// Par rate for FRAs (fixed rate that zeroes PV).
///
/// Computes the fixed rate that makes the FRA's PV zero under current curves.
/// For standard FRA settlement-at-start conventions and consistent curves,
/// this equals the forward rate over the period:
///
/// par_rate = (projection_df(start) / projection_df(end) - 1) / index_accrual
///
/// Discount-factor time mapping uses the forward curve's own day count and base
/// date. Annualization uses the FRA's contractual index day count.
pub(crate) struct FraParRateCalculator;

impl MetricCalculator for FraParRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let fra: &ForwardRateAgreement = context.instrument_as()?;

        fra.par_rate(&context.curves, context.as_of)
    }
}
