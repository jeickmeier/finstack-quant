//! Commodity swap schedules, fixings, pricing, and cashflows.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_swap::CommoditySwap;
use time::Month;
use time::macros::date;

fn test_market(as_of: Date) -> MarketContext {
    // Create discount curve
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid discount curve");

    // Create price curve for NG forward prices (slight contango)
    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([
            (0.0, 3.50),
            (0.25, 3.55),
            (0.5, 3.60),
            (0.75, 3.65),
            (1.0, 3.70),
        ])
        .build()
        .expect("Valid price curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
}

#[test]
fn payment_adjustment_keeps_contractual_commodity_observations() {
    use finstack_quant_valuations_exotics::commodity::commodity_swaption::CommoditySwaption;
    let as_of = date!(2025 - 01 - 31);
    let maturity = date!(2025 - 05 - 31);
    let payment = date!(2025 - 06 - 02);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            PriceCurve::builder("NG-SPOT-AVG")
                .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .base_date(as_of)
                .knots([
                    (0.0, 0.0),
                    (0.331_506_849_315_068_5, 0.0),
                    (0.334_246_575_342_465_77, 1000.0),
                    (1.0, 1000.0),
                ])
                .build()
                .expect("price curve"),
        )
        .expect("insert market curve");
    let mut swap = CommoditySwap::example().expect("example");
    swap.start_date = as_of;
    swap.maturity = maturity;
    swap.quantity = 1.0;
    swap.fixed_price = 0.0;
    swap.calendar_id = Some("weekends_only".into());
    swap.business_day_convention = BusinessDayConvention::Unadjusted;
    assert!(swap.value_raw(&market, as_of).expect("unadjusted PV").abs() < 1e-12);
    swap.business_day_convention = BusinessDayConvention::Following;
    assert!(swap.value_raw(&market, as_of).expect("adjusted PV").abs() < 1e-12);
    assert_eq!(
        swap.last_payment_date(&market, as_of)
            .expect("last payment"),
        Some(payment)
    );
    let schedule = swap.cashflow_schedule(&market, as_of).expect("cashflows");
    let final_flow = schedule.get_flows().last().expect("last flow");
    assert_eq!(final_flow.get_date(), payment);
    assert_eq!(final_flow.get_kind(), CFKind::DerivativeSettlement);
    assert!(final_flow.get_accrual().is_none());
    assert!(final_flow.get_amount().amount().abs() < 1e-12);

    let mut swaption = CommoditySwaption::example().expect("swaption");
    swaption.expiry = as_of;
    swaption.underlying_start_date = as_of;
    swaption.underlying_maturity = maturity;
    swaption.forward_curve_id = swap.forward_curve_id;
    swaption.calendar_id = swap.calendar_id;
    swaption.business_day_convention = BusinessDayConvention::Following;
    assert_eq!(
        swaption
            .swap_payment_schedule()
            .expect("swaption payments")
            .last(),
        Some(&payment)
    );
    assert!(
        swaption
            .forward_swap_rate(&market, as_of)
            .expect("swap forward")
            .abs()
            < 1e-12
    );
}

#[test]
fn test_commodity_swap_creation() {
    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("TEST-SWAP"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .quantity(1000.0)
        .fixed_price(70.0)
        .forward_curve_id(CurveId::new("CL-AVG"))
        .side(PayReceive::Pay)
        .start_date(Date::from_calendar_date(2025, Month::January, 1).expect("valid date"))
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("valid date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .attributes(Attributes::new())
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    assert_eq!(swap.id.as_str(), "TEST-SWAP");
    assert_eq!(swap.underlying.underlying_ticker, "CL");
    assert_eq!(swap.quantity, 1000.0);
    assert_eq!(swap.fixed_price, 70.0);
    assert_eq!(swap.side, PayReceive::Pay);
}

#[test]
fn validation_rejects_invalid_schedule_and_fixing_inputs() {
    let mut swap = CommoditySwap::example().expect("example");
    swap.quantity = 0.0;
    assert!(swap.validate_for_pricing().is_err());

    swap.quantity = 1.0;
    swap.start_date = swap.maturity;
    assert!(swap.validate_for_pricing().is_err());

    swap.start_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    swap.past_fixings = vec![
        (
            Date::from_calendar_date(2025, Month::February, 3).expect("date"),
            3.5,
        ),
        (
            Date::from_calendar_date(2025, Month::February, 3).expect("date"),
            3.6,
        ),
    ];
    assert!(swap.validate_for_pricing().is_err());
}

#[test]
fn test_commodity_swap_example() {
    let swap = CommoditySwap::example().expect("example");
    assert_eq!(swap.id.as_str(), "NG-SWAP-2025");
    assert_eq!(swap.underlying.commodity_type, "Energy");
    assert_eq!(swap.underlying.underlying_ticker, "NG");
    assert!(swap.attributes.has_tag("energy"));
}

#[test]
fn test_commodity_swap_npv_at_market() {
    // The fixed price equals spot, with rising forward prices.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = test_market(as_of);

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("AT-MARKET-SWAP"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10000.0)
        .fixed_price(3.50) // Same as spot
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Pay)
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("valid date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let npv = swap.value(&market, as_of).expect("should price");

    // Offline weekday means on the ACT/365F forward line and
    // Hagan-West payment discounts, USD for 10,000 MMBtu per month.
    assert!((npv.amount() - 2902.7545160588693).abs() < 1e-9, "{npv:?}");
}

#[test]
fn test_commodity_swap_pay_receive_symmetry() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = test_market(as_of);

    let pay_fixed = CommoditySwap::builder()
        .id(InstrumentId::new("PAY-FIXED"))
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
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("valid date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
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
        .fixed_price(3.55)
        .forward_curve_id(CurveId::new("NG-SPOT-AVG"))
        .side(PayReceive::Receive) // Receiving fixed
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("valid date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let pay_npv = pay_fixed.value(&market, as_of).expect("should price");
    let recv_npv = receive_fixed.value(&market, as_of).expect("should price");

    // Six monthly settlements, including the June 30 observation.
    // Independently discounted at Hagan-West USD-OIS, fixed at 3.55.
    assert!(
        (pay_npv.amount() - (-53.990213004690915)).abs() < 1e-10,
        "{pay_npv:?}"
    );
    assert!(
        (recv_npv.amount() - 53.990213004690915).abs() < 1e-10,
        "{recv_npv:?}"
    );
}

#[test]
fn test_commodity_swap_cashflows() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = test_market(as_of);

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("CASHFLOW-TEST"))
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
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::March, 31).expect("valid date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    let flows = swap
        .get_settlements(&market, as_of, as_of, true)
        .expect("should get flows");
    let schedule = swap
        .cashflow_schedule(&market, as_of)
        .expect("classified schedule");
    // One signed net DerivativeSettlement per period: 10,000 * (floating_avg - 3.50).
    let expected = [
        (date!(2025 - 02 - 01), 35084.0976771888 - 35000.0),
        (date!(2025 - 03 - 01), 35249.31506849315 - 35000.0),
        (date!(2025 - 03 - 31), 35406.784083496415 - 35000.0),
    ];
    assert_eq!(flows.len(), expected.len());
    assert_eq!(schedule.get_flows().len(), expected.len());
    for (((payment, amount), flow), (date, usd)) in
        flows.iter().zip(schedule.get_flows()).zip(expected)
    {
        assert_eq!(*payment, date);
        assert_eq!(flow.get_date(), date);
        assert_eq!(flow.get_kind(), CFKind::DerivativeSettlement);
        assert!(flow.get_accrual().is_none());
        assert!(flow.get_principal_delta().is_none());
        assert_eq!(amount.currency(), Currency::USD);
        assert_eq!(flow.get_amount(), *amount);
        assert!((amount.amount() - usd).abs() < 1e-9, "{date} {amount:?}");
    }
}

#[test]
fn test_commodity_swap_instrument_trait() {
    let swap = CommoditySwap::example().expect("example");

    assert_eq!(swap.id(), "NG-SWAP-2025");
    assert_eq!(
        swap.key(),
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySwap
    );
}

#[test]
fn test_commodity_swap_market_dependencies() {
    let swap = CommoditySwap::example().expect("example");
    let deps = swap
        .market_dependencies()
        .expect("market_dependencies")
        .curves;

    assert_eq!(deps.discount_curves.len(), 1);
    assert_eq!(deps.forward_curves.len(), 1);
}

#[test]
fn test_commodity_swap_serde_roundtrip() {
    let swap = CommoditySwap::example().expect("example");
    let json = serde_json::to_string(&swap).expect("serialize");
    let deserialized: CommoditySwap = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(swap.id.as_str(), deserialized.id.as_str());
    assert_eq!(
        swap.underlying.underlying_ticker,
        deserialized.underlying.underlying_ticker
    );
    assert_eq!(swap.fixed_price, deserialized.fixed_price);
}

/// W-11: a floating-leg observation window that starts before the curve
/// base date must propagate the curve-lookup error rather than silently
/// substituting the curve spot for the pre-base days. Silently mixing spot
/// into the daily average would hide a misconfigured (too-short) curve.
#[test]
fn w11_floating_leg_propagates_curve_lookup_error_for_straddling_period() {
    // Curve base is well after the swap's first observation period, so the
    // first period's averaging window straddles the curve base.
    let curve_base = Date::from_calendar_date(2025, Month::March, 15).expect("date");
    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(curve_base)
        .knots([(0.0, 3.50), (1.0, 3.70)])
        .build()
        .expect("price curve");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(Date::from_calendar_date(2025, Month::January, 1).expect("date"))
        .knots([(0.0, 1.0), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    // Swap starts 2025-01-01; the first monthly period (Jan-Feb) is fully
    // before the curve base — but a period straddling the base exercises
    // the pre-base lookup inside the averaging loop.
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("W11-SWAP"))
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
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    // The period containing the curve base (March) straddles it: some
    // observation days precede the base. The lookup error must propagate.
    let result = swap.value(&market, as_of);
    assert!(
        result.is_err(),
        "a floating-leg observation window straddling the curve base must \
         propagate the curve-lookup error, not silently use spot; got {result:?}"
    );
}

/// W-11: the daily-averaged floating price must be computed with
/// compensated summation and remain correct over a long observation
/// window. With a flat curve the average equals the flat price exactly.
#[test]
fn w11_floating_leg_average_is_accurate_on_flat_curve() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    // Flat price curve: every business day observes the same price, so the
    // compensated average must equal that price to full precision.
    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 3.50), (2.0, 3.50)])
        .build()
        .expect("price curve");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("W11-FLAT-SWAP"))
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
        .start_date(as_of)
        .maturity(Date::from_calendar_date(2025, Month::December, 31).expect("date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("should build");

    // Flat curve ⇒ fixed price == floating average ⇒ NPV is exactly zero.
    let npv = swap.value(&market, as_of).expect("should price").amount();
    assert!(
        npv.abs() < 1e-6,
        "on a flat curve with fixed == flat price the swap NPV must be ~0, \
         got {npv}; a non-zero value indicates summation error in the \
         daily floating-leg average"
    );
}

// Supplied NG fixing history through the February 14 valuation date.
fn seasoned_fixings() -> Vec<(Date, f64)> {
    vec![
        (date!(2025 - 01 - 01), 3.50),
        (date!(2025 - 01 - 02), 3.50),
        (date!(2025 - 01 - 03), 3.50),
        (date!(2025 - 01 - 06), 3.50),
        (date!(2025 - 01 - 07), 3.50),
        (date!(2025 - 01 - 08), 3.50),
        (date!(2025 - 01 - 09), 3.50),
        (date!(2025 - 01 - 10), 3.50),
        (date!(2025 - 01 - 13), 3.50),
        (date!(2025 - 01 - 14), 3.50),
        (date!(2025 - 01 - 15), 3.50),
        (date!(2025 - 01 - 16), 3.50),
        (date!(2025 - 01 - 17), 3.50),
        (date!(2025 - 01 - 20), 3.50),
        (date!(2025 - 01 - 21), 3.50),
        (date!(2025 - 01 - 22), 3.50),
        (date!(2025 - 01 - 23), 3.50),
        (date!(2025 - 01 - 24), 3.50),
        (date!(2025 - 01 - 27), 3.50),
        (date!(2025 - 01 - 28), 3.50),
        (date!(2025 - 01 - 29), 3.50),
        (date!(2025 - 01 - 30), 3.50),
        (date!(2025 - 01 - 31), 3.50),
        (date!(2025 - 02 - 03), 3.50),
        (date!(2025 - 02 - 04), 3.50),
        (date!(2025 - 02 - 05), 3.50),
        (date!(2025 - 02 - 06), 3.50),
        (date!(2025 - 02 - 07), 3.50),
        (date!(2025 - 02 - 10), 3.50),
        (date!(2025 - 02 - 11), 3.50),
        (date!(2025 - 02 - 12), 3.50),
        (date!(2025 - 02 - 13), 3.50),
        (date!(2025 - 02 - 14), 3.50),
    ]
}

fn seasoned_swap(past_fixings: Vec<(Date, f64)>) -> finstack_quant_core::Result<CommoditySwap> {
    CommoditySwap::builder()
        .id(InstrumentId::new("SEASONED-SWAP"))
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
        .start_date(Date::from_calendar_date(2025, Month::January, 1).expect("date"))
        .maturity(Date::from_calendar_date(2025, Month::June, 30).expect("date"))
        .frequency(
            Tenor::new(1, finstack_quant_core::dates::TenorUnit::Months)
                .expect("valid tenor fixture"),
        )
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .past_fixings(past_fixings)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
}

/// past floating-leg observations read from the
/// realized-fixings store. With flat fixings equal to a flat curve and a
/// matching fixed price, the seasoned swap marks to ~0.
#[test]
fn m15_seasoned_swap_uses_realized_fixings() {
    // Mid-February valuation: the Jan 31 payment has settled; the live
    // Feb period straddles as_of and needs realized fixings.
    let as_of = Date::from_calendar_date(2025, Month::February, 14).expect("date");
    let swap = seasoned_swap(seasoned_fixings()).expect("valid seasoned swap");

    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 3.50), (2.0, 3.50)])
        .build()
        .expect("price curve");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    let npv = swap.value(&market, as_of).expect("should price").amount();
    assert!(
        npv.abs() < 1e-6,
        "flat fixings + flat curve at the fixed price must mark to ~0, got {npv}"
    );
}

/// a missing past fixing is an error naming the
/// missing date — never silently substituted with spot.
#[test]
fn m15_missing_past_fixing_errors() {
    let as_of = Date::from_calendar_date(2025, Month::February, 14).expect("date");
    let mut fixings = seasoned_fixings();
    fixings.retain(|(date, _)| *date != date!(2025 - 02 - 05));
    let swap = seasoned_swap(fixings).expect("valid seasoned swap");

    let price_curve = PriceCurve::builder("NG-SPOT-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 3.50), (2.0, 3.50)])
        .build()
        .expect("price curve");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    let err = swap
        .value(&market, as_of)
        .expect_err("missing past fixing must error");
    assert!(
        err.to_string().contains("2025-02-05"),
        "error should name the missing date, got: {err}"
    );
}

/// duplicate past fixing dates are rejected.
#[test]
fn m15_duplicate_fixing_errors() {
    let mut fixings = seasoned_fixings();
    fixings.push((date!(2025 - 02 - 05), 3.60));
    let err = seasoned_swap(fixings).expect_err("duplicate fixing must fail construction");
    assert!(
        err.to_string().contains("duplicate past fixing"),
        "error should mention the duplicate, got: {err}"
    );
}

#[test]
fn canonical_dependencies_include_discount_and_price_projection_curves() {
    let swap = CommoditySwap::example().expect("example");
    let deps = finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&swap)
        .expect("dependencies");

    assert_eq!(
        deps.curves.discount_curves.as_slice(),
        &[swap.discount_curve_id]
    );
    assert_eq!(
        deps.curves.forward_curves.as_slice(),
        &[swap.forward_curve_id]
    );
}

#[test]
fn sub_dollar_loglinear_delta_and_lag_validation() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("date");
    let end = Date::from_calendar_date(2025, Month::February, 28).expect("date");
    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("SUB-DOLLAR-SWAP"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "HH",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(1000.0)
        .fixed_price(0.45)
        .forward_curve_id(CurveId::new("SUB-FWD"))
        .side(PayReceive::Pay)
        .start_date(as_of)
        .maturity(end)
        .frequency(Tenor::monthly())
        .discount_curve_id(CurveId::new("USD-OIS"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .build()
        .expect("swap");

    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let sub_curve =
        finstack_quant_core::market_data::term_structures::PriceCurve::builder("SUB-FWD")
            .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 0.50), (1.0, 0.55)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .build()
            .expect("price curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(sub_curve)
        .expect("fwd");

    let res = swap
        .price_with_metrics(
            &market,
            as_of,
            &[finstack_quant_valuations_core::metrics::MetricId::Delta],
            Default::default(),
        )
        .expect("analytical delta works even for sub-$1 LogLinear curve");
    let delta = res
        .metric(finstack_quant_valuations_core::metrics::MetricId::Delta)
        .expect("delta");
    assert!(delta > 1900.0 && delta < 2000.0, "delta={delta}");

    let mut bad_lag = swap;
    bad_lag.index_lag_days = Some(-1);
    assert!(bad_lag.validate_invariants().is_err());
    bad_lag.index_lag_days = Some(3651);
    assert!(bad_lag.validate_invariants().is_err());
}

#[test]
fn raw_cashflow_schedule_excludes_settled_periods() {
    use finstack_quant_cashflows::CashflowScheduleSource;

    let mut swap = CommoditySwap::example().expect("example");
    swap.start_date = date!(2025 - 01 - 01);
    swap.maturity = date!(2025 - 04 - 01);
    swap.frequency = finstack_quant_core::dates::Tenor::monthly();
    swap.business_day_convention = BusinessDayConvention::Unadjusted;
    swap.calendar_id = Some("weekends_only".into());
    let as_of = date!(2025 - 02 - 15);
    let market = MarketContext::new()
        .insert(
            PriceCurve::builder(swap.forward_curve_id.as_str())
                .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
                .base_date(swap.start_date)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 5.0), (1.0, 5.0)])
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .build()
                .expect("price curve"),
        )
        .expect("insert price curve");
    // Provide fixing for elapsed January period so projection succeeds.
    let mut fixings = Vec::new();
    let mut d = swap.start_date;
    while d < as_of {
        fixings.push((d, 5.0));
        d += time::Duration::days(1);
    }
    swap.past_fixings = fixings;

    let sched = swap
        .raw_cashflow_schedule(&market, as_of)
        .expect("raw cashflow schedule");
    assert!(!sched.get_flows().is_empty());
    assert!(
        sched.get_flows().iter().all(|f| f.get_date() >= as_of),
        "raw_cashflow_schedule must exclude periods with payment_date < as_of"
    );
    assert!(
        sched
            .get_flows()
            .iter()
            .all(|f| f.get_kind() == CFKind::DerivativeSettlement),
        "CommoditySwap must emit one signed net DerivativeSettlement per period"
    );
}

#[test]
fn commodity_swap_per_period_quantities_separate_calendars_lag_and_include_end() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_valuations_core::instruments::PaymentDisposition;
    use finstack_quant_valuations_core::metrics::MetricId;

    // Missing both calendar_id and observation_calendar_id must fail validation.
    let mut missing_cal = CommoditySwap::example().expect("example");
    missing_cal.calendar_id = None;
    missing_cal.observation_calendar_id = None;
    assert!(missing_cal.validate_invariants().is_err());

    // COMMODITY-AVERAGE-SWAP independent calculation (adapted onto weekends_only):
    // Raw periods Jan 6–13 and Jan 13–16, 2025 (1W cadence with ShortBack stub),
    // 3-day calendar lookback, include_end = true, payment_lag_days = 1 ->
    // Payment dates: Jan 14 and Jan 17, 2025.
    // Period 1 (Q=1000): Jan 3, 6, 7, 8, 9 (5 weekdays) averaging 71.0; DF(Jan 14) = 0.999.
    // Period 2 stub (Q=250): Jan 10 (fixed 70) and Jan 13 (projected 80), avg = 75.0; DF(Jan 17) = 0.997.
    // Pay-fixed at K=70: PV = 1000*(71-70)*0.999 + 250*(75-70)*0.997 = 999 + 1246.25 = 2,245.25.
    let as_of = date!(2025 - 01 - 13);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0 / 365.0, 0.999),
            (4.0 / 365.0, 0.997),
            (1.0, 0.95),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let fwd = PriceCurve::builder("WTI-AVG")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 80.0), (1.0, 80.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd");

    let mut swap = CommoditySwap::builder()
        .id(InstrumentId::new("WTI-STUB-SWAP"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .quantity(1_000.0)
        .period_quantities_opt(Some(vec![1_000.0, 250.0]))
        .fixed_price(70.0)
        .forward_curve_id(CurveId::new("WTI-AVG"))
        .side(PayReceive::Pay)
        .start_date(date!(2025 - 01 - 06))
        .maturity(date!(2025 - 01 - 16))
        .frequency(Tenor::weekly())
        .calendar_id_opt(Some("gblo".into()))
        .observation_calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(BusinessDayConvention::Following)
        .payment_lag_days(1)
        .include_end(true)
        .index_lag_days_opt(Some(3))
        .past_fixings(vec![
            (date!(2025 - 01 - 03), 68.0),
            (date!(2025 - 01 - 06), 70.0),
            (date!(2025 - 01 - 07), 71.0),
            (date!(2025 - 01 - 08), 72.0),
            (date!(2025 - 01 - 09), 74.0),
            (date!(2025 - 01 - 10), 70.0),
        ])
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("stub swap");

    let pv = swap.value(&market, as_of).expect("stub pv").amount();
    assert!((pv - 2_245.25).abs() < 1e-8, "pv={pv}");

    let sched = swap.raw_cashflow_schedule(&market, as_of).expect("sched");
    assert_eq!(
        sched.get_meta().representation,
        CashflowRepresentation::Projected
    );
    assert_eq!(sched.get_flows().len(), 2);
    assert_eq!(sched.get_flows()[0].get_date(), date!(2025 - 01 - 14));
    assert!((sched.get_flows()[0].get_amount().amount() - 1_000.0).abs() < 1e-8);
    assert_eq!(sched.get_flows()[1].get_date(), date!(2025 - 01 - 17));
    assert!((sched.get_flows()[1].get_amount().amount() - 1_250.0).abs() < 1e-8);

    // Same-day publication of Jan 13 fixing at 78 replaces projection ->
    // Period 2 avg = 74 -> net = 1,000 -> PV = 999 + 997 = 1,996.00, delta = 0, Contractual!
    swap.past_fixings.push((date!(2025 - 01 - 13), 78.0));
    let fixed_res = swap
        .price_with_metrics(&market, as_of, &[MetricId::Delta], Default::default())
        .expect("fully fixed");
    assert!((fixed_res.value.amount() - 1_996.0).abs() < 1e-8);
    assert_eq!(fixed_res.metric(MetricId::Delta).expect("delta"), 0.0);
    let fixed_sched = swap
        .raw_cashflow_schedule(&MarketContext::new(), as_of)
        .expect("fully fixed needs no price curve");
    assert_eq!(
        fixed_sched.get_meta().representation,
        CashflowRepresentation::Contractual
    );

    // Discharging period 1 leaves only period 2.
    swap.payment_dispositions = vec![(date!(2025 - 01 - 14), PaymentDisposition::Discharged)];
    assert!(
        (swap
            .value(&market, date!(2025 - 01 - 14))
            .expect("after discharge")
            .amount()
            - 997.0)
            .abs()
            < 2.0
    );

    // Explicit include_end = false excludes Jan 13 from period 2 -> only Jan 10 (70.0) -> period 2 net = 0.
    swap.payment_dispositions.clear();
    swap.include_end = false;
    assert!((swap.value(&market, as_of).expect("exclude end").amount() - 999.0).abs() < 1e-8);
}
