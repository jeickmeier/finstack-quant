//! Fixed per-unit USD references for the captured-path accuracy panel.
//!
//! Offline NumPy 2.5.5 replay using Random123 Philox4x32-10 streams
//! starting at zero, open midpoint Box-Muller and cumulative Brownian
//! increments at ACT/365F fixings. Use 25% vol and 5% continuous carry.
//! The geometric benchmark integrates the joint Gaussian log prices.
//! The OLS slope is a separate diagnostic on the raw observations.
//! Controlled references use a preset three-quarter hedge in every case,
//! with sample deviation and standard error from its discounted residuals.

use super::inputs::{gbm_schedule, live_inputs};
use crate::exotics::asian_option::types::{AsianMcEstimator, AsianOption};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::capture::PathRequest;
use finstack_quant_models::closed_form::asian_option_price;
use finstack_quant_models::monte_carlo::control_variate::{AsianControl, Coefficient};
use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
use finstack_quant_models::monte_carlo::pricer::path_dependent::{
    PathDependentPricer, PathDependentPricerConfig,
};
use finstack_quant_models::monte_carlo::process::gbm::{GbmParams, GbmProcess};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::pricer::Pricer;

use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_models::monte_carlo::results::MonteCarloResult;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use serde_json::{Value, json};
use time::{Duration, Month};

const MOMENT_TOLERANCE: f64 = 1e-10;
const FIXED_BETA: f64 = 0.75;
const BASE_SEED: u64 = 11_565_152_576_386_600_568;
const ACCURACY_SEEDS: [u64; 8] = [
    9_255_866_218_220_120_186,
    9_255_867_317_731_748_397,
    9_255_864_019_196_863_764,
    9_255_865_118_708_491_975,
    9_255_861_820_173_607_342,
    9_255_862_919_685_235_553,
    9_255_859_621_150_350_920,
    9_255_860_720_661_979_131,
];

#[derive(Clone, Copy)]
struct Case {
    id: &'static str,
    paths: usize,
    fixings: usize,
    seasoned: bool,
    exact_steps: usize,
}

const CASES: [Case; 7] = [
    Case {
        id: "asian_option_mc/2500",
        paths: 2_500,
        fixings: 2,
        seasoned: false,
        exact_steps: 2,
    },
    Case {
        id: "asian_option_mc/paths_2500_fixings_12",
        paths: 2_500,
        fixings: 12,
        seasoned: false,
        exact_steps: 12,
    },
    Case {
        id: "asian_option_mc/paths_10000_fixings_12",
        paths: 10_000,
        fixings: 12,
        seasoned: false,
        exact_steps: 12,
    },
    Case {
        id: "asian_option_mc/paths_50000_fixings_12",
        paths: 50_000,
        fixings: 12,
        seasoned: false,
        exact_steps: 12,
    },
    Case {
        id: "asian_option_mc/paths_10000_fixings_2",
        paths: 10_000,
        fixings: 2,
        seasoned: false,
        exact_steps: 2,
    },
    Case {
        id: "asian_option_mc/paths_10000_fixings_52",
        paths: 10_000,
        fixings: 52,
        seasoned: false,
        exact_steps: 52,
    },
    Case {
        id: "asian_option_mc/seasoned_paths_10000_fixings_12_past_6",
        paths: 10_000,
        fixings: 12,
        seasoned: true,
        exact_steps: 6,
    },
];

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("month"), day).expect("date")
}

fn fixture(case: Case, scenario: &str) -> (AsianOption, MarketContext, Date) {
    let start = date(2025, 1, 1);
    let expiry = date(2026, 1, 1);
    let as_of = if case.seasoned {
        date(2025, 7, 1)
    } else {
        start
    };
    let fixing_dates = match case.fixings {
        2 => vec![date(2025, 7, 1), expiry],
        12 => (2..=12)
            .map(|month| date(2025, month, 1))
            .chain([expiry])
            .collect(),
        52 => (1..=52)
            .map(|i| start + Duration::days(365 * i / 52))
            .collect(),
        _ => unreachable!("sealed fixing-count matrix"),
    };
    let past_fixings = if case.seasoned {
        fixing_dates
            .iter()
            .copied()
            .take(6)
            .zip([98.0, 101.0, 99.0, 102.0, 103.0, 100.0])
            .collect()
    } else {
        Vec::new()
    };
    let mut overrides = InstrumentPricingOverrides::default().with_mc_paths(case.paths);
    if scenario != "base" {
        overrides = overrides.with_mc_seed_scenario(scenario);
    }
    let option = AsianOption {
        id: "ASIAN-BENCH".into(),
        underlying_ticker: "SPOT".into(),
        spot_id: "SPOT".into(),
        strike: 100.0,
        option_type: OptionType::Call,
        position: finstack_quant_valuations_core::instruments::Position::Long,
        expiry,
        payment_date: None,
        payment_status: None,
        fixing_authority: Some(finstack_quant_core::market_data::scalars::SeriesAuthority {
            source: "official".into(),
            version: "final".into(),
            basis: "close".into(),
        }),
        mc_estimator: Some(AsianMcEstimator::PlainGbm),
        quantity: 1.0,
        currency: Currency::USD,
        averaging_method: AveragingMethod::Arithmetic,
        fixing_dates,
        day_count: DayCount::Act365F,
        discount_curve_id: "USD-OIS".into(),
        vol_surface_id: "SPOT_VOL".into(),
        div_yield_id: None,
        instrument_pricing_overrides: overrides,
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
        past_fixings,
    };
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.951_229_424_500_714),
            (2.0, 0.904_837_418_035_959_5),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount fixture");
    let surface = finstack_quant_valuations_test_support::volatility::flat_vol_surface(
        "SPOT_VOL",
        &[0.5, 1.0, 2.0],
        &[80.0, 100.0, 120.0],
        0.25,
        None,
    );
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"))
        .insert_price(
            "SPOT_DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );
    (option, market, as_of)
}

#[derive(serde::Deserialize)]
struct Moments {
    mean_x: f64,
    mean_y: f64,
    var_x: f64,
    var_y: f64,
    covariance: f64,
    beta: f64,
    geometric_price: f64,
    fixed_mean: f64,
    fixed_std_dev: f64,
    fixed_stderr: f64,
    // Preserve the panel's original per-case absolute SE limits.
    stderr_tolerance: f64,
    geometric_stderr: f64,
    arithmetic_stderr: f64,
}

fn close(label: &str, actual: f64, reference: f64) {
    assert!(
        actual.is_finite() && reference.is_finite(),
        "{label}: nonfinite value"
    );
    assert!(
        (actual - reference).abs() <= MOMENT_TOLERANCE,
        "{label}: actual={actual:.17e}, reference={reference:.17e}, limit={MOMENT_TOLERANCE}"
    );
}

struct Diagnostic {
    record: Value,
    path_state_bits: Vec<u64>,
    payoff_bits: Vec<[u64; 2]>,
    candidate_bits: [u64; 6],
}

fn require_capture(result: &MonteCarloResult, n: usize, steps: usize) {
    assert_eq!(result.estimate.num_paths, n);
    assert_eq!(result.estimate.num_simulated_paths, n);
    let paths = result
        .capture
        .as_ref()
        .and_then(|c| c.paths.as_ref())
        .expect("full capture");
    assert_eq!(paths.num_paths_total, n);
    assert_eq!(paths.paths.len(), n);
    assert!(paths.paths.iter().all(|path| path.times.len() == steps + 1));
}

fn run_case(case: Case, scenario: &str, use_parallel: bool, retain_path_bits: bool) -> Diagnostic {
    let (option, market, as_of) = fixture(case, scenario);
    option
        .validate_past_fixings(as_of)
        .expect("historical fixing coverage");
    let (bs, params) = live_inputs(&option, &market, as_of).expect("dated inputs");
    let rate = bs.r_eff().expect("GBM rate");
    let df = bs.df;
    let hist_count = params.observed_fixings.len();
    let mut config =
        finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
            &PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            },
            &option.instrument_pricing_overrides,
            &option.id,
            Some("base"),
        )
        .expect("merged MC config");
    config.use_parallel = use_parallel;
    assert_eq!(config.num_paths, case.paths);
    assert_eq!(config.chunk_size, 1_000);
    assert_eq!(config.steps_per_year, 252.0);
    assert_eq!(config.min_steps, 8);
    assert!(!config.antithetic && config.sobol.is_none());
    let (fixing_grid, drift, multipliers) =
        gbm_schedule(&bs, &params.projected_fixings).expect("actual pricing grid");
    assert_eq!(fixing_grid.time_grid.get_num_steps(), case.exact_steps);
    let grid_bits: Vec<_> = fixing_grid
        .time_grid
        .get_times()
        .iter()
        .map(|t| t.to_bits())
        .collect();
    let times = fixing_grid.future_times();
    let fixing_steps = fixing_grid.fixing_steps.clone();
    let process = GbmProcess::new(GbmParams::new(rate, bs.q, bs.sigma).expect("GBM parameters"))
        .with_drift_schedule(std::sync::Arc::new(drift));
    let payoff = |method| {
        Asian::with_history(
            option.option_type,
            option.strike,
            option.quantity,
            method,
            fixing_steps.clone(),
            &params.observed_fixings,
        )
        .expect("Asian payoff")
        .with_fixing_multipliers(&multipliers)
        .expect("fixing multipliers")
    };
    let mut capture_config = config.clone();
    capture_config.capture = Some(PathRequest::all());
    let pricer = PathDependentPricer::new(capture_config);
    let arithmetic = pricer
        .price(
            &process,
            bs.spot,
            fixing_grid.time_grid.clone(),
            &payoff(AveragingMethod::Arithmetic),
            Currency::USD,
            df,
        )
        .expect("arithmetic capture");
    let geometric = pricer
        .price(
            &process,
            bs.spot,
            fixing_grid.time_grid.clone(),
            &payoff(AveragingMethod::Geometric),
            Currency::USD,
            df,
        )
        .expect("geometric capture");
    require_capture(&arithmetic, case.paths, case.exact_steps);
    require_capture(&geometric, case.paths, case.exact_steps);
    let arithmetic_run = arithmetic.run.as_ref().expect("arithmetic run metadata");
    let geometric_run = geometric.run.as_ref().expect("geometric run metadata");
    for run in [arithmetic_run, geometric_run] {
        assert_eq!(run.seed, Some(config.seed));
        assert_eq!(run.num_steps, case.exact_steps);
        assert_eq!(run.chunk_size, 1_000);
        assert_eq!(run.use_parallel, use_parallel);
        assert!(!run.antithetic);
    }
    let mut path_state_bits = Vec::new();
    let mut payoff_bits = Vec::new();
    for (index, (a, g)) in arithmetic
        .capture
        .as_ref()
        .and_then(|c| c.paths.as_ref())
        .expect("arithmetic paths")
        .paths
        .iter()
        .zip(
            &geometric
                .capture
                .as_ref()
                .and_then(|c| c.paths.as_ref())
                .expect("geometric paths")
                .paths,
        )
        .enumerate()
    {
        assert_eq!(a.path_id, index);
        assert_eq!(g.path_id, index);
        assert_eq!(a.times.len(), g.times.len());
        for (at, gt) in a.times.iter().zip(&g.times) {
            assert_eq!(at.to_bits(), gt.to_bits());
        }
        assert_eq!(a.states.len(), g.states.len());
        for (a_state, g_state) in a.states.iter().zip(&g.states) {
            assert_eq!(a_state.to_bits(), g_state.to_bits());
            if retain_path_bits {
                path_state_bits.push(a_state.to_bits());
            }
        }
        assert!(a.pv.is_finite() && g.pv.is_finite());
        if retain_path_bits {
            payoff_bits.push([a.pv.to_bits(), g.pv.to_bits()]);
        }
    }
    let references: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, Moments>,
    > = serde_json::from_str(include_str!("asian_option.json")).expect("seeded path references");
    let batch = &references[case.id][scenario];
    close(
        "arithmetic capture",
        arithmetic.estimate.mean.amount(),
        batch.mean_x,
    );
    close(
        "geometric capture",
        geometric.estimate.mean.amount(),
        batch.mean_y,
    );
    drop(arithmetic);
    drop(geometric);
    // Independently exercise the production one-pass collector.
    let (candidate, _) = PathDependentPricer::new(config.clone())
        .price_asian_pair(
            &process,
            bs.spot,
            fixing_grid.time_grid.clone(),
            &payoff(AveragingMethod::Arithmetic),
            Currency::USD,
            df,
        )
        .expect("production paired moments");
    assert_eq!(candidate.get_count(), case.paths);
    let candidate_mean_x = candidate.get_mean_x().expect("finite").expect("mean_x");
    let candidate_mean_y = candidate.get_mean_y().expect("finite").expect("mean_y");
    let candidate_variance_x = candidate
        .get_variance_x()
        .expect("finite")
        .expect("variance_x");
    let candidate_variance_y = candidate
        .get_variance_y()
        .expect("finite")
        .expect("variance_y");
    let candidate_covariance = candidate
        .get_covariance()
        .expect("finite")
        .expect("covariance");
    for (label, actual, reference) in [
        ("candidate arithmetic mean", candidate_mean_x, batch.mean_x),
        ("candidate geometric mean", candidate_mean_y, batch.mean_y),
        (
            "candidate arithmetic variance",
            candidate_variance_x,
            batch.var_x,
        ),
        (
            "candidate geometric variance",
            candidate_variance_y,
            batch.var_y,
        ),
        (
            "candidate covariance",
            candidate_covariance,
            batch.covariance,
        ),
    ] {
        close(label, actual, reference);
    }
    let mut geometric_params = params.clone();
    geometric_params.averaging = AveragingMethod::Geometric;
    assert_eq!(option.quantity, 1.);
    let analytic = asian_option_price(&geometric_params).expect("finite seasoned control");
    let analytic_reference = batch.geometric_price;
    close(
        "independent geometric control",
        analytic,
        analytic_reference,
    );
    // The diagnostic fit on these groups must never supply the pricing slope.
    let candidate_beta = candidate
        .get_optimal_beta()
        .expect("paired")
        .expect("paired beta");
    close("candidate control beta", candidate_beta, batch.beta);
    assert_ne!(candidate_beta, FIXED_BETA);
    let controlled = PathDependentPricer::new(config.clone())
        .price_controlled_asian(
            &process,
            bs.spot,
            fixing_grid.time_grid,
            &payoff(AveragingMethod::Arithmetic),
            Currency::USD,
            AsianControl {
                discount_factor: df,
                coefficient: Coefficient::Fixed(FIXED_BETA),
            },
        )
        .expect("preset slope");
    assert_eq!(controlled.beta, FIXED_BETA);
    assert_eq!(controlled.pilot_groups, 0);
    assert_eq!(controlled.pilot_trajectories, 0);
    close(
        "matched control PV",
        controlled.expectation.amount(),
        batch.geometric_price,
    );
    let estimate = controlled.pricing.estimate;
    assert_eq!(estimate.num_paths, case.paths);
    assert_eq!(estimate.num_simulated_paths, case.paths);
    close("fixed-slope mean", estimate.mean.amount(), batch.fixed_mean);
    // 1e-12 USD covers path and reduction rounding across the panel.
    assert!((estimate.std_dev.unwrap() - batch.fixed_std_dev).abs() <= 1e-12);
    assert!(
        (estimate.stderr.unwrap() - batch.fixed_stderr).abs() <= batch.stderr_tolerance,
        "{} {scenario}: SE {} vs {}",
        case.id,
        estimate.stderr.unwrap(),
        batch.fixed_stderr
    );
    let geometric_stderr = batch.geometric_stderr;
    assert!(
        (candidate_mean_y - analytic_reference).abs() <= 5.0 * geometric_stderr,
        "{} {scenario}: geometric sample {} vs analytic {}, sampling SE {}",
        case.id,
        candidate_mean_y,
        analytic_reference,
        geometric_stderr
    );
    let production = AsianOptionMcPricer {
        config: PathDependentPricerConfig {
            use_parallel,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    }
    .price_dyn(&option, &market, as_of)
    .expect("production MC price");
    assert_eq!(production.value.currency(), Currency::USD);
    close(
        "public price vs independent seed reference",
        production.value.amount(),
        batch.mean_x,
    );
    let candidate_bits = [
        candidate_mean_x.to_bits(),
        candidate_mean_y.to_bits(),
        candidate_variance_x.to_bits(),
        candidate_variance_y.to_bits(),
        candidate_covariance.to_bits(),
        candidate_beta.to_bits(),
    ];
    let record = json!({
        "case": case.id, "scenario": scenario,
        "fixture": { "instrument": option, "market": market, "as_of": as_of, "model": "MonteCarloGBM" },
        "config": { "seed": config.seed, "num_paths": config.num_paths, "use_parallel": config.use_parallel,
            "chunk_size": config.chunk_size, "steps_per_year": config.steps_per_year, "min_steps": config.min_steps,
            "antithetic": false, "sobol": null },
        "grid": { "base_steps": case.exact_steps, "actual_steps": case.exact_steps, "times_f64_bits": grid_bits,
            "fixing_steps": fixing_steps, "future_fixing_times": times, "fixing_multipliers": multipliers },
        "counts": { "independent_estimators": case.paths, "distinct_physical_paths": case.paths,
            "physical_paths_per_payoff_pass": case.paths, "reference_simulated_path_traversals": 2 * case.paths,
            "historical_fixings": hist_count, "future_fixings": case.fixings - hist_count },
        "references": {
            "arithmetic_mean": batch.mean_x, "geometric_mean": batch.mean_y,
            "arithmetic_variance": batch.var_x, "geometric_variance": batch.var_y,
            "covariance": batch.covariance, "diagnostic_beta": batch.beta,
            "analytic_control": analytic_reference, "fixed_mean": batch.fixed_mean,
            "fixed_std_dev": batch.fixed_std_dev, "fixed_stderr": batch.fixed_stderr,
            "geometric_stderr": geometric_stderr, "arithmetic_stderr": batch.arithmetic_stderr
        },
        "fixed_coefficient_replay": {
            "beta": controlled.beta, "std_dev": estimate.std_dev,
            "adjusted_mean": estimate.mean.amount(), "adjusted_stderr": estimate.stderr, "adjusted_ci95": estimate.ci_95
        },
        "production_value": production.value.amount(), "currency": "USD",
        "candidate": { "source": "PathDependentPricer::price_asian_pair",
            "independent_estimators": candidate.get_count(), "configured_physical_paths": config.num_paths,
            "retains_paths": false, "arithmetic_mean": candidate_mean_x, "geometric_mean": candidate_mean_y,
            "arithmetic_variance": candidate_variance_x, "geometric_variance": candidate_variance_y,
            "covariance": candidate_covariance, "beta": candidate_beta,
            "analytic_control": analytic,
            "moment_estimate_f64_bits": candidate_bits },
        "tolerances": { "absolute_per_unit_moments": MOMENT_TOLERANCE, "geometric_sampling_standard_errors": 5.0 },
        "uncertainty": "Fixed external slope for regression comparison only. The plain production run has no pilot."
    });
    Diagnostic {
        record,
        path_state_bits,
        payoff_bits,
        candidate_bits,
    }
}

#[test]
#[ignore = "Full captured-path accuracy panel for the valuation performance investigation"]
fn asian_mc_performance_accuracy_panel() {
    for (index, case) in CASES.into_iter().enumerate() {
        let mut diagnostic = run_case(case, "base", true, index == 0);
        assert_eq!(
            diagnostic.record["config"]["seed"].as_u64(),
            Some(BASE_SEED)
        );
        if index == 0 {
            let serial = run_case(case, "base", false, true);
            assert_eq!(diagnostic.path_state_bits, serial.path_state_bits);
            assert_eq!(diagnostic.payoff_bits, serial.payoff_bits);
            assert_eq!(diagnostic.candidate_bits, serial.candidate_bits);
            diagnostic.record["serial_parallel_path_and_payoff_bits_equal"] = json!(true);
            diagnostic.record["serial_parallel_candidate_moment_bits_equal"] = json!(true);
        }
        println!("FQ_MC_DIAGNOSTIC {}", diagnostic.record);
    }
    for case in [CASES[2], CASES[6]] {
        for (index, seed) in ACCURACY_SEEDS.into_iter().enumerate() {
            let scenario = format!("b4_accuracy_{index:02}");
            let diagnostic = run_case(case, &scenario, true, false);
            assert_eq!(diagnostic.record["config"]["seed"].as_u64(), Some(seed));
            println!("FQ_MC_DIAGNOSTIC {}", diagnostic.record);
        }
    }
}
