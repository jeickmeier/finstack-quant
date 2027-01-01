//! DV01 (interest rate sensitivity) tests for revolving credit.

use finstack_quant_cashflows::builder::FloatingRateSpec;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::test_helpers::flat_forward_curve;

#[test]
fn test_dv01_sensitivity() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let facility = RevolvingCredit::builder()
        .id("RC-DV01-001".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2028 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(25.0, 10.0, 5.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.04, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let result = facility.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dv01],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let result = result.unwrap();
    let dv01 = *result.get_measures().get("dv01").unwrap();

    // DV01 should be finite and non-zero
    assert!(dv01.is_finite());
    assert!(dv01.abs() > 0.0, "DV01 should not be zero");
}

/// Floating-rate DV01 must capture forward-curve re-projection, not just
/// re-discounting of frozen projected cashflows.
///
/// A fully drawn quarterly floater at zero spread over its own funding curve
/// is (near) a par floater: the higher coupons after a parallel up-bump almost
/// exactly offset the heavier discounting, so its DV01 is a small fraction of
/// the equivalent fixed-rate facility's DV01. If the bump only re-discounted
/// fixed cashflows, the two DV01s would be nearly equal.
#[test]
fn floating_dv01_reflects_forward_reprojection() {
    let as_of = date!(2025 - 01 - 01);
    let rate = 0.04;
    let commitment = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");

    let build = |id: &str, rate: RateSpec| -> RevolvingCredit {
        RevolvingCredit::builder()
            .id(id.into())
            .commitment(commitment)
            .drawn(commitment) // fully drawn: pure interest-rate exposure
            .issue_date(as_of)
            .maturity(date!(2030 - 01 - 01))
            .rate(rate)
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
            .unwrap()
    };

    let floating = build(
        "RC-DV01-FLOAT",
        RateSpec::Floating(FloatingRateSpec {
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: Some("USD-SOFR-3M".into()),
            spread_bp: rust_decimal::Decimal::ZERO,
            gearing: rust_decimal::Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_cap_bp: None,
            all_in_floor_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            overnight_basis: None,
            index_day_count: None,
        }),
    );
    let fixed = build(
        "RC-DV01-FIXED",
        RateSpec::Fixed {
            rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("exact fixture rate"),
        },
    );

    let market = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, rate, DayCount::Act360))
        .expect("insert market curve")
        .insert(flat_forward_curve(rate, as_of, "USD-SOFR-3M"))
        .expect("insert market curve");

    let dv01_of = |facility: &RevolvingCredit| -> f64 {
        let result = facility
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Dv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();
        *result.get_measures().get("dv01").unwrap()
    };

    let dv01_fixed = dv01_of(&fixed);
    let dv01_float = dv01_of(&floating);

    assert!(
        dv01_fixed < -1_000.0,
        "5y fully drawn fixed facility should carry large negative DV01, got {dv01_fixed}"
    );
    assert!(
        dv01_float.abs() < 0.25 * dv01_fixed.abs(),
        "par floater DV01 ({dv01_float}) should be a small fraction of the fixed-rate \
         DV01 ({dv01_fixed}); near-equal magnitudes mean the bump re-discounted frozen \
         cashflows instead of re-projecting the floating leg"
    );
}
