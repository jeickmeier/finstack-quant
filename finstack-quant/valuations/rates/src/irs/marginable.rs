//! `Marginable` implementation for [`InterestRateSwap`].

use super::InterestRateSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::margin::netting_set_id_from_spec;
use finstack_quant_valuations_core::margin::split_ir_tenor;

/// Repriced key-rate DV01 `(tenor_years, dv01)` of `instrument` across every
/// curve in `curve_ids`, from the bucketed-DV01 metric.
///
/// # Errors
///
/// Propagates the pricing error (for example a missing curve) and fails when
/// pricing produced no bucket for any of the curves.
fn repriced_bucketed_dv01(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    curve_ids: &[finstack_quant_core::types::CurveId],
) -> Result<Vec<(f64, f64)>> {
    let result = instrument.price_with_metrics(
        market,
        as_of,
        &[finstack_quant_valuations_core::metrics::MetricId::BucketedDv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    )?;
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for curve_id in curve_ids {
        for (&tenor, label) in finstack_quant_valuations_core::metrics::STANDARD_BUCKETS_YEARS
            .iter()
            .zip(finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS.iter())
        {
            let key = finstack_quant_valuations_core::metrics::MetricId::composite(
                &finstack_quant_valuations_core::metrics::MetricId::BucketedDv01,
                &[curve_id.as_str(), label],
            );
            if let Some(&dv01) = result.get_measures().get(key.as_str()) {
                out.push((tenor, dv01));
            } else {
                missing.push(key.as_str().to_string());
            }
        }
    }
    if out.is_empty() || !missing.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "SIMM IR delta for '{}': incomplete bucketed DV01 on rate curves (missing {} bucket(s): {})",
            instrument.id(),
            missing.len(),
            missing
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    Ok(out)
}

impl Marginable for InterestRateSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().map(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.notional.currency();
        let mut sens = SimmSensitivities::new(currency);

        let days_to_maturity = (self.float_leg.end - as_of).whole_days().max(0) as f64;
        if days_to_maturity / CALENDAR_DAYS_PER_YEAR <= 0.0 {
            return Ok(sens);
        }

        // Repriced per-tenor (key-rate) DV01 across every rate curve the swap
        // depends on. The sign already reflects the swap's `side`. A pricing
        // failure (missing curve) is an error: there is no proxy fallback, so
        // portfolio margin degrades the position instead of reporting a
        // duration-based estimate as SIMM delta.
        let deps = self.market_dependencies()?;
        let mut rate_curves: Vec<finstack_quant_core::types::CurveId> = deps
            .curves
            .discount_curves
            .iter()
            .chain(deps.curves.forward_curves.iter())
            .cloned()
            .collect();
        rate_curves.sort();
        rate_curves.dedup();

        let mut bucket_totals: std::collections::BTreeMap<&'static str, f64> =
            std::collections::BTreeMap::new();
        for (tenor, dv01) in repriced_bucketed_dv01(self, market, as_of, &rate_curves)? {
            for (vertex, weight) in split_ir_tenor(tenor)? {
                if weight > 0.0 {
                    *bucket_totals.entry(vertex).or_insert(0.0) += weight * dv01;
                }
            }
        }
        for (bucket, dv01) in bucket_totals {
            sens.add_ir_delta(currency, bucket, dv01);
        }
        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        Instrument::value(self, market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}
