//! Deal-level diagnostics and equity analytics: the per-period record
//! carries the executor's own coverage ratios, the equity IRR reproduces the
//! XIRR of the equity flows (including reserve interest paid straight to the
//! residual class), and the diagnostics round-trip through JSON.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CreditRating;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, CoverageTestSpec, DealType, PeriodDiagnostics, PoolAsset,
    ReserveInterestDestination, SimulationDiagnostics, StructuredCredit, Tranche, TrancheStructure,
    WaterfallDistribution, pool_report,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2032, 1, 1)
}

fn market() -> MarketContext {
    let curve = DiscountCurve::flat("USD-OIS", close(), 0.05, DayCount::Act365F).expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Quarterly CLO: ten 10M 8% bullet loans, A 60M at 5% with an OC test at
/// 1.20, B 15M at 7%, E 25M; `cdr` annual defaults with 40% recovery after
/// one year, no prepayments.
fn clo(cdr: f64) -> StructuredCredit {
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    for i in 0..10 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            format!("L{i}"),
            usd(10_000_000.0),
            0.08,
            maturity(),
            DayCount::Act360,
        ));
    }
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "A",
            0.0,
            60.0,
            TrancheSeniority::Senior,
            usd(60_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            maturity(),
        )
        .expect("A"),
        Tranche::new(
            "B",
            60.0,
            75.0,
            TrancheSeniority::Mezzanine,
            usd(15_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(7, 2),
            },
            maturity(),
        )
        .expect("B"),
        Tranche::new(
            "E",
            75.0,
            100.0,
            TrancheSeniority::Equity,
            usd(25_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity(),
        )
        .expect("E"),
    ])
    .expect("structure");
    let mut deal = StructuredCredit {
        coverage_triggers: vec![CoverageTestSpec::oc("A", 1.20)],
        ..StructuredCredit::new_standard(
            finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
            finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
                id: "CLO-DIAG".into(),
                pool,
                tranches,
                closing_date: close(),
                maturity: maturity(),
                discount_curve_id: "USD-OIS".into(),
                calendar_id: None,
            },
        )
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse")
    };
    deal.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr).expect("valid model");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.4, 12).expect("valid model");
    deal
}

/// The period record is written after every payment date, carries the OC
/// ratio the executor tested (100M / 60M = 1.667 against 1.20 on a fresh
/// bullet pool) and follows the pool as it defaults.
#[test]
fn period_diagnostics_carry_the_executor_coverage_ratios_and_pool_path() {
    let clean = (clo(0.0)).run_simulation(&market(), close()).expect("run");
    let periods = &clean.diagnostics.periods;
    assert_eq!(periods.len(), 32);
    assert_eq!(clean.tranches["A"].interest_flows.len(), 32);

    let first = &periods[0];
    assert_eq!(first.payment_date, d(2024, 4, 1));
    assert_eq!(clean.tranches["A"].interest_flows[0].0, d(2024, 4, 1));
    assert!((first.pool_factor - 1.0).abs() < 1e-12);
    assert_eq!(first.coverage_tests.len(), 1);
    let oc = &first.coverage_tests[0];
    let ratio = oc.ratio.expect("notes outstanding");
    assert!(
        (ratio - 1.666_666_666_666_667).abs() < 1e-9,
        "OC ratio {ratio}"
    );
    assert_eq!(oc.trigger_level, 1.20);
    assert!((oc.cushion.expect("notes outstanding") - 0.466_666_666_666_667).abs() < 1e-9);
    assert!(oc.passing);
    assert!((first.wac.expect("fixed-rate balance") - 0.08).abs() < 1e-12);
    assert_eq!(first.defaults.amount(), 0.0);
    assert!((first.interest_collections.amount() - 2_022_222.222_222_222).abs() < 1e-6);

    let stressed = (clo(0.10)).run_simulation(&market(), close()).expect("run");
    let periods = &stressed.diagnostics.periods;
    assert!((periods[0].defaults.amount() - 2_599_625.357_470_324).abs() < 1e-6);
    assert!(
        periods
            .windows(2)
            .all(|pair| pair[1].pool_factor <= pair[0].pool_factor + 1e-12)
    );
    // A year after the first defaults the trust collects 40% of the loss.
    assert_eq!(periods[0].recoveries.amount(), 0.0);
    assert!((periods[4].recoveries.amount() - 1_039_850.142_988_13).abs() < 1e-6);

    // Independent quarterly roll-forward at 10% CDR with 12-month
    // recoveries. The final four periods breach OC and the last retires A.
    assert_eq!(periods.len(), 32);
    assert!(periods[..28].iter().all(|p| p.coverage_tests[0].passing));
    for (period, (date, ratio, principal)) in periods[28..].iter().zip([
        (d(2031, 4, 1), 1.192_734_687_447_375, 802_410.374_659_478),
        (d(2031, 7, 1), 1.184_770_381_392_119, 956_777.024_279_531),
        (d(2031, 10, 1), 1.181_923_600_074_822, 935_171.304_980_886),
        (d(2032, 1, 2), 1.179_114_916_584_113, 38_563_281.296_080_105),
    ]) {
        assert_eq!(period.payment_date, date);
        let test = &period.coverage_tests[0];
        assert!(!test.passing);
        assert!((test.ratio.expect("OC ratio") - ratio).abs() < 1e-12);
        let (_, paid) = stressed.tranches["A"]
            .principal_flows
            .iter()
            .find(|(payment_date, _)| *payment_date == date)
            .expect("senior paydown");
        assert!((paid.amount() - principal).abs() < 1e-6);
    }
}

/// No defaults and no prepayments leave the bullet pool's weights unchanged, so
/// the selected rating table applies to both reporting and simulation.
#[test]
fn period_warf_is_the_pool_report_warf() {
    let mut deal = clo(0.0);
    deal.pool.rating_factor_table = Some(crate::structured_credit::rating_factors());
    for (asset, rating) in deal.pool.assets.iter_mut().zip([
        CreditRating::BB,
        CreditRating::B,
        CreditRating::BB,
        CreditRating::B,
        CreditRating::BB,
        CreditRating::B,
        CreditRating::BB,
        CreditRating::B,
        CreditRating::BB,
        CreditRating::B,
    ]) {
        asset.rating = Some(rating);
    }
    let report = pool_report(&deal.pool, close()).expect("report");
    let run = deal.run_simulation(&market(), close()).expect("simulation");
    let first = run.diagnostics.periods.first().expect("a period");
    // Equal par in BB and B at 1,350 and 2,720.
    assert_eq!(report.warf, Some(2_035.0));
    assert_eq!(first.warf, Some(2_035.0));

    deal.pool.assets[2].rating = None;
    let incomplete = deal.run_simulation(&market(), close()).expect("simulation");
    assert_eq!(incomplete.diagnostics.periods[0].warf, None);
    assert_eq!(pool_report(&deal.pool, close()).unwrap().warf, None);
}

#[test]
fn equity_return_includes_the_reserve_and_late_recoveries() {
    let mut deal = clo(0.02);
    deal.pool.reserve_account = usd(5_000_000.0);
    deal.pool.reserve_account_rate = 0.05;
    deal.pool.reserve_interest_destination = ReserveInterestDestination::Tranche {
        tranche_id: "E".into(),
    };

    let run = deal.run_simulation(&market(), close()).expect("run");
    let equity = &run.tranches["E"];
    assert!(
        run.diagnostics
            .reserve_interest_paid
            .iter()
            .any(|(_, amount)| amount.amount() > 0.0),
        "the reserve earns interest"
    );

    let metrics = deal
        .equity_metrics("E", &market(), close(), 100.0)
        .expect("equity metrics");
    // Offline 42-digit Decimal quarterly projection. The 2% annual
    // defaults are mid-period, with 40% recovered a year after each
    // payment. Coupon accruals use contractual dates, reserve interest
    // uses adjusted dates. Solve the ACT/365F IRR by bisection through
    // 2033-01-03. Tolerances allow root-solver and allocation roundoff.
    assert_eq!(metrics.tranche_id, "E");
    assert_eq!(metrics.invested, 25_000_000.0);
    assert!((equity.total_interest.amount() - 30_022_888.956_627).abs() < 0.01);
    assert!((equity.total_principal.amount() - 21_045_781.354_907).abs() < 0.01);
    assert!((metrics.irr.expect("irr") - 0.150_053_428_418_801).abs() < 1e-12);
    assert!((metrics.moic.expect("invested") - 2.042_746_812_461_376).abs() < 1e-12);
    assert!((metrics.nav_pct.expect("nav_pct") - 155.497_648_450_350).abs() < 1e-9);
    assert_eq!(metrics.cash_on_cash.len(), 69);
    assert_eq!(metrics.cash_on_cash[0].0, d(2024, 4, 1));
    assert!(
        (metrics.cash_on_cash[0].1.expect("reserve interest") - 0.002_527_777_777_778).abs()
            < 1e-12
    );
    assert_eq!(metrics.cash_on_cash[68].0, d(2033, 1, 3));
    assert!((metrics.cash_on_cash[68].1.expect("recovery") - 0.006_892_477_723_612).abs() < 1e-12);

    let at_discount = deal
        .equity_metrics("E", &market(), close(), 80.0)
        .expect("equity metrics");
    assert_eq!(at_discount.invested, 20_000_000.0);
    assert!((at_discount.irr.expect("irr") - 0.210_610_452_465_991).abs() < 1e-12);
    assert!((at_discount.moic.expect("invested") - 2.553_433_515_576_72).abs() < 1e-9);
}

/// An equity class that receives nothing has no IRR and a true zero MOIC and NAV.
#[test]
fn equity_metrics_of_a_class_that_receives_nothing_have_no_irr() {
    let mut deal = clo(0.0);
    for tranche in &mut deal.tranches.tranches {
        if tranche.seniority != TrancheSeniority::Equity {
            tranche.coupon = RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(9, 1),
            };
        }
    }
    let metrics = deal
        .equity_metrics("E", &market(), close(), 100.0)
        .expect("equity metrics");
    assert_eq!(metrics.invested, 25_000_000.0);
    assert_eq!(metrics.irr, None);
    // Invested and paid nothing: a real multiple of zero, not a missing one.
    assert_eq!(metrics.moic, Some(0.0));
    assert_eq!(metrics.nav_pct, Some(0.0));
    assert!(metrics.cash_on_cash.is_empty());
}

/// Nothing invested leaves no IRR, MOIC or shares, and the NAV does not depend on the price.
#[test]
fn equity_metrics_at_a_zero_price_have_no_irr_and_keep_the_nav() {
    let deal = clo(0.02);
    let at_par = deal
        .equity_metrics("E", &market(), close(), 100.0)
        .expect("par");
    let free = deal
        .equity_metrics("E", &market(), close(), 0.0)
        .expect("free");
    assert_eq!(free.invested, 0.0);
    assert_eq!(free.irr, None);
    assert_eq!(free.moic, None);
    assert_eq!(free.nav_pct, at_par.nav_pct);
    assert_eq!(free.cash_on_cash.len(), at_par.cash_on_cash.len());
    assert!(free.cash_on_cash.iter().all(|(_, share)| share.is_none()));
}

/// A deal without an equity class and an invalid price are errors, not zeros.
#[test]
fn equity_metrics_reject_no_equity_class_and_a_negative_price() {
    let no_equity = StructuredCredit::example().expect("example");
    let first_id = no_equity.tranches.tranches[0].id.clone();
    let error = no_equity
        .equity_metrics(&first_id, &market(), close(), 100.0)
        .expect_err("non-equity tranche");
    assert!(error.to_string().contains("equity"), "{error}");
    assert!(
        clo(0.02)
            .equity_metrics("E", &market(), close(), -1.0)
            .is_err()
    );
}

/// Diagnostics with populated periods survive a JSON round-trip.
#[test]
fn diagnostics_round_trip_through_json() {
    let run = (clo(0.05)).run_simulation(&market(), close()).expect("run");
    assert!(!run.diagnostics.periods.is_empty());

    let json = serde_json::to_string(&run.diagnostics).expect("serialize");
    let parsed: SimulationDiagnostics = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(parsed, run.diagnostics);
}

#[test]
fn full_simulation_run_serialization_preserves_flows_and_accounting() {
    let run = clo(0.05).run_simulation(&market(), close()).expect("run");
    let json = serde_json::to_string(&run).expect("serialize complete run");
    let restored: finstack_quant_valuations_structured_credit::structured_credit::SimulationRun =
        serde_json::from_str(&json).expect("deserialize complete run");
    assert_eq!(restored.tranches.len(), run.tranches.len());
    assert_eq!(restored.diagnostics, run.diagnostics);
    for (id, flows) in &run.tranches {
        assert_eq!(restored.tranches[id].cashflows, flows.cashflows);
    }
}

fn table_period(payment_date: Date, balance: f64) -> PeriodDiagnostics {
    PeriodDiagnostics {
        payment_date,
        pool_balance: usd(balance),
        pool_factor: 0.8,
        wac: Some(0.06),
        weighted_avg_spread_bp: None,
        warf: Some(250.0),
        interest_collections: usd(2.0),
        principal_collections: usd(3.0),
        defaults: usd(4.0),
        recoveries: usd(5.0),
        reinvested_par: usd(6.0),
        fees_paid: usd(7.0),
        reserve_balance: usd(8.0),
        spread_account: usd(9.0),
        funding_account: usd(10.0),
        delinquent_balance: usd(11.0),
        servicer_advances_outstanding: usd(12.0),
        unpaid_advance_residual: None,
        npl_gross_proceeds: None,
        npl_carry_costs: None,
        npl_net_shortfall: None,
        excess_spread: 0.02,
        coverage_tests: Vec::new(),
        waterfall: WaterfallDistribution {
            payment_date,
            total_available: usd(0.0),
            tier_allocations: Vec::new(),
            payment_records: Vec::new(),
            coverage_tests: Vec::new(),
            diverted_cash: usd(0.0),
            remaining_cash: usd(0.0),
            remaining_interest: usd(0.0),
            remaining_principal: usd(0.0),
            principal_used_for_interest: usd(0.0),
            had_diversions: false,
            diverted_amounts: Vec::new(),
            recovery_proceeds: usd(0.0),
        },
        non_waterfall_payments: Vec::new(),
        credit_enhancement: Vec::new(),
    }
}

fn table_diagnostics(periods: Vec<PeriodDiagnostics>) -> SimulationDiagnostics {
    SimulationDiagnostics {
        periods,
        reserve_balance_path: Vec::new(),
        reserve_interest_paid: Vec::new(),
        draws_from_reserve: usd(0.0),
        draws_from_principal: usd(0.0),
        unfunded_draws: usd(0.0),
        reserve_replenished: usd(0.0),
        early_amortization_date: None,
        early_amortization_reason: None,
        tranche_draws: Vec::new(),
        first_breaches: Vec::new(),
    }
}

#[test]
fn diagnostics_table_preserves_period_order_and_first_matching_interest() {
    use finstack_quant_core::table::TableColumnData;
    let early = d(2024, 1, 15);
    let late = d(2024, 2, 15);
    let missing = d(2024, 3, 15);
    let mut diagnostics = table_diagnostics(vec![
        table_period(late, 101.0),
        table_period(early, 102.0),
        table_period(late, 103.0),
        table_period(missing, 104.0),
    ]);
    // Interest records are unsorted, duplicate dates use their first value,
    // and a non-USD tag is not silently converted to the period currency.
    diagnostics.reserve_interest_paid = vec![
        (late, Money::new(21.0, Currency::EUR).expect("money")),
        (early, usd(22.0)),
        (late, usd(999.0)),
        (d(2030, 1, 1), usd(888.0)),
    ];
    let table = diagnostics.to_table().expect("table");
    assert_eq!(table.get_row_count(), 4);
    assert_eq!(table.get_columns().len(), 19);
    assert_eq!(
        table.column("date").expect("date").data,
        TableColumnData::String(vec![
            late.to_string(),
            early.to_string(),
            late.to_string(),
            missing.to_string(),
        ])
    );
    assert_eq!(
        table.column("pool_balance").expect("balance").data,
        TableColumnData::Float64(vec![101.0, 102.0, 103.0, 104.0])
    );
    assert_eq!(
        table.column("reserve_interest").expect("interest").data,
        TableColumnData::Float64(vec![21.0, 22.0, 21.0, 0.0])
    );
    for (name, expected) in [
        ("pool_factor", 0.8),
        ("interest_collections", 2.0),
        ("principal_collections", 3.0),
        ("defaults", 4.0),
        ("recoveries", 5.0),
        ("reinvested_par", 6.0),
        ("fees_paid", 7.0),
        ("reserve_balance", 8.0),
        ("spread_account", 9.0),
        ("funding_account", 10.0),
        ("delinquent_balance", 11.0),
        ("servicer_advances_outstanding", 12.0),
        ("excess_spread", 0.02),
    ] {
        assert_eq!(
            table.column(name).expect("column").data,
            TableColumnData::Float64(vec![expected; 4])
        );
    }
    // Averages are nullable: the period's floating population is empty.
    for (name, expected) in [
        ("wac", Some(0.06)),
        ("weighted_avg_spread_bp", None),
        ("warf", Some(250.0)),
    ] {
        assert_eq!(
            table.column(name).expect("column").data,
            TableColumnData::NullableFloat64(vec![expected; 4])
        );
    }
}

#[test]
fn empty_diagnostics_table_retains_column_order_and_dtypes() {
    use finstack_quant_core::table::TableColumnData;
    let mut diagnostics = table_diagnostics(Vec::new());
    diagnostics
        .reserve_interest_paid
        .push((d(2024, 1, 1), usd(99.0)));
    let table = diagnostics.to_table().expect("empty table");
    assert_eq!(table.get_row_count(), 0);
    assert_eq!(
        table
            .get_columns()
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        vec![
            "date",
            "pool_balance",
            "pool_factor",
            "wac",
            "weighted_avg_spread_bp",
            "warf",
            "interest_collections",
            "principal_collections",
            "defaults",
            "recoveries",
            "reinvested_par",
            "fees_paid",
            "reserve_balance",
            "reserve_interest",
            "spread_account",
            "funding_account",
            "delinquent_balance",
            "servicer_advances_outstanding",
            "excess_spread",
        ]
    );
    assert_eq!(
        table.get_columns()[0].data,
        TableColumnData::String(Vec::new())
    );
    for column in &table.get_columns()[1..] {
        let expected = if ["wac", "weighted_avg_spread_bp", "warf"].contains(&column.name.as_str())
        {
            TableColumnData::NullableFloat64(Vec::new())
        } else {
            TableColumnData::Float64(Vec::new())
        };
        assert_eq!(column.data, expected, "{}", column.name);
    }
}
