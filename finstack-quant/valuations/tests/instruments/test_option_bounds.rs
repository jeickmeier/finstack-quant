//! Property-based tests for option pricing bounds.
//!
//! Key Properties for European options:
//! - Call ≥ max(S·e^(-qT) - K·e^(-rT), 0)
//! - Put ≥ max(K·e^(-rT) - S·e^(-qT), 0)
//! - Call ≥ 0, Put ≥ 0 (non-negativity)
//! - Deep ITM call ≈ S - K·e^(-rT), Deep ITM put ≈ K·e^(-rT) - S

use crate::instruments::test_support::equity_fx_options as test_utils;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::Month;

use finstack_quant_valuations_test_support::test_helpers::scaled_tolerance;

fn create_option_market(
    base_date: Date,
    spot: f64,
    vol: f64,
    rate: f64,
    div_yield: f64,
) -> MarketContext {
    let disc = DiscountCurve::flat("USD-OIS", base_date, rate, DayCount::Act365F).unwrap();

    let vol_surface = VolSurface::from_grid(
        "EQUITY-VOL",
        &[0.05, 0.25, 0.5, 1.0, 2.0],
        &[50.0, 75.0, 100.0, 125.0, 150.0],
        &[vol; 25], // 5 expiries × 5 strikes
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .unwrap()
    .with_expiry_clock(act365f_clock(base_date));

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

#[test]
fn deterministic_bounds_and_stochastic_prices_match_independent_marks() {
    let as_of = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let expiry = as_of + time::Duration::days(401);
    // Offline discounted payoffs and QuantLib 1.43 blackFormula prices,
    // 401 ACT/365F days at 5.5% continuous discount and 1.6% dividend yield.
    // USD per share, with a sub-cent allowance for normal CDF roundoff.
    for (spot, strike, vol, call_usd, put_usd) in [
        (127.0, 85.0, 0.0, 44.771_091_157_456_1, 0.0),
        (85.0, 127.0, 0.0, 0.0, 36.034_397_330_905_92),
        (
            127.0,
            85.0,
            0.17,
            44.807_333_755_351_88,
            0.036_242_597_895_813_806,
        ),
        (
            85.0,
            127.0,
            0.17,
            0.145_538_134_720_702_96,
            36.179_935_465_626_61,
        ),
    ] {
        let market = create_option_market(as_of, spot, vol, 0.055, 0.016);
        let call =
            test_utils::equity_option_european_call("CALL", "AAPL", strike, expiry, 1.0).unwrap();
        let put =
            test_utils::equity_option_european_put("PUT", "AAPL", strike, expiry, 1.0).unwrap();
        for (option, expected) in [(call, call_usd), (put, put_usd)] {
            let actual = option.value(&market, as_of).unwrap().amount();
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 100,
        ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
    })]

    #[test]
    fn prop_call_lower_bound(
        spot in 50.0..150.0,
        strike in 50.0..150.0,
        vol in 0.10..0.50,
        rate in 0.0..0.10,
        div_yield in 0.0..0.05,
        time_to_expiry_days in 30i64..730i64,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let expiry = base_date + time::Duration::days(time_to_expiry_days);

        let call = test_utils::equity_option_european_call(
            "PROP-CALL",
            "AAPL",
            strike,
            expiry,
            1.0,
        )
        .unwrap();

        let market = create_option_market(base_date, spot, vol, rate, div_yield);
        let call_price = call.value(&market, base_date).unwrap().amount();

        // Compare directly to the same contract's deterministic price.
        let deterministic = create_option_market(base_date, spot, 0.0, rate, div_yield);
        let intrinsic = call.value(&deterministic, base_date).unwrap().amount();

        // Property: Call price ≥ intrinsic value (with scaled tolerance for numerical precision)
        // Use 0.01% relative tolerance with 0.10 minimum floor for very small values
        let tolerance = scaled_tolerance(1e-4, intrinsic, 0.10);
        prop_assert!(
            call_price >= intrinsic - tolerance,
            "Call price {:.4} < intrinsic {:.4} (tol={:.4}, S={:.2}, K={:.2}, days={})",
            call_price, intrinsic, tolerance, spot, strike, time_to_expiry_days
        );

        // Property: Call price ≥ 0 (non-negativity)
        prop_assert!(
            call_price >= 0.0,
            "Call price {:.4} is negative",
            call_price
        );
    }

    #[test]
    fn prop_put_lower_bound(
        spot in 50.0..150.0,
        strike in 50.0..150.0,
        vol in 0.10..0.50,
        rate in 0.0..0.10,
        div_yield in 0.0..0.05,
        time_to_expiry_days in 30i64..730i64,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let expiry = base_date + time::Duration::days(time_to_expiry_days);

        let put = test_utils::equity_option_european_put(
            "PROP-PUT",
            "AAPL",
            strike,
            expiry,
            1.0,
        )
        .unwrap();

        let market = create_option_market(base_date, spot, vol, rate, div_yield);
        let put_price = put.value(&market, base_date).unwrap().amount();

        // Compare directly to the same contract's deterministic price.
        let deterministic = create_option_market(base_date, spot, 0.0, rate, div_yield);
        let intrinsic = put.value(&deterministic, base_date).unwrap().amount();

        // Property: Put price ≥ intrinsic value (with scaled tolerance for numerical precision)
        // Use 0.01% relative tolerance with 0.10 minimum floor for very small values
        let tolerance = scaled_tolerance(1e-4, intrinsic, 0.10);
        prop_assert!(
            put_price >= intrinsic - tolerance,
            "Put price {:.4} < intrinsic {:.4} (tol={:.4}, S={:.2}, K={:.2}, days={})",
            put_price, intrinsic, tolerance, spot, strike, time_to_expiry_days
        );

        // Property: Put price ≥ 0 (non-negativity)
        prop_assert!(
            put_price >= 0.0,
            "Put price {:.4} is negative",
            put_price
        );
    }

    #[test]
    fn prop_call_upper_bound(
        spot in 50.0..150.0,
        strike in 50.0..150.0,
        vol in 0.10..0.50,
        time_to_expiry_days in 30i64..730i64,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let expiry = base_date + time::Duration::days(time_to_expiry_days);

        let call = test_utils::equity_option_european_call(
            "PROP-CALL-UPPER",
            "AAPL",
            strike,
            expiry,
            1.0,
        )
        .unwrap();

        let market = create_option_market(base_date, spot, vol, 0.05, 0.02);
        let call_price = call.value(&market, base_date).unwrap().amount();

        // Property: Call price ≤ spot price (can't be worth more than the stock)
        prop_assert!(
            call_price <= spot + 1e-6,
            "Call price {:.4} > spot {:.2}",
            call_price, spot
        );
    }

    #[test]
    fn prop_put_upper_bound(
        strike in 50.0..150.0,
        vol in 0.10..0.50,
        rate in 0.0..0.10,
        time_to_expiry_days in 30i64..730i64,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let expiry = base_date + time::Duration::days(time_to_expiry_days);

        let put = test_utils::equity_option_european_put(
            "PROP-PUT-UPPER",
            "AAPL",
            strike,
            expiry,
            1.0,
        )
        .unwrap();

        let market = create_option_market(base_date, 100.0, vol, rate, 0.02);
        let put_price = put.value(&market, base_date).unwrap().amount();

        // Property: Put price ≤ K·e^(-rT) (can't be worth more than PV of strike)
        let discount = market.get_discount("USD-OIS").unwrap();
        let pv_strike = finstack_quant_core::cashflow::npv_amounts(
            discount.as_ref(), base_date, &[(expiry, strike)], false,
        ).unwrap();

        prop_assert!(
            put_price <= pv_strike + 1e-6,
            "Put price {:.4} > PV(strike) {:.2}",
            put_price, pv_strike
        );
    }

    #[test]
    fn prop_option_monotonicity_in_vol(
        spot in 80.0..120.0,
        strike in 80.0..120.0,
        time_to_expiry_days in 90i64..365i64,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let expiry = base_date + time::Duration::days(time_to_expiry_days);

        let call = test_utils::equity_option_european_call(
            "VOL-MONO-CALL",
            "AAPL",
            strike,
            expiry,
            1.0,
        )
        .unwrap();

        // Price with low vol
        let market_low = create_option_market(base_date, spot, 0.15, 0.05, 0.02);
        let price_low = call.value(&market_low, base_date).unwrap().amount();

        // Price with high vol
        let market_high = create_option_market(base_date, spot, 0.35, 0.05, 0.02);
        let price_high = call.value(&market_high, base_date).unwrap().amount();

        // Property: Option value increases with volatility
        prop_assert!(
            price_high > price_low - 1e-6,
            "Higher vol should give higher price: vol=0.15 → {:.4}, vol=0.35 → {:.4}",
            price_low, price_high
        );
    }
}

#[test]
fn put_lower_bound_regression_deep_itm_flat_curve_case() {
    let spot = 50.0;
    let strike = 141.4882274604004;
    let vol = 0.1;
    let rate = 0.09285993274128063;
    let div_yield = 0.0;
    let time_to_expiry_days = 212i64;

    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let expiry = base_date + time::Duration::days(time_to_expiry_days);

    let put =
        test_utils::equity_option_european_put("PUT-LB-REGRESSION", "AAPL", strike, expiry, 1.0)
            .unwrap();

    let market = create_option_market(base_date, spot, vol, rate, div_yield);
    let put_price = put.value(&market, base_date).unwrap().amount();

    // Discounted strike less spot, evaluated offline over 212 ACT/365F days.
    let intrinsic = 84.059_191_662_232_42;
    let tolerance = scaled_tolerance(1e-4, intrinsic, 0.10);

    assert!(
        put_price >= intrinsic - tolerance,
        "Put price {:.4} < intrinsic {:.4} (tol={:.4})",
        put_price,
        intrinsic,
        tolerance
    );
}
