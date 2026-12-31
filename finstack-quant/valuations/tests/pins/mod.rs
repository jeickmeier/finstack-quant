//! Regression pins: values the engine returned when each file was recorded.
//!
//! A pin protects current behavior. It is not evidence that the value is
//! right; that is what the goldens in `goldens/` are for. Each file in
//! `tests/data/pins/` holds a calibration envelope, an instrument, the recorded
//! values and their tolerances, and has one named test here.

mod structured_credit;

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use finstack_quant_valuations::results::ValuationResult;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The parts of a pin file the tests use.
#[derive(Deserialize)]
pub(crate) struct Pin {
    pub(crate) metadata: Metadata,
    pub(crate) model: String,
    /// Model for a metric that does not use `model`.
    #[serde(default)]
    pub(crate) metric_models: BTreeMap<String, String>,
    market: Market,
    pub(crate) instrument: Value,
    pub(crate) expected: BTreeMap<String, f64>,
    tolerances: BTreeMap<String, Tolerance>,
}

#[derive(Deserialize)]
pub(crate) struct Metadata {
    pub(crate) valuation_date: String,
}

#[derive(Deserialize)]
struct Market {
    envelope: Value,
}

/// Either bound accepts the value.
#[derive(Debug, Deserialize)]
struct Tolerance {
    abs: Option<f64>,
    rel: Option<f64>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/pins")
}

/// Loads the pin at `tests/data/pins/<name>.json`.
pub(crate) fn load(name: &str) -> Pin {
    let path = root().join(format!("{name}.json"));
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_slice(&raw).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

impl Pin {
    /// Calibrates the recorded market.
    pub(crate) fn market(&self) -> MarketContext {
        let bytes = serde_json::to_vec(&self.market.envelope).expect("encode envelope");
        let (envelope, _) = CalibrationEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
            .expect("load envelope");
        let calibrated = engine::calibrate(&envelope).expect("calibrate");
        MarketContext::try_from(calibrated.result.final_market).expect("calibrated market")
    }

    /// Prices the instrument with `model` and `metrics`.
    fn price(&self, market: &MarketContext, model: &str, metrics: &[String]) -> ValuationResult {
        let instrument = parse_boxed_instrument_from_json(&self.instrument.to_string(), None, None)
            .expect("parse instrument");
        price_instrument(
            &instrument,
            market,
            &self.metadata.valuation_date,
            model,
            metrics,
            pricing_options(),
        )
        .expect("price instrument")
    }
}

#[test]
fn cds_tranche_original_mezzanine_skew_rejects_the_first_negative_close() {
    let mut pin = load("cds_tranche/cdx_ig_5y_3_7_mezz");
    // The original 25% / 35% skew gives -4.344962733e-10 of pool
    // erosion on May 1 in the independent daily binomial integration.
    let curve = pin.market.envelope["prior_market"]
        .as_array_mut()
        .expect("prior market")
        .iter_mut()
        .find(|item| item["id"] == "CDX.NA.IG.BASECORR")
        .expect("index correlation curve");
    curve["correlations"] = serde_json::json!([0.25, 0.35, 0.45, 0.55]);
    let instrument = parse_boxed_instrument_from_json(&pin.instrument.to_string(), None, None)
        .expect("parse tranche");
    let error = price_instrument(
        &instrument,
        &pin.market(),
        &pin.metadata.valuation_date,
        &pin.model,
        &[],
        pricing_options(),
    )
    .expect_err("the terminal payoff cannot override negative first-day erosion");
    let message = error.to_string();
    assert!(message.contains("base-correlation arbitrage"), "{message}");
    assert!(message.contains("2026-05-01"), "{message}");
}

/// Prices one pin and compares every recorded value.
fn check(name: &str) {
    let pin = load(name);
    assert_eq!(
        pin.expected.keys().collect::<Vec<_>>(),
        pin.tolerances.keys().collect::<Vec<_>>(),
        "{name}: each recorded value needs a tolerance"
    );
    let market = pin.market();
    // Some metrics use another model on the same calibrated market.
    let mut requests = BTreeMap::<&str, Vec<&str>>::new();
    for metric in pin.expected.keys() {
        let model = pin.metric_models.get(metric).unwrap_or(&pin.model);
        requests.entry(model).or_default().push(metric);
    }
    let mut failures = Vec::new();
    for (model, keys) in requests {
        let metrics: Vec<String> = keys
            .iter()
            .filter(|key| **key != "npv")
            .map(|key| (*key).to_string())
            .collect();
        let result = pin.price(&market, model, &metrics);
        for key in keys {
            let actual = if key == "npv" {
                result.value.amount()
            } else {
                result.get_measures()[key]
            };
            let expected = pin.expected[key];
            let tolerance = &pin.tolerances[key];
            let difference = (actual - expected).abs();
            let within_abs = tolerance.abs.is_some_and(|abs| difference <= abs);
            let within_rel = tolerance
                .rel
                .is_some_and(|rel| difference / expected.abs().max(1e-12) <= rel);
            if !within_abs && !within_rel {
                failures.push(format!(
                    "{key}: {actual:.12} vs recorded {expected:.12}, {tolerance:?}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{name}\n{}", failures.join("\n"));
}

/// One `#[test]` per pin file, and the list of all of them.
macro_rules! pins {
    ($($test:ident => $name:literal,)*) => {
        /// Every pin, as its path under `tests/data/pins/` without the extension.
        pub(crate) const PINS: &[&str] = &[$($name),*];
        $(
            #[test]
            fn $test() {
                check($name);
            }
        )*
    };
}

pins! {
    bond_future_ust_ty_10y_front_month => "bond_future/ust_ty_10y_front_month",
    cds_usd_5y_cds_self_test => "cds/usd_5y_cds_self_test",
    cds_tranche_cdx_ig_5y_3_7_mezz => "cds_tranche/cdx_ig_5y_3_7_mezz",
    convertible_conv_bond_atm_3y => "convertible/conv_bond_atm_3y",
    convertible_conv_bond_distressed => "convertible/conv_bond_distressed",
    equity_future_spx_es_3m => "equity_future/spx_es_3m",
    equity_option_aapl_equity_svi_self_test => "equity_option/aapl_equity_svi_self_test",
    equity_option_aapl_equity_vol_self_test => "equity_option/aapl_equity_vol_self_test",
    equity_option_bs_atm_call_1y => "equity_option/bs_atm_call_1y",
    equity_option_bs_itm_put => "equity_option/bs_itm_put",
    equity_option_bs_otm_call_25d => "equity_option/bs_otm_call_25d",
    equity_option_bs_short_dated_1m => "equity_option/bs_short_dated_1m",
    equity_option_bs_with_dividend_yield => "equity_option/bs_with_dividend_yield",
    fx_option_gk_eurusd_25d_call => "fx_option/gk_eurusd_25d_call",
    fx_option_gk_eurusd_atm_3m => "fx_option/gk_eurusd_atm_3m",
    fx_option_gk_eurusd_otm_call_6m => "fx_option/gk_eurusd_otm_call_6m",
    fx_option_gk_usdjpy_atm_1y => "fx_option/gk_usdjpy_atm_1y",
    fx_swap_eurusd_fx_swap_3m => "fx_swap/eurusd_fx_swap_3m",
    inflation_linked_bond_5y => "inflation_linked_bond/inflation_linked_bond_5y",
    inflation_swap_inflation_zc_swap_5y => "inflation_swap/inflation_zc_swap_5y",
    inflation_swap_usd_5y_zcis_self_test => "inflation_swap/usd_5y_zcis_self_test",
    ir_future_sofr_1m_serial => "ir_future/sofr_1m_serial",
    ir_future_sofr_3m_quarterly => "ir_future/sofr_3m_quarterly",
    irs_usd_5y_term_irs_self_test => "irs/usd_5y_term_irs_self_test",
    structured_credit_abs_credit_card_senior => "structured_credit/abs_credit_card_senior",
    structured_credit_clo_mezzanine_base_case => "structured_credit/clo_mezzanine_base_case",
    swaption_usd_swaption_normal_vol_self_test => "swaption/usd_swaption_normal_vol_self_test",
    term_loan_b_5y_floating => "term_loan/term_loan_b_5y_floating",
}

/// A pin file without a test here would protect nothing.
#[test]
fn every_pin_file_has_a_test() {
    let mut files = BTreeSet::new();
    for folder in std::fs::read_dir(root()).expect("pins folder").flatten() {
        if !folder.path().is_dir() {
            continue;
        }
        for file in std::fs::read_dir(folder.path())
            .expect("pin folder")
            .flatten()
        {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let relative = path
                    .strip_prefix(root())
                    .expect("under root")
                    .with_extension("");
                files.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let tested: BTreeSet<String> = PINS.iter().map(|name| (*name).to_string()).collect();
    assert_eq!(files, tested);
}
