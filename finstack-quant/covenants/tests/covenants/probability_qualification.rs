//! Independent probability qualification for COVENANTS-09 and COVENANTS-10.
//!
//! All reference probabilities were computed outside test execution using
//! high-precision `0.5 * math.erfc(...)` on the ACT/365.25 clock (ADR 0039).

use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::dates::{Date, PeriodId, Tenor};
use finstack_quant_covenants::{
    BreachInclusionReason, ComparisonRounding, Covenant, CovenantEngine, CovenantForecastConfig,
    CovenantOutcome, CovenantScope, CovenantSpec, CovenantType, CovenantValue, CovenantWaiver,
    CovenantWindow, DatedMetricSeries, DatedMetrics, ForecastMode, IndeterminateReason,
    SamplingEndpointFlag, forecast_breaches, forecast_breaches_generic,
    forecast_breaches_selected_generic, forecast_covenant,
};
use std::collections::{BTreeMap, BTreeSet};
use time::macros::date;

fn lev_spec(label: &str, threshold: f64) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold },
            label,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "debt_to_ebitda",
    )
    .with_denominator_metric("ebitda")
}

fn cov_spec(label: &str, threshold: f64) -> CovenantSpec {
    CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold },
            label,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "interest_coverage",
    )
    .with_denominator_metric("cash_interest")
}

fn series_of(rows: Vec<(Date, Vec<(&str, f64)>)>) -> DatedMetricSeries {
    DatedMetricSeries::new(
        rows.into_iter()
            .map(|(d, metrics)| DatedMetrics {
                date: d,
                is_actual: Some(false),
                metrics: metrics
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), CovenantValue::Scalar(v)))
                    .collect(),
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn analytic_leap_year_act_365_25_and_lower_tail_match_external_references() {
    // 2024-01-01 to 2025-01-01 is 366 calendar days => T = 366 / 365.25.
    // Independently computed: 0.5 * erfc(z / sqrt(2)) = 0.29378472301616071.
    let leap_series = series_of(vec![(
        date!(2025 - 01 - 01),
        vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
    )]);
    let cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.30,
            reference_date: date!(2024 - 01 - 01),
        },
        Some(0.05),
    )
    .unwrap();
    let fc = forecast_covenant(&lev_spec("lev", 4.5), &leap_series, cfg).unwrap();
    let p = fc.breach_probability[0].unwrap();
    assert!((p - 0.293_784_723_016_160_7).abs() < 1e-13, "got {p}");
    assert_eq!(fc.breach_probability_stderr[0], Some(0.0));

    // Lower bound (AtLeast): base=1.5, thr=1.2, sigma=0.35, 182 days / 365.25.
    // Independently computed: 0.21779811799534515.
    let cov_series = series_of(vec![(
        date!(2025 - 07 - 01),
        vec![("interest_coverage", 1.5), ("cash_interest", 10.0)],
    )]);
    let cfg2 = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.35,
            reference_date: date!(2024 - 12 - 31),
        },
        Some(0.05),
    )
    .unwrap();
    let fc2 = forecast_covenant(&cov_spec("ic", 1.2), &cov_series, cfg2).unwrap();
    let p2 = fc2.breach_probability[0].unwrap();
    assert!((p2 - 0.217_798_117_995_345_15).abs() < 1e-13, "got {p2}");
}

#[test]
fn analytic_rare_tail_z9_and_extreme_scales_avoid_cancellation() {
    // base=1.0, threshold=exp(8.5)=4914.768840299134, sigma=1.0, T=365.25?
    // Use 1461 days = 4 * 365.25 exactly! Then T = 4.0, so with sigma = 0.5, sigma * sqrt(T) = 1.0!
    // Reference: 0.5 * erfc(9 / sqrt(2)) = 1.12858840595384223e-19.
    let s = series_of(vec![(
        date!(2028 - 01 - 01), // 2024-01-01 + 1461 days (2024 is leap)
        vec![("debt_to_ebitda", 1.0), ("ebitda", 10.0)],
    )]);
    let cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.5,
            reference_date: date!(2024 - 01 - 01),
        },
        Some(0.0),
    )
    .unwrap();
    let fc = forecast_covenant(&lev_spec("rare", 4_914.768_840_299_134), &s, cfg).unwrap();
    let p = fc.breach_probability[0].unwrap();
    let ref_z9 = 1.128_588_405_953_842_2e-19;
    assert!((p / ref_z9 - 1.0).abs() < 1e-10, "got {p}, ref {ref_z9}");

    // Extreme tiny scale: base=1e-120, thr=1.05e-120, sigma=0.20, T=1.0 (use 1461 days with sigma=0.10 => sigma*sqrt(T)=0.20).
    // Reference: 0.36544163566592142.
    let tiny = series_of(vec![(
        date!(2028 - 01 - 01),
        vec![("debt_to_ebitda", 1e-120), ("ebitda", 1.0)],
    )]);
    let huge = series_of(vec![(
        date!(2028 - 01 - 01),
        vec![("debt_to_ebitda", 1e120), ("ebitda", 1.0)],
    )]);
    let extreme_cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.10,
            reference_date: date!(2024 - 01 - 01),
        },
        Some(0.05),
    )
    .unwrap();
    let p_tiny = forecast_covenant(&lev_spec("tiny", 1.05e-120), &tiny, extreme_cfg.clone())
        .unwrap()
        .breach_probability[0]
        .unwrap();
    let p_huge = forecast_covenant(&lev_spec("huge", 1.05e120), &huge, extreme_cfg)
        .unwrap()
        .breach_probability[0]
        .unwrap();
    assert!(
        (p_tiny - 0.365_441_635_665_921_4).abs() < 1e-12,
        "tiny={p_tiny}"
    );
    assert!(
        (p_huge - 0.365_441_635_665_921_4).abs() < 1e-12,
        "huge={p_huge}"
    );
}

#[test]
fn degenerate_and_non_positive_and_indeterminate_stochastic_outcomes() {
    let s = series_of(vec![(
        date!(2026 - 03 - 31),
        vec![
            ("net_lev", -1.5),
            ("ebitda", 50.0),
            ("bad_ebitda", 0.0),
            ("debt_to_ebitda", 4.0),
        ],
    )]);
    // T = 0 gives exact base indicator.
    let t0 = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.30,
            reference_date: date!(2026 - 03 - 31),
        },
        Some(0.05),
    )
    .unwrap();
    let fc_t0 = forecast_covenant(&lev_spec("lev", 4.5), &s, t0).unwrap();
    assert_eq!(fc_t0.breach_probability[0], Some(0.0));
    assert_eq!(fc_t0.breach_probability_stderr[0], Some(0.0));

    // sigma = 0 gives exact base indicator.
    let s0 = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.0,
            reference_date: date!(2026 - 01 - 01),
        },
        Some(0.05),
    )
    .unwrap();
    let fc_s0 = forecast_covenant(&lev_spec("lev", 3.5), &s, s0).unwrap();
    assert_eq!(fc_s0.breach_probability[0], Some(1.0));

    // Positive sigma & T: non-positive valid net leverage has NO modeled probability.
    let stoch = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.30,
            reference_date: date!(2026 - 01 - 01),
        },
        Some(0.05),
    )
    .unwrap();
    let net = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxNetDebtToEbitda { threshold: 4.5 },
            "net",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "net_lev",
    )
    .with_denominator_metric("ebitda");
    let fc_net = forecast_covenant(&net, &s, stoch.clone()).unwrap();
    assert_eq!(fc_net.outcomes[0], CovenantOutcome::Passed);
    assert_eq!(fc_net.breach_probability[0], None);
    assert_eq!(fc_net.breach_probability_stderr[0], None);

    // Indeterminate denominator produces Indeterminate outcome and None probability.
    let bad_denom = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.5 },
            "bad",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "debt_to_ebitda",
    )
    .with_denominator_metric("bad_ebitda");
    let fc_bad = forecast_covenant(&bad_denom, &s, stoch.clone()).unwrap();
    assert_eq!(fc_bad.outcomes[0], CovenantOutcome::Indeterminate);
    assert_eq!(
        fc_bad.indeterminate_reasons[0],
        Some(IndeterminateReason::NonPositiveDenominator)
    );
    assert_eq!(fc_bad.breach_probability[0], None);

    // Positive base with zero threshold gives 1.0 (AtMost) and 0.0 (AtLeast).
    let fc_zero_max = forecast_covenant(&lev_spec("zmax", 0.0), &s, stoch).unwrap();
    assert_eq!(fc_zero_max.breach_probability[0], Some(1.0));
}

#[test]
fn mc_shared_grid_preserves_paths_across_waivers_windows_and_discloses_endpoints() {
    let s = series_of(vec![
        (
            date!(2026 - 03 - 31),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
        (
            date!(2026 - 06 - 30),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
    ]);
    let mc = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.25,
            reference_date: date!(2025 - 12 - 31),
            num_paths: 10_000,
            seed: 12345,
            antithetic: true,
        },
        Some(0.0),
    )
    .unwrap();
    let periods = vec![
        PeriodId::day(2026, 90).unwrap(),
        PeriodId::day(2026, 181).unwrap(),
    ];
    let base_engine = CovenantEngine::new(vec![lev_spec("lev", 4.5)]);
    let base_batch = forecast_breaches_generic(&base_engine, &s, &periods, mc.clone()).unwrap();

    // Same metric across a window split & waiver on Q1 must produce IDENTICAL Q2 MC draw!
    let mut split_engine = CovenantEngine::new(vec![lev_spec("lev", 4.5)]);
    split_engine.add_window(CovenantWindow {
        start: date!(2026 - 04 - 01),
        end: date!(2026 - 12 - 31),
        covenants: vec![lev_spec("lev", 4.5)],
    });
    split_engine.add_waiver(CovenantWaiver {
        covenant_id: "lev".into(),
        effective_date: date!(2026 - 01 - 01),
        expiry_date: Some(date!(2026 - 03 - 31)),
        amended_threshold: None,
        description: "Q1 waiver".into(),
    });
    let split_batch = forecast_breaches_generic(&split_engine, &s, &periods, mc).unwrap();
    let q2_base = base_batch
        .coverage
        .iter()
        .find(|c| c.test_date == date!(2026 - 06 - 30))
        .unwrap();
    let q2_split = split_batch
        .coverage
        .iter()
        .find(|c| c.test_date == date!(2026 - 06 - 30))
        .unwrap();
    assert_eq!(q2_base.breach_probability, q2_split.breach_probability);
    assert_eq!(
        q2_base.breach_probability_stderr,
        q2_split.breach_probability_stderr
    );
    assert_eq!(
        q2_split.sampling_endpoint_flag,
        Some(SamplingEndpointFlag::Interior)
    );
    assert_eq!(split_batch.sampling_meta.unwrap().executed_paths, 10_000);
    assert_eq!(
        split_batch.sampling_meta.unwrap().independent_samples,
        5_000
    );

    // Uncertainty-scaled convergence check vs independent reference 0.15597009851825144 (90d, sigma=0.25).
    let q1_base = base_batch
        .coverage
        .iter()
        .find(|c| c.test_date == date!(2026 - 03 - 31))
        .unwrap();
    let p_hat = q1_base.breach_probability.unwrap();
    let se = q1_base.breach_probability_stderr.unwrap();
    assert!(
        (p_hat - 0.155_970_098_518_251_44).abs() <= 4.0 * se,
        "p_hat={p_hat}, se={se}"
    );

    // ZeroHit and AllHit endpoint flags on extreme thresholds with tiny path count.
    let small_mc = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.10,
            reference_date: date!(2025 - 12 - 31),
            num_paths: 4,
            seed: 9,
            antithetic: true,
        },
        Some(0.0),
    )
    .unwrap();
    let zero_hit = forecast_covenant(&lev_spec("z", 1000.0), &s, small_mc.clone()).unwrap();
    assert_eq!(
        zero_hit.sampling_endpoint_flags[0],
        Some(SamplingEndpointFlag::ZeroHit)
    );
    assert_eq!(zero_hit.breach_probability[0], Some(0.0));
    assert_eq!(zero_hit.breach_probability_stderr[0], Some(0.0));

    let all_hit = forecast_covenant(&lev_spec("a", 0.01), &s, small_mc).unwrap();
    assert_eq!(
        all_hit.sampling_endpoint_flags[0],
        Some(SamplingEndpointFlag::AllHit)
    );
    assert_eq!(all_hit.breach_probability[0], Some(1.0));
    assert_eq!(all_hit.breach_probability_stderr[0], Some(0.0));

    // Cutoff 0.0 excludes zero-probability alerts!
    let zero_batch = forecast_breaches(
        &CovenantEngine::new(vec![lev_spec("z", 1000.0)]),
        &s,
        CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: 0.10,
                reference_date: date!(2025 - 12 - 31),
                num_paths: 4,
                seed: 9,
                antithetic: true,
            },
            Some(0.0),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(zero_batch.breaches.is_empty());
    assert_eq!(zero_batch.coverage.len(), 2);
}

#[test]
fn deterministic_forecast_succeeds_at_date_min_and_breaks_headroom_ties_earliest() {
    let s = series_of(vec![
        (
            date!(2026 - 03 - 31),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
        (
            date!(2026 - 06 - 30),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
    ]);
    let det = CovenantForecastConfig::deterministic(CovenantScope::Maintenance);
    let fc = forecast_covenant(&lev_spec("tie", 5.0), &s, det.clone()).unwrap();
    assert_eq!(fc.min_headroom_date, Some(date!(2026 - 03 - 31)));
    assert_eq!(fc.min_headroom_raw_date, Some(date!(2026 - 03 - 31)));

    let min_date_series = DatedMetricSeries::new(vec![DatedMetrics {
        date: Date::MIN,
        is_actual: Some(false),
        metrics: [
            ("debt_to_ebitda".to_owned(), CovenantValue::Scalar(4.0)),
            ("ebitda".to_owned(), CovenantValue::Scalar(100.0)),
        ]
        .into_iter()
        .collect(),
    }])
    .unwrap();
    let fc_min = forecast_covenant(&lev_spec("min", 5.0), &min_date_series, det.clone()).unwrap();
    let batch_min = forecast_breaches(
        &CovenantEngine::new(vec![lev_spec("min", 5.0)]),
        &min_date_series,
        det,
    )
    .unwrap();
    assert_eq!(fc_min.test_dates, vec![Date::MIN]);
    assert_eq!(batch_min.test_dates, vec![Date::MIN]);
    assert_eq!(batch_min.coverage[0].outcome, CovenantOutcome::Passed);
}

#[test]
fn stochastic_forecasts_honor_comparison_rounding_boundaries() {
    // 2026-01-01 to 2027-01-01 is 365 calendar days => T = 365 / 365.25.
    // All reference probabilities were computed outside test execution with
    // 0.5 * erfc(z / sqrt(2)) at the exact continuous rounding boundary.
    let ref_date = date!(2026 - 01 - 01);
    let test_date = date!(2027 - 01 - 01);
    let analytic = |vol: f64| {
        CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::Analytic {
                volatility: vol,
                reference_date: ref_date,
            },
            Some(0.0),
        )
        .unwrap()
    };
    let mc = |vol: f64, seed: u64| {
        CovenantForecastConfig::new(
            CovenantScope::Maintenance,
            ForecastMode::MonteCarlo {
                volatility: vol,
                reference_date: ref_date,
                num_paths: 40_000,
                seed,
                antithetic: true,
            },
            Some(0.0),
        )
        .unwrap()
    };
    let with_rounding = |mut spec: CovenantSpec, scale: u32, mode: RoundingMode| {
        spec.covenant = spec
            .covenant
            .with_comparison_rounding(ComparisonRounding { scale, mode });
        spec
    };

    // Bankers 2-dp, max 4.50 => boundary 4.505.
    // Base 4.504 passes; with sigma = 1e-4, P(X > 4.505) = 0.01318183665436016.
    // With sigma = 1e-3, P(X > 4.505) = 0.4119327327895588.
    let s_4504 = series_of(vec![(
        test_date,
        vec![("debt_to_ebitda", 4.504), ("ebitda", 100.0)],
    )]);
    let bankers = with_rounding(lev_spec("lev_b", 4.50), 2, RoundingMode::Bankers);
    let a_pass = forecast_covenant(&bankers, &s_4504, analytic(1e-4)).unwrap();
    assert_eq!(a_pass.outcomes[0], CovenantOutcome::Passed);
    assert_eq!(a_pass.thresholds[0], Some(CovenantValue::Scalar(4.50)));
    assert!((a_pass.breach_probability[0].unwrap() - 0.01318183665436016).abs() < 1e-12);

    let mc_pass = forecast_covenant(&bankers, &s_4504, mc(1e-4, 11)).unwrap();
    assert!((mc_pass.breach_probability[0].unwrap() - 0.01318183665436016).abs() < 0.005);

    let mid_away = with_rounding(
        lev_spec("lev_ma", 4.50),
        2,
        RoundingMode::MidpointAwayFromZero,
    );
    let a_ma = forecast_covenant(&mid_away, &s_4504, analytic(1e-3)).unwrap();
    assert!((a_ma.breach_probability[0].unwrap() - 0.4119327327895588).abs() < 1e-12);

    // Base 4.506 breaches; with sigma = 1e-4, P(X > 4.505) = 0.9867980640534584.
    let s_4506 = series_of(vec![(
        test_date,
        vec![("debt_to_ebitda", 4.506), ("ebitda", 100.0)],
    )]);
    let a_fail = forecast_covenant(&bankers, &s_4506, analytic(1e-4)).unwrap();
    assert_eq!(a_fail.outcomes[0], CovenantOutcome::Breached);
    assert!((a_fail.breach_probability[0].unwrap() - 0.9867980640534584).abs() < 1e-12);
    let mc_fail = forecast_covenant(&bankers, &s_4506, mc(1e-4, 12)).unwrap();
    assert!((mc_fail.breach_probability[0].unwrap() - 0.9867980640534584).abs() < 0.005);

    // Floor / TowardZero 2-dp: AtMost 4.50 => 4.51; AtLeast 2.00 => 2.00.
    let floor_max = with_rounding(lev_spec("lev_fl", 4.50), 2, RoundingMode::Floor);
    let toward_zero_max = with_rounding(lev_spec("lev_tz", 4.50), 2, RoundingMode::TowardZero);
    let s_4509 = series_of(vec![(
        test_date,
        vec![("debt_to_ebitda", 4.509), ("ebitda", 100.0)],
    )]);
    assert!(
        (forecast_covenant(&floor_max, &s_4509, analytic(1e-4))
            .unwrap()
            .breach_probability[0]
            .unwrap()
            - 0.0132654873359976)
            .abs()
            < 1e-12
    );
    assert!(
        (forecast_covenant(&toward_zero_max, &s_4509, analytic(1e-4))
            .unwrap()
            .breach_probability[0]
            .unwrap()
            - 0.0132654873359976)
            .abs()
            < 1e-12
    );

    let floor_min = with_rounding(cov_spec("cov_fl", 2.00), 2, RoundingMode::Floor);
    let s_1999 = series_of(vec![(
        test_date,
        vec![("interest_coverage", 1.999), ("cash_interest", 10.0)],
    )]);
    assert!(
        (forecast_covenant(&floor_min, &s_1999, analytic(1e-4))
            .unwrap()
            .breach_probability[0]
            .unwrap()
            - 0.9999997177941345)
            .abs()
            < 1e-12
    );

    // Ceil 2-dp: AtMost 4.50 => 4.50; AtLeast 2.00 => 1.99.
    let ceil_max = with_rounding(lev_spec("lev_c", 4.50), 2, RoundingMode::Ceil);
    let s_4501 = series_of(vec![(
        test_date,
        vec![("debt_to_ebitda", 4.501), ("ebitda", 100.0)],
    )]);
    assert!(
        (forecast_covenant(&ceil_max, &s_4501, analytic(1e-4))
            .unwrap()
            .breach_probability[0]
            .unwrap()
            - 0.9868815158670705)
            .abs()
            < 1e-12
    );

    let ceil_min = with_rounding(cov_spec("cov_c", 2.00), 2, RoundingMode::Ceil);
    let s_1991 = series_of(vec![(
        test_date,
        vec![("interest_coverage", 1.991), ("cash_interest", 10.0)],
    )]);
    assert!(
        (forecast_covenant(&ceil_min, &s_1991, analytic(1e-4))
            .unwrap()
            .breach_probability[0]
            .unwrap()
            - 2.510172225617147e-7)
            .abs()
            < 1e-12
    );
}

#[test]
fn near_unity_log_ratio_preserves_precision_for_probability_alert() {
    // 2026-01-01 to 2027-01-01 is 365 days => T = 365 / 365.25.
    // Independently computed with 50-digit Decimal ln(thr/base) and math.erfc:
    // base = 3.0, thr = next_up(3.0) = 3.0000000000000004, sigma = 1e-16 => p = 0.06932937443774827.
    let ref_date = date!(2026 - 01 - 01);
    let test_date = date!(2027 - 01 - 01);
    let s = series_of(vec![(
        test_date,
        vec![("debt_to_ebitda", 3.0), ("ebitda", 100.0)],
    )]);
    let spec = lev_spec("tight", 3.0_f64.next_up());
    let cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 1e-16,
            reference_date: ref_date,
        },
        Some(0.05),
    )
    .unwrap();
    let fc = forecast_covenant(&spec, &s, cfg.clone()).unwrap();
    let p = fc.breach_probability[0].unwrap();
    assert!((p - 0.06932937443774827).abs() < 1e-6, "got p={p}");

    let batch = forecast_breaches(&CovenantEngine::new(vec![spec]), &s, cfg).unwrap();
    assert_eq!(batch.breaches.len(), 1);
    assert_eq!(
        batch.breaches[0].inclusion_reasons,
        vec![BreachInclusionReason::ProbabilityAlert]
    );
}

#[test]
fn selected_forecast_emits_inactive_coverage_outside_window_and_rejects_unknown() {
    let mut eng = CovenantEngine::new(vec![]);
    eng.add_window(CovenantWindow {
        start: date!(2026 - 07 - 01),
        end: date!(2026 - 12 - 31),
        covenants: vec![lev_spec("h2_only", 4.5)],
    });
    let s = series_of(vec![
        (
            date!(2026 - 03 - 31),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
        (
            date!(2026 - 09 - 30),
            vec![("debt_to_ebitda", 4.0), ("ebitda", 100.0)],
        ),
    ]);
    let p_mar = PeriodId::day(2026, date!(2026 - 03 - 31).ordinal()).unwrap();
    let p_sep = PeriodId::day(2026, date!(2026 - 09 - 30).ordinal()).unwrap();
    let periods = vec![p_mar, p_sep];
    let selected = BTreeMap::from([("h2_only".to_owned(), BTreeSet::from([p_mar, p_sep]))]);
    let det = CovenantForecastConfig::deterministic(CovenantScope::Maintenance);

    let batch =
        forecast_breaches_selected_generic(&eng, &s, &periods, &selected, det.clone()).unwrap();
    assert!(batch.validate().is_ok());
    assert_eq!(batch.coverage.len(), 2);
    assert_eq!(batch.coverage[0].test_date, date!(2026 - 03 - 31));
    assert_eq!(batch.coverage[0].covenant_id, "h2_only");
    assert_eq!(batch.coverage[0].outcome, CovenantOutcome::Inactive);
    assert_eq!(batch.coverage[1].test_date, date!(2026 - 09 - 30));
    assert_eq!(batch.coverage[1].outcome, CovenantOutcome::Passed);

    let bad_selected = BTreeMap::from([("does_not_exist".to_owned(), BTreeSet::from([p_mar]))]);
    assert!(forecast_breaches_selected_generic(&eng, &s, &periods, &bad_selected, det).is_err());
}
