//! Paired European call and put references from QuantLib 1.43 BlackCalculator,
//! computed offline for 100 shares in USD, ACT/365F and continuous rates.
//! Each leg gets half the original absolute parity tolerance. This also
//! detects a common shift in the two prices that cancels in their spread.

use super::helpers::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_test_support::assertions::assert_positive;
use time::macros::date;

#[test]
fn test_put_call_parity_atm() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    let (expected_call, expected_put) = (1114.00313927822, 823.544766906626);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    assert_positive(call_pv, "ATM call PV");
    assert_positive(put_pv, "ATM put PV");
    in_range(call_pv, 500.0, 2000.0, "ATM call PV range");
    in_range(put_pv, 500.0, 2000.0, "ATM put PV range");

    approx_eq(call_pv, expected_call, 5.0, "call PV");
    approx_eq(put_pv, expected_put, 5.0, "put PV");
}

#[test]
fn test_put_call_parity_itm_call() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 90.0);
    let put = create_put(as_of, expiry, 90.0);
    let (expected_call, expected_put) = (1815.91896804146, 375.811120263918);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 5.0, "call PV");
    approx_eq(put_pv, expected_put, 5.0, "put PV");
}

#[test]
fn test_put_call_parity_otm_call() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 110.0);
    let put = create_put(as_of, expiry, 110.0);
    let (expected_call, expected_put) = (804.546049762817, 1266.63645803471);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.0);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 5.0, "call PV");
    approx_eq(put_pv, expected_put, 5.0, "put PV");
}

#[test]
fn test_put_call_parity_short_dated() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 04 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    let (expected_call, expected_put) = (531.307390174164, 457.162516540099);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 2.5, "call PV");
    approx_eq(put_pv, expected_put, 2.5, "put PV");
}

#[test]
fn test_put_call_parity_long_dated() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2026 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    let (expected_call, expected_put) = (1608.40476189852, 1048.17157785947);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.02);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 10.0, "call PV");
    approx_eq(put_pv, expected_put, 10.0, "put PV");
}

#[test]
fn test_put_call_parity_with_high_dividends() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    let (expected_call, expected_put) = (799.139655311022, 1080.99051868437);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.05, 0.08);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 7.5, "call PV");
    approx_eq(put_pv, expected_put, 7.5, "put PV");
}

#[test]
fn test_put_call_parity_zero_rates() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    let (expected_call, expected_put) = (996.119163395486, 996.119163395486);
    let market = build_standard_market(as_of, 100.0, 0.25, 0.0, 0.0);
    let call_pv = call.value(&market, as_of).unwrap().amount();
    let put_pv = put.value(&market, as_of).unwrap().amount();
    approx_eq(call_pv, expected_call, 2.5, "call PV");
    approx_eq(put_pv, expected_put, 2.5, "put PV");
}

#[test]
fn test_put_call_parity_across_volatilities() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    for (spot, vol, expected_call, expected_put) in [
        (100.0, 0.1, 548.076408465609, 257.618036094018),
        (100.0, 0.2, 924.094046317218, 633.635673945628),
        (100.0, 0.3, 1303.8884301073, 1013.43005773571),
        (100.0, 0.5, 2057.41735201553, 1766.95897964394),
        (100.0, 0.8, 3152.70405743575, 2862.24568506416),
    ] {
        let market = build_standard_market(as_of, spot, vol, 0.05, 0.02);
        let call_pv = call.value(&market, as_of).unwrap().amount();
        let put_pv = put.value(&market, as_of).unwrap().amount();
        approx_eq(call_pv, expected_call, 5.0, "call PV");
        approx_eq(put_pv, expected_put, 5.0, "put PV");
    }
}

#[test]
fn test_put_call_parity_across_spot_levels() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = create_call(as_of, expiry, 100.0);
    let put = create_put(as_of, expiry, 100.0);
    for (spot, vol, expected_call, expected_put) in [
        (80.0, 0.25, 272.089282471544, 1941.92084062371),
        (90.0, 0.25, 608.948464591039, 1298.63505748133),
        (100.0, 0.25, 1114.00313927822, 823.544766906626),
        (110.0, 0.25, 1769.34239721272, 498.739059579259),
        (120.0, 0.25, 2541.36815929548, 290.619856400136),
    ] {
        let market = build_standard_market(as_of, spot, vol, 0.05, 0.02);
        let call_pv = call.value(&market, as_of).unwrap().amount();
        let put_pv = put.value(&market, as_of).unwrap().amount();
        approx_eq(call_pv, expected_call, 5.0, "call PV");
        approx_eq(put_pv, expected_put, 5.0, "put PV");
    }
}
