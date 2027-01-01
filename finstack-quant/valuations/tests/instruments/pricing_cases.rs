//! Shared catalogue loader. Only the patches in the input record are applied to its market.

use finstack_quant_core::{currency::Currency, market_data::context::MarketContext, money::Money};
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::Value;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

/// Read a pricing-case source (`{path, pointer}`) relative to the workspace root.
fn read_source(root: &std::path::Path, source: &Value) -> Value {
    let mut value = read_json(&root.join(source["path"].as_str().expect("path")));
    for seg in source["pointer"].as_array().expect("pointer") {
        value = match seg {
            Value::String(k) => value[k.as_str()].take(),
            Value::Number(i) => {
                value[usize::try_from(i.as_u64().expect("index")).expect("index")].take()
            }
            other => panic!("bad pointer segment {other}"),
        };
    }
    value
}

fn read_json(path: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

fn set_path(root: &mut Value, path: &[Value], value: Value) {
    let mut cur = root;
    for seg in path {
        cur = match seg {
            Value::String(k) => cur
                .as_object_mut()
                .expect("object segment")
                .entry(k.clone())
                .or_insert(Value::Null),
            Value::Number(i) => {
                let idx = usize::try_from(i.as_u64().expect("index")).expect("index");
                &mut cur.as_array_mut().expect("array segment")[idx]
            }
            other => panic!("bad path segment {other}"),
        };
    }
    *cur = value;
}

/// Instrument envelope and market of one UI pricing case, with the case's own
/// instrument and market patches applied.
pub(crate) fn pricing_case_inputs(case: &Value) -> (Value, MarketContext) {
    let root = workspace_root();
    let mut instrument = read_source(&root, &case["instrumentSource"]);
    for patch in case["instrumentPatches"].as_array().expect("patches") {
        set_path(
            &mut instrument,
            patch["path"].as_array().expect("path"),
            patch["value"].clone(),
        );
    }
    let mut market = read_source(&root, &case["marketSource"]);
    for patch in case["marketPatches"].as_array().expect("patches") {
        set_path(
            &mut market,
            patch["path"].as_array().expect("path"),
            patch["value"].clone(),
        );
    }
    let market: MarketContext = serde_json::from_value(market).expect("market");
    (instrument, market)
}

/// Price the UI pricing case for `ty` after applying the case's own patches and
/// then `extra` (`(path, value)` pairs on the instrument envelope). Returns the
/// production Money after also verifying an exact canonical wire round trip.
pub(super) fn price_case(cases: &Value, ty: &str, extra: &[(Value, Value)]) -> Money {
    let case = cases["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["type"] == ty)
        .unwrap_or_else(|| panic!("no pricing case for {ty}"));
    let (mut instrument, market) = pricing_case_inputs(case);
    for (path, value) in extra {
        set_path(
            &mut instrument,
            path.as_array().expect("path"),
            value.clone(),
        );
    }
    let parsed = parse_boxed_instrument_from_json(&instrument.to_string(), None, None)
        .unwrap_or_else(|e| panic!("{ty}: {e}"));
    let request = &case["request"];
    let result = price_instrument(
        &parsed,
        &market,
        request["asOf"].as_str().expect("asOf"),
        request["model"].as_str().expect("model"),
        &[],
        PricingOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{ty}: {e}"));
    let canonical_json =
        finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope::new(
            instrument_json_of(parsed.as_instrument()).expect("registered instrument"),
        );
    let canonical = parse_boxed_instrument_from_json(
        &serde_json::to_string(&canonical_json).expect("canonical JSON"),
        None,
        None,
    )
    .expect("roundtrip");
    let replayed = price_instrument(
        &canonical,
        &market,
        request["asOf"].as_str().expect("asOf"),
        request["model"].as_str().expect("model"),
        &[],
        PricingOptions::default(),
    )
    .expect("replayed price");
    assert_eq!(
        result.value, replayed.value,
        "{ty} wire roundtrip changes price"
    );
    result.value
}

pub(crate) fn pricing_cases() -> Value {
    read_json(
        &workspace_root().join("finstack-quant/valuations/tests/instruments/pricing-cases.json"),
    )
}

/// Native snapshots check exact wire preservation. Numerical checks use
/// fixed references in the currency and scale returned by the pricer; the
/// tables that use it state each value's basis.
#[derive(Clone, Copy)]
pub(super) enum PvReference {
    WireAndUsd(&'static str, f64),
    Usd(f64),
    UsdTol(f64, f64),
}

impl PvReference {
    pub(super) fn check(self, name: &str, actual: Money) {
        assert_eq!(actual.currency(), Currency::USD, "{name}");
        let (expected, tol) = match self {
            Self::WireAndUsd(wire_amount, usd) => {
                let wire = serde_json::to_value(actual).expect("serialize Money");
                assert_eq!(wire["amount"].as_str(), Some(wire_amount), "{name}");
                (usd, 1e-7)
            }
            Self::Usd(usd) => (usd, 1e-7),
            Self::UsdTol(usd, tol) => (usd, tol),
        };
        // Binary64 cashflow summation, interpolation and discounting across
        // up to 40 periods, including deals with USD 100m principal.
        assert!(
            (actual.amount() - expected).abs() <= tol,
            "{name}: expected USD {expected} (tol {tol}), got {actual}"
        );
    }
}

// Regression pins for US payment-date schedules.
// Unadjusted ACT/360 quarters, 20% CPR, 2% CDR, 60% recovery after 12 months.
// Without an explicit reinvestment period or readvance_to_borrowing_base,
// collateral prepayments immediately amortize the facility until term-out
// liquidation at par (60-digit Decimal derivation: 74,540,004.5970417362).
// The 40-period senior note uses principal to cover interest shortfalls.
// USD-OIS discount factors are log-linear on ACT/365F payment times.
pub(super) const FACILITY: PvReference = PvReference::Usd(74_540_004.597_041_74);
pub(super) const SENIOR_NOTE: PvReference = PvReference::Usd(108_904_991.249_921_11);
