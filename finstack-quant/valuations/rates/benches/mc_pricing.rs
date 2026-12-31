//! Monte Carlo pricing benchmarks (public API).
//!
//! Benchmarks LSMC Bermudan swaption pricing via the public pricer API.

use finstack_quant_models::types::OptionType;

use criterion::{Bencher, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hull_white::hw1f_scalar_keys;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::{
    Hw1fParamFamily, resolve_hw1f_params,
};
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_rates::swaption::BermudanSwaptionLmmPricer;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionParams, BermudanSwaptionPricer,
    BermudanSwaptionPricerConfig, PreparedHullWhiteModel,
};
use std::hint::black_box;
use time::Month;

#[path = "../../benches/support/mod.rs"]
mod support;

fn check_usd(value: &Money) {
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

    let (kappa, sigma) = hw1f_scalar_keys("USD-OIS");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_price(kappa, MarketScalar::unitless(0.03).expect("HW1F kappa"))
        .insert_price(sigma, MarketScalar::unitless(0.01).expect("HW1F sigma"))
}

fn bench_lsmc_case(b: &mut Bencher<'_>, num_paths: usize, base_steps: Option<usize>) {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swaption = build_swaption(as_of);
    let market = build_market(as_of);
    let config = BermudanSwaptionPricerConfig {
        mc: Hw1fMcConfig {
            num_paths,
            seed: 42,
            ..BermudanSwaptionPricerConfig::DEFAULT_MC
        },
        mc_base_steps: base_steps,
        ..Default::default()
    };
    let pricer = BermudanSwaptionPricer::lsmc_with_config(config);
    support::bench(
        b,
        || {
            pricer
                .price_dyn(black_box(&swaption), black_box(&market), as_of)
                .expect("lsmc price")
                .value
        },
        check_usd,
    );
}

fn bench_bermudan_lsmc(c: &mut Criterion) {
    let mut group = c.benchmark_group("mc_bermudan_lsmc");
    let num_paths = 50_000;
    group.throughput(Throughput::Elements(num_paths as u64));
    group.bench_with_input(
        BenchmarkId::from_parameter(num_paths),
        &num_paths,
        |b, &n| bench_lsmc_case(b, n, None),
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
        group.throughput(Throughput::Elements(num_paths as u64));
        group.bench_function(format!("paths_{num_paths}/base_{base_steps}"), |b| {
            bench_lsmc_case(b, num_paths, Some(base_steps));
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
        let calibrate_each = BermudanSwaptionPricer::tree_with_config(config);
        support::bench(
            b,
            || {
                calibrate_each
                    .price_dyn(black_box(&swaption), black_box(&market), as_of)
                    .expect("hw tree price")
                    .value
            },
            check_usd,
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
        let reused = BermudanSwaptionPricer::tree_with_config(config);
        support::bench(
            b,
            || {
                reused
                    .price_dyn(black_box(&swaption), black_box(&market), as_of)
                    .expect("cached hw tree price")
                    .value
            },
            check_usd,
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
                exercises.push(
                    Date::from_calendar_date(2028, Month::January, 2).expect("second exercise"),
                );
            }
            let mut swaption = BermudanSwaption::new(BermudanSwaptionParams {
                id: format!("CCM-LMM-{suffix}").into(),
                option_type: OptionType::Call,
                notional: Money::new(1_000_000.0, Currency::USD).expect("notional"),
                strike: 0.03,
                underlying_start_date: start,
                underlying_maturity: end,
                exercise_schedule: BermudanSchedule::new(exercises),
                discount_curve_id: "D".into(),
                forward_curve_id: "D".into(),
                vol_surface_id: "UNUSED".into(),
            })
            .expect("supported physical co-terminal contract");
            swaption.underlying_fixed_leg.frequency = Tenor::semi_annual();
            swaption.underlying_fixed_leg.day_count = DayCount::Act360;
            swaption.underlying_fixed_leg.business_day_convention =
                BusinessDayConvention::Unadjusted;
            swaption.underlying_float_leg.frequency = Tenor::semi_annual();
            swaption.underlying_float_leg.day_count = DayCount::Act360;
            swaption.underlying_float_leg.business_day_convention =
                BusinessDayConvention::Unadjusted;
            swaption
                .instrument_pricing_overrides
                .model_config
                .lmm_base_vol = Some(0.15);
            let curve = DiscountCurve::builder("D")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([0.0_f64, 1.0, 3.0, 7.0, 12.0].map(|t| {
                    (
                        t,
                        finstack_quant_core::math::Compounding::Continuous
                            .df_from_rate(0.03, t)
                            .expect("continuous zero rate"),
                    )
                }))
                .interp(InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("single-curve LMM market");
            let market = MarketContext::new()
                .insert(curve)
                .expect("insert market curve");
            let config = Hw1fMcConfig {
                num_paths: 2_048,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            };
            let pricer = BermudanSwaptionLmmPricer::with_config(config);
            support::bench(
                b,
                || {
                    pricer
                        .price_dyn(black_box(&swaption), black_box(&market), black_box(as_of))
                        .expect("complete public LMM consumer price")
                },
                |result| check_usd(&result.value),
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
