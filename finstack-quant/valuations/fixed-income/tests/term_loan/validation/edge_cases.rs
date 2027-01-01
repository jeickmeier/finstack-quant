//! Edge case and boundary condition tests.

use finstack_quant_cashflows::builder::CouponType;
use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_fixed_income::loan_terms::{CommitmentStep, DrawEvent};
use finstack_quant_valuations_fixed_income::term_loan::{
    CommitmentFeeBase, DdtlSpec, OidPolicy, TermLoan,
};
use time::macros::date;

use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;

#[test]
fn loan_target_and_installments_preserve_the_last_integer_unit() {
    let mut loan = TermLoan::example().unwrap();
    let limit = Money::from((1_i64 << 53, Currency::USD));
    let extra = Money::from(((1_i64 << 53) + 1, Currency::USD));
    loan.notional_limit = limit;
    for rule in [
        AmortizationSpec::LinearTo {
            final_notional: extra,
        },
        AmortizationSpec::CustomPrincipal {
            items: vec![(loan.maturity, extra)],
        },
        AmortizationSpec::Sculpted {
            items: vec![(loan.maturity, extra)],
        },
    ] {
        loan.amortization = rule;
        assert!(loan.validate().is_err());
    }
    loan.amortization = AmortizationSpec::LinearTo {
        final_notional: limit,
    };
    loan.validate().expect("funded exact target");
}

#[test]
fn test_zero_coupon_loan() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-ZERO".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(0, 1),
        }) // Zero coupon
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let pv = loan.value(&market, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    // Should be deeply discounted
    assert!(pv.amount() < 10_000_000.0);
}

#[test]
fn test_very_short_maturity() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-SHORT".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2025 - 04 - 01)) // 3 months
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::quarterly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let pv = loan.value(&market, as_of);

    // Assert
    assert!(pv.is_ok());
}

#[test]
fn test_very_long_maturity() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-LONG".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2055 - 01 - 01)) // 30 years
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(6, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    let disc_curve = flat_discount("USD-OIS", as_of, 0.05, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let pv = loan.value(&market, as_of);

    // Assert
    assert!(pv.is_ok());
}

#[test]
fn test_negative_rate_environment() {
    // Arrange
    let as_of = date!(2025 - 01 - 01);
    let loan = TermLoan::builder()
        .id("TL-NEGRATE".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(as_of)
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .attributes(Default::default())
        .build()
        .unwrap();

    // Negative discount rate
    let disc_curve = flat_discount("USD-OIS", as_of, -0.01, DayCount::Act360);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    // Act
    let pv = loan.value(&market, as_of);

    // Assert
    assert!(pv.is_ok());
    let pv = pv.unwrap();
    // Should be valued above par in negative rate environment
    assert!(pv.amount() > 10_000_000.0);
}

// DDTL draw capacity validation (m4) -- `TermLoan::build()` validates the contract

/// Build a 5Y fixed-rate loan carrying `ddtl`, returning the validation result.
fn build_ddtl_loan(ddtl: DdtlSpec) -> finstack_quant_core::Result<TermLoan> {
    TermLoan::builder()
        .id("TL-DDTL".into())
        .currency(Currency::USD)
        .notional_limit(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .issue_date(date!(2025 - 01 - 01))
        .maturity(date!(2030 - 01 - 01))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        })
        .frequency(Tenor::semi_annual())
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::ModifiedFollowing)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::from("USD-OIS"))
        .amortization(AmortizationSpec::None)
        .coupon_type(CouponType::Cash)
        .ddtl_opt(Some(ddtl))
        .attributes(Default::default())
        .build()
}

#[test]
fn test_ddtl_draws_exceeding_commitment_rejected() {
    // Cumulative draws ($6M + $6M = $12M) exceed $10M commitment
    let result = build_ddtl_loan(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2027 - 01 - 01),
        draws: vec![
            DrawEvent {
                date: date!(2025 - 06 - 01),
                amount: Money::new(6_000_000.0, Currency::USD).expect("valid money fixture"),
            },
            DrawEvent {
                date: date!(2026 - 01 - 01),
                amount: Money::new(6_000_000.0, Currency::USD).expect("valid money fixture"),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    });
    let err = result.expect_err("should reject draws exceeding commitment");
    assert!(
        err.to_string()
            .contains("cumulative DDTL draws exceed the effective commitment"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_ddtl_draws_within_commitment_accepted() {
    // Cumulative draws ($4M + $4M = $8M) within $10M
    let result = build_ddtl_loan(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2027 - 01 - 01),
        draws: vec![
            DrawEvent {
                date: date!(2025 - 06 - 01),
                amount: Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
            },
            DrawEvent {
                date: date!(2026 - 01 - 01),
                amount: Money::new(4_000_000.0, Currency::USD).expect("valid money fixture"),
            },
        ],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    });
    assert!(result.is_ok(), "draws within commitment should be accepted");
}

// Negative OID percentage validation (n3)

#[test]
fn test_negative_oid_bp_rejected() {
    let result = build_ddtl_loan(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2027 - 01 - 01),
        draws: vec![],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldBp(rust_decimal_macros::dec!(-100))),
    });
    let err = result.expect_err("negative OID basis points should be rejected");
    assert!(
        err.to_string().contains("ddtl.oid_policy"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_zero_oid_bp_accepted() {
    let result = build_ddtl_loan(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2027 - 01 - 01),
        draws: vec![],
        commitment_steps: vec![],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: Some(OidPolicy::WithheldBp(rust_decimal_macros::dec!(0))),
    });
    assert!(result.is_ok(), "zero OID basis points should be valid");
}

#[test]
fn test_ddtl_commitment_step_fee_rejected() {
    // Term-loan DDTL steps carry no reduction fee; a non-zero reduction_fee_bp would be inert.
    let result = build_ddtl_loan(DdtlSpec {
        commitment: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        availability_start: date!(2025 - 01 - 01),
        availability_end: date!(2027 - 01 - 01),
        draws: vec![],
        commitment_steps: vec![CommitmentStep {
            date: date!(2026 - 01 - 01),
            amount: Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            reduction_fee_bp: rust_decimal_macros::dec!(25),
        }],
        usage_fee_bp: rust_decimal_macros::dec!(0),
        commitment_fee_bp: rust_decimal_macros::dec!(0),
        fee_base: CommitmentFeeBase::Undrawn,
        oid_policy: None,
    });
    let err = result.expect_err("a DDTL step reduction fee must be rejected");
    assert!(
        err.to_string().contains("fee_bp must be 0"),
        "unexpected error: {err}"
    );
}

#[test]
fn step_remaining_rejects_above_notional_and_increasing_targets() {
    let build = |amort: AmortizationSpec| {
        TermLoan::builder()
            .id("TL-STEP-REM".into())
            .currency(Currency::USD)
            .notional_limit(Money::new(10_000_000.0, Currency::USD).expect("money"))
            .issue_date(date!(2025 - 01 - 01))
            .maturity(date!(2028 - 01 - 01))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            })
            .frequency(Tenor::annual())
            .quote_compounding(finstack_quant_core::math::Compounding::ANNUAL)
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .business_day_convention(BusinessDayConvention::Unadjusted)
            .stub(StubKind::None)
            .discount_curve_id(CurveId::from("USD-OIS"))
            .amortization(amort)
            .coupon_type(CouponType::Cash)
            .attributes(Default::default())
            .build()
    };

    // Decision #16A: valid non-increasing targets <= notional_limit succeed.
    assert!(
        build(AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date!(2026 - 01 - 01),
                    Money::new(7_000_000.0, Currency::USD).expect("money"),
                ),
                (
                    date!(2027 - 01 - 01),
                    Money::new(5_000_000.0, Currency::USD).expect("money"),
                ),
            ],
        })
        .is_ok()
    );

    // Target exceeding notional_limit must fail.
    let err = build(AmortizationSpec::StepRemaining {
        schedule: vec![(
            date!(2026 - 01 - 01),
            Money::new(12_000_000.0, Currency::USD).expect("money"),
        )],
    })
    .expect_err("target > notional_limit must error");
    assert!(err.to_string().contains("notional_limit"), "{err}");

    // Increasing target balance must fail.
    let err = build(AmortizationSpec::StepRemaining {
        schedule: vec![
            (
                date!(2026 - 01 - 01),
                Money::new(5_000_000.0, Currency::USD).expect("money"),
            ),
            (
                date!(2027 - 01 - 01),
                Money::new(7_000_000.0, Currency::USD).expect("money"),
            ),
        ],
    })
    .expect_err("increasing target balance must error");
    assert!(err.to_string().contains("non-increasing"), "{err}");
}
