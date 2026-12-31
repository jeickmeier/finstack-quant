//! CMS option and CMS swap pricing benchmarks.
//!
//! Default CMS cap and swap cases use Black76 with the Hagan convexity
//! adjustment. The explicitly named replication cap uses Gauss-Legendre
//! quadrature over the swaption volatility smile at each fixing date.
//!
//! Scenarios:
//! - CMS cap/floor: representative 20 quarterly fixings
//! - CMS cap: representative 10Y CMS tenor
//! - CmsSwap: representative 20 quarterly fixings

#![allow(clippy::unwrap_used)]

#[path = "../../benches/support/mod.rs"]
mod support;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_rates::cms_option::CmsOption;
use finstack_quant_valuations_rates::cms_option::replication_pricer::CmsReplicationPricer;
use finstack_quant_valuations_rates::cms_swap::{CmsSwap, FundingLegSpec};
use rust_decimal::Decimal;
use std::hint::black_box;
use time::Month;

// Market context

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn create_market(as_of: Date) -> MarketContext {
    let knots: Vec<(f64, f64)> = vec![
        (0.0, 1.0),
        (1.0, 0.970_445_533_548_508_2),
        (5.0, 0.860_707_976_425_057_8),
        (10.0, 0.740_818_220_681_717_9),
        (20.0, 0.548_811_636_094_026_4),
        (30.0, 0.406_569_659_740_599_1),
    ];

    let disc = DiscountCurve::builder(CurveId::new("USD-OIS"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::flat(
        CurveId::new("USD-LIBOR-3M"),
        as_of,
        0.035,
        DayCount::Act365F,
    )
    .unwrap();

    // Cover the first near-dated CMS fixing as well as the later quarterly
    // fixings without relying on expiry extrapolation.
    let strikes = vec![0.01, 0.02, 0.03, 0.04, 0.05, 0.06, 0.07];
    let first_expiry = DayCount::Act365F
        .year_fraction(
            as_of,
            as_of + time::Duration::days(1),
            DayCountContext::default(),
        )
        .expect("CMS surface expiry year fraction");
    let expiries = vec![first_expiry, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0];
    let flat_row = vec![0.20_f64; strikes.len()];

    let mut vol_builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        vol_builder = vol_builder.row(&flat_row);
    }
    let vol_surface = vol_builder.build().unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_surface(vol_surface)
}

// CMS Option builder — n quarterly fixing periods

fn make_cms_option(as_of: Date, n_periods: usize, cms_tenor: Tenor) -> CmsOption {
    let mut fixing_dates = Vec::with_capacity(n_periods);
    let mut payment_dates = Vec::with_capacity(n_periods);
    let mut accrual_fractions = Vec::with_capacity(n_periods);

    // Start a week after as-of so the first coupon is a live forward, and pay
    // in arrears so the coupon date is after the 2bd reference-swap start.
    let start = as_of + time::Duration::days(7);
    for i in 0..n_periods {
        let fix_date = start + time::Duration::days(i as i64 * 91);
        let pay_date = start + time::Duration::days((i as i64 + 1) * 91);
        fixing_dates.push(fix_date);
        payment_dates.push(pay_date);
        accrual_fractions.push(0.25_f64);
    }

    CmsOption {
        id: InstrumentId::new("CMS-BENCH"),
        option_type: OptionType::Call,
        notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        strike: Decimal::try_from(0.03).unwrap(),
        fixing_dates,
        payment_dates,
        accrual_fractions,
        cms_tenor,
        // Match the existing legacy 3M forward curve and semiannual 30/360
        // reference-swap conventions explicitly.
        index_id: Some(IndexId::new("USD-LIBOR-3M")),
        cms_fixing_index_id: None,
        swap_fixed_frequency: Some(Tenor::semi_annual()),
        swap_float_frequency: Some(Tenor::quarterly()),
        swap_fixed_day_count: Some(DayCount::Thirty360),
        swap_float_day_count: Some(DayCount::Act360),
        day_count: DayCount::Act360,
        discount_curve_id: CurveId::new("USD-OIS"),
        forward_curve_id: CurveId::new("USD-LIBOR-3M"),
        vol_surface_id: CurveId::new("USD-CMS10Y-VOL"),
        replication_support: None,
        instrument_pricing_overrides: InstrumentPricingOverrides::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

// Benchmark: CMS cap period count scaling (10Y CMS tenor)

fn bench_cms_option_period_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("cms_option_periods");
    let n = 20;
    group.throughput(Throughput::Elements(n as u64));
    group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
        let as_of = base_date();
        let market = create_market(as_of);
        let cap = make_cms_option(
            as_of,
            n,
            Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).unwrap(),
        );
        assert_eq!(cap.default_model(), ModelKey::Black76);
        assert_eq!(cap.fixing_dates.len(), n);
        support::bench(
            b,
            || {
                black_box(&cap)
                    .value(black_box(&market), black_box(as_of))
                    .expect("CMS cap pricing must succeed")
            },
            |value| {
                assert!(value.amount().is_finite());
                assert_eq!(value.currency(), Currency::USD);
            },
        );
    });

    group.finish();
}

// Benchmark: CMS cap tenor scaling (20 quarterly periods)

fn bench_cms_option_cms_tenor(c: &mut Criterion) {
    let mut group = c.benchmark_group("cms_option_cms_tenor");
    let label = "10Y";
    group.bench_with_input(BenchmarkId::from_parameter(label), label, |b, _| {
        let as_of = base_date();
        let market = create_market(as_of);
        let cms_tenor = Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).unwrap();
        let cap = make_cms_option(as_of, 20, cms_tenor);
        assert_eq!(cap.default_model(), ModelKey::Black76);
        assert_eq!(cap.cms_tenor, cms_tenor);
        support::bench(
            b,
            || {
                black_box(&cap)
                    .value(black_box(&market), black_box(as_of))
                    .expect("CMS cap pricing must succeed")
            },
            |value| {
                assert!(value.amount().is_finite());
                assert_eq!(value.currency(), Currency::USD);
            },
        );
    });

    group.finish();
}

// Benchmark: CMS swap period count scaling

fn bench_cms_swap_period_count(c: &mut Criterion) {
    let mut group = c.benchmark_group("cms_swap_periods");
    let n = 20;
    group.throughput(Throughput::Elements(n as u64));
    group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
        let as_of = base_date();
        let market = create_market(as_of);
        let end_days = n as i64 * 91;
        // Spot-start plus a fixing lag would treat the first coupon as seasoned
        // and require a historical CMS series. Start a week after as-of so every
        // coupon is still a live forward.
        let start = as_of + time::Duration::days(7);
        let end = start + time::Duration::days(end_days);

        let swap = CmsSwap::from_schedule(
            finstack_quant_valuations_rates::cms_swap::CmsSwapScheduleParams {
                id: "CMSSWAP-BENCH".into(),
                start_date: start,
                maturity: end,
                cms_frequency: Tenor::quarterly(),
                cms_tenor: Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).unwrap(),
                cms_spread_bp: Decimal::ZERO,
                funding_leg: FundingLegSpec::Fixed {
                    rate: Decimal::new(3, 2),
                    day_count: DayCount::Thirty360,
                },
                notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                day_count: DayCount::Act360,
                index_id: IndexId::new("USD-SOFR-OIS"),
                cms_fixing_index_id: None,
                side: PayReceive::Receive,
                discount_curve_id: "USD-OIS".into(),
                forward_curve_id: "USD-LIBOR-3M".into(),
                vol_surface_id: "USD-CMS10Y-VOL".into(),
            },
        )
        .unwrap();

        assert_eq!(swap.default_model(), ModelKey::Black76);
        support::bench(
            b,
            || {
                black_box(&swap)
                    .value(black_box(&market), black_box(as_of))
                    .expect("CMS swap pricing must succeed")
            },
            |value| {
                assert!(value.amount().is_finite());
                assert_eq!(value.currency(), Currency::USD);
            },
        );
    });

    group.finish();
}

/// Static-replication CMS cap (vol-slice cache lives on this path).
fn bench_cms_option_replication(c: &mut Criterion) {
    let mut group = c.benchmark_group("cms_option_replication");
    let n = 20;
    group.throughput(Throughput::Elements(n as u64));
    group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
        let as_of = base_date();
        let market = create_market(as_of);
        let cap = make_cms_option(
            as_of,
            n,
            Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).unwrap(),
        );
        let pricer = CmsReplicationPricer;
        assert_eq!(pricer.key().model, ModelKey::StaticReplication);
        assert_eq!(cap.fixing_dates.len(), n);
        support::bench(
            b,
            || {
                pricer
                    .price_dyn(black_box(&cap), black_box(&market), black_box(as_of))
                    .expect("CMS replication pricing must succeed")
            },
            |result| {
                assert!(result.value.amount().is_finite());
                assert_eq!(result.value.currency(), Currency::USD);
            },
        );
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_cms_option_period_count,
    bench_cms_option_cms_tenor,
    bench_cms_option_replication,
    bench_cms_swap_period_count,
);
criterion_main!(benches);
