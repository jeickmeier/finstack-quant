//! Tests for amortization and notional functionality.
use finstack_quant_cashflows::builder::{AmortizationSpec, Notional};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use time::macros::date;

// Decimal annuity references are tabulated by contractual date. Allow
// USD 1e-8 for rate and payment conversion to f64, below a micro-dollar.
fn assert_cash(
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    kind: finstack_quant_core::cashflow::CFKind,
    expected: &[(Date, f64)],
) {
    let rows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|row| row.get_kind() == kind)
        .collect();
    assert_eq!(rows.len(), expected.len(), "{kind:?}");
    for (row, (day, cash)) in rows.iter().zip(expected) {
        assert_eq!(row.get_date(), *day);
        let actual = row.get_amount().amount();
        assert!(
            (actual - cash).abs() < 1e-8,
            "{kind:?} on {day} gave {actual}, expected {cash}"
        );
    }
}

#[test]
fn dated_opening_requires_explicit_amortization() {
    let opening = date!(2025 - 01 - 01);
    let initial = Money::from((1_000_000_i64, Currency::USD));
    let terms = Notional::new(initial, opening, AmortizationSpec::None).unwrap();
    assert_eq!(terms.initial, initial);
    assert_eq!(terms.opening_date, opening);
    assert_eq!(terms.amort, AmortizationSpec::None);
    assert!(
        Notional::new(
            Money::from((-1_i64, Currency::USD)),
            opening,
            AmortizationSpec::None
        )
        .is_err()
    );
    assert_eq!(
        serde_json::from_str::<Notional>(&serde_json::to_string(&terms).unwrap()).unwrap(),
        terms
    );
    for invalid in [
        serde_json::json!({"initial": initial, "opening_date": "2025-01-01"}),
        serde_json::json!({"initial": initial, "amort": "none"}),
        serde_json::json!({"initial": {"amount":"-1","currency":"USD"}, "opening_date":"2025-01-01","amort":"none"}),
    ] {
        assert!(serde_json::from_value::<Notional>(invalid).is_err());
    }
}

#[test]
fn linear_target_is_bounded_by_the_exact_opening_stock() {
    let initial = Money::from((9_007_199_254_740_992_i64, Currency::USD));
    let target = Money::from((9_007_199_254_740_993_i64, Currency::USD));
    assert!(
        Notional::new(
            initial,
            date!(2025 - 01 - 01),
            AmortizationSpec::LinearTo {
                final_notional: target,
            },
        )
        .is_err()
    );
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
    let notional = Notional::new(
        Money::from((500_000_i64, Currency::EUR)),
        date!(2025 - 01 - 01),
        AmortizationSpec::None,
    )
    .expect("valid notional fixture");
    assert_eq!(notional.currency(), Currency::EUR);
}

#[test]
fn test_amortization_spec_none_validation() {
    let notional = Notional {
        opening_date: date!(2025 - 01 - 01),
        initial: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        amort: AmortizationSpec::None,
    };

    let result = notional.validate();
    assert!(result.is_ok());
}

#[test]
fn test_amortization_spec_linear_to_validation_ok() {
    let notional = Notional {
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
            Date::from_calendar_date(2025, time::Month::January, 1).unwrap(),
            Date::from_calendar_date(2025, time::Month::December, 1).unwrap(),
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(notional.amort)
        .expect("valid amortization");
    assert!(
        builder
            .build(None, None)
            .expect_err("unfunded increase must fail at its effective date")
            .to_string()
            .contains("exceeds outstanding principal")
    );
}

#[test]
fn test_amortization_spec_percent_per_period_validation() {
    let notional = Notional {
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
            Notional::new(initial, date!(2025 - 01 - 01), rule)
                .unwrap()
                .validate()
                .unwrap();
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
            assert!(Notional::new(initial, date!(2025 - 01 - 01), rule).is_err());
        }
    }
}

#[test]
fn test_amortization_spec_step_remaining_empty_ok() {
    // Empty schedule means no amortization events - should be valid
    let notional = Notional {
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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
        opening_date: date!(2025 - 01 - 01),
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

// Amortization Computation Tests (Fixed Values)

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
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::None,
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }
    }

    #[test]
    fn percentages_distinguish_opening_stock_from_same_day_funding() {
        use finstack_quant_cashflows::builder::{PrincipalEventSpec, PrincipalExchange};

        let opening = date!(2025 - 01 - 01);
        let issue = date!(2025 - 01 - 15);
        let end = date!(2025 - 04 - 15);
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let fraction = Decimal::new(25, 2);
        // USD 100 opening plus 10 before issue and 10 on the boundary.
        // Original and live quarters are respectively 25 and 30. With a
        // zero opening the original quarter stays zero despite both draws.
        for (initial, rule, expected) in [
            (
                100,
                AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
                vec![(usd(25), Some(usd(-25)))],
            ),
            (
                100,
                AmortizationSpec::PercentOfRemainingPerPeriod { fraction },
                vec![(usd(30), Some(usd(-30)))],
            ),
            (
                0,
                AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
                vec![],
            ),
        ] {
            let mut builder = CashFlowSchedule::builder();
            builder
                .principal(usd(initial), opening, issue, end)
                .unwrap()
                .principal_exchange(PrincipalExchange::None)
                .unwrap()
                .amortization(rule)
                .unwrap()
                .fixed_cf(standard_fixed_spec())
                .unwrap();
            for day in [opening, end] {
                builder
                    .add_principal_event(
                        PrincipalEventSpec::new(day, day, usd(10), usd(-10), CFKind::Notional)
                            .unwrap(),
                    )
                    .unwrap();
            }
            let schedule = builder.build(None, None).unwrap();
            let posted: Vec<_> = schedule
                .get_flows()
                .iter()
                .filter(|row| row.get_kind() == CFKind::Amortization)
                .map(|row| (row.get_amount(), row.get_principal_delta()))
                .collect();
            assert_eq!(posted, expected);
        }
    }

    #[test]
    fn terminal_adjustment_extends_the_economic_installment_window() {
        use finstack_quant_cashflows::builder::PrincipalExchange;

        let issue = date!(2024 - 12 - 30);
        let maturity = date!(2025 - 03 - 30);
        let terminal = date!(2025 - 03 - 31);
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        let mut coupon = standard_fixed_spec();
        coupon
            .schedule
            .update(|input| input.adjust_accrual_dates = true)
            .unwrap();
        let schedule = CashFlowSchedule::builder()
            .principal(usd(100), issue, issue, maturity)
            .unwrap()
            .principal_exchange(PrincipalExchange::None)
            .unwrap()
            .fixed_cf(coupon)
            .unwrap()
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(terminal, usd(7)), (terminal, usd(5))],
            })
            .unwrap()
            .build(None, None)
            .unwrap();
        let payments: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Amortization)
            .map(|row| {
                (
                    row.get_balance_date(),
                    row.get_amount(),
                    row.get_principal_delta(),
                )
            })
            .collect();
        assert_eq!(payments, vec![(Some(terminal), usd(12), Some(usd(-12)))]);
    }

    #[test]
    fn duplicate_installments_are_aggregated_before_decimal_range_checks() {
        use finstack_quant_cashflows::builder::PrincipalExchange;

        let issue = date!(2025 - 01 - 15);
        let end = date!(2025 - 04 - 15);
        let usd = |amount: &str| Money::from_decimal_str(amount, Currency::USD).unwrap();
        // The exact intermediate sum of 10^27 and 0.01 exceeds Decimal's
        // coefficient range. The three entries together are exactly 10^27 + 1.
        let principal = usd("1000000000000000000000000001");
        let large = usd("1000000000000000000000000000");
        for items in [
            vec![(end, large), (end, usd("0.01")), (end, usd("0.99"))],
            vec![(end, usd("0.99")), (end, usd("0.01")), (end, large)],
        ] {
            let schedule = CashFlowSchedule::builder()
                .principal(principal, issue, issue, end)
                .unwrap()
                .principal_exchange(PrincipalExchange::None)
                .unwrap()
                .amortization(AmortizationSpec::CustomPrincipal { items })
                .unwrap()
                .build(None, None)
                .unwrap();
            assert_eq!(schedule.get_flows().len(), 1);
            assert_eq!(schedule.get_flows()[0].get_amount(), principal);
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
        for (order, expected) in [
            (
                PrepaymentApplicationOrder::InverseOrder,
                vec![(first, 70.0)],
            ),
            (
                PrepaymentApplicationOrder::ForwardOrder,
                vec![(first, 50.0), (end, 20.0)],
            ),
            (
                PrepaymentApplicationOrder::ProRata,
                vec![(first, 56.0), (end, 14.0)],
            ),
        ] {
            let build = |last| {
                CashFlowSchedule::builder()
                    .principal(usd(100), issue, issue, end)
                    .expect("valid principal")
                    .principal_exchange(
                        finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                    )
                    .expect("valid principal exchange")
                    .prepayment_application_order(order)
                    .expect("valid prepayment application order")
                    .add_principal_event(
                        PrincipalEventSpec::new(
                            early,
                            early,
                            usd(-30),
                            usd(30),
                            CFKind::PrePayment,
                        )
                        .expect("valid principal event"),
                    )
                    .expect("add principal event")
                    .amortization(AmortizationSpec::CustomPrincipal {
                        items: vec![(first, usd(80)), (end, usd(last))],
                    })
                    .expect("valid amortization")
                    .fixed_cf(standard_fixed_spec())
                    .expect("valid fixed cf")
                    .build(None, None)
            };
            let schedule = build(20).unwrap();
            assert_cash(&schedule, CFKind::Amortization, &expected);
            assert!(build(21).is_err());
        }
    }

    #[test]
    fn balloon_coverage_uses_the_draw_date_even_when_cash_settles_across_the_window_end() {
        use finstack_quant_cashflows::builder::{
            LevelPaymentResetPolicy, PrincipalEventSpec, PrincipalExchange,
        };

        let issue = date!(2025 - 01 - 15);
        let early = date!(2025 - 03 - 15);
        let end = date!(2025 - 04 - 15);
        let late = date!(2025 - 05 - 15);
        let maturity = date!(2025 - 07 - 15);
        let usd = |amount: i64| Money::from((amount, Currency::USD));
        for rule in [
            AmortizationSpec::WeightedSchedule {
                start: None,
                end: Some(end),
                weights: vec![1.0],
                final_notional: Some(usd(200)),
            },
            AmortizationSpec::LevelPayment {
                start: None,
                end: Some(end),
                final_notional: Some(usd(200)),
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            },
        ] {
            let mut builder = CashFlowSchedule::builder();
            builder
                .principal(usd(100), issue, issue, maturity)
                .unwrap()
                .principal_exchange(PrincipalExchange::None)
                .unwrap()
                .fixed_cf(standard_fixed_spec())
                .unwrap()
                .amortization(rule)
                .unwrap();
            assert!(
                builder
                    .build(None, None)
                    .unwrap_err()
                    .to_string()
                    .contains("final_notional")
            );
            let mut unfunded = builder.clone();
            unfunded
                .add_principal_event(
                    PrincipalEventSpec::new(late, early, usd(500), usd(-500), CFKind::Notional)
                        .unwrap(),
                )
                .unwrap();
            assert!(
                unfunded
                    .build(None, None)
                    .unwrap_err()
                    .to_string()
                    .contains("final_notional")
            );
            builder
                .add_principal_event(
                    PrincipalEventSpec::new(early, late, usd(500), usd(-500), CFKind::Notional)
                        .unwrap(),
                )
                .unwrap();
            let schedule = builder.build(None, None).unwrap();
            assert_cash(&schedule, CFKind::Amortization, &[(end, 400.0)]);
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
        let build = |rule, date, kind, cash| {
            CashFlowSchedule::builder()
                .principal(usd(100), issue, issue, end)
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .add_principal_event(
                    PrincipalEventSpec::new(date, date, usd(1), usd(cash), kind)
                        .expect("valid principal event"),
                )
                .expect("add principal event")
                .amortization(rule)
                .expect("valid amortization")
                .fixed_cf(standard_fixed_spec())
                .expect("valid fixed cf")
                .build(None, None)
        };
        for (feasible, impossible) in rules(101).into_iter().zip(rules(200)) {
            let schedule = build(feasible.clone(), draw, CFKind::Notional, -1).unwrap();
            let wire = serde_json::to_string(&schedule).unwrap();
            let restored: CashFlowSchedule = serde_json::from_str(&wire).unwrap();
            assert_eq!(restored.get_opening(), schedule.get_opening());
            assert_eq!(restored.get_flows(), schedule.get_flows());
            assert!(build(impossible, draw, CFKind::Notional, -1).is_err());
            assert!(build(feasible.clone(), end, CFKind::Notional, -1).is_err());
            assert!(build(feasible.clone(), draw, CFKind::RevolvingDraw, -1).is_ok());
            assert!(build(feasible, end, CFKind::Pik, 0).is_ok());
        }

        // A trailing zero cannot postpone the date on which the balloon needs funding.
        let maturity = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let late = Date::from_calendar_date(2025, Month::May, 15).unwrap();
        let invalid = CashFlowSchedule::builder()
            .principal(usd(100), issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .add_principal_event(
                PrincipalEventSpec::new(late, late, usd(1), usd(-1), CFKind::Notional)
                    .expect("valid principal event"),
            )
            .expect("add principal event")
            .amortization(AmortizationSpec::WeightedSchedule {
                start: None,
                end: None,
                weights: vec![1.0, 0.0],
                final_notional: Some(usd(101)),
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf")
            .build(None, None);
        assert!(invalid.is_err());
    }

    /// Linear amortization produces correct remaining balances
    ///
    /// For a 1-year term loan with $1M notional amortizing linearly to zero
    /// over 4 quarters, each quarter should reduce principal by $250K.
    #[test]
    fn linear_amortization_fixed_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).unwrap();

        // Get amortization flows
        assert_cash(
            &schedule,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 250000.0),
                (date!(2025 - 07 - 15), 250000.0),
                (date!(2025 - 10 - 15), 250000.0),
                (date!(2026 - 01 - 15), 250000.0),
            ],
        );
        assert_cash(&schedule, CFKind::Notional, &[(issue, -1000000.0)]);
    }

    #[test]
    fn custom_principal_on_issue_date_is_emitted_once() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(
                    issue,
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                )],
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder
            .build(None, None)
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
        let expected_coupon = 11095.890410958904;
        assert!(
            (coupon.get_amount().amount() - expected_coupon).abs() < 1e-6,
            "coupon should accrue on 900k after issue amortization, got {}",
            coupon.get_amount().amount()
        );
    }

    /// Percent-per-period outstanding path
    ///
    /// For 25% per period on $1M (of original notional), remaining balances after each quarter:
    /// Q1: 750,000; Q2: 500,000; Q3: 250,000
    #[test]
    fn percent_per_period_outstanding_path_fixed_values() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let q1 = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let q2 = Date::from_calendar_date(2025, Month::July, 15).unwrap();
        let q3 = Date::from_calendar_date(2025, Month::October, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(25, 2),
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).unwrap();
        let outstanding = schedule.outstanding_by_date().unwrap();

        let first_payment = schedule
            .get_flows()
            .iter()
            .find(|cf| cf.get_kind() == CFKind::Amortization)
            .expect("expected a quarterly amortization")
            .get_amount()
            .amount();
        assert!(
            (first_payment - 250_000.0).abs() < 1e-8,
            "Expected a first payment of $250,000, got {first_payment}"
        );
        for pair in outstanding.windows(2) {
            assert!(
                pair[1].1.amount() <= pair[0].1.amount(),
                "Outstanding increased between {:?} and {:?}",
                pair[0],
                pair[1]
            );
        }

        let expected_remaining = [(q1, 750_000.0), (q2, 500_000.0), (q3, 250_000.0)];

        for (date, expected) in expected_remaining {
            let actual = outstanding
                .iter()
                .find(|(d, _)| *d == date)
                .map(|(_, m)| m.amount())
                .unwrap();
            assert!(
                (actual - expected).abs() < 1e-8,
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

    #[test]
    fn custom_principal_at_maturity_emits_requested_amortization_and_residual_notional() {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
        let custom_payment = Money::new(250_000.0, Currency::USD).expect("valid money fixture");

        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::CustomPrincipal {
                items: vec![(maturity, custom_payment)],
            })
            .expect("valid amortization");

        let schedule = builder.build(None, None).unwrap();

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
        let err = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::CustomPrincipal {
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
            })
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
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::StepRemaining {
                schedule: schedule_pairs,
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).unwrap();

        // At maturity: scheduled step-down 800K -> 200K = 600K Amortization.
        assert_cash(
            &schedule,
            CFKind::Amortization,
            &[(q2, 200000.0), (maturity, 600000.0)],
        );
        assert_cash(
            &schedule,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 200000.0)],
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
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: Decimal::new(1, 1),
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).unwrap();

        assert_cash(
            &schedule,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 100000.0),
                (date!(2025 - 07 - 15), 100000.0),
                (date!(2025 - 10 - 15), 100000.0),
                (date!(2026 - 01 - 15), 100000.0),
            ],
        );
        assert_cash(
            &schedule,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 600000.0)],
        );
    }

    /// Test step-remaining amortization produces correct outstanding path
    #[test]
    fn step_remaining_amortization_fixed_values() {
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
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::StepRemaining {
                schedule: schedule_pairs,
            })
            .expect("valid amortization")
            .fixed_cf(standard_fixed_spec())
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).unwrap();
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
                (actual.unwrap() - expected_balance).abs() < 1e-8,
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
        spec.schedule
            .update(|input| input.payment_lag_days = 2)
            .expect("valid schedule update");

        let init = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LinearTo {
                final_notional: Money::new(0.0, Currency::USD).expect("valid money fixture"),
            })
            .expect("valid amortization")
            .fixed_cf(spec)
            .expect("valid fixed cf");

        let schedule = builder.build(None, None).expect("lagged LinearTo schedule");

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
        assert_cash(&schedule, CFKind::Notional, &[(issue, -1000000.0)]);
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
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        }
    }

    fn amortization_flows(amort: AmortizationSpec) -> Vec<(Date, f64)> {
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let init = Money::new(1_000_000.0, Currency::USD).expect("money");
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(init, issue, issue, maturity)
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(amort)
            .expect("valid amortization")
            .fixed_cf(quarterly_spec())
            .expect("valid fixed cf");
        builder
            .build(None, None)
            .expect("schedule")
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Amortization)
            .map(|cf| (cf.get_date(), cf.get_amount().amount()))
            .collect()
    }

    #[test]
    fn per_period_fractions_reach_principal_without_float_conversion() {
        // 18 significant digits, one more than binary64 holds. On 1,000,000 they
        // all sit at or above the 12 decimal places an installment keeps.
        let fraction = Decimal::new(123_456_789_012_345_678, 18);
        let expected = Decimal::new(123_456_789_012_345_678, 12);
        let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let maturity = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        for rule in [
            AmortizationSpec::PercentOfOriginalPerPeriod { fraction },
            AmortizationSpec::PercentOfRemainingPerPeriod { fraction },
        ] {
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::from((1_000_000_i64, Currency::USD)),
                    issue,
                    issue,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(rule)
                .expect("valid amortization")
                .fixed_cf(quarterly_spec())
                .expect("valid fixed cf");
            let schedule = builder.build(None, None).unwrap();
            let payment = schedule
                .get_flows()
                .iter()
                .find(|cf| cf.get_kind() == CFKind::Amortization)
                .unwrap();
            assert_eq!(payment.get_amount().amount_decimal(), expected);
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
                    issue,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(rule)
                .expect("valid amortization")
                .fixed_cf(quarterly_spec())
                .expect("valid fixed cf");
            assert!(matches!(
                builder.build(None, None),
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
        assert_eq!(
            flows.as_slice(),
            &[
                (date!(2025 - 04 - 15), 100000.0),
                (date!(2025 - 07 - 15), 90000.0),
                (date!(2025 - 10 - 15), 81000.0),
                (date!(2026 - 01 - 15), 72900.0)
            ]
        );
    }

    #[test]
    fn linear_between_repays_in_equal_installments_by_end() {
        let start = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let end = Date::from_calendar_date(2026, Month::January, 15).unwrap();
        let flows = amortization_flows(AmortizationSpec::LinearBetween { start, end });
        let expected = [date!(2025 - 07 - 15), date!(2025 - 10 - 15), end];
        assert_eq!(flows.len(), expected.len());
        for ((day, amount), expected_date) in flows.iter().zip(expected) {
            assert_eq!(*day, expected_date);
            assert!((amount - 333333.3333333333).abs() < 1e-8);
        }
    }

    #[test]
    fn linear_between_rejects_an_empty_window_and_unordered_dates() {
        let start = Date::from_calendar_date(2025, Month::April, 15).unwrap();
        let notional = Notional {
            opening_date: date!(2025 - 01 - 01),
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
        let spec = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::new(8, 2),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        };
        let mut builder = CashFlowSchedule::builder();
        let _ = builder
            .principal(
                Money::new(principal, Currency::USD).unwrap(),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .expect("valid amortization")
            .fixed_cf(spec)
            .expect("valid fixed cf");
        let sched = builder.build(None, None).expect("level payment schedule");

        // Offline 8% annual annuity of USD 250456.4545668366. Check each
        // principal and interest entry separately, including the last payment.
        assert_cash(
            &sched,
            CFKind::Fixed,
            &[
                (date!(2026 - 01 - 01), 80000.0),
                (date!(2027 - 01 - 01), 66363.48363465306),
                (date!(2028 - 01 - 01), 51636.04596007839),
                (date!(2029 - 01 - 01), 35730.413271537735),
                (date!(2030 - 01 - 01), 18552.32996791382),
            ],
        );
        assert_cash(
            &sched,
            CFKind::Amortization,
            &[
                (date!(2026 - 01 - 01), 170456.4545668366),
                (date!(2027 - 01 - 01), 184092.97093218353),
                (date!(2028 - 01 - 01), 198820.40860675822),
                (date!(2029 - 01 - 01), 214726.04129529887),
                (date!(2030 - 01 - 01), 231904.1245989228),
            ],
        );
        assert_cash(&sched, CFKind::Notional, &[(issue, -1000000.0)]);
    }

    #[test]
    fn level_payment_retains_tiny_synthetic_tail_rates() {
        use finstack_quant_cashflows::builder::LevelPaymentResetPolicy;
        let issue = date!(2025 - 01 - 15);
        let maturity = date!(2025 - 04 - 15);
        // 120-digit Decimal annuity of USD 1m over the 20 ACT/360 quarters
        // from January 15, 2025, at zero and at 2e-12 a year.
        for (rate, principal, balloon) in [
            (Decimal::ZERO, 50_000.0, 950_000.0),
            (
                Decimal::new(2, 12),
                49_999.999_999_766_01,
                950_000.000_000_234,
            ),
        ] {
            let mut spec = quarterly_spec();
            spec.rate = rate;
            let mut builder = CashFlowSchedule::builder();
            let _ = builder
                .principal(
                    Money::from((1_000_000_i64, Currency::USD)),
                    issue,
                    issue,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: Some(20),
                    reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
                })
                .expect("valid amortization")
                .fixed_cf(spec)
                .expect("valid fixed cf");
            let schedule = builder
                .build(None, None)
                .expect("level payment with balloon");
            assert_cash(&schedule, CFKind::Amortization, &[(maturity, principal)]);
            assert_cash(
                &schedule,
                CFKind::Notional,
                &[(issue, -1_000_000.0), (maturity, balloon)],
            );
        }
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
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: Some(Money::new(400_000.0, Currency::USD).unwrap()),
                amortization_periods: None,
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .expect("valid amortization")
            .fixed_cf(quarterly_spec())
            .expect("valid fixed cf");
        let sched = builder
            .build(None, None)
            .expect("act360 balloon level_payment");
        // ACT/360 service of USD 159832.6312476865 over 4 periods.
        assert_cash(
            &sched,
            CFKind::Fixed,
            &[
                (date!(2025 - 04 - 15), 12500.0),
                (date!(2025 - 07 - 15), 10776.76813284174),
                (date!(2025 - 10 - 15), 8990.591460923211),
                (date!(2026 - 01 - 15), 7063.165396981234),
            ],
        );
        assert_cash(
            &sched,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 147332.63124768654),
                (date!(2025 - 07 - 15), 149055.8631148448),
                (date!(2025 - 10 - 15), 150842.03978676334),
                (date!(2026 - 01 - 15), 152769.4658507053),
            ],
        );
        assert_cash(
            &sched,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 400000.0)],
        );

        let mut builder2 = CashFlowSchedule::builder();
        let _ = builder2
            .principal(
                Money::new(1_000_000.0, Currency::USD).unwrap(),
                issue,
                issue,
                maturity,
            )
            .expect("valid principal")
            .principal_exchange(
                finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
            )
            .expect("valid principal exchange")
            .amortization(AmortizationSpec::LevelPayment {
                start: None,
                end: None,
                final_notional: None,
                amortization_periods: Some(20),
                reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
            })
            .expect("valid amortization")
            .fixed_cf(quarterly_spec())
            .expect("valid fixed cf");
        let sched2 = builder2
            .build(None, None)
            .expect("amortization_periods balloon");
        // ACT/360 service of USD 56914.71783344695 over the 20 real quarters
        // from January 2025 to January 2030, solved by rolling the balance.
        assert_cash(
            &sched2,
            CFKind::Fixed,
            &[
                (date!(2025 - 04 - 15), 12500.0),
                (date!(2025 - 07 - 15), 12077.5362051606),
                (date!(2025 - 10 - 15), 11637.336840211186),
                (date!(2026 - 01 - 15), 11058.79252751984),
            ],
        );
        assert_cash(
            &sched2,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 44414.71783344695),
                (date!(2025 - 07 - 15), 44837.181628286344),
                (date!(2025 - 10 - 15), 45277.38099323576),
                (date!(2026 - 01 - 15), 45855.92530592711),
            ],
        );
        assert_cash(
            &sched2,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 819614.7942391038)],
        );
    }

    #[test]
    fn level_payment_floating_reset_policies_cover_recast_cap_zero_and_neg_amort() {
        use finstack_quant_cashflows::builder::{
            FloatingCouponSpec, FloatingRateSpec, LevelPaymentResetPolicy, ScheduleParams,
        };
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::ForwardCurve;
        use finstack_quant_core::types::CurveId;

        let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let maturity = Date::from_calendar_date(2027, Month::January, 1).unwrap();
        // Steep upward forward curve: ~2% in Y1, jumping sharply to ~35% in Y2 so Y2 interest > Y1 PMT!
        // Six-month factors from 2% continuous in year one and 35% in year two.
        let fwd = ForwardCurve::builder("USD-FLOAT")
            .base_date(issue)
            .day_count(DayCount::Thirty360)
            .index_tenor(Tenor::semi_annual())
            .knots([
                (0.0, 1.0),
                (0.5, 0.9900498337491681),
                (1.0, 0.9801986733067553),
                (1.5, 0.8228346580560184),
                (2.0, 0.6907343306373547),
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
                forward_curve_id: Some(CurveId::new("USD-FLOAT")),
                spread_bp: rust_decimal::Decimal::ZERO,
                gearing: rust_decimal::Decimal::ONE,
                gearing_includes_spread: true,
                index_floor_bp: None,
                index_cap_bp: None,
                all_in_floor_bp: None,
                all_in_cap_bp: None,
                overnight_index_constraints: None,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
                overnight_basis: None,
                index_day_count: Some(DayCount::Thirty360),
            },
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::semi_annual(),
                day_count: DayCount::Thirty360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::ShortFront,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        };

        let build = |policy: LevelPaymentResetPolicy| {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(
                    Money::new(100.0, Currency::USD).unwrap(),
                    issue,
                    issue,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(AmortizationSpec::LevelPayment {
                    start: None,
                    end: None,
                    final_notional: None,
                    amortization_periods: Some(20),
                    reset_policy: policy,
                })
                .expect("valid amortization")
                .floating_cf(float_spec.clone())
                .expect("valid floating cf");
            b.build(Some(&market), Some(issue))
                .expect("floating level payment")
        };

        // 1. ReamortizeOnReset recasts higher payment in Y2 and still pays positive principal
        let recast = build(LevelPaymentResetPolicy::ReamortizeOnReset);
        // The 20-payment low-rate annuity pays 5.544331018538 semiannually.
        // Recasting the remaining 18 payments raises service to 18.157741301180.
        assert_cash(
            &recast,
            CFKind::Amortization,
            &[
                (date!(2025 - 07 - 01), 4.539314310121397),
                (date!(2026 - 01 - 01), 4.584935177385672),
                (date!(2026 - 07 - 01), 0.778097833857056),
                (date!(2027 - 01 - 01), 0.9269061007364893),
            ],
        );
        assert_cash(
            &recast,
            CFKind::Notional,
            &[(issue, -100.0), (maturity, 89.17074657789938)],
        );

        let cap_zero = build(LevelPaymentResetPolicy::FixedPaymentCapZero);
        assert_cash(&cap_zero, CFKind::Pik, &[]);
        assert_cash(
            &cap_zero,
            CFKind::Amortization,
            &[
                (date!(2025 - 07 - 01), 4.539314310121397),
                (date!(2026 - 01 - 01), 4.584935177385672),
            ],
        );
        assert_cash(
            &cap_zero,
            CFKind::Notional,
            &[(issue, -100.0), (maturity, 90.87575051249293)],
        );

        let neg_amort = build(LevelPaymentResetPolicy::FixedPaymentNegativeAmort);
        assert_cash(
            &neg_amort,
            CFKind::Amortization,
            &[
                (date!(2025 - 07 - 01), 4.539314310121397),
                (date!(2026 - 01 - 01), 4.584935177385672),
            ],
        );
        assert_cash(
            &neg_amort,
            CFKind::Notional,
            &[(issue, -100.0), (maturity, 116.80983413831741)],
        );

        // Unpaid interest is capitalized at each high-rate boundary.
        let expected = &[
            (date!(2026 - 07 - 01), 11.835312448784636),
            (date!(2027 - 01 - 01), 14.09877117703984),
        ];
        let pik: Vec<_> = neg_amort
            .get_flows()
            .iter()
            .filter(|cf| cf.get_kind() == CFKind::Pik)
            .collect();
        assert_eq!(pik.len(), expected.len());
        for (row, (day, delta)) in pik.iter().zip(expected) {
            assert_eq!(row.get_date(), *day);
            assert_eq!(row.get_balance_date(), Some(*day));
            assert_eq!(row.get_amount(), Money::zero(Currency::USD));
            assert!(
                (row.get_principal_delta().expect("PIK posting").amount() - delta).abs() < 1e-10
            );
        }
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
        assert_eq!(
            base_flows.as_slice(),
            &[
                (date!(2025 - 04 - 15), 100000.0),
                (date!(2025 - 07 - 15), 200000.0),
                (date!(2025 - 10 - 15), 200000.0),
                (date!(2026 - 01 - 15), 100000.0)
            ]
        );
        let run_order = |order: PrepaymentApplicationOrder| {
            let mut b = CashFlowSchedule::builder();
            let _ = b
                .principal(
                    Money::new(1_000_000.0, Currency::USD).unwrap(),
                    issue,
                    issue,
                    maturity,
                )
                .expect("valid principal")
                .principal_exchange(
                    finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal,
                )
                .expect("valid principal exchange")
                .amortization(weighted.clone())
                .expect("valid amortization")
                .prepayment_application_order(order)
                .expect("valid prepayment application order")
                .add_principal_event(
                    PrincipalEventSpec::new(
                        prepay_date,
                        prepay_date,
                        Money::new(-250_000.0, Currency::USD).unwrap(),
                        Money::new(250_000.0, Currency::USD).unwrap(),
                        CFKind::PrePayment,
                    )
                    .expect("valid principal event"),
                )
                .expect("add principal event")
                .fixed_cf(quarterly_spec())
                .expect("valid fixed cf");
            b.build(None, None).expect("prepaid weighted schedule")
        };
        let inverse = run_order(PrepaymentApplicationOrder::InverseOrder);
        assert_cash(
            &inverse,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 100000.0),
                (date!(2025 - 07 - 15), 200000.0),
                (date!(2025 - 10 - 15), 200000.0),
                (date!(2026 - 01 - 15), 100000.0),
            ],
        );
        assert_cash(
            &inverse,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 150000.0)],
        );
        let prorata = run_order(PrepaymentApplicationOrder::ProRata);
        assert_cash(
            &prorata,
            CFKind::Amortization,
            &[
                (date!(2025 - 04 - 15), 75000.0),
                (date!(2025 - 07 - 15), 150000.0),
                (date!(2025 - 10 - 15), 150000.0),
                (date!(2026 - 01 - 15), 75000.0),
            ],
        );
        assert_cash(
            &prorata,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 300000.0)],
        );
        let forward = run_order(PrepaymentApplicationOrder::ForwardOrder);
        assert_cash(
            &forward,
            CFKind::Amortization,
            &[
                (date!(2025 - 07 - 15), 50000.0),
                (date!(2025 - 10 - 15), 200000.0),
                (date!(2026 - 01 - 15), 100000.0),
            ],
        );
        assert_cash(
            &forward,
            CFKind::Notional,
            &[(issue, -1000000.0), (maturity, 400000.0)],
        );
    }
}
