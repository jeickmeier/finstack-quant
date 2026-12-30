//! Analytic quote risk is checked independently of the unresolved SWPM vega.

use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::dates::parse_iso_date;
use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_test_utils::assert::approx_eq;
use finstack_quant_valuations::instruments::rates::swaption::Swaption;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde::Deserialize;
use std::collections::BTreeMap;

const PAYER: &str = include_str!(
    "../../../data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216.json"
);
const ATM_PAYER: &str = include_str!(
    "../../../data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_atm_20261216.json"
);
const ATM_RECEIVER: &str = include_str!(
    "../../../data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_receiver_atm_20261216.json"
);

#[derive(Deserialize)]
struct QuoteScenario {
    shift: f64,
    npv: f64,
}

#[derive(Deserialize)]
struct Reference {
    forward: f64,
    annuity: f64,
    tolerances: BTreeMap<String, f64>,
    payer: BTreeMap<String, f64>,
    atm_receiver: BTreeMap<String, f64>,
    atm_payer: BTreeMap<String, f64>,
    scenarios: [QuoteScenario; 4],
}

fn reference() -> Reference {
    serde_json::from_str(include_str!(
        "../../../data/valuations/vendor_swaption.json"
    ))
    .expect("independent QuantLib controls")
}

#[test]
fn curve_490_and_normal_quote_greeks_match_independent_bootstrap() {
    let controls = reference();
    let tol = &controls.tolerances;
    for (ticket, expected) in [
        (PAYER, controls.payer),
        (ATM_PAYER, controls.atm_payer),
        (ATM_RECEIVER, controls.atm_receiver),
    ] {
        let fixture: GoldenFixture = serde_json::from_str(ticket).expect("SWPM ticket");
        let pricing = fixture.pricing().expect("pricing fixture");
        let market = resolve_market(&pricing.market).expect("bootstrap Curve 490");
        let date = &fixture.metadata.valuation_date;
        let as_of = parse_iso_date(date).expect("valuation date");
        let trade = parse_boxed_instrument_from_json(&pricing.instrument.to_string(), None, None)
            .expect("swaption instrument");
        let option = trade
            .as_instrument()
            .as_any()
            .downcast_ref::<Swaption>()
            .expect("European swaption");
        let curve = market.get_discounting("USD-SOFR").expect("SOFR discount");
        let forward = option.forward_swap_rate(&market, as_of).expect("forward");
        let annuity = option
            .annuity(curve.as_ref(), as_of, forward)
            .expect("annuity");
        approx_eq(forward, controls.forward, tol["forward"], "forward");
        approx_eq(annuity, controls.annuity, tol["annuity"], "annuity");

        // Exercise the shared Greek cache in both orders and each individual path.
        for metrics in [
            &["delta", "gamma", "vega"][..],
            &["vega", "gamma", "delta"],
            &["vega"],
            &["gamma"],
            &["delta"],
        ] {
            let names: Vec<String> = metrics.iter().copied().map(String::from).collect();
            let result = price_instrument(
                &trade,
                &market,
                date,
                &pricing.model,
                &names,
                pricing_options(),
            )
            .expect("analytic price and quote risk");
            approx_eq(result.value.amount(), expected["npv"], tol["npv"], "npv");
            for &name in metrics {
                approx_eq(result.get_measures()[name], expected[name], tol[name], name);
            }
        }
    }
}

#[test]
fn payer_normal_quote_scenarios_preserve_the_contractual_strike() {
    let controls = reference();
    let fixture: GoldenFixture = serde_json::from_str(PAYER).expect("SWPM payer");
    let pricing = fixture.pricing().expect("pricing fixture");
    let market = resolve_market(&pricing.market).expect("bootstrap Curve 490");
    let trade = parse_boxed_instrument_from_json(&pricing.instrument.to_string(), None, None)
        .expect("swaption instrument");
    let base = market
        .get_surface("USD-SOFR-SWPM-1Y-5Y")
        .expect("normal quotes");
    for scenario in controls.scenarios {
        let mut smile = base.as_ref().clone();
        smile
            .bump_point_absolute_in_place(1.0, 0.05, scenario.shift)
            .expect("normal quote shift");
        let shifted = market.clone().insert_surface(smile);
        let result = price_instrument(
            &trade,
            &shifted,
            &fixture.metadata.valuation_date,
            &pricing.model,
            &[],
            pricing_options(),
        )
        .expect("shifted quote price");
        approx_eq(
            result.value.amount(),
            scenario.npv,
            controls.tolerances["npv"],
            "shifted NPV",
        );
    }
}
