//! Tests for repo cashflow schedule generation.

use super::fixtures::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
use finstack_quant_valuations_rates::repo::Repo;

#[test]
fn export_reconciles_funding_and_repayment_at_adjusted_settlement_dates() {
    let market = create_standard_market_context();
    let principal = Money::from((1_000_000_i64, Currency::USD));
    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "REPO-SETTLEMENT".into(),
        cash_amount: principal,
        collateral: treasury_collateral(),
        repo_rate: 0.045,
        start_date: date(2025, 1, 11),
        maturity: date(2025, 1, 18),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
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
    // USD row PVs and totals computed offline with the linear DF curve
    // (ACT/365F, DF 0.9875 at 0.25y), rebased at each valuation date.
    // None denotes an exchange outside the inclusive settlement view.
    // The complete export still reports its original cash, with no native PV.
    let cases = [
        (
            date(2025, 1, 11),
            [
                Some(-999_725.651_577_503_4),
                Some(998_628.257_887_517_1),
                Some(998.628_257_887_517_2),
            ],
            -98.765_432_098_801_17,
        ),
        (
            start,
            [
                None,
                Some(998_902.305_159_165_8),
                Some(998.902_305_159_165_7),
            ],
            999_901.207_464_325,
        ),
        (
            date(2025, 1, 18),
            [
                None,
                Some(999_588.081_834_408_9),
                Some(999.588_081_834_408_9),
            ],
            1_000_587.669_916_243_3,
        ),
        (maturity, [None, None, None], 0.0),
        (date(2025, 1, 22), [None, None, None], 0.0),
    ];
    for (as_of, expected_rows, expected_total) in cases {
        let export = instrument_cashflows(&repo, &market, &as_of.to_string(), "discounting")
            .expect("repo cashflow export must reconcile");
        let settlements = repo.get_settlements(&market, as_of, as_of, false).unwrap();
        assert_eq!(export.flows.len(), 3);
        for ((date, kind, cash), expected) in exchanges.into_iter().zip(expected_rows) {
            let row = export
                .flows
                .iter()
                .find(|row| row.date == date && row.kind == kind)
                .expect("contractual exchange");
            assert_eq!(row.amount, cash);
            assert_eq!(
                settlements
                    .iter()
                    .any(|(payment, amount)| *payment == date && amount.amount() == cash),
                expected.is_some()
            );
            if expected.is_none() || as_of == maturity {
                assert_eq!(row.native_pv, None);
                assert_eq!(row.pv, 0.0);
            } else if let Some(expected) = expected {
                assert!((row.pv - expected).abs() < 1e-7);
                assert!((row.native_pv.unwrap().amount() - expected).abs() < 1e-7);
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
    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "REPO-PERIOD-CASH".into(),
        cash_amount: Money::from((1_000_000_i64, Currency::USD)),
        collateral: treasury_collateral(),
        repo_rate: 0.045,
        start_date: date(2025, 1, 11),
        maturity: date(2025, 1, 18),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-FLAT".into(),
    })
    .unwrap();
    let funding = date(2025, 1, 13);
    let repayment = date(2025, 1, 21);
    // Zero discounting. Under Rec 15 cl. 4, the ordinary holder mark excludes
    // same-day funding cash, so cash settling on `funding` belongs to `(Jan 12, funding]`.
    for (start, end, expected_cash, expected_income, opening, closing) in [
        (
            date(2025, 1, 12),
            funding,
            -1_000_000.0,
            0.0,
            1_000.0,
            1_001_000.0,
        ),
        (
            funding,
            date(2025, 1, 14),
            0.0,
            0.0,
            1_001_000.0,
            1_001_000.0,
        ),
        (
            date(2025, 1, 20),
            repayment,
            1_001_000.0,
            1_000.0,
            1_001_000.0,
            0.0,
        ),
        (repayment, date(2025, 1, 22), 0.0, 0.0, 0.0, 0.0),
        (funding, repayment, 1_001_000.0, 1_000.0, 1_001_000.0, 0.0),
        (funding, funding, 0.0, 0.0, 1_001_000.0, 1_001_000.0),
        (repayment, repayment, 0.0, 0.0, 0.0, 0.0),
    ] {
        let cash = collect_period_cash(&repo, &market, start, end, Currency::USD).unwrap();
        assert_eq!(cash.total.amount(), expected_cash);
        assert_eq!(cash.income.amount(), expected_income);
        let opening_pv = repo.value(&market, start).unwrap();
        let closing_pv = repo.value(&market, end).unwrap();
        assert_eq!(opening_pv.amount(), opening);
        assert_eq!(closing_pv.amount(), closing);
    }
}

#[test]
fn test_cashflow_schedule_structure() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_STRUCTURE".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    // Initial principal, maturity interest, and maturity principal.
    assert_eq!(cashflows.len(), 3);
}

#[test]
fn test_full_schedule_marks_initial_exchange_as_notional() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_KIND".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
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

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_INITIAL".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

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

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_FINAL".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    // 90 ACT/360 days at 5% on USD 1m.
    assert_eq!(cashflows[1].0, date(2025, 4, 15));
    assert_eq!(cashflows[1].1, Money::from((12_500_i64, Currency::USD)));
    assert_eq!(cashflows[2].1, repo.cash_amount);
    assert_money_approx_eq(
        repo.total_repayment().unwrap(),
        Money::from((1_012_500_i64, Currency::USD)),
        0.01,
        "repo total repayment",
    );
}

#[test]
fn test_cashflow_dates_match_repo_dates() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    // Use business days (Wed/Mon) to avoid adjustment
    // Note: Repo::term sets target2 calendar + Following BDC
    let start = date(2025, 1, 15); // Wednesday - business day
    let maturity = date(2025, 8, 1); // Friday - business day

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_DATES".into(),
        cash_amount: Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.045,
        start_date: start,
        maturity,
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    // Get the expected adjusted dates
    let (adj_start, adj_maturity) = repo.adjusted_dates().unwrap();

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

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
fn test_cashflow_principal_and_interest() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_NPV".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    // 90 ACT/360 days at 5% on USD 1m.
    assert_eq!(cashflows.len(), 3);
    assert_eq!(cashflows[0].1.amount(), -1_000_000.0);
    assert_eq!(cashflows[1].1.amount(), 12_500.0);
    assert_eq!(cashflows[2].1.amount(), 1_000_000.0);
    assert_eq!(repo.interest_amount().unwrap().amount(), 12_500.0);
}

#[test]
fn test_value_matches_discounted_provider_flows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();
    let as_of = date(2025, 1, 10);

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_VALUE_PATH".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let pv = repo.value(&context, as_of).expect("repo value");
    // Offline USD PV from the linear ACT/365F curve, January 10 base,
    // funding January 15 and repayment April 15. Compare to the cent.
    let export = instrument_cashflows(&repo, &context, &as_of.to_string(), "discounting")
        .expect("discounted provider cashflows");
    assert_eq!(pv.currency(), Currency::USD);
    assert!((pv.amount() - (-6.857_769_853_319_041)).abs() < 0.01);
    assert!((export.total_pv - (-6.857_769_853_319_041)).abs() < 0.01);
}

#[test]
fn test_dated_flows_exclude_settled_start_leg_mid_life() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_MIDLIFE".into(),
        cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 2, 1), date(2025, 2, 1), true)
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

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
    id: "CF_ZERO".into(),
    cash_amount: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
    collateral,
    repo_rate: 0.0,
    start_date: // Zero rate
        date(2025, 1, 15),
    maturity: date(2025, 4, 15),
    haircut: 0.02,
    day_count: finstack_quant_core::dates::DayCount::Act360,
    business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
    calendar_id: "usny".into(),
    discount_curve_id: "USD-OIS".into(),
})
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    // Final cashflow should equal principal (no interest)
    assert_eq!(cashflows[1].1.amount(), 0.0);
    assert_eq!(cashflows[2].1.amount(), 1_000_000.0);
}

#[test]
fn test_overnight_repo_cashflows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::overnight(finstack_quant_valuations_rates::repo::OvernightRepoParams {
        id: "CF_OVERNIGHT".into(),
        cash_amount: Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .unwrap();

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 14), date(2025, 1, 14), true)
        .unwrap();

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
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("explicit repo terms");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    // All cashflows should be in EUR
    assert_eq!(cashflows[0].1.currency(), Currency::EUR);
    assert_eq!(cashflows[1].1.currency(), Currency::EUR);
    assert_eq!(cashflows[2].1.currency(), Currency::EUR);
}

#[test]
fn test_large_notional_cashflows() {
    let context = create_standard_market_context();
    let collateral = treasury_collateral();

    let repo = Repo::term(finstack_quant_valuations_rates::repo::TermRepoParams {
        id: "CF_LARGE".into(),
        cash_amount: Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"),
        // 100 million
        collateral,
        repo_rate: 0.05,
        start_date: date(2025, 1, 15),
        maturity: date(2025, 4, 15),
        haircut: 0.02,
        day_count: finstack_quant_core::dates::DayCount::Act360,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "usny".into(),
        discount_curve_id: "USD-OIS".into(),
    })
    .expect("Repo construction should succeed");

    let cashflows = repo
        .get_settlements(&context, date(2025, 1, 10), date(2025, 1, 10), true)
        .unwrap();

    assert_eq!(cashflows[0].1.amount(), -100_000_000.0);
    assert_eq!(cashflows[2].1.amount(), 100_000_000.0);
    assert!(cashflows[1].1.amount() > 0.0);

    // Interest should be proportionally scaled
    let interest = repo.interest_amount().unwrap();
    assert!(interest.amount() > 1_000_000.0);
}
