//! Commodity spread option pricing, domain checks, and parity.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadOption;

/// Helper to build a flat vol surface at a given level.
fn flat_vol_surface(id: &str, vol: f64) -> VolSurface {
    VolSurface::builder(id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 2.0, 5.0])
        .secondary_values(&[50.0, 100.0, 250.0])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .row(&[vol, vol, vol])
        .build()
        .expect("flat vol surface")
}

/// Helper to build a flat price curve at a given level.
fn flat_price_curve(id: &str, price: f64, as_of: finstack_quant_core::dates::Date) -> PriceCurve {
    PriceCurve::builder(id)
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, price), (1.0, price), (2.0, price)])
        .build()
        .expect("flat price curve")
}

fn make_market(
    as_of: finstack_quant_core::dates::Date,
    f1: f64,
    f2: f64,
    vol1: f64,
    vol2: f64,
    rate: f64,
) -> MarketContext {
    let leg1_fwd = flat_price_curve("LEG1-FWD", f1, as_of);
    let leg2_fwd = flat_price_curve("LEG2-FWD", f2, as_of);
    let leg1_vol = flat_vol_surface("LEG1-VOL", vol1);
    let leg2_vol = flat_vol_surface("LEG2-VOL", vol2);
    let disc = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(1.0, rate), (2.0, rate), (5.0, rate)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("flat discount curve");

    MarketContext::new()
        .insert(leg1_fwd)
        .expect("insert market curve")
        .insert(leg2_fwd)
        .expect("insert market curve")
        .insert_surface(leg1_vol)
        .insert_surface(leg2_vol)
        .insert(disc)
        .expect("insert market curve")
}

fn make_spread_option(
    option_type: OptionType,
    strike: f64,
    correlation: f64,
    expiry: finstack_quant_core::dates::Date,
) -> CommoditySpreadOption {
    try_make_spread_option(option_type, strike, correlation, expiry).expect("build spread option")
}

fn try_make_spread_option(
    option_type: OptionType,
    strike: f64,
    correlation: f64,
    expiry: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<CommoditySpreadOption> {
    CommoditySpreadOption::builder()
        .id(InstrumentId::new("TEST-SPREAD"))
        .currency(Currency::USD)
        .option_type(option_type)
        .expiry(expiry)
        .strike(strike)
        .quantity(1.0)
        .leg1_forward_curve_id(CurveId::new("LEG1-FWD"))
        .leg2_forward_curve_id(CurveId::new("LEG2-FWD"))
        .leg1_vol_surface_id(CurveId::new("LEG1-VOL"))
        .leg2_vol_surface_id(CurveId::new("LEG2-VOL"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .correlation(correlation)
        .day_count(DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
}

#[test]
fn kirk_rejects_incompatible_surface_contracts() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry =
        finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::January, 1)
            .expect("valid date");
    let option = make_spread_option(OptionType::Call, 5.0, 0.5, expiry);
    for id in ["LEG1-VOL", "LEG2-VOL"] {
        let base = flat_vol_surface(id, 0.3);
        let incompatible = [
            (
                finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                    &base,
                    VolQuoteType::Normal,
                )
                .expect("normal surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: base.secondary_axis(),
                        quote_type: VolQuoteType::ShiftedBlackLognormal,
                        interpolation_mode: base.interpolation_mode(),
                    },
                    Some(&[10.0; 4]),
                )
                .expect("shifted surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: VolSurfaceAxis::Tenor,
                        quote_type: base.quote_type(),
                        interpolation_mode: base.interpolation_mode(),
                    },
                    None,
                )
                .expect("tenor surface"),
                "strike",
            ),
        ];
        for (surface, expected) in incompatible {
            let market = make_market(as_of, 100.0, 80.0, 0.3, 0.2, 0.05).insert_surface(surface);
            let error = option
                .base_value(&market, as_of)
                .expect_err("Kirk requires unshifted Black strike surfaces");
            let message = error.to_string();
            assert!(message.contains(id), "{message}");
            assert!(message.contains(expected), "{message}");
        }
    }
}

#[test]
fn identical_assets_zero_strike_perfect_correlation_near_zero_price() {
    // Same forward for both legs, K=0, rho=1 => spread is always 0,
    // call on max(0, 0) = 0.
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let market = make_market(as_of, 100.0, 100.0, 0.30, 0.30, 0.05);
    let opt = make_spread_option(OptionType::Call, 0.0, 1.0, expiry);

    let pv = opt.value(&market, as_of).expect("price spread option");
    // With identical forwards, zero strike, and perfect correlation,
    // Kirk's vol = sqrt(sigma1^2 - 2*1*sigma1*sigma2*(F2/(F2+0)) + (sigma2*(F2/(F2+0)))^2)
    // = sqrt(sigma1^2 - 2*sigma1*sigma2 + sigma2^2)
    // = |sigma1 - sigma2| = 0 when sigma1 == sigma2
    // So the option should be worth ~0 (intrinsic only)
    assert!(
        pv.amount().abs() < 0.01,
        "Expected near-zero price for identical assets with K=0 and rho=1, got {}",
        pv.amount()
    );
}

#[test]
fn perfect_correlation_equal_vols_reduces_effective_vol() {
    // With rho=1 and sigma1 == sigma2 == sigma:
    // Kirk's vol = sqrt(sigma^2 - 2*sigma^2*w + sigma^2*w^2) = sigma*sqrt((1-w)^2) = sigma*(1-w)
    // where w = F2/(F2+K)
    // This is strictly less than sigma1 when w > 0
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let f1 = 100.0;
    let f2 = 80.0;
    let sigma = 0.30;
    let k = 10.0;

    let market = make_market(as_of, f1, f2, sigma, sigma, 0.05);

    // Price with perfect correlation
    let opt_corr = make_spread_option(OptionType::Call, k, 1.0, expiry);
    let pv_corr = opt_corr.value(&market, as_of).expect("price corr=1");

    // Price with zero correlation (higher vol -> higher price for ATM-ish option)
    let opt_zero = make_spread_option(OptionType::Call, k, 0.0, expiry);
    let pv_zero = opt_zero.value(&market, as_of).expect("price corr=0");

    assert!(
        pv_corr.amount() < pv_zero.amount(),
        "Perfect correlation should give lower price ({}) than zero correlation ({})",
        pv_corr.amount(),
        pv_zero.amount()
    );
}

#[test]
fn put_and_call_match_kirk_reference_prices() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let f1 = 100.0;
    let f2 = 80.0;
    let k = 10.0;
    let rate = 0.05;
    let rho = 0.6;

    let market = make_market(as_of, f1, f2, 0.25, 0.30, rate);

    let call = make_spread_option(OptionType::Call, k, rho, expiry);
    let put = make_spread_option(OptionType::Put, k, rho, expiry);

    let call_pv = call.value(&market, as_of).expect("call price").amount();
    let put_pv = put.value(&market, as_of).expect("put price").amount();

    // Offline Simpson quadrature of each Kirk payoff with adjusted strike 90,
    // total log standard deviation 0.163049795832 and 5% continuous discounting
    // over 181 ACT/365F days. Each leg gets half the original 0.1% tolerance
    // on the USD 9.755103387657 parity spread.
    let tolerance = 0.004_877_551_693_828_614;
    assert!(
        (call_pv - 12.110_145_768_014_494).abs() < tolerance,
        "call PV={call_pv}"
    );
    assert!(
        (put_pv - 2.355_042_380_357_266).abs() < tolerance,
        "put PV={put_pv}"
    );

    // The zero-strike contract pays USD 20 under the same discount convention.
    let fwd_contract = make_spread_option(OptionType::Call, 0.0, rho, expiry);
    let zero_vol_mkt = make_market(as_of, f1, f2, 0.0, 0.0, rate);
    let fwd_spread_pv = fwd_contract
        .value(&zero_vol_mkt, as_of)
        .expect("fwd spread")
        .amount();
    let expected_forward = 19.510_206_775_314_455;
    assert!((fwd_spread_pv - expected_forward).abs() < 1e-3 * expected_forward);
}

#[test]
fn negative_correlation_increases_spread_vol() {
    // Negative correlation should increase the effective Kirk vol,
    // resulting in a higher option price compared to positive correlation.
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let market = make_market(as_of, 100.0, 80.0, 0.25, 0.30, 0.05);

    let opt_pos = make_spread_option(OptionType::Call, 10.0, 0.5, expiry);
    let opt_neg = make_spread_option(OptionType::Call, 10.0, -0.5, expiry);

    let pv_pos = opt_pos
        .value(&market, as_of)
        .expect("positive corr")
        .amount();
    let pv_neg = opt_neg
        .value(&market, as_of)
        .expect("negative corr")
        .amount();

    assert!(
        pv_neg > pv_pos,
        "Negative correlation ({}) should give higher price than positive correlation ({})",
        pv_neg,
        pv_pos
    );
}

#[test]
fn zero_vol_returns_intrinsic() {
    // With zero vol, option value should be max(F1 - F2 - K, 0) * DF
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let f1 = 100.0;
    let f2 = 80.0;
    let k = 10.0;
    let rate = 0.05;

    let market = make_market(as_of, f1, f2, 0.0, 0.0, rate);
    let opt = make_spread_option(OptionType::Call, k, 0.7, expiry);

    let pv = opt.value(&market, as_of).expect("zero vol price").amount();

    // USD 10 at a continuous 5% for 181 ACT/365F days, allowing 0.1% for interpolation.
    let expected = 9.755_103_387_657_227;
    assert!(
        (pv - expected).abs() < 1e-3 * expected,
        "Zero-volatility call PV={pv}, expected {expected}"
    );
}

#[test]
fn zero_vol_otm_returns_zero() {
    // Zero vol, OTM option: F1 - F2 - K < 0 => max(., 0) = 0
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let f1 = 100.0;
    let f2 = 80.0;
    let k = 30.0; // OTM: spread is 20, strike is 30

    let market = make_market(as_of, f1, f2, 0.0, 0.0, 0.05);
    let opt = make_spread_option(OptionType::Call, k, 0.7, expiry);

    let pv = opt
        .value(&market, as_of)
        .expect("zero vol OTM price")
        .amount();
    assert!(
        pv.abs() < 1e-12,
        "OTM call with zero vol should be zero, got {}",
        pv
    );
}

#[test]
fn correlation_validation() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let market = make_market(as_of, 100.0, 80.0, 0.25, 0.30, 0.05);

    // Out-of-range correlations fail at construction (builder validation).
    assert!(try_make_spread_option(OptionType::Call, 10.0, 1.5, expiry).is_err());
    assert!(try_make_spread_option(OptionType::Call, 10.0, -1.5, expiry).is_err());

    // Boundary values should price.
    let opt = make_spread_option(OptionType::Call, 10.0, 1.0, expiry);
    assert!(opt.value(&market, as_of).is_ok());

    let opt = make_spread_option(OptionType::Call, 10.0, -1.0, expiry);
    assert!(opt.value(&market, as_of).is_ok());
}

#[test]
fn spread_option_is_positive() {
    // Any option with positive vol should have positive price
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let market = make_market(as_of, 100.0, 80.0, 0.25, 0.30, 0.05);

    let call = make_spread_option(OptionType::Call, 15.0, 0.6, expiry);
    let pv_call = call.value(&market, as_of).expect("call price").amount();
    assert!(
        pv_call > 0.0,
        "Call price should be positive, got {}",
        pv_call
    );

    let put = make_spread_option(OptionType::Put, 15.0, 0.6, expiry);
    let pv_put = put.value(&market, as_of).expect("put price").amount();
    assert!(pv_put > 0.0, "Put price should be positive, got {}", pv_put);
}

#[test]
fn put_priced_directly_matches_monte_carlo() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry =
        finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::January, 1)
            .expect("valid date");

    let market = make_market(as_of, 110.0, 100.0, 0.20, 0.20, 0.05);
    let put = make_spread_option(OptionType::Put, 10.0, 0.5, expiry);
    let kirk_put = put.value(&market, as_of).expect("kirk put").amount();

    // Offline USD PV from 500,000 correlated lognormal paths (Box–Muller,
    // LCG seed 12345678901234567), one year at 5% continuous discounting.
    // Conditional normal quadrature gave 7.983553787, within one MC standard
    // error (0.016634). The 3% band allows for Kirk's approximation.
    let mc_put = 7.983_074_703_494_734;
    assert!(
        (kirk_put - mc_put).abs() < 0.03 * mc_put,
        "Kirk put PV={kirk_put}, Monte Carlo reference={mc_put}"
    );
}

/// Kirk's lognormal ratio approximation is undefined when `F2 + K <= 0`.
#[test]
fn negative_adjusted_strike_call_is_rejected() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    // K = -150, F2 = 80 => k_adj = 80 + (-150) = -70 < 0
    // The call is deeply in-the-money: F1 - F2 - K = 100 - 80 - (-150) = 170
    let f1 = 100.0_f64;
    let f2 = 80.0_f64;
    let k = -150.0_f64;
    let rate = 0.05_f64;

    let market = make_market(as_of, f1, f2, 0.25, 0.30, rate);
    let call = make_spread_option(OptionType::Call, k, 0.5, expiry);

    assert!(call.value(&market, as_of).is_err());
}

/// The same domain restriction applies to puts.
#[test]
fn negative_adjusted_strike_put_is_rejected() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    // K = -150, F2 = 80 => k_adj = -70 < 0
    let f1 = 100.0_f64;
    let f2 = 80.0_f64;
    let k = -150.0_f64;

    let market = make_market(as_of, f1, f2, 0.25, 0.30, 0.05);
    let put = make_spread_option(OptionType::Put, k, 0.5, expiry);

    assert!(put.value(&market, as_of).is_err());
}

#[test]
fn post_expiry_returns_zero() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 2)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let market = make_market(as_of, 100.0, 80.0, 0.25, 0.30, 0.05);
    let opt = make_spread_option(OptionType::Call, 10.0, 0.6, expiry);

    let pv = opt.value(&market, as_of).expect("post-expiry").amount();
    assert!(
        pv.abs() < 1e-12,
        "Post-expiry option should be zero, got {}",
        pv
    );
}

#[test]
fn large_positive_spread_deep_itm_call() {
    // Deep ITM call: F1 - F2 - K >> 0, should approach DF * (F1 - F2 - K)
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::July, 1)
        .expect("valid date");

    let f1 = 200.0;
    let f2 = 80.0;
    let k = 10.0; // spread = 120, very deep ITM
    let rate = 0.05;

    let market = make_market(as_of, f1, f2, 0.20, 0.20, rate);
    let opt = make_spread_option(OptionType::Call, k, 0.8, expiry);

    let pv = opt.value(&market, as_of).expect("deep ITM call").amount();

    // Present value of USD 110 at a continuous 5% for 181 ACT/365F days.
    let intrinsic = 107.306_137_264_229_5;

    // Deep ITM call should be close to but slightly above intrinsic
    assert!(
        pv >= intrinsic - 1e-6,
        "Deep ITM call ({}) should be >= discounted intrinsic ({})",
        pv,
        intrinsic
    );
}

#[test]
fn strict_surface_support_rejects_out_of_domain_and_bridges_quote_clock() {
    use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};

    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("valid date");
    let expiry =
        finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::January, 1)
            .expect("valid date");
    let opt = make_spread_option(OptionType::Call, 5.0, 0.5, expiry);

    // Leg 1 forward = 300.0 exceeds surface upper strike 250.0 -> strict support must reject.
    let oob_market = make_market(as_of, 300.0, 80.0, 0.25, 0.30, 0.05);
    assert!(
        opt.value(&oob_market, as_of).is_err(),
        "out-of-range leg forward must be rejected instead of silently clamped"
    );

    // Quote-to-model clock variance bridge: ACT/360 surface clock on 365-day ACT/365F expiry
    // scales sigma by sqrt(365/360) and increases option PV vs unclocked ACT/365F surface.
    let base_market = make_market(as_of, 100.0, 80.0, 0.25, 0.30, 0.05);
    let pv_unclocked = opt.value(&base_market, as_of).expect("unclocked").amount();
    let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
        .expect("clock");
    let v1_clocked = VolSurface::builder("LEG1-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 2.0])
        .secondary_values(&[50.0, 100.0, 250.0])
        .expiry_clock(clock.clone())
        .row(&[0.25, 0.25, 0.25])
        .row(&[0.25, 0.25, 0.25])
        .row(&[0.25, 0.25, 0.25])
        .build()
        .expect("v1 clocked");
    let v2_clocked = VolSurface::builder("LEG2-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0, 2.0])
        .secondary_values(&[50.0, 100.0, 250.0])
        .expiry_clock(clock)
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .row(&[0.30, 0.30, 0.30])
        .build()
        .expect("v2 clocked");
    let clocked_market = base_market
        .insert_surface(v1_clocked)
        .insert_surface(v2_clocked);
    let pv_clocked = opt.value(&clocked_market, as_of).expect("clocked").amount();
    assert!(
        pv_clocked > pv_unclocked + 0.01,
        "ACT/360 variance bridge must lift PV: clocked={pv_clocked} vs unclocked={pv_unclocked}"
    );
}

#[test]
fn unit_conversion_position_observed_fixing_and_retained_cash_settlement() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_cashflows::builder::CashflowRepresentation;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
    use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadObservedFixing;

    // COMMODITY-SPREAD independent calculation #3:
    // RBOB USD 2.15/gal * 42 gal/bbl = 90.30/bbl vs WTI 82/bbl, K=6.25/bbl, Q=1000 bbl:
    //   Long call fixes USD 2,050; short fixes -2,050; at payment DF 0.9925 -> long PV = 2,034.625.
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::June, 15)
        .expect("expiry");
    let post_expiry =
        finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::June, 16)
            .expect("post");
    let pay_date =
        finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::June, 20)
            .expect("pay");
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(post_expiry)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (4.0 / 365.0, 0.9925), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new().insert(disc).expect("insert");

    let mut opt = CommoditySpreadOption::builder()
        .id(InstrumentId::new("RBOB-WTI-CRACK"))
        .currency(Currency::USD)
        .option_type(OptionType::Call)
        .position(Position::Long)
        .expiry(expiry)
        .payment_date_opt(Some(pay_date))
        .observed_fixing_opt(Some(CommoditySpreadObservedFixing {
            date: expiry,
            leg1_price: 2.15,
            leg2_price: 82.0,
        }))
        .strike(6.25)
        .quantity(1_000.0)
        .leg1_conversion(42.0)
        .leg2_conversion(1.0)
        .leg1_forward_curve_id(CurveId::new("RBOB-FWD"))
        .leg2_forward_curve_id(CurveId::new("WTI-FWD"))
        .leg1_vol_surface_id(CurveId::new("RBOB-VOL"))
        .leg2_vol_surface_id(CurveId::new("WTI-VOL"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .correlation(0.85)
        .day_count(DayCount::Act365F)
        .build()
        .expect("crack spread");

    assert!((opt.value(&market, post_expiry).expect("long pv").amount() - 2_034.625).abs() < 1e-8);
    let sched = opt
        .raw_cashflow_schedule(&market, post_expiry)
        .expect("fixed schedule");
    assert_eq!(sched.get_flows().len(), 1);
    assert_eq!(sched.get_flows()[0].get_date(), pay_date);
    assert_eq!(
        sched.get_flows()[0].get_kind(),
        CFKind::DerivativeSettlement
    );
    assert!((sched.get_flows()[0].get_amount().amount() - 2_050.0).abs() < 1e-8);

    // At expiry itself with observed_fixing also emits DerivativeSettlement.
    let exp_sched = opt
        .raw_cashflow_schedule(&market, expiry)
        .expect("expiry fixed schedule");
    assert_eq!(exp_sched.get_flows().len(), 1);
    assert!((exp_sched.get_flows()[0].get_amount().amount() - 2_050.0).abs() < 1e-8);

    // Short position flips PV and cashflow sign.
    opt.position = Position::Short;
    assert!((opt.value(&market, post_expiry).expect("short pv").amount() + 2_034.625).abs() < 1e-8);
    let short_sched = opt
        .raw_cashflow_schedule(&market, post_expiry)
        .expect("short schedule");
    assert!((short_sched.get_flows()[0].get_amount().amount() + 2_050.0).abs() < 1e-8);

    // Discharged payment -> NoResidual and zero PV.
    opt.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        opt.value(&MarketContext::new(), pay_date)
            .expect("discharged")
            .amount(),
        0.0
    );
    assert_eq!(
        opt.raw_cashflow_schedule(&MarketContext::new(), pay_date)
            .expect("discharged sched")
            .get_meta()
            .representation,
        CashflowRepresentation::NoResidual
    );
}
