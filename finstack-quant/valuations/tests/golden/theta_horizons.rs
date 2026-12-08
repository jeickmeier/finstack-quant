//! Theta runs at 1D, 1M and 6M for every pricing golden and every registry
//! example (UI pricing case), one test per fixture family and horizon.
//!
//! The families follow the fixture directories, except that the
//! structured-credit and CDS-tranche goldens, which dominate the run time, are
//! carved out of `regression_goldens` into families of their own.
//! Structured-credit horizons exceed the fast suite's 60-second CI budget
//! and run in the nightly slow suite.
//! QuantLib theta sweeps also exceed the fast suite's budget and run nightly.
//!
//! Theta holds the market fixed and rolls the valuation date, so the rolled
//! repricing crosses every index fixing inside the horizon. A fixture whose
//! base valuation prices must also produce a finite theta at each horizon; the
//! only exceptions are listed in [`EXPECTED_FAILURES`] with their reason.
//!
//! Set `THETA_SURVEY_OUT=<prefix>` to write each test's survey as
//! `<prefix>.<family>.<horizon>`, one tab-separated line per run.

use super::pricing_common::resolve_market;
use super::schema::GoldenFixture;
use super::walk::collect_fixture_paths_under;
use crate::instruments::loan_facility_wire_keys::{pricing_case_inputs, pricing_cases};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// Theta horizons as `(label, metric_pricing_overrides.theta_period)`.
const HORIZONS: [(&str, u32, &str); 3] =
    [("1D", 1, "days"), ("1M", 1, "months"), ("6M", 6, "months")];

/// `(fixture, horizons, diagnostic substring)` for known theta limitations.
/// A different error or a successful roll fails the test.
const EXPECTED_FAILURES: &[(&str, &[&str], &str)] = &[
    // Market-held observations the rolled repricing does not yet receive.
    (
        "golden/regression_goldens/structured_credit/abs_credit_card_senior",
        &["1M", "6M"],
        SC_FIXINGS,
    ),
    (
        "golden/regression_goldens/structured_credit/clo_mezzanine_base_case",
        &["1M", "6M"],
        SC_FIXINGS,
    ),
    ("registry/variance_swap", &["1M", "6M"], PRICE_SERIES),
    ("registry/fx_variance_swap", &["1M", "6M"], PRICE_SERIES),
    (
        "golden/quantlib/variance_swap/spx_variance_swap_1y_skew_quantlib",
        &["1D", "1M", "6M"],
        PRICE_SERIES,
    ),
    // Instrument-held state that `Instrument::theta_observed_state` does not roll.
    (
        "registry/trs_fixed_income_index",
        &["1M"],
        "requires initial_level or a fixing series",
    ),
    (
        "registry/trs_fixed_income_index",
        &["6M"],
        "requires a fixing series with an exact endpoint level",
    ),
    (
        "registry/range_accrual",
        &["6M"],
        "requires past_observations_in_range",
    ),
    // Not a fixing: the rolled trade has no schedule, needs lifecycle inputs,
    // or leaves its market grid.
    (
        "golden/regression_goldens/bond_future/ust_ty_10y_front_month",
        &["6M"],
        "theta horizon reaches physical delivery",
    ),
    (
        "registry/agency_tba",
        &["1D", "1M", "6M"],
        "has no standalone cashflow schedule",
    ),
    // The benchmark uses an odd Leisen-Reimer tree with exact exercise dates.
    // After these rolls no odd step count can place every remaining exercise.
    (
        "golden/quantlib/equity_option/spx_bermudan_atm_put_1y_quarterly_quantlib",
        &["1D", "6M"],
        "required date cannot align on any odd LR grid",
    ),
    (
        "golden/regression_goldens/equity_future/spx_es_3m",
        &["6M"],
        "requires settlement_price after last_trading_date",
    ),
    (
        "golden/quantlib/equity_future/spx_future_3m_quantlib",
        &["6M"],
        "requires settlement_price after last_trading_date",
    ),
    (
        "golden/quantlib/volatility_index_future/vix_future_sep26_quantlib",
        &["6M"],
        "requires terms.settlement_price on settlement date",
    ),
    (
        "registry/levered_real_estate_equity",
        &["1D", "1M", "6M"],
        "purchase_price is required",
    ),
    (
        "golden/quantlib/swaption/usd_bachelier_1y1y_payer_swaption_quantlib",
        &["6M"],
        SWAPTION_GRID,
    ),
    (
        "golden/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib",
        &["6M"],
        SWAPTION_GRID,
    ),
    (
        "registry/revolving_credit",
        &["6M"],
        "is on or before the simulation anchor",
    ),
    (
        "golden/bloomberg/bond/bhccn_10_2032_callable_bloomberg",
        &["1D"],
        CURVE_DATED_AFTER_AS_OF,
    ),
    (
        "golden/bloomberg/bond/ibm_eur_2034_callable_bloomberg",
        &["1D"],
        CURVE_DATED_AFTER_AS_OF,
    ),
];

const CURVE_DATED_AFTER_AS_OF: &str = "on or after source base date";
const SC_FIXINGS: &str = "Missing fixing for 'SOFR-3M'";
const PRICE_SERIES: &str = "past observation dates but no historical price data";
const SWAPTION_GRID: &str = "is out of bounds [0.5, 2]";

struct Case {
    name: String,
    instrument: String,
    market: MarketContext,
    as_of: String,
    model: String,
}

/// Fixture paths under `relative_dir` of `tests/golden/data`.
fn golden_paths(relative_dir: &str) -> Vec<PathBuf> {
    collect_fixture_paths_under(relative_dir).expect("pricing fixtures")
}

/// The `regression_goldens` fixtures other than the structured-credit and
/// CDS-tranche families, which have tests of their own.
fn other_regression_golden_paths() -> Vec<PathBuf> {
    golden_paths("pricing/regression_goldens")
        .into_iter()
        .filter(|path| {
            let path = path.to_string_lossy();
            !path.contains("/structured_credit/") && !path.contains("/cds_tranche/")
        })
        .collect()
}

fn golden_cases(paths: Vec<PathBuf>) -> Vec<Case> {
    paths
        .into_iter()
        .map(|path| {
            let raw = std::fs::read_to_string(&path).expect("read fixture");
            let fixture: GoldenFixture = serde_json::from_str(&raw).expect("parse fixture");
            let pricing = fixture.pricing().expect("pricing body");
            let name = path
                .to_string_lossy()
                .split("data/pricing/")
                .last()
                .unwrap_or_default()
                .trim_end_matches(".json")
                .to_string();
            Case {
                market: resolve_market(&pricing.market)
                    .unwrap_or_else(|e| panic!("{name}: market: {e}")),
                instrument: pricing.instrument.to_string(),
                as_of: fixture.metadata.valuation_date.clone(),
                model: pricing.model.clone(),
                name: format!("golden/{name}"),
            }
        })
        .collect()
}

fn registry_cases() -> Vec<Case> {
    let cases = pricing_cases();
    cases["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| {
            let (instrument, market) = pricing_case_inputs(case);
            let request = &case["request"];
            Case {
                name: format!("registry/{}", case["type"].as_str().expect("type")),
                instrument: instrument.to_string(),
                market,
                as_of: request["asOf"].as_str().expect("asOf").to_string(),
                model: request["model"].as_str().expect("model").to_string(),
            }
        })
        .collect()
}

fn price(
    case: &Case,
    metrics: &[String],
    overrides: Option<&Map<String, Value>>,
) -> Result<Option<f64>, String> {
    price_at(case, &case.as_of, metrics, overrides)
}

fn price_at(
    case: &Case,
    as_of: &str,
    metrics: &[String],
    overrides: Option<&Map<String, Value>>,
) -> Result<Option<f64>, String> {
    let instrument = parse_boxed_instrument_from_json(&case.instrument, overrides, None)
        .map_err(|e| format!("parse: {e}"))?;
    let result = price_instrument(
        &instrument,
        &case.market,
        as_of,
        &case.model,
        metrics,
        PricingOptions::default()
            .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default())),
    )
    .map_err(|e| e.to_string())?;
    Ok(result.measures.get("theta").copied())
}

/// Theta survey of one fixture family at one horizon.
///
/// Returns `(report, unexpected)`: one tab-separated survey line per run, and
/// the runs whose outcome contradicts [`EXPECTED_FAILURES`]. A base error is
/// reported separately and cannot satisfy an expected theta error.
fn survey(cases: &[Case], (label, count, unit): (&str, u32, &str)) -> (Vec<String>, Vec<String>) {
    let theta = ["theta".to_string()];
    let overrides = json!({"theta_period": {"count":count,"unit":unit}});
    let mut report = Vec::new();
    let mut unexpected = Vec::new();
    for case in cases {
        let expected = EXPECTED_FAILURES
            .iter()
            .find_map(|(name, horizons, reason)| {
                (*name == case.name && horizons.contains(&label)).then_some(*reason)
            });
        let outcome = match price(case, &theta, overrides.as_object()) {
            Ok(Some(value)) if value.is_finite() => Ok(value),
            Ok(Some(value)) => Err(format!("non-finite theta {value}")),
            Ok(None) => Err("theta missing from result".to_string()),
            Err(error) => {
                // Only price base separately on failure to separate base-valuation
                // errors from theta errors without paying a redundant valuation on
                // every passing fixture.
                if let Err(base_error) = price(case, &[], None) {
                    report.push(format!("{}\t-\tbase-error\t{base_error}", case.name));
                    if expected.is_some() {
                        unexpected.push(format!(
                            "{} {label}: base valuation failed: {base_error}",
                            case.name
                        ));
                    }
                    continue;
                }
                Err(error)
            }
        };
        match &outcome {
            Ok(value) => {
                report.push(format!("{}\t{label}\tok\t{value}", case.name));
                if expected.is_some() {
                    unexpected.push(format!("{} {label}: stale expected failure", case.name));
                }
            }
            Err(error) => {
                report.push(format!("{}\t{label}\terror\t{error}", case.name));
                if expected.is_none_or(|reason| !error.contains(reason)) {
                    unexpected.push(format!("{} {label}: {error}", case.name));
                }
            }
        }
    }
    (report, unexpected)
}

/// Runs the survey for one family at one horizon, writes the optional survey
/// file and fails on any unexpected outcome.
fn assert_theta_finite(family: &str, cases: &[Case], horizon: (&str, u32, &str)) {
    let (report, unexpected) = survey(cases, horizon);
    if let Ok(prefix) = std::env::var("THETA_SURVEY_OUT") {
        let path = format!("{prefix}.{family}.{}", horizon.0);
        std::fs::write(&path, report.join("\n") + "\n").expect("write theta survey");
    }
    assert!(
        unexpected.is_empty(),
        "{} unexpected theta outcomes:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

/// The golden families are a partition of every fixture under `pricing/`:
/// a new fixture directory must be added to a family here, not silently
/// skipped.
#[test]
fn golden_families_cover_every_pricing_fixture() {
    let mut families: Vec<PathBuf> = [
        golden_paths("pricing/bloomberg"),
        golden_paths("pricing/quantlib"),
        golden_paths("pricing/regression_goldens/structured_credit"),
        golden_paths("pricing/regression_goldens/cds_tranche"),
        other_regression_golden_paths(),
    ]
    .into_iter()
    .flatten()
    .collect();
    families.sort();
    assert_eq!(
        families,
        golden_paths("pricing"),
        "theta families must cover every pricing fixture exactly once"
    );
}

/// Case sources, one per fixture family; the function name is the family
/// label in test names and survey files.
fn bloomberg() -> Vec<Case> {
    golden_cases(golden_paths("pricing/bloomberg"))
}

fn quantlib() -> Vec<Case> {
    golden_cases(golden_paths("pricing/quantlib"))
}

fn structured_credit() -> Vec<Case> {
    golden_cases(golden_paths("pricing/regression_goldens/structured_credit"))
}

fn cds_tranche() -> Vec<Case> {
    golden_cases(golden_paths("pricing/regression_goldens/cds_tranche"))
}

fn other_regression() -> Vec<Case> {
    golden_cases(other_regression_golden_paths())
}

fn registry() -> Vec<Case> {
    registry_cases()
}

/// One `#[test]` per fixture family and horizon:
/// `name => case source, index into [`HORIZONS`]`.
macro_rules! theta_tests {
    ($($(#[$attr:meta])* $test:ident => $family:ident, $horizon:expr_2021;)*) => {$(
        #[test]
        $(#[$attr])*
        fn $test() {
            assert_theta_finite(stringify!($family), &$family(), HORIZONS[$horizon]);
        }
    )*};
}

theta_tests! {
    theta_is_finite_1d_bloomberg_goldens => bloomberg, 0;
    theta_is_finite_1m_bloomberg_goldens => bloomberg, 1;
    theta_is_finite_6m_bloomberg_goldens => bloomberg, 2;
    #[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_1d_quantlib_goldens => quantlib, 0;
    #[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_1m_quantlib_goldens => quantlib, 1;
    #[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_6m_quantlib_goldens => quantlib, 2;
    #[ignore = "slow: structured-credit theta exceeds the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_1d_structured_credit_goldens => structured_credit, 0;
    #[ignore = "slow: structured-credit theta exceeds the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_1m_structured_credit_goldens => structured_credit, 1;
    #[ignore = "slow: structured-credit theta exceeds the 60s CI budget; covered by mise run rust-test --slow"]
    theta_is_finite_6m_structured_credit_goldens => structured_credit, 2;
    theta_is_finite_1d_cds_tranche_goldens => cds_tranche, 0;
    theta_is_finite_1m_cds_tranche_goldens => cds_tranche, 1;
    theta_is_finite_6m_cds_tranche_goldens => cds_tranche, 2;
    theta_is_finite_1d_other_regression_goldens => other_regression, 0;
    theta_is_finite_1m_other_regression_goldens => other_regression, 1;
    theta_is_finite_6m_other_regression_goldens => other_regression, 2;
    theta_is_finite_1d_registry_examples => registry, 0;
    theta_is_finite_1m_registry_examples => registry, 1;
    theta_is_finite_6m_registry_examples => registry, 2;
}

/// Cashflow dates per registry example the notional band checks.
const BAND_DATES_PER_CASE: usize = 3;

/// `(fixture, roll start)` pairs known to break the notional band, with the
/// reason. A new breach, or a listed pair that stops breaching, fails the test.
const KNOWN_BAND_BREACHES: &[(&str, &str, &str)] = &[
    // Valued on its maturity date the convertible still returns the
    // redemption, which period cash also counts: theta = redemption + coupon.
    ("registry/convertible_bond", "2025-12-31", "maturity-day PV"),
    // The front leg's settlement on the next day swings theta by the
    // settlement amount, and the back leg's swings it back.
    ("registry/dollar_roll", "2026-03-11", "TBA leg settlement"),
    ("registry/dollar_roll", "2026-04-12", "TBA leg settlement"),
];

/// One-day theta across each of a registry example's next cashflow dates
/// stays below half its largest principal flow.
///
/// Theta is `PV(t1) - PV(t0) + period cash`. A flow that leaves PV inside
/// the day but is dropped from period cash (or counted without having been
/// in PV) moves theta by its full size; for a principal flow that is far
/// above any one-day roll. The band catches that class of mismatch without
/// hand-deriving each instrument. Coupon-sized mismatches are below it by
/// design. A day whose rolled valuation fails is left to the finite-theta
/// tests above.
#[test]
fn one_day_theta_across_cashflow_dates_is_never_notional_sized() {
    use finstack_quant_core::dates::Date;

    let theta = ["theta".to_string()];
    let overrides = json!({"theta_period": {"count": 1, "unit": "days"}});
    let format = time::macros::format_description!("[year]-[month]-[day]");
    let mut checked = 0_usize;
    let mut violations = Vec::new();
    for case in registry_cases() {
        let Ok(parsed) = parse_boxed_instrument_from_json(&case.instrument, None, None) else {
            continue;
        };
        let as_of = Date::parse(&case.as_of, format).expect("case as_of");
        let Ok(schedule) = parsed
            .as_instrument()
            .cashflow_schedule(&case.market, as_of)
        else {
            continue;
        };
        let flows = schedule.get_flows();
        let notional = flows
            .iter()
            .filter(|flow| flow.get_kind().is_principal_like())
            .map(|flow| flow.get_amount().amount().abs())
            .fold(0.0_f64, f64::max);
        if notional == 0.0 {
            continue;
        }
        let mut dates: Vec<Date> = flows
            .iter()
            .map(|flow| flow.get_date())
            .filter(|date| *date > as_of)
            .collect();
        dates.sort();
        dates.dedup();
        for date in dates.into_iter().take(BAND_DATES_PER_CASE) {
            let start = date.previous_day().expect("previous day");
            let start = start.format(format).expect("format date");
            let Ok(Some(value)) = price_at(&case, &start, &theta, overrides.as_object()) else {
                continue;
            };
            checked += 1;
            let known = KNOWN_BAND_BREACHES
                .iter()
                .any(|(name, from, _)| *name == case.name && *from == start);
            let breach = value.abs() >= 0.5 * notional;
            if breach != known {
                violations.push(format!(
                    "{} from {start}: 1D theta {value} against notional {notional}{}",
                    case.name,
                    if known {
                        " (listed breach no longer breaches)"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    assert!(checked >= 30, "only {checked} one-day rolls priced");
    assert!(
        violations.is_empty(),
        "{} notional-sized one-day thetas:\n{}",
        violations.len(),
        violations.join("\n")
    );
}
