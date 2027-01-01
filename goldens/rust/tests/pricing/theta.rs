//! Theta runs at 1D, 1M and 6M for every pricing fixture, one family per source.
//!
//! Theta holds the market fixed and rolls the valuation date, so the rolled
//! repricing crosses every index fixing inside the horizon. Every base price
//! must succeed. Every roll must be finite or return the specified diagnostic
//! for an unsupported state. No external value is compared here. The same sweep
//! covers the regression pins and registry examples in the valuations crate.
//!
//! The QuantLib sweeps exceed the fast suite's 60-second budget and run nightly.
//!
//! Set `THETA_SURVEY_OUT=<prefix>` to write each family and horizon survey as
//! `<prefix>.<family>.<horizon>`, one tab-separated line per run.

use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_goldens::walk::{fixture_paths, relative_path};
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// Theta horizon as `(label, count, unit)` of `theta_period`.
type Horizon = (&'static str, u32, &'static str);

const HORIZONS: [Horizon; 3] = [("1D", 1, "days"), ("1M", 1, "months"), ("6M", 6, "months")];

/// `(fixture, horizon, diagnostic substring)` for a known theta limitation.
/// A different error or a successful roll fails the test.
///
/// Bond futures are physically delivered; horizons reaching `delivery_start`
/// are intentionally rejected in favor of the typed delivery result.
/// Agency MBS passthroughs require explicit `last_paid_accrual_end` or
/// `factor_vintage` after the opening date (Rec 13 §6).
/// The USD 2x5 FRA's 6M unclamped roll (Rec 13 Cl. 1) reaches 2027-06-18, past
/// the 2027-05-18 maturity and final knot of its `extrapolation = error` curve.
const EXPECTED_FAILURES: &[(&str, &str, &str)] = &[
    (
        "pricing/quantlib/bond_future/ust_10y_bond_future_quantlib.json",
        "6M",
        "theta horizon reaches physical delivery",
    ),
    (
        "pricing/published/mbs_passthrough/fnma_30y_4pct_0cpr_ref.json",
        "1M",
        "requires explicit last_paid_accrual_end or factor_vintage",
    ),
    (
        "pricing/published/mbs_passthrough/fnma_30y_4pct_0cpr_ref.json",
        "6M",
        "requires explicit last_paid_accrual_end or factor_vintage",
    ),
    (
        "pricing/bloomberg/fra/usd_fra_2x5_par_20261216.json",
        "6M",
        "exceeds maximum knot",
    ),
];

// CREDIT-15 requires authoritative exercise status at and after expiry.
// These opening tickets supply no outcome. Settlement dates in the terms
// specify when an exercised trade would pay, not whether it was exercised.
// The one-month rolls precede each legal expiry, the six-month rolls follow it.
const MISSING_EXERCISE: &str =
    "post-expiry valuation requires explicit exercise and settlement state";

fn unresolved_exercise(name: &str, as_of: &str, instrument: &Value) -> bool {
    let Some(file) = name
        .strip_prefix("pricing/bloomberg/cds_option/")
        .or_else(|| name.strip_prefix("pricing/quantlib/cds_option/"))
    else {
        return false;
    };
    let (opening, expiry, payment) = match file {
        "cdx_ig_46_payer_atm_jun26.json" => ("2026-05-07", "2026-06-17", Some("2026-06-23")),
        "cdx_ig_47_01_payer_67_1961bp_jan27.json"
        | "cdx_ig_47_02_receiver_67_1961bp_jan27.json"
        | "cdx_ig_47_18_receiver_100bp_jan27.json"
        | "cdx_ig_47_19_payer_100bp_jan27.json" => ("2026-12-16", "2027-01-17", Some("2027-01-21")),
        "cdx_ig_47_03_receiver_67_1961bp_mar27.json"
        | "cdx_ig_47_04_payer_67_2033bp_mar27.json"
        | "cdx_ig_47_05_payer_100bp_mar27.json"
        | "cdx_ig_47_06_receiver_100bp_mar27.json"
        | "cdx_ig_47_10_receiver_atm_mar27.json"
        | "cdx_ig_47_17_payer_atm_mar27.json"
        | "cdx_ig_47_20_receiver_atm_mar27.json"
        | "cdx_ig_47_21_receiver_atm_mar27.json"
        | "cdx_hy_47_01_receiver_99_8950px_mar27.json"
        | "cdx_hy_47_02_receiver_99_8950px_mar27.json"
        | "cdx_hy_47_03_receiver_105_0924px_mar27.json"
        | "cdx_hy_47_07_receiver_atm_mar27.json"
        | "cdx_hy_47_08_payer_atm_mar27.json"
        | "cdx_hy_47_09_payer_100px_mar27.json"
        | "cdx_hy_47_10_receiver_100px_mar27.json" => {
            ("2026-12-16", "2027-03-17", Some("2027-03-22"))
        }
        "cds_option_quantlib_single_name_front_end_protection.json" => {
            ("2026-01-05", "2026-06-22", None)
        }
        _ => return false,
    };
    let spec = &instrument["instrument"]["spec"];
    assert_eq!(as_of, opening, "{name}");
    assert_eq!(spec["expiry"], expiry, "{name}");
    assert_eq!(spec["settlement"], "cash", "{name}");
    assert_eq!(spec["exercise_settlement_date"].as_str(), payment, "{name}");
    assert!(
        spec["outcome"].is_null(),
        "review recorded exercise in {name}"
    );
    true
}

struct Case {
    unresolved_exercise: bool,
    name: String,
    instrument: String,
    market: MarketContext,
    as_of: String,
    model: String,
}

fn cases(source: &str) -> Vec<Case> {
    fixture_paths(&format!("pricing/{source}"))
        .expect("pricing fixtures")
        .into_iter()
        .map(|path| {
            let raw = std::fs::read_to_string(&path).expect("read fixture");
            let fixture: GoldenFixture = serde_json::from_str(&raw).expect("parse fixture");
            let pricing = fixture.pricing().expect("pricing body");
            let name = relative_path(&path).expect("fixture under goldens/data");
            let mut market =
                resolve_market(&pricing.market).unwrap_or_else(|e| panic!("{name}: market: {e}"));
            // Quote snapshots supply the opening price inputs. The theta
            // survey separately configures its hypothetical roll destinations.
            // Never replace actual history or alter the vendor dataset.
            for (series, currency) in [
                ("FIXING:USD-SOFR", Currency::USD),
                ("FIXING:USD-SOFR-3M", Currency::USD),
                ("FIXING:USD-3M-CME-TERM-SOFR", Currency::USD),
                ("FIXING:USD-TERM-1M", Currency::USD),
                ("FIXING:USD-TERM-3M", Currency::USD),
                ("FIXING:USD-CMS-10Y", Currency::USD),
                ("FIXING:EUR-EURIBOR-3M", Currency::EUR),
                ("FIXING:EUR-TERM-3M", Currency::EUR),
            ] {
                if !market.series_iter().any(|(id, _)| id.as_str() == series) {
                    market.insert_series_mut(
                        ScalarTimeSeries::new(
                            series,
                            vec![],
                            Some(currency),
                            SeriesInterpolation::Step,
                            SeriesExtrapolation::Error,
                        )
                        .expect("theta survey destination"),
                    );
                }
            }
            Case {
                unresolved_exercise: unresolved_exercise(
                    &name,
                    &fixture.metadata.valuation_date,
                    &pricing.instrument,
                ),
                market,
                instrument: pricing.instrument.to_string(),
                as_of: fixture.metadata.valuation_date.clone(),
                model: pricing.model.clone(),
                name,
            }
        })
        .collect()
}

fn price(
    case: &Case,
    metrics: &[String],
    overrides: Option<&Map<String, Value>>,
) -> Result<Option<f64>, String> {
    let instrument = parse_boxed_instrument_from_json(&case.instrument, overrides, None)
        .map_err(|e| format!("parse: {e}"))?;
    let result = price_instrument(
        &instrument,
        &case.market,
        &case.as_of,
        &case.model,
        metrics,
        pricing_options(),
    )
    .map_err(|e| e.to_string())?;
    Ok(result.get_measures().get("theta").copied())
}

/// One finite theta, or the error of the roll. A failure of the base price is
/// reported as such, so it cannot satisfy an expected theta error. The base is
/// priced only after a failure, which spares every passing fixture a valuation.
fn theta(case: &Case, (_, count, unit): Horizon) -> Result<f64, String> {
    let overrides = json!({"theta_period": {"count": count, "unit": unit}});
    match price(case, &["theta".to_string()], overrides.as_object()) {
        Ok(Some(value)) if value.is_finite() => Ok(value),
        Ok(Some(value)) => Err(format!("non-finite theta {value}")),
        Ok(None) => Err("theta missing from result".to_string()),
        Err(error) => match price(case, &[], None) {
            Ok(_) => Err(error),
            Err(base) => Err(format!("{BASE_ERROR}: {base}")),
        },
    }
}

const BASE_ERROR: &str = "base valuation failed";

fn check(source: &str, horizons: &[Horizon]) {
    let cases = cases(source);
    let mut unexpected = Vec::new();
    for &horizon in horizons {
        let label = horizon.0;
        let mut report = Vec::new();
        for case in &cases {
            let name = &case.name;
            let expected = EXPECTED_FAILURES
                .iter()
                .find(|(fixture, at, _)| fixture == name && *at == label)
                .map(|(_, _, reason)| *reason)
                .or_else(|| {
                    (case.unresolved_exercise && label == "6M").then_some(MISSING_EXERCISE)
                });
            match theta(case, horizon) {
                Ok(value) => {
                    report.push(format!("{name}\t{label}\tok\t{value}\n"));
                    if expected.is_some() {
                        unexpected.push(format!("{name} {label}: stale expected failure"));
                    }
                }
                Err(error) => {
                    report.push(format!("{name}\t{label}\terror\t{error}\n"));
                    if error.starts_with(BASE_ERROR)
                        || expected.is_none_or(|reason| !error.contains(reason))
                    {
                        unexpected.push(format!("{name} {label}: {error}"));
                    }
                }
            }
        }
        if let Ok(prefix) = std::env::var("THETA_SURVEY_OUT") {
            std::fs::write(format!("{prefix}.{source}.{label}"), report.concat())
                .expect("write theta survey");
        }
    }
    assert!(
        unexpected.is_empty(),
        "{} unexpected theta outcomes:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

/// The families are a partition of every fixture under `pricing/`: a new
/// source directory must be added to a family here, not silently skipped.
#[test]
fn golden_families_cover_every_pricing_fixture() {
    let mut families: Vec<PathBuf> = ["bloomberg", "quantlib", "published"]
        .iter()
        .flat_map(|source| fixture_paths(&format!("pricing/{source}")).expect("pricing fixtures"))
        .collect();
    families.sort();
    assert_eq!(
        families,
        fixture_paths("pricing").expect("pricing fixtures"),
        "theta families must cover every pricing fixture exactly once"
    );
}

#[test]
fn theta_is_finite_bloomberg_goldens() {
    check("bloomberg", &HORIZONS);
}

#[test]
fn theta_is_finite_1d_published_goldens() {
    check("published", &HORIZONS[..1]);
}

#[test]
fn theta_is_finite_1m_published_goldens() {
    check("published", &HORIZONS[1..2]);
}

#[test]
fn theta_is_finite_6m_published_goldens() {
    check("published", &HORIZONS[2..]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1d_quantlib_goldens() {
    check("quantlib", &HORIZONS[..1]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1m_quantlib_goldens() {
    check("quantlib", &HORIZONS[1..2]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_6m_quantlib_goldens() {
    check("quantlib", &HORIZONS[2..]);
}
