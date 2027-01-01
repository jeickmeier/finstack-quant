//! Capital structure integration tests for spec builders.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_statements::capital_structure::build_instrument_from_spec;
use finstack_quant_statements::types::{DebtInstrumentSpec, FinancialStatementInstrument};
use finstack_quant_valuations::instruments::PayReceive;
use time::Month;

use crate::rates_support;
use crate::support;

use rates_support::usd_irs_swap;

#[test]
fn test_build_instrument_from_bond_spec() {
    let bond = {
    let __issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let __maturity = Date::from_calendar_date(2030, Month::January, 15).expect("valid date");
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new("BOND-001"))
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("Bond::fixed should succeed with valid parameters");

    let spec = DebtInstrumentSpec {
        id: "BOND-001".to_string(),
        spec: FinancialStatementInstrument::Bond(bond),
    };

    let instrument = build_instrument_from_spec(&spec).expect("bond should build");
    let notional = instrument
        .notional()
        .expect("valid amount")
        .expect("bond exposes notional");
    assert_eq!(notional.currency(), Currency::USD);
}

#[test]
fn test_build_instrument_from_swap_spec() {
    let swap = usd_irs_swap(
        InstrumentId::new("SWAP-001"),
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.04,
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
        Date::from_calendar_date(2030, Month::January, 1).expect("valid date"),
        PayReceive::Pay,
    )
    .expect("swap should build");

    let spec = DebtInstrumentSpec {
        id: "SWAP-001".to_string(),
        spec: FinancialStatementInstrument::InterestRateSwap(swap),
    };

    let instrument = build_instrument_from_spec(&spec).expect("swap should build");
    let notional = instrument
        .notional()
        .expect("valid amount")
        .expect("swap exposes notional");
    assert_eq!(notional.currency(), Currency::USD);
}

#[test]
fn test_reporting_totals_sum_without_fx_when_same_currency() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let bond_1 = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new("BOND-1"))
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond_1");

    let bond_2 = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new("BOND-2"))
            .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("bond_2");

    let cashflows = support::bond_flows(
        [("BOND-1", bond_1), ("BOND-2", bond_2)],
        "2025M1..M1",
        issue,
    );
    assert_eq!(cashflows.reporting_currency, Some(Currency::USD));
    assert_eq!(cashflows.by_instrument.len(), 2);

    let period_id =
        finstack_quant_core::dates::PeriodId::month(2025, 1).expect("valid period fixture");

    // Debt balance totals should sum across instruments even without FX matrix present.
    let total_balance = cashflows
        .get_component("debt_balance", "total", &period_id)
        .expect("total debt balance");
    assert_eq!(total_balance, 3_000_000.0);

    // Accrued interest totals should be consistent with per-instrument values.
    let a1 = cashflows
        .get_component("accrued_interest", "BOND-1", &period_id)
        .expect("accrued 1");
    let a2 = cashflows
        .get_component("accrued_interest", "BOND-2", &period_id)
        .expect("accrued 2");
    let total_accrued = cashflows
        .get_component("accrued_interest", "total", &period_id)
        .expect("total accrued");
    // January 31, 30/360 on USD 1m at 5% and USD 2m at 6%.
    assert!((a1 - 4166.666666666667).abs() < 1e-9);
    assert!((a2 - 10000.0).abs() < 1e-9);
    assert!((total_accrued - 14166.666666666666).abs() < 1e-9);
}

#[test]
fn test_capital_structure_builds_revolving_credit() {
    // RevolvingCredit had no typed DebtInstrumentSpec variant and was absent
    // from the old `Generic` brute-force list (Bond/IRS/TermLoan/Deposit/FRA/
    // Repo). Routing through the canonical registry makes it constructible.
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;

    let rcf = RevolvingCredit::example().expect("example RevolvingCredit");
    let spec = DebtInstrumentSpec {
        id: "RCF-001".to_string(),
        spec: FinancialStatementInstrument::RevolvingCredit(rcf),
    };

    build_instrument_from_spec(&spec)
        .expect("revolving credit must build via the canonical registry");
}
