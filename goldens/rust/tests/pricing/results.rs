//! Results of individual pricing fixtures: they reach the caller unmodified, and
//! schedules, projections and implied volatilities match the archived source.

use finstack_quant_goldens::data_path;
use finstack_quant_goldens::pricing::{
    price_instrument_from_json, requested_metrics, resolve_market, run_pricing_fixture,
};
use finstack_quant_goldens::schema::{Body, GoldenFixture, Market};
use finstack_quant_goldens::walk::fixture_paths;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};

#[test]
fn callable_bond_runner_returns_unmodified_instrument_results() {
    let fixture: GoldenFixture = serde_json::from_str(include_str!(
        "../../../data/pricing/bloomberg/bond/bhccn_10_2032_callable_bloomberg.json"
    ))
    .expect("BHCCN callable bond");
    assert_unmodified_instrument_results(fixture);
}

#[test]
fn fra_runner_returns_unmodified_instrument_results() {
    let paths = fixture_paths("pricing/bloomberg/fra").unwrap();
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
        "../../../data/pricing/bloomberg/fra/usd_fra_2x5_20261216.json"
    ))
    .unwrap();
    let Body::Pricing(pricing) = &mut fixture.body;
    pricing.instrument["instrument"]["spec"]["use_quote_replay"] = serde_json::json!(true);
    let pricing = fixture.pricing().unwrap();
    let trade =
        parse_boxed_instrument_from_json(&pricing.instrument.to_string(), None, None).unwrap();
    let market = resolve_market(&pricing.market).unwrap();
    let registry = STANDARD.metrics();
    for (id, basis) in [
        (MetricId::Pv01, ShockBasis::RateQuote),
        (MetricId::Dv01, ShockBasis::RateQuote),
        (MetricId::BucketedDv01, ShockBasis::ForwardRate),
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

    let Body::Pricing(pricing) = &mut fixture.body;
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
        "../../../data/pricing/bloomberg/swaption/usd_swaption_1y_into_5y_payer_5pct_20261216.json"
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
        let paths = fixture_paths(dir).unwrap();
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
        "pricing/quantlib/equity_option/spx_atm_call_1y_quantlib.json",
        "pricing/quantlib/fx_option/eurusd_atm_call_3m_quantlib.json",
    ] {
        let fixture: GoldenFixture = serde_json::from_str(
            &std::fs::read_to_string(data_path(path)).expect("read QuantLib fixture"),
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
        let spec = instrument["instrument"]["spec"]
            .as_object_mut()
            .expect("instrument spec object");
        let overrides = spec
            .entry("instrument_pricing_overrides")
            .or_insert_with(|| serde_json::json!({}));
        overrides
            .as_object_mut()
            .expect("instrument_pricing_overrides object")
            .insert(
                "market_quotes".to_string(),
                serde_json::json!({"quoted_premium": fixture.expected["npv"]}),
            );
        instrument["instrument"]["spec"]["metric_pricing_overrides"] = serde_json::json!({
            "iv_controls": {
                "max_vol": 20.0,
                "vol_tol": 1e-12,
                "max_iterations": 100,
                "price_abs_tol": 1e-9,
                "price_rel_tol": 1e-9
            }
        });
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

/// Companion QuantLib implied-vol golden coverage for `CapFloor::implied_vol`
/// and `Swaption::implied_vol` using explicit `IvControls` on the four flat-vol
/// QuantLib rate-option fixtures (black caplet, Bachelier floorlet, and Black /
/// Bachelier 1y1y payer swaptions).
#[test]
fn implied_vol_recovers_quantlib_rate_option_vol_from_quoted_premium() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::parse_iso_date;
    use finstack_quant_core::money::Money;
    use finstack_quant_models::closed_form::IvControls;
    use finstack_quant_valuations::instruments::rates::cap_floor::CapFloor;
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;

    const SIGMA_TOLERANCE: f64 = 1e-9;
    let controls = IvControls::new(20.0, 1e-12, 100, 1e-9, 1e-9).expect("valid iv controls");

    for path in [
        "pricing/quantlib/cap_floor/usd_black_caplet_quantlib.json",
        "pricing/quantlib/cap_floor/usd_bachelier_floorlet_quantlib.json",
        "pricing/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib.json",
        "pricing/quantlib/swaption/usd_bachelier_1y1y_payer_swaption_quantlib.json",
    ] {
        let fixture: GoldenFixture = serde_json::from_str(
            &std::fs::read_to_string(data_path(path)).expect("read QuantLib fixture"),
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
        let as_of = parse_iso_date(&fixture.metadata.valuation_date).expect("valuation date");
        let target = Money::new(fixture.expected["npv"], Currency::USD).expect("target money");
        let inst_type = pricing.instrument["instrument"]["type"]
            .as_str()
            .expect("instrument type");
        let spec = &pricing.instrument["instrument"]["spec"];
        let implied_vol = match inst_type {
            "cap_floor" => {
                let cap_floor: CapFloor =
                    serde_json::from_value(spec.clone()).expect("deserialize CapFloor");
                cap_floor
                    .implied_vol(&market, as_of, target, &controls)
                    .unwrap_or_else(|err| panic!("{path}: {err}"))
            }
            "swaption" => {
                let swaption: Swaption =
                    serde_json::from_value(spec.clone()).expect("deserialize Swaption");
                swaption
                    .implied_vol(&market, as_of, target, &controls)
                    .unwrap_or_else(|err| panic!("{path}: {err}"))
            }
            other => panic!("{path}: unexpected instrument type '{other}'"),
        };
        assert!(
            (implied_vol - flat_vol).abs() < SIGMA_TOLERANCE,
            "{path}: implied vol {implied_vol} vs QuantLib input {flat_vol}"
        );
    }
}

#[test]
fn ibm_asw_projection_reconstructs_the_captured_stripped_curve() {
    let fixture: GoldenFixture = serde_json::from_str(include_str!(
        "../../../data/pricing/bloomberg/bond/ibm_eur_2034_callable_bloomberg.json"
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
        "../../../data/pricing/bloomberg/bond/ibm_eur_2034_callable_bloomberg.json"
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
        "../../../data/pricing/bloomberg/irs/usd_sofr_5y_receive_fixed_swpm.json"
    ))
    .expect("parse SWPM golden fixture");
    let pricing = fixture.pricing().expect("pricing body");
    let market = resolve_market(&pricing.market).expect("resolve fixture market");
    let instrument_json = serde_json::to_string(&pricing.instrument).expect("serialize instrument");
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
