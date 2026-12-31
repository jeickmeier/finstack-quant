//! Unit tests for pricing metrics (Accrued, Dirty/Clean Price, WAL).
//!
//! Tests cover:
//! - Accrued interest calculations
//! - Dirty price calculations
//! - Clean price calculations
//! - WAL calculations from cashflows
//! - Mathematical precision and edge cases

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::structured_credit::TrancheCashflows;
use time::Month;

// Explicit, independently specified cash and par on each payment.
fn repayment(date: Date, cash: i64, delta: i64) -> finstack_quant_core::cashflow::CashFlow {
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    CashFlowParams::new(
        date,
        None,
        Money::from((cash, Currency::USD)),
        CFKind::Amortization,
        0.0,
        None,
    )
    .with_principal(Money::from((delta, Currency::USD)), date)
    .build()
    .expect("repayment")
}

#[test]
fn test_wal_calculation_equal_payments() {
    // Arrange: Equal principal payments over 4 years
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                25_000,
                -25_000,
            ),
            repayment(
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                25_000,
                -25_000,
            ),
            repayment(
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                25_000,
                -25_000,
            ),
            repayment(
                Date::from_calendar_date(2029, Month::January, 1).unwrap(),
                25_000,
                -25_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2029, Month::January, 1).unwrap(),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: (25k×1 + 25k×2 + 25k×3 + 25k×4) / 100k = 2.5 years
    assert!((wal - 2.5).abs() < 0.01);
}

#[test]
fn test_wal_calculation_front_loaded_payments() {
    // Arrange: Most principal paid early
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                70_000,
                -70_000,
            ),
            repayment(
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                20_000,
                -20_000,
            ),
            repayment(
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                10_000,
                -10_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                Money::new(70_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                Money::new(20_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: (70k×1 + 20k×2 + 10k×3) / 100k = 1.4 years
    assert!((wal - 1.4).abs() < 0.01);
}

#[test]
fn test_wal_calculation_back_loaded_payments() {
    // Arrange: Most principal paid late
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                10_000,
                -10_000,
            ),
            repayment(
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                20_000,
                -20_000,
            ),
            repayment(
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                70_000,
                -70_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                Money::new(20_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                Money::new(70_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: (10k×1 + 20k×2 + 70k×3) / 100k = 2.6 years
    assert!((wal - 2.6).abs() < 0.01);
}

#[test]
fn test_wal_calculation_single_payment() {
    // Arrange: Bullet payment
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![repayment(
            Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            100_000,
            -100_000,
        )],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![(
            Date::from_calendar_date(2030, Month::January, 1).unwrap(),
            Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        )],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: Should be exactly 5 years
    assert!((wal - 5.0).abs() < 0.01);
}

#[test]
fn test_wal_calculation_empty_cashflows() {
    // Arrange: No principal payments
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap();

    assert_eq!(wal, None);

    cashflows.final_balance = Money::from((100_i64, Currency::USD));
    assert!(
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn test_wal_ignores_past_cashflows() {
    // Arrange: Some cashflows in the past
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "TEST".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2024, Month::January, 1).unwrap(),
                50_000,
                -50_000,
            ),
            repayment(
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                50_000,
                -50_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2024, Month::January, 1).unwrap(),
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"), // In the past - should ignore
            ),
            (
                Date::from_calendar_date(2026, Month::January, 1).unwrap(),
                Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: Only future cashflow counts → 1 year
    assert!((wal - 1.0).abs() < 0.01);
}

// Market Standard WAL Tests

#[test]
fn test_wal_rmbs_with_psa() {
    // Arrange: Typical RMBS principal schedule (front-loaded due to prepayments)
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "RMBS_AAA".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                40_000,
                -40_000,
            ),
            repayment(
                Date::from_calendar_date(2029, Month::January, 1).unwrap(),
                35_000,
                -35_000,
            ),
            repayment(
                Date::from_calendar_date(2031, Month::January, 1).unwrap(),
                25_000,
                -25_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                Money::new(40_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2029, Month::January, 1).unwrap(),
                Money::new(35_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2031, Month::January, 1).unwrap(),
                Money::new(25_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: (40k×2 + 35k×4 + 25k×6) / 100k = 3.7 years (typical for RMBS)
    assert!((wal - 3.7).abs() < 0.01);
}

#[test]
fn test_wal_clo_short_duration() {
    // Arrange: Typical CLO with faster amortization
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let cashflows = TrancheCashflows {
        tranche_id: "CLO_AAA".to_string(),
        cashflows: vec![],
        detailed_flows: vec![
            repayment(
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                60_000,
                -60_000,
            ),
            repayment(
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                40_000,
                -40_000,
            ),
        ],
        accrual_periods: Vec::new(),
        interest_flows: vec![],
        principal_flows: vec![
            (
                Date::from_calendar_date(2027, Month::January, 1).unwrap(),
                Money::new(60_000.0, Currency::USD).expect("valid money fixture"),
            ),
            (
                Date::from_calendar_date(2028, Month::January, 1).unwrap(),
                Money::new(40_000.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
        pik_flows: vec![],
        deferred_flows: Vec::new(),
        final_balance: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_interest: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_principal: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        total_pik: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        total_deferred: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        writedown_flows: vec![],
        total_writedown: Money::new(0.0, Currency::USD).expect("valid money fixture"),
    };

    // Act
    let wal =
        finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal(
            &cashflows, as_of,
        )
        .unwrap()
        .expect("eligible principal");

    // Assert: (60k×2 + 40k×3) / 100k = 2.4 years (typical for CLO AAA)
    assert!((wal - 2.4).abs() < 0.01);
}

#[test]
fn wal_distinguishes_same_day_par_from_unavailable_and_excludes_premium() {
    use finstack_quant_valuations_structured_credit::structured_credit::calculate_tranche_wal;
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    let zero = Money::zero(Currency::USD);
    let first = Money::from((40_i64, Currency::USD));
    let second = Money::from((66_i64, Currency::USD));
    let mut stream = TrancheCashflows {
        tranche_id: "A".into(),
        cashflows: vec![(as_of, first)],
        detailed_flows: vec![repayment(as_of, 40, -40)],
        accrual_periods: vec![],
        interest_flows: vec![],
        principal_flows: vec![(as_of, first)],
        pik_flows: vec![],
        deferred_flows: vec![],
        final_balance: zero,
        total_interest: zero,
        total_principal: first,
        total_pik: zero,
        total_deferred: zero,
        writedown_flows: vec![],
        total_writedown: zero,
    };
    assert_eq!(calculate_tranche_wal(&stream, as_of).unwrap(), Some(0.0));
    stream.cashflows.push((maturity, second));
    stream.principal_flows.push((maturity, second));
    stream.total_principal = Money::from((106_i64, Currency::USD));
    assert!(calculate_tranche_wal(&stream, as_of).is_err());
    stream.detailed_flows.push(repayment(maturity, 66, -60));
    // 40 par at day zero, 60 par at day 365. Six of premium is cash only.
    assert_eq!(calculate_tranche_wal(&stream, as_of).unwrap(), Some(0.6));
}
