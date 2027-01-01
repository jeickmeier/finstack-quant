//! Property-based tests for revolving credit facilities.
//!
//! These tests use proptest to verify invariants hold across a wide range of inputs.

use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepayEvent, DrawRepaySpec, RevolvingCredit, RevolvingCreditFees, StochasticUtilizationSpec,
    UtilizationProcess,
};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::Month;

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        WithSource("proptest-regressions")
    ))]
    /// Property: Mean-reverting utilization parameters should always produce valid process
    #[test]
    fn prop_utilization_process_valid_params(
        target_rate in 0.0f64..1.0,
        speed in 0.01f64..10.0,
        volatility in 0.0f64..1.0,
    ) {
        let process = UtilizationProcess::MeanReverting {
            theta: target_rate,
            kappa: speed,
            sigma: volatility,
            spread_sensitivity: 0.0,
        };

        // Process should be constructible
        match process {
            UtilizationProcess::MeanReverting { theta: t, kappa: s, sigma: v, .. } => {
                prop_assert!((0.0..=1.0).contains(&t), "Target rate should be in [0, 1]");
                prop_assert!(s > 0.0, "Speed should be positive");
                prop_assert!(v >= 0.0, "Volatility should be non-negative");
            }
        }
    }

    /// Property: Facility utilization rate should always be in [0, 1] across the full range
    #[test]
    fn prop_utilization_rate_bounded(
        commitment in 10_000_000.0f64..100_000_000.0,
        util in 0.0f64..=1.0,
    ) {
        let drawn = commitment * util;
        let facility = RevolvingCredit::builder()
            .id("TEST".into())
            .commitment(Money::new(commitment, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(drawn, Currency::USD).expect("valid money fixture"))
            .issue_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .maturity(Date::from_calendar_date(2026, Month::January, 1).unwrap())
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(5, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .unwrap();

        let util_rate = facility.utilization_at(facility.issue_date);

        prop_assert!((0.0..=1.0).contains(&util_rate),
            "Utilization rate {} should be in [0, 1]", util_rate);
    }

    /// Property: Draw events should increase drawn balance, repay events should decrease it
    #[test]
    fn prop_draw_repay_balance_consistency(
        initial_drawn in 1_000_000.0f64..5_000_000.0,
        draw_amount in 100_000.0f64..1_000_000.0,
    ) {
        let commitment = 10_000_000.0;
        let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let end = Date::from_calendar_date(2026, Month::January, 1).unwrap();
        let draw_date = Date::from_calendar_date(2025, Month::March, 1).unwrap();

        // Create facility with a draw event
        let facility = RevolvingCredit::builder()
            .id("TEST".into())
            .commitment(Money::new(commitment, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(initial_drawn, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(5, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![
                DrawRepayEvent {
                    date: draw_date,
                    amount: Money::new(draw_amount, Currency::USD).expect("valid money fixture"),
                    is_draw: true,
                },
            ]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .unwrap();

        // Calculate balance after draw
        use finstack_quant_valuations_fixed_income::revolving_credit::cashflow_engine::calculate_drawn_balance_at_date;
        let balance_after =
            calculate_drawn_balance_at_date(&facility, facility.issue_date, draw_date).unwrap();

        prop_assert!(
            (balance_after.amount() - (initial_drawn + draw_amount)).abs() < 1e-6,
            "draw must add exact draw_amount: got {}, expected {}",
            balance_after.amount(),
            initial_drawn + draw_amount
        );
        prop_assert!(balance_after.amount() <= commitment,
            "Balance should not exceed commitment");
    }

    /// Property: Cashflows should be ordered by date
    #[test]
    fn prop_cashflows_date_ordering(
        initial_drawn in 1_000_000.0f64..5_000_000.0,
    ) {
        let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let end = Date::from_calendar_date(2026, Month::January, 1).unwrap();

        let facility = RevolvingCredit::builder()
            .id("TEST".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(initial_drawn, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(5, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::default())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .unwrap();

        let schedule = facility.raw_cashflow_schedule(&MarketContext::new(),start).unwrap();

        // Check that cashflows are ordered by date
        for i in 1..schedule.get_flows().len() {
            prop_assert!(schedule.get_flows()[i].get_date() >= schedule.get_flows()[i-1].get_date(),
                "Cashflows should be ordered by date");
        }
    }

    /// Property: Fee rates should produce non-negative fee amounts
    #[test]
    fn prop_fees_non_negative(
        commitment_fee_bp in 0.01f64..100.0,
        usage_fee_bp in 0.01f64..100.0,
        facility_fee_bp in 0.01f64..100.0,
    ) {
        let start = Date::from_calendar_date(2025, Month::January, 1).unwrap();
        let end = Date::from_calendar_date(2026, Month::January, 1).unwrap();

        let facility = RevolvingCredit::builder()
            .id("TEST".into())
            .commitment(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(start)
            .maturity(end)
            .rate(RateSpec::Fixed { rate: rust_decimal::Decimal::new(5, 2) })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(commitment_fee_bp, usage_fee_bp, facility_fee_bp).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing)
            .build()
            .unwrap();

        let schedule = facility.raw_cashflow_schedule(&MarketContext::new(),start).unwrap();

        use finstack_quant_core::cashflow::CFKind;
        for kind in [CFKind::CommitmentFee,CFKind::UsageFee,CFKind::FacilityFee] {
            let fees:Vec<_>=schedule.get_flows().iter().filter(|cf| cf.get_kind()==kind).collect();
            prop_assert_eq!(fees.len(),4,"expected quarterly {:?} rows",kind);
            for cf in fees {
                prop_assert!(cf.get_amount().amount()>0.0,"nonpositive {:?} cashflow",kind);
            }
        }
    }

    /// Property: Stochastic utilization spec should have valid parameters
    #[test]
    fn prop_stochastic_spec_valid(
        target_rate in 0.1f64..0.9,
        speed in 0.1f64..5.0,
        volatility in 0.01f64..0.5,
    ) {
        let process = UtilizationProcess::MeanReverting {
            theta: target_rate,
            kappa: speed,
            sigma: volatility,
            spread_sensitivity: 0.0,
        };

        let spec = StochasticUtilizationSpec {
            utilization_process: process,
            mc_config: None,
        };

        match spec.utilization_process {
            UtilizationProcess::MeanReverting { theta: t, .. } => {
                prop_assert!((0.0..=1.0).contains(&t), "Target rate should be in [0, 1]");
            }
        }
    }
}

#[cfg(test)]
mod deterministic_tests {
    use super::*;

    #[test]
    fn draw_and_fee_rows_match_lender_contract() {
        use finstack_quant_core::cashflow::CFKind;
        use finstack_quant_valuations_fixed_income::revolving_credit::cashflow_engine::calculate_drawn_balance_at_date;
        use time::macros::date;
        let start = date!(2025 - 01 - 01);
        let draw_date = date!(2025 - 04 - 01);
        let facility = RevolvingCredit::builder()
            .id("TEST-FEE-ROWS".into())
            .commitment(Money::from((10_000_000_i64, Currency::USD)))
            .drawn(Money::from((4_000_000_i64, Currency::USD)))
            .issue_date(start)
            .maturity(date!(2025 - 07 - 01))
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(20.0, 10.0, 5.0).unwrap())
            .draw_repay_spec(DrawRepaySpec::Deterministic(vec![DrawRepayEvent {
                date: draw_date,
                amount: Money::from((1_500_000_i64, Currency::USD)),
                is_draw: true,
            }]))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.0)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .unwrap();
        assert_eq!(facility.utilization_at(start), 0.4);
        assert_eq!(
            calculate_drawn_balance_at_date(&facility, start, draw_date)
                .unwrap()
                .amount(),
            5_500_000.0
        );
        let schedule = facility
            .raw_cashflow_schedule(&MarketContext::new(), start)
            .expect("schedule");
        // First quarter, ACT/360, 6m available, 4m outstanding, 10m commitment.
        for (kind, amount) in [
            (CFKind::CommitmentFee, 3000.0),
            (CFKind::UsageFee, 1000.0),
            (CFKind::FacilityFee, 1250.0),
        ] {
            let row = schedule
                .get_flows()
                .iter()
                .find(|cf| cf.get_date() == draw_date && cf.get_kind() == kind)
                .expect("first fee");
            assert!((row.get_amount().amount() - amount).abs() < 1e-8);
        }
    }

    #[test]
    fn test_zero_commitment_invalid() {
        let result = RevolvingCredit::builder()
            .id("ZERO".into())
            .commitment(Money::new(0.0, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(0.0, Currency::USD).expect("valid money fixture"))
            .issue_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .maturity(Date::from_calendar_date(2026, Month::January, 1).unwrap())
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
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
            .build();

        assert!(result.is_err(), "zero commitment must fail construction");
    }

    #[test]
    fn test_full_utilization() {
        let commitment = 10_000_000.0;
        let facility = RevolvingCredit::builder()
            .id("FULL".into())
            .commitment(Money::new(commitment, Currency::USD).expect("valid money fixture"))
            .drawn(Money::new(commitment, Currency::USD).expect("valid money fixture"))
            .issue_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .maturity(Date::from_calendar_date(2026, Month::January, 1).unwrap())
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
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
            .unwrap();

        assert!((facility.utilization_at(facility.issue_date) - 1.0).abs() < 1e-10);
    }
}
