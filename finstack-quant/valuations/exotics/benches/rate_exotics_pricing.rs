//! Hull-White 1F and range-accrual exotic pricing benchmarks.
//!
//! - [`RangeAccrual`]: analytic pricing, and quanto pricing by the analytic and GBM models
//! - [`CallableRangeAccrual`]: HW1F LSMC with Bermudan call dates
//! - [`Snowball`]: path-dependent HW1F Monte Carlo
//! - [`Tarn`]: target-redemption HW1F Monte Carlo
//!
//! Monte Carlo cases use 2,500 paths to keep the run short. The production default for
//! rate exotics is 20,000.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteKey, CapFloorHullWhiteModel, CapFloorHullWhiteVolatility, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, QuantoSpec};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
use finstack_quant_valuations_exotics::EXOTICS;
use finstack_quant_valuations_exotics::exotics::callable_range_accrual::CallableRangeAccrual;
use finstack_quant_valuations_exotics::exotics::range_accrual::RangeAccrual;
use finstack_quant_valuations_exotics::exotics::snowball::Snowball;
use finstack_quant_valuations_exotics::exotics::tarn::Tarn;
use std::hint::black_box;
use time::macros::date;

#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "../../benches/support/mod.rs"]
mod support;

const MC_PATHS: u64 = 2_500;

const EQUITY_AS_OF: Date = date!(2024 - 01 - 01);
const RATES_AS_OF: Date = date!(2026 - 01 - 01);

/// Discount curve, the two forward curves derived from it, and Hull-White parameters.
fn hw1f_market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let fwd_6m =
        ForwardCurve::from_discount_curve("USD-SOFR-6M", &discount, Some(Tenor::semi_annual()));
    let fwd_3m =
        ForwardCurve::from_discount_curve("USD-SOFR-3M", &discount, Some(Tenor::quarterly()));
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(fwd_6m)
        .expect("insert market curve")
        .insert(fwd_3m)
        .expect("insert market curve")
        .insert_price(
            "SOFR-RATE",
            MarketScalar::unitless(0.03).expect("valid scalar"),
        );
    for (forward, index) in [
        ("USD-SOFR-6M", "USD-SOFR-6M"),
        ("USD-SOFR-3M", "USD-SOFR-3M"),
        ("USD-OIS", "SOFR"),
    ] {
        market
            .insert_cap_floor_hw1f_mut(CapFloorHullWhiteModel {
                key: CapFloorHullWhiteKey {
                    discount_curve_id: "USD-OIS".into(),
                    forward_curve_id: forward.into(),
                    index_id: index.into(),
                },
                base_date: as_of,
                kappa: 0.03,
                volatility: CapFloorHullWhiteVolatility::Scalar(0.01),
            })
            .expect("benchmark model");
    }
    market
}

/// Equity-linked range-accrual market matching the instrument example IDs.
fn equity_range_market(as_of: Date) -> MarketContext {
    let surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0, 140.0])
        .row(&[0.20; 4])
        .row(&[0.20; 4])
        .row(&[0.20; 4])
        .row(&[0.20; 4])
        .build()
        .expect("equity volatility surface");
    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            as_of,
            InterpStyle::MonotoneConvex,
        ))
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

fn mc_overrides() -> InstrumentPricingOverrides {
    InstrumentPricingOverrides::default().with_mc_paths(MC_PATHS as usize)
}

fn bench_range_accrual_analytic(c: &mut Criterion) {
    let mut group = c.benchmark_group("range_accrual_analytic");
    group.bench_function("12_monthly_obs", |b| {
        let market = equity_range_market(EQUITY_AS_OF);
        let inst = RangeAccrual::example().expect("range accrual");
        support::bench(
            b,
            || {
                black_box(&inst)
                    .value(black_box(&market), black_box(EQUITY_AS_OF))
                    .expect("analytic range accrual PV")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

fn quanto_range_fixture(as_of: Date) -> (RangeAccrual, MarketContext) {
    let market = equity_range_market(as_of)
        .insert(discount::discount_curve(
            "EUR-OIS",
            as_of,
            InterpStyle::MonotoneConvex,
        ))
        .expect("insert market curve")
        .insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::EUR))),
        )
        .insert_price("EURUSD", MarketScalar::unitless(1.1).expect("valid scalar"))
        .insert_surface(
            VolSurface::builder("FX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[1.0])
                .secondary_values(&[1.1])
                .row(&[0.1])
                .build()
                .expect("FX volatility surface"),
        );
    let mut inst = RangeAccrual::example().expect("range accrual");
    inst.terms.quanto = Some(QuantoSpec {
        asset_currency: Currency::EUR,
        asset_discount_curve_id: "EUR-OIS".into(),
        correlation: 0.5,
        fx_vol_surface_id: "FX-VOL".into(),
        fx_spot_id: "EURUSD".into(),
    });
    inst.instrument_pricing_overrides = mc_overrides();
    (inst, market)
}

fn bench_quanto_range_accrual(c: &mut Criterion) {
    let mut group = c.benchmark_group("quanto_range_accrual");
    group.bench_function("analytic_12_observations", |b| {
        let (inst, market) = quanto_range_fixture(EQUITY_AS_OF);
        support::bench(
            b,
            || {
                inst.value(black_box(&market), black_box(EQUITY_AS_OF))
                    .expect("analytic quanto range accrual PV")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.bench_function("gbm_2500_paths_12_observations", |b| {
        let (inst, market) = quanto_range_fixture(EQUITY_AS_OF);
        let registry = EXOTICS.pricers();
        let key = PricerKey::new(InstrumentType::RangeAccrual, ModelKey::MonteCarloGBM);
        let pricer = registry.get_pricer(key).expect("GBM range accrual pricer");
        support::bench(
            b,
            || {
                pricer
                    .price_dyn(
                        black_box(&inst),
                        black_box(&market),
                        black_box(EQUITY_AS_OF),
                    )
                    .expect("GBM quanto range accrual PV")
            },
            |result| assert!(result.value.amount().is_finite()),
        );
    });
    group.finish();
}

/// Time one Hull-White note at `MC_PATHS` paths.
fn bench_hw1f_note<I: Instrument>(c: &mut Criterion, group_name: &str, note: impl Fn() -> I) {
    let mut group = c.benchmark_group(group_name);
    group.throughput(Throughput::Elements(MC_PATHS));
    group.bench_function(BenchmarkId::from_parameter(MC_PATHS), |b| {
        let market = hw1f_market(RATES_AS_OF);
        let inst = note();
        assert_eq!(inst.default_model(), ModelKey::MonteCarloHullWhite1F);
        support::bench(
            b,
            || {
                black_box(&inst)
                    .price_with_metrics(
                        black_box(&market),
                        black_box(RATES_AS_OF),
                        black_box(&[]),
                        PricingOptions::default(),
                    )
                    .expect("HW1F Monte Carlo PV")
            },
            |result| assert!(result.value.amount().is_finite()),
        );
    });
    group.finish();
}

fn bench_callable_range_accrual_lsmc(c: &mut Criterion) {
    bench_hw1f_note(c, "callable_range_accrual_lsmc", || {
        let mut inst = CallableRangeAccrual::example().expect("callable range accrual");
        inst.instrument_pricing_overrides = mc_overrides();
        inst
    });
}

fn bench_snowball_mc(c: &mut Criterion) {
    bench_hw1f_note(c, "snowball_hw1f_mc", || {
        let mut inst = Snowball::example().expect("snowball");
        inst.instrument_pricing_overrides = mc_overrides();
        inst
    });
}

fn bench_tarn_mc(c: &mut Criterion) {
    bench_hw1f_note(c, "tarn_hw1f_mc", || {
        let mut inst = Tarn::example().expect("TARN");
        inst.instrument_pricing_overrides = mc_overrides();
        inst
    });
}

criterion_group!(
    benches,
    bench_range_accrual_analytic,
    bench_quanto_range_accrual,
    bench_callable_range_accrual_lsmc,
    bench_snowball_mc,
    bench_tarn_mc,
);
criterion_main!(benches);
