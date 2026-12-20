//! Theta runs at 1D, 1M and 6M for every pricing golden and every registry
//! example (UI pricing case). Tests run one horizon per fixture family,
//! except Bloomberg, which resolves its markets once for all three horizons.
//!
//! The families follow the fixture directories, except that the
//! structured-credit and CDS-tranche goldens, which dominate the run time, are
//! carved out of `regression_goldens` into families of their own.
//! Structured-credit horizons exceed the fast suite's 60-second CI budget
//! and run in the nightly slow suite.
//! QuantLib theta sweeps also exceed the fast suite's budget and run nightly.
//!
//! Theta holds the market fixed and rolls the valuation date, so the rolled
//! repricing crosses every index fixing inside the horizon. Every base price
//! must succeed. Every roll must be finite or return the specified diagnostic
//! for an unsupported state in [`EXPECTED_FAILURES`].
//!
//! Set `THETA_SURVEY_OUT=<prefix>` to write each family and horizon survey as
//! `<prefix>.<family>.<horizon>`, one tab-separated line per run.

use super::pricing_common::resolve_market;
use super::schema::GoldenFixture;
use super::walk::collect_fixture_paths_under;
use crate::instruments::pricing_cases::{pricing_case_inputs, pricing_cases};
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
    // Bond futures are physically delivered; horizons reaching `delivery_start`
    // are intentionally rejected in favor of the typed delivery result.
    (
        "golden/regression_goldens/bond_future/ust_ty_10y_front_month",
        &["6M"],
        "theta horizon reaches physical delivery",
    ),
    (
        "golden/quantlib/bond_future/ust_10y_bond_future_quantlib",
        &["6M"],
        "theta horizon reaches physical delivery",
    ),
];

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
                    unexpected.push(format!(
                        "{} {label}: base valuation failed: {base_error}",
                        case.name
                    ));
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

/// Runs the requested horizons against one set of resolved markets.
fn assert_theta_finite(family: &str, cases: &[Case], horizons: &[(&str, u32, &str)]) {
    let mut unexpected = Vec::new();
    for &horizon in horizons {
        let (report, failures) = survey(cases, horizon);
        if let Ok(prefix) = std::env::var("THETA_SURVEY_OUT") {
            let path = format!("{prefix}.{family}.{}", horizon.0);
            std::fs::write(&path, report.join("\n") + "\n").expect("write theta survey");
        }
        unexpected.extend(failures);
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

#[test]
fn theta_is_finite_bloomberg_goldens() {
    let cases = golden_cases(golden_paths("pricing/bloomberg"));
    assert_theta_finite("bloomberg", &cases, &HORIZONS);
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
            assert_theta_finite(
                stringify!($family),
                &$family(),
                std::slice::from_ref(&HORIZONS[$horizon]),
            );
        }
    )*};
}

theta_tests! {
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

/// First three payment dates (or all if fewer) from the contractual
/// schedules in the catalogue. Dollar rolls use SIFMA class A. The listed
/// limits are cash units, comfortably below a missed principal exchange for
/// these cases. This is a discontinuity check, separate from the numerical
/// theta references. Missing lifecycle data must raise the stated error on
/// the exact date. A missing or changed schedule cannot reduce coverage.
#[test]
fn one_day_theta_across_cashflow_dates_is_never_notional_sized() {
    use finstack_quant_core::dates::parse_iso_date;
    use std::collections::BTreeSet;
    // Physical deliveries do not have a standalone schedule. The levered
    // office example supplies DCF terms but no acquisition price.
    // Both variance examples have future observations. Neither payment
    // can enter a contractual cash ladder until the last fixing is public.
    const SCHEDULE_ERRORS: &[(&str, &str)] = &[
        ("agency_tba", "has no standalone cashflow schedule"),
        (
            "bond_future",
            "BondFuture physical delivery cannot be represented as a standalone cashflow schedule",
        ),
        (
            "fx_variance_swap",
            "payoff is contingent on unpublished observations",
        ),
        ("levered_real_estate_equity", "purchase_price is required"),
        (
            "variance_swap",
            "settlement is contingent until all official observations are available",
        ),
    ];
    const MISSING_RESET: &str = "requires fixings for index 'USD-SOFR-3M' on 2023-12-28";
    type Payment = (&'static str, Result<f64, &'static str>);
    const PAYMENTS: &[(&str, &[Payment])] = &[
        (
            "agency_cmo",
            &[
                ("2024-02-26", Ok(100_000.0)),
                ("2024-03-25", Ok(100_000.0)),
                ("2024-04-25", Ok(100_000.0)),
            ],
        ),
        (
            "agency_mbs_passthrough",
            &[
                ("2024-01-25", Ok(4_000.0)),
                ("2024-02-26", Ok(4_000.0)),
                ("2024-03-25", Ok(4_000.0)),
            ],
        ),
        (
            "asset_backed_facility",
            &[
                ("2024-04-15", Ok(1_000_000.0)),
                ("2024-07-15", Ok(1_000_000.0)),
                ("2024-10-15", Ok(1_000_000.0)),
            ],
        ),
        (
            "bond",
            &[
                ("2024-01-15", Ok(100_000.0)),
                ("2024-07-15", Ok(100_000.0)),
                ("2025-01-15", Ok(100_000.0)),
            ],
        ),
        (
            "commodity_forward",
            &[(
                "2025-03-18",
                Err("requires an observed settlement price or spot_id"),
            )],
        ),
        (
            "convertible_bond",
            &[("2025-07-01", Ok(100.0)), ("2026-01-01", Ok(100.0))],
        ),
        (
            "deposit",
            &[("2024-01-03", Ok(10_000.0)), ("2024-07-01", Ok(10_000.0))],
        ),
        (
            "dollar_roll",
            &[
                ("2026-03-12", Ok(1_000_000.0)),
                ("2026-04-13", Ok(1_000_000.0)),
            ],
        ),
        ("fx_forward", &[("2025-06-15", Ok(100_000.0))]),
        ("fx_spot", &[("2024-01-02", Ok(100_000.0))]),
        (
            "fx_swap",
            &[("2024-01-05", Ok(100_000.0)), ("2024-07-05", Ok(100_000.0))],
        ),
        (
            "inflation_linked_bond",
            &[
                ("2024-07-15", Ok(100_000.0)),
                ("2025-01-15", Ok(100_000.0)),
                ("2025-07-15", Ok(100_000.0)),
            ],
        ),
        (
            "repo",
            &[
                ("2024-01-02", Ok(1_000_000.0)),
                ("2024-01-09", Ok(1_000_000.0)),
            ],
        ),
        (
            "revolving_credit",
            &[
                ("2024-01-01", Err(MISSING_RESET)),
                ("2024-03-01", Err(MISSING_RESET)),
                (
                    "2024-04-01",
                    Err("draw/repay event dated 2024-03-01 is on or before the simulation anchor"),
                ),
            ],
        ),
        (
            "structured_credit",
            &[
                ("2024-04-01", Ok(1_000_000.0)),
                ("2024-07-01", Ok(1_000_000.0)),
                ("2024-10-01", Ok(1_000_000.0)),
            ],
        ),
        (
            "structured_credit_tranche",
            &[
                ("2024-04-01", Ok(1_000_000.0)),
                ("2024-07-01", Ok(1_000_000.0)),
                ("2024-10-01", Ok(1_000_000.0)),
            ],
        ),
        (
            "term_loan",
            &[
                ("2024-01-01", Ok(1_000_000.0)),
                ("2024-04-01", Ok(1_000_000.0)),
                ("2024-07-01", Ok(1_000_000.0)),
            ],
        ),
        (
            "xccy_swap",
            &[
                ("2024-01-03", Ok(1_000_000.0)),
                (
                    "2024-04-03",
                    Err("requires fixings for index 'USD-SOFR-3M' on 2024-01-03"),
                ),
                (
                    "2024-07-03",
                    Err("requires fixings for index 'USD-SOFR-3M' on 2024-04-03"),
                ),
            ],
        ),
    ];

    let cases = registry_cases();
    let theta = ["theta".to_string()];
    let mut failures = Vec::new();
    let mut covered = BTreeSet::new();
    for case in &cases {
        let name = case.name.strip_prefix("registry/").expect("registry case");
        let parsed = parse_boxed_instrument_from_json(&case.instrument, None, None)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let as_of = parse_iso_date(&case.as_of).expect("case as_of");
        let schedule = parsed
            .as_instrument()
            .cashflow_schedule(&case.market, as_of);
        if let Some(&(_, reason)) = SCHEDULE_ERRORS.iter().find(|(kind, _)| *kind == name) {
            assert!(covered.insert(name), "duplicate case: {name}");
            let error = schedule.expect_err("expected schedule validation to fail");
            assert!(
                matches!(&error, finstack_quant_core::Error::Validation(message) if message.contains(reason)),
                "{name}: expected {reason}, got {error}",
            );
            continue;
        }
        let schedule = match schedule {
            Ok(schedule) => schedule,
            Err(error) => {
                failures.push(format!("{name} schedule failed: {error}"));
                continue;
            }
        };
        let flows = schedule.get_flows();
        let principal = flows.iter().any(|flow| flow.get_kind().is_principal_like());
        let Some((_, payments)) = PAYMENTS.iter().find(|(kind, _)| *kind == name) else {
            if principal {
                failures.push(format!(
                    "{name}: principal schedule missing from payment cases"
                ));
            }
            continue;
        };
        assert!(covered.insert(name), "duplicate case: {name}");
        assert!(principal, "{name}: missing contractual principal");
        let dates: BTreeSet<_> = flows
            .iter()
            .map(|flow| flow.get_date())
            .filter(|d| *d > as_of)
            .collect();
        let expected: Vec<_> = payments
            .iter()
            .map(|(d, _)| parse_iso_date(d).expect("payment date"))
            .collect();
        assert_eq!(
            dates.into_iter().take(3).collect::<Vec<_>>(),
            expected,
            "{name} payment dates"
        );
        let one_day = json!({"theta_period": {"count": 1, "unit": "days"}});
        for &(date, outcome) in *payments {
            let start = parse_iso_date(date)
                .expect("payment date")
                .previous_day()
                .expect("day before payment");
            let actual = price_at(case, &start.to_string(), &theta, one_day.as_object());
            match (actual, outcome) {
                (Ok(Some(value)), Ok(limit)) if value.abs() < limit => {}
                (Err(error), Err(reason)) if error.contains(reason) => {}
                (actual, expected) => failures.push(format!(
                    "{name} from {start}: {actual:?}, expected {expected:?}"
                )),
            }
        }
    }
    assert_eq!(
        covered,
        PAYMENTS
            .iter()
            .map(|(name, _)| *name)
            .chain(SCHEDULE_ERRORS.iter().map(|(name, _)| *name))
            .collect::<BTreeSet<_>>(),
        "registry payment and schedule validation cases"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Rolled companion to [`one_day_theta_across_cashflow_dates_is_never_notional_sized`]:
/// advances both market (projected fixings + `condition_from`) and instrument
/// (`theta_observed_state`) from opening `as_of` to `payment_date - 1D` so
/// continuity across cashflow dates is verified without artificial unrolled jumps.
#[test]
fn rolled_one_day_theta_across_cashflow_dates_is_never_notional_sized() {
    use finstack_quant_core::dates::parse_iso_date;
    use finstack_quant_valuations::metrics::MetricId;

    const CASES: &[(&str, &[(&str, f64)])] = &[
        (
            "revolving_credit",
            &[
                ("2024-01-01", 1_000_000.0),
                ("2024-03-01", 1_000_000.0),
                ("2024-04-01", 1_000_000.0),
            ],
        ),
        (
            "xccy_swap",
            &[
                ("2024-01-03", 1_000_000.0),
                ("2024-04-03", 1_000_000.0),
                ("2024-07-03", 1_000_000.0),
            ],
        ),
        ("commodity_forward", &[("2025-03-18", 1_000_000.0)]),
    ];

    let all_cases = registry_cases();
    let one_day = json!({"theta_period": {"count": 1, "unit": "days"}});
    for &(name, payments) in CASES {
        let case = all_cases
            .iter()
            .find(|c| c.name == format!("registry/{name}"))
            .unwrap_or_else(|| panic!("missing registry/{name}"));
        let opening_as_of = parse_iso_date(&case.as_of).expect("case as_of");
        let opening_parsed =
            parse_boxed_instrument_from_json(&case.instrument, one_day.as_object(), None)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        let opening_inst = opening_parsed.as_instrument();
        let observations = opening_inst
            .projected_fixing_observations(&case.market, opening_as_of)
            .unwrap_or_else(|e| panic!("{name} projected fixings: {e}"));
        for &(date, limit) in payments {
            let start = parse_iso_date(date)
                .expect("payment date")
                .previous_day()
                .expect("day before payment");
            let rolled_market = if start > opening_as_of {
                finstack_quant_cashflows::fixings::project_fixing_observations(
                    &case.market,
                    &observations,
                    opening_as_of,
                    start,
                )
                .and_then(|m| m.condition_from(opening_as_of, start))
                .unwrap_or_else(|e| panic!("{name} roll market to {start}: {e}"))
            } else {
                case.market.clone()
            };
            let observed = if start > opening_as_of {
                opening_inst
                    .theta_observed_state(
                        &case.market,
                        opening_as_of,
                        start,
                        opening_inst.default_model(),
                    )
                    .unwrap_or_else(|e| panic!("{name} observed state to {start}: {e}"))
            } else {
                None
            };
            let target = observed.as_deref().unwrap_or(opening_inst);
            let result = target
                .price_with_metrics(
                    &rolled_market,
                    start,
                    &[MetricId::Theta],
                    PricingOptions::default().with_recalibration_provider(Arc::new(
                        CachedRecalibrationProvider::default(),
                    )),
                )
                .unwrap_or_else(|e| panic!("{name} theta from {start}: {e}"));
            let theta = result
                .measures
                .get("theta")
                .copied()
                .unwrap_or_else(|| panic!("{name} missing theta measure from {start}"));
            assert!(
                theta.is_finite() && theta.abs() < limit,
                "{name} from {start}: theta={theta} exceeded limit {limit}"
            );
        }
    }
}
