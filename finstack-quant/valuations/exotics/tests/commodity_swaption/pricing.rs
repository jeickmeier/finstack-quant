//! Commodity swaption contract validation, price parity, and Greeks.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_swap::CommoditySwap;
use finstack_quant_valuations_exotics::commodity::commodity_swaption::{
    CommoditySwaption, CommoditySwaptionBuilder,
};

// Validation tests

fn base_swaption_builder() -> CommoditySwaptionBuilder {
    use finstack_quant_core::dates::TenorUnit;
    CommoditySwaption::builder()
        .id(InstrumentId::new("NG-SWAPTION-VALID"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .expiry(Date::from_calendar_date(2025, time::Month::June, 15).expect("valid date"))
        .underlying_start_date(
            Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date"),
        )
        .underlying_maturity(
            Date::from_calendar_date(2026, time::Month::June, 30).expect("valid date"),
        )
        .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .fixed_price(3.50)
        .quantity(10_000.0)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
}

#[test]
fn validation_valid_swaption_builds_ok() {
    assert!(base_swaption_builder().build().is_ok());
}

#[test]
fn validation_rejects_swap_start_after_swap_end() {
    // underlying_start_date == underlying_maturity: invalid
    let result = base_swaption_builder()
        .underlying_start_date(
            Date::from_calendar_date(2026, time::Month::June, 30).expect("valid date"),
        )
        .underlying_maturity(
            Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date"),
        )
        .build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject underlying_start_date > underlying_maturity"
    );
}

#[test]
fn validation_rejects_swap_start_equal_swap_end() {
    let same_date = Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date");
    let result = base_swaption_builder()
        .underlying_start_date(same_date)
        .underlying_maturity(same_date)
        .build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject underlying_start_date == underlying_maturity"
    );
}

#[test]
fn validation_rejects_expiry_after_swap_start() {
    // expiry > underlying_start_date: invalid
    let result = base_swaption_builder()
        .expiry(Date::from_calendar_date(2025, time::Month::August, 1).expect("valid date"))
        .underlying_start_date(
            Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date"),
        )
        .build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject expiry > underlying_start_date"
    );
}

#[test]
fn validation_accepts_expiry_equal_swap_start() {
    // expiry == underlying_start_date is allowed (option expires exactly when swap starts)
    let same_date = Date::from_calendar_date(2025, time::Month::July, 1).expect("valid date");
    let result = base_swaption_builder()
        .expiry(same_date)
        .underlying_start_date(same_date)
        .build();
    assert!(
        result.is_ok(),
        "CommoditySwaption must allow expiry == underlying_start_date"
    );
}

#[test]
fn validation_rejects_zero_notional() {
    let result = base_swaption_builder().quantity(0.0).build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject zero quantity"
    );
}

#[test]
fn validation_rejects_negative_notional() {
    let result = base_swaption_builder().quantity(-1000.0).build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject negative quantity"
    );
}

#[test]
fn validation_rejects_nan_fixed_price() {
    let result = base_swaption_builder().fixed_price(f64::NAN).build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject NaN fixed_price"
    );
}

#[test]
fn validation_rejects_inf_fixed_price() {
    let result = base_swaption_builder().fixed_price(f64::INFINITY).build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject infinite fixed_price"
    );
}

#[test]
fn validation_rejects_negative_fixed_price_for_black76() {
    // This instrument is priced with Black-76, whose strike domain is
    // strictly positive. Spread options use a separate instrument/model.
    let result = base_swaption_builder().fixed_price(-1.0).build();
    assert!(
        result.is_err(),
        "CommoditySwaption must reject negative fixed_price"
    );
}

#[test]
fn validation_rejects_zero_frequency_count() {
    assert!(Tenor::new(0, finstack_quant_core::dates::TenorUnit::Months).is_err());
}

#[test]
fn test_commodity_swaption_example() {
    let swaption = CommoditySwaption::example().expect("example");
    assert_eq!(swaption.id.as_str(), "NG-SWAPTION-2025");
    assert_eq!(swaption.underlying.underlying_ticker, "NG");
}

#[test]
fn test_commodity_swaption_instrument_trait() {
    let swaption = CommoditySwaption::example().expect("example");
    assert_eq!(swaption.id(), "NG-SWAPTION-2025");
    assert_eq!(
        swaption.key(),
        finstack_quant_valuations_core::pricer::InstrumentType::CommoditySwaption
    );
}

#[test]
fn test_commodity_swaption_market_dependencies() {
    let swaption = CommoditySwaption::example().expect("example");
    let deps = swaption
        .market_dependencies()
        .expect("market_dependencies")
        .curves;
    assert_eq!(deps.discount_curves.len(), 1);
    assert_eq!(deps.forward_curves.len(), 1);
}

#[test]
fn test_commodity_swaption_serde_roundtrip() {
    let swaption = CommoditySwaption::example().expect("example");
    let json = serde_json::to_string(&swaption).expect("serialize");
    let deserialized: CommoditySwaption = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(swaption.id.as_str(), deserialized.id.as_str());
    assert_eq!(
        swaption.underlying.underlying_ticker,
        deserialized.underlying.underlying_ticker
    );
    assert_eq!(swaption.fixed_price, deserialized.fixed_price);
}

/// W-02 / M-commodity-averaging: `forward_swap_rate` must use the
/// **period-average** forward over each half-open settlement window —
/// the same business-day average the underlying floating leg settles on
/// — not a single end-of-period (payment-date) print. On a sloped
/// (contango) forward curve the payment-date forward exceeds the period
/// average by ~half a period of carry, so sampling the payment date
/// biases the swap rate upward.
///
/// This test builds a steep linear contango curve and asserts the
/// computed forward swap rate equals an independently reconstructed
/// annuity-weighted average of business-day period averages — and that
/// it differs measurably from the payment-date-sampled average the
/// pre-fix code produced.
#[test]
fn w02_forward_swap_rate_uses_period_average_not_payment_date() {
    use finstack_quant_core::dates::TenorUnit;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use time::Month;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    // Steep linear contango: price rises ~1.0/yr. Midpoint vs payment-date
    // forwards then differ by ~half a period of carry.
    let price_curve = PriceCurve::builder("NG-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 3.00), (0.5, 3.50), (1.0, 4.00), (2.0, 5.00)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .build()
        .expect("price curve");

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    let swaption = CommoditySwaption::builder()
        .id(InstrumentId::new("NG-SWAPTION-W02"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .expiry(Date::from_calendar_date(2025, Month::June, 1).expect("valid date"))
        .underlying_start_date(Date::from_calendar_date(2025, Month::July, 1).expect("valid date"))
        .underlying_maturity(Date::from_calendar_date(2026, Month::July, 1).expect("valid date"))
        .swap_frequency(Tenor::new(3, TenorUnit::Months).expect("valid tenor fixture"))
        .fixed_price(4.0)
        .quantity(10000.0)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
        .build()
        .expect("swaption");

    let actual = swaption
        .forward_swap_rate(&market, as_of)
        .expect("forward swap rate");

    // Re-derive the expected payment-date-weighted average and the buggy
    // midpoint-weighted average independently.
    let schedule = swaption.swap_payment_schedule().expect("schedule");
    let pc = market.get_price_curve("NG-FORWARD").expect("price curve");
    let day_count = market.get_discount("USD-OIS").expect("discount");

    let is_weekday = |d: Date| -> bool {
        let wd = d.weekday();
        wd != time::Weekday::Saturday && wd != time::Weekday::Sunday
    };

    let last_pay = *schedule.last().expect("non-empty schedule");
    let mut prev = swaption.underlying_start_date;
    let mut avg_weighted = 0.0;
    let mut pay_weighted = 0.0;
    let mut weight_total = 0.0;
    for &pay in &schedule {
        // Annuity weight is DF only (B3): the underlying swap pays
        // quantity × price per period with no year-fraction accrual.
        let weight = day_count.df_between_dates(as_of, pay).expect("df");
        let fwd_pay = pc.price_on_date(pay).expect("fwd at payment date");

        // Independent business-day average over the half-open window
        // [prev, pay), with the final period also observing `pay`.
        let mut sum = 0.0;
        let mut count = 0u64;
        let mut cur = prev;
        while cur < pay {
            if is_weekday(cur) {
                sum += pc.price_on_date(cur).expect("fwd inside window");
                count += 1;
            }
            cur += time::Duration::days(1);
        }
        if pay == last_pay && is_weekday(pay) {
            sum += fwd_pay;
            count += 1;
        }
        let fwd_avg = sum / count as f64;

        avg_weighted += fwd_avg * weight;
        pay_weighted += fwd_pay * weight;
        weight_total += weight;
        prev = pay;
    }
    let expected_average = avg_weighted / weight_total;
    let buggy_payment_date = pay_weighted / weight_total;

    assert!(
        (actual - expected_average).abs() < 1e-10,
        "forward_swap_rate {actual} must equal the period-average-weighted \
         rate {expected_average}"
    );
    // Sanity: contango means the payment-date print exceeds the period
    // average, so the fix changes the result measurably.
    assert!(
        (expected_average - buggy_payment_date).abs() > 1e-3,
        "test setup is degenerate: period-average ({expected_average}) and \
         payment-date ({buggy_payment_date}) rates must differ on a sloped curve"
    );
    assert!(
        (actual - buggy_payment_date).abs() > 1e-3,
        "forward_swap_rate {actual} must NOT equal the payment-date-\
         sampled average {buggy_payment_date}"
    );
}

/// Par consistency with the underlying swap: at zero vol, an ITM call
/// swaption (right to pay fixed) on a sloped curve must price to the PV
/// of the underlying pay-fixed swap, because both now settle on the
/// same half-open business-day period averages. Mismatched averaging
/// conventions (payment-date sampling vs period averages, or closed vs
/// half-open windows) break this identity on a sloped curve.
#[test]
fn zero_vol_itm_swaption_matches_underlying_swap_pv_on_sloped_curve() {
    use finstack_quant_core::dates::TenorUnit;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use time::Month;

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    // Sloped contango curve so averaging conventions matter.
    let price_curve = PriceCurve::builder("NG-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 3.00), (1.0, 4.00), (2.0, 5.00)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .build()
        .expect("price curve");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve");

    let swap_start = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
    let swap_end = Date::from_calendar_date(2026, Month::July, 1).expect("valid date");
    let strike = 2.0; // deep ITM for a call (pay-fixed) in contango

    let mut swaption = CommoditySwaption::builder()
        .id(InstrumentId::new("NG-SWAPTION-PAR"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .expiry(Date::from_calendar_date(2025, Month::June, 1).expect("valid date"))
        .underlying_start_date(swap_start)
        .underlying_maturity(swap_end)
        .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .fixed_price(strike)
        .quantity(10_000.0)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
        .build()
        .expect("swaption");
    swaption
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);

    let swaption_pv = swaption
        .value(&market, as_of)
        .expect("swaption pricing")
        .amount();

    // Underlying pay-fixed swap with the same schedule parameters.
    let swap = CommoditySwap::builder()
        .id(InstrumentId::new("NG-SWAP-PAR"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .quantity(10_000.0)
        .fixed_price(strike)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
        .start_date(swap_start)
        .maturity(swap_end)
        .frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("swap");
    let swap_pv = swap.value(&market, as_of).expect("swap pricing").amount();

    let rel = (swaption_pv - swap_pv).abs() / swap_pv.abs();
    assert!(
        rel < 1e-6,
        "zero-vol ITM swaption PV ({swaption_pv}) must match the \
         underlying swap PV ({swap_pv}); rel err {rel}"
    );
}

// Black-76 pricing behavior tests

fn date(year: i32, month: u8, day: u8) -> Date {
    use time::Month;
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn flat_vol_surface(id: &str, vol: f64) -> finstack_quant_core::market_data::surfaces::VolSurface {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [2.0, 3.0, 3.5, 4.0, 5.0];
    let mut builder = VolSurface::builder(id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in &expiries {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    builder.build().expect("vol surface should build in tests")
}

fn build_market(as_of: Date, flat_fwd: f64, vol: f64, rate: f64) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, (-rate * 5.0).exp())])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let price_curve = PriceCurve::builder("NG-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, flat_fwd), (2.0, flat_fwd)])
        .build()
        .expect("price curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface("NG-VOL", vol))
}

fn base_swaption(option_type: OptionType, fixed_price: f64) -> CommoditySwaption {
    use finstack_quant_core::dates::TenorUnit;

    CommoditySwaption::builder()
        .id(InstrumentId::new("TEST-SWAPTION"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "NG",
            "MMBTU",
            Currency::USD,
        ))
        .option_type(option_type)
        .expiry(date(2025, 6, 15))
        .underlying_start_date(date(2025, 7, 1))
        .underlying_maturity(date(2026, 6, 30))
        .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture"))
        .fixed_price(fixed_price)
        .quantity(10000.0)
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
        .day_count(DayCount::Act365F)
        .build()
        .expect("should build")
}

#[test]
fn signed_forwards_return_validation_errors_for_pv_and_all_greeks() {
    let as_of = date(2025, 1, 2);
    let swaption = base_swaption(OptionType::Call, 3.5);

    for forward in [-1.0, 0.0] {
        let market = build_market(as_of, forward, 0.30, 0.05);
        let assert_validation = |result: finstack_quant_core::Result<()>| {
            let err = result.expect_err("signed Black-76 forward must be rejected");
            assert!(
                matches!(err, finstack_quant_core::Error::Validation(_)),
                "expected typed Validation error, got {err}"
            );
            assert!(err.to_string().contains("forward"));
        };

        assert_validation(swaption.base_value(&market, as_of).map(|_| ()));
        for greek in [
            finstack_quant_valuations_core::instruments::OptionGreekKind::Delta,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Gamma,
            finstack_quant_valuations_core::instruments::OptionGreekKind::Vega,
        ] {
            assert_validation(
                <CommoditySwaption as finstack_quant_valuations_core::instruments::OptionGreeksProvider>::option_greeks(
                    &swaption,
                    &market,
                    as_of,
                    &finstack_quant_valuations_core::instruments::OptionGreeksRequest {
                        greek,
                        bumps: Default::default(),
                        base_pv: None,
                    },
                )
                .map(|_| ()),
            );
        }
    }
}

#[test]
fn test_atm_swaption_price_positive() {
    let as_of = date(2025, 1, 2);
    let fwd = 3.50;
    let market = build_market(as_of, fwd, 0.30, 0.05);

    // ATM: fixed_price = forward
    let swaption = base_swaption(OptionType::Call, fwd);
    let pv = swaption
        .base_value(&market, as_of)
        .expect("pricing should succeed");

    assert!(
        pv.amount() > 0.0,
        "ATM swaption should have positive value, got {}",
        pv.amount()
    );
}

#[test]
fn test_deep_itm_call_approaches_intrinsic() {
    let as_of = date(2025, 1, 2);
    let fwd = 5.00;
    let market = build_market(as_of, fwd, 0.30, 0.05);

    // Deep ITM call: strike << forward
    let swaption = base_swaption(OptionType::Call, 2.00);

    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed");

    // Compute intrinsic ~ annuity * (F - K) * quantity
    let annuity = swaption.annuity(&market, as_of).expect("annuity");
    let intrinsic = (fwd - 2.00) * annuity * swaption.quantity;

    assert!(
        pv.amount() >= intrinsic * 0.95,
        "Deep ITM call PV ({}) should be near intrinsic ({})",
        pv.amount(),
        intrinsic
    );
}

#[test]
fn test_put_call_parity() {
    // Put-call parity: C - P = annuity * (F - K) * quantity
    let as_of = date(2025, 1, 2);
    let fwd = 3.50;
    let strike = 3.30;
    let market = build_market(as_of, fwd, 0.30, 0.05);

    let call = base_swaption(OptionType::Call, strike);
    let put = base_swaption(OptionType::Put, strike);

    let call_pv = call
        .value(&market, as_of)
        .expect("call pricing should succeed")
        .amount();
    let put_pv = put
        .value(&market, as_of)
        .expect("put pricing should succeed")
        .amount();

    let annuity = call.annuity(&market, as_of).expect("annuity");
    let forward = call.forward_swap_rate(&market, as_of).expect("forward");
    let parity_rhs = annuity * (forward - strike) * call.quantity;

    let diff = (call_pv - put_pv) - parity_rhs;
    assert!(
        diff.abs() < 1.0,
        "Put-call parity violated: C-P={}, annuity*(F-K)*N={}, diff={}",
        call_pv - put_pv,
        parity_rhs,
        diff
    );
}

#[test]
fn test_zero_vol_gives_intrinsic() {
    let as_of = date(2025, 1, 2);
    let fwd = 4.00;
    let strike = 3.50;

    // Use pricing override for zero vol to bypass vol surface
    let mut swaption = base_swaption(OptionType::Call, strike);
    swaption
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);

    let market = build_market(as_of, fwd, 0.30, 0.05);

    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed");

    let annuity = swaption.annuity(&market, as_of).expect("annuity");
    let forward = swaption.forward_swap_rate(&market, as_of).expect("forward");
    let expected_intrinsic = (forward - strike).max(0.0) * annuity * swaption.quantity;

    assert!(
        (pv.amount() - expected_intrinsic).abs() < 0.01,
        "Zero vol call should equal intrinsic: got {}, expected {}",
        pv.amount(),
        expected_intrinsic
    );
}

#[test]
fn test_zero_vol_otm_gives_zero() {
    let as_of = date(2025, 1, 2);
    let fwd = 3.00;
    let strike = 4.00;

    let mut swaption = base_swaption(OptionType::Call, strike);
    swaption
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);

    let market = build_market(as_of, fwd, 0.30, 0.05);

    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed");

    assert!(
        pv.amount().abs() < 0.01,
        "OTM call with zero vol should be ~0, got {}",
        pv.amount()
    );
}

/// The swaption annuity must be consistent with its own underlying.
/// A `CommoditySwap` pays `quantity × price` per period with no
/// year-fraction accrual, so a zero-vol ITM call swaption on a flat
/// forward curve must equal `quantity × (F − K) × Σ DF_i` — computed here
/// independently from the discount curve. The pre-fix `Σ DF·τ` annuity
/// understated a monthly-settling swaption ~12×.
#[test]
fn b3_zero_vol_itm_swaption_matches_underlying_swap_pv() {
    let as_of = date(2025, 1, 2);
    let fwd = 4.00;
    let strike = 3.50;

    // Monthly settlement (τ ≈ 1/12) makes the old mis-scaling ~12×.
    let mut swaption = base_swaption(OptionType::Call, strike);
    swaption
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);

    let market = build_market(as_of, fwd, 0.30, 0.05);
    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed")
        .amount();

    // Independent reference: per-period payoff quantity × (F − K),
    // discounted to each payment date — exactly what the underlying
    // CommoditySwap would pay if exercised.
    let day_count = market.get_discount("USD-OIS").expect("discount");
    let schedule = swaption.swap_payment_schedule().expect("schedule");
    let sum_df: f64 = schedule
        .iter()
        .map(|&d| day_count.df_between_dates(as_of, d).expect("df"))
        .sum();
    let expected = swaption.quantity * (fwd - strike) * sum_df;

    let rel = (pv - expected).abs() / expected;
    assert!(
        rel < 1e-10,
        "zero-vol ITM swaption PV ({pv}) must equal the underlying swap \
         payoff PV ({expected}); rel err {rel}"
    );
    // Guard against the old Σ DF·τ annuity (~12× smaller for monthly).
    assert!(
        pv > expected * 0.5,
        "swaption PV ({pv}) shows the Σ DF·τ mis-scaling vs ({expected})"
    );
}

#[test]
fn low_vol_analytical_greeks_succeed() {
    let as_of = date(2025, 1, 2);
    let swaption = base_swaption(OptionType::Call, 3.50);
    let market = build_market(as_of, 3.55, 0.005, 0.05);
    let metrics = [
        finstack_quant_valuations_core::metrics::MetricId::Delta,
        finstack_quant_valuations_core::metrics::MetricId::Gamma,
        finstack_quant_valuations_core::metrics::MetricId::Vega,
    ];
    let res = swaption
        .price_with_metrics(&market, as_of, &metrics, Default::default())
        .expect("low-vol swaption Greeks must succeed");
    for id in metrics {
        let val = res.metric(id.clone()).expect("metric");
        assert!(val.is_finite(), "{id:?} not finite: {val}");
    }
}
