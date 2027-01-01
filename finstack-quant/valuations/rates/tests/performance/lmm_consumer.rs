//! CCM-I5 production LMM path-capture panel.
//!
//! The adjacent offline reference was calculated with NumPy 2.5.1 using
//! the specified Philox input streams (7, 42 and 20261107), semiannual
//! ACT/360 accruals, ACT/365F model time and the flat 3% continuous curve.
//! The independent matrix calculation used terminal-measure pairwise
//! covariances, predictor-corrector evolution, bond-ratio payoffs and an
//! in-sample NumPy least-squares fit on [1, S, A, S², SA]. Each path entry
//! is [exercise step (0 for expiration), discounted USD PV]. Rows are in
//! physical path order, primary and antithetic alternately. Summary values
//! use 2,048 independent pair averages and sample standard errors.

use super::*;
use crate::swaption::BermudanSwaptionLmmPricer;
use crate::swaption::{BermudanSchedule, BermudanSwaption, BermudanSwaptionParams};
use finstack_quant_core::canonical::content_hash;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::pricer::Pricer;
use serde::Deserialize;
use serde_json::{Value, json};
use time::macros::date;

const SEEDS: [u64; 3] = [7, 42, 20_261_107];
const NOTIONAL: f64 = 1_000_000.0;
// The tighter CCM-I5 bound is one millionth of a dollar on USD 1m.
// Apply it to every path as well as to the mean and standard error.
const USD_TOLERANCE: f64 = 1e-6;
const PATH_RELATIVE_BOUND: f64 = 1e-13;
const PATH_ABSOLUTE_BOUND: f64 = 1e-16;

#[derive(Deserialize)]
struct Reference {
    seed: u64,
    two: bool,
    mean: f64,
    stderr: f64,
    first_forwards: [f64; 20],
    paths: Vec<(usize, f64)>,
}

struct Fixture {
    as_of: Date,
    option: BermudanSwaption,
    market: MarketContext,
    params: LmmParams,
    exercises: Vec<f64>,
    grid: TimeGrid,
    indices: Vec<usize>,
    swap: LmmBermudanSwap,
    config: Hw1fMcConfig,
}

fn fixture(two_exercises: bool, seed: u64) -> Fixture {
    let as_of = date!(2025 - 01 - 02);
    let start = date!(2026 - 01 - 02);
    let end = date!(2036 - 01 - 02);
    let dates = if two_exercises {
        vec![start, date!(2028 - 01 - 02)]
    } else {
        vec![start]
    };
    let mut option = BermudanSwaption::new(BermudanSwaptionParams {
        id: if two_exercises {
            "CCM-LMM-two_exercise_20f_2048_estimators"
        } else {
            "CCM-LMM-single_exercise_20f_2048_estimators"
        }
        .into(),
        option_type: OptionType::Call,
        notional: Money::new(NOTIONAL, Currency::USD).expect("notional"),
        strike: 0.03,
        underlying_start_date: start,
        underlying_maturity: end,
        exercise_schedule: BermudanSchedule::new(dates),
        discount_curve_id: "D".into(),
        forward_curve_id: "D".into(),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("supported LMM contract");
    option.underlying_fixed_leg.frequency = Tenor::semi_annual();
    option.underlying_fixed_leg.day_count = DayCount::Act360;
    option.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    option.underlying_float_leg.frequency = Tenor::semi_annual();
    option.underlying_float_leg.day_count = DayCount::Act360;
    option.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
    option
        .instrument_pricing_overrides
        .model_config
        .lmm_base_vol = Some(0.15);
    let curve = DiscountCurve::builder("D")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.970_445_533_548_508_2),
            (3.0, 0.913_931_185_271_228_2),
            (7.0, 0.810_584_245_970_187_1),
            (12.0, 0.697_676_326_071_031),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("single-curve market");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let curve = market.get_discount("D").expect("discount curve");
    let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
        &option,
        curve.as_ref(),
        as_of,
        0.15,
        0.0,
        finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile::LinearTwoFactorV1,
    )
    .expect("canonical LMM params");
    assert_eq!(params.num_forwards, 20);
    assert_eq!(params.num_factors, 2);
    let config = Hw1fMcConfig {
        num_paths: 2_048,
        seed,
        antithetic: true,
        min_steps_between_events: 4,
        basis_degree: 2,
        oos_lsmc: false,
    };
    let exercises = option.exercise_times(as_of).expect("exercise model times");
    let (grid, indices) =
        build_exercise_aligned_grid(&exercises, &params, 4).expect("canonical grid");
    for (&exercise, &index) in exercises.iter().zip(&indices) {
        assert_eq!(exercise.to_bits(), grid.get_time(index).unwrap().to_bits());
    }
    let swap = LmmBermudanSwap {
        strike: 0.03,
        payer: true,
        notional: NOTIONAL,
        discount_factor_terminal: curve
            .df_between_dates(as_of, end)
            .expect("terminal discount"),
        currency: Currency::USD,
    };
    Fixture {
        as_of,
        option,
        market,
        params,
        exercises,
        grid,
        indices,
        swap,
        config,
    }
}

fn check_case(reference: &Reference) -> Value {
    let f = fixture(reference.two, reference.seed);
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let (engine, capture) = with_capture(Some(&request), || {
        price_bermudan_lmm(&f.params, &f.exercises, &f.swap, &f.config)
    })
    .expect("private engine price with path capture");
    let paths = capture
        .expect("capture requested")
        .paths
        .expect("pricing paths")
        .paths;
    assert_eq!(paths.len(), 4_096);
    assert_eq!(paths.len(), reference.paths.len());
    let mut maximum_path_difference = 0.0_f64;
    for (id, (path, &(exercise_step, expected_pv))) in
        paths.iter().zip(&reference.paths).enumerate()
    {
        assert_eq!(path.path_id, id);
        let last = path.events.last().expect("exercise or expiration");
        if exercise_step == 0 {
            assert_eq!(last.kind, "expire");
            assert_eq!(last.step, *f.indices.last().expect("expiry index"));
        } else {
            assert_eq!(last.kind, "exercise");
            assert_eq!(last.step, exercise_step);
        }
        let error = (path.pv - expected_pv).abs();
        assert!(
            error <= USD_TOLERANCE,
            "path {id}: {} vs {expected_pv}",
            path.pv
        );
        maximum_path_difference = maximum_path_difference.max(error);

        // Production records each visited state through the stopping date.
        // With positive, undisplaced forwards all states must stay positive.
        assert_eq!(path.times, f.grid.get_times()[..=last.step]);
        assert!(
            path.states
                .iter()
                .all(|rate| rate.is_finite() && *rate > 0.0)
        );
        for (index, &fixing) in f.params.tenors.iter().take(20).enumerate() {
            if fixing >= last.time {
                break;
            }
            let step = path
                .times
                .binary_search_by(|time| time.total_cmp(&fixing))
                .expect("fixing on grid");
            let fixed = path.state(step, 20).expect("fixing state")[index];
            for later in (step + 1)..=last.step {
                assert_eq!(path.state(later, 20).expect("later state")[index], fixed);
            }
        }
    }
    let first = paths[0]
        .state(f.indices[0], 20)
        .expect("first exercise state");
    for (&rate, &expected) in first.iter().zip(&reference.first_forwards) {
        let bound = PATH_RELATIVE_BOUND * expected.abs().max(0.01) + PATH_ABSOLUTE_BOUND;
        assert!(
            (rate - expected).abs() <= bound,
            "forward {rate} vs {expected}"
        );
    }

    // Cross-path summary moments (mean and population std) across all 4,096 paths
    // at exercise 0 and across surviving paths at exercise 1 (`lmm_consumer.py`).
    let (ex0_mean_ref, ex0_std_ref) = match reference.seed {
        7 => (
            [
                0.029665826152981342,
                0.02976067724820221,
                0.02982006857615523,
            ],
            [
                0.004529641665056229,
                0.0037496781545863327,
                0.0033203395840439567,
            ],
        ),
        42 => (
            [
                0.029635927066607424,
                0.029740136451772124,
                0.02980409762138498,
            ],
            [
                0.004313564113231581,
                0.0035740448604604496,
                0.0031681387229597255,
            ],
        ),
        20_261_107 => (
            [
                0.029644981924212468,
                0.029747496905539527,
                0.029810241308701458,
            ],
            [
                0.004376938641399527,
                0.0036365155024826084,
                0.003228255728100927,
            ],
        ),
        other => panic!("unexpected seed {other}"),
    };
    let n_paths = paths.len() as f64;
    for (pos, idx) in [0usize, 10, 19].into_iter().enumerate() {
        let vals: Vec<f64> = paths
            .iter()
            .map(|p| p.state(f.indices[0], 20).expect("ex0 state")[idx])
            .collect();
        let mean = vals.iter().sum::<f64>() / n_paths;
        let var = vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n_paths;
        let std = var.sqrt();
        assert!(
            (mean - ex0_mean_ref[pos]).abs() < 1e-12,
            "ex0[{idx}] mean={mean} vs {}",
            ex0_mean_ref[pos]
        );
        assert!(
            (std - ex0_std_ref[pos]).abs() < 1e-12,
            "ex0[{idx}] std={std} vs {}",
            ex0_std_ref[pos]
        );
    }
    if reference.two {
        let (surv_ref, ex1_mean_ref, ex1_std_ref) = match reference.seed {
            7 => (
                3_309usize,
                [
                    0.028044621432051404,
                    0.02835159657206811,
                    0.028756952197864755,
                ],
                [
                    0.006155687155996997,
                    0.0055511143762214995,
                    0.005029629658241389,
                ],
            ),
            42 => (
                3_418usize,
                [
                    0.02814094021047706,
                    0.028435567976053004,
                    0.028819370656618326,
                ],
                [
                    0.00616324359916231,
                    0.005573426278326433,
                    0.005077466210749909,
                ],
            ),
            20_261_107 => (
                3_309usize,
                [
                    0.0280803118714641,
                    0.028370188403420565,
                    0.028745928507767495,
                ],
                [
                    0.006324960167800086,
                    0.005693971871582495,
                    0.0051085535802600675,
                ],
            ),
            other => panic!("unexpected seed {other}"),
        };
        let ex1_idx = f.indices[1];
        let surviving: Vec<_> = paths.iter().filter(|p| p.times.len() > ex1_idx).collect();
        assert_eq!(surviving.len(), surv_ref);
        let m = surviving.len() as f64;
        for (pos, idx) in [4usize, 10, 19].into_iter().enumerate() {
            let vals: Vec<f64> = surviving
                .iter()
                .map(|p| p.state(ex1_idx, 20).expect("ex1 state")[idx])
                .collect();
            let mean = vals.iter().sum::<f64>() / m;
            let var = vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / m;
            let std = var.sqrt();
            assert!(
                (mean - ex1_mean_ref[pos]).abs() < 1e-12,
                "ex1[{idx}] mean={mean} vs {}",
                ex1_mean_ref[pos]
            );
            assert!(
                (std - ex1_std_ref[pos]).abs() < 1e-12,
                "ex1[{idx}] std={std} vs {}",
                ex1_std_ref[pos]
            );
        }
    }
    assert_eq!(engine.mean.currency(), Currency::USD);
    assert_eq!(
        engine.ci_95.expect("sampled estimate").0.currency(),
        Currency::USD
    );
    assert_eq!(
        engine.ci_95.expect("sampled estimate").1.currency(),
        Currency::USD
    );
    assert_eq!(engine.num_paths, 2_048);
    assert_eq!(engine.num_simulated_paths, 4_096);
    assert!((engine.mean.amount() - reference.mean).abs() <= USD_TOLERANCE);
    assert!((engine.stderr.expect("sampled estimate") - reference.stderr).abs() <= USD_TOLERANCE);
    // Public LMM pricer requires explicit LmmBermudanConfig with oos_lsmc = true (Rec 09 Cl. 2).
    assert!(
        BermudanSwaptionLmmPricer::with_lmm_config(
            finstack_quant_valuations_core::instruments::pricing_overrides::LmmBermudanConfig {
                displacement: 0.0,
                loading_profile: finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile::LinearTwoFactorV1,
                train_groups: f.config.num_paths,
                price_groups: f.config.num_paths,
                seed: f.config.seed,
                antithetic: f.config.antithetic,
                min_steps_between_events: f.config.min_steps_between_events,
                basis_degree: f.config.basis_degree,
                oos_lsmc: false,
            }
        )
        .is_err(),
        "public LMM pricer must reject in-sample oos_lsmc = false"
    );
    let public = BermudanSwaptionLmmPricer::with_lmm_config(
        finstack_quant_valuations_core::instruments::pricing_overrides::LmmBermudanConfig {
            displacement: 0.0,
            loading_profile: finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile::LinearTwoFactorV1,
            train_groups: 1_024,
            price_groups: 1_024,
            seed: f.config.seed,
            antithetic: f.config.antithetic,
            min_steps_between_events: f.config.min_steps_between_events,
            basis_degree: f.config.basis_degree,
            oos_lsmc: true,
        },
    )
    .expect("valid OOS LMM config")
    .price_dyn(&f.option, &f.market, f.as_of)
    .expect("complete public consumer");
    assert_eq!(public.value.currency(), Currency::USD);
    let public_stderr = public.get_measures()["mc_stderr"];
    assert!((public.value.amount() - reference.mean).abs() <= 5.0 * public_stderr + 250.0);
    json!({
        "case":if reference.two {"mc_lmm_consumer/two_exercise_20f_2048_estimators"} else {"mc_lmm_consumer/single_exercise_20f_2048_estimators"},
        "seed":reference.seed,
        "config":f.config,
        "params":f.params,
        "actual_steps":f.grid.get_num_steps(),
        "grid_bits":f.grid.get_times().iter().map(|t| t.to_bits()).collect::<Vec<_>>(),
        "exercise_times":f.exercises,
        "exercise_indices":f.indices,
        "max_path_pv_difference":maximum_path_difference,
        "reference_mean":reference.mean,
        "reference_stderr":reference.stderr,
        "engine":engine,
        "public_value_bits":public.value.amount().to_bits(),
    })
}

#[test]
fn ccm_lmm_consumer_fixtures_are_supported() {
    for two in [false, true] {
        let f = fixture(two, 42);
        assert_eq!(f.config.simulated_path_count(), 4_096);
        assert_eq!(f.exercises.len(), if two { 2 } else { 1 });
        assert_eq!(f.params.num_forwards, 20);
        assert!(f.swap.discount_factor_terminal > 0.0);
    }
}

#[test]
#[ignore = "slow: CCM-I5 independent path and exercise references"]
fn ccm_lmm_consumer_panel() {
    let source = include_str!("lmm_consumer.json");
    let panel: [Reference; 6] = serde_json::from_str(source).expect("CCM-I5 reference panel");
    let mut cases = Vec::new();
    for two in [false, true] {
        for seed in SEEDS {
            let reference = panel
                .iter()
                .find(|case| case.seed == seed && case.two == two)
                .expect("missing reference case");
            cases.push(check_case(reference));
        }
    }
    let record = json!({
        "schema":"ccm.lmm_consumer_numerics/2",
        "reference_source_hash":content_hash(&source).expect("reference hash"),
        "bounds":{
            "path_relative":PATH_RELATIVE_BOUND,"path_absolute":PATH_ABSOLUTE_BOUND,
            "path_mean_stderr_usd":USD_TOLERANCE,
            "exercise_decision_changes":0,
        },
        "seeds":SEEDS,"cases":cases,
        "existing_default_pv_pin":"0x40c98c29d93c5d7b; unchanged source test remains required",
    });
    if let Ok(path) = std::env::var("CCM_LMM_CONSUMER_NUMERICS_OUTPUT") {
        let bytes = serde_json::to_vec_pretty(&record).expect("numerical record JSON");
        assert!(bytes.len() < 500_000, "keep numerical export compact");
        let path = std::path::Path::new(&path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("export directory");
        }
        std::fs::write(path, bytes).expect("numerical export");
    }
}

#[test]
fn lmm_single_period_caplet() {
    // Annual, unadjusted ACT/365F from 6 Jan 2025. Exercise 6 Jan 2027,
    // one remaining payment 6 Jan 2028. A physically settled payer on
    // this single accrual is a caplet. The price kernel takes year fractions.
    // The terminal discount uses annual compounding at the flat 3% rate.
    let swap = LmmBermudanSwap {
        strike: 0.03,
        payer: true,
        notional: NOTIONAL,
        discount_factor_terminal: 0.9151416593531596,
        currency: Currency::USD,
    };
    let loadings = [[0.15, 0.05, 0.0], [0.148, 0.05, 0.0], [0.146, 0.05, 0.0]];
    // Offline Random123 Philox4x32-10, Box-Muller and 24 monthly Brownian
    // increments per stream. Under the payment measure the displaced final
    // forward is geometric Brownian, evaluated directly at expiry in NumPy.
    // Each row lists discounted USD path values in stream order. Means and
    // sample standard errors below are from those same independent arrays.
    let rows: [Vec<f64>; 4] = serde_json::from_str(include_str!("lmm_caplet_pvs.json"))
        .expect("three seeded panels and zero-volatility control");
    let cases = [
        (7, 2048, loadings, 2713.7870624269226, 104.30129522839793),
        (42, 2048, loadings, 2692.5310792050177, 99.62596680319324),
        (
            20_261_107,
            2048,
            loadings,
            2609.0247139498724,
            96.72408964598826,
        ),
        (7, 64, [[0.0; 3]; 3], 0.0, 0.0),
    ];
    for ((seed, num_paths, vol, mean, stderr), targets) in cases.into_iter().zip(rows) {
        let params = LmmParams {
            num_forwards: 3,
            num_factors: 2,
            tenors: vec![0.0, 1.0, 2.0, 3.0],
            accrual_factors: vec![1.0; 3],
            displacements: vec![0.005; 3],
            vol_times: vec![],
            vol_values: vec![vol.to_vec()],
            initial_forwards: vec![0.03; 3],
        };
        let config = Hw1fMcConfig {
            num_paths,
            seed,
            antithetic: false,
            min_steps_between_events: 12,
            basis_degree: 2,
            oos_lsmc: false,
        };
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let (price, capture) = with_capture(Some(&request), || {
            price_bermudan_lmm(&params, &[2.0], &swap, &config)
        })
        .expect("one exercise, one accrual");
        let paths = capture.expect("capture").paths.expect("paths").paths;
        assert_eq!(price.num_simulated_paths, num_paths);
        assert_eq!(price.num_paths, num_paths);
        assert_eq!(price.mean.currency(), Currency::USD);
        assert_eq!(paths.len(), num_paths);
        assert_eq!(targets.len(), num_paths);
        for (id, (path, expected)) in paths.iter().zip(targets).enumerate() {
            assert_eq!(path.path_id, id);
            assert_eq!(path.times.last(), Some(&2.0));
            assert!(
                (path.pv - expected).abs() <= USD_TOLERANCE,
                "seed {seed}, path {id}"
            );
        }
        assert!((price.mean.amount() - mean).abs() <= USD_TOLERANCE);
        let error = price.stderr.expect("sampled standard error");
        assert!((error - stderr).abs() <= USD_TOLERANCE);
        if stderr == 0.0 {
            assert_eq!(error, 0.0);
        } else {
            // QuantLib 1.43 displaced Black caplet, 50 bp shift. Keep the
            // independent analytic check separate from seeded path parity.
            assert!((price.mean.amount() - 2783.2652602596595).abs() < 4.0 * stderr);
        }
    }
}
