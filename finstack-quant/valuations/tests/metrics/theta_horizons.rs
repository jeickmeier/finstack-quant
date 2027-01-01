//! Theta runs at 1D, 1M and 6M for every regression pin and every registry
//! example (UI pricing case).
//!
//! Theta holds the market fixed and rolls the valuation date, so the rolled
//! repricing crosses every index fixing inside the horizon. Every base price
//! must succeed. Every roll must be finite or return the specified diagnostic
//! for an unsupported state.
//!
//! Set `THETA_SURVEY_OUT=<prefix>` to write each family and horizon survey as
//! `<prefix>.<family>.<horizon>`, one tab-separated line per run.

use crate::instruments::pricing_cases::{pricing_case_inputs, pricing_cases};
use crate::pins::{self, PINS};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// Theta horizons as `(label, metric_pricing_overrides.theta_period)`.
const HORIZONS: [(&str, u32, &str); 3] =
    [("1D", 1, "days"), ("1M", 1, "months"), ("6M", 6, "months")];

/// `(case, horizons, diagnostic substring)` for a known theta limitation.
/// A different error or a successful roll fails the test.
type ExpectedFailure = (&'static str, &'static [&'static str], &'static str);

/// Bond futures are physically delivered; horizons reaching `delivery_start`
/// are intentionally rejected in favor of the typed delivery result.
const EXPECTED_FAILURES: &[ExpectedFailure] = &[
    (
        "pin/bond_future/ust_ty_10y_front_month",
        &["6M"],
        "BondFuture theta horizon passes delivery window end on 2026-06-30",
    ),
    (
        "pin/equity_option/bs_short_dated_1m",
        &["1M", "6M"],
        "requires an exercise/expiry observation from expiry 2026-05-29 onward",
    ),
    (
        "pin/fx_option/gk_eurusd_otm_call_6m",
        &["6M"],
        "lists no cashflows and its value on that date leaves the payment out",
    ),
    (
        "pin/fx_option/gk_eurusd_25d_call",
        &["6M"],
        "lists no cashflows and its value on that date leaves the payment out",
    ),
    (
        "pin/fx_option/gk_eurusd_atm_3m",
        &["6M"],
        "lists no cashflows and its value on that date leaves the payment out",
    ),
    (
        "pin/equity_future/spx_es_3m",
        &["6M"],
        "requires settlement_price after last_trading_date",
    ),
    (
        "pin/ir_future/sofr_1m_serial",
        &["1M", "6M"],
        "requires settlement_price after last_trading_date",
    ),
    (
        "pin/ir_future/sofr_3m_quarterly",
        &["6M"],
        "requires settlement_price after last_trading_date",
    ),
    // CASHFLOWS-013 §6. The October 30 horizon settles November 3,
    // in the Oct 30–Jan 30 accrual. The coupon pays on Friday Jan 29,
    // before accrual ends. Its cash quotation is outside the supported profile.
    (
        "pin/term_loan/term_loan_b_5y_floating",
        &["6M"],
        "cash quotation requires an unsplit original accrual ending by payment on 2027-01-29",
    ),
];

const REGISTRY_EXPECTED_FAILURES: &[ExpectedFailure] = &[
    (
        "registry/agency_cmo",
        &["6M"],
        "requires explicit last_paid_accrual_end or factor_vintage",
    ),
    (
        "registry/agency_mbs_passthrough",
        &["6M"],
        "opening accrual month (2024-01-01) is stale",
    ),
    (
        "registry/autocallable",
        &["6M"],
        "has no entry in past_fixings",
    ),
    (
        "registry/cliquet_option",
        &["6M"],
        "missing reset 2024-03-29 in past_fixings",
    ),
    (
        "registry/commodity_future",
        &["1D", "1M", "6M"],
        "complete contractual cashflow schedule is unavailable while trading is live",
    ),
    (
        "registry/equity_option",
        &["6M"],
        "requires an exercise/expiry observation from expiry 2024-06-21 onward",
    ),
    (
        "registry/fx_future",
        &["1D", "1M", "6M"],
        "complete contractual cashflow schedule is unavailable while live before final settlement",
    ),
    (
        "registry/fx_variance_swap",
        &["1M", "6M"],
        "is out of bounds [0.01, 40]",
    ),
];

struct Case {
    name: String,
    instrument: String,
    market: MarketContext,
    as_of: String,
    model: String,
}

fn pin_cases() -> Vec<Case> {
    PINS.iter()
        .map(|name| {
            let pin = pins::load(name);
            let mut market = pin.market();
            if *name == "irs/usd_5y_term_irs_self_test" {
                // This calibration snapshot starts before the first term reset.
                market.insert_series_mut(
                    ScalarTimeSeries::new(
                        "FIXING:USD-SOFR-3M",
                        vec![],
                        Some(Currency::USD),
                        SeriesInterpolation::Step,
                        SeriesExtrapolation::Error,
                    )
                    .expect("term IRS projection destination"),
                );
            }
            Case {
                name: format!("pin/{name}"),
                market,
                instrument: pin.instrument.to_string(),
                as_of: pin.metadata.valuation_date,
                model: pin.model,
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
    Ok(result.get_measures().get("theta").copied())
}

/// Theta survey of one fixture family at one horizon.
///
/// Returns `(report, unexpected)`: one tab-separated survey line per run, and
/// the runs whose outcome contradicts `expected_failures`. A base error is
/// reported separately and cannot satisfy an expected theta error.
fn survey(
    cases: &[Case],
    (label, count, unit): (&str, u32, &str),
    expected_failures: &[ExpectedFailure],
) -> (Vec<String>, Vec<String>) {
    let theta = ["theta".to_string()];
    let overrides = json!({"theta_period": {"count":count,"unit":unit}});
    let mut report = Vec::new();
    let mut unexpected = Vec::new();
    for case in cases {
        let expected = expected_failures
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
fn assert_theta_finite(
    family: &str,
    cases: &[Case],
    horizons: &[(&str, u32, &str)],
    expected_failures: &[ExpectedFailure],
) {
    let mut unexpected = Vec::new();
    for &horizon in horizons {
        let (report, failures) = survey(cases, horizon, expected_failures);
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

#[test]
fn theta_is_finite_for_pins() {
    assert_theta_finite("pins", &pin_cases(), &HORIZONS, EXPECTED_FAILURES);
}

#[test]
fn theta_is_finite_for_registry_examples() {
    assert_theta_finite(
        "registry",
        &registry_cases(),
        &HORIZONS,
        REGISTRY_EXPECTED_FAILURES,
    );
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
    // CASHFLOWS-015. A contingent payoff with no modeled export must fail
    // explicitly. The independent finite-theta survey still prices every one.
    const UNMODELED: &str = "unsupported cashflow schedule for unmodeled payoff";
    const SCHEDULE_ERRORS: &[(&str, &str)] = &[
        (
            "asian_option",
            "AsianOption complete contractual cashflow schedule is unavailable while future fixings remain",
        ),
        (
            "barrier_option",
            "BarrierOption complete contractual cashflow schedule is unavailable while payoff remains contingent",
        ),
        ("basket", UNMODELED),
        (
            "bermudan_swaption",
            "Bermudan swaption has no fixed contractual cashflow schedule before exercise and settlement determination",
        ),
        (
            "callable_range_accrual",
            "CallableRangeAccrual complete contractual cashflow schedule is unavailable while coupons and call decisions are contingent",
        ),
        ("cds_option", UNMODELED),
        (
            "commodity_asian_option",
            "CommodityAsianOption complete contractual cashflow schedule is unavailable while future fixings remain",
        ),
        (
            "commodity_future",
            "CommodityFuture 'SGX-IRON-ORE-DEC26' complete contractual cashflow schedule is unavailable while trading is live",
        ),
        ("commodity_future_option", UNMODELED),
        (
            "commodity_spot_option",
            "CommoditySpotOption complete contractual cashflow schedule is unavailable before expiry exercise",
        ),
        (
            "commodity_spread_option",
            "CommoditySpreadOption complete contractual cashflow schedule is unavailable before expiry fixing",
        ),
        (
            "commodity_swaption",
            "CommoditySwaption complete contractual cashflow schedule is unavailable before expiry exercise",
        ),
        ("composite", UNMODELED),
        (
            "dollar_roll",
            "is a physically settled forward pair and has no standalone money-only cashflow schedule",
        ),
        ("equity_future_option", UNMODELED),
        (
            "fx_barrier_option",
            "FxBarrierOption cashflow schedule requires a recorded at-hit, confirmed deferred rebate, or earned expiry settlement",
        ),
        (
            "fx_digital_option",
            "FxDigitalOption complete contractual cashflow schedule is unavailable before expiry fixing",
        ),
        (
            "fx_future",
            "FxFuture complete contractual cashflow schedule is unavailable while live before final settlement",
        ),
        ("fx_future_option", UNMODELED),
        (
            "fx_option",
            "FxOption complete contractual cashflow schedule is unavailable before expiry",
        ),
        (
            "fx_touch_option",
            "FxTouchOption cashflow schedule requires a recorded at-hit or confirmed expiry settlement",
        ),
        ("interest_rate_future_option", UNMODELED),
        (
            "lookback_option",
            "LookbackOption complete contractual cashflow schedule is unavailable while observations or terminal fixing remain",
        ),
        (
            "quanto_option",
            "QuantoOption complete contractual cashflow schedule is unavailable before expiry fixing",
        ),
        (
            "range_accrual",
            "RangeAccrual complete contractual cashflow schedule is unavailable while future observations remain",
        ),
        (
            "snowball",
            "Snowball complete contractual cashflow schedule is unavailable while future coupons are contingent",
        ),
        (
            "swaption",
            "European swaption has no fixed contractual cashflow schedule before exercise and settlement determination",
        ),
        (
            "tarn",
            "TARN complete contractual cashflow schedule is unavailable while future coupons and redemption are contingent",
        ),
        ("volatility_index_future_option", UNMODELED),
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
    const MISSING_RESET: &str = "Missing fixing for 'USD-SOFR-3M' on 2023-12-28 in series 'FIXING:USD-SOFR-3M': no exact observation";
    type Payment = (&'static str, Result<f64, &'static str>);
    const PAYMENTS: &[(&str, &[Payment])] = &[
        (
            "agency_cmo",
            &[
                (
                    "2024-02-26",
                    Err("requires explicit last_paid_accrual_end or factor_vintage"),
                ),
                (
                    "2024-03-25",
                    Err("requires explicit last_paid_accrual_end or factor_vintage"),
                ),
                (
                    "2024-04-25",
                    Err("requires explicit last_paid_accrual_end or factor_vintage"),
                ),
            ],
        ),
        (
            "agency_mbs_passthrough",
            &[
                ("2024-02-26", Ok(4_000.0)),
                (
                    "2024-03-25",
                    Err("opening accrual month (2024-01-01) is stale"),
                ),
                (
                    "2024-04-25",
                    Err("opening accrual month (2024-01-01) is stale"),
                ),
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
            "convertible_bond",
            &[("2025-07-01", Ok(100.0)), ("2026-01-01", Ok(100.0))],
        ),
        (
            "deposit",
            &[("2024-01-03", Ok(10_000.0)), ("2024-07-01", Ok(10_000.0))],
        ),
        ("fx_forward", &[("2025-06-15", Ok(100_000.0))]),
        ("fx_spot", &[("2025-01-17", Ok(100_000.0))]),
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
                ("2024-04-01", Err(MISSING_RESET)),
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
                    Err(
                        "Missing fixing for 'USD-SOFR-3M' on 2024-01-03 in series 'FIXING:USD-SOFR-3M': no exact observation",
                    ),
                ),
                (
                    "2024-07-03",
                    Err(
                        "Missing fixing for 'USD-SOFR-3M' on 2024-04-03 in series 'FIXING:USD-SOFR-3M': no exact observation",
                    ),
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
            let error = match schedule {
                Err(error) => error,
                Ok(s) => panic!("{name}: expected schedule validation to fail, got {s:?}"),
            };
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
        for &(date, limit) in payments {
            let start = parse_iso_date(date)
                .expect("payment date")
                .previous_day()
                .expect("day before payment");
            let rolled_market = if start > opening_as_of {
                let observations = opening_inst
                    .projected_fixing_observations(&case.market, opening_as_of, start)
                    .unwrap_or_else(|e| panic!("{name} projected fixings: {e}"));
                finstack_quant_cashflows::fixings::roll_valuation_fixings(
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
                .get_measures()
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
