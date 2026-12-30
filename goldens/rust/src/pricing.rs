//! Prices a fixture through the public instrument API.

use crate::schema::{GoldenFixture, Market};
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use std::collections::BTreeMap;

/// Price one instrument envelope with quote-replaying risk enabled.
///
/// # Arguments
///
/// * `instrument_json` - `finstack_quant.instrument/1` envelope as JSON text.
/// * `market` - Market the instrument is valued on.
/// * `as_of` - Valuation date as `YYYY-MM-DD`.
/// * `model` - Pricing model key, such as `discounting`.
/// * `metrics` - Metric names to compute with the price. `npv` is always
///   returned and is not requested.
///
/// # Errors
///
/// Returns the engine's error when the instrument is invalid or cannot be priced.
pub fn price_instrument_from_json(
    instrument_json: &str,
    market: &MarketContext,
    as_of: &str,
    model: &str,
    metrics: &[String],
) -> finstack_quant_core::Result<finstack_quant_valuations::results::ValuationResult> {
    let instrument = parse_boxed_instrument_from_json(instrument_json, None, None)?;
    price_instrument(
        &instrument,
        market,
        as_of,
        model,
        metrics,
        pricing_options(),
    )
}

pub(crate) fn metric_base(metric: &str) -> &str {
    metric.split_once("::").map_or(metric, |(base, _)| base)
}

/// Metrics to request from the pricer, derived from the expected-output keys.
///
/// `npv` is always produced by the pricer and is therefore never requested.
///
/// # Arguments
///
/// * `keys` - Expected metric keys. A bucket such as `dv01::USD-OIS::1y`
///   requests its base metric once.
pub fn requested_metrics<'a>(keys: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut metrics = Vec::new();
    for key in keys {
        let base = metric_base(key);
        if base != "npv" && !metrics.iter().any(|m| m == base) {
            metrics.push(base.to_string());
        }
    }
    metrics
}

/// Build the market of a fixture, calibrating it when the fixture holds quotes.
///
/// # Arguments
///
/// * `market` - Materialized market snapshot or calibration envelope.
///
/// # Errors
///
/// Returns a message when the snapshot does not parse or the envelope does not
/// load or calibrate.
pub fn resolve_market(market: &Market) -> Result<MarketContext, String> {
    match market {
        Market::Snapshot { data } => serde_json::from_value::<MarketContext>(data.clone())
            .map_err(|err| format!("parse market snapshot: {err}")),
        Market::Envelope { envelope } => {
            let bytes = serde_json::to_vec(envelope)
                .map_err(|error| format!("encode market envelope: {error}"))?;
            let (env, _load_report) =
                CalibrationEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
                    .map_err(|error| format!("strictly load market envelope: {error}"))?;
            let result = engine::calibrate(&env).map_err(|error| {
                let plan_id = &env.plan.id;
                let details = error.details();
                format!(
                    "calibrate market envelope for plan '{plan_id}' failed \
                     (stage={:?}, category={}, step={:?}): {}",
                    details.stage, details.category, details.step_id, details.cause,
                )
            })?;
            let plan_id = env.plan.id;
            MarketContext::try_from(result.result.final_market)
                .map_err(|err| format!("rehydrate calibrated market for plan '{plan_id}': {err}"))
        }
    }
}

/// Price a fixture and return the actual value of every expected metric.
///
/// # Arguments
///
/// * `fixture` - Fixture whose `expected` keys select the metrics. Its expected
///   values are never read.
///
/// # Errors
///
/// Returns a message when the market or instrument is invalid, pricing fails or
/// the result lacks a requested metric.
pub fn run_pricing_fixture(fixture: &GoldenFixture) -> Result<BTreeMap<String, f64>, String> {
    let pricing = fixture
        .pricing()
        .ok_or("pricing runner requires a 'pricing' fixture body")?;
    let market = resolve_market(&pricing.market)?;
    let instrument_json = serde_json::to_string(&pricing.instrument)
        .map_err(|err| format!("serialize instrument: {err}"))?;
    let mut actuals = BTreeMap::new();
    // Structured-credit spread risk and stochastic expected loss require
    // distinct requests against the same instrument and calibrated market.
    let mut requests = BTreeMap::<&str, Vec<&String>>::new();
    for metric in fixture.expected.keys() {
        let model = pricing.metric_models.get(metric).unwrap_or(&pricing.model);
        requests.entry(model).or_default().push(metric);
    }
    for (model, keys) in requests {
        let result = price_instrument_from_json(
            &instrument_json,
            &market,
            &fixture.metadata.valuation_date,
            model,
            &requested_metrics(keys.iter().copied()),
        )
        .map_err(|err| format!("price instrument JSON with '{model}': {err}"))?;
        for metric in keys {
            let value = if metric == "npv" {
                result.value.amount()
            } else {
                *result
                    .get_measures()
                    .get(metric.as_str())
                    .ok_or_else(|| format!("result missing metric '{metric}' for '{model}'"))?
            };
            actuals.insert(metric.clone(), value);
        }
    }
    Ok(actuals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::SCHEMA;

    fn pricing_fixture(market: serde_json::Value) -> GoldenFixture {
        let json = serde_json::json!({
            "schema": SCHEMA,
            "metadata": {
                "name": "market_test",
                "domain": "rates.deposit",
                "description": "market resolution test",
                "valuation_date": "2026-04-30",
                "source": "formula",
                "source_detail": "unit test",
                "captured_by": "test",
                "captured_on": "2026-04-30",
                "last_reviewed_by": "test",
                "last_reviewed_on": "2026-04-30",
                "review_interval_months": 6,
                "regen_command": ""
            },
            "kind": "pricing",
            "model": "discounting",
            "market": market,
            "instrument": {},
            "expected": {"npv": 0.0},
            "tolerances": {"npv": {"abs": 0.0}}
        });
        serde_json::from_value(json).expect("parse fixture")
    }

    fn minimal_market() -> serde_json::Value {
        serde_json::json!({
            "schema_version": 1,
            "curves": [],
            "fx": null,
            "surfaces": [],
            "prices": {},
            "series": [],
            "inflation_indices": [],
            "dividends": [],
            "credit_indices": [],
            "fx_delta_vol_surfaces": [],
            "vol_cubes": [],
            "hierarchy": null
        })
    }

    fn minimal_envelope() -> serde_json::Value {
        serde_json::json!({
            "schema": "finstack_quant.calibration/1",
            "plan": {"id": "test_envelope", "quote_sets": {}, "steps": [], "settings": {}}
        })
    }

    #[test]
    fn requested_metrics_derives_from_expected_and_excludes_npv() {
        let json = serde_json::json!({
            "schema": SCHEMA,
            "metadata": {
                "name": "m", "domain": "rates.irs", "description": "d",
                "valuation_date": "2026-04-30", "source": "formula",
                "source_detail": "u", "captured_by": "t", "captured_on": "2026-04-30",
                "last_reviewed_by": "t", "last_reviewed_on": "2026-04-30",
                "review_interval_months": 6, "regen_command": ""
            },
            "kind": "pricing",
            "model": "discounting",
            "market": {"kind": "envelope", "envelope": minimal_envelope()},
            "instrument": {},
            "expected": {"npv": 1.0, "dv01": 1.0, "bucketed_dv01::USD-OIS::1y": 1.0},
            "tolerances": {
                "npv": {"abs": 1.0}, "dv01": {"abs": 1.0},
                "bucketed_dv01::USD-OIS::1y": {"abs": 1.0}
            }
        });
        let fixture: GoldenFixture = serde_json::from_value(json).expect("parse");
        let metrics = requested_metrics(fixture.expected.keys());
        assert_eq!(
            metrics,
            vec!["bucketed_dv01".to_string(), "dv01".to_string()]
        );
    }

    #[test]
    fn resolve_market_snapshot_only() {
        let fixture =
            pricing_fixture(serde_json::json!({"kind": "snapshot", "data": minimal_market()}));
        let pricing = fixture.pricing().expect("pricing body");
        resolve_market(&pricing.market).expect("snapshot resolves");
    }

    #[test]
    fn resolve_market_envelope_only() {
        let fixture = pricing_fixture(
            serde_json::json!({"kind": "envelope", "envelope": minimal_envelope()}),
        );
        let pricing = fixture.pricing().expect("pricing body");
        resolve_market(&pricing.market).expect("envelope resolves through engine::calibrate");
    }
}
