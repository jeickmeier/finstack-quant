use super::*;
use finstack_quant_core::dates::{Date, PeriodId};
use time::Month;

struct MockTs {
    map: finstack_quant_core::FxHashMap<(String, String), f64>,
}

impl MockTs {
    fn new() -> Self {
        Self {
            map: finstack_quant_core::FxHashMap::default(),
        }
    }
    fn with(mut self, node: &str, period: PeriodId, v: f64) -> Self {
        self.map.insert((node.to_string(), period.to_string()), v);
        self
    }
}

impl ModelTimeSeries for MockTs {
    fn get_scalar(&self, node_id: &str, period: &PeriodId) -> Option<f64> {
        self.map
            .get(&(node_id.to_string(), period.to_string()))
            .copied()
    }
    fn period_end_date(&self, period: &PeriodId) -> Result<Date> {
        let m = [3u8, 6, 9, 12][(period.index() as usize - 1).min(3)];
        Ok(Date::from_calendar_date(
            period.year(),
            Month::try_from(m).expect("Valid month (1-12)"),
            30,
        )
        .expect("Valid test date"))
    }
    fn period_start_date(&self, period: &PeriodId) -> Result<Date> {
        Ok(Date::from_calendar_date(
            period.year(),
            Month::try_from(1 + 3 * (period.index() as u8 - 1)).unwrap(),
            1,
        )
        .unwrap())
    }
}

fn q(year: i32, q: u8) -> PeriodId {
    PeriodId::quarter(year, q).expect("valid period fixture")
}

#[test]
fn explicit_missing_metric_never_falls_back_to_type_default() {
    let spec = CovenantSpec::with_metric(
        crate::Covenant::new(CovenantType::MaxDebtToEbitda { threshold: 5.0 }, "leverage")
            .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "adjusted_leverage",
    );
    let period = q(2025, 1);
    let model = MockTs::new().with("debt_to_ebitda", period, 4.0);
    let error =
        forecast_covenant_generic(&spec, &model, &[period], CovenantForecastConfig::default())
            .expect_err("explicit missing metric");
    assert!(error.to_string().contains("adjusted_leverage"));
    let mut engine = crate::CovenantEngine::default();
    engine.add_spec(spec);
    let metrics = crate::HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.0)]);
    assert!(
        engine
            .evaluate_and_track(
                &metrics,
                model.period_end_date(&period).unwrap(),
                crate::CovenantScope::Maintenance
            )
            .is_err()
    );
}

#[test]
fn deterministic_headroom_positive_zero_breach_prob() {
    // Debt/EBITDA <= 5, actual ratio at 4 → positive headroom
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 5.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );

    let periods = vec![q(2025, 1), q(2025, 2)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], 4.0).with(
        "debt_to_ebitda",
        periods[1],
        4.2,
    );

    let cfg = CovenantForecastConfig::default();
    let fc = forecast_covenant_generic(&spec, &mts, &periods, cfg)
        .expect("Forecast covenant should succeed in test");

    assert!(fc.headroom.iter().all(|h| h.is_some_and(|h| h > 0.0)));
    assert!(
        fc.breach_probability
            .iter()
            .all(|&p| (p - 0.0).abs() < 1e-12)
    );
    assert!(fc.first_breach_date.is_none());
}

#[test]
fn upper_bound_breach_keeps_the_ten_sigma_normal_tail() {
    let probability = lognormal_breach_probability(BoundKind::AtMost, 1.0, 9.5_f64.exp(), 1.0, 1.0)
        .expect("valid stochastic forecast");
    let reference = 7.619_853_024_160_526e-24;
    assert!((probability / reference - 1.0).abs() < 1e-10);
}

#[test]
fn stochastic_breach_probability_moves_with_vol() {
    // Debt/EBITDA <= 1.0, base ~ 1.0; with high vol, breach prob should be material
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 1.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );

    let periods = vec![q(2025, 1)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], 1.0);

    let cfg = CovenantForecastConfig {
        scope: crate::CovenantScope::Maintenance,
        stochastic: true,
        num_paths: 10_000,
        volatility: Some(0.25),
        random_seed: Some(42),
        antithetic: true,
        reference_date: None,
        breach_probability_threshold: default_breach_probability_threshold(),
    };
    let fc = forecast_covenant_generic(&spec, &mts, &periods, cfg)
        .expect("Forecast covenant should succeed in test");
    let p = fc.breach_probability[0];
    assert!(p > 0.2 && p < 0.8, "unexpected breach probability: {p}");
}
#[test]
fn nan_metric_is_rejected_deterministic() {
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );

    let periods = vec![q(2025, 1), q(2025, 2)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], 3.0).with(
        "debt_to_ebitda",
        periods[1],
        f64::NAN,
    );

    assert!(
        forecast_covenant_generic(&spec, &mts, &periods, CovenantForecastConfig::default())
            .is_err()
    );
}

#[test]
fn nan_metric_is_rejected_stochastic() {
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );

    let periods = vec![q(2025, 1)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], f64::NAN);

    let cfg = CovenantForecastConfig {
        scope: crate::CovenantScope::Maintenance,
        stochastic: true,
        num_paths: 1_000,
        volatility: Some(0.25),
        random_seed: Some(42),
        antithetic: false,
        reference_date: None,
        breach_probability_threshold: default_breach_probability_threshold(),
    };
    assert!(forecast_covenant_generic(&spec, &mts, &periods, cfg).is_err());
}

#[test]
fn negative_ebitda_leverage_breaches_in_forecast_paths() {
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );

    let periods = vec![q(2025, 1)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], -10.0);

    let deterministic =
        forecast_covenant_generic(&spec, &mts, &periods, CovenantForecastConfig::default())
            .expect("forecast should succeed");
    assert_eq!(deterministic.projected_values[0], None);
    assert_eq!(
        deterministic.headroom[0], None,
        "NM leverage headroom must not report positive cushion"
    );
    assert_eq!(deterministic.breach_probability[0], 1.0);
    assert_eq!(
        deterministic.first_breach_date,
        Some(mts.period_end_date(&periods[0]).unwrap())
    );

    let stochastic = forecast_covenant_generic(
        &spec,
        &mts,
        &periods,
        CovenantForecastConfig {
            scope: crate::CovenantScope::Maintenance,
            stochastic: true,
            num_paths: 1_000,
            volatility: Some(0.25),
            ..CovenantForecastConfig::default()
        },
    )
    .expect("stochastic forecast should succeed");
    assert_eq!(stochastic.breach_probability[0], 1.0);
}

#[test]
fn forecast_breaches_generic_rejects_nan_periods() {
    use crate::engine::CovenantEngine;

    let mut engine = CovenantEngine::default();
    engine.add_spec(CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    ));

    let p1 = q(2025, 1);
    let p2 = q(2025, 2);
    let mts = MockTs::new()
        .with("debt_to_ebitda", p1, 3.0)
        .with("debt_to_ebitda", p2, f64::NAN);

    assert!(
        forecast_breaches_generic(&engine, &mts, &[p1, p2], CovenantForecastConfig::default())
            .is_err()
    );
}

#[test]
fn forecast_breaches_generic_rejects_uncovered_periods() {
    use crate::engine::CovenantEngine;

    let mut engine = CovenantEngine::default();
    engine.add_spec(CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    ));
    engine.add_spec(CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 2.0 },
            "min_interest_coverage",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "interest_coverage",
    ));

    let p1 = q(2025, 1);
    let p2 = q(2025, 2);
    // interest_coverage only covers p1 (and breaches there);
    // debt_to_ebitda covers both and breaches in p2.
    let mts = MockTs::new()
        .with("debt_to_ebitda", p1, 3.0)
        .with("debt_to_ebitda", p2, 5.0)
        .with("interest_coverage", p1, 1.5);

    assert!(
        forecast_breaches_generic(&engine, &mts, &[p1, p2], CovenantForecastConfig::default())
            .is_err()
    );
}

#[test]
fn forecast_breaches_generic_skips_non_numeric_covenants() {
    use crate::engine::CovenantEngine;
    use crate::templates::{CovenantTemplate, covenant_template};

    let mut engine = CovenantEngine::default();
    for spec in covenant_template(&CovenantTemplate::CovLite {
        max_leverage: 6.0,
        max_senior_leverage: 4.0,
    })
    .unwrap()
    {
        engine.add_spec(spec);
    }

    let p1 = q(2025, 1);
    let mts = MockTs::new()
        .with("total_leverage", p1, 6.5)
        .with("senior_leverage", p1, 3.0);

    let breaches = forecast_breaches_generic(
        &engine,
        &mts,
        &[p1],
        CovenantForecastConfig::default().with_scope(CovenantScope::Incurrence),
    )
    .expect("non-numeric covenants must be skipped, not batch-fail");

    assert_eq!(breaches.len(), 1);
    assert_eq!(breaches[0].covenant_id, "max_total_leverage");
}

#[test]
fn test_forecast_breaches_generic() {
    use crate::engine::CovenantEngine;

    let mut engine = CovenantEngine::default();
    let covenant = crate::engine::Covenant::new(
        crate::engine::CovenantType::MaxDebtToEbitda { threshold: 3.0 },
        "max_debt_ebitda",
    )
    .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly());
    let spec = CovenantSpec {
        covenant,
        metric_id: Some(crate::CovenantMetricId::from("NetDebtEbitda")),
        denominator_metric_id: None,
        threshold_schedule: None,
    };
    engine.add_spec(spec);

    let p1 = q(2025, 1);
    let p2 = q(2025, 2);

    let mut adapter = MockTs::new();
    adapter = adapter.with("NetDebtEbitda", p1, 2.5); // Pass
    adapter = adapter.with("NetDebtEbitda", p2, 3.5); // Fail

    let periods = vec![p1, p2];
    let config = CovenantForecastConfig::default();

    let breaches = forecast_breaches_generic(&engine, &adapter, &periods, config)
        .expect("Forecast should succeed");

    assert_eq!(breaches.len(), 1);
    assert_eq!(breaches[0].covenant_id, "max_debt_ebitda");
    assert_eq!(breaches[0].covenant_description, "Debt/EBITDA <= 3.00x");
    assert_eq!(breaches[0].projected_value, Some(3.5));
}

fn atm_spec_and_model() -> (CovenantSpec, MockTs, Vec<PeriodId>) {
    // MaxDebtToEbitda <= 1.0 (AtMost bound), base exactly 1.0.
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 1.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );
    let periods = vec![q(2025, 1)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], 1.0);
    (spec, mts, periods)
}

fn mc_config(num_paths: usize, antithetic: bool, seed: u64) -> CovenantForecastConfig {
    CovenantForecastConfig {
        scope: crate::CovenantScope::Maintenance,
        stochastic: true,
        num_paths,
        volatility: Some(0.25),
        random_seed: Some(seed),
        antithetic,
        // Pin the horizon: 2024-12-30 -> 2025-03-30 = 90 days,
        // T = 90 / 365.25 = 0.2464065708...
        reference_date: Some(
            Date::from_calendar_date(2024, Month::December, 30).expect("valid date"),
        ),
        breach_probability_threshold: default_breach_probability_threshold(),
    }
}

#[test]
fn num_paths_zero_selects_analytic_mode() {
    // Hand calculation of the analytic answer:
    //   T = 90/365.25 = 0.2464066, sigma = 0.25, base = thr = 1.0
    //   z = (ln(thr/base) + 0.5*sigma^2*T) / (sigma*sqrt(T))
    //     = 0.5 * 0.25 * sqrt(0.2464066) = 0.0620492
    //   p = 1 - Phi(0.0620492) ≈ 0.47526
    let (spec, mts, periods) = atm_spec_and_model();
    let fc = forecast_covenant_generic(&spec, &mts, &periods, mc_config(0, false, 42))
        .expect("num_paths = 0 must select analytic mode, not error");
    let p = fc.breach_probability[0];
    assert!((p - 0.47526).abs() < 1e-3, "analytic p = {p}");
    assert_eq!(fc.breach_probability_stderr[0], 0.0);
}

#[test]
fn mc_converges_to_analytic_lognormal_probability() {
    let (spec, mts, periods) = atm_spec_and_model();

    let analytic = forecast_covenant_generic(&spec, &mts, &periods, mc_config(0, false, 42))
        .expect("analytic");
    let mc =
        forecast_covenant_generic(&spec, &mts, &periods, mc_config(200_000, true, 42)).expect("mc");

    let p_analytic = analytic.breach_probability[0];
    let p_mc = mc.breach_probability[0];
    let se = mc.breach_probability_stderr[0];

    assert!(se > 0.0, "MC mode must report a standard error");
    assert!(
        (p_mc - p_analytic).abs() < 5e-3,
        "MC {p_mc} vs analytic {p_analytic} (se {se})"
    );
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
    assert_ne!(
        a.breach_probability, c.breach_probability,
        "different seeds must produce different estimates"
    );
}

#[test]
fn antithetic_reduces_standard_error_here() {
    // The breach indicator is monotone in Z for a lognormal metric, so
    // antithetic pairing cannot increase variance; assert it helps on
    // this fixture (fixed seed => deterministic assertion).
    let (spec, mts, periods) = atm_spec_and_model();
    let plain = forecast_covenant_generic(&spec, &mts, &periods, mc_config(20_000, false, 42))
        .expect("plain");
    let anti = forecast_covenant_generic(&spec, &mts, &periods, mc_config(20_000, true, 42))
        .expect("antithetic");
    assert!(
        anti.breach_probability_stderr[0] <= plain.breach_probability_stderr[0],
        "antithetic se {} > plain se {}",
        anti.breach_probability_stderr[0],
        plain.breach_probability_stderr[0]
    );
}

#[test]
fn antithetic_without_paths_is_rejected() {
    let (spec, mts, periods) = atm_spec_and_model();
    let mut cfg = mc_config(0, true, 42);
    cfg.antithetic = true;
    assert!(
        forecast_covenant_generic(&spec, &mts, &periods, cfg).is_err(),
        "antithetic with num_paths = 0 is an inert flag and must be rejected"
    );
}

#[test]
fn mc_keeps_deterministic_conventions_for_degenerate_bases() {
    // Invalid gross leverage remains a breach in MC mode.
    let spec = CovenantSpec::with_metric(
        crate::engine::Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 4.0 },
            "max_debt_ebitda",
        )
        .with_test_frequency(finstack_quant_core::dates::Tenor::quarterly()),
        "debt_to_ebitda",
    );
    let periods = vec![q(2025, 1)];
    let mts = MockTs::new().with("debt_to_ebitda", periods[0], -10.0);
    let fc = forecast_covenant_generic(&spec, &mts, &periods, mc_config(1_000, false, 42))
        .expect("forecast");
    assert_eq!(fc.breach_probability[0], 1.0);
    assert_eq!(fc.breach_probability_stderr[0], 0.0);
}
