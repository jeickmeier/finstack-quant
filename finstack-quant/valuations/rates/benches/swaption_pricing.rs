//! Swaption pricing benchmarks.
//!
//! Measures performance of swaption operations:
//! - Present value calculation (Black76 model)
//! - SABR-implied volatility pricing
//! - Greeks calculation (delta, vega, gamma)
//! - Forward swap rate and annuity calculation
//!
//! Market Standards Review (Week 5)

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, DayCountContext, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::rates::hull_white::hw1f_scalar_keys;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::sabr::SabrParameters;
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_rates::VolatilityModel;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, BermudanSwaptionParams, CashSettlementMethod, Swaption,
};
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use rust_decimal::Decimal;
use std::hint::black_box;
use time::Month;

#[path = "../../benches/support/mod.rs"]
mod support;

fn create_swaption(expiry_months: i32, swap_tenor_years: i32) -> Swaption {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let expiry = base.add_months(expiry_months).expect("valid expiry tenor");
    let swap_start = expiry;
    let swap_end = swap_start
        .add_months(12 * swap_tenor_years)
        .expect("valid underlying swap tenor");

    let fixed = FixedLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        rate: Decimal::try_from(0.04).expect("valid literal"),
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        start: swap_start,
        end: swap_end,

        payment_lag_days: 0,
        end_of_month: false,
    };
    let float = FloatLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        spread_bp: Decimal::ZERO,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        start: swap_start,
        end: swap_end,
        compounding: FloatingLegCompounding::Simple,
        payment_lag_days: 0,
        end_of_month: false,
    };
    Swaption::builder()
        .id(InstrumentId::new(format!(
            "SWAPTION-{}Mx{}Y",
            expiry_months, swap_tenor_years
        )))
        .option_type(OptionType::Call)
        .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .expiry(expiry)
        .settlement(SettlementType::Physical)
        .cash_settlement_method(CashSettlementMethod::default())
        .vol_model(VolatilityModel::Black)
        .vol_surface_id(CurveId::new("SWAPTION-VOL"))
        .underlying_fixed_leg(fixed)
        .underlying_float_leg(float)
        .build()
        .expect("valid benchmark swaption")
}

fn create_swaption_with_sabr(expiry_months: i32, swap_tenor_years: i32) -> Swaption {
    let mut swaption = create_swaption(expiry_months, swap_tenor_years);
    swaption.sabr_params =
        Some(SabrParameters::new(0.15, 0.5, 0.40, -0.25, None).expect("valid SABR parameters"));
    swaption
}

fn assert_swaption(swaption: &Swaption, expiry_months: i32, swap_tenor: i32, sabr: bool) {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let expiry = base.add_months(expiry_months).unwrap();
    let maturity = expiry.add_months(12 * swap_tenor).unwrap();
    assert_eq!(swaption.expiry, expiry);
    assert_eq!(swaption.underlying_fixed_leg.start, expiry);
    assert_eq!(swaption.underlying_float_leg.start, expiry);
    assert_eq!(swaption.underlying_fixed_leg.end, maturity);
    assert_eq!(swaption.underlying_float_leg.end, maturity);
    assert_eq!(swaption.default_model(), ModelKey::Black76);
    assert_eq!(swaption.sabr_params.is_some(), sabr);
}

fn assert_usd(value: &Money) {
    assert!(value.amount().is_finite());
    assert!(value.amount() >= 0.0);
    assert_eq!(value.currency(), Currency::USD);
}

fn create_market() -> MarketContext {
    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.96),
            (5.0, 0.88),
            (10.0, 0.70),
            (30.0, 0.40),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.995611221459588),
            (0.25, 0.991195240930358),
            (0.375, 0.986752592135641),
            (0.5, 0.982283810160798),
            (0.625, 0.977789431347014),
            (0.75, 0.973269993185277),
            (0.875, 0.968726034210573),
            (1.0, 0.964158093896324),
            (1.125, 0.959574209193318),
            (1.25, 0.954982273933355),
            (1.375, 0.950382612946264),
            (1.5, 0.945775550224929),
            (1.625, 0.941161408888927),
            (1.75, 0.936540511148462),
            (1.875, 0.93191317826863),
            (2.0, 0.927279730533999),
            (2.1875, 0.920324184202576),
            (2.375, 0.913367292399534),
            (2.5625, 0.906409877451143),
            (2.75, 0.899452755535353),
            (2.9375, 0.892496736538075),
            (3.125, 0.885542623912392),
            (3.3125, 0.878591214540736),
            (3.5, 0.871643298600053),
            (3.6875, 0.864699659429976),
            (3.875, 0.857761073404031),
            (4.0625, 0.850828309803906),
            (4.25, 0.843902130696782),
            (4.4375, 0.836983290815769),
            (4.625, 0.830072537443442),
            (4.8125, 0.823170610298508),
            (5.0, 0.81627824142561),
            (5.3125, 0.804840362948709),
            (5.625, 0.793485262077054),
            (5.9375, 0.782213972982446),
            (6.25, 0.771027490817996),
            (6.5625, 0.759926771886431),
            (6.875, 0.74891273382482),
            (7.1875, 0.737986255805403),
            (7.5, 0.727148178752154),
            (7.8125, 0.71639930557274),
            (8.125, 0.705740401405505),
            (8.4375, 0.695172193881119),
            (8.75, 0.684695373398532),
            (9.0625, 0.674310593414836),
            (9.375, 0.664018470748686),
            (9.6875, 0.653819585896884),
            (10.0, 0.643714483363737),
            (11.25, 0.604595697764404),
            (12.5, 0.567632401630785),
            (13.75, 0.532720803704493),
            (15.0, 0.499761147348737),
            (16.25, 0.468657613416832),
            (17.5, 0.439318221663474),
            (18.75, 0.411654731012661),
            (20.0, 0.385582538979713),
            (21.25, 0.361020580528505),
            (22.5, 0.337891226628893),
            (23.75, 0.316120182763365),
            (25.0, 0.29563638761626),
            (26.25, 0.276371912163538),
            (27.5, 0.258261859365997),
            (28.75, 0.241244264654134),
            (30.0, 0.225259997378556),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Calendar expiries are not exact quarter-year fractions. The one-month
    // pillar also covers the rolled expiry used by the three-month theta case.
    let expiries = [1, 3, 6, 12, 24, 60].map(|months| {
        DayCount::Act365F
            .year_fraction(
                base,
                base.add_months(months).expect("valid surface expiry"),
                DayCountContext::default(),
            )
            .expect("surface expiry year fraction")
    });
    let vol_surface = VolSurface::from_grid(
        "SWAPTION-VOL",
        &expiries,
        &[0.02, 0.03, 0.04, 0.05, 0.06], // Strike rates
        &[0.20; 30],                     // Flat 20% vol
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
        .insert_surface(vol_surface)
}

// Independent QuantLib Black and Hagan SABR quotes. Semiannual 30/360
// fixed, quarterly ACT/360 with SOFR T+2 index periods, weekends-only
// payments. Linear discount factors and log-linear projection, daily
// theta by rolling the numeraire. USD roundoff bounds allow for the
// 10-million notional and scaling of derivatives in decimal-rate units.
fn bench_swaption_pv(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_pv");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (expiry_months, swap_tenor, expected) in &[
        (3, 5, 111522.89815236803),
        (6, 5, 154535.67300076684),
        (12, 5, 220332.63920339392),
        (12, 10, 568656.1032034667),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Mx{}Y", expiry_months, swap_tenor)),
            &(expiry_months, swap_tenor),
            |b, _| {
                let market = create_market();
                let swaption = create_swaption(*expiry_months, *swap_tenor);
                assert_swaption(&swaption, *expiry_months, *swap_tenor, false);
                support::bench(
                    b,
                    || {
                        swaption
                            .value(black_box(&market), black_box(as_of))
                            .expect("Black76 swaption PV")
                    },
                    |pv| {
                        assert_usd(pv);
                        assert!((pv.amount() - expected).abs() < 1e-7);
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_swaption_sabr(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_sabr");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (expiry_months, swap_tenor, expected) in &[
        (3, 5, 312142.7824236929),
        (6, 5, 437020.07211029704),
        (12, 5, 613502.5192039161),
        (12, 10, 1267182.1513535727),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Mx{}Y", expiry_months, swap_tenor)),
            &(expiry_months, swap_tenor),
            |b, _| {
                let market = create_market();
                let swaption = create_swaption_with_sabr(*expiry_months, *swap_tenor);
                assert_swaption(&swaption, *expiry_months, *swap_tenor, true);
                support::bench(
                    b,
                    || {
                        swaption
                            .value(black_box(&market), black_box(as_of))
                            .expect("SABR swaption PV")
                    },
                    |pv| {
                        assert_usd(pv);
                        assert!((pv.amount() - expected).abs() < 1e-7);
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_swaption_greeks(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_greeks");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let greeks = vec![
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Vega,
        MetricId::Theta,
    ];

    for (expiry_months, swap_tenor, expected) in &[
        (
            3,
            5,
            [
                30376542.660725188,
                4188963499.5787215,
                3537.194981305018,
                -387.9039393074345,
            ],
        ),
        (
            6,
            5,
            [
                30177337.042874124,
                2899719167.5030065,
                5037.249334379544,
                -270.1956414647284,
            ],
        ),
        (
            12,
            10,
            [
                64092373.51422951,
                2751245839.551236,
                11403.272781334585,
                -281.4013002861757,
            ],
        ),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Mx{}Y", expiry_months, swap_tenor)),
            &(expiry_months, swap_tenor),
            |b, _| {
                let market = create_market();
                let swaption = create_swaption(*expiry_months, *swap_tenor);
                assert_swaption(&swaption, *expiry_months, *swap_tenor, false);
                support::bench(
                    b,
                    || {
                        swaption
                            .price_with_metrics(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&greeks),
                                finstack_quant_valuations_core::instruments::PricingOptions::default(),
                            )
                            .expect("swaption Greeks")
                    },
                    |result| {
                        assert_usd(&result.value);
                        assert!(result.get_measures().values().all(|value| value.is_finite()));
                        let [delta,gamma,vega,theta] = *expected;
                        assert!((result.get_measures()[&MetricId::Delta] - delta).abs() < 1e-5);
                        assert!((result.get_measures()[&MetricId::Gamma] - gamma).abs() < 1e-3);
                        assert!((result.get_measures()[&MetricId::Vega] - vega).abs() < 1e-7);
                        assert!((result.get_measures()[&MetricId::Theta] - theta).abs() < 1e-7);
                    },
                );
            },
        );
    }
    group.finish();
}

fn bench_swaption_metric_reuse(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_metric_reuse");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = create_market()
        .insert_swaption_hw1f(
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                kappa: 0.03,
                sigma: 0.01,
            },
        )
        .expect("HW1F model block");
    let european = create_swaption(18, 5);
    let maturity = as_of.add_months(60).unwrap();
    let bermudan = BermudanSwaption::new(BermudanSwaptionParams {
        id: "BERM-REUSE".into(),
        option_type: OptionType::Call,
        notional: european.notional,
        strike: 0.03,
        underlying_start_date: as_of,
        underlying_maturity: maturity,
        exercise_schedule: BermudanSchedule::co_terminal(
            as_of.add_months(12).unwrap(),
            maturity,
            Tenor::semi_annual(),
        )
        .unwrap(),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
        vol_surface_id: "SWAPTION-VOL".into(),
    })
    .unwrap();
    let cases: [(&str, &dyn Instrument, &[MetricId]); 5] = [
        ("physical_pv", &european, &[]),
        (
            "physical_greeks",
            &european,
            &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
        ),
        ("bermudan_pv", &bermudan, &[]),
        (
            "bermudan_delta_dv01",
            &bermudan,
            &[MetricId::Delta, MetricId::Dv01],
        ),
        (
            "bermudan_dv01_delta",
            &bermudan,
            &[MetricId::Dv01, MetricId::Delta],
        ),
    ];
    for (name, option, menu) in cases {
        group.bench_function(name, |b| {
            let price = |ids: &[MetricId]| {
                option
                    .price_with_metrics(&market, as_of, ids, Default::default())
                    .expect("valid swaption and risk menu")
            };
            support::bench(
                b,
                || price(black_box(menu)),
                |result| {
                    assert_usd(&result.value);
                    assert_eq!(result.value, price(&[]).value);
                    for id in menu {
                        let standalone = price(std::slice::from_ref(id));
                        let value = result.get_measures()[id];
                        assert!(value.is_finite() && value != 0.0);
                        assert_eq!(value, standalone.get_measures()[id]);
                    }
                    if option.id() == european.id() {
                        assert!((result.value.amount() - 272_023.475_605_315_4).abs() < 1e-7);
                        if !menu.is_empty() {
                            assert!(
                                (result.get_measures()[&MetricId::Delta] - 30_496_418.987_253_584)
                                    .abs()
                                    < 1e-5
                            );
                            assert!(
                                (result.get_measures()[&MetricId::Gamma] - 1_507_158_504.098_089)
                                    .abs()
                                    < 1e-3
                            );
                            assert!(
                                (result.get_measures()[&MetricId::Vega] - 8_540.799_948_367_874)
                                    .abs()
                                    < 1e-7
                            );
                        }
                    } else {
                        // Independent QuantLib Hull-White finite differences (100 × 300),
                        // daily linear discount samples, ±1 bp parallel zero-rate shocks.
                        // QuantLib trees at 100/150/200/300/400 steps deviate from the
                        // PDE by up to USD 330 and USD 28/bp because of exercise nodes.
                        // Check each unit directly, in addition to exact route parity above.
                        assert!((result.value.amount() - 172_848.888_862_520_8).abs() <= 350.0);
                        if menu.contains(&MetricId::Dv01) {
                            assert!(
                                (result.get_measures()[&MetricId::Delta] - 14_061_817.598_796_189)
                                    .abs()
                                    <= 300_000.0
                            );
                            assert!(
                                (result.get_measures()[&MetricId::Dv01] - 1_406.181_759_879_618_8)
                                    .abs()
                                    <= 30.0
                            );
                        }
                    }
                },
            );
        });
    }
    group.finish();
}

fn bench_forward_swap_rate(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_forward_rate");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (expiry_months, swap_tenor, expected) in &[
        (3, 5, 0.04137960985869693),
        (6, 5, 0.041851487782787446),
        (12, 5, 0.04272541711033032),
        (12, 10, 0.04552343865179053),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Mx{}Y", expiry_months, swap_tenor)),
            &(expiry_months, swap_tenor),
            |b, _| {
                let market = create_market();
                let swaption = create_swaption(*expiry_months, *swap_tenor);
                assert_swaption(&swaption, *expiry_months, *swap_tenor, false);
                support::bench(
                    b,
                    || {
                        swaption
                            .forward_swap_rate(black_box(&market), black_box(as_of))
                            .expect("forward swap rate")
                    },
                    |rate| assert!((rate - expected).abs() < 1e-12),
                );
            },
        );
    }
    group.finish();
}

fn bench_swap_annuity(c: &mut Criterion) {
    let mut group = c.benchmark_group("swaption_annuity");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    for (expiry_months, swap_tenor, expected) in &[
        (3, 5, 4.6580146118721455),
        (6, 5, 4.625888584474886),
        (12, 5, 4.557839269406393),
        (12, 10, 8.297933789954337),
    ] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}Mx{}Y", expiry_months, swap_tenor)),
            &(expiry_months, swap_tenor),
            |b, _| {
                let market = create_market();
                let swaption = create_swaption(*expiry_months, *swap_tenor);
                assert_swaption(&swaption, *expiry_months, *swap_tenor, false);
                let disc = market
                    .get_discount(swaption.get_discount_curve_id())
                    .unwrap();
                support::bench(
                    b,
                    || {
                        swaption
                            .swap_annuity(black_box(disc.as_ref()), black_box(as_of))
                            .expect("swap annuity")
                    },
                    |annuity| assert!((annuity - expected).abs() < 1e-12),
                );
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_swaption_pv,
    bench_swaption_sabr,
    bench_swaption_greeks,
    bench_swaption_metric_reuse,
    bench_forward_swap_rate,
    bench_swap_annuity
);
criterion_main!(benches);
