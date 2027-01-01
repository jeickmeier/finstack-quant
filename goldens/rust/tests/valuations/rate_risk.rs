//! Bonds, swaps, swaptions and American futures options against QuantLib.
//!
//! `generate_rate_risk.py` and `generate_future_option_american.py`, beside the
//! data, write the fixtures.

use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::pricing::price_instrument_from_json;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use finstack_quant_valuations::pricer::parse_boxed_instrument_from_json;
use finstack_quant_valuations::results::ValuationResult;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RateCase {
    instrument: Value,
    pv: f64,
    dv01: f64,
    bucketed_dv01: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SwaptionCase {
    instrument: Value,
    annuity: f64,
    forward: f64,
    pv: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionCase {
    steps: u32,
    pv: f64,
    delta: Option<f64>,
}

struct Suite<T> {
    golden: GoldenSuite<T>,
    market: MarketContext,
    as_of: String,
}

impl<T: DeserializeOwned> Suite<T> {
    fn load(name: &str, cases: usize) -> Self {
        let golden: GoldenSuite<T> =
            load_suite_from_path(data_path(&format!("valuations/{name}.json")))
                .expect("golden suite");
        assert_eq!(golden.meta.suite_id, name);
        assert_eq!(golden.cases.len(), cases);
        Self {
            market: serde_json::from_value(golden.meta.extra["market"].clone())
                .expect("market snapshot"),
            as_of: serde_json::from_value(golden.meta.extra["as_of"].clone())
                .expect("valuation date"),
            golden,
        }
    }

    fn price(&self, instrument: &Value, model: &str, metrics: &[&str]) -> ValuationResult {
        let metrics: Vec<String> = metrics.iter().copied().map(String::from).collect();
        price_instrument_from_json(
            &instrument.to_string(),
            &self.market,
            &self.as_of,
            model,
            &metrics,
        )
        .expect("valuation")
    }
}

fn check(label: &str, actual: f64, expected: f64, tolerance: &Value) {
    let tolerance = tolerance.as_f64().expect("recorded tolerance");
    assert!(
        (actual - expected).abs() <= tolerance,
        "{label}: {actual}, expected {expected}"
    );
}

#[test]
fn bond_and_swap_rate_risk_match_quantlib() {
    let suite = Suite::<RateCase>::load("rate_risk", 8);
    let tolerance = &suite.golden.meta.extra["tolerance"];
    for case in &suite.golden.cases {
        let result = suite.price(&case.instrument, "discounting", &["dv01", "bucketed_dv01"]);
        let id = result.instrument_id.as_str();
        check(id, result.value.amount(), case.pv, tolerance);
        for (metric, expected) in [("dv01", case.dv01), ("bucketed_dv01", case.bucketed_dv01)] {
            let actual = result.get_measures()[metric];
            check(&format!("{id} {metric}"), actual, expected, tolerance);
        }
    }
}

#[test]
fn swaptions_on_two_sloped_curves_match_quantlib() {
    let suite = Suite::<RateCase>::load("rate_risk", 8);
    let extra = &suite.golden.meta.extra;
    let cases: Vec<SwaptionCase> =
        serde_json::from_value(extra["swaptions"].clone()).expect("swaption cases");
    assert_eq!(cases.len(), 2);
    let as_of = parse_iso_date(&suite.as_of).expect("valuation date");
    let discount = suite
        .market
        .get_discounting("USD-OIS")
        .expect("discount curve");
    for case in &cases {
        let trade = parse_boxed_instrument_from_json(&case.instrument.to_string(), None, None)
            .expect("swaption instrument");
        let option = trade
            .as_instrument()
            .as_any()
            .downcast_ref::<Swaption>()
            .expect("European swaption");
        let id = option.id.as_str();
        let annuity = option
            .swap_annuity(discount.as_ref(), as_of)
            .expect("annuity");
        let forward = option
            .forward_swap_rate(&suite.market, as_of)
            .expect("forward swap rate");
        let value = suite.price(&case.instrument, "black76", &[]).value.amount();
        let rate_tolerance = &extra["swaption_rate_tolerance"];
        check(
            &format!("{id} annuity"),
            annuity,
            case.annuity,
            rate_tolerance,
        );
        check(
            &format!("{id} forward"),
            forward,
            case.forward,
            rate_tolerance,
        );
        check(id, value, case.pv, &extra["tolerance"]);
    }
}

#[test]
fn american_future_option_matches_quantlib() {
    let suite = Suite::<OptionCase>::load("future_option_american", 3);
    let extra = &suite.golden.meta.extra;
    let tolerance = &extra["tolerance"];
    for case in &suite.golden.cases {
        let mut instrument = extra["instrument"].clone();
        instrument["instrument"]["spec"]["instrument_pricing_overrides"]["model_config"]["tree_steps"] =
            case.steps.into();
        let metrics: &[&str] = if case.delta.is_some() {
            &["delta"]
        } else {
            &[]
        };
        let result = suite.price(&instrument, "discounting", metrics);
        let label = format!("{} steps", case.steps);
        check(&label, result.value.amount(), case.pv, &tolerance["pv"]);
        if let Some(expected) = case.delta {
            let actual = result.get_measures()["delta"];
            check(
                &format!("{label} delta"),
                actual,
                expected,
                &tolerance["delta"],
            );
        }
    }
}
