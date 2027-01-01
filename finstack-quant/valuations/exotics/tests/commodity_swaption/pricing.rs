//! Commodity swaption contract validation, price parity, and Greeks.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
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
        .calendar_id_opt(Some("weekends_only".into()))
        .day_count(DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
}

#[test]
fn validation_valid_swaption_builds_ok() {
    assert!(
        base_swaption_builder()
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing
            )
            .position(finstack_quant_valuations_core::instruments::Position::Long)
            .build()
            .is_ok()
    );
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
        .calendar_id_opt(Some("weekends_only".into()))
        .day_count(DayCount::Act365F)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("swaption");

    let actual = swaption
        .forward_swap_rate(&market, as_of)
        .expect("forward swap rate");

    // Offline Act/365F calculation with quarterly DFs from the two-year
    // 0.94 zero and weekday averages, including the last day of the swap.
    let expected_average = 3.993_893_284_570_844;
    let buggy_payment_date = 4.120_204_175_867_323;

    assert!(
        (actual - expected_average).abs() < 1e-10,
        "forward_swap_rate {actual} must equal the period-average-weighted \
         rate {expected_average}"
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
        .expect("insert market curve")
        .insert_surface(flat_vol_surface("NG-VOL", 0.0));

    let swap_start = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
    let swap_end = Date::from_calendar_date(2026, Month::July, 1).expect("valid date");
    let strike = 2.0; // deep ITM for a call (pay-fixed) in contango

    let swaption = CommoditySwaption::builder()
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
        .calendar_id_opt(Some("weekends_only".into()))
        .day_count(DayCount::Act365F)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("swaption");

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
        .calendar_id_opt(Some("weekends_only".into()))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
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

    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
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
        .calendar_id_opt(Some("weekends_only".into()))
        .day_count(DayCount::Act365F)
        .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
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

    // Offline Black-76, 164 days ACT/365F, twelve monthly deliveries at
    // a continuous 5% discount rate. Compare the full premium in USD.
    assert!(
        (swaption.annuity(&market, as_of).expect("annuity") - 11.395091435014988).abs() < 1e-10
    );
    assert!(
        (pv.amount() - 341_852.780_957_308_4).abs() < 1e-6,
        "Deep ITM call PV was {}",
        pv.amount()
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

    // Offline Black-76 USD premiums at 164/365 years with monthly payment
    // weights. Split the dollar of combined parity tolerance equally.
    assert!((call.annuity(&market, as_of).expect("annuity") - 11.395091435014988).abs() < 1e-10);
    assert!((call.forward_swap_rate(&market, as_of).expect("forward") - 3.5).abs() < 1e-10);
    assert!((call_pv - 43_738.420_562_701_554).abs() < 0.5);
    assert!((put_pv - 20_948.237_692_671_56).abs() < 0.5);
}

#[test]
fn test_zero_vol_gives_intrinsic() {
    let as_of = date(2025, 1, 2);
    let fwd = 4.00;
    let strike = 3.50;

    let swaption = base_swaption(OptionType::Call, strike);
    let market = build_market(as_of, fwd, 0.0, 0.05);

    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed");

    // Twelve USD 5,000 payments at 5% continuously compounded.
    assert!(
        (swaption.annuity(&market, as_of).expect("annuity") - 11.395091435014988).abs() < 1e-10
    );
    assert!((swaption.forward_swap_rate(&market, as_of).expect("forward") - 4.0).abs() < 1e-10);
    let expected_intrinsic = 56_975.457_175_074_94;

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

    let swaption = base_swaption(OptionType::Call, strike);
    let market = build_market(as_of, fwd, 0.0, 0.05);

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
/// forward curve must equal the discounted monthly fixed spread. The
/// pre-fix annuity included accrual fractions and
/// understated a monthly-settling swaption ~12×.
#[test]
fn b3_zero_vol_itm_swaption_matches_underlying_swap_pv() {
    let as_of = date(2025, 1, 2);
    let fwd = 4.00;
    let strike = 3.50;

    // Monthly settlement (τ ≈ 1/12) makes the old mis-scaling ~12×.
    let swaption = base_swaption(OptionType::Call, strike);
    let market = build_market(as_of, fwd, 0.0, 0.05);
    let pv = swaption
        .value(&market, as_of)
        .expect("pricing should succeed")
        .amount();

    // Independent USD PV of the monthly spread payments, August 1
    // through June 30, with Act/365F discounting at 5%.
    let expected = 56_975.457_175_074_94;

    let rel = (pv - expected).abs() / expected;
    assert!(
        rel < 1e-10,
        "zero-vol ITM swaption PV ({pv}) must equal the underlying swap \
         payoff PV ({expected}); rel err {rel}"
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

#[test]
fn commodity_swaption_per_period_quantities_lookback_cash_closeout_and_position() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::{BusinessDayConvention, TenorUnit};
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
    use finstack_quant_valuations_exotics::commodity::commodity_swaption::{
        CommoditySwaptionExercise, CommoditySwaptionSettlement,
    };

    // COMMODITY-SWAPTION independent calculation #1:
    // 2 periods with quantities [1000, 250], projected averages [64, 92], DFs [0.99, 0.95]:
    //   A = 1,227.50, F = 69.4175152749.
    //   At K=70, vol=0.32, T=0.75 (270/360):
    //   Payer (Call) PV = 9,076.75595424, Receiver (Put) PV = 9,791.75595424 (diff = -715.00).
    let as_of = date(2025, 1, 1);
    let expiry = as_of + time::Duration::days(270);
    let start = date(2025, 10, 1);
    let mid = date(2025, 11, 1);
    let maturity = date(2025, 12, 1);
    let t_p1 = (mid - as_of).whole_days() as f64 / 365.0;
    let t_p2 = (maturity - as_of).whole_days() as f64 / 365.0;
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (t_p1, 0.99), (t_p2, 0.95), (2.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let fwd = PriceCurve::builder("NG-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 64.0),
            (
                (mid - time::Duration::days(1) - as_of).whole_days() as f64 / 365.0,
                64.0,
            ),
            (t_p1, 92.0),
            (2.0, 92.0),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd");

    let mut payer = CommoditySwaption::builder()
        .id(InstrumentId::new("SWAPTION-PER-PERIOD"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "WTI",
            "BBL",
            Currency::USD,
        ))
        .option_type(OptionType::Call)
        .position(Position::Long)
        .expiry(expiry)
        .underlying_start_date(start)
        .underlying_maturity(maturity)
        .swap_frequency(Tenor::new(1, TenorUnit::Months).expect("1m"))
        .fixed_price(70.0)
        .quantity(1_000.0)
        .period_quantities_opt(Some(vec![1_000.0, 250.0]))
        .forward_curve_id(CurveId::new("NG-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("NG-VOL"))
        .calendar_id_opt(Some("weekends_only".into()))
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .day_count(DayCount::Act360)
        .build()
        .expect("payer");
    payer
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.32);

    assert!((payer.quantity_weighted_annuity(&market, as_of).expect("A") - 1_227.50).abs() < 1e-10);
    assert!(
        (payer.forward_swap_rate(&market, as_of).expect("F") - 69.417_515_274_949_1).abs() < 1e-9
    );
    let payer_pv = payer.value(&market, as_of).expect("payer pv").amount();
    assert!(
        (payer_pv - 9_076.755_954_24).abs() < 1e-5,
        "payer_pv={payer_pv}"
    );

    let mut receiver = payer.clone();
    receiver.option_type = OptionType::Put;
    let receiver_pv = receiver
        .value(&market, as_of)
        .expect("receiver pv")
        .amount();
    assert!(
        (receiver_pv - 9_791.755_954_24).abs() < 1e-5,
        "receiver_pv={receiver_pv}"
    );
    assert!((payer_pv - receiver_pv + 715.0).abs() < 1e-8);

    // Short holder flips sign.
    let mut short_payer = payer.clone();
    short_payer.position = Position::Short;
    assert!((short_payer.value(&market, as_of).expect("short").amount() + payer_pv).abs() < 1e-8);

    // Lookback putting first observation before expiry must be rejected.
    let mut bad_lag = payer.clone();
    bad_lag.index_lag_days = Some(10); // Oct 1 - 10d = Sep 21 < Sep 28 expiry
    assert!(bad_lag.validate().is_err());

    // Cash closeout with observed exercise and separate payment_date:
    // Closeout 1,930.00 at factor 0.996 -> PV 1,922.28, emits DerivativeSettlement.
    let post_ex = expiry + time::Duration::days(1);
    let pay_date = expiry + time::Duration::days(3);
    let disc_post = DiscountCurve::builder("USD-OIS")
        .base_date(post_ex)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0 / 365.0, 0.996), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc_post");
    let post_mkt = MarketContext::new().insert(disc_post).expect("insert");

    let mut cash_ex = payer;
    cash_ex.settlement = CommoditySwaptionSettlement::CashCloseout;
    cash_ex.payment_date = Some(pay_date);
    cash_ex.observed_exercise = Some(CommoditySwaptionExercise {
        date: expiry,
        exercised: true,
        cash_settlement_amount: Some(1_930.0),
        payment_date: Some(pay_date),
    });
    assert!((cash_ex.value(&post_mkt, post_ex).expect("cash pv").amount() - 1_922.28).abs() < 1e-8);
    assert!(
        (cash_ex
            .value(&MarketContext::new(), pay_date)
            .expect("due par")
            .amount()
            - 1_930.0)
            .abs()
            < 1e-8
    );
    let sched = cash_ex
        .raw_cashflow_schedule(&post_mkt, post_ex)
        .expect("cash schedule");
    assert_eq!(sched.get_flows().len(), 1);
    assert_eq!(sched.get_flows()[0].get_date(), pay_date);
    assert_eq!(
        sched.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((sched.get_flows()[0].get_amount().amount() - 1_930.0).abs() < 1e-8);

    // Swap handoff completed or discharged cash closeout -> NoResidual and zero PV.
    cash_ex.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        cash_ex
            .value(&MarketContext::new(), pay_date)
            .expect("discharged")
            .amount(),
        0.0
    );
    assert_eq!(
        cash_ex
            .raw_cashflow_schedule(&MarketContext::new(), pay_date)
            .expect("discharged sched")
            .get_meta()
            .representation,
        CashflowRepresentation::NoResidual
    );

    cash_ex.settlement = CommoditySwaptionSettlement::SwapHandoff;
    cash_ex.payment_status = None;
    assert_eq!(
        cash_ex.value(&post_mkt, post_ex).expect("handoff").amount(),
        0.0
    );
    assert_eq!(
        cash_ex
            .raw_cashflow_schedule(&post_mkt, post_ex)
            .expect("handoff sched")
            .get_meta()
            .representation,
        CashflowRepresentation::NoResidual
    );
}
