//! Integration tests for CommoditySwap pricing.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_swap::CommoditySwap;
use time::Month;

/// Distinct payment dates of a swap's dated cashflows (fixed and floating
/// flows share each period's payment date).
fn payment_dates(swap: &CommoditySwap, market: &MarketContext, as_of: Date) -> Vec<Date> {
    let mut dates: Vec<Date> = swap
        .get_settlements(market, as_of, as_of, true)
        .expect("dated cashflows")
        .into_iter()
        .map(|(date, _)| date)
        .collect();
    dates.dedup();
    dates
}

/// Helper to create a test market context with discount and price curves.
fn create_test_market() -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    // Create a 5% discount curve for USD-OIS
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (5.0, 0.78)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve should build");

    // Create a price curve for NG forward prices (slight contango)
    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(base_date)
        .knots([
            (0.0, 3.50),
            (0.25, 3.55),
            (0.5, 3.60),
            (0.75, 3.65),
            (1.0, 3.70),
        ])
        .build()
        .expect("price curve should build");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
}

#[test]
fn test_commodity_swap_payment_schedule() {
    let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let end = Date::from_calendar_date(2025, Month::December, 31).unwrap();

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("SCHEDULE-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(3.50)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(start)
        .maturity(end)
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let schedule = payment_dates(&swap, &create_test_market(), start);

    // Should have approximately 12 monthly payments
    assert!(
        schedule.len() >= 11,
        "Expected at least 11 payments, got {}",
        schedule.len()
    );
    assert!(
        schedule.len() <= 13,
        "Expected at most 13 payments, got {}",
        schedule.len()
    );
}

#[test]
fn test_commodity_swap_receive_fixed() {
    // Test that receiving fixed gives opposite NPV to paying fixed
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = create_test_market();

    let pay_fixed = CommoditySwap::builder()
        .id(InstrumentId::new("PAY-FIXED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(3.50)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
        .maturity(Date::from_calendar_date(2025, Month::June, 30).unwrap())
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let receive_fixed = CommoditySwap::builder()
        .id(InstrumentId::new("RECEIVE-FIXED"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(3.50)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Receive) // Receive fixed
        .start_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
        .maturity(Date::from_calendar_date(2025, Month::June, 30).unwrap())
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let npv_pay = pay_fixed.value(&market, as_of).expect("should price");
    let npv_recv = receive_fixed.value(&market, as_of).expect("should price");

    assert_eq!(npv_pay.currency(), Currency::USD);
    // January to June weekday averages discounted on the OIS fixture.
    assert!((npv_pay.amount() - 2_902.754_516_058_892_5).abs() < 1e-8);
    assert!((npv_recv.amount() - (-2_902.754_516_058_892_5)).abs() < 1e-8);
}

/// USD values from the six monthly weekday averages discounted offline
/// with Hagan-West interpolation, including the independent par quote.
#[test]
fn test_commodity_swap_fixed_price_and_par_quote() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = create_test_market();
    let start_date = as_of;
    let end_date = Date::from_calendar_date(2025, Month::June, 30).unwrap();

    let mut swap = CommoditySwap::builder()
        .id(InstrumentId::new("PAR-RATE-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(1.0)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(start_date)
        .maturity(end_date)
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    for (fixed, expected) in [
        (1.0, 150_739.990_969_236_88),
        (2.0, 91_605.096_387_965_69),
        (3.549_086_999_082_572_6, 0.0),
    ] {
        swap.fixed_price = fixed;
        let npv = swap.value(&market, as_of).expect("price swap");
        assert!((npv.amount() - expected).abs() < 1e-8, "K={fixed} {npv:?}");
    }
}

/// Check each dated cashflow and the discounted swap NPV separately.
#[test]
fn test_commodity_swap_cashflow_npv_consistency() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = create_test_market();

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("CF-NPV-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(3.55)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::June, 30).unwrap())
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    // Get NPV
    let npv = swap.value(&market, as_of).expect("should price");

    // Weekday averages from the stated linear NG curve, including the last
    // observation on June 30. Offline Hagan-West discounting gives the USD PV.
    let cashflows = swap
        .get_settlements(&market, as_of, as_of, true)
        .expect("cashflows");
    // One signed net DerivativeSettlement per period: Q * (floating_avg - 3.55).
    let expected = [
        (
            time::macros::date!(2025 - 02 - 01),
            35_084.097_677_188_8 - 35_500.0,
        ),
        (
            time::macros::date!(2025 - 03 - 01),
            35_249.315_068_493_15 - 35_500.0,
        ),
        (
            time::macros::date!(2025 - 04 - 01),
            35_406.784_083_496_415 - 35_500.0,
        ),
        (
            time::macros::date!(2025 - 05 - 01),
            35_571.606_475_716_064 - 35_500.0,
        ),
        (
            time::macros::date!(2025 - 06 - 01),
            35_739.975_093_399_75 - 35_500.0,
        ),
        (
            time::macros::date!(2025 - 06 - 30),
            35_905.414_220_482_715 - 35_500.0,
        ),
    ];
    assert_eq!(cashflows.len(), expected.len());
    for ((actual_date, actual_cf), (expected_date, expected_net)) in cashflows.iter().zip(expected)
    {
        assert_eq!(*actual_date, expected_date);
        assert!(
            (actual_cf.amount() - expected_net).abs() < 1e-8,
            "{expected_date}: got {} expected {expected_net}",
            actual_cf.amount()
        );
    }
    assert!(
        (npv.amount() - (-53.990_213_004_687_46)).abs() < 1e-8,
        "{npv:?}"
    );
}

/// Test delta aggregation: sum of period deltas equals total delta
#[test]
fn test_commodity_swap_delta_analytical() {
    use finstack_quant_valuations_core::metrics::MetricId;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let market = create_test_market();

    let quantity = 10000.0;

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("DELTA-TEST"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(quantity)
        .fixed_price(3.55)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::June, 30).unwrap())
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    // Get delta from metric calculation
    use finstack_quant_valuations_core::instruments::Instrument;
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("should price with delta");

    let delta = result
        .get_measures()
        .get(&MetricId::Delta)
        .expect("should have delta");

    // USD per unit move, six Hagan-West discounted monthly quantities.
    let expected_delta = 59_134.894_581_271_205;
    let tolerance = 591.348_945_812_712;
    let error = (delta - expected_delta).abs();

    assert!(
        error < tolerance,
        "Delta analytical parity failed: expected {:.2}, got {:.2}, error={:.2}",
        expected_delta,
        delta,
        error
    );
}
