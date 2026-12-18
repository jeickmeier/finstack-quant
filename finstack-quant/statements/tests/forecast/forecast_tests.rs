//! Tests for forecast methods.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, ForecastMethod, ForecastSpec};
use indexmap::indexmap;

#[test]
fn test_forward_fill_forecast() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q2")).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(ForecastMethod::ForwardFill, indexmap! {}).unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Q1-Q2 are actuals
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(100_000.0)
    );
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 2).expect("valid period fixture")
        ),
        Some(110_000.0)
    );

    // Q3-Q4 should forward fill from Q2
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture")
        ),
        Some(110_000.0)
    );
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 4).expect("valid period fixture")
        ),
        Some(110_000.0)
    );
}

#[test]
fn test_growth_pct_forecast() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.05) },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Q1 is actual
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(100_000.0)
    );

    // Q2-Q4 should grow by 5% per quarter
    let q2 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    let q3 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q4 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 4).expect("valid period fixture"),
        )
        .unwrap();

    assert!((q2 - 105_000.0).abs() < 1.0);
    assert!((q3 - 110_250.0).abs() < 1.0);
    assert!((q4 - 115_762.5).abs() < 1.0);
}

#[test]
fn test_growth_pct_negative() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q3", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::growth(-0.1), // -10% decline
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let q2 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    let q3 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();

    assert!((q2 - 90_000.0).abs() < 1.0);
    assert!((q3 - 81_000.0).abs() < 1.0);
}

#[test]
fn test_curve_pct_forecast() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::CurvePct,
                indexmap! {
                    "curve".into() => serde_json::json!([0.05, 0.06, 0.05])
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Q1 is actual
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(100_000.0)
    );

    // Q2-Q4 should apply curve rates
    let q2 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    let q3 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q4 = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 4).expect("valid period fixture"),
        )
        .unwrap();

    assert!((q2 - 105_000.0).abs() < 1.0); // 100k * 1.05
    assert!((q3 - 111_300.0).abs() < 1.0); // 105k * 1.06
    assert!((q4 - 116_865.0).abs() < 1.0); // 111.3k * 1.05
}

#[test]
fn test_override_forecast() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::Override,
                indexmap! {
                    "overrides".into() => serde_json::json!({
                        "2025Q2": 120_000.0,
                        "2025Q4": 140_000.0,
                    })
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Q1 is actual
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(100_000.0)
    );

    // Q2 and Q4 have overrides, Q3 forward fills from Q2
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 2).expect("valid period fixture")
        ),
        Some(120_000.0)
    );
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture")
        ),
        Some(120_000.0)
    ); // Forward fill
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 4).expect("valid period fixture")
        ),
        Some(140_000.0)
    );
}

#[test]
fn test_forecast_with_formula_fallback() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q2")).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.05) },
            )
            .unwrap(),
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Revenue should be forecasted
    let q3_revenue = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    assert!((q3_revenue - 115_500.0).abs() < 1.0);

    // COGS should use formula based on forecasted revenue
    let q3_cogs = results
        .get(
            "cogs",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    assert!((q3_cogs - 69_300.0).abs() < 1.0);
}

#[test]
fn test_multiple_periods_with_forecast() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder
            .periods("2025Q1..2026Q4", Some("2025Q2"))
            .unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(105_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.03) },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Check that all periods are evaluated
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2025, 3).expect("valid period fixture")
            )
            .is_some()
    );
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2025, 4).expect("valid period fixture")
            )
            .is_some()
    );
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2026, 1).expect("valid period fixture")
            )
            .is_some()
    );
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2026, 4).expect("valid period fixture")
            )
            .is_some()
    );

    // Verify compounding over longer period
    let q1_2026 = results
        .get(
            "revenue",
            &PeriodId::quarter(2026, 1).expect("valid period fixture"),
        )
        .unwrap();
    // Q1 2026 should be Q2 2025 (105000) * 1.03^3 = 114736.335
    assert!((q1_2026 - 114_736.335).abs() < 10.0); // Should be growing with 3% compound
}

#[test]
fn test_forecast_pl_model() {
    let model = {
        let mut model_builder = ModelBuilder::new("P&L with Forecasts");
        model_builder
            .periods("2025Q1..2025Q4", Some("2025Q2"))
            .unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(10_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(11_000_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.05) },
            )
            .unwrap(),
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder.value(
            "opex",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(2_000_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(2_100_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "opex",
            ForecastSpec::from_params(ForecastMethod::ForwardFill, indexmap! {}).unwrap(),
        );
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder
            .compute("operating_income", "gross_profit - opex")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Check Q3 values (forecast period)
    let q3_revenue = results
        .get(
            "revenue",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q3_cogs = results
        .get(
            "cogs",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q3_opex = results
        .get(
            "opex",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q3_gross_profit = results
        .get(
            "gross_profit",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();
    let q3_operating_income = results
        .get(
            "operating_income",
            &PeriodId::quarter(2025, 3).expect("valid period fixture"),
        )
        .unwrap();

    assert!((q3_revenue - 11_550_000.0).abs() < 10.0);
    assert!((q3_cogs - 6_930_000.0).abs() < 10.0);
    assert!((q3_opex - 2_100_000.0).abs() < 10.0);
    assert!((q3_gross_profit - 4_620_000.0).abs() < 10.0);
    assert!((q3_operating_income - 2_520_000.0).abs() < 10.0);
}

#[test]
fn test_normal_forecast_deterministic() {
    let model1 = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::Normal,
                indexmap! {
                    "mean".into() => serde_json::json!(100_000.0),
                    "std_dev".into() => serde_json::json!(15_000.0),
                    "seed".into() => serde_json::json!("42"),
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let model2 = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::Normal,
                indexmap! {
                    "mean".into() => serde_json::json!(100_000.0),
                    "std_dev".into() => serde_json::json!(15_000.0),
                    "seed".into() => serde_json::json!("42"),
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator1 = Evaluator::new();
    let results1 = evaluator1.evaluate(&model1).unwrap();

    let mut evaluator2 = Evaluator::new();
    let results2 = evaluator2.evaluate(&model2).unwrap();

    // Independent c1/v1 SHA-256 stream, O’Neill PCG XSL-RR 128/64 and
    // Box–Muller worksheet. Absolute tolerance covers f64 libm roundoff.
    for (q, expected) in [
        (2, 180122.56668579183),
        (3, 282570.6218211253),
        (4, 394268.48996881786),
    ] {
        let period = PeriodId::quarter(2025, q).unwrap();
        let first = results1.get("revenue", &period).expect("seeded revenue");
        let second = results2.get("revenue", &period).expect("replayed revenue");
        assert_eq!(first, second);
        assert!((first - expected).abs() < 1e-8, "Q{q} revenue {first}");
    }
}

#[test]
fn test_lognormal_forecast_always_positive() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::LogNormal,
                indexmap! {
                    "mean".into() => serde_json::json!(11.5),
                    "std_dev".into() => serde_json::json!(0.15),
                    "seed".into() => serde_json::json!("42"),
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // All forecasted values should be positive
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2025, 2).expect("valid period fixture")
            )
            .unwrap()
            > 0.0
    );
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2025, 3).expect("valid period fixture")
            )
            .unwrap()
            > 0.0
    );
    assert!(
        results
            .get(
                "revenue",
                &PeriodId::quarter(2025, 4).expect("valid period fixture")
            )
            .unwrap()
            > 0.0
    );
}

/// As-of visibility: an actual hidden by the cutoff is unavailable, not
/// forecast (a forecast is eligible only in a forecast period), and it is not
/// a forecast base either: the slot before the suffix has no visible value,
/// so the forecast is unavailable with a reason. Nothing reads the hidden
/// value.
#[test]
fn test_as_of_hidden_actual_is_unavailable_and_is_not_a_forecast_base() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::Month;

    let model = {
        let mut model_builder = ModelBuilder::new("as-of-forecast");
        model_builder.periods("2025Q1..Q4", Some("2025Q2")).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                // Future actual hidden by as_of: must never anchor the forecast.
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(999_000.0),
                ),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.10) },
            )
            .unwrap(),
        );
        // Each observation is published on its period's exclusive end.
        model_builder
            .availability_dates(
                "revenue",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        Date::from_calendar_date(2025, Month::April, 1).unwrap(),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        Date::from_calendar_date(2025, Month::July, 1).unwrap(),
                    ),
                ],
            )
            .unwrap();
        model_builder.source_snapshot("original");
        model_builder.build().unwrap()
    };

    // Q1 is published on the cutoff day; Q2 is published later and stays
    // hidden.
    let as_of = Date::from_calendar_date(2025, Month::April, 1).unwrap();
    let mut evaluator = Evaluator::new();
    let results = evaluator
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            as_of,
            finstack_quant_statements::evaluator::ObservationCutoff::Through(as_of),
        )
        .expect("hidden actuals must resolve through the forecast, not hard-error");

    // Q1 is visible: its availability date is the cutoff day (inclusive).
    assert_eq!(
        results.get(
            "revenue",
            &PeriodId::quarter(2025, 1).expect("valid period fixture")
        ),
        Some(100_000.0)
    );

    use finstack_quant_statements::evaluator::UnavailableReason;
    let reason = |quarter: u8| {
        results
            .get_cell(
                "revenue",
                &PeriodId::quarter(2025, quarter).expect("valid period fixture"),
            )
            .expect("cell")
            .reason
    };
    assert_eq!(reason(2), Some(UnavailableReason::HiddenByCutoff));
    for quarter in [3, 4] {
        assert_eq!(
            reason(quarter),
            Some(UnavailableReason::MissingForecastBase)
        );
    }
}

#[test]
fn test_explicit_availability_date_controls_actual_visibility() {
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::Month;

    let q4_2024 = PeriodId::quarter(2024, 4).expect("valid period fixture");
    let q1_2025 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let q2_2025 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let release_date = Date::from_calendar_date(2025, Month::May, 15).unwrap();
    let model = {
        let mut model_builder = ModelBuilder::new("dated-actual");
        model_builder
            .periods("2024Q4..2025Q2", Some("2025Q1"))
            .unwrap();
        model_builder.value(
            "revenue",
            &[
                (q4_2024, AmountOrScalar::scalar(100.0)),
                (q1_2025, AmountOrScalar::scalar(999.0)),
            ],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(
                ForecastMethod::GrowthPct,
                indexmap! { "rate".into() => serde_json::json!(0.10) },
            )
            .unwrap(),
        );
        model_builder
            .availability_dates(
                "revenue",
                &[
                    (
                        q4_2024,
                        Date::from_calendar_date(2025, Month::January, 1).unwrap(),
                    ),
                    (q1_2025, release_date),
                ],
            )
            .unwrap();
        model_builder.source_snapshot("original");
        model_builder.build().unwrap()
    };

    let before_release = Date::from_calendar_date(2025, Month::April, 1).unwrap();
    let mut evaluator = Evaluator::new();
    let hidden = evaluator
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            before_release,
            finstack_quant_statements::evaluator::ObservationCutoff::Through(before_release),
        )
        .unwrap();
    // Before the release Q1 is hidden: it is unavailable, and it leaves the
    // forecast that follows it without a base.
    use finstack_quant_statements::evaluator::UnavailableReason;
    assert_eq!(
        hidden.get_cell("revenue", &q1_2025).unwrap().reason,
        Some(UnavailableReason::HiddenByCutoff)
    );
    assert_eq!(
        hidden.get_cell("revenue", &q2_2025).unwrap().reason,
        Some(UnavailableReason::MissingForecastBase)
    );

    let mut evaluator = Evaluator::new();
    let visible = evaluator
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            release_date,
            finstack_quant_statements::evaluator::ObservationCutoff::Through(release_date),
        )
        .unwrap();
    assert_eq!(visible.get("revenue", &q1_2025), Some(999.0));
    assert!((visible.get("revenue", &q2_2025).unwrap() - 1_098.9).abs() < 1e-12);
}

/// Two stochastic nodes configured with the same seed must not share
/// identical shock paths in single-run mode (the node id is mixed into the
/// effective seed, matching Monte Carlo mode).
#[test]
fn test_single_run_stochastic_nodes_with_shared_seed_diverge() {
    let model = {
        let mut model_builder = ModelBuilder::new("shared-seed");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "a",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "a",
            ForecastSpec::from_params(
                ForecastMethod::Normal,
                indexmap! {
                    "mean".into() => serde_json::json!(0.0),
                    "std_dev".into() => serde_json::json!(1_000.0),
                    "seed".into() => serde_json::json!("42"),
                },
            )
            .unwrap(),
        );
        model_builder.value(
            "b",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "b",
            ForecastSpec::from_params(
                ForecastMethod::Normal,
                indexmap! {
                    "mean".into() => serde_json::json!(0.0),
                    "std_dev".into() => serde_json::json!(1_000.0),
                    "seed".into() => serde_json::json!("42"),
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    let a_q2 = results
        .get(
            "a",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    let b_q2 = results
        .get(
            "b",
            &PeriodId::quarter(2025, 2).expect("valid period fixture"),
        )
        .unwrap();
    assert_ne!(
        a_q2, b_q2,
        "independent stochastic nodes sharing a seed must not draw identical shocks"
    );

    // Determinism is preserved: re-running gives identical values.
    let mut evaluator2 = Evaluator::new();
    let results2 = evaluator2.evaluate(&model).unwrap();
    assert_eq!(
        results2
            .get(
                "a",
                &PeriodId::quarter(2025, 2).expect("valid period fixture")
            )
            .unwrap(),
        a_q2
    );
}
