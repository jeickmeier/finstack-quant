//! Metric registration and calculators.

use crate::ndf::Ndf;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};

/// Register all NDF metrics with the registry.
pub(crate) fn register_ndf_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Ndf,
        metrics: [
            (Fx01, NdfFx01Calculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }
    Ok(())
}

/// State-scoped NDF FX01 calculator honoring `market.get_information_date(as_of)`.
///
/// Returns zero once the NDF is settled or its fixing is known under the active
/// information cut, without requiring an inactive FX matrix. While pending,
/// applies symmetric ±1% shocks in settlement-per-base economics to the active
/// projection source (`quoted_forward` > `quoted_spot` > `FxMatrix`).
struct NdfFx01Calculator;

impl NdfFx01Calculator {
    const BUMP_PCT: f64 = 1.0;
}

impl MetricCalculator for NdfFx01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let ndf: &Ndf = context.instrument_as()?;
        let as_of = context.as_of;
        let market = std::sync::Arc::clone(&context.curves);

        if !crate::market_inputs::cashflow_payable(ndf.payment_status, ndf.maturity, as_of)?
            || ndf.is_fixed_at(&market, as_of)
        {
            return Ok(0.0);
        }

        let rel = Self::BUMP_PCT / 100.0;
        let (pv_up, pv_dn) = match (ndf.bump_quote_override(rel), ndf.bump_quote_override(-rel)) {
            (Some(up), Some(dn)) => (
                context.reprice_instrument_raw(&up, &market, as_of)?,
                context.reprice_instrument_raw(&dn, &market, as_of)?,
            ),
            _ => {
                let make_bump = |pct: f64| {
                    vec![MarketBump::FxPct {
                        base: ndf.base_currency,
                        quote: ndf.settlement_currency,
                        pct,
                        as_of,
                        policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
                    }]
                };
                let market_up = market.bump(make_bump(Self::BUMP_PCT))?;
                let market_dn = market.bump(make_bump(-Self::BUMP_PCT))?;
                (
                    context.reprice_raw(&market_up, as_of)?,
                    context.reprice_raw(&market_dn, as_of)?,
                )
            }
        };

        let fx01 = (pv_up - pv_dn) / 2.0;
        if !pv_up.is_finite() || !pv_dn.is_finite() || !fx01.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF FX01 produced non-finite result: pv_up={pv_up}, pv_dn={pv_dn}, fx01={fx01}"
            )));
        }
        Ok(fx01)
    }
}
