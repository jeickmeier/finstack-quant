//! Equity non-option instrument pricing benchmarks.
//!
//! Covers:
//! - [`Equity`]: spot equity PV.
//! - [`EquityTotalReturnSwap`]: floating financing vs equity total return.
//! - [`EquityFuture`]: cost-of-carry future pricing.
//! - [`VarianceSwap`]: fair-strike via Carr-Madan replication.
//! - [`VolatilityIndexFuture`]: VIX-style forward contract.
//! - [`EquityFutureOption`]: options on listed equity/volatility-index futures.

#![allow(clippy::unwrap_used)]

#[path = "../../benches/support/mod.rs"]
mod support;
#[path = "../../benches/support/variance.rs"]
mod variance;
use finstack_quant_valuations_core::metrics::MetricId;
use serde_json::json;
use variance::Case;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_models::volatility::variance_replication::carr_madan_option_evaluations;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::Position;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PreparedVarianceSchedule, VariancePayment, VariancePhase, VariancePublication,
};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{FinancingLegSpec, TrsScheduleSpec};
use finstack_quant_valuations_core::instruments::{
    FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FutureOptionTerms,
    ListedFutureTerms,
};
use finstack_quant_valuations_equity::EquityUnderlyingParams;
use finstack_quant_valuations_equity::equity_future::EquityFuture;
use finstack_quant_valuations_equity::equity_future_option::EquityFutureOption;
use finstack_quant_valuations_equity::equity_trs::EquityTotalReturnSwap;
use finstack_quant_valuations_equity::spot::Equity;
use finstack_quant_valuations_equity::variance_swap::VarianceSwap;
use finstack_quant_valuations_equity::vol_index_future::VolatilityIndexFuture;
use rust_decimal::Decimal;
use std::hint::black_box;
use time::Month;
use time::macros::date;

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

/// Shared market context for all equity benchmarks.
///
/// Provides USD-OIS / SOFR-3M curves, SPX spot and vol grid, VIX forward curve,
/// and VIX vol-of-vol surface for volatility index benchmarks.
fn create_equity_market() -> MarketContext {
    create_equity_market_at(base_date())
}

fn create_equity_market_at(base: Date) -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (0.25, 0.995),
            (0.5, 0.990),
            (1.0, 0.980),
            (2.0, 0.960),
            (3.0, 0.940),
            (5.0, 0.900),
            (7.0, 0.860),
            (10.0, 0.800),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997471950911942),
            (0.25, 0.994888110405994),
            (0.375, 0.992248945555301),
            (0.5, 0.989554932567899),
            (0.625, 0.98682197561651),
            (0.75, 0.984065814019865),
            (0.875, 0.981286684604636),
            (1.0, 0.978484825682528),
            (1.125, 0.975668099393593),
            (1.25, 0.972844280694656),
            (1.375, 0.970013478228807),
            (1.5, 0.967175800650738),
            (1.625, 0.964331356619928),
            (1.75, 0.961480254793845),
            (1.875, 0.958622603821178),
            (2.0, 0.955758512335073),
            (2.1875, 0.951461686598083),
            (2.375, 0.947173078450782),
            (2.5625, 0.942892751140432),
            (2.75, 0.938620767338384),
            (2.9375, 0.934357189139748),
            (3.125, 0.9301020780631),
            (3.3125, 0.925855495050225),
            (3.5, 0.921617500465892),
            (3.6875, 0.917388154097666),
            (3.875, 0.913167515155755),
            (4.0625, 0.908955642272887),
            (4.25, 0.904752593504231),
            (4.4375, 0.900558426327339),
            (4.625, 0.896373197642133),
            (4.8125, 0.892196963770921),
            (5.0, 0.888029780458446),
            (5.125, 0.885255560927911),
            (5.25, 0.882483113678219),
            (5.375, 0.879712476410418),
            (5.5, 0.876943686664984),
            (5.625, 0.87417678182115),
            (5.75, 0.871411799096252),
            (5.875, 0.868648775545072),
            (6.0, 0.865887748059205),
            (6.125, 0.863128753366417),
            (6.25, 0.860371828030025),
            (6.375, 0.857617008448277),
            (6.5, 0.854864330853747),
            (6.625, 0.852113831312733),
            (6.75, 0.849365545724664),
            (6.875, 0.84661950982152),
            (7.0, 0.843875759167255),
            (7.1875, 0.839766955659775),
            (7.375, 0.835668364736334),
            (7.5625, 0.831580032378845),
            (7.75, 0.827502003984762),
            (7.9375, 0.823434324367821),
            (8.125, 0.819377037758803),
            (8.3125, 0.815330187806336),
            (8.5, 0.811293817577717),
            (8.6875, 0.807267969559776),
            (8.875, 0.803252685659755),
            (9.0625, 0.799248007206233),
            (9.25, 0.795253974950065),
            (9.4375, 0.79127062906536),
            (9.625, 0.787298009150485),
            (9.8125, 0.783336154229096),
            (10.0, 0.779385102751198),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let vol_surface = VolSurface::from_grid(
        "SPX",
        &[1.0 / 365.0, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0],
        &[4500.0, 4800.0, 5000.0, 5200.0, 5500.0],
        &[0.28; 35],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap();

    // VIX forward curve: spot at 18.5, mean-reverting to ~22 at 1Y
    let vix_curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(base)
        .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.0), (1.0, 22.0)])
        .interp(InterpStyle::Linear)
        .build()
        .unwrap();

    // Flat VIX vol-of-vol surface (for vol index option pricing)
    let vix_volvol = VolSurface::from_grid(
        "VIX-VOLVOL",
        &[0.25, 0.5, 1.0],
        &[15.0, 18.0, 21.0, 24.0, 27.0],
        &[0.80; 15],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap();

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert(vix_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_surface(vix_volvol)
        .insert_price(
            "SPX",
            MarketScalar::price(Money::new(5000.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(5000.0).expect("valid scalar"),
        )
        // TRS tests use `SPX-DIV-YIELD`; variance forward variance uses `SPX-DIVYIELD`.
        .insert_price(
            "SPX-DIV-YIELD",
            MarketScalar::unitless(0.015).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIVYIELD",
            MarketScalar::unitless(0.015).expect("valid scalar"),
        )
}

fn sample_equity() -> Equity {
    Equity::new("SPX-EQ", "SPX", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(100.0)
        .with_spot_id("SPX")
        .with_div_yield_id("SPX-DIVYIELD")
}

fn equity_trs(tenor_years: i32) -> EquityTotalReturnSwap {
    let base = base_date();
    let start = base + time::Duration::days(2);
    let end = start + time::Duration::days(365 * tenor_years as i64);

    let notional = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let underlying = EquityUnderlyingParams::new("SPX-TRS", "SPX-SPOT", notional.currency())
        .with_div_yield_id(PriceId::new("SPX-DIV-YIELD"));

    let financing = FinancingLegSpec::new(
        "USD-OIS",
        "USD-SOFR-3M",
        "USD-SOFR-3M",
        2,
        Decimal::try_from(25.0).expect("spread bp"),
        DayCount::Act360,
        finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
    );

    let schedule = TrsScheduleSpec::from_params(
        start,
        end,
        ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("valid schedule conventions"),
    );

    EquityTotalReturnSwap::builder()
        .id(format!("EQ-TRS-{tenor_years}Y").into())
        .notional(notional)
        .underlying(underlying)
        .financing_leg(financing)
        .schedule(schedule)
        .side(PayReceive::Receive)
        .dividend_settlement(
            finstack_quant_valuations_equity::equity_trs::TrsDividendSettlement::OnDividendDate,
        )
        .build()
        .unwrap()
}

fn equity_future(settlement: Date, last_trade: Date, label: &str) -> EquityFuture {
    EquityFuture::builder()
        .id(InstrumentId::new(label))
        .underlying_ticker("SPX".to_string())
        .underlying_currency(Currency::USD)
        .terms(
            ListedFutureTerms::new(
                10.0,
                50.0,
                Currency::USD,
                4500.0,
                last_trade,
                settlement,
                Position::Long,
            )
            .unwrap(),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPX-SPOT".into())
        .div_yield_id_opt(Some("SPX-DIVYIELD".into()))
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn variance_swap(start: Date, maturity: Date, as_of: Date) -> VarianceSwap {
    VarianceSwap::builder()
        .id(InstrumentId::new("VAR-SPX"))
        .underlying_ticker("SPX".to_string())
        .spot_id("SPX".into())
        .vol_surface_id("SPX".into())
        .div_yield_id_opt(Some("SPX-DIVYIELD".into()))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .strike_variance(0.04)
        .start_date(start)
        .maturity(maturity)
        .settlement_date(maturity)
        .payment(VariancePayment::Unpaid)
        .publication(VariancePublication::released(as_of))
        .observation_frequency(Tenor::daily())
        .observation_calendar_id("USNY".into())
        .realized_var_method(RealizedVarMethod::CloseToClose)
        .trading_days_per_year(252.0)
        .side(PayReceive::Pay)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Act365F)
        .attributes(Attributes::new())
        .build()
        .unwrap()
}

fn bench_equity_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_pv");
    group.bench_function("spx_spot", |b| {
        let market = create_equity_market();
        let as_of = base_date();
        let equity = sample_equity();
        support::bench(
            b,
            || {
                equity
                    .value(black_box(&market), black_box(as_of))
                    .expect("spot equity PV")
            },
            |pv| {
                assert!(pv.amount().is_finite());
                assert_eq!(pv.currency(), Currency::USD);
                assert_eq!(pv.amount(), 500_000.0);
            },
        );
    });
    group.finish();
}

fn bench_equity_trs_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_trs_pv");
    {
        let years = 3;
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{years}Y")),
            &years,
            |b, _| {
                // The January 3 financing period resets two US business days
                // earlier, across New Year's Day. The December 31 Term SOFR
                // fixing is a synthetic 2% annual rate, before the 25 bp spread.
                let fixing = ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    vec![(date!(2024 - 12 - 31), 0.02)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("published three-month Term SOFR");
                let market = create_equity_market().insert_series(fixing);
                let as_of = base_date();
                let trs = equity_trs(years);
                assert!(as_of < trs.schedule.start);
                assert_eq!(
                    (trs.schedule.end - trs.schedule.start).whole_days(),
                    365 * i64::from(years)
                );
                support::bench(
                    b,
                    || {
                        trs.value(black_box(&market), black_box(as_of))
                            .expect("equity total-return-swap PV")
                    },
                    |pv| {
                        assert!(pv.amount().is_finite());
                        assert_eq!(pv.currency(), Currency::USD);
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_equity_future_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_future_pv");
    group.bench_function("near_expiry", |b| {
        let market = create_equity_market();
        let as_of = base_date();
        let near_settlement = Date::from_calendar_date(2025, Month::June, 20).unwrap();
        let near_last = Date::from_calendar_date(2025, Month::June, 19).unwrap();
        let near = equity_future(near_settlement, near_last, "ES-NEAR");
        assert!(as_of < near_last);
        support::bench(
            b,
            || {
                near.value(black_box(&market), black_box(as_of))
                    .expect("cost-of-carry equity future PV")
            },
            |pv| {
                assert!(pv.amount().is_finite());
                assert_eq!(pv.currency(), Currency::USD);
            },
        );
    });
    group.finish();
}

fn variance_strip_market(last_strike: i32) -> MarketContext {
    let strikes: Vec<_> = (1066..=last_strike).map(f64::from).collect();
    let row = vec![0.28; strikes.len()];
    let surface = VolSurface::builder("SPX")
        .expiries(&[1.0 / 365.0, 0.25, 0.5])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&row)
        .row(&row)
        .row(&row)
        .build()
        .expect("dense strike grid");
    create_equity_market().insert_surface(surface)
}

fn variance_history(swap: &VarianceSwap) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        "SPX",
        vec![
            (date!(2025 - 01 - 02), 4900.0),
            (date!(2025 - 01 - 03), 4950.0),
            (date!(2025 - 01 - 06), 5000.0),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("published series")
    .with_authority(swap.publication.authority())
    .expect("authority")
}

// Static USD references computed separately by normal-CDF (erfc) evaluation
// of Black OTM prices on the forward-split strip refined around the forward,
// with both flat wings from truncated lognormal moments. ACT/365F log-linear
// discount, 1.5% yield, USNY business days, 252 observations/year. Precision
// is USD 0.00001.
fn bench_variance_swap_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("variance_swap_pv");
    let jan2 = date!(2025 - 01 - 02);
    let jan3 = date!(2025 - 01 - 03);
    let jan6 = date!(2025 - 01 - 06);
    let jul1 = date!(2025 - 07 - 01);
    let dates: Vec<_> = include_str!("../../benches/support/usny-2025-h1.txt")
        .split_whitespace()
        .collect();
    // 2 × 135 = 270, 125 × 135 = 16,875, 125 × 8,000 = 1,000,000 options.
    // Both positive-time boundaries of the forward start are replicated.
    for (id, start, end, expected, expiries, per_expiry, calls) in [
        (
            "short_forward",
            jan2,
            jan3,
            -14_268.024_360_204_4,
            &dates[..2],
            135,
            270,
        ),
        (
            "long_forward",
            jul1,
            date!(2025 - 07 - 02),
            -13_992.090_940_745_753,
            &["2025-07-01", "2025-07-02"][..],
            135,
            270,
        ),
        (
            "6M",
            jan2,
            jul1,
            -38_256.107_817_724_49,
            &dates[..],
            135,
            16_875,
        ),
        (
            "cap_1000000",
            jan2,
            jul1,
            -38_196.904_473_951_85,
            &dates[..],
            8000,
            1_000_000,
        ),
        (
            "near_cap_999875",
            jan2,
            jul1,
            -38_196.904_473_939_714,
            &dates[..],
            7999,
            999_875,
        ),
    ] {
        let as_of = base_date();
        let swap = variance_swap(start, end, as_of);
        let endpoints = expiries.len();
        let case = Case::new(expiries, &[]);
        let prepare = || {
            PreparedVarianceSchedule::prepare(
                swap.observation_dates().expect("schedule"),
                as_of,
                swap.realized_var_method,
                &swap.publication,
            )
            .expect("prepared schedule")
        };
        group.bench_function(format!("prepare/{id}"), |b| {
            case.run(
                b,
                &format!("variance_swap_pv/prepare/{id}"),
                prepare,
                |schedule| {
                    assert!(schedule.completed_dates().is_empty());
                    assert_eq!(
                        schedule.replication_endpoints().expect("expiry count"),
                        endpoints
                    );
                    case.schedule(schedule)
                },
            );
        });
        group.bench_function(id, |b| {
            let market = match id {
                "cap_1000000" => variance_strip_market(8935),
                "near_cap_999875" => variance_strip_market(8934),
                _ => create_equity_market(),
            };
            assert!(
                swap.instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility
                    .is_none()
            );
            assert!(as_of < swap.start_date);
            let schedule = prepare();
            assert_eq!(
                schedule.replication_endpoints().expect("expiry count"),
                endpoints
            );
            let surface = market
                .get_surface(swap.vol_surface_id.as_str())
                .expect("surface");
            assert_eq!(
                carr_madan_option_evaluations(surface.secondary_values().len())
                    .expect("strip work"),
                per_expiry
            );
            case.schedule(&schedule);
            case.strips(expiries, calls, per_expiry).run(
                b,
                &format!("variance_swap_pv/{id}"),
                || {
                    swap.value(black_box(&market), black_box(as_of))
                        .expect("Carr-Madan equity variance-swap PV")
                },
                |pv| variance::usd(pv, expected, 1e-5),
            );
        });
    }
    // Flat 28% lognormal second moments on each dated interval with
    // deterministic carry and log-linear discounting, no option strips.
    group.bench_function("flat_6M", |b| {
        let mut swap = variance_swap(jan2, jul1, base_date());
        swap.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.28);
        let market = create_equity_market();
        Case::new(&dates, &[]).run(
            b,
            "variance_swap_pv/flat_6M",
            || {
                swap.value(black_box(&market), base_date())
                    .expect("flat PV")
            },
            |pv| variance::usd(pv, -38_196.903_787_265_35, 1e-8),
        );
    });
    group.bench_function("reject_one_sided", |b| {
        let swap = variance_swap(jan2, jan3, base_date());
        let market = variance_strip_market(1100);
        Case::new(&dates[..2], &[]).rejected_strip(&dates[..1]).run(
            b,
            "variance_swap_pv/reject_one_sided",
            || {
                swap.value(black_box(&market), base_date())
                    .expect_err("one-sided strike grid")
            },
            |err| {
                assert!(err.to_string().contains("Carr-Madan"));
                json!(err.to_string())
            },
        );
    });
    // 101 expiries × 9,901 calls is exactly one over the global limit.
    for (id, end, strike, expiries, steps) in [
        ("reject_1000125", jul1, 8936, 125, 8001),
        ("reject_1000001", date!(2025 - 05 - 27), 10836, 101, 9901),
    ] {
        group.bench_function(id, |b| {
            let market = variance_strip_market(strike);
            let swap = variance_swap(jan2, end, base_date());
            assert_eq!(swap.observation_dates().unwrap().len(), expiries);
            Case::new(&dates[..expiries], &[]).run(
                b,
                &format!("variance_swap_pv/{id}"),
                || {
                    swap.value(black_box(&market), base_date())
                        .expect_err("work exceeds cap")
                },
                |err| {
                    assert!(err.to_string().contains(&format!(
                        "({expiries} expiries x {steps} steps) exceeds cap 1000000"
                    )));
                    json!(err.to_string())
                },
            );
        });
    }
    let dates = &dates[..3];
    let partial = Case::new(dates, &dates[..2]).history("SPX", &dates[..2]);
    for (id, phase, qualified, expected) in [
        ("before", VariancePhase::BeforeClose, &dates[..1], 0.),
        ("released", VariancePhase::Released, &dates[..2], 0.5),
    ] {
        group.bench_function(format!("status/{id}"), |b| {
            let mut swap = variance_swap(jan2, jan6, jan3);
            swap.publication.phase = phase;
            let market = MarketContext::new().insert_series(variance_history(&swap));
            Case::new(dates, qualified).history("SPX", qualified).run(
                b,
                &format!("variance_swap_pv/status/{id}"),
                || {
                    swap.realized_fraction_by_observations(black_box(&market), jan3)
                        .expect("fraction")
                },
                |fraction| {
                    assert_eq!(*fraction, expected);
                    json!(fraction)
                },
            );
        });
    }
    group.bench_function("status/missing", |b| {
        let swap = variance_swap(jan2, jan6, jan3);
        let series = ScalarTimeSeries::new(
            "SPX",
            vec![(date!(2025 - 01 - 02), 4900.)],
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .unwrap()
        .with_authority(swap.publication.authority())
        .unwrap();
        let market = MarketContext::new().insert_series(series);
        partial.run(
            b,
            "variance_swap_pv/status/missing",
            || {
                swap.realized_fraction_by_observations(black_box(&market), jan3)
                    .expect_err("eligible close absent")
            },
            |err| {
                assert!(
                    err.to_string()
                        .contains("missing exact variance fixing 'SPX' on 2025-01-03")
                );
                json!(err.to_string())
            },
        );
    });
    group.bench_function("seasoned_two_lookups_135_options", |b| {
        let swap = variance_swap(jan2, jan6, jan3);
        let market = create_equity_market_at(jan3).insert_series(variance_history(&swap));
        assert_eq!(
            swap.get_historical_prices(&market, jan3)
                .expect("official history"),
            [4900.0, 4950.0]
        );
        partial.strips(&dates[2..], 135, 135).run(
            b,
            "variance_swap_pv/seasoned_two_lookups_135_options",
            || swap.value(black_box(&market), jan3).expect("seasoned PV"),
            |pv| variance::usd(pv, -66_400.509_049_608_94, 1e-5),
        );
    });
    let fixed = Case::new(dates, dates).history("SPX", dates);
    for (id, payment, expected, cash, case) in [
        (
            "fixed_three_lookups",
            VariancePayment::Unpaid,
            14_285.932_963_940_55,
            Some(14_285.932_963_940_55),
            fixed,
        ),
        (
            "discharged_no_lookups",
            VariancePayment::Discharged { date: jan6 },
            0.0,
            None,
            Case::new(dates, dates),
        ),
    ] {
        let mut swap = variance_swap(jan2, jan6, jan6);
        swap.payment = payment;
        let mut market = MarketContext::new();
        if payment == VariancePayment::Unpaid {
            market = market.insert_series(variance_history(&swap));
        }
        group.bench_function(id, |b| {
            case.run(
                b,
                &format!("variance_swap_pv/{id}"),
                || swap.value(black_box(&market), jan6).expect("fixed PV"),
                |pv| variance::usd(pv, expected, 1e-8),
            );
        });
        group.bench_function(format!("export/{id}"), |b| {
            case.run(
                b,
                &format!("variance_swap_pv/export/{id}"),
                || {
                    swap.cashflow_schedule(black_box(&market), jan6)
                        .expect("settlement schedule")
                },
                |schedule| variance::settlement(schedule, "VAR-SPX", &swap.publication, jan6, cash),
            );
        });
    }
    // USD 14,285.93296394055 due one ACT/365F year later, DF 0.98.
    // Central +/-1bp zero-rate shocks give signed USD -1.4000214328.
    group.bench_function("fixed_dv01", |b| {
        let mut swap = variance_swap(jan2, jan6, jan6);
        swap.settlement_date = date!(2026 - 01 - 06);
        let market = create_equity_market_at(jan6).insert_series(variance_history(&swap));
        fixed.central_dv01().run(
            b,
            "variance_swap_pv/fixed_dv01",
            || {
                swap.price_with_metrics(
                    black_box(&market),
                    jan6,
                    &[MetricId::Dv01],
                    Default::default(),
                )
                .expect("signed DV01")
            },
            |result| {
                let dv01 = result.get_measures()[MetricId::Dv01.as_str()];
                assert!((dv01 + 1.400_021_432_799_542_6).abs() < 1e-9, "{dv01}");
                json!({"pv":variance::usd(&result.value,14_000.214_304_661_735,1e-8),"dv01":dv01})
            },
        );
    });
    group.finish();
}

// Volatility index benchmarks

/// Benchmark three-month VIX future pricing.
///
/// Measures the vol index forward curve interpolation and discount factor
/// lookup required to mark a VIX futures position to market.
fn bench_vol_index_future_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("vol_index_future/tenor");
    {
        let (label, months) = ("3M", 3_i64);
        group.bench_with_input(BenchmarkId::from_parameter(label), &label, |b, _| {
            let market = create_equity_market();
            let as_of = base_date();
            let expiry = as_of + time::Duration::days(months * 30);
            let fut = VolatilityIndexFuture::builder()
                .id(InstrumentId::new(format!("VIX-FUT-{label}")))
                .terms(
                    ListedFutureTerms::new(
                        5.405_405_405_405_405, // USD 100,000 at 18.5 points with a 1,000 multiplier
                        1_000.0,
                        Currency::USD,
                        18.5,
                        expiry,
                        expiry,
                        Position::Long,
                    )
                    .unwrap(),
                )
                .vol_index_curve_id(CurveId::new("VIX"))
                .attributes(Attributes::new())
                .build()
                .unwrap();

            assert!(as_of < expiry);
            support::bench(
                b,
                || {
                    fut.value(black_box(&market), black_box(as_of))
                        .expect("volatility-index future PV")
                },
                |pv| {
                    assert!(pv.amount().is_finite());
                    assert_eq!(pv.currency(), Currency::USD);
                },
            );
        });
    }
    group.finish();
}

/// Benchmark a listed volatility-future call via Black-76.
///
/// Measures Black-76 evaluation with an explicit flat vol-of-vol quote and
/// discount factor interpolation for an option on a volatility index.
fn bench_equity_future_option_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("equity_future_option/type");
    {
        let (label, opt_type) = ("call", OptionType::Call);
        group.bench_with_input(BenchmarkId::from_parameter(label), &label, |b, _| {
            let market = create_equity_market();
            let as_of = base_date();
            let expiry = as_of + time::Duration::days(90);
            let terms = FutureOptionTerms::builder()
                .underlying("VIX-FUT".to_string())
                .futures_price(20.0)
                .strike(20.0)
                .contracts(100.0)
                .multiplier(100.0)
                .currency(Currency::USD)
                .option_type(opt_type)
                .position(Position::Long)
                .exercise_style(ExerciseStyle::European)
                .expiry(expiry)
                .settlement(FutureOptionSettlement::Cash {
                    payment_date: expiry,
                })
                .model(FutureOptionModel::Black76)
                .premium_style(FutureOptionPremiumStyle::PremiumPaid)
                .day_count(DayCount::Act365F)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .build()
                .unwrap();
            let opt = EquityFutureOption::builder()
                .id(InstrumentId::new(format!("VIX-OPT-{label}")))
                .terms(terms)
                .instrument_pricing_overrides(
                    InstrumentPricingOverrides::default().with_implied_volatility(0.80),
                )
                .attributes(Attributes::new())
                .build()
                .unwrap();

            assert_eq!(opt.terms.exercise_style, ExerciseStyle::European);
            assert_eq!(opt.terms.model, FutureOptionModel::Black76);
            assert_eq!(
                opt.instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility,
                Some(0.80)
            );
            assert!(as_of < opt.terms.expiry);
            support::bench(
                b,
                || {
                    opt.value(black_box(&market), black_box(as_of))
                        .expect("Black-76 equity future-option PV")
                },
                |pv| {
                    assert!(pv.amount().is_finite());
                    assert_eq!(pv.currency(), Currency::USD);
                },
            );
        });
    }
    group.finish();
}

criterion_group!(
    equity_pricing,
    bench_equity_pv,
    bench_equity_trs_pv,
    bench_equity_future_pv,
    bench_variance_swap_pv,
    bench_vol_index_future_pv,
    bench_equity_future_option_pv,
);
criterion_main!(equity_pricing);
