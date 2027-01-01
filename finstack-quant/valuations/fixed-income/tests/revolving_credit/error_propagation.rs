//! Invalid inputs surface as errors instead of silently pricing a default:
//! a non-finite utilization in a fee-tier lookup, and an unknown
//! `pricing_model` override.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

#[test]
fn fee_tier_lookup_rejects_non_finite_utilization() {
    let fees = RevolvingCreditFees::flat(25.0, 10.0, 0.0).expect("fees");
    assert!(fees.commitment_fee_bp(f64::NAN).is_err());
    assert!(fees.usage_fee_bp(f64::INFINITY).is_err());
    assert!(
        fees.commitment_fee_bp_at(f64::NAN, date!(2025 - 06 - 01))
            .is_err()
    );
    assert!(
        fees.usage_fee_bp_at(f64::NAN, date!(2025 - 06 - 01))
            .is_err()
    );
    // A finite utilization selects the tier.
    assert_eq!(fees.commitment_fee_bp(0.4).expect("tier"), 25.0);
    assert_eq!(fees.usage_fee_bp(0.4).expect("tier"), 10.0);
}

#[test]
fn unknown_pricing_model_override_is_an_error() {
    let as_of = date!(2025 - 01 - 01);
    let usd = |amount: f64| Money::new(amount, Currency::USD).expect("money");
    let mut facility = RevolvingCredit::builder()
        .id("RC-MODEL".into())
        .commitment(usd(10_000_000.0))
        .drawn(usd(5_000_000.0))
        .issue_date(as_of)
        .maturity(date!(2027 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::default())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("facility");
    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360))
        .expect("insert market curve");
    assert!(facility.value(&market, as_of).is_ok());

    facility.attributes = Attributes::new().with_meta("pricing_model", "not_a_model");
    let err = facility
        .value(&market, as_of)
        .expect_err("unknown model must not fall back to discounting");
    assert!(err.to_string().contains("not_a_model"), "{err}");
}
