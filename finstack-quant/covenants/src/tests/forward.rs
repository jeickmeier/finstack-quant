use super::*;
use crate::engine::{Covenant, CovenantScope, CovenantType, IndeterminatePolicy, ThresholdSource};
use crate::{DatedMetricSeries, DatedMetrics};
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use time::Month;

fn march() -> Date {
    Date::from_calendar_date(2025, Month::March, 30).unwrap()
}

fn june() -> Date {
    Date::from_calendar_date(2025, Month::June, 30).unwrap()
}

fn row(date: Date, metrics: &[(&str, f64)]) -> DatedMetrics {
    DatedMetrics {
        date,
        is_actual: Some(false),
        metrics: metrics
            .iter()
            .map(|&(k, v)| (k.to_owned(), CovenantValue::Scalar(v)))
            .collect(),
    }
}

fn leverage_spec(label: &str, threshold: f64, metric_id: &str) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold },
            label,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        metric_id,
    )
    .with_denominator_metric("ebitda")
}

fn leverage(value: f64) -> DatedMetricSeries {
    DatedMetricSeries::new(vec![row(
        march(),
        &[("debt_to_ebitda", value), ("ebitda", 100.0)],
    )])
    .unwrap()
}

fn mc_config(num_paths: usize, antithetic: bool, seed: u64) -> CovenantForecastConfig {
    CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.25,
            reference_date: Date::from_calendar_date(2024, Month::December, 30)
                .expect("valid date"),
            num_paths,
            seed,
            antithetic,
        },
        Some(0.05),
    )
    .unwrap()
}

fn analytic_config(volatility: f64) -> CovenantForecastConfig {
    CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility,
            reference_date: Date::from_calendar_date(2024, Month::December, 30)
                .expect("valid date"),
        },
        Some(0.05),
    )
    .unwrap()
}

#[test]
fn explicit_missing_metric_surfaces_incomplete_outcome() {
    let spec = leverage_spec("leverage", 5.0, "adjusted_leverage");
    let model = leverage(4.0);
    let period = model.periods()[0];
    let fc = forecast_covenant_generic(
        &spec,
        &model,
        &[period],
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .expect("missing metric yields incomplete outcome");
    assert_eq!(fc.outcomes, [CovenantOutcome::Incomplete]);
    assert!(
        fc.missing_metrics[0]
            .as_deref()
            .unwrap()
            .contains("adjusted_leverage")
    );
    assert_eq!(fc.breach_probability, [None]);
}

#[test]
fn deterministic_headroom_positive_zero_breach_prob() {
    let spec = leverage_spec("max_debt_ebitda", 5.0, "debt_to_ebitda");
    let mts = DatedMetricSeries::new(vec![
        row(march(), &[("debt_to_ebitda", 4.0), ("ebitda", 100.0)]),
        row(june(), &[("debt_to_ebitda", 4.2), ("ebitda", 100.0)]),
    ])
    .unwrap();

    let fc = forecast_covenant_generic(
        &spec,
        &mts,
        mts.periods(),
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .expect("Forecast covenant should succeed in test");

    assert_eq!(fc.test_dates, [march(), june()]);
    assert!((fc.headroom[0].unwrap() - 0.20).abs() < 1e-14);
    assert!((fc.headroom[1].unwrap() - 0.16).abs() < 1e-14);
    assert_eq!(fc.breach_probability, [Some(0.0), Some(0.0)]);
    assert!(fc.first_breach_date.is_none());
}

#[test]
fn upper_bound_breach_keeps_the_ten_sigma_normal_tail() {
    let probability =
        lognormal_breach_probability(BoundKind::AtMost, 1.0, 13_359.726_829_661_873, 1.0, 1.0)
            .expect("valid stochastic forecast");
    let reference = 7.619_853_024_160_526e-24;
    assert!((probability / reference - 1.0).abs() < 1e-10);
}

#[test]
fn stochastic_breach_probability_moves_with_vol() {
    let (spec, mts, periods) = atm_spec_and_model();
    for (sigma, probability) in [
        (0.25, 0.475_261_827_528_551_45),
        (0.75, 0.426_164_512_617_516_76),
    ] {
        let config = CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: sigma,
                reference_date: Date::from_calendar_date(2024, Month::December, 30).unwrap(),
                num_paths: 10_000,
                seed: 42,
                antithetic: true,
            },
            Some(0.05),
        )
        .unwrap();
        let fc = forecast_covenant_generic(&spec, &mts, &periods, config).unwrap();
        assert_eq!(fc.test_dates, [march()]);
        assert!((fc.breach_probability[0].unwrap() - probability).abs() < 0.013);
    }
}

#[test]
fn nan_metric_is_rejected_deterministic_and_stochastic() {
    let spec = leverage_spec("max_debt_ebitda", 4.0, "debt_to_ebitda");
    let mts = DatedMetricSeries::new(vec![
        row(march(), &[("debt_to_ebitda", 3.0), ("ebitda", 100.0)]),
        row(june(), &[("debt_to_ebitda", f64::NAN), ("ebitda", 100.0)]),
    ])
    .unwrap();
    assert!(
        forecast_covenant_generic(
            &spec,
            &mts,
            mts.periods(),
            CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
        )
        .is_err()
    );
    assert!(
        forecast_covenant_generic(&spec, &mts, mts.periods(), mc_config(1_000, false, 42)).is_err()
    );
}

#[test]
fn negative_gross_leverage_omits_modeled_probability() {
    let mut spec = leverage_spec("max_debt_ebitda", 4.0, "debt_to_ebitda");
    spec.covenant.indeterminate_policy = IndeterminatePolicy::ContractualBreach;
    let mts = leverage(-10.0);
    let periods = mts.periods();

    let deterministic = forecast_covenant_generic(
        &spec,
        &mts,
        periods,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .expect("forecast should succeed");
    assert_eq!(deterministic.outcomes, [CovenantOutcome::Breached]);
    assert_eq!(deterministic.projected_values[0], None);
    assert_eq!(deterministic.headroom[0], None);
    assert_eq!(deterministic.breach_probability[0], None);
    assert_eq!(deterministic.first_breach_date, Some(march()));

    let stochastic = forecast_covenant_generic(&spec, &mts, periods, mc_config(1_000, false, 42))
        .expect("stochastic forecast should succeed");
    assert_eq!(stochastic.breach_probability[0], None);
    assert_eq!(stochastic.breach_probability_stderr[0], None);
}

#[test]
fn forecast_breaches_generic_rejects_nan_and_reports_incomplete() {
    let mut engine = CovenantEngine::default();
    engine.add_spec(leverage_spec("max_debt_ebitda", 4.0, "debt_to_ebitda"));
    engine.add_spec(
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinInterestCoverage { threshold: 2.0 },
                "min_interest_coverage",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "interest_coverage",
        )
        .with_denominator_metric("interest"),
    );

    let nan_mts = DatedMetricSeries::new(vec![row(
        march(),
        &[("debt_to_ebitda", f64::NAN), ("ebitda", 100.0)],
    )])
    .unwrap();
    assert!(
        forecast_breaches_generic(
            &engine,
            &nan_mts,
            nan_mts.periods(),
            CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
        )
        .is_err()
    );

    let missing_mts = DatedMetricSeries::new(vec![row(
        march(),
        &[("debt_to_ebitda", 5.0), ("ebitda", 100.0)],
    )])
    .unwrap();
    let batch = forecast_breaches_generic(
        &engine,
        &missing_mts,
        missing_mts.periods(),
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .unwrap();
    assert_eq!(batch.breaches.len(), 1);
    assert_eq!(batch.breaches[0].covenant_id, "max_debt_ebitda");
    let icr_cov = batch
        .coverage
        .iter()
        .find(|c| c.covenant_id == "min_interest_coverage")
        .unwrap();
    assert_eq!(icr_cov.outcome, CovenantOutcome::Incomplete);
}

#[test]
fn forecast_breaches_generic_reports_qualitative_in_coverage() {
    let mut engine = CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxTotalLeverage { threshold: 6.0 },
                "max_total_leverage",
                CovenantScope::Incurrence,
                Tenor::quarterly(),
                true,
                None,
            ),
            "total_leverage",
        )
        .with_denominator_metric("ebitda"),
        CovenantSpec::qualitative(Covenant::new(
            CovenantType::Negative {
                restriction: "No liens".into(),
            },
            "neg_liens",
            CovenantScope::Incurrence,
            Tenor::annual(),
            true,
            None,
        )),
    ]);

    let mts = DatedMetricSeries::new(vec![row(
        march(),
        &[("total_leverage", 6.5), ("ebitda", 100.0)],
    )])
    .unwrap();

    let batch = forecast_breaches_generic(
        &engine,
        &mts,
        mts.periods(),
        CovenantForecastConfig::deterministic(CovenantScope::Incurrence),
    )
    .expect("qualitative covenants appear in coverage, not batch error");
    assert_eq!(batch.breaches.len(), 1);
    assert_eq!(batch.breaches[0].covenant_id, "max_total_leverage");
    assert!(batch.coverage.iter().any(|c| c.covenant_id == "neg_liens"
        && c.outcome == CovenantOutcome::RequiresExternalAssessment));
    engine.specs.clear();
}

#[test]
fn test_forecast_breaches_generic() {
    let engine = CovenantEngine::new(vec![leverage_spec("max_debt_ebitda", 3.0, "NetDebtEbitda")]);
    let adapter = DatedMetricSeries::new(vec![
        row(march(), &[("NetDebtEbitda", 2.5), ("ebitda", 100.0)]),
        row(june(), &[("NetDebtEbitda", 3.5), ("ebitda", 100.0)]),
    ])
    .unwrap();
    let batch = forecast_breaches_generic(
        &engine,
        &adapter,
        adapter.periods(),
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .expect("Forecast should succeed");

    assert_eq!(batch.breaches.len(), 1);
    assert_eq!(batch.breaches[0].covenant_id, "max_debt_ebitda");
    assert_eq!(
        batch.breaches[0].covenant_description,
        "Debt/EBITDA <= 3.00x"
    );
    assert_eq!(
        batch.breaches[0].projected_value,
        Some(CovenantValue::Scalar(3.5))
    );
}

fn atm_spec_and_model() -> (CovenantSpec, DatedMetricSeries, Vec<PeriodId>) {
    let spec = leverage_spec("max_debt_ebitda", 1.0, "debt_to_ebitda");
    let mts = leverage(1.0);
    let periods = mts.periods().to_vec();
    (spec, mts, periods)
}

#[test]
fn mc_converges_to_analytic_lognormal_probability() {
    let (spec, mts, periods) = atm_spec_and_model();

    let analytic =
        forecast_covenant_generic(&spec, &mts, &periods, analytic_config(0.25)).expect("analytic");
    assert!((analytic.breach_probability[0].unwrap() - 0.475_261_827_528_551_45).abs() < 1e-12);
    assert_eq!(analytic.breach_probability_stderr[0], Some(0.0));

    let mc =
        forecast_covenant_generic(&spec, &mts, &periods, mc_config(200_000, true, 42)).expect("mc");
    let p_mc = mc.breach_probability[0].unwrap();
    let se = mc.breach_probability_stderr[0].unwrap();
    assert!((se - 0.000_342_886_410_615_777_26).abs() < 1.3e-5);
    assert!((p_mc - 0.475_261_827_528_551_45).abs() < 0.0018);
}

#[test]
fn mc_reported_standard_error_covers_the_analytic_probability() {
    let (spec, mts, periods) = atm_spec_and_model();
    let misses = (0..100)
        .filter(|&seed| {
            let mc =
                forecast_covenant_generic(&spec, &mts, &periods, mc_config(100_000, false, seed))
                    .expect("mc");
            let error = mc.breach_probability[0].unwrap() - 0.475_261_827_528_551_45;
            error.abs() > 1.96 * mc.breach_probability_stderr[0].unwrap()
        })
        .count();
    assert!(misses <= 14, "{misses} of 100 intervals miss");
}

#[test]
fn mc_is_deterministic_for_a_fixed_seed() {
    let (spec, mts, periods) = atm_spec_and_model();
    let a = forecast_covenant_generic(&spec, &mts, &periods, mc_config(10_000, true, 42))
        .expect("run a");
    let b = forecast_covenant_generic(&spec, &mts, &periods, mc_config(10_000, true, 42))
        .expect("run b");
    assert_eq!(a.breach_probability, b.breach_probability);
    assert_eq!(a.breach_probability_stderr, b.breach_probability_stderr);

    let c = forecast_covenant_generic(&spec, &mts, &periods, mc_config(10_000, true, 43))
        .expect("run c");
    assert_ne!(a.breach_probability, c.breach_probability);
}

#[test]
fn antithetic_reduces_standard_error_here() {
    let (spec, mts, periods) = atm_spec_and_model();
    let plain = forecast_covenant_generic(&spec, &mts, &periods, mc_config(20_000, false, 42))
        .expect("plain");
    let anti = forecast_covenant_generic(&spec, &mts, &periods, mc_config(20_000, true, 42))
        .expect("antithetic");
    assert!((plain.breach_probability[0].unwrap() - 0.475_261_827_528_551_45).abs() < 0.018);
    assert!((plain.breach_probability_stderr[0].unwrap() - 0.003_531_203_922_338_477).abs() < 1e-5);
    assert!((anti.breach_probability[0].unwrap() - 0.475_261_827_528_551_45).abs() < 0.0055);
    assert!(
        (anti.breach_probability_stderr[0].unwrap() - 0.001_084_302_036_265_594_1).abs() < 0.00013
    );
    assert!(
        anti.breach_probability_stderr[0].unwrap() < plain.breach_probability_stderr[0].unwrap()
    );
}

#[test]
fn antithetic_constraints_and_bad_volatility_are_rejected() {
    let ref_date = Date::from_calendar_date(2024, Month::December, 30).unwrap();
    for bad_paths in [0_usize, 3_usize, 5_usize] {
        assert!(
            CovenantForecastConfig::new(
                CovenantScope::Maintenance,
                ForecastMode::MonteCarlo {
                    volatility: 0.25,
                    reference_date: ref_date,
                    num_paths: bad_paths,
                    seed: 42,
                    antithetic: true,
                },
                Some(0.05),
            )
            .is_err()
        );
    }
    for bad in [-0.1, f64::NAN, f64::INFINITY] {
        assert!(
            CovenantForecastConfig::new(
                CovenantScope::Maintenance,
                ForecastMode::Analytic {
                    volatility: bad,
                    reference_date: ref_date,
                },
                Some(0.05),
            )
            .is_err()
        );
    }
}

#[test]
fn lognormal_handles_extreme_scales_subnormals_and_huge_sigma() {
    assert_eq!(
        lognormal_breach_probability(BoundKind::AtMost, 1e-308, 1e308, 1.0, 1.0).unwrap(),
        0.0
    );
    assert_eq!(
        lognormal_breach_probability(BoundKind::AtLeast, 1e308, 5e-324, 1.0, 1.0).unwrap(),
        0.0
    );
    assert_eq!(
        lognormal_breach_probability(BoundKind::AtMost, 2.0, 3.0, 1e200, 100.0).unwrap(),
        0.0
    );
    assert_eq!(
        lognormal_breach_probability(BoundKind::AtLeast, 2.0, 3.0, 1e200, 100.0).unwrap(),
        1.0
    );
    let p_near_one =
        lognormal_breach_probability(BoundKind::AtMost, 1.0, 1.0 + 1e-12, 1e-12, 1.0).unwrap();
    assert!(p_near_one.is_finite() && p_near_one > 0.1 && p_near_one < 0.25);
}

#[test]
fn mc_shares_paths_by_metric_across_specs_waivers_and_windows() {
    use crate::engine::{CovenantWaiver, CovenantWindow};

    let dscr_spec = |label: &str, threshold: f64| {
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MinDscr { threshold },
                label,
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "dscr",
        )
        .with_denominator_metric("ds")
    };
    let default_spec = dscr_spec("dscr_default", 1.1);
    let lockup_spec = dscr_spec("dscr_lockup", 1.3);
    let alt_spec = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 1.3 },
            "icr_alt",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "interest_coverage",
    )
    .with_denominator_metric("interest");

    let mts = DatedMetricSeries::new(vec![
        row(
            march(),
            &[
                ("dscr", 1.25),
                ("ds", 10.0),
                ("interest_coverage", 1.25),
                ("interest", 10.0),
            ],
        ),
        row(
            june(),
            &[
                ("dscr", 1.25),
                ("ds", 10.0),
                ("interest_coverage", 1.25),
                ("interest", 10.0),
            ],
        ),
    ])
    .unwrap();
    let periods = mts.periods();
    let cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.25,
            reference_date: Date::from_calendar_date(2024, Month::December, 30).unwrap(),
            num_paths: 200,
            seed: 99,
            antithetic: true,
        },
        Some(0.0),
    )
    .unwrap();

    let single = forecast_covenant_generic(&default_spec, &mts, periods, cfg.clone()).unwrap();
    let engine = CovenantEngine::new(vec![default_spec.clone(), lockup_spec, alt_spec]);
    let batch = forecast_breaches_generic(&engine, &mts, periods, cfg.clone()).unwrap();
    let p_default_q2 = batch
        .breaches
        .iter()
        .find(|b| b.covenant_id == "dscr_default" && b.breach_date == june())
        .unwrap()
        .breach_probability
        .unwrap();
    let p_lockup_q2 = batch
        .breaches
        .iter()
        .find(|b| b.covenant_id == "dscr_lockup" && b.breach_date == june())
        .unwrap()
        .breach_probability
        .unwrap();
    let p_alt_q2 = batch
        .breaches
        .iter()
        .find(|b| b.covenant_id == "icr_alt" && b.breach_date == june())
        .unwrap()
        .breach_probability
        .unwrap();
    assert_eq!(
        p_default_q2.to_bits(),
        single.breach_probability[1].unwrap().to_bits()
    );
    assert!(p_default_q2 <= p_lockup_q2);
    assert_ne!(p_lockup_q2.to_bits(), p_alt_q2.to_bits());

    let mut waived = CovenantEngine::new(vec![default_spec.clone()]);
    waived.add_waiver(CovenantWaiver {
        covenant_id: "dscr_default".into(),
        effective_date: march(),
        expiry_date: Some(march()),
        amended_threshold: None,
        description: "Q1 waiver".into(),
    });
    let waived_batch = forecast_breaches_generic(&waived, &mts, periods, cfg.clone()).unwrap();
    assert_eq!(
        waived_batch.breaches[0]
            .breach_probability
            .unwrap()
            .to_bits(),
        single.breach_probability[1].unwrap().to_bits()
    );

    let mut windowed = CovenantEngine::default();
    windowed.add_window(CovenantWindow {
        start: march(),
        end: march(),
        covenants: vec![default_spec.clone()],
    });
    windowed.add_window(CovenantWindow {
        start: june(),
        end: june(),
        covenants: vec![default_spec],
    });
    let windowed_batch = forecast_breaches_generic(&windowed, &mts, periods, cfg).unwrap();
    let windowed_q2 = windowed_batch
        .breaches
        .iter()
        .find(|b| b.breach_date == june())
        .unwrap();
    assert_eq!(
        windowed_q2.breach_probability.unwrap().to_bits(),
        single.breach_probability[1].unwrap().to_bits()
    );
}

#[test]
fn min_headroom_tie_keeps_earliest_date_and_zero_threshold_has_no_relative() {
    let spec = leverage_spec("zero_cap", 0.0, "debt_to_ebitda");
    let mts = DatedMetricSeries::new(vec![
        row(march(), &[("debt_to_ebitda", 0.0), ("ebitda", 10.0)]),
        row(june(), &[("debt_to_ebitda", 0.0), ("ebitda", 10.0)]),
    ])
    .unwrap();
    let fc = forecast_covenant_generic(
        &spec,
        &mts,
        mts.periods(),
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .unwrap();
    assert_eq!(fc.headroom, vec![None, None]);
    assert_eq!(
        fc.headroom_raw,
        vec![
            Some(CovenantValue::Scalar(0.0)),
            Some(CovenantValue::Scalar(0.0))
        ]
    );
    assert_eq!(fc.min_headroom_date, None);
    assert_eq!(fc.min_headroom_raw_date, Some(march()));
}

#[test]
fn forecast_to_table_rejects_misaligned_columns() {
    let mut fc = CovenantForecast {
        covenant_id: "lev".into(),
        covenant_description: "Debt/EBITDA <= 4.00x".into(),
        effective_descriptions: vec!["Debt/EBITDA <= 4.00x".into(), "Debt/EBITDA <= 4.00x".into()],
        comparator: Some(BoundKind::AtMost),
        resolved_config: CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
        sampling_meta: None,
        test_dates: vec![march(), june()],
        outcomes: vec![CovenantOutcome::Passed, CovenantOutcome::Passed],
        projected_values: vec![Some(CovenantValue::Scalar(3.0))],
        thresholds: vec![
            Some(CovenantValue::Scalar(4.0)),
            Some(CovenantValue::Scalar(4.0)),
        ],
        threshold_sources: vec![Some(ThresholdSource::Static), Some(ThresholdSource::Static)],
        headroom: vec![Some(0.25), Some(0.25)],
        headroom_raw: vec![
            Some(CovenantValue::Scalar(1.0)),
            Some(CovenantValue::Scalar(1.0)),
        ],
        headroom_overflow: vec![None, None],
        indeterminate_reasons: vec![None, None],
        missing_metrics: vec![None, None],
        breach_probability: vec![Some(0.0), Some(0.0)],
        breach_probability_stderr: vec![Some(0.0), Some(0.0)],
        sampling_endpoint_flags: vec![None, None],
        first_breach_date: None,
        min_headroom_date: Some(march()),
        min_headroom_value: Some(0.25),
        min_headroom_raw_date: Some(march()),
        min_headroom_raw_value: Some(CovenantValue::Scalar(1.0)),
    };
    let err = fc.to_table().expect_err("misaligned lengths must fail");
    assert!(err.to_string().contains("projected_values"));

    fc.projected_values = vec![
        Some(CovenantValue::Scalar(3.0)),
        Some(CovenantValue::Scalar(3.5)),
    ];
    let table = fc.to_table().expect("aligned forecast exports");
    assert_eq!(table.get_columns().len(), 10);
}
