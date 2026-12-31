//! Values and joint observation dates of daily variance swaps against QuantLib.
//!
//! `generate_variance_strips.py`, beside the data, writes `variance_strips.json`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(untagged)]
enum Strikes {
    List(Vec<f64>),
    Range { first: u32, last: u32, unit: f64 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    as_of: String,
    instrument: Value,
    market: Value,
    volatility: f64,
    strikes: Strikes,
    observation_dates: Option<Vec<Date>>,
    pv: f64,
}

impl Case {
    fn market(&self) -> MarketContext {
        let strikes = match &self.strikes {
            Strikes::List(strikes) => strikes.clone(),
            Strikes::Range { first, last, unit } => {
                (*first..=*last).map(|i| f64::from(i) * unit).collect()
            }
        };
        let mut market = self.market.clone();
        let surface = &mut market["surfaces"][0];
        surface["vols_row_major"] = json!(vec![self.volatility; 2 * strikes.len()]);
        surface["secondary_values"] = json!(strikes);
        serde_json::from_value(market).expect("market")
    }
}

fn suite() -> GoldenSuite<Case> {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("valuations/variance_strips.json")).expect("golden suite");
    assert_eq!(suite.meta.suite_id, "variance_strips");
    assert_eq!(suite.cases.len(), 7);
    suite
}

#[test]
fn projected_days_match_quantlib_option_strips() {
    let suite = suite();
    let tolerance = suite.meta.extra["tolerance"]["pv"]
        .as_f64()
        .expect("recorded tolerance");
    for case in &suite.cases {
        let swap = parse_boxed_instrument_from_json(&case.instrument.to_string(), None, None)
            .expect("variance swap");
        let value = price_instrument(
            &swap,
            &case.market(),
            &case.as_of,
            "discounting",
            &[],
            PricingOptions::default(),
        )
        .expect("variance swap value")
        .value;
        assert_eq!(value.currency(), Currency::USD);
        assert!(
            (value.amount() - case.pv).abs() <= tolerance,
            "{}: value {}, expected {}",
            case.id,
            value.amount(),
            case.pv
        );
    }
}

#[test]
fn two_years_of_joint_observation_dates_match_quantlib() {
    let suite = suite();
    let (case, expected) = suite
        .cases
        .iter()
        .find_map(|case| Some((case, case.observation_dates.as_ref()?)))
        .expect("a case with dates");
    let envelope: InstrumentEnvelope =
        serde_json::from_value(case.instrument.clone()).expect("contract");
    let InstrumentJson::FxVarianceSwap(swap) = envelope.instrument else {
        panic!("expected an FX variance swap")
    };
    assert_eq!(&swap.observation_dates().expect("schedule"), expected);
}
