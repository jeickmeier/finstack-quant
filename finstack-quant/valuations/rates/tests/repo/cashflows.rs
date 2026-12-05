//! Tests for repo cashflow schedule generation.

use super::fixtures::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
use finstack_quant_valuations_rates::repo::Repo;

#[test]
fn export_reconciles_funding_and_repayment_at_adjusted_settlement_dates() {
    let market = create_standard_market_context();
    let curve = market.get_discount("USD-OIS").unwrap();
    let principal = Money::from((1_000_000_i64, Currency::USD));
    let repo = Repo::term(
        "REPO-SETTLEMENT",
        principal,
        treasury_collateral(),
        0.045,
        date(2025, 1, 11),
        date(2025, 1, 18),
        "USD-OIS",
    )
    .unwrap();
    let start = date(2025, 1, 13);
    let maturity = date(2025, 1, 21);
    assert_eq!(repo.adjusted_dates().unwrap(), (start, maturity));
    // Eight ACT/360 days at 4.5% on USD 1m earn USD 1,000.
    let exchanges = [
        (start, CFKind::Notional, -1_000_000.0),
        (maturity, CFKind::Notional, 1_000_000.0),
        (maturity, CFKind::Fixed, 1_000.0),
    ];
    for as_of in [
        date(2025, 1, 11),
        start,
        date(2025, 1, 18),
        maturity,
        date(2025, 1, 22),
    ] {
        let export = instrument_cashflows(&repo, &market, &as_of.to_string(), "discounting")
            .expect("repo cashflow export must reconcile");
        let mut expected_total = 0.0;
        for (date, kind, cash) in exchanges {
            let row = export
                .flows
                .iter()
                .find(|row| row.date == date && row.kind == kind);
            if date < as_of {
                assert!(row.is_none());
                continue;
            }
            let row = row.expect("contractual exchange");
            assert_eq!(row.amount, cash);
            if as_of == maturity {
                assert_eq!(row.native_pv, None);
                assert_eq!(row.pv, 0.0);
            } else {
                let expected = cash * curve.df_between_dates(as_of, date).unwrap();
                assert!((row.pv - expected).abs() < 1e-7);
                assert!((row.native_pv.unwrap().amount() - expected).abs() < 1e-7);
                expected_total += expected;
            }
        }
        assert!((export.total_pv - expected_total).abs() < 1e-7);
        assert!((repo.pv(&market, as_of).unwrap().amount() - expected_total).abs() < 1e-7);
    }
}

#[test]
fn period_cash_and_pv_conserve_repo_funding_and_repayment() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations_core::metrics::collect_period_cash;

    let market = MarketContext::new()
        .insert(create_flat_discount_curve())
        .unwrap();
    let repo = Repo::term(
        "REPO-PERIOD-CASH",
        Money::from((1_000_000_i64, Currency::USD)),
        treasury_collateral(),
        0.045,
        date(2025, 1, 11),
        date(2025, 1, 18),
        "USD-FLAT",
    )
    .unwrap();
    let funding = date(2025, 1, 13);
    let repayment = date(2025, 1, 21);
    for (start, end, expected_cash, expected_income) in [
        (date(2025, 1, 12), funding, 0.0, 0.0),
        (funding, date(2025, 1, 14), -1_000_000.0, 0.0),
        (date(2025, 1, 20), repayment, 1_001_000.0, 1_000.0),
        (repayment, date(2025, 1, 22), 0.0, 0.0),
        (funding, repayment, 1_000.0, 1_000.0),
        (funding, funding, 0.0, 0.0),
        (repayment, repayment, 0.0, 0.0),
    ] {
        let cash = collect_period_cash(&repo, &market, start, end, Currency::USD).unwrap();
        assert_eq!(cash.total.amount(), expected_cash);
        assert_eq!(cash.income.amount(), expected_income);
        let opening_pv = repo.value(&market, start).unwrap();
        let closing_pv = repo.value(&market, end).unwrap();
        assert_eq!(closing_pv.checked_add(cash.total).unwrap(), opening_pv);
    }
}

#[test]
fn test_cashflow_schedule_structure() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_STRUCTURE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    // Initial principal, maturity interest, and maturity principal.
    assert_eq!(cashflows.len(), 3);
}

#[test]
fn test_full_schedule_marks_initial_exchange_as_notional() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_KIND",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let schedule = repo
        .cashflow_schedule(&context, date(2025, 1, 10))
        .expect("repo full schedule");

    assert_eq!(schedule.get_flows().len(), 3);
    assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::Notional);
    assert_eq!(schedule.get_flows()[1].get_kind(), CFKind::Fixed);
    assert_eq!(schedule.get_flows()[2].get_kind(), CFKind::Notional);
    assert_eq!(schedule.get_flows()[2].get_amount(), repo.cash_amount);
}

#[test]
fn test_initial_cashflow_negative() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_INITIAL",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    let (start_date, cash_outflow) = &cashflows[0];

    assert_eq!(*start_date, date(2025, 1, 15));
    assert_eq!(
        cash_outflow.amount(),
        -1_000_000.0,
        "Initial flow should be negative (outflow)"
    );
    assert_eq!(cash_outflow.currency(), Currency::USD);
}

#[test]
fn test_final_cashflow_includes_interest() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_FINAL",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    let maturity_date = cashflows[1].0;
    let cash_inflow = cashflows[1].1.checked_add(cashflows[2].1).unwrap();

    assert_eq!(maturity_date, date(2025, 4, 15));
    assert!(
        cash_inflow.amount() > 1_000_000.0,
        "Final flow should include interest"
    );
    assert_eq!(cash_inflow.currency(), Currency::USD);

    // Verify it matches total repayment
    let expected_repayment = repo.total_repayment().unwrap();
    assert_money_approx_eq(cash_inflow, expected_repayment, 0.01);
}

#[test]
fn test_cashflow_dates_match_repo_dates() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    // Use business days (Wed/Mon) to avoid adjustment
    // Note: Repo::term sets target2 calendar + Following BDC
    let start = date(2025, 1, 15); // Wednesday - business day
    let maturity = date(2025, 8, 1); // Friday - business day

    let repo = Repo::term(
        "CF_DATES",
        Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.045,
        start,
        maturity,
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    // Get the expected adjusted dates
    let (adj_start, adj_maturity) = repo.adjusted_dates().unwrap();

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    assert_eq!(
        cashflows[0].0, adj_start,
        "First cashflow should be at adjusted start date"
    );
    assert_eq!(
        cashflows[1].0, adj_maturity,
        "Second cashflow should be at adjusted maturity"
    );
    assert_eq!(cashflows[2].0, adj_maturity);
}

#[test]
fn test_cashflow_net_present_value() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_NPV",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    // Net cashflow should equal interest amount (ignoring time value)
    let net_undiscounted = cashflows
        .iter()
        .try_fold(Money::from((0_i64, Currency::USD)), |total, (_, cash)| {
            total.checked_add(*cash)
        })
        .unwrap();
    let interest = repo.interest_amount().unwrap();

    assert_money_approx_eq(net_undiscounted, interest, 0.01);
}

#[test]
fn test_value_matches_discounted_provider_flows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();
    let as_of = date(2025, 1, 10);

    let repo = Repo::term(
        "CF_VALUE_PATH",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let pv = repo.value(&context, as_of).expect("repo value");
    let discount = context.get_discount("USD-OIS").expect("discount curve");
    let provider_flows = repo
        .dated_cashflows(&context, as_of)
        .expect("provider flows should build");
    let discounted_total = provider_flows
        .into_iter()
        .try_fold(
            Money::new(0.0, Currency::USD).expect("valid money fixture"),
            |acc, (date, amount)| {
                let df = discount.df_between_dates(as_of, date)?;
                acc.checked_add(amount.checked_mul_f64(df)?)
            },
        )
        .expect("discounting provider flows should succeed");

    assert_money_approx_eq(pv, discounted_total, 0.01);
}

#[test]
fn test_dated_flows_exclude_settled_start_leg_mid_life() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_MIDLIFE",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo
        .dated_cashflows(&context, date(2025, 2, 1))
        .expect("mid-life dated flows should build");

    assert_eq!(cashflows.len(), 2);
    assert_eq!(cashflows[0].0, date(2025, 4, 15));
    assert_eq!(cashflows[1].0, date(2025, 4, 15));
    assert!(cashflows[0].1.amount() > 0.0);
}

#[test]
fn test_zero_rate_cashflows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_ZERO",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.0, // Zero rate
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    // Final cashflow should equal principal (no interest)
    assert_eq!(cashflows[1].1.amount(), 0.0);
    assert_eq!(cashflows[2].1.amount(), 1_000_000.0);
}

#[test]
fn test_overnight_repo_cashflows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::overnight(
        "CF_OVERNIGHT",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        0.05,
        date(2025, 1, 15),
        "usny",    // Calendar ID for business day adjustment
        "USD-OIS", // Discount curve ID
    )
    .unwrap();

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 14)).unwrap();

    assert_eq!(cashflows.len(), 3);
    assert_eq!(cashflows[0].0, date(2025, 1, 15));
    assert!(cashflows[1].0 > date(2025, 1, 15), "Maturity after start");

    // Small interest for overnight
    let interest = cashflows[1].1.amount();
    assert!(interest > 0.0);
    assert!(interest < 1000.0, "Overnight interest should be small");
}

#[test]
fn test_cashflows_currency_consistency() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::builder()
        .id("EXPLICIT-EUR".into())
        .cash_amount(Money::new(1_000_000.0, Currency::EUR).expect("cash"))
        .collateral(collateral)
        .repo_rate(rust_decimal::Decimal::try_from(0.035).expect("rate"))
        .start_date(date(2025, 1, 15))
        .maturity(date(2025, 4, 15))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .calendar_id_opt(Some("target2".into()))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .haircut(0.02)
        .repo_type(finstack_quant_valuations_rates::repo::RepoType::Term)
        .triparty(false)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("explicit repo terms");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    // All cashflows should be in EUR
    assert_eq!(cashflows[0].1.currency(), Currency::EUR);
    assert_eq!(cashflows[1].1.currency(), Currency::EUR);
    assert_eq!(cashflows[2].1.currency(), Currency::EUR);
}

#[test]
fn test_large_notional_cashflows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(
        "CF_LARGE",
        Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"), // 100 million
        collateral,
        0.05,
        date(2025, 1, 15),
        date(2025, 4, 15),
        "USD-OIS",
    )
    .expect("Repo construction should succeed");

    let cashflows = repo.dated_cashflows(&context, date(2025, 1, 10)).unwrap();

    assert_eq!(cashflows[0].1.amount(), -100_000_000.0);
    assert_eq!(cashflows[2].1.amount(), 100_000_000.0);
    assert!(cashflows[1].1.amount() > 0.0);

    // Interest should be proportionally scaled
    let interest = repo.interest_amount().unwrap();
    assert!(interest.amount() > 1_000_000.0);
}
