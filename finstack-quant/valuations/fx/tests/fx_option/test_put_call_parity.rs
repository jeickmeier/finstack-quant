//! Independent Garman-Kohlhagen call, put and forward quotes for EUR/USD.
//! The three fixed prices obey put-call parity at each strike and maturity.

use super::helpers::*;
use finstack_quant_core::{
    dates::Date,
    market_data::context::MarketContext,
    money::Money,
    types::{Attributes, CurveId, InstrumentId},
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fx::{FxSpotBasis, fx_forward::FxForward};
use time::macros::date;

fn assert_forward(
    market: &MarketContext,
    as_of: Date,
    expiry: Date,
    strike: f64,
    notional: f64,
    expected: f64,
) {
    let forward = FxForward::builder()
        .spot_basis(FxSpotBasis::Cash)
        .id(InstrumentId::new("EURUSD-PARITY"))
        .base_currency(BASE)
        .quote_currency(QUOTE)
        .maturity(expiry)
        .notional(Money::new(notional, BASE).expect("EUR notional"))
        .contract_rate_opt(Some(strike))
        .domestic_discount_curve_id(CurveId::new(DOMESTIC_ID))
        .foreign_discount_curve_id(CurveId::new(FOREIGN_ID))
        .attributes(Attributes::new())
        .build()
        .expect("FX forward");
    let pv = forward.value(market, as_of).expect("forward price");
    assert_approx_eq(pv.amount(), expected, 1e-10, 1e-7, "USD forward PV");
}

// QuantLib 1.43 BlackCalculator pairs with cash spot and ACT/365F. Check
// both USD premiums within numerical roundoff before the parity invariant.
fn assert_premiums(call: f64, put: f64, expected_call: f64, expected_put: f64) {
    assert_approx_eq(call, expected_call, 1e-10, 1e-7, "USD call premium");
    assert_approx_eq(put, expected_put, 1e-10, 1e-7, "USD put premium");
}

#[test]
fn test_put_call_parity_atm() {
    // Arrange: ATM call and put
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        82_837.193_474_097_48,
        59_248.871_128_481_43,
    );

    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        23_588.322_345_616_056,
    );

    assert_eq!(strike, params.spot);
    assert!(call_pv.amount() > 0.0, "Exactly ATM call has time value");
    assert!(put_pv.amount() > 0.0, "Exactly ATM put has time value");
}

#[test]
fn test_put_call_parity_itm() {
    // Arrange: ITM call (OTM put)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.10; // ITM for call (spot = 1.20)

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        144_235.049_430_963_6,
        23_610.149_667_373_436,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        120_624.899_763_590_18,
    );
}

#[test]
fn test_put_call_parity_otm() {
    // Arrange: OTM call (ITM put)
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.35; // OTM for call (spot = 1.20)

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        29_038.619_709_817_72,
        151_005.163_491_163_2,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        -121_966.543_781_345_48,
    );
}

#[test]
fn test_put_call_parity_high_vol() {
    // Arrange: High volatility environment
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::high_vol();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        175_683.359_607_811_03,
        152_095.037_262_194_94,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        23_588.322_345_616_056,
    );
}

#[test]
fn test_put_call_parity_steep_carry() {
    // Arrange: Steep interest rate differential
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::steep_carry();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        95_545.802_262_038_15,
        48_837.504_530_392_14,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        46_708.297_731_646_01,
    );
}

#[test]
fn test_put_call_parity_short_dated() {
    // Arrange: 1M option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 02 - 01);
    let strike = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        21_923.523_738_840_555,
        19_888.626_804_011_677,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        2_034.896_934_828_877_4,
    );
}

#[test]
fn test_put_call_parity_long_dated() {
    // Arrange: 5Y option
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2029 - 01 - 01);
    let strike = 1.20;

    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let put = build_put_option(as_of, expiry, strike, 1_000_000.0);
    let params = MarketParams::atm();
    let market = build_market_context(as_of, params);

    // Act
    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();
    assert_premiums(
        call_pv.amount(),
        put_pv.amount(),
        205_554.325_161_677_2,
        96_821.362_812_414_58,
    );
    assert_forward(
        &market,
        as_of,
        expiry,
        strike,
        1_000_000.0,
        108_732.962_349_262_63,
    );
}

#[test]
fn test_put_call_parity_different_notionals() {
    // Arrange: Various notional sizes
    for (notional, expected_call, expected_put, rhs) in [
        (
            100_000.0,
            8_283.719_347_409_748,
            5_924.887_112_848_143,
            2_358.832_234_561_606,
        ),
        (
            1_000_000.0,
            82_837.193_474_097_48,
            59_248.871_128_481_43,
            23_588.322_345_616_056,
        ),
        (
            10_000_000.0,
            828_371.934_740_974_8,
            592_488.711_284_814_3,
            235_883.223_456_160_57,
        ),
    ] {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let strike = 1.20;

        let call = build_call_option(as_of, expiry, strike, notional);
        let put = build_put_option(as_of, expiry, strike, notional);
        let params = MarketParams::atm();
        let market = build_market_context(as_of, params);

        // Act
        let call_pv = call.value(&market, as_of).unwrap();
        let put_pv = put.value(&market, as_of).unwrap();
        assert_premiums(
            call_pv.amount(),
            put_pv.amount(),
            expected_call,
            expected_put,
        );

        assert_forward(&market, as_of, expiry, strike, notional, rhs);
    }
}
