//! PV Fixed metric tests - Present value of fixed leg.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use rust_decimal_macros::dec;
use time::macros::date;

fn build_flat_discount_curve(rate: f64, base_date: Date) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD_OIS",
        base_date,
        &[(1.0, rate), (5.0, rate), (10.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn build_market(rate: f64, base_date: Date) -> MarketContext {
    let disc_curve = build_flat_discount_curve(rate, base_date);
    let fwd_curve = ForwardCurve::flat("USD_LIBOR_3M", base_date, rate, DayCount::Act360).unwrap();

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
}

fn create_swap(as_of: Date, end: Date, fixed_rate: rust_decimal::Decimal) -> InterestRateSwap {
    InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "IRS_PV_FIXED_TEST".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg: finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: fixed_rate,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        float_leg: finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn test_pv_fixed_scales_with_rate() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_market(0.05, as_of);

    let swap_3pct = create_swap(as_of, end, dec!(0.03));
    let swap_6pct = create_swap(as_of, end, dec!(0.06));

    let pv_fixed_3pct = *swap_3pct
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    let pv_fixed_6pct = *swap_6pct
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    // Twenty ACT/360 quarterly payments, weekends Modified Following,
    // 5% continuous discount. References in USD on USD 1m.
    assert!(
        (pv_fixed_3pct - 133_611.399_504_292_79).abs() < 1e-6,
        "{pv_fixed_3pct}"
    );
    assert!(
        (pv_fixed_6pct - 267_222.799_008_585_57).abs() < 1e-6,
        "{pv_fixed_6pct}"
    );
}

#[test]
fn test_pv_fixed_scales_with_notional() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_market(0.05, as_of);

    let swap_1m = create_swap(as_of, end, dec!(0.05));

    let mut swap_5m = create_swap(as_of, end, dec!(0.05));
    swap_5m.notional = Money::new(5_000_000.0, Currency::USD).expect("valid money fixture");

    let pv_fixed_1m = *swap_1m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    // $1 million × 5% × annuity of about 4.3 gives roughly $215,000.
    assert!(
        pv_fixed_1m > 100_000.0 && pv_fixed_1m < 300_000.0,
        "Unexpected fixed-leg PV for $1 million notional: {pv_fixed_1m}"
    );

    let pv_fixed_5m = *swap_5m
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    // Same schedule and discount rate at a 5% fixed coupon.
    assert!(
        (pv_fixed_1m - 222_685.665_840_488).abs() < 1e-6,
        "{pv_fixed_1m}"
    );
    assert!(
        (pv_fixed_5m - 1_113_428.329_202_44).abs() < 1e-6,
        "{pv_fixed_5m}"
    );
}

#[test]
fn test_pv_fixed_independent_of_side() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_market(0.05, as_of);

    let mut swap_receive = create_swap(as_of, end, dec!(0.05));
    swap_receive.side = PayReceive::Receive;

    let mut swap_pay = create_swap(as_of, end, dec!(0.05));
    swap_pay.side = PayReceive::Pay;

    let pv_fixed_receive = *swap_receive
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    let pv_fixed_pay = *swap_pay
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFixed],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("pv_fixed")
        .unwrap();

    assert!(
        (pv_fixed_receive - pv_fixed_pay).abs() < 1.0,
        "PV fixed should be independent of side"
    );
}
