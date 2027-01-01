//! Revolving credit construction and validation tests.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{FeeTier, FloatingRateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};
use rust_decimal::Decimal;
use time::macros::date;

fn floating_rate_spec(forward_curve_id: &str, spread_bp: f64) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: forward_curve_id.into(),
        forward_curve_id: Some(CurveId::new(forward_curve_id)),
        spread_bp: Decimal::try_from(spread_bp).expect("valid literal"),
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_cap_bp: None,
        all_in_floor_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: None,
        compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
        overnight_basis: None,
        index_day_count: None,
    }
}

#[test]
fn test_builder_fixed_rate_facility() {
    // Arrange & Act
    let facility = RevolvingCredit::builder()
        .id("RC-FIXED-001".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2028 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        }) // 5%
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
        .build();

    // Assert
    assert!(facility.is_ok());
    let facility = facility.unwrap();
    assert_eq!(facility.id.as_str(), "RC-FIXED-001");
    assert!(matches!(facility.rate, RateSpec::Fixed { .. }));
}

#[test]
fn test_builder_floating_rate_facility() {
    // Arrange & Act
    let facility = RevolvingCredit::builder()
        .id("RC-FLOAT-001".into())
        .commitment(Money::new(20_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Floating(floating_rate_spec("USD-SOFR-3M", 250.0)))
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees::flat(30.0, 15.0, 8.0).unwrap())
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build();

    // Assert
    assert!(facility.is_ok());
    let facility = facility.unwrap();
    assert!(matches!(facility.rate, RateSpec::Floating { .. }));
}

#[test]
fn test_builder_with_tiered_fees() {
    // Arrange & Act
    let facility = RevolvingCredit::builder()
        .id("RC-TIERED-001".into())
        .commitment(Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(0.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(55, 3),
        })
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .fees(RevolvingCreditFees {
            upfront_fee: None,
            commitment_fee_tiers: vec![
                FeeTier {
                    threshold: Decimal::ZERO,
                    bp: Decimal::try_from(10.0).expect("valid literal"),
                },
                FeeTier {
                    threshold: Decimal::try_from(0.5).expect("valid literal"),
                    bp: Decimal::try_from(15.0).expect("valid literal"),
                },
                FeeTier {
                    threshold: Decimal::try_from(0.75).expect("valid literal"),
                    bp: Decimal::try_from(20.0).expect("valid literal"),
                },
            ],
            usage_fee_tiers: vec![FeeTier {
                threshold: Decimal::ZERO,
                bp: Decimal::try_from(25.0).expect("valid literal"),
            }],
            facility_fee_bp: 5.0,
            steps: Vec::new(),
        })
        .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
        .discount_curve_id("USD-OIS".into())
        .recovery_rate(0.0)
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build();

    // Assert
    assert!(facility.is_ok());
}

#[test]
fn test_validation_maturity_after_commitment() {
    // Arrange & Act - maturity before commitment should fail
    let facility = RevolvingCredit::builder()
        .id("RC-INVALID-001".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2030 - 01 - 01))
        .maturity(date!(2025 - 01 - 01)) // Before commitment!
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
        .build();

    // Assert - invalid date ordering is rejected during construction.
    assert!(facility.is_err());
}

#[test]
fn test_validation_drawn_within_commitment() {
    // Arrange & Act - drawn > commitment should fail
    let facility = RevolvingCredit::builder()
        .id("RC-OVERDRAWN".into())
        .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .drawn(Money::new(15_000_000.0, Currency::USD).expect("valid money fixture")) // Over commitment!
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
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
        .build();

    // Assert - overdrawn facilities are rejected during construction.
    assert!(facility.is_err());
}
