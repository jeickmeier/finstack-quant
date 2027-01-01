//! Approximation-domain qualification for commodity Asian options (Follow-up #20).
//!
//! Independently qualifies the shared discrete Asian kernel
//! (`asian_option_price`) and the distinct `AsianGeometricBS` /
//! `AsianTurnbullWakeman` registry routes across:
//! - Long averaging windows (12M contango, 24M backwardation)
//! - Nonflat forward curves
//! - Seasoned effective strikes (including `K* <= 0` linear call / zero put)
//! - Exact geometric Kemna–Vorst and single-fixing Black-76 reductions
//! - Deterministic zero-volatility reductions
//! - Model-key mismatch and invalid fixing refusals
//!
//! Numerical targets were prepared offline under the single-Brownian-factor
//! discrete lognormal law documented in `VALUATIONS-FX-AND-EXOTICS-COMMODITY-ASIAN`.

use super::fixture_price;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::{
    CommodityAsianGeometricPricer, CommodityAsianOption, CommodityAsianTurnbullWakemanPricer,
};
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("month"), day).expect("date")
}

#[test]
fn doc_reference_seasoned_geometric_and_arithmetic_asian() {
    // COMMODITY-ASIAN independent calculation:
    // obs=[68], proj=[(0.25, 75), (0.75, 92)], sig=0.35, K=80, qty=600, df=0.984.
    // Exact geometric = 1,827.01479630, TW arithmetic fit = 2,491.85791068,
    // direct conditional-Gaussian ground truth = 2,482.64105049.
    let qty = 600.0;
    let geo = qty
        * fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            80.0,
            0.35,
            0.984,
            &[68.0],
            &[(0.25, 75.0), (0.75, 92.0)],
        )
        .expect("geometric call");
    let tw = qty
        * fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            0.35,
            0.984,
            &[68.0],
            &[(0.25, 75.0), (0.75, 92.0)],
        )
        .expect("arithmetic TW call");
    assert!(
        (geo - 1_827.014_796_295_219_4).abs() < 1e-8,
        "geometric call={geo}"
    );
    assert!(
        (tw - 2_491.857_910_675_996_7).abs() < 1e-8,
        "turnbull-wakeman call={tw}"
    );
    // Measure Turnbull-Wakeman approximation error against the independent
    // conditional-Gaussian ground truth (2,482.64105049 USD -> +9.2169 USD, +0.371%).
    let conditional_gaussian_ground_truth = 2_482.641_050_49;
    let approx_err = tw - conditional_gaussian_ground_truth;
    assert!(
        approx_err > 0.0 && approx_err < 10.0,
        "TW approximation error vs conditional-Gaussian ground truth: {approx_err}"
    );
    assert!(
        (approx_err / conditional_gaussian_ground_truth).abs() < 0.005,
        "TW relative approximation error exceeds 0.5%: {}",
        approx_err / conditional_gaussian_ground_truth
    );
}

#[test]
fn long_window_contango_and_backwardation_domain_checks() {
    // 12-month contango forward curve: F_k = 70 + 2*k, t_k = (k+1)/12, sig=0.30, K=80, df=0.95.
    let contango_12m: Vec<(f64, f64)> = (0..12)
        .map(|i| ((i + 1) as f64 / 12.0, 70.0 + 2.0 * i as f64))
        .collect();
    let tw_12m = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        80.0,
        0.30,
        0.95,
        &[],
        &contango_12m,
    )
    .expect("12m contango TW call");
    let geo_12m = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        80.0,
        0.30,
        0.95,
        &[],
        &contango_12m,
    )
    .expect("12m contango geo call");
    assert!(
        (tw_12m - 6.296_350_585_882_227).abs() < 1e-10,
        "tw_12m={tw_12m}"
    );
    assert!(
        (geo_12m - 5.624_742_204_006_114).abs() < 1e-10,
        "geo_12m={geo_12m}"
    );
    // Offline independent 2,000,000-path antithetic MC ground truth under the
    // exact single-Brownian-factor discrete lognormal law (NumPy seed 20261114):
    //   mean = 6.265004397414, SE = 5.55e-3 (TW approx error ≈ +0.0313, +0.50%).
    let mc_12m_ground_truth = 6.265_004_397_414;
    let err_12m = (tw_12m - mc_12m_ground_truth).abs();
    assert!(
        err_12m < 0.06 && err_12m / mc_12m_ground_truth < 0.01,
        "12M contango TW ({tw_12m}) vs independent MC ({mc_12m_ground_truth}): err={err_12m}"
    );
    // Jensen's inequality: arithmetic average >= geometric average, so call_arith >= call_geo.
    assert!(tw_12m > geo_12m);

    // 24-month backwardation forward curve: F_k = 100 - k, t_k = (k+1)/12, sig=0.25, K=90, df=0.92.
    let back_24m: Vec<(f64, f64)> = (0..24)
        .map(|i| ((i + 1) as f64 / 12.0, 100.0 - i as f64))
        .collect();
    let tw_24m_put = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        90.0,
        0.25,
        0.92,
        &[],
        &back_24m,
    )
    .expect("24m backwardation TW put");
    let geo_24m_put = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Put,
        90.0,
        0.25,
        0.92,
        &[],
        &back_24m,
    )
    .expect("24m backwardation geo put");
    assert!(
        (tw_24m_put - 7.411_879_315_499_104).abs() < 1e-10,
        "tw_24m_put={tw_24m_put}"
    );
    assert!(
        (geo_24m_put - 8.141_972_922_696_581).abs() < 1e-10,
        "geo_24m_put={geo_24m_put}"
    );
    // Offline independent 2,000,000-path antithetic MC ground truth (NumPy seed 20261114):
    //   mean = 7.386425182351, SE = 3.63e-3 (TW approx error ≈ +0.0255, +0.34%).
    let mc_24m_ground_truth = 7.386_425_182_351;
    let err_24m = (tw_24m_put - mc_24m_ground_truth).abs();
    assert!(
        err_24m < 0.05 && err_24m / mc_24m_ground_truth < 0.007,
        "24M backwardation TW ({tw_24m_put}) vs independent MC ({mc_24m_ground_truth}): err={err_24m}"
    );
    assert!(geo_24m_put > tw_24m_put);
}

#[test]
fn vol_surface_strike_and_maturity_skew_qualification_and_clock_bridge() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};

    let as_of = date(2025, 1, 1);
    let expiry_1y = date(2026, 1, 1);
    let fixings_1y = vec![
        as_of + time::Duration::days(60),
        as_of + time::Duration::days(120),
        as_of + time::Duration::days(180),
        as_of + time::Duration::days(240),
        as_of + time::Duration::days(300),
        expiry_1y,
    ];
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let fwd = PriceCurve::builder("WTI-FWD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 80.0), (2.0, 80.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");

    // Strike-skewed surface: K=60 -> 42%, K=80 -> 30%, K=100 -> 24%.
    let skewed = VolSurface::builder("WTI-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0])
        .row(&[0.42, 0.30, 0.24])
        .row(&[0.42, 0.30, 0.24])
        .row(&[0.42, 0.30, 0.24])
        .row(&[0.42, 0.30, 0.24])
        .build()
        .expect("skewed vol");
    let flat = VolSurface::builder("WTI-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .build()
        .expect("flat vol");

    let mkt_skew = MarketContext::new()
        .insert(disc.clone())
        .expect("disc")
        .insert(fwd.clone())
        .expect("fwd")
        .insert_surface(skewed);
    let mkt_flat = MarketContext::new()
        .insert(disc.clone())
        .expect("disc")
        .insert(fwd.clone())
        .expect("fwd")
        .insert_surface(flat);

    // Offline TW and independent 1M-path antithetic MC ground truths (USD, qty=1000).
    for (strike, expected_tw, mc_truth, skew_vs_flat_sign) in [
        (70.0, 12_552.044_366_600_6, 12_470.836_418_365_3, 1.0),
        (80.0, 5_940.596_180_579_4, 5_912.508_735_768_7, 0.0),
        (90.0, 2_116.600_910_177_2, 2_146.960_700_465_3, -1.0),
    ] {
        let opt = CommodityAsianOption::builder()
            .id(InstrumentId::new("ASIAN-SKEW"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "WTI",
                "BBL",
                Currency::USD,
            ))
            .option_type(OptionType::Call)
            .averaging_method(AveragingMethod::Arithmetic)
            .strike(strike)
            .quantity(1_000.0)
            .fixing_dates(fixings_1y.clone())
            .expiry(expiry_1y)
            .forward_curve_id(CurveId::new("WTI-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("WTI-VOL"))
            .day_count(DayCount::Act365F)
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .expect("opt");
        let pv_skew = opt.value(&mkt_skew, as_of).expect("skew pv").amount();
        let pv_flat = opt.value(&mkt_flat, as_of).expect("flat pv").amount();
        assert!(
            (pv_skew - expected_tw).abs() < 1e-6,
            "K={strike}: {pv_skew} vs {expected_tw}"
        );
        // TW error vs independent MC ground truth at the queried strike vol is < 1.5%.
        assert!(
            (pv_skew - mc_truth).abs() / mc_truth < 0.015,
            "K={strike}: TW={pv_skew} vs MC={mc_truth}"
        );
        if skew_vs_flat_sign > 0.0 {
            assert!(pv_skew > pv_flat + 100.0);
        } else if skew_vs_flat_sign < 0.0 {
            assert!(pv_skew < pv_flat - 100.0);
        } else {
            assert!((pv_skew - pv_flat).abs() < 1e-8);
        }
    }

    // Maturity skew (term structure: 0.25Y=42%, 0.5Y=38%, 1.0Y=26%) plus
    // ACT/360 VolatilityClock total-variance bridge onto ACT/365F model clock.
    let mat_skew_unclocked = VolSurface::builder("WTI-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0])
        .row(&[0.42, 0.42, 0.42])
        .row(&[0.38, 0.38, 0.38])
        .row(&[0.26, 0.26, 0.26])
        .row(&[0.26, 0.26, 0.26])
        .build()
        .expect("mat skew");
    let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
        .expect("clock");
    let mat_skew_clocked = VolSurface::builder("WTI-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[60.0, 80.0, 100.0])
        .expiry_clock(clock)
        .row(&[0.42, 0.42, 0.42])
        .row(&[0.38, 0.38, 0.38])
        .row(&[0.26, 0.26, 0.26])
        .row(&[0.26, 0.26, 0.26])
        .build()
        .expect("clocked mat skew");

    let mkt_mat = MarketContext::new()
        .insert(disc.clone())
        .expect("disc")
        .insert(fwd.clone())
        .expect("fwd")
        .insert_surface(mat_skew_unclocked);
    let mkt_clocked = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd")
        .insert_surface(mat_skew_clocked);

    let opt_1y = CommodityAsianOption::builder()
        .id(InstrumentId::new("ASIAN-1Y"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .averaging_method(AveragingMethod::Arithmetic)
        .strike(80.0)
        .quantity(1_000.0)
        .fixing_dates(fixings_1y)
        .expiry(expiry_1y)
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("WTI-VOL"))
        .day_count(DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("1y");
    let pv_1y = opt_1y.value(&mkt_mat, as_of).expect("1y pv").amount();
    assert!((pv_1y - 5_146.799_922_675_056).abs() < 1e-6, "1y={pv_1y}");
    let pv_1y_bridged = opt_1y
        .value(&mkt_clocked, as_of)
        .expect("bridged pv")
        .amount();
    assert!(
        (pv_1y_bridged - 5_182.490_831_467_025).abs() < 1e-6,
        "bridged={pv_1y_bridged}"
    );

    let expiry_half = as_of + time::Duration::days(180);
    let mut opt_half = opt_1y;
    opt_half.fixing_dates = vec![
        as_of + time::Duration::days(60),
        as_of + time::Duration::days(120),
        expiry_half,
    ];
    opt_half.expiry = expiry_half;
    let pv_half = opt_half.value(&mkt_mat, as_of).expect("half pv").amount();
    assert!(
        (pv_half - 6_031.831_712_375_32).abs() < 1e-6,
        "half={pv_half}"
    );
}

#[test]
fn commodity_asian_position_payment_date_information_cut_and_doc_delta() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
    use finstack_quant_valuations_core::metrics::MetricId;

    // COMMODITY-ASIAN independent calculation #2:
    // Fixings [64, 80, 100], K=80, Q=3000 -> arith cash = 4,000, geo cash = 0.
    // Post-expiry payment_date with DF = 0.991 -> PV = 3,964; same-day due -> 4,000.
    let d1 = date(2025, 3, 31);
    let d2 = date(2025, 4, 30);
    let d3 = date(2025, 5, 31);
    let pay_date = date(2025, 6, 5);
    let post_expiry = date(2025, 6, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(post_expiry)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (3.0 / 365.0, 0.991), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new().insert(disc).expect("insert disc");

    let mut opt = CommodityAsianOption::builder()
        .id(InstrumentId::new("ASIAN-RETAINED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .position(Position::Long)
        .averaging_method(AveragingMethod::Arithmetic)
        .strike(80.0)
        .quantity(3_000.0)
        .fixing_dates(vec![d1, d2, d3])
        .past_fixings(vec![(d1, 64.0), (d2, 80.0), (d3, 100.0)])
        .expiry(d3)
        .payment_date_opt(Some(pay_date))
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("WTI-VOL"))
        .day_count(DayCount::Act365F)
        .build()
        .expect("opt");

    assert!(
        (opt.value(&market, post_expiry)
            .expect("retained pv")
            .amount()
            - 3_964.0)
            .abs()
            < 1e-8
    );
    assert!(
        (opt.value(&MarketContext::new(), pay_date)
            .expect("due-day par")
            .amount()
            - 4_000.0)
            .abs()
            < 1e-8
    );
    let sched = opt
        .raw_cashflow_schedule(&market, post_expiry)
        .expect("retained schedule");
    assert_eq!(sched.get_flows().len(), 1);
    assert_eq!(sched.get_flows()[0].get_date(), pay_date);
    assert_eq!(
        sched.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((sched.get_flows()[0].get_amount().amount() - 4_000.0).abs() < 1e-8);

    // Short position flips PV and cashflow sign.
    opt.position = Position::Short;
    assert!((opt.value(&market, post_expiry).expect("short pv").amount() + 3_964.0).abs() < 1e-8);
    let short_sched = opt
        .raw_cashflow_schedule(&market, post_expiry)
        .expect("short schedule");
    assert!((short_sched.get_flows()[0].get_amount().amount() + 4_000.0).abs() < 1e-8);

    // Discharged payment removes claim and emits NoResidual.
    opt.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        opt.value(&MarketContext::new(), pay_date)
            .expect("discharged")
            .amount(),
        0.0
    );
    let disch_sched = opt
        .raw_cashflow_schedule(&MarketContext::new(), pay_date)
        .expect("discharged sched");
    assert_eq!(
        disch_sched.get_meta().representation,
        CashflowRepresentation::NoResidual
    );

    // Information-date cut ahead of as_of enforces fixing publication authority.
    let mut info_opt = opt;
    info_opt.payment_status = None;
    info_opt.past_fixings = vec![(d1, 64.0), (d2, 80.0)];
    let info_mkt = market.with_fixings_known_through(d3);
    assert!(info_opt.value(&info_mkt, d2).is_err());

    // COMMODITY-ASIAN independent calculation #3 (delta):
    // obs=[120], pending=[(0.25, 90), (0.75, 110)], K=75, sig=0.35, DF=0.985, Q=1000, ±1% bump:
    // Geometric delta = 682.99251432, Arithmetic TW delta = 655.79428591.
    let today = date(2025, 1, 1);
    let after = |days| today + time::Duration::days(days);
    let disc_d = DiscountCurve::builder("USD-OIS")
        .base_date(today)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (360.0 / 365.0, 0.985)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc_d");
    let fwd_d = PriceCurve::builder("WTI-FWD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(today)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 80.0), (90.0 / 365.0, 90.0), (270.0 / 365.0, 110.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd_d");
    let delta_mkt = MarketContext::new()
        .insert(disc_d)
        .expect("disc_d")
        .insert(fwd_d)
        .expect("fwd_d");

    for (method, expected_delta) in [
        (AveragingMethod::Geometric, 682.992_514_32),
        (AveragingMethod::Arithmetic, 655.794_285_91),
    ] {
        let mut d_opt = CommodityAsianOption::builder()
            .id(InstrumentId::new("ASIAN-DELTA"))
            .underlying(CommodityUnderlyingParams::new(
                "Energy",
                "WTI",
                "BBL",
                Currency::USD,
            ))
            .option_type(OptionType::Call)
            .position(Position::Long)
            .averaging_method(method)
            .strike(75.0)
            .quantity(1_000.0)
            .fixing_dates(vec![today, after(90), after(270)])
            .past_fixings(vec![(today, 120.0)])
            .expiry(after(360))
            .forward_curve_id(CurveId::new("WTI-FWD"))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .vol_surface_id(CurveId::new("WTI-VOL"))
            .day_count(DayCount::Act360)
            .build()
            .expect("d_opt");
        d_opt
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.35);
        let res = d_opt
            .price_with_metrics(&delta_mkt, today, &[MetricId::Delta], Default::default())
            .expect("delta");
        let delta = res.metric(MetricId::Delta).expect("delta");
        assert!(
            (delta - expected_delta).abs() < 1e-6,
            "{method:?} delta={delta} vs {expected_delta}"
        );
    }
}

#[test]
fn seasoned_nonpositive_effective_strike_reduces_to_linear_call_and_zero_put() {
    // obs=[100, 110], proj=[(0.5, 80)], K=60 -> n*K - sum(obs) = 180 - 210 = -30 <= 0.
    let call = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        60.0,
        0.35,
        0.97,
        &[100.0, 110.0],
        &[(0.5, 80.0)],
    )
    .expect("linear call");
    let put = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Put,
        60.0,
        0.35,
        0.97,
        &[100.0, 110.0],
        &[(0.5, 80.0)],
    )
    .expect("zero put");
    assert!((call - 35.566_666_666_666_67).abs() < 1e-12, "call={call}");
    assert_eq!(put, 0.0);
}

#[test]
fn deterministic_zero_vol_and_single_fixing_reductions() {
    // Zero-vol deterministic reduction.
    let det_tw = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        75.0,
        0.0,
        0.984,
        &[68.0],
        &[(0.25, 75.0), (0.75, 92.0)],
    )
    .expect("det tw");
    let det_geo = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        75.0,
        0.0,
        0.984,
        &[68.0],
        &[(0.25, 75.0), (0.75, 92.0)],
    )
    .expect("det geo");
    assert!((det_tw - 3.28).abs() < 1e-12, "det_tw={det_tw}");
    assert!(
        (det_geo - 2.662_371_957_680_659).abs() < 1e-12,
        "det_geo={det_geo}"
    );

    // Single fixing reduces both arithmetic and geometric to exact Black-76.
    let single_tw = fixture_price(
        AveragingMethod::Arithmetic,
        OptionType::Call,
        80.0,
        0.30,
        0.98,
        &[],
        &[(0.5, 85.0)],
    )
    .expect("single tw");
    let single_geo = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        80.0,
        0.30,
        0.98,
        &[],
        &[(0.5, 85.0)],
    )
    .expect("single geo");
    let expected_single = 9.555_269_474_199_639;
    assert!((single_tw - expected_single).abs() < 1e-12);
    assert!((single_geo - expected_single).abs() < 1e-12);
}

#[test]
fn commodity_asian_model_keys_reject_mismatched_averaging_method() {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 4, 2);
    let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc");
    let fwd = PriceCurve::builder("WTI-FWD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 75.0), (1.0, 80.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let vol = VolSurface::from_grid(
        "WTI-VOL",
        &[0.1, 1.0],
        &[50.0, 100.0],
        &[0.30; 4],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("vol");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd")
        .insert_surface(vol);

    let arith = CommodityAsianOption::builder()
        .id(InstrumentId::new("ASIAN-ARITH"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .averaging_method(AveragingMethod::Arithmetic)
        .strike(75.0)
        .quantity(100.0)
        .fixing_dates(vec![date(2025, 2, 3), date(2025, 3, 3), expiry])
        .expiry(expiry)
        .forward_curve_id(CurveId::new("WTI-FWD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("WTI-VOL"))
        .day_count(DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("arith option");

    let mut geom = arith.clone();
    geom.id = InstrumentId::new("ASIAN-GEOM");
    geom.averaging_method = AveragingMethod::Geometric;

    assert_eq!(arith.default_model(), ModelKey::AsianTurnbullWakeman);
    assert_eq!(geom.default_model(), ModelKey::AsianGeometricBS);

    assert!(
        CommodityAsianGeometricPricer
            .price_dyn(&arith, &market, as_of)
            .is_err()
    );
    assert!(
        CommodityAsianTurnbullWakemanPricer
            .price_dyn(&geom, &market, as_of)
            .is_err()
    );
    assert!(
        CommodityAsianTurnbullWakemanPricer
            .price_dyn(&arith, &market, as_of)
            .is_ok()
    );
    assert!(
        CommodityAsianGeometricPricer
            .price_dyn(&geom, &market, as_of)
            .is_ok()
    );
}

#[test]
fn numerical_refusals_reject_negative_geometric_fixing_and_zero_forward() {
    assert!(
        fixture_price(
            AveragingMethod::Geometric,
            OptionType::Call,
            80.0,
            0.30,
            0.98,
            &[-5.0],
            &[(0.5, 80.0)],
        )
        .is_err()
    );
    assert!(
        fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            0.30,
            0.98,
            &[],
            &[(0.5, 0.0)],
        )
        .is_err()
    );
    assert!(
        fixture_price(
            AveragingMethod::Arithmetic,
            OptionType::Call,
            80.0,
            -0.1,
            0.98,
            &[],
            &[(0.5, 80.0)],
        )
        .is_err()
    );
}
