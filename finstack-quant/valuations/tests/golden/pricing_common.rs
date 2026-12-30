//! Shared pricing runner helpers for instrument-level golden fixtures.

use crate::golden::schema::{GoldenFixture, Market};
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use std::collections::BTreeMap;

fn price_instrument_from_json(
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

fn metric_base(metric: &str) -> &str {
    metric.split_once("::").map_or(metric, |(base, _)| base)
}

/// Metrics to request from the pricer, derived from the expected-output keys.
///
/// `npv` is always produced by the pricer and is therefore never requested.
pub(crate) fn requested_metrics<'a>(keys: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut metrics = Vec::new();
    for key in keys {
        let base = metric_base(key);
        if base != "npv" && !metrics.iter().any(|m| m == base) {
            metrics.push(base.to_string());
        }
    }
    metrics
}

pub(crate) fn resolve_market(market: &Market) -> Result<MarketContext, String> {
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

/// Price an instrument fixture that follows the common pricing input contract.
pub(crate) fn run_pricing_fixture(
    fixture: &GoldenFixture,
) -> Result<BTreeMap<String, f64>, String> {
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
    use crate::golden::schema::SCHEMA;
    use finstack_quant_valuations::instruments::PricingOptions;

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

    #[test]
    fn callable_bond_runner_returns_unmodified_instrument_results() {
        let fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/bond/bhccn_10_2032_callable_bloomberg.json"
        ))
        .expect("BHCCN callable bond");
        assert_unmodified_instrument_results(fixture);
    }

    #[test]
    fn fra_runner_returns_unmodified_instrument_results() {
        let paths =
            crate::golden::walk::collect_fixture_paths_under("pricing/bloomberg/fra").unwrap();
        assert!(!paths.is_empty());
        for path in paths {
            let fixture = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_unmodified_instrument_results(fixture);
        }
    }

    #[test]
    fn fra_quote_risk_requires_a_provider_and_matching_market() {
        use finstack_quant_valuations::metrics::{MetricId, ShockBasis};
        use finstack_quant_valuations::pricer::STANDARD;

        let mut fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/fra/usd_fra_2x5_20261216.json"
        ))
        .unwrap();
        let pricing = fixture.pricing().unwrap();
        let trade =
            parse_boxed_instrument_from_json(&pricing.instrument.to_string(), None, None).unwrap();
        let market = resolve_market(&pricing.market).unwrap();
        let registry = STANDARD.metrics();
        for (id, basis) in [
            (MetricId::Pv01, ShockBasis::BasisQuoteDown),
            (MetricId::Dv01, ShockBasis::PrimaryQuoteDown),
            (MetricId::BucketedDv01, ShockBasis::DirectRate),
        ] {
            let declared = registry
                .metric_basis_in_market(&id, trade.as_instrument(), &market)
                .unwrap();
            assert_eq!(declared.shock, basis);
        }
        let error = price_instrument(
            &trade,
            &market,
            &fixture.metadata.valuation_date,
            &pricing.model,
            &["dv01".into()],
            PricingOptions::default(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("no recalibration provider"),
            "{error}"
        );

        let crate::golden::schema::Body::Pricing(pricing) = &mut fixture.body;
        let Market::Snapshot { data } = &mut pricing.market else {
            panic!("expected a market snapshot");
        };
        let curves = data["curves"].as_array_mut().unwrap();
        let term = curves
            .iter_mut()
            .find(|curve| curve["type"] == "forward")
            .unwrap();
        term["short_rate_quotes"]["basis"]["cash_rate"] = serde_json::json!(0.02);
        let error = run_pricing_fixture(&fixture).unwrap_err();
        assert!(error.contains("source factor"), "{error}");
    }

    #[test]
    fn swaption_runner_returns_unmodified_instrument_results() {
        let fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216.json"
        ))
        .expect("SWPM 5% payer");
        assert_unmodified_instrument_results(fixture);
    }

    #[test]
    fn cds_runner_returns_unmodified_instrument_results() {
        for dir in [
            "pricing/bloomberg/cds",
            "pricing/bloomberg/cds_index",
            "pricing/bloomberg/cds_option",
        ] {
            let paths = crate::golden::walk::collect_fixture_paths_under(dir).unwrap();
            assert!(!paths.is_empty(), "no fixtures in {dir}");
            // Keep both full valuations for every ticket. Independent tickets
            // can run concurrently without sharing a market or a solver.
            std::thread::scope(|scope| {
                for group in paths.chunks(paths.len().div_ceil(4)) {
                    scope.spawn(move || {
                        for path in group {
                            let fixture =
                                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                            assert_unmodified_instrument_results(fixture);
                        }
                    });
                }
            });
        }
    }

    fn assert_unmodified_instrument_results(mut fixture: GoldenFixture) {
        // Only the keys may affect dispatch. A target must never enter a calculation.
        for value in fixture.expected.values_mut() {
            *value = f64::NAN;
        }
        let pricing = fixture.pricing().expect("pricing body");
        let direct = price_instrument_from_json(
            &pricing.instrument.to_string(),
            &resolve_market(&pricing.market).expect("calibrated market"),
            &fixture.metadata.valuation_date,
            &pricing.model,
            &requested_metrics(fixture.expected.keys()),
        )
        .expect("standard instrument pricing");
        let actuals = run_pricing_fixture(&fixture).expect("golden pricing");
        for key in fixture.expected.keys() {
            let native = if key == "npv" {
                direct.value.amount()
            } else {
                direct.get_measures()[key.as_str()]
            };
            assert_eq!(actuals[key], native, "{} {key}", fixture.metadata.name);
        }
    }

    /// `ImpliedVol` inverts `market_quotes.quoted_premium`. Each QuantLib fixture
    /// prices on a flat vol surface; setting the premium to the QuantLib NPV must
    /// recover that vol. Both engines share the closed form and agree on NPV to
    /// the fixtures' 1e-7 abs tolerance; dividing by vega (>= 1e3 per unit vol
    /// here) bounds the recovered-sigma error far below the 1e-9 asserted, which
    /// is the Brent solver's residual scale rather than a model tolerance.
    #[test]
    fn implied_vol_recovers_quantlib_vol_from_quoted_premium() {
        const SIGMA_TOLERANCE: f64 = 1e-9;
        for path in [
            "data/pricing/quantlib/equity_option/spx_atm_call_1y_quantlib.json",
            "data/pricing/quantlib/fx_option/eurusd_atm_call_3m_quantlib.json",
            "data/pricing/quantlib/cap_floor/usd_black_caplet_quantlib.json",
            "data/pricing/quantlib/cap_floor/usd_bachelier_floorlet_quantlib.json",
            "data/pricing/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib.json",
            "data/pricing/quantlib/swaption/usd_bachelier_1y1y_payer_swaption_quantlib.json",
        ] {
            let full_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/golden")
                .join(path);
            let fixture: GoldenFixture = serde_json::from_str(
                &std::fs::read_to_string(&full_path).expect("read QuantLib fixture"),
            )
            .expect("parse QuantLib fixture");
            let pricing = fixture.pricing().expect("pricing body");
            let Market::Snapshot { data } = &pricing.market else {
                panic!("{path}: expected a market snapshot");
            };
            let vols: Vec<f64> = data["surfaces"][0]["vols_row_major"]
                .as_array()
                .expect("surface vols")
                .iter()
                .map(|vol| vol.as_f64().expect("numeric vol"))
                .collect();
            let flat_vol = vols[0];
            assert!(
                vols.iter().all(|vol| *vol == flat_vol),
                "{path}: flat surface"
            );
            let market = resolve_market(&pricing.market).expect("market");

            let mut instrument = pricing.instrument.clone();
            instrument["instrument"]["spec"]["instrument_pricing_overrides"] =
                serde_json::json!({"market_quotes": {"quoted_premium": fixture.expected["npv"]}});
            let result = price_instrument_from_json(
                &serde_json::to_string(&instrument).expect("instrument JSON"),
                &market,
                &fixture.metadata.valuation_date,
                &pricing.model,
                &["implied_vol".to_string()],
            )
            .unwrap_or_else(|err| panic!("{path}: {err}"));
            let implied_vol = result.get_measures()["implied_vol"];
            assert!(
                (implied_vol - flat_vol).abs() < SIGMA_TOLERANCE,
                "{path}: implied vol {implied_vol} vs QuantLib input {flat_vol}"
            );
        }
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
    fn ibm_asw_projection_reconstructs_the_captured_stripped_curve() {
        let fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/bond/ibm_eur_2034_callable_bloomberg.json"
        ))
        .expect("parse IBM fixture");
        let market = resolve_market(&fixture.pricing().expect("pricing body").market)
            .expect("resolve IBM market");
        let stripped = market.get_discount("EUR-SWAP-514").expect("captured DFs");
        let projection = market.get_forward("EUR-EURIBOR-6M").expect("projection");
        assert_eq!(projection.base_date(), stripped.base_date());
        // Bloomberg SWYC pillar dates, fixed offline from the captured
        // ACT/365F grid. Let both curves apply their own clocks to each date.
        use time::macros::date;
        let dates = [
            date!(2026 - 05 - 06),
            date!(2026 - 11 - 05),
            date!(2026 - 12 - 07),
            date!(2027 - 01 - 05),
            date!(2027 - 02 - 05),
            date!(2027 - 03 - 05),
            date!(2027 - 04 - 05),
            date!(2027 - 05 - 05),
            date!(2027 - 08 - 05),
            date!(2027 - 11 - 05),
            date!(2028 - 05 - 05),
            date!(2029 - 05 - 05),
            date!(2030 - 05 - 05),
            date!(2031 - 05 - 05),
            date!(2032 - 05 - 05),
            date!(2033 - 05 - 05),
            date!(2034 - 05 - 05),
            date!(2035 - 05 - 05),
            date!(2036 - 05 - 05),
            date!(2037 - 05 - 05),
            date!(2038 - 05 - 05),
            date!(2041 - 06 - 05),
            date!(2046 - 07 - 05),
            date!(2051 - 05 - 05),
            date!(2056 - 05 - 05),
            date!(2066 - 05 - 05),
            date!(2076 - 05 - 05),
        ];
        assert_eq!(dates.len(), stripped.dfs().len());
        for (date, &expected) in dates.into_iter().zip(stripped.dfs()) {
            let actual = projection.df_on_date(date).expect("projection DF");
            assert!(
                (stripped.df_on_date(date).expect("stripped DF") - expected).abs() < 1e-12,
                "{date}"
            );
            assert!(
                (actual - expected).abs() < 1e-12,
                "projection must reproduce captured DF at {date}: {actual} != {expected}"
            );
        }
    }

    #[test]
    fn ibm_asw_matches_bloomberg_without_omitting_accrued_coupon() {
        let fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/bond/ibm_eur_2034_callable_bloomberg.json"
        ))
        .expect("parse IBM fixture");
        let pricing = fixture.pricing().expect("pricing body");
        let market = resolve_market(&pricing.market).expect("resolve IBM market");
        let result = price_instrument_from_json(
            &pricing.instrument.to_string(),
            &market,
            &fixture.metadata.valuation_date,
            &pricing.model,
            &["asw_market".to_string()],
        )
        .expect("price IBM ASW");
        let actual = result.get_measures()["asw_market"];
        let expected = fixture.expected["asw_market"];
        let tolerance = fixture.tolerances["asw_market"]
            .abs
            .expect("source tolerance");
        assert!(
            (actual - expected).abs() <= tolerance,
            "IBM ASW (decimal): {actual} vs {expected} (budget {tolerance})",
        );
    }

    /// The Bloomberg SWPM screenshots behind this fixture show five annual
    /// payments per leg, both legs paying on the same lagged dates and a first
    /// ACT/360 accrual of 365 days. Assert that schedule shape from the
    /// instrument's own cashflow schedule rather than through metric keys.
    #[test]
    fn usd_sofr_swpm_schedule_matches_bloomberg_leg_layout() {
        use finstack_quant_core::cashflow::CFKind;
        use time::macros::date;

        let fixture: GoldenFixture = serde_json::from_str(include_str!(
            "data/pricing/bloomberg/irs/usd_sofr_5y_receive_fixed_swpm.json"
        ))
        .expect("parse SWPM golden fixture");
        let pricing = fixture.pricing().expect("pricing body");
        let market = resolve_market(&pricing.market).expect("resolve fixture market");
        let instrument_json =
            serde_json::to_string(&pricing.instrument).expect("serialize instrument");
        let instrument =
            parse_boxed_instrument_from_json(&instrument_json, None, None).expect("parse swap");
        let as_of = finstack_quant_core::dates::parse_iso_date(&fixture.metadata.valuation_date)
            .expect("fixture valuation date");

        let schedule = instrument
            .as_instrument()
            .cashflow_schedule(&market, as_of)
            .expect("swap cashflow schedule");
        let (mut floating, mut fixed): (Vec<_>, Vec<_>) = schedule
            .get_flows()
            .iter()
            .partition(|flow| matches!(flow.get_kind(), CFKind::Floating));
        fixed.sort_by_key(|flow| flow.get_date());
        floating.sort_by_key(|flow| flow.get_date());

        for (leg, flows) in [("fixed", &fixed), ("floating", &floating)] {
            assert_eq!(flows.len(), 5, "{leg} leg payment count");
            assert_eq!(
                flows[0].get_date(),
                date!(2027 - 05 - 06),
                "{leg} first payment"
            );
            assert_eq!(
                flows[4].get_date(),
                date!(2031 - 05 - 07),
                "{leg} last payment"
            );
            assert!(
                (flows[0].get_accrual_factor() - 1.013_888_888_888_888_8).abs() < 1e-12,
                "{leg} first accrual factor {}",
                flows[0].get_accrual_factor()
            );
        }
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
