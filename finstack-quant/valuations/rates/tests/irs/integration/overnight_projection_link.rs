//! A compounded overnight leg projected off a discount curve that publishes
//! its own overnight projection, while the swap discounts on another curve.
//!
//! One SOFR quarter, 2024-01-02 to 2024-04-02, valued on 2024-01-01:
//! pay 4% fixed (30/360, one 90/360 period), receive SOFR compounded in
//! arrears with no lookback on 1,000,000 USD. The floating leg projects off
//! `OIS` (flat 5%) and both legs discount on `XCCY` (flat 3%). Both flat
//! curves are continuously compounded on ACT/365F from 2024-01-01, so
//! `DF(t) = exp(-rate * days / 365)`.
//!
//! References were prepared outside Finstack with 50-digit decimal
//! arithmetic. Assumptions: 2024-01-02 and 2024-04-02 are business days on
//! the New York and SOFR calendars (QuantLib 1.43 `UnitedStates` SOFR,
//! GovernmentBond, FederalReserve and Settlement agree), so no accrual or
//! payment date moves and payment is on 2024-04-02. With no lookback the
//! daily factors `DF(d_i) / DF(d_{i+1})` over consecutive business days
//! telescope to `DF_OIS(start) / DF_OIS(end)` whatever the interior
//! holidays are.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, InputError};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_test_support::date::date;
use std::sync::Arc;

fn as_of() -> Date {
    date(2024, 1, 1)
}

fn swap() -> InterestRateSwap {
    let mut swap = InterestRateSwap::example().expect("example swap");
    swap.notional = Money::from((1_000_000_i64, Currency::USD));
    swap.fixed_leg.end = date(2024, 4, 2);
    swap.float_leg.end = swap.fixed_leg.end;
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = "OIS".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());
    swap.fixed_leg.discount_curve_id = "XCCY".into();
    swap.float_leg.discount_curve_id = "XCCY".into();
    swap
}

fn flat(id: &str, rate: f64) -> DiscountCurve {
    DiscountCurve::flat(id, as_of(), rate, DayCount::Act365F).expect("flat curve")
}

/// `OIS` registered as its own overnight projection.
fn linked_market() -> MarketContext {
    let mut market = MarketContext::new()
        .insert(flat("XCCY", 0.03))
        .expect("insert XCCY");
    market
        .insert_discount_with_projection(
            Arc::new(flat("OIS", 0.05)),
            Some(OvernightProjection {
                index_id: "USD-SOFR-OIS".into(),
                projection_curve_id: "OIS".into(),
            }),
        )
        .expect("link OIS to itself");
    market
}

/// The same two curves with no projection role published for `OIS`.
fn unlinked_market() -> MarketContext {
    MarketContext::new()
        .insert(flat("XCCY", 0.03))
        .expect("insert XCCY")
        .insert(flat("OIS", 0.05))
        .expect("insert OIS")
}

// One microdollar on 1,000,000 notional. The exact references below are
// rounded to 1e-9 USD, and a binary64 product of the 62 daily factors
// differs from the exact coupon by 4e-10 USD.
const USD_TOLERANCE: f64 = 1e-6;

#[test]
fn self_linked_overnight_projection_sets_the_coupon_off_its_own_curve() {
    let schedule = swap()
        .cashflow_schedule(&linked_market(), as_of())
        .expect("schedule");
    let coupons: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Floating)
        .collect();
    assert_eq!(coupons.len(), 1);
    assert_eq!(coupons[0].get_date(), date(2024, 4, 2));
    // Received coupon: 1,000,000 * (exp(0.05 * 91 / 365) - 1), from
    // DF_OIS(2024-01-02) / DF_OIS(2024-04-02) over 91 calendar days.
    let expected = 12_543.774_790_187;
    let amount = coupons[0].get_amount().amount();
    assert!(
        (amount - expected).abs() < USD_TOLERANCE,
        "floating coupon {amount}, reference {expected}"
    );
}

#[test]
fn self_linked_overnight_projection_is_discounted_on_the_other_curve() {
    let value = swap().value(&linked_market(), as_of()).expect("value");
    // Pay fixed: (12,543.774790187 - 10,000) * exp(-0.03 * 92 / 365).
    // Fixed coupon 1,000,000 * 4% * 90/360; both coupons pay on 2024-04-02,
    // 92 calendar days after the valuation date, discounted on XCCY.
    let expected = 2_524.612_212_825;
    assert_eq!(value.currency(), Currency::USD);
    assert!(
        (value.amount() - expected).abs() < USD_TOLERANCE,
        "swap value {}, reference {expected}",
        value.amount()
    );
}

#[test]
fn unlinked_discount_curve_is_not_an_overnight_projection() {
    let error = swap()
        .value(&unlinked_market(), as_of())
        .expect_err("OIS publishes no projection role");
    assert!(
        matches!(error, Error::Input(InputError::WrongCurveType { .. })),
        "{error:?}"
    );
}
