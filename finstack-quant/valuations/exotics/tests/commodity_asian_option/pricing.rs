//! Commodity Asian option pricing with dated observations and settlement.

use super::fixture_price;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
use finstack_quant_valuations_exotics::commodity::commodity_asian_option::{
    CommodityAsianOption, CommodityAsianTurnbullWakemanPricer,
};
use time::Month;

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn flat_vol_surface(id: &str, expiries: &[f64], strikes: &[f64], vol: f64) -> VolSurface {
    let mut builder = VolSurface::builder(id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(expiries)
        .secondary_values(strikes);
    for _ in expiries {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    builder.build().expect("vol surface should build in tests")
}

fn build_commodity_market(
    as_of: Date,
    flat_forward_price: f64,
    vol: f64,
    rate: f64,
) -> MarketContext {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [60.0, 70.0, 75.0, 80.0, 90.0];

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

    let price_curve = PriceCurve::builder("CL-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, flat_forward_price), (2.0, flat_forward_price)])
        .build()
        .expect("price curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface("CL-VOL", &expiries, &strikes, vol))
}

fn build_contango_market(
    as_of: Date,
    spot: f64,
    far_price: f64,
    vol: f64,
    rate: f64,
) -> MarketContext {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [60.0, 70.0, 75.0, 80.0, 90.0];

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

    let price_curve = PriceCurve::builder("CL-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, spot), (1.0, far_price)])
        .build()
        .expect("price curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface("CL-VOL", &expiries, &strikes, vol))
}

fn base_option(fixing_dates: Vec<Date>, settlement: Date) -> CommodityAsianOption {
    CommodityAsianOption::builder()
        .id(InstrumentId::new("TEST-ASIAN"))
        .underlying(CommodityUnderlyingParams::new(
            "Energy",
            "CL",
            "BBL",
            Currency::USD,
        ))
        .strike(75.0)
        .option_type(OptionType::Call)
        .averaging_method(AveragingMethod::Arithmetic)
        .fixing_dates(fixing_dates)
        .quantity(1000.0)
        .expiry(settlement)
        .forward_curve_id(CurveId::new("CL-FORWARD"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .vol_surface_id(CurveId::new("CL-VOL"))
        .day_count(DayCount::Act365F)
        .attributes(finstack_quant_core::types::Attributes::new())
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build")
}

#[test]
fn colliding_model_dates_cannot_turn_a_forward_quote_into_a_realized_fixing() {
    let as_of = date(2025, 1, 30);
    let fixing = date(2025, 1, 31);
    let mut option = base_option(vec![as_of, fixing], fixing);
    option.past_fixings = vec![(as_of, 90.0)];
    option.day_count = DayCount::ThirtyE360;
    let market = build_commodity_market(as_of, 80.0, 0.25, 0.05);
    let error = option.value(&market, as_of).unwrap_err();
    assert!(error.to_string().contains("2025-01-31"), "{error}");
}

#[test]
fn collapsed_payment_clock_preserves_unpaid_realized_cash() {
    let today = date(2025, 1, 30);
    let payment = date(2025, 1, 31);
    let mut option = base_option(vec![today], payment);
    option.day_count = DayCount::ThirtyE360;
    option.past_fixings = vec![(today, -5.0)];
    option.option_type = OptionType::Put;
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(today)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("dated discount");
    let df = discount.df_between_dates(today, payment).expect("one day");
    let market = MarketContext::new()
        .insert(discount)
        .expect("discount only");
    assert!((df - 0.999_863_013_698_630_2).abs() < 1e-14);
    let pv = option.value(&market, today).expect("fixed cash");
    // USD 80,000 due in one day under linear ACT/365F interpolation.
    assert!((pv.amount() - 79_989.041_095_890_41).abs() < 1e-8);
    let due = option
        .value(&MarketContext::new(), payment)
        .expect("due today");
    assert!((due.amount() - 80_000.0).abs() < 1e-8);
}

#[test]
fn today_is_required_and_arithmetic_history_accepts_signed_levels() {
    let yesterday = date(2025, 1, 1);
    let today = date(2025, 1, 2);
    let future = date(2025, 6, 30);
    let mut option = base_option(vec![yesterday, today, future], future);
    option.option_type = OptionType::Put;
    option.past_fixings = vec![(yesterday, -10.0)];
    let error = option.value(&MarketContext::new(), today).unwrap_err();
    assert!(error.to_string().contains("2025-01-02"), "{error}");
    option.past_fixings.push((today, 0.0));
    let market = build_commodity_market(today, 80.0, 0.0, 0.0);
    let pv = option
        .value(&market, today)
        .expect("signed arithmetic fixings");
    // Undiscounted 1,000-unit put on the signed levels -10, 0, 80.
    assert!((pv.amount() - 51_666.666_666_666_664).abs() < 1e-8);
    option.averaging_method = AveragingMethod::Geometric;
    assert!(option.value(&market, today).is_err());
}

#[test]
fn nonpositive_pending_forwards_fail_even_for_zero_volatility() {
    let today = date(2025, 1, 1);
    let fixing = date(2025, 6, 30);
    let mut option = base_option(vec![fixing], fixing);
    for forward in [-5.0, 0.0] {
        let market = build_commodity_market(today, forward, 0.0, 0.0);
        for method in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            option.averaging_method = method;
            assert!(
                option.value(&market, today).is_err(),
                "{method:?}, {forward}"
            );
        }
    }
}

#[test]
fn distinct_contract_dates_share_a_positive_model_time_without_losing_a_forward() {
    let today = date(2025, 1, 1);
    let a = date(2025, 1, 30);
    let b = date(2025, 1, 31);
    let mut option = base_option(vec![a, b], date(2025, 7, 1));
    option.day_count = DayCount::ThirtyE360;
    let market = build_contango_market(today, 70.0, 130.0, 0.3, 0.0);
    let curve = market.get_price_curve("CL-FORWARD").expect("forward curve");
    let fa = curve.price_on_date(a).expect("first fixing");
    let fb = curve.price_on_date(b).expect("second fixing");
    assert!(fb > fa);
    // Black-76 on the mean of the 29- and 30-day forwards from the
    // linear curve, 29/360 option time and 1,000 units.
    let expected = 2_469.692_233_916_362;
    let pv = option.value(&market, today).expect("tied model times");
    assert!((pv.amount() - expected).abs() < 1e-8);
}

#[test]
fn test_flat_forward_call_positive() {
    let as_of = date(2025, 1, 3);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 2, 28),
        date(2025, 3, 31),
        date(2025, 4, 30),
        date(2025, 5, 31),
        date(2025, 6, 30),
    ];
    let settlement = date(2025, 7, 2);
    let option = base_option(fixing_dates, settlement);
    let market = build_commodity_market(as_of, 80.0, 0.30, 0.05);

    let pv = option
        .value(&market, as_of)
        .expect("pricing should succeed");
    assert!(
        pv.amount() > 0.0,
        "ITM call should have positive value, got {}",
        pv.amount()
    );
}

#[test]
fn test_flat_forward_put_positive() {
    let as_of = date(2025, 1, 3);
    let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 3, 31)];
    let settlement = date(2025, 4, 2);

    let mut option = base_option(fixing_dates, settlement);
    option.option_type = OptionType::Put;
    option.strike = 80.0;
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;

    let market = build_commodity_market(as_of, 75.0, 0.30, 0.05);

    let pv = option
        .value(&market, as_of)
        .expect("pricing should succeed");
    assert!(
        pv.amount() > 0.0,
        "ITM put should have positive value, got {}",
        pv.amount()
    );
}

#[test]
fn seasoned_calls_match_independent_prices_with_dated_forwards_and_payment_lag() {
    // Independent example in the commodity Asian decision. The model uses
    // Act/360 while the two dated market curves use Act/365F.
    use finstack_quant_core::market_data::term_structures::PriceCurveKind;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let today = date(2025, 1, 1);
    let after = |days| today + time::Duration::days(days);
    let mut option = base_option(vec![today, after(90), after(270)], after(360));
    option.past_fixings = vec![(today, 68.0)];
    option.strike = 80.0;
    option.quantity = 600.0;
    option.day_count = DayCount::Act360;
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.35);

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(today)
        .knots([(0.0, 1.0), (360.0 / 365.0, 0.984)])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("payment curve");
    let forwards = PriceCurve::builder("CL-FORWARD")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(today)
        .knots([(0.0, 70.0), (90.0 / 365.0, 75.0), (270.0 / 365.0, 92.0)])
        .build()
        .expect("forward curve");
    let market = MarketContext::new()
        .insert(discount)
        .expect("discount")
        .insert(forwards)
        .expect("forwards");

    for (method, expected) in [
        (AveragingMethod::Geometric, 1_827.014_796_30),
        (AveragingMethod::Arithmetic, 2_491.857_910_68),
    ] {
        option.averaging_method = method;
        let pv = option
            .value(&market, today)
            .expect("override without a surface");
        assert_eq!(pv.currency(), Currency::USD);
        assert!(
            (pv.amount() - expected).abs() < 1e-6,
            "{method:?} got {pv:?}"
        );
    }
}

#[test]
fn test_seasoned_option_uses_realized_fixings() {
    let as_of = date(2025, 4, 15);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 2, 28),
        date(2025, 3, 31),
        date(2025, 4, 30),
        date(2025, 5, 31),
        date(2025, 6, 30),
    ];
    let settlement = date(2025, 7, 2);

    let mut option = base_option(fixing_dates, settlement);
    option
        .instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    // Realized fixings at high prices (ITM)
    option.past_fixings = vec![
        (date(2025, 1, 31), 80.0),
        (date(2025, 2, 28), 82.0),
        (date(2025, 3, 31), 78.0),
    ];

    let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);

    let pv = option
        .value(&market, as_of)
        .expect("seasoned pricing should succeed");
    assert!(
        pv.amount() > 0.0,
        "Seasoned ITM call should have positive value, got {}",
        pv.amount()
    );
}

/// a scheduled fixing date on/before as_of with no
/// realized value must be a hard error, not a silent distortion of the
/// effective strike.
#[test]
fn missing_past_fixing_is_an_error() {
    let as_of = date(2025, 4, 15);
    let fixing_dates = vec![
        date(2025, 1, 31),
        date(2025, 2, 28),
        date(2025, 3, 31),
        date(2025, 4, 30),
        date(2025, 5, 31),
    ];
    let settlement = date(2025, 6, 2);

    let mut option = base_option(fixing_dates, settlement);
    // 2025-02-28 is missing.
    option.past_fixings = vec![(date(2025, 1, 31), 80.0), (date(2025, 3, 31), 78.0)];

    let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
    let err = option
        .value(&market, as_of)
        .expect_err("missing past fixing must error");
    assert!(
        err.to_string().contains("2025-02-28"),
        "error should name the missing fixing date, got: {err}"
    );
}

#[test]
fn duplicate_realized_fixing_is_an_error() {
    let as_of = date(2025, 3, 15);
    let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 4, 30)];
    let settlement = date(2025, 5, 2);

    let mut option = base_option(fixing_dates, settlement);
    option.past_fixings = vec![
        (date(2025, 1, 31), 80.0),
        (date(2025, 1, 31), 81.0),
        (date(2025, 2, 28), 78.0),
    ];

    let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
    let err = option
        .value(&market, as_of)
        .expect_err("duplicate fixing must error");
    assert!(
        err.to_string().contains("duplicate"),
        "error should mention the duplicate, got: {err}"
    );
}

/// a past fixing whose date is not on the fixing
/// schedule is a date mismatch, not silently-ignorable data.
#[test]
fn date_mismatched_realized_fixing_is_an_error() {
    let as_of = date(2025, 3, 15);
    let fixing_dates = vec![date(2025, 1, 31), date(2025, 2, 28), date(2025, 4, 30)];
    let settlement = date(2025, 5, 2);

    let mut option = base_option(fixing_dates, settlement);
    option.past_fixings = vec![
        (date(2025, 1, 31), 80.0),
        // 2025-03-01 is not a scheduled fixing date.
        (date(2025, 3, 1), 79.5),
        (date(2025, 2, 28), 78.0),
    ];

    let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);
    let err = option
        .value(&market, as_of)
        .expect_err("date-mismatched fixing must error");
    assert!(
        err.to_string().contains("not a scheduled fixing date"),
        "error should flag the mismatch, got: {err}"
    );
}

#[test]
fn test_expired_option_returns_intrinsic() {
    // Use as_of = expiry (not after) to avoid date range issues
    let settlement = date(2025, 7, 2);
    let as_of = settlement;
    let fixing_dates = vec![date(2025, 4, 30), date(2025, 5, 31), date(2025, 6, 30)];

    let mut option = base_option(fixing_dates, settlement);
    option.past_fixings = vec![
        (date(2025, 4, 30), 80.0),
        (date(2025, 5, 31), 82.0),
        (date(2025, 6, 30), 78.0),
    ];

    let market = build_commodity_market(as_of, 79.0, 0.25, 0.05);

    let pv = option
        .value(&market, as_of)
        .expect("expired should succeed");
    // Average = (80+82+78)/3 = 80.0, strike = 75, intrinsic = 5 * 1000 = 5000
    let expected = 5_000.0;
    assert!(
        (pv.amount() - expected).abs() < 1.0,
        "Expired call should return intrinsic {}, got {}",
        expected,
        pv.amount()
    );
}

#[test]
fn test_contango_curve_affects_pricing() {
    let as_of = date(2025, 1, 3);
    let fixing_dates = vec![date(2025, 3, 31), date(2025, 6, 30), date(2025, 9, 30)];
    let settlement = date(2025, 10, 2);

    let option = base_option(fixing_dates, settlement);

    // Flat forward curve
    let flat_market = build_commodity_market(as_of, 75.0, 0.25, 0.05);
    let flat_pv = option
        .value(&flat_market, as_of)
        .expect("flat should succeed")
        .amount();

    // Contango: forward prices increase (spot=70, 1Y=80)
    let contango_market = build_contango_market(as_of, 70.0, 80.0, 0.25, 0.05);
    let contango_pv = option
        .value(&contango_market, as_of)
        .expect("contango should succeed")
        .amount();

    // With contango and ATM strike of 75, the later fixings have higher forwards
    // So the contango option should differ from flat
    assert!(
        (flat_pv - contango_pv).abs() > 0.01,
        "Contango should produce different pricing than flat (flat={}, contango={})",
        flat_pv,
        contango_pv
    );
}

#[test]
fn test_registry_pricer() {
    let as_of = date(2025, 1, 3);
    let fixing_dates = vec![date(2025, 2, 28), date(2025, 3, 31), date(2025, 4, 30)];
    let settlement = date(2025, 5, 2);

    let option = base_option(fixing_dates, settlement);
    let market = build_commodity_market(as_of, 80.0, 0.25, 0.05);

    let pricer = CommodityAsianTurnbullWakemanPricer;
    let result = pricer
        .price_dyn(&option, &market, as_of)
        .expect("registry pricer should succeed");

    assert!(
        result.value.amount() > 0.0,
        "Registry pricer should return positive value"
    );
}

/// Fresh geometric Asian must match a direct numerical integration of
/// `E[df·max(G − K, 0)]` under the Kemna-Vorst lognormal law for the
/// geometric average of martingale forwards :
/// `ln G ~ N(ln geo_mean − (σ²/2m)Σt_i, (σ²/m²)ΣΣmin(t_i,t_j))`.
/// The pre-fix pricer used the raw geometric mean as the Black-76 forward,
/// overstating `E[G]` by `exp((σ²/2)(Σt/m − ΣΣmin/m²))`.
#[test]
fn geometric_kv_matches_lognormal_integration() {
    let fwds = [(0.25_f64, 80.0_f64), (0.5, 82.0), (0.75, 84.0), (1.0, 86.0)];
    let (strike, sigma, df) = (83.0_f64, 0.30_f64, 0.97_f64);

    let analytic = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        strike,
        sigma,
        df,
        &[],
        &fwds,
    )
    .expect("finite geometric commodity price");

    // Offline normal quadrature over [-8,8] with step 0.0005.
    let numeric = 6.268_918_604_947_884_f64;
    assert!(
        (analytic - numeric).abs() < 2e-3 * numeric.max(1.0),
        "fresh geometric KV analytic ({analytic}) must match lognormal \
         integration ({numeric})"
    );

    // Kemna-Vorst closed form for the same four fixing dates.
    assert!((analytic - 6.268_918_545_547_928).abs() < 1e-10);
}

/// The seasoned geometric price must match a direct numerical integration of
/// `E[df·max(A·G_fut^(m/n) − K, 0)]` under the same lognormal model the pricer
/// assumes for `G_fut`. This validates the (forward, variance) moments of
/// `X = A·G_fut^(m/n)`. The previous naive strike-transform priced
/// `max(G_fut − K_adj, 0)` — overstating the remaining variance by `n/m` — and
/// is shown here to differ materially.
#[test]
fn seasoned_geometric_matches_lognormal_integration() {
    let fwds = [(0.20_f64, 78.0_f64), (0.45, 81.0), (0.70, 85.0)];
    let (strike, sigma, df) = (80.0_f64, 0.35_f64, 0.96_f64);
    let analytic = fixture_price(
        AveragingMethod::Geometric,
        OptionType::Call,
        strike,
        sigma,
        df,
        &[77.0, 79.0, 76.0],
        &fwds,
    )
    .expect("finite seasoned geometric price");

    // Same quadrature including the three observed levels.
    let numeric = 2.467_029_605_436_881_f64;
    assert!(
        (analytic - numeric).abs() < 2e-3 * numeric.max(1.0),
        "seasoned geometric analytic ({analytic}) must match lognormal integration ({numeric})"
    );

    // Offline unseasoned geometric price at the naive adjusted strike.
    let old_naive = 5.437_559_941_921_165;
    assert!(
        (analytic - old_naive).abs() / numeric.max(1.0) > 0.05,
        "fix must materially change the price vs the naive transform: \
         corrected={analytic} naive={old_naive}"
    );
}

#[test]
fn geometric_zero_vol_calls_and_puts_preserve_seasoning() {
    let forwards = [(0.15_f64, 70.0_f64), (0.8, 80.0)];
    // Deterministic USD payoff, 0.96 payment discount, strikes at and
    // five units on either side of the full geometric average.
    for (history, strikes) in [
        (
            &[][..],
            [69.83314773547883, 74.83314773547883, 79.83314773547883],
        ),
        (
            &[60.0][..],
            [64.52053289772898, 69.52053289772898, 74.52053289772898],
        ),
    ] {
        for (strike, call, put) in [
            (strikes[0], 4.8, 0.0),
            (strikes[1], 0.0, 0.0),
            (strikes[2], 0.0, 4.8),
        ] {
            for (kind, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let value = fixture_price(
                    AveragingMethod::Geometric,
                    kind,
                    strike,
                    0.0,
                    0.96,
                    history,
                    &forwards,
                )
                .expect("finite zero-vol price");
                assert!((value - expected).abs() < 1e-10);
            }
        }
    }
}

#[test]
fn post_expiry_option_is_zero_without_market_data() {
    let option = CommodityAsianOption::example().expect("example");
    let as_of = option.expiry + time::Duration::days(1);
    let pv = option
        .base_value(&MarketContext::new(), as_of)
        .expect("settled Asian option must be zero");
    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn arithmetic_zero_and_small_volatility_preserve_seasoning() {
    let forwards = [(0.25, 70.0), (0.75, 80.0)];
    let df = 0.96;
    for (history, strikes) in [(&[][..], [70., 75., 80.]), (&[60.][..], [65., 70., 75.])] {
        for (strike, atm, call, put) in [
            (strikes[0], false, 4.8, 0.),
            (strikes[1], true, 0., 0.),
            (strikes[2], false, 0., 4.8),
        ] {
            let price = |kind, sigma| {
                fixture_price(
                    AveragingMethod::Arithmetic,
                    kind,
                    strike,
                    sigma,
                    df,
                    history,
                    &forwards,
                )
            };
            for (kind, intrinsic) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let deterministic = price(kind, 0.0).expect("deterministic price");
                assert!((deterministic - intrinsic).abs() < 1e-10);
                for sigma in [1e-10, 1e-5] {
                    let result = price(kind, sigma);
                    if atm {
                        let atm = result.expect("positive ATM time value");
                        assert!(atm > 0.0 && atm < 0.001);
                    } else if intrinsic > 0.0 {
                        assert!((result.expect("resolvable ITM value") - intrinsic).abs() < 1e-10);
                    } else {
                        assert!(matches!(result, Err(Error::Internal(_))));
                    }
                }
            }
        }
    }
}
