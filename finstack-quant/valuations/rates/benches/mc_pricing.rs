//! Monte Carlo pricing benchmarks (public API).
//!
//! Benchmarks LSMC Bermudan swaption pricing via the public pricer API.

use finstack_quant_models::types::OptionType;

use criterion::{Bencher, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_hw1f_params;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_rates::swaption::BermudanSwaptionLmmPricer;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionParams, BermudanSwaptionPricer,
    BermudanSwaptionPricerConfig, PreparedHullWhiteModel,
};
use std::hint::black_box;
use time::Month;

#[path = "../../benches/support/record.rs"]
mod record;
#[path = "../../benches/support/mod.rs"]
mod support;

fn assert_usd_value(value: &Money) {
    assert!(value.amount().is_finite());
    assert_eq!(value.currency(), Currency::USD);
}

fn build_swaption(as_of: Date) -> BermudanSwaption {
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    BermudanSwaption::new(BermudanSwaptionParams {
        id: "BERM-LSMC-BENCH".into(),
        option_type: OptionType::Call,
        notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: 0.03,
        underlying_start_date: swap_start,
        underlying_maturity: swap_end,
        exercise_schedule: BermudanSchedule::co_terminal(
            first_exercise,
            swap_end,
            Tenor::semi_annual(),
        )
        .expect("valid Bermudan schedule"),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "USD-VOL".into(),
    })
    .expect("valid Bermudan swaption")
}

fn build_market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve");

    let base_date = curve.base_date();
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_swaption_hw1f(
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                kappa: 0.03,
                sigma: 0.01,
            },
        )
        .expect("HW1F model block")
}

fn capture_result(
    case: &str,
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
    config: &BermudanSwaptionPricerConfig,
    value: &Money,
    pricer: &BermudanSwaptionPricer,
) {
    record::capture(case, || {
        // Full diagnostics are capture-only: normal preflight and timed calls
        // retain their original Money extraction and drop boundary.
        let result = pricer
            .price_dyn(swaption, market, as_of)
            .expect("capture pricing diagnostics");
        assert_eq!(
            result.value, *value,
            "capture must replay the preflight value"
        );
        let model = pricer.key().model;
        let is_mc = model == ModelKey::MonteCarloHullWhite1F;
        if is_mc {
            let mc_cfg = config.mc.expect("explicit MC config");
            for metric in ["mc_stderr", "mc_num_paths", "mc_ci_95_low", "mc_ci_95_high"] {
                assert!(
                    result
                        .get_measures()
                        .get(metric)
                        .expect("LSMC diagnostic")
                        .is_finite()
                );
            }
            assert!(!mc_cfg.oos_lsmc);
            assert_eq!(
                result.get_measures()["mc_num_paths"],
                mc_cfg.num_paths as f64
            );
            match result.details.as_ref() {
                Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(mc)) => {
                    assert_eq!(mc.seed, mc_cfg.seed);
                }
                other => panic!("expected MonteCarlo details, got {other:?}"),
            }
            assert!(result.get_measures()["mc_stderr"] >= 0.0);
            assert!(result.get_measures()["mc_ci_95_low"] <= result.value.amount());
            assert!(result.get_measures()["mc_ci_95_high"] >= result.value.amount());
        }
        serde_json::json!({
            "fixture": {
                "instrument": swaption,
                "market": market,
                "as_of": as_of,
                "model": model,
                "config": {
                    "tree_steps": config.tree_steps,
                    "mc": config.mc,
                    "mc_base_steps": config.mc_base_steps,
                    "prepared_model": config.prepared_model.is_some(),
                },
                "exercise_times": swaption.exercise_times(as_of).expect("exercise times"),
            },
            "output": {
                "value": result.value,
                "value_bits": result.value.amount().to_bits(),
                "measures": result.get_measures(),
            },
        })
    });
}

fn bench_lsmc_case(b: &mut Bencher<'_>, case: &str, num_paths: usize, base_steps: Option<usize>) {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swaption = build_swaption(as_of);
    let market = build_market(as_of);
    let config = BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: false,
        }),
        mc_base_steps: base_steps,
        ..Default::default()
    };
    let pricer = BermudanSwaptionPricer::lsmc_with_config(config.clone());
    assert_eq!(pricer.key().model, ModelKey::MonteCarloHullWhite1F);
    support::bench(
        b,
        || {
            pricer
                .price_dyn(black_box(&swaption), black_box(&market), as_of)
                .expect("lsmc price")
                .value
        },
        |value| {
            assert_usd_value(value);
            capture_result(case, &swaption, &market, as_of, &config, value, &pricer);
        },
    );
}

fn bench_bermudan_lsmc(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_bermudan_lsmc");
    let num_paths = 50_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(
        BenchmarkId::from_parameter(num_paths),
        &num_paths,
        |b, &n| {
            bench_lsmc_case(b, "mc_bermudan_lsmc/50000", n, None);
        },
    );
    group.finish();
}

fn bench_bermudan_lsmc_axes(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_bermudan_lsmc_axes");
    for (num_paths, base_steps) in [
        (5_000, 128),
        (20_000, 128),
        (50_000, 128),
        (20_000, 64),
        (20_000, 256),
    ] {
        let suffix = format!("paths_{num_paths}/base_{base_steps}");
        let case = format!("mc_bermudan_lsmc_axes/{suffix}");
        group.throughput(Throughput::Elements(num_paths as u64));
        group.bench_function(suffix, |b| {
            bench_lsmc_case(b, &case, num_paths, Some(base_steps));
        });
    }
    group.finish();
}

fn bench_bermudan_hw_tree(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_bermudan_hw_tree");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    group.bench_function("calibrate_each_price", |b| {
        let swaption = build_swaption(as_of);
        let market = build_market(as_of);
        let config = BermudanSwaptionPricerConfig {
            tree_steps: 100,
            ..Default::default()
        };
        let calibrate_each = BermudanSwaptionPricer::tree_with_config(config.clone());
        assert_eq!(calibrate_each.key().model, ModelKey::HullWhite1F);
        support::bench(
            b,
            || {
                calibrate_each
                    .price_dyn(black_box(&swaption), black_box(&market), as_of)
                    .expect("hw tree price")
                    .value
            },
            |value| {
                assert_usd_value(value);
                capture_result(
                    "mc_bermudan_hw_tree/calibrate_each_price",
                    &swaption,
                    &market,
                    as_of,
                    &config,
                    value,
                    &calibrate_each,
                );
            },
        );
    });

    group.bench_function("pre_calibrated_100_steps", |b| {
        let swaption = build_swaption(as_of);
        let market = build_market(as_of);
        let hw_params = resolve_hw1f_params(
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            None,
            "Bermudan tree",
            &market,
        )
        .expect("fitted HW1F parameters");
        let hw_params = finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams::new(
            hw_params.kappa(),
            hw_params.get_sigma(0.0).expect("sigma"),
        )
        .expect("positive HW1F params");
        let ttm = swaption.time_to_maturity(as_of).expect("ttm");
        let disc = market.get_discount("USD-OIS").expect("USD-OIS");
        let cached = PreparedHullWhiteModel::prepare(
            hw_params,
            100,
            disc.as_ref(),
            as_of,
            ttm,
            &swaption.exercise_times(as_of).expect("exercise times"),
        )
        .expect("pre-calibrated HW tree");
        let config = BermudanSwaptionPricerConfig {
            tree_steps: 100,
            prepared_model: Some(cached),
            ..Default::default()
        };
        let reused = BermudanSwaptionPricer::tree_with_config(config.clone());
        assert_eq!(reused.key().model, ModelKey::HullWhite1F);
        support::bench(
            b,
            || {
                reused
                    .price_dyn(black_box(&swaption), black_box(&market), as_of)
                    .expect("cached hw tree price")
                    .value
            },
            |value| {
                assert_usd_value(value);
                capture_result(
                    "mc_bermudan_hw_tree/pre_calibrated_100_steps",
                    &swaption,
                    &market,
                    as_of,
                    &config,
                    value,
                    &reused,
                );
            },
        );
    });
    group.finish();
}

fn bench_lmm_consumer(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_lmm_consumer");
    group.throughput(Throughput::Elements(4_096));
    for &(suffix, two_exercises) in &[
        ("single_exercise_20f_2048_estimators", false),
        ("two_exercise_20f_2048_estimators", true),
    ] {
        group.bench_function(suffix, |b| {
            let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("as-of");
            let start = Date::from_calendar_date(2026, Month::January, 2).expect("swap start");
            let end = Date::from_calendar_date(2036, Month::January, 2).expect("swap maturity");
            let mut exercises = vec![start];
            if two_exercises {
                exercises.push(Date::from_calendar_date(2028, Month::January, 2).expect("second exercise"));
            }
            let mut swaption = BermudanSwaption::new(BermudanSwaptionParams {
                id: format!("CCM-LMM-{suffix}").into(),
                option_type: OptionType::Call,
                notional: Money::new(1_000_000.0, Currency::USD).expect("notional"),
                strike: 0.03,
                underlying_start_date: start,
                underlying_maturity: end,
                exercise_schedule: BermudanSchedule::new(exercises.clone()),
                discount_curve_id: "D".into(),
                forward_curve_id: "D".into(),
                vol_surface_id: "UNUSED".into(),
            }).expect("supported physical co-terminal contract");
            swaption.underlying_fixed_leg.frequency = Tenor::semi_annual();
            swaption.underlying_fixed_leg.day_count = DayCount::Act360;
            swaption.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
            swaption.underlying_float_leg.frequency = Tenor::semi_annual();
            swaption.underlying_float_leg.day_count = DayCount::Act360;
            swaption.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
            swaption.instrument_pricing_overrides.model_config.lmm_base_vol = Some(0.15);
            let curve = DiscountCurve::builder("D")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([0.0_f64, 1.0, 3.0, 7.0, 12.0].map(|t| (t, finstack_quant_core::math::Compounding::Continuous.df_from_rate(0.03, t).expect("continuous zero rate"))))
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build().expect("single-curve LMM market");
            let market = MarketContext::new().insert(curve).expect("insert market curve");
            let discount = market.get_discount("D").expect("discount curve");
            let params = BermudanSwaptionLmmPricer::build_lmm_params_checked(
                &swaption,
                discount.as_ref(),
                as_of,
                0.15,
                0.0,
                finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile::LinearTwoFactorV1,
            ).expect("canonical LMM parameters");
            params.validate().expect("supported LMM model");
            assert_eq!(params.num_forwards, 20);
            assert_eq!(params.num_factors, 2);
            assert_eq!(swaption.exercise_schedule.effective_dates(), exercises);
            let config = finstack_quant_valuations_core::instruments::pricing_overrides::LmmBermudanConfig {
                displacement: 0.0,
                loading_profile: finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile::LinearTwoFactorV1,
                train_groups: 1_024,
                price_groups: 1_024,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: true,
            };
            let pricer = BermudanSwaptionLmmPricer::with_lmm_config(config).expect("valid LMM config");
            assert_eq!(pricer.key().model, ModelKey::LmmMonteCarlo);
            support::bench(
                b,
                || pricer.price_dyn(black_box(&swaption), black_box(&market), black_box(as_of))
                    .expect("complete public LMM consumer price"),
                |result| {
                    assert_usd_value(&result.value);
                    assert!(result.value.amount() > 0.0);
                    assert!(result.get_measures().values().all(|value| value.is_finite()));
                    assert!(result.get_measures().get("mc_stderr").is_some_and(|value| *value > 0.0));
                    record::capture(&format!("mc_lmm_consumer/{suffix}"), || serde_json::json!({
                        "fixture": {
                            "as_of": as_of,
                            "swaption": swaption,
                            "params": params,
                            "config": config,
                            "curve": {"id":"D", "day_count":"ACT/365F", "interpolation":"log_linear", "flat_rate":0.03, "pillars":[0.0,1.0,3.0,7.0,12.0]},
                            "estimators":2048,
                            "physical_paths":4096,
                        },
                        "output": {
                            "value":result.value,
                            "value_bits":result.value.amount().to_bits(),
                            "measures":result.get_measures(),
                        },
                    }));
                },
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_bermudan_hw_tree,
    bench_bermudan_lsmc,
    bench_bermudan_lsmc_axes,
    bench_lmm_consumer
);
criterion_main!(benches);
