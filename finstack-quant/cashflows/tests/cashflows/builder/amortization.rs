//! Tests for amortization and notional functionality.
use finstack_quant_cashflows::builder::{AmortizationSpec, Notional};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;

#[test]
fn test_notional_par() {
    let notional = Notional::par(1_000_000.0, Currency::USD).expect("valid notional fixture");

    assert_eq!(notional.initial.amount(), 1_000_000.0);
    assert_eq!(notional.initial.currency(), Currency::USD);
    assert!(matches!(notional.amort, AmortizationSpec::None));
    assert!(Notional::par(-1.0, Currency::USD).is_err());
}

#[test]
fn exact_balloon_and_intrinsic_notional_checks_are_separate() {
    let initial = Money::from((1_i64 << 53, Currency::USD));
    let target = Money::from(((1_i64 << 53) + 1, Currency::USD));
    let terms = Notional::new(
        initial,
        AmortizationSpec::LinearTo {
            final_notional: target,
        },
    )
    .expect("a draw could fund the extra unit");
    assert!(terms.validate().is_err());
    let json = serde_json::to_string(&terms).unwrap();
    assert_eq!(serde_json::from_str::<Notional>(&json).unwrap(), terms);
    let mut invalid = serde_json::to_value(&terms).unwrap();
    invalid["initial"]["amount"] = serde_json::json!("-1");
    assert!(serde_json::from_value::<Notional>(invalid).is_err());
}

#[test]
fn nonfinite_amortization_weights_cannot_serialize_to_null() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let rule = AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            final_notional: None,
            weights: vec![1.0, invalid],
        };
        assert!(serde_json::to_string(&rule).is_err());
        assert!(serde_json::to_value(&rule).is_err());
    }
}

#[test]
fn test_notional_currency() {
    let notional = Notional::par(500_000.0, Currency::EUR).expect("valid notional fixture");
    assert_eq!(notional.currency(), Currency::EUR);
}

#[test]
fn test_amortization_spec_none_validation() {
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::None,
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_linear_to_validation_ok() {
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::LinearTo {
            final_notional: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        },
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_linear_to_validation_currency_mismatch() {
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::LinearTo {
            final_notional: Money::new(500_000.0, Currency::EUR).expect("valid money fixture"), // Different currency
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn test_amortization_spec_linear_to_validation_final_exceeds_initial() {
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::LinearTo {
            final_notional: Money::new(1_500_000.0, Currency::USD).expect("valid money fixture"), // Exceeds initial
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn test_amortization_spec_step_remaining_validation_ok() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();
    let date2 = Date::from_calendar_date(2025, time::Month::June, 1).unwrap();

    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date1,
                    Money::new(750_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    date2,
                    Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        },
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_step_remaining_validation_unsorted_dates_rejected() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();
    let date2 = Date::from_calendar_date(2025, time::Month::June, 1).unwrap();

    // Intentionally unsorted input (later date first)
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date2,
                    Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    date1,
                    Money::new(750_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn test_amortization_spec_step_remaining_validation_duplicate_dates_rejected() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();

    // Duplicate same date
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date1,
                    Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    date1,
                    Money::new(700_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn test_amortization_spec_step_remaining_validation_currency_mismatch() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();

    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date1,
                    Money::new(750_000.0, Currency::EUR).expect("valid money fixture"),
                ), // Different currency
            ],
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn step_remaining_increases_require_funding_before_target() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();
    let date2 = Date::from_calendar_date(2025, time::Month::June, 1).unwrap();

    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining {
            schedule: vec![
                (
                    date1,
                    Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    date2,
                    Money::new(750_000.0, Currency::USD).expect("valid money fixture"),
                ), // Requires an intervening draw or PIK capitalization.
            ],
        },
    };

    let result = notional.validate();
    assert!(
        result.is_ok(),
        "structural validation cannot know future funding"
    );
    let mut builder = finstack_quant_cashflows::builder::CashFlowSchedule::builder();
    let _ = builder
        .principal(
            notional.initial,
            Date::from_calendar_date(2025, time::Month::January, 1).unwrap(),
            Date::from_calendar_date(2025, time::Month::December, 1).unwrap(),
        )
        .amortization(notional.amort);
    assert!(
        builder
            .build(None)
            .expect_err("unfunded increase must fail at its effective date")
            .to_string()
            .contains("exceeds outstanding principal")
    );
}

#[test]
fn test_amortization_spec_percent_per_period_validation() {
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::PercentOfOriginalPerPeriod {
            fraction: rust_decimal::Decimal::new(5, 2),
        },
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_custom_principal_validation_ok() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();

    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::CustomPrincipal {
            items: vec![(
                date1,
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
            )],
        },
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_custom_principal_validation_currency_mismatch() {
    let date1 = Date::from_calendar_date(2025, time::Month::March, 1).unwrap();

    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::CustomPrincipal {
            items: vec![
                (
                    date1,
                    Money::new(100_000.0, Currency::EUR).expect("valid money fixture"),
                ), // Different currency
            ],
        },
    };

    let result = notional.validate();
    assert!(result.is_err());
}

#[test]
fn test_amortization_spec_default() {
    let default_spec = AmortizationSpec::default();
    assert!(matches!(default_spec, AmortizationSpec::None));
}

#[test]
fn per_period_fractions_require_exact_decimal_strings_and_closed_unit_interval() {
    use rust_decimal::Decimal;
    use serde_json::json;

    let initial = Money::from((1_i64, Currency::USD));
    for variant in [
        "percent_of_original_per_period",
        "percent_of_remaining_per_period",
    ] {
        for fraction in [
            "0",
            "0.0000000000000000000000000001",
            "0.1234567890123456789012345678",
            "1",
        ] {
            let value = json!({(variant): {"fraction": fraction}});
            let rule = serde_json::from_value::<AmortizationSpec>(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(&rule).unwrap(), value);
            Notional::new(initial, rule).unwrap().validate().unwrap();
        }
        for payload in [
            json!({"pct": 0.05}),
            json!({"fraction": "0.05", "pct": 0.05}),
            json!({"fraction": 0.05}),
            json!({"fraction": 1}),
            json!({"fraction": "-1e-28"}),
            json!({"fraction": "1.0000000000000000000000000001"}),
            json!({"fraction": "1e-29"}),
            json!({"fraction": "5%"}),
        ] {
            let value = json!({(variant): payload});
            assert!(
                serde_json::from_value::<AmortizationSpec>(value.clone()).is_err(),
                "{value}"
            );
        }
    }
    for fraction in [-Decimal::new(1, 28), Decimal::ONE + Decimal::new(1, 28)] {
        for rule in [
            AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
            AmortizationSpec::PercentOfRemainingPerPeriod { fraction },
        ] {
            assert!(serde_json::to_value(&rule).is_err());
            assert!(Notional::new(initial, rule).is_err());
        }
    }
}

#[test]
fn test_amortization_spec_step_remaining_empty_ok() {
    // Empty schedule means no amortization events - should be valid
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::StepRemaining { schedule: vec![] },
    };

    let result = notional.validate();
    assert!(
        result.is_ok(),
        "Empty step schedule should be valid (no amortization)"
    );
}

#[test]
fn test_amortization_spec_custom_principal_empty_ok() {
    // Empty custom principal means no exchanges - should be valid
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::CustomPrincipal { items: vec![] },
    };

    let result = notional.validate();
    assert!(
        result.is_ok(),
        "Empty custom principal should be valid (no exchanges)"
    );
}

#[test]
fn test_amortization_spec_linear_to_zero_ok() {
    // Full amortization to zero is a valid scenario (e.g., fully amortizing loan)
    let notional = Notional {
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::LinearTo {
            final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        },
    };

    let result = notional.validate();
    assert!(
        result.is_ok(),
        "Linear amortization to zero should be valid"
    );
}

// Amortization Computation Tests (Golden Values)

mod computation {
    use super::*;
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use rust_decimal::Decimal;
    use time::Month;

    /// Helper to create a standard fixed coupon spec for amortization tests
    fn standard_fixed_spec() -> FixedCouponSpec {
        FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Following,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        }
    }

    #[test]
    fn dated_installments_cannot_reuse_prepayment_credit() {
        use finstack_quant_cashflows::builder::{PrepaymentApplicationOrder, PrincipalEventSpec};

        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let early = Date::from_calendar_date(2025, Month::March, 15).unwrap();
        let first = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let end = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let usd = |n: i64| Money::from((n, Currency::USD));
        for order in [
            PrepaymentApplicationOrder::InverseOrder,
            PrepaymentApplicationOrder::ForwardOrder,
            PrepaymentApplicationOrder::ProRata,
        ] {
            let build = |last| {
                CashFlowSchedule::builder()
                    .principal(usd(100), issue, end)
                    .prepayment_application_order(order)
                    .add_principal_event(PrincipalEventSpec::new(
                        early,
                        early,
                        usd(-30),
                        CFKind::PrePayment,
                    ))
                    .amortization(AmortizationSpec::CustomPrincipal {
                        items: vec![(first, usd(80)), (end, usd(last))],
                    })
                    .fixed_cf(standard_fixed_spec())
                    .build(None)
            };
            let schedule = build(20).unwrap();
            let paid: f64 = schedule
                .get_flows()
                .iter()
                .filter(|flow| flow.get_kind() == CFKind::Amortization)
                .map(|flow| flow.get_amount().amount())
                .sum();
            assert_eq!(paid, 70.0);
            assert!(build(21).is_err());
        }
    }

    #[test]
    fn balloon_uses_funding_available_on_the_active_boundary() {
        use finstack_quant_cashflows::builder::{LevelPaymentResetPolicy, PrincipalEventSpec};

        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let draw = Date::from_calendar_date(2025, Month::March, 15).unwrap();
        let end = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let usd = |n: i64| Money::from((n, Currency::USD));
        let rules = |target| {
            [
                AmortizationSpec::LinearTo {
                    final_notional: usd(target),
                },
                AmortizationSpec::WeightedSchedule {
                    start: None,
                    end: None,
                    weights: vec![1.0],
                    final_notional: Some(usd(target)),
                },
                AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: Some(usd(target)),
                    amortization_periods: None,
                    reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                },
            ]
        };
        let build = |rule, date, kind| {
            CashFlowSchedule::builder()
                .principal(usd(100), issue, end)
                .add_principal_event(PrincipalEventSpec::new(date, date, usd(1), kind))
                .amortization(rule)
                .fixed_cf(standard_fixed_spec())
                .build(None)
        };
        for (feasible, impossible) in rules(101).into_iter().zip(rules(200)) {
            let schedule = build(feasible.clone(), draw, CFKind::Notional).unwrap();
            let wire = serde_json::to_string(&schedule).unwrap();
            let restored: CashFlowSchedule = serde_json::from_str(&wire).unwrap();
            assert_eq!(restored.get_notional(), schedule.get_notional());
            let bad = Notional::new(usd(100), impossible.clone()).unwrap();
            assert!(restored.with_notional(bad).is_err());
            assert!(build(impossible, draw, CFKind::Notional).is_err());
            assert!(build(feasible.clone(), end, CFKind::Notional).is_err());
            assert!(build(feasible.clone(), draw, CFKind::RevolvingDraw).is_ok());
            assert!(build(feasible, end, CFKind::Pik).is_ok());
        }

        // A trailing zero cannot postpone the date on which the balloon needs funding.
        let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let late = Date::from_calendar_date(2025, Month::May, 15).unwrap();
        let invalid = CashFlowSchedule::builder()
            .principal(usd(100), issue, maturity)
            .add_principal_event(PrincipalEventSpec::new(
                late,
                late,
                usd(1),
                CFKind::Notional,
            ))
            .amortization(AmortizationSpec::WeightedSchedule {
                start: None,
                end: None,
                weights: vec![1.0, 0.0],
                final_notional: Some(usd(101)),
            })
            .fixed_cf(standard_fixed_spec())
            .build(None);
        assert!(invalid.is_err());
    }

    /// Golden value test: Linear amortization produces correct remaining balances
    ///
    /// For a 1-year term loan with $1M notional amortizing linearly to zero
    /// over 4 quarters, each quarter should reduce principal by $250K.
    #[test]
    fn linear_amortization_golden_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();

        // Get amortization flows
        let amort_flows: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .collect();

        // Should have 4 quarterly amortization payments
        assert_eq!(
            amort_flows.len(),
            4,
            "Should have 4 quarterly amortization flows"
        );

        // Each payment should be approximately $250K (1M / 4 quarters)
        let expected_payment = 250_000.0;
        for (i, flow) in amort_flows.iter().enumerate() {
            assert!(
                (flow.get_amount().amount() - expected_payment).abs() < 1000.0, // $1K tolerance
                "Amortization payment {} should be ~${:.0}, got ${:.2}",
                i + 1,
                expected_payment,
                flow.get_amount().amount()
            );
        }

        // Verify sum of amortization equals initial notional
        let total_amort: f64 = amort_flows.iter().map(|cf| cf.get_amount().amount()).sum();
        assert!(
            (total_amort - init.amount()).abs() < 1.0,
            "Sum of amortization should equal initial notional: ${:.2} vs ${:.2}",
            total_amort,
            init.amount()
        );
    }

    #[test]
    fn custom_principal_on_issue_date_is_emitted_once() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(
                    issue,
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                )],
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder
            .build(None)
            .expect("issue-dated amortization should build");
        let issue_amort: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization && cf.get_date() == issue)
            .collect();
        assert_eq!(
            issue_amort.len(),
            1,
            "issue amortization must emit exactly once"
        );
        assert_eq!(issue_amort[0].get_amount().amount(), 100_000.0);

        let coupon = schedule
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Fixed)
            .expect("coupon");
        let expected_coupon = 900_000.0 * 0.05 * 90.0 / 365.0;
        assert!(
            (coupon.get_amount().amount() - expected_coupon).abs() < 1e-6,
            "coupon should accrue on 900k after issue amortization, got {}",
            coupon.get_amount().amount()
        );
    }

    /// Golden value test: Percent-per-period amortization
    ///
    /// For 25% per period on $1M:
    /// - Period 1: pay $250K, remaining = $750K
    /// - Period 2: pay $187.5K (25% of $750K), remaining = $562.5K
    /// - etc.
    #[test]
    fn percent_per_period_amortization_golden_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(25, 2),
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();
        let path = schedule.outstanding_by_date().unwrap();

        // Filter to get outstanding after each amortization event
        let amort_flows: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .collect();

        // First amortization: 25% of 1M = $250K, remaining = $750K
        if !amort_flows.is_empty() {
            let first_payment = amort_flows[0].get_amount().amount();
            assert!(
                (first_payment - 250_000.0).abs() < 100.0,
                "First payment should be ~$250K, got ${:.2}",
                first_payment
            );
        }

        // Outstanding should decrease each period
        let outstanding_values: Vec<f64> = path
            .iter()
            .filter(|(_, _)| true)
            .map(|(_, m)| m.amount())
            .collect();

        // Verify monotonically decreasing (ignoring PIK effects if any)
        for window in outstanding_values.windows(2) {
            // Allow for small increases due to PIK if present
            if window[1] > window[0] + 1000.0 {
                // Only fail if significant increase without PIK
                let has_pik = schedule
                    .get_flows()
                    .iter()
                    .any(|cf| cf.get_kind() == CFKind::Pik);
                assert!(
                    has_pik,
                    "Outstanding should decrease: ${:.2} -> ${:.2}",
                    window[0], window[1]
                )
            }
        }
    }

    /// Golden value test: Percent-per-period outstanding path
    ///
    /// For 25% per period on $1M (of original notional), remaining balances after each quarter:
    /// Q1: 750,000; Q2: 500,000; Q3: 250,000
    #[test]
    fn percent_per_period_outstanding_path_golden_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let q1 = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let q2 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let q3 = Date::from_calendar_date(2025, Month::October, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(25, 2),
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();
        let outstanding = schedule.outstanding_by_date().unwrap();

        let expected_remaining = [(q1, 750_000.0), (q2, 500_000.0), (q3, 250_000.0)];

        for (date, expected) in expected_remaining {
            let actual = outstanding
                .iter()
                .find(|(d, _)| *d == date)
                .map(|(_, m)| m.amount())
                .unwrap();
            assert!(
                (actual - expected).abs() < 1.0,
                "Outstanding at {:?} should be ${:.2}, got ${:.2}",
                date,
                expected,
                actual
            );
        }

        // At maturity, redemption should set outstanding to zero
        let maturity_outstanding = outstanding
            .iter()
            .find(|(d, _)| *d == maturity)
            .map(|(_, m)| m.amount())
            .unwrap();
        assert!(
            maturity_outstanding.abs() < 0.01,
            "Outstanding at maturity should be 0 after redemption, got {}",
            maturity_outstanding
        );
    }

    /// Invariant test: Sum of all principal-related flows equals initial notional
    ///
    /// For a fully amortizing loan (linear to zero), all principal is returned
    /// via amortization flows. For partial amortization, the remaining balance
    /// is returned at maturity via a positive notional flow.
    #[test]
    fn amortization_sum_invariant() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        // Test with full amortization to zero
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();

        // Sum of amortization flows
        let amort_sum: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .sum();

        // Sum of redemption flows (positive notional flows at maturity)
        let redemption_sum: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_amount().amount() > 0.0)
            .map(|cf| cf.get_amount().amount())
            .sum();

        // Invariant: total principal returned (amort + redemption) = initial
        let total_principal = amort_sum + redemption_sum;
        assert!(
            (total_principal - init.amount()).abs() < 100.0,
            "Total principal returned should equal initial: ${:.0} vs ${:.2}",
            init.amount(),
            total_principal
        );

        // For full amortization to zero, either:
        // - All principal returned via amortization (redemption = 0), or
        // - Some via amortization and remainder at maturity
        // The key invariant is total = initial
        assert!(
            amort_sum > 0.0 || redemption_sum > 0.0,
            "At least some principal must be returned"
        );
    }

    #[test]
    fn custom_principal_at_maturity_emits_requested_amortization_and_residual_notional() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
        let custom_payment = Money::new(250_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder.principal(init, issue, maturity).amortization(
            AmortizationSpec::CustomPrincipal {
                items: vec![(maturity, custom_payment)],
            },
        );

        let schedule = builder.build(None).unwrap();

        let amortization: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() == maturity && cf.get_kind() == CFKind::Amortization)
            .collect();
        assert_eq!(
            amortization.len(),
            1,
            "custom maturity payment should emit one amortization flow"
        );
        assert!(
            (amortization[0].get_amount().amount() - custom_payment.amount()).abs() < 1e-9,
            "custom maturity amortization should honor the configured amount"
        );

        let residual_notional: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_date() == maturity
                    && cf.get_kind() == CFKind::Notional
                    && cf.get_amount().amount() > 0.0
            })
            .collect();
        assert_eq!(
            residual_notional.len(),
            1,
            "residual maturity balance should emit one positive notional flow"
        );
        assert!(
            (residual_notional[0].get_amount().amount() - 750_000.0).abs() < 1e-9,
            "residual maturity notional should redeem the remaining balance"
        );
    }

    #[test]
    fn custom_principal_same_date_negative_item_does_not_offset_repayment() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let pay_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder.principal(init, issue, maturity).amortization(
            AmortizationSpec::CustomPrincipal {
                items: vec![
                    (
                        pay_date,
                        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                    ),
                    (
                        pay_date,
                        Money::new(-100_000.0, Currency::USD).expect("valid money fixture"),
                    ),
                ],
            },
        );

        let err = builder
            .build(None)
            .expect_err("negative custom principal entries must be rejected");
        assert!(err.to_string().contains("non-negative"));
    }

    /// Maturity classification: StepRemaining emits only the scheduled
    /// step-down as `Amortization` at maturity; the residual (final target)
    /// is redeemed as `Notional`, consistent with `CustomPrincipal`.
    ///
    /// Previously the entire outstanding was emitted as `Amortization` at
    /// maturity. Total principal cash is identical — only the KIND
    /// classification of the residual changed (Amortization -> Notional).
    #[test]
    fn step_remaining_at_maturity_emits_scheduled_amortization_and_residual_notional() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let q2 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        // Step down to 800K mid-life, then a final 200K target at maturity.
        let schedule_pairs = vec![
            (
                q2,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                maturity,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ];

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::StepRemaining {
                schedule: schedule_pairs,
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();

        // At maturity: scheduled step-down 800K -> 200K = 600K Amortization.
        let maturity_amort: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() == maturity && cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (maturity_amort - 600_000.0).abs() < 1e-6,
            "maturity amortization should be the scheduled step-down (600K), got {maturity_amort}"
        );

        // Residual 200K (the final target) is redeemed as Notional.
        let maturity_notional: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_date() == maturity
                    && cf.get_kind() == CFKind::Notional
                    && cf.get_amount().amount() > 0.0
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (maturity_notional - 200_000.0).abs() < 1e-6,
            "residual balance should be redeemed as Notional (200K), got {maturity_notional}"
        );

        // Economic invariant: total principal returned equals initial.
        let total_amort: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (total_amort + maturity_notional - init.amount()).abs() < 1e-6,
            "total principal cash must equal initial notional"
        );
    }

    /// Maturity classification: PercentOfOriginalPerPeriod emits only the
    /// configured percentage as `Amortization` at maturity; the residual is
    /// redeemed as `Notional`, consistent with `CustomPrincipal`.
    ///
    /// Previously the entire outstanding was emitted as `Amortization` at
    /// maturity. Total principal cash is identical — only the KIND
    /// classification of the residual changed (Amortization -> Notional).
    #[test]
    fn percent_per_period_at_maturity_emits_scheduled_amortization_and_residual_notional() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        // 10% of original per quarter: 100K on each of 4 quarterly dates,
        // leaving 600K residual at maturity.
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(1, 1),
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();

        let maturity_amort: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() == maturity && cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (maturity_amort - 100_000.0).abs() < 1e-6,
            "maturity amortization should be the configured 10% (100K), got {maturity_amort}"
        );

        let maturity_notional: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_date() == maturity
                    && cf.get_kind() == CFKind::Notional
                    && cf.get_amount().amount() > 0.0
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (maturity_notional - 600_000.0).abs() < 1e-6,
            "residual balance should be redeemed as Notional (600K), got {maturity_notional}"
        );

        let total_amort: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (total_amort + maturity_notional - init.amount()).abs() < 1e-6,
            "total principal cash must equal initial notional"
        );
    }

    /// Test step-remaining amortization produces correct outstanding path
    #[test]
    fn step_remaining_amortization_golden_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let q1_date = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let q2_date = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let q3_date = Date::from_calendar_date(2025, Month::October, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        // Step schedule: 1M -> 800K -> 500K -> 200K -> 0
        let schedule_pairs = vec![
            (
                q1_date,
                Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                q2_date,
                Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                q3_date,
                Money::new(200_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                maturity,
                Money::new(0.0, Currency::USD).expect("valid money fixture"),
            ),
        ];

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::StepRemaining {
                schedule: schedule_pairs,
            })
            .fixed_cf(standard_fixed_spec());

        let schedule = builder.build(None).unwrap();
        let outstanding = schedule.outstanding_by_date().unwrap();

        let expected_remaining = [
            (q1_date, 800_000.0),
            (q2_date, 500_000.0),
            (q3_date, 200_000.0),
        ];

        for (expected_date, expected_balance) in expected_remaining {
            let actual = outstanding
                .iter()
                .find(|(d, _)| *d == expected_date)
                .map(|(_, m)| m.amount());

            assert!(
                actual.is_some(),
                "Should have outstanding at {:?}",
                expected_date
            );

            assert!(
                (actual.unwrap() - expected_balance).abs() < 100.0,
                "Outstanding at {:?} should be ${:.0}, got ${:.2}",
                expected_date,
                expected_balance,
                actual.unwrap()
            );
        }
    }

    /// LinearTo treats the lagged payment date as maturity, so the last
    /// installment and any residual balloon settle with the final coupon.
    #[test]
    fn linear_to_maturity_uses_lagged_redemption_date() {
        let issue = Date::from_calendar_date(2025, Month::January, 17).unwrap(); // Friday
        let maturity = Date::from_calendar_date(2026, Month::January, 17).unwrap(); // Saturday
        let redemption_date = Date::from_calendar_date(2026, Month::January, 21).unwrap();

        let mut spec = standard_fixed_spec();
        spec.schedule.payment_lag_days = 2;

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            })
            .fixed_cf(spec);

        let schedule = builder.build(None).expect("lagged LinearTo schedule");

        let last_amort = schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .max_by_key(|cf| cf.get_date())
            .expect("amortization flows");
        assert_eq!(
            last_amort.get_date(),
            redemption_date,
            "LinearTo last installment must pay on adjust(maturity)+lag"
        );
        assert!(
            schedule
                .get_flows()
                .iter()
                .all(|cf| !(cf.get_kind() == CFKind::Amortization && cf.get_date() == maturity)),
            "no LinearTo installment may settle on the raw weekend maturity"
        );
        let residual_on_raw: f64 = schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_date() == maturity
                    && cf.get_kind() == CFKind::Notional
                    && cf.get_amount().amount() > 0.0
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            residual_on_raw.abs() < 1e-9,
            "balloon must not redeem on raw maturity, got {residual_on_raw}"
        );
    }
}

fn hash_of<T: std::hash::Hash>(value: &T) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn percent_decimal_scale_hashes_equal() {
    let pos = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(5, 2),
    };
    let neg = AmortizationSpec::PercentOfOriginalPerPeriod {
        fraction: rust_decimal::Decimal::new(50, 3),
    };
    assert_eq!(pos, neg);
    assert_eq!(hash_of(&pos), hash_of(&neg));
}

#[test]
fn linear_to_decimal_scale_hashes_equal() {
    let pos = AmortizationSpec::LinearTo {
        final_notional: Money::from_decimal(rust_decimal::Decimal::new(10, 1), Currency::USD),
    };
    let neg = AmortizationSpec::LinearTo {
        final_notional: Money::from_decimal(rust_decimal::Decimal::new(100, 2), Currency::USD),
    };
    assert_eq!(pos, neg);
    assert_eq!(hash_of(&pos), hash_of(&neg));
}

/// Declining-balance and dated-linear amortization emitted by the builder.
///
/// References are written out by hand: a quarterly schedule on 1,000,000
/// with 10% of the remaining balance paid each period repays 100,000, 90,000
/// and 81,000 on the first three payment dates (1,000,000 × 0.9^k × 0.1); a
/// linear schedule over (Q1, maturity] repays 1,000,000 / 3 on each of the
/// last three payment dates. Tolerance 1e-6 covers the Decimal→f64 cast.
mod declining_and_dated_linear {
    use super::*;
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec, ScheduleParams};
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use rust_decimal::Decimal;
    use time::Month;

    fn quarterly_spec() -> FixedCouponSpec {
        FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: Decimal::try_from(0.05).expect("valid"),
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        }
    }

    fn amortization_flows(amort: AmortizationSpec) -> Vec<(Date, f64)> {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("money");
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, maturity)
            .amortization(amort)
            .fixed_cf(quarterly_spec());
        builder
            .build(None)
            .expect("schedule")
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| (cf.get_date(), cf.get_amount().amount()))
            .collect()
    }

    #[test]
    fn per_period_fractions_reach_principal_without_float_conversion() {
        let fraction = Decimal::new(123_456_789_012_345_678, 18);
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        for rule in [
            AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
            AmortizationSpec::PercentOfRemainingPerPeriod { fraction },
        ] {
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(Money::from((1_i64, Currency::USD)), issue, maturity)
                .amortization(rule)
                .fixed_cf(quarterly_spec());
            let schedule = builder.build(None).unwrap();
            let payment = schedule
                .get_flows()
                .iter()
                .find(|cf| cf.get_kind() == CFKind::Amortization)
                .unwrap();
            assert_eq!(payment.get_amount().amount_decimal(), fraction);
        }
    }

    #[test]
    fn nonzero_installments_below_decimal_range_fail_instead_of_disappearing() {
        let fraction = Decimal::new(1, 28);
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        for rule in [
            AmortizationSpec::percent_of_original_per_period(fraction).unwrap(),
            AmortizationSpec::percent_of_remaining_per_period(fraction).unwrap(),
        ] {
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::from_decimal(Decimal::new(1, 1), Currency::USD),
                    issue,
                    maturity,
                )
                .amortization(rule)
                .fixed_cf(quarterly_spec());
            assert!(matches!(
                builder.build(None),
                Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::DecimalUnderflow
                ))
            ));
        }
    }

    #[test]
    fn percent_of_remaining_declines_geometrically() {
        let flows = amortization_flows(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: Decimal::new(1, 1),
        });
        let amounts: Vec<f64> = flows.iter().map(|(_, amount)| *amount).collect();
        for (actual, expected) in amounts
            .iter()
            .zip([100_000.0, 90_000.0, 81_000.0, 72_900.0])
        {
            assert!((actual - expected).abs() < 1e-6, "{amounts:?}");
        }
    }

    #[test]
    fn linear_between_repays_in_equal_installments_by_end() {
        let start = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let end = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let flows = amortization_flows(AmortizationSpec::LinearBetween { start, end });
        assert_eq!(flows.len(), 3, "{flows:?}");
        assert!(flows.iter().all(|(date, _)| *date > start && *date <= end));
        for (_, amount) in &flows {
            assert!((amount - 1_000_000.0 / 3.0).abs() < 1e-6, "{flows:?}");
        }
        let total: f64 = flows.iter().map(|(_, amount)| amount).sum();
        assert!((total - 1_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn linear_between_rejects_an_empty_window_and_unordered_dates() {
        let start = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let notional = Notional {
            initial: Money::new(1_000_000.0, Currency::USD).expect("money"),
            amort: AmortizationSpec::LinearBetween { start, end: start },
        };
        assert!(notional.validate().is_err());
    }

    #[test]
    fn level_payment_fixed_30_360_matches_closed_form_annuity() {
        use finstack_quant_cashflows::builder::{LevelPaymentResetPolicy, ScheduleParams};
        let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();
        let principal = 1_000_000.0;
        let rate = 0.08;
        let spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::new(8, 2),
            schedule: ScheduleParams {
                frequency: Tenor::annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: "weekends_only".into(),
                stub: StubKind::None,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        };
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(principal, Currency::USD).unwrap(),
                issue,
                maturity,
            )
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .fixed_cf(spec);
        let sched = builder.build(None).expect("level payment schedule");

        let expected_pmt = principal * rate / (1.0 - (1.0 + rate).powi(-5));
        let mut by_date = std::collections::BTreeMap::<Date, f64>::new();
        let mut total_amort = 0.0;
        let mut total_interest = 0.0;
        for cf in sched.get_flows() {
            match cf.get_kind() {
                CFKind::Fixed => {
                    *by_date.entry(cf.get_date()).or_default() += cf.get_amount().amount();
                    total_interest += cf.get_amount().amount();
                }
                CFKind::Amortization => {
                    *by_date.entry(cf.get_date()).or_default() += cf.get_amount().amount();
                    total_amort += cf.get_amount().amount();
                }
                CFKind::Notional if cf.get_date() == maturity => {
                    panic!(
                        "fully amortizing level_payment should leave zero maturity balloon, got {}",
                        cf.get_amount().amount()
                    );
                }
                _ => {}
            }
        }
        assert_eq!(by_date.len(), 5);
        for (date, debt_service) in by_date {
            assert!(
                (debt_service - expected_pmt).abs() < 1e-6,
                "on {date}: expected {expected_pmt:.8}, got {debt_service:.8}"
            );
        }
        assert!((total_amort - principal).abs() < 1e-6);
        // Matches canonical 5Y 8% $100m example scaled ($25.228m total interest)
        assert!((total_interest - (5.0 * expected_pmt - principal)).abs() < 1e-5);
    }

    #[test]
    fn level_payment_act360_and_balloon_amortization_periods_exact() {
        use finstack_quant_cashflows::builder::LevelPaymentResetPolicy;
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        // Fully amortizing Act/360 with non-uniform quarter day counts (90, 91, 92, 92)
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(1_000_000.0, Currency::USD).unwrap(),
                issue,
                maturity,
            )
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(Money::new(400_000.0, Currency::USD).unwrap()),
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .fixed_cf(quarterly_spec());
        let sched = builder.build(None).expect("act360 balloon level_payment");
        let maturity_notional: f64 = sched
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            (maturity_notional - 400_000.0).abs() < 1e-6,
            "{maturity_notional}"
        );

        // 1Y quarterly loan amortized over 20 quarters (5Y amort term) leaves natural balloon
        let mut builder2 = CashFlowSchedule::builder();
        let _ = builder2
            .principal(
                Money::new(1_000_000.0, Currency::USD).unwrap(),
                issue,
                maturity,
            )
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: Some(20),
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .fixed_cf(quarterly_spec());
        let sched2 = builder2.build(None).expect("amortization_periods balloon");
        let balloon: f64 = sched2
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(balloon > 750_000.0 && balloon < 900_000.0, "{balloon}");
        let total_principal_repaid: f64 = sched2
            .get_flows()
            .iter()
            .filter(|cf| {
                matches!(cf.get_kind(), CFKind::Amortization | CFKind::Notional)
                    && cf.get_date() > issue
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!((total_principal_repaid - 1_000_000.0).abs() < 1e-6);
    }

    #[test]
    fn level_payment_floating_reset_policies_cover_recast_cap_zero_and_neg_amort() {
        use finstack_quant_cashflows::builder::{
            FloatingCouponSpec, FloatingRateSpec, LevelPaymentResetPolicy,
            OvernightIndexConstraintApplication, ScheduleParams,
        };
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::ForwardCurve;
        use finstack_quant_core::types::CurveId;

        let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let maturity = Date::from_calendar_date(2027, Month::January, 1).unwrap();
        // Steep upward forward curve: ~2% in Y1, jumping sharply to ~35% in Y2 so Y2 interest > Y1 PMT!
        let p_half = (-0.01_f64).exp();
        let p_1 = (-0.02_f64).exp();
        let p_1_5 = p_1 * (-0.175_f64).exp();
        let p_2 = p_1 * (-0.35_f64).exp();
        let fwd = ForwardCurve::builder("USD-FLOAT")
            .base_date(issue)
            .day_count(DayCount::Thirty360)
            .index_tenor(Tenor::semi_annual())
            .knots([
                (0.0, 1.0),
                (0.5, p_half),
                (1.0, p_1),
                (1.5, p_1_5),
                (2.0, p_2),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .expect("fwd");
        let market = MarketContext::new().insert(fwd).expect("market");
        let float_spec = FloatingCouponSpec {
            coupon_type: CouponType::Cash,
            rate_spec: FloatingRateSpec {
                index_id: "USD-FLOAT".into(),
                forward_curve_id: CurveId::new("USD-FLOAT"),
                spread_bp: rust_decimal::Decimal::ZERO,
                gearing: rust_decimal::Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: OvernightIndexConstraintApplication::Daily,
                reset_frequency: Tenor::semi_annual(),
                index_tenor: None,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: None,
                overnight_basis: None,
                index_day_count: None,
            },
            schedule: ScheduleParams::semiannual_30360(),
        };

        let build = |policy: LevelPaymentResetPolicy| {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(Money::new(100.0, Currency::USD).unwrap(), issue, maturity)
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: Some(20),
                    reset_policy: policy,
                })
                .floating_cf(float_spec.clone());
            b.build(Some(&market)).expect("floating level payment")
        };

        // 1. ReamortizeOnReset recasts higher payment in Y2 and still pays positive principal
        let recast = build(LevelPaymentResetPolicy::ReamortizeOnReset);
        let y2_amort: f64 = recast
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_kind() == CFKind::Amortization
                    && cf.get_date() > Date::from_calendar_date(2026, Month::January, 1).unwrap()
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            y2_amort > 0.0,
            "recast should still amortize when rate rises"
        );

        // 2. FixedPaymentCapZero pays full cash interest, 0 principal in high-rate periods, no PIK
        let cap_zero = build(LevelPaymentResetPolicy::FixedPaymentCapZero);
        assert!(
            cap_zero
                .get_flows()
                .iter()
                .all(|cf| cf.get_kind() != CFKind::Pik)
        );
        let y2_cap_amort: f64 = cap_zero
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_kind() == CFKind::Amortization
                    && cf.get_date() > Date::from_calendar_date(2026, Month::January, 1).unwrap()
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            y2_cap_amort.abs() < 1e-9,
            "cap_zero should pay 0 principal when interest > PMT"
        );

        // 3. FixedPaymentNegativeAmort caps cash interest at PMT and capitalizes shortfall as PIK
        let neg_amort = build(LevelPaymentResetPolicy::FixedPaymentNegativeAmort);
        let pik_total: f64 = neg_amort
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Pik)
            .filter_map(|cf| cf.get_principal_delta())
            .map(|d| d.amount())
            .sum();
        assert!(
            pik_total > 0.0,
            "negative amort should emit positive PIK capitalization"
        );
        let neg_balloon: f64 = neg_amort
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)
            .map(|cf| cf.get_amount().amount())
            .sum();
        let cap_balloon: f64 = cap_zero
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(
            neg_balloon > cap_balloon + 1.0,
            "negative amort balloon ({neg_balloon}) must exceed cap_zero balloon ({cap_balloon})"
        );
    }

    #[test]
    fn weighted_schedule_seasonal_with_balloon_and_prepayment_orders() {
        use finstack_quant_cashflows::builder::{PrepaymentApplicationOrder, PrincipalEventSpec};
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let prepay_date = Date::from_calendar_date(2025, Month::February, 15).unwrap();
        let weighted = AmortizationSpec::WeightedSchedule {
            start: None,
            end: None,
            weights: vec![1.0, 2.0, 2.0, 1.0],
            final_notional: Some(Money::new(400_000.0, Currency::USD).unwrap()),
        };

        // Base seasonal schedule without prepayment: 600k amortized in 1:2:2:1 = 100k, 200k, 200k, 100k + 400k balloon
        let base_flows = amortization_flows(weighted.clone());
        let expected = [100_000.0, 200_000.0, 200_000.0, 100_000.0];
        for ((_, actual), exp) in base_flows.iter().zip(expected) {
            assert!((actual - exp).abs() < 1e-6, "got {base_flows:?}");
        }

        // Compare InverseOrder, ProRata, and ForwardOrder after a $250k unscheduled prepayment
        let run_order = |order: PrepaymentApplicationOrder| {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(
                    Money::new(1_000_000.0, Currency::USD).unwrap(),
                    issue,
                    maturity,
                )
                .amortization(weighted.clone())
                .prepayment_application_order(order)
                .add_principal_event(PrincipalEventSpec::new(
                    prepay_date,
                    prepay_date,
                    Money::new(-250_000.0, Currency::USD).unwrap(),
                    CFKind::PrePayment,
                ))
                .fixed_cf(quarterly_spec());
            let sched = b.build(None).expect("prepaid weighted schedule");
            let amorts: Vec<f64> = sched
                .get_flows()
                .iter()
                .filter(|cf| cf.get_kind() == CFKind::Amortization)
                .map(|cf| cf.get_amount().amount())
                .collect();
            let balloon: f64 = sched
                .get_flows()
                .iter()
                .filter(|cf| cf.get_kind() == CFKind::Notional && cf.get_date() == maturity)
                .map(|cf| cf.get_amount().amount())
                .sum();
            (amorts, balloon)
        };

        // InverseOrder: scheduled 100k, 200k, 200k, 100k unchanged; balloon falls 400k -> 150k
        let (inv_a, inv_b) = run_order(PrepaymentApplicationOrder::InverseOrder);
        assert_eq!(inv_a.len(), 4);
        assert!((inv_a[0] - 100_000.0).abs() < 1e-6);
        assert!(
            (inv_b - 150_000.0).abs() < 1e-6,
            "{inv_a:?} balloon={inv_b}"
        );

        // ProRata: scale = 0.75 -> 75k, 150k, 150k, 75k; balloon = 300k
        let (pr_a, pr_b) = run_order(PrepaymentApplicationOrder::ProRata);
        assert!((pr_a[0] - 75_000.0).abs() < 1e-6, "{pr_a:?}");
        assert!((pr_a[1] - 150_000.0).abs() < 1e-6, "{pr_a:?}");
        assert!((pr_b - 300_000.0).abs() < 1e-6, "{pr_a:?} balloon={pr_b}");

        // ForwardOrder: 250k credits Q1 (100k -> 0) and Q2 (200k -> 50k); Q3=200k, Q4=100k; balloon stays 400k
        let (fw_a, fw_b) = run_order(PrepaymentApplicationOrder::ForwardOrder);
        assert_eq!(fw_a.len(), 3, "Q1 fully credited: {fw_a:?}");
        assert!((fw_a[0] - 50_000.0).abs() < 1e-6, "{fw_a:?}");
        assert!((fw_a[1] - 200_000.0).abs() < 1e-6, "{fw_a:?}");
        assert!((fw_a[2] - 100_000.0).abs() < 1e-6, "{fw_a:?}");
        assert!((fw_b - 400_000.0).abs() < 1e-6, "balloon={fw_b}");
    }
}
