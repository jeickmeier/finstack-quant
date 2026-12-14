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
    use time::macros::date;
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
                    (121.0 / 365.0, 0.0),
                    (122.0 / 365.0, 1000.0),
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
    assert_eq!(
        final_flow
            .get_accrual()
            .as_ref()
            .expect("accrual")
            .get_end(),
        maturity
    );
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
        .attributes(Attributes::new())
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
    // When fixed price equals expected floating average, NPV should be ~0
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
        .build()
        .expect("should build");

    let npv = swap.value(&market, as_of).expect("should price");

    // In contango (forward > spot), pay-fixed should receive more on floating leg
    // So NPV should be slightly positive
    assert!(
        npv.amount() > 0.0,
        "Pay-fixed swap in contango should have positive NPV, got {}",
        npv.amount()
    );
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
        .build()
        .expect("should build");

    let pay_npv = pay_fixed.value(&market, as_of).expect("should price");
    let recv_npv = receive_fixed.value(&market, as_of).expect("should price");

    // Offsetting swaps should net to zero
    let net = pay_npv.amount() + recv_npv.amount();
    assert!(
        net.abs() < 1e-10,
        "Pay + Receive NPV should sum to 0, got {}",
        net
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
        .build()
        .expect("should build");

    let flows = swap
        .dated_cashflows(&market, as_of)
        .expect("should get flows");
    let schedule = swap
        .cashflow_schedule(&market, as_of)
        .expect("classified schedule");
    assert_eq!(
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Fixed)
            .count(),
        3
    );
    assert_eq!(
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Floating)
            .count(),
        3
    );
    assert!(
        schedule
            .get_flows()
            .iter()
            .all(|flow| flow.get_accrual().is_some())
    );

    // The canonical contractual schedule emits both fixed and floating legs.
    assert_eq!(
        flows.len(),
        6,
        "Expected fixed and floating rows for 3 payments"
    );

    let mut net_by_date = std::collections::BTreeMap::new();
    for (date, cf) in &flows {
        *net_by_date.entry(*date).or_insert(0.0) += cf.amount();
    }
    assert_eq!(net_by_date.len(), 3, "Expected 3 monthly payment dates");

    // Net cashflows should still be positive in contango (floating > fixed).
    for (date, net) in net_by_date {
        assert!(
            net > 0.0,
            "Net cashflow on {} should be positive in contango, got {}",
            date,
            net
        );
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

/// Helper: every business day (weekend-filtered) in `[start, end]`.
fn business_days(start: Date, end: Date) -> Vec<Date> {
    let mut days = Vec::new();
    let mut current = start;
    while current <= end {
        let wd = current.weekday();
        if wd != time::Weekday::Saturday && wd != time::Weekday::Sunday {
            days.push(current);
        }
        current += time::Duration::days(1);
    }
    days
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
        .past_fixings(past_fixings)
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
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    let fixings: Vec<(Date, f64)> = business_days(start, as_of)
        .into_iter()
        .map(|d| (d, 3.50))
        .collect();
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
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    // Drop one mid-window business day from the fixings.
    let missing = Date::from_calendar_date(2025, Month::February, 5).expect("date");
    let fixings: Vec<(Date, f64)> = business_days(start, as_of)
        .into_iter()
        .filter(|d| *d != missing)
        .map(|d| (d, 3.50))
        .collect();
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
    let as_of = Date::from_calendar_date(2025, Month::February, 14).expect("date");
    let start = Date::from_calendar_date(2025, Month::January, 1).expect("date");

    let mut fixings: Vec<(Date, f64)> = business_days(start, as_of)
        .into_iter()
        .map(|d| (d, 3.50))
        .collect();
    fixings.push((
        Date::from_calendar_date(2025, Month::February, 5).expect("date"),
        3.60,
    ));
    let err = seasoned_swap(fixings).expect_err("duplicate fixing must fail construction");
    assert!(
        err.to_string().contains("duplicate past fixing"),
        "error should mention the duplicate, got: {err}"
    );
}

#[test]
fn test_commodity_swap_cashflow_provider_emits_both_legs() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let market = test_market(as_of);
    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("PROVIDER-TEST"))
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
        .build()
        .expect("should build");

    let flows = swap
        .dated_cashflows(&market, as_of)
        .expect("commodity swap contractual schedule should build");

    assert_eq!(
        flows.len(),
        6,
        "three payments should emit fixed and floating rows"
    );
    assert_eq!(
        flows
            .iter()
            .filter(|(_, money)| money.amount() < 0.0)
            .count(),
        3
    );
    assert_eq!(
        flows
            .iter()
            .filter(|(_, money)| money.amount() > 0.0)
            .count(),
        3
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
