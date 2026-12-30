use crate::test_support::HandSetResult;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Period, PeriodId, PeriodKind, build_periods};
use finstack_quant_core::money::Money;
use finstack_quant_statements::Error;
use finstack_quant_statements::capital_structure::{
    CapitalStructureCashflows, CashflowBreakdown, FxConversionRecord, PaymentClassSpec,
    WaterfallSpec,
};
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::{
    CapitalStructureSpec, DebtInstrumentSpec, FinancialModelSpec, FinancialStatementInstrument,
    NodeValueType,
};
use finstack_quant_statements_analytics::analysis::{
    CapitalStructureAdjustment, CapitalStructureSummary, CapitalStructureSummaryConfig,
    DebtInstrumentKind, DebtRateKind, capital_structure_summary,
};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use indexmap::IndexMap;
use std::collections::BTreeMap;
use time::macros::date;

const TOLERANCE: f64 = 1e-12;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite amount")
}

fn eur(amount: f64) -> Money {
    Money::new(amount, Currency::EUR).expect("finite amount")
}

fn q(quarter: u8) -> PeriodId {
    PeriodId::quarter(2025, quarter).expect("valid quarter")
}

fn periods(range: &str) -> Vec<Period> {
    build_periods(range, None)
        .expect("valid range")
        .into_periods()
}

fn bond(maturity: Date) -> FinancialStatementInstrument {
    let mut bond = Bond::example().expect("example bond");
    bond.maturity = maturity;
    FinancialStatementInstrument::Bond(bond)
}

fn term_loan(maturity: Date) -> FinancialStatementInstrument {
    let mut loan = TermLoan::example().expect("example loan");
    loan.maturity = maturity;
    FinancialStatementInstrument::TermLoan(loan)
}

fn revolver(maturity: Date) -> FinancialStatementInstrument {
    let mut revolver = RevolvingCredit::example().expect("example revolver");
    revolver.maturity = maturity;
    FinancialStatementInstrument::RevolvingCredit(revolver)
}

fn swap() -> FinancialStatementInstrument {
    FinancialStatementInstrument::InterestRateSwap(
        InterestRateSwap::example().expect("example swap"),
    )
}

fn class(id: &str, rank: u32, instrument_ids: &[&str]) -> PaymentClassSpec {
    PaymentClassSpec {
        id: id.to_string(),
        rank,
        instrument_ids: instrument_ids.iter().map(|id| id.to_string()).collect(),
    }
}

fn model_of(
    range: &str,
    debts: Vec<(&str, FinancialStatementInstrument)>,
    classes: Vec<PaymentClassSpec>,
) -> FinancialModelSpec {
    let mut model = FinancialModelSpec::new(
        "borrower",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            periods(range),
        )
        .expect("valid period plan"),
    );
    model.capital_structure = Some(CapitalStructureSpec {
        debt_instruments: debts
            .into_iter()
            .map(|(id, spec)| DebtInstrumentSpec {
                id: id.to_string(),
                spec,
            })
            .collect(),
        meta: IndexMap::new(),
        reporting_currency: None,
        fx_policy: None,
        waterfall: Some(WaterfallSpec {
            payment_classes: classes,
            ..WaterfallSpec::default()
        }),
        covenants: None,
        pricing_grids: Vec::new(),
        default_rate: None,
        refinancings: Vec::new(),
    });
    model
}

fn row(balance: f64, cash_interest: f64, pik_interest: f64) -> CashflowBreakdown {
    CashflowBreakdown {
        interest_expense_cash: usd(cash_interest),
        interest_expense_pik: usd(pik_interest),
        debt_balance: usd(balance),
        ..CashflowBreakdown::with_currency(Currency::USD)
    }
}

fn rows(
    quarters: &[PeriodId],
    balance: f64,
    cash_interest: f64,
    pik_interest: f64,
) -> IndexMap<PeriodId, CashflowBreakdown> {
    quarters
        .iter()
        .map(|id| (*id, row(balance, cash_interest, pik_interest)))
        .collect()
}

/// Quarterly model declared junior-first with a swap between the pair:
///
/// | Instrument | Class | Balance | Quarterly interest      | LTM interest |
/// | SUB        | 2L    | 420     | 8 cash + 2 PIK          | 40           |
/// | TLA        | 1L    | 400     | 5 cash                  | 20           |
/// | SWAP       | 1L    | 7       | 99 cash (hedge, ignored)| -            |
/// | RCF        | 1L    | 100     | 1 cash                  | 4            |
///
/// EBITDA 100, 110, 120, 130 sums to an LTM of 460; cash is 150 at Q4.
fn fixture() -> (StatementResult, FinancialModelSpec) {
    let model = model_of(
        "2025Q1..2025Q4",
        vec![
            ("SUB", bond(date!(2031 - 03 - 15))),
            ("TLA", term_loan(date!(2029 - 06 - 30))),
            ("SWAP", swap()),
            ("RCF", revolver(date!(2029 - 01 - 15))),
        ],
        vec![
            class("2L", 1, &["SUB"]),
            class("1L", 0, &["TLA", "RCF", "SWAP"]),
        ],
    );
    let quarters = [q(1), q(2), q(3), q(4)];
    let mut cashflows = CapitalStructureCashflows::new();
    for (id, instrument_rows) in [
        ("SUB", rows(&quarters, 420.0, 8.0, 2.0)),
        ("TLA", rows(&quarters, 400.0, 5.0, 0.0)),
        ("SWAP", rows(&quarters, 7.0, 99.0, 0.0)),
        ("RCF", rows(&quarters, 100.0, 1.0, 0.0)),
    ] {
        cashflows
            .by_instrument
            .insert(id.to_string(), instrument_rows);
    }
    let mut results = StatementResult::new();
    results.cs_cashflows = Some(cashflows);
    results
        .set_series(
            "ebitda",
            quarters
                .iter()
                .copied()
                .zip([100.0, 110.0, 120.0, 130.0])
                .collect(),
        )
        .expect("finite fixture values");
    results
        .set_series("cash", quarters.iter().map(|id| (*id, 150.0)).collect())
        .expect("finite fixture values");
    (results, model)
}

fn config(period: PeriodId, cash_node: Option<&str>) -> CapitalStructureSummaryConfig {
    CapitalStructureSummaryConfig {
        period,
        ebitda_node: "ebitda".to_string(),
        cash_node: cash_node.map(str::to_string),
        capex_node: None,
        reporting_currency: None,
        other_claims: Vec::new(),
    }
}

fn error_of(
    results: &StatementResult,
    model: &FinancialModelSpec,
    config: &CapitalStructureSummaryConfig,
) -> String {
    let error = capital_structure_summary(results, model, config).expect_err("summary must fail");
    assert!(
        matches!(error, Error::InvalidInput(_)),
        "validation error expected: {error:?}"
    );
    error.to_string()
}

fn assert_close(actual: Option<f64>, expected: f64) {
    let actual = actual.expect("value present");
    assert!(
        (actual - expected).abs() < TOLERANCE,
        "{actual} != {expected}"
    );
}

#[test]
fn orders_by_rank_then_declaration_and_excludes_the_swap() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), Some("cash"))).expect("summary");
    let ids: Vec<_> = summary.tranches.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["TLA", "RCF", "SUB"]);
    assert_eq!(summary.tranches[0].kind, DebtInstrumentKind::TermLoan);
    assert_eq!(
        summary.tranches[1].kind,
        DebtInstrumentKind::RevolvingCredit
    );
    assert_eq!(summary.tranches[2].kind, DebtInstrumentKind::Bond);
    assert_eq!(summary.tranches[0].payment_class.as_deref(), Some("1L"));
    assert_eq!(summary.tranches[2].rank, 1);
    // 400 + 100 + 420, without the swap's 7.
    assert_eq!(summary.total_debt, usd(920.0));
    assert_eq!(summary.currency, Currency::USD);
    assert_eq!(summary.as_of, q(4));
}

#[test]
fn ltm_sums_four_quarters_not_the_last_one() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), Some("cash"))).expect("summary");
    // 100 + 110 + 120 + 130 = 460; Q4 alone would be 130.
    assert_eq!(summary.ltm_ebitda, Some(usd(460.0)));
    assert_eq!(summary.ltm_periods_required, 4);
    assert_eq!(summary.ltm_periods_found, 4);
    // 920 / 460.
    assert_close(summary.total_leverage, 2.0);
    // (920 - 150) / 460.
    assert_eq!(summary.cash, Some(usd(150.0)));
    assert_eq!(summary.net_debt, Some(usd(770.0)));
    assert_close(summary.net_leverage, 1.673913043478261);
    // 460 / (40 + 20 + 4); the swap's 396 stays out.
    assert_close(summary.total_coverage, 7.1875);
    // Cash-only interest: SUB 32 + TLA 20 + RCF 4 = 56.
    assert_close(summary.total_cash_coverage, 8.214285714285714);
    // WACD = 64 / 920.
    assert_close(summary.weighted_average_cost_of_debt, 0.06956521739130435);
}

/// Business-day model over 2024-2025 with one term loan (balance 261,
/// interest 0.1 a day) and EBITDA of 1 a day.
fn business_day_fixture() -> (StatementResult, FinancialModelSpec, Vec<PeriodId>) {
    let mut model = model_of(
        "2025Q1..2025Q1",
        vec![("TLA", term_loan(date!(2029 - 06 - 30)))],
        vec![class("1L", 0, &["TLA"])],
    );
    let mut reporting_days = Vec::new();
    let mut day = date!(2024 - 01 - 01);
    while day <= date!(2025 - 12 - 31) {
        if day.weekday().number_days_from_monday() < 5 {
            let id = PeriodId::from_date(day, PeriodKind::Daily, None).expect("day");
            reporting_days.push(
                Period::new(
                    id,
                    finstack_quant_core::dates::PeriodCalendar::Gregorian,
                    true,
                )
                .expect("canonical period"),
            );
        }
        day = day.next_day().expect("next day");
    }
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), reporting_days)
            .expect("business days");
    let days: Vec<PeriodId> = model.periods.iter().map(|p| p.get_id()).collect();
    let mut cashflows = CapitalStructureCashflows::new();
    cashflows
        .by_instrument
        .insert("TLA".to_string(), rows(&days, 261.0, 0.1, 0.0));
    let mut results = StatementResult::new();
    results.cs_cashflows = Some(cashflows);
    results
        .set_series("ebitda", days.iter().map(|id| (*id, 1.0)).collect())
        .expect("finite fixture values");
    (results, model, days)
}

#[test]
fn daily_ltm_needs_every_calendar_day_of_the_year() {
    let (results, model, days) = business_day_fixture();
    let at = *days.last().expect("last day");
    let summary = capital_structure_summary(&results, &model, &config(at, None)).expect("summary");
    assert_eq!(summary.ltm_periods_required, 365);
    assert_eq!(summary.ltm_periods_found, 261);
    assert_eq!(summary.ltm_ebitda, None);
    assert_eq!(summary.total_leverage, None);
    assert_eq!(summary.tranches[0].ltm_interest, None);
}

#[test]
fn missing_second_day_prevents_trailing_leverage() {
    let (mut results, mut model, _) = business_day_fixture();
    let full = finstack_quant_core::dates::build_periods("2025D001..D365", None).unwrap();
    let ids: Vec<_> = full.iter().map(|row| row.get_id()).collect();
    let target = *ids.last().unwrap();
    results
        .cs_cashflows
        .as_mut()
        .unwrap()
        .by_instrument
        .insert("TLA".into(), rows(&ids, 261.0, 0.1, 0.0));
    results
        .set_series(
            "ebitda",
            ids.iter().map(|id| (*id, f64::from(id.index()))).collect(),
        )
        .expect("finite fixture values");
    model.periods = full;
    let complete = capital_structure_summary(&results, &model, &config(target, None)).unwrap();
    // Sum of daily observations 1 through 365.
    let earnings = 66795.0;
    assert_eq!(complete.ltm_ebitda, Some(usd(earnings)));
    assert_close(complete.total_leverage, 0.003907478104648552);
    let mut rows = model.periods.to_vec();
    rows.remove(1);
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows).unwrap();
    let sparse = capital_structure_summary(&results, &model, &config(target, None)).unwrap();
    assert_eq!(sparse.ltm_periods_found, 364);
    assert_eq!(sparse.ltm_ebitda, None);
    assert_eq!(sparse.total_leverage, None);
}

#[test]
fn daily_ltm_inside_the_first_year_is_short() {
    let (results, model, _) = business_day_fixture();
    let at = PeriodId::from_date(date!(2024 - 12 - 30), PeriodKind::Daily, None).expect("day");
    let summary = capital_structure_summary(&results, &model, &config(at, None)).expect("summary");
    assert_eq!(summary.ltm_ebitda, None);
    assert_eq!(summary.total_leverage, None);
    assert_eq!(summary.tranches[0].ltm_interest, None);
    assert!(summary.ltm_periods_found < summary.ltm_periods_required);
}

#[test]
fn figures_through_a_class_are_shared_by_its_pari_passu_tranches() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    let [tla, rcf, sub] = summary.tranches.as_slice() else {
        panic!("three tranches");
    };
    for senior in [tla, rcf] {
        // Through 1L: debt 400 + 100 = 500, interest 20 + 4 = 24.
        assert_eq!(senior.cumulative_debt, usd(500.0));
        assert_close(senior.leverage, 1.0869565217391304);
        assert_close(senior.interest_coverage, 19.166666666666668);
        assert_close(senior.cash_interest_coverage, 19.166666666666668);
    }
    // Through 2L: debt 920, total interest 64, cash interest 56.
    assert_eq!(sub.cumulative_debt, usd(920.0));
    assert_close(sub.leverage, 2.0);
    assert_close(sub.interest_coverage, 7.1875);
    assert_close(sub.cash_interest_coverage, 8.214285714285714);
    assert_eq!(tla.ltm_interest, Some(usd(20.0)));
    assert_eq!(rcf.ltm_interest, Some(usd(4.0)));
    assert_eq!(sub.ltm_interest, Some(usd(40.0)));
    assert_eq!(sub.ltm_cash_interest, Some(usd(32.0)));
    assert_eq!(sub.ltm_pik_interest, Some(usd(8.0)));
    assert_close(tla.share_of_debt, 0.43478260869565216);
    assert_close(rcf.share_of_debt, 0.10869565217391304);
    assert_close(sub.share_of_debt, 0.45652173913043476);
    assert_eq!(tla.maturity, Some(date!(2029 - 06 - 30)));
    // No cash node: no net figures.
    assert_eq!(summary.cash, None);
    assert_eq!(summary.net_debt, None);
    assert_eq!(summary.net_leverage, None);
    assert_eq!(summary.total_liquidity, None);
}

#[test]
fn maturity_wall_groups_by_final_maturity_year() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    // TLA 400 and RCF 100 both fall due in 2029; SUB 420 in 2031.
    let wall = &summary.maturity_wall;
    assert_eq!(wall.len(), 2);
    assert_eq!((wall[0].year, wall[0].amount), (2029, usd(500.0)));
    assert_close(wall[0].share_of_debt, 0.5434782608695652);
    assert_eq!((wall[1].year, wall[1].amount), (2031, usd(420.0)));
    assert_close(wall[1].share_of_debt, 0.45652173913043476);
    // Without future periods in the model, scheduled_maturity_wall matches maturity_wall.
    assert_eq!(summary.scheduled_maturity_wall, summary.maturity_wall);
}

#[test]
fn zero_balance_tranche_stays_listed_but_makes_no_wall_bucket() {
    let (mut results, model) = fixture();
    let cashflows = results.cs_cashflows.as_mut().expect("cashflows");
    cashflows.by_instrument.insert(
        "SUB".to_string(),
        rows(&[q(1), q(2), q(3), q(4)], 0.0, 8.0, 2.0),
    );
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_eq!(summary.tranches.len(), 3);
    assert_eq!(summary.tranches[2].balance, usd(0.0));
    assert_eq!(summary.tranches[2].effective_rate, None);
    assert_eq!(summary.maturity_wall.len(), 1);
    assert_eq!(summary.maturity_wall[0].year, 2029);
}

#[test]
fn a_window_short_of_a_year_gives_null_ratios_and_says_so() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(3), Some("cash"))).expect("summary");
    assert_eq!(summary.ltm_periods_required, 4);
    assert_eq!(summary.ltm_periods_found, 3);
    assert_eq!(summary.ltm_ebitda, None);
    assert_eq!(summary.total_leverage, None);
    assert_eq!(summary.net_leverage, None);
    assert_eq!(summary.total_coverage, None);
    assert_eq!(summary.total_cash_coverage, None);
    assert_eq!(summary.weighted_average_cost_of_debt, None);
    for tranche in &summary.tranches {
        assert_eq!(tranche.leverage, None);
        assert_eq!(tranche.interest_coverage, None);
        assert_eq!(tranche.ltm_interest, None);
    }
    assert_eq!(summary.total_debt, usd(920.0));
    assert_eq!(summary.net_debt, Some(usd(770.0)));
}

#[test]
fn a_missing_ebitda_value_in_the_window_gives_null_ratios() {
    let (mut results, model) = fixture();
    results
        .cells
        .get_mut("ebitda")
        .expect("ebitda")
        .shift_remove(&q(2));
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_eq!(summary.ltm_periods_found, 3);
    assert_eq!(summary.ltm_ebitda, None);
    assert_eq!(summary.total_leverage, None);
    assert_eq!(summary.tranches[0].leverage, None);
    assert_eq!(summary.tranches[0].ltm_interest, Some(usd(20.0)));
    assert_eq!(summary.tranches[0].interest_coverage, None);
}

#[test]
fn a_calendar_gap_in_the_model_is_a_short_window() {
    let (results, mut model) = fixture();
    let mut rows = model.periods.to_vec();
    rows.retain(|period| period.get_id() != q(4));
    rows.extend(periods("2026Q1..2026Q1"));
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows).unwrap();
    let period = PeriodId::quarter(2026, 1).expect("valid quarter");
    let mut results = results;
    for instrument_rows in results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .values_mut()
    {
        let copy = instrument_rows[&q(3)].clone();
        instrument_rows.insert(period, copy);
    }
    results.cells.get_mut("ebitda").expect("ebitda").insert(
        period,
        finstack_quant_statements::evaluator::ResultCell::scalar(140.0).expect("finite"),
    );
    let summary =
        capital_structure_summary(&results, &model, &config(period, None)).expect("summary");
    assert_eq!(summary.ltm_periods_found, 3);
    assert_eq!(summary.total_leverage, None);
}

#[test]
fn an_annual_period_is_its_own_window() {
    let model = model_of(
        "2025..2025",
        vec![("TL", term_loan(date!(2030 - 01 - 01)))],
        vec![],
    );
    let year = PeriodId::annual(2025).expect("valid annual period");
    let mut results = StatementResult::new();
    let mut cashflows = CapitalStructureCashflows::new();
    cashflows
        .by_instrument
        .insert("TL".to_string(), rows(&[year], 300.0, 10.0, 0.0));
    results.cs_cashflows = Some(cashflows);
    results
        .set_series(
            "ebitda",
            [(year, 100.0)].into_iter().collect::<IndexMap<_, _>>(),
        )
        .expect("finite fixture values");
    let summary =
        capital_structure_summary(&results, &model, &config(year, None)).expect("summary");
    assert_eq!(summary.ltm_periods_required, 1);
    assert_eq!(summary.ltm_periods_found, 1);
    assert_close(summary.total_leverage, 3.0);
    assert_close(summary.total_coverage, 10.0);
}

#[test]
fn negative_or_zero_ltm_ebitda_is_reported_with_null_ratios() {
    for (ebitda, annual) in [(-25.0, -100.0), (0.0, 0.0)] {
        let (mut results, model) = fixture();
        results
            .set_series(
                "ebitda",
                [q(1), q(2), q(3), q(4)]
                    .iter()
                    .map(|id| (*id, ebitda))
                    .collect(),
            )
            .expect("finite fixture values");
        let summary = capital_structure_summary(&results, &model, &config(q(4), Some("cash")))
            .expect("summary");
        assert_eq!(summary.ltm_ebitda, Some(usd(annual)));
        assert_eq!(summary.ltm_periods_found, 4);
        assert_eq!(summary.total_leverage, None);
        assert_eq!(summary.net_leverage, None);
        assert_eq!(summary.total_coverage, None);
        assert_eq!(summary.tranches[0].leverage, None);
        assert_eq!(summary.tranches[0].interest_coverage, None);
    }
}

#[test]
fn coverage_is_null_when_interest_is_not_positive() {
    let (mut results, model) = fixture();
    let quarters = [q(1), q(2), q(3), q(4)];
    let cashflows = results.cs_cashflows.as_mut().expect("cashflows");
    cashflows
        .by_instrument
        .insert("TLA".to_string(), rows(&quarters, 400.0, 0.0, 0.0));
    cashflows
        .by_instrument
        .insert("RCF".to_string(), rows(&quarters, 100.0, 0.0, 0.0));
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_eq!(summary.tranches[0].interest_coverage, None);
    assert_close(summary.tranches[2].interest_coverage, 11.5);
    assert_close(summary.total_coverage, 11.5);
}

#[test]
fn a_trailing_gap_in_a_tranches_rows_nulls_coverage_from_its_class_down() {
    let (mut results, model) = fixture();
    results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .get_mut("RCF")
        .expect("revolver")
        .shift_remove(&q(1));
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_eq!(summary.tranches[1].ltm_interest, None);
    assert_eq!(summary.tranches[0].ltm_interest, Some(usd(20.0)));
    for tranche in &summary.tranches {
        assert_eq!(tranche.interest_coverage, None);
        assert!(tranche.leverage.is_some());
    }
    assert_eq!(summary.total_coverage, None);
}

#[test]
fn no_payment_classes_means_one_implicit_class() {
    let (results, mut model) = fixture();
    model
        .capital_structure
        .as_mut()
        .expect("capital structure")
        .waterfall = None;
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    let ids: Vec<_> = summary.tranches.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["SUB", "TLA", "RCF"]);
    for tranche in &summary.tranches {
        assert_eq!(tranche.rank, 0);
        assert_eq!(tranche.payment_class, None);
        assert_eq!(tranche.cumulative_debt, usd(920.0));
        assert_close(tranche.leverage, 2.0);
        assert_close(tranche.interest_coverage, 7.1875);
    }

    let (results, mut model) = fixture();
    model
        .capital_structure
        .as_mut()
        .and_then(|structure| structure.waterfall.as_mut())
        .expect("waterfall")
        .payment_classes
        .clear();
    let empty = capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_eq!(empty, summary);
}

#[test]
fn a_convertible_is_debt_at_its_own_maturity() {
    let (mut results, mut model) = fixture();
    let mut convertible = ConvertibleBond::example().expect("example convertible");
    convertible.maturity = date!(2028 - 12 - 01);
    let structure = model.capital_structure.as_mut().expect("capital structure");
    structure.debt_instruments.push(DebtInstrumentSpec {
        id: "CB".to_string(),
        spec: FinancialStatementInstrument::ConvertibleBond(convertible),
    });
    structure.waterfall = None;
    results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .insert(
            "CB".to_string(),
            rows(&[q(1), q(2), q(3), q(4)], 80.0, 0.0, 0.0),
        );
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    let cb = summary.tranches.last().expect("convertible");
    assert_eq!(cb.kind, DebtInstrumentKind::ConvertibleBond);
    assert_eq!(cb.maturity, Some(date!(2028 - 12 - 01)));
    assert_eq!(summary.maturity_wall[0].year, 2028);
}

#[test]
fn a_monetary_ebitda_in_the_debt_currency_is_accepted() {
    let (mut results, model) = fixture();
    results.set_money_series(
        "ebitda",
        [
            (q(1), usd(100.0)),
            (q(2), usd(110.0)),
            (q(3), usd(120.0)),
            (q(4), usd(130.0)),
        ]
        .into_iter()
        .collect(),
    );
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), None)).expect("summary");
    assert_close(summary.total_leverage, 2.0);
}

#[test]
fn rejects_a_model_without_a_capital_structure() {
    let (results, mut model) = fixture();
    model.capital_structure = None;
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("no capital structure"), "{message}");
}

#[test]
fn rejects_a_stack_of_only_hedges() {
    let (results, _) = fixture();
    let model = model_of("2025Q1..2025Q4", vec![("SWAP", swap())], vec![]);
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("no debt instruments"), "{message}");
}

#[test]
fn rejects_results_without_capital_structure_cashflows() {
    let (mut results, model) = fixture();
    results.cs_cashflows = None;
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("cs_cashflows"), "{message}");
}

#[test]
fn rejects_a_period_outside_the_model() {
    let (results, model) = fixture();
    let period = PeriodId::quarter(2030, 1).expect("valid quarter");
    let message = error_of(&results, &model, &config(period, None));
    assert!(message.contains("not in the model"), "{message}");
}

#[test]
fn rejects_nodes_missing_from_the_results() {
    let (results, model) = fixture();
    let mut request = config(q(4), None);
    request.ebitda_node = "nope".to_string();
    let message = error_of(&results, &model, &request);
    assert!(message.contains("'nope'"), "{message}");
    let message = error_of(&results, &model, &config(q(4), Some("missing_cash")));
    assert!(message.contains("'missing_cash'"), "{message}");
}

#[test]
fn rejects_a_cash_node_with_no_value_at_the_period() {
    let (mut results, model) = fixture();
    results
        .cells
        .get_mut("cash")
        .expect("cash")
        .shift_remove(&q(4));
    let message = error_of(&results, &model, &config(q(4), Some("cash")));
    assert!(message.contains("has no cell in period"), "{message}");
}

#[test]
fn rejects_an_instrument_with_no_row_at_the_period() {
    let (mut results, model) = fixture();
    results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .get_mut("TLA")
        .expect("term loan")
        .shift_remove(&q(4));
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("'TLA'"), "{message}");
}

#[test]
fn rejects_an_instrument_in_no_class_when_classes_are_declared() {
    let (results, mut model) = fixture();
    model
        .capital_structure
        .as_mut()
        .and_then(|structure| structure.waterfall.as_mut())
        .expect("waterfall")
        .payment_classes = vec![class("1L", 0, &["TLA", "RCF"])];
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("'SUB'"), "{message}");
}

#[test]
fn rejects_unavailable_ebitda_and_cash_with_their_reason() {
    let (mut results, model) = fixture();
    results.cells.get_mut("ebitda").expect("ebitda").insert(
        q(2),
        finstack_quant_statements::evaluator::ResultCell::unavailable(
            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
        ),
    );
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(
        message.contains("is unavailable (missing_input)"),
        "{message}"
    );

    let (mut results, model) = fixture();
    results.cells.get_mut("cash").expect("cash").insert(
        q(4),
        finstack_quant_statements::evaluator::ResultCell::unavailable(
            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
        ),
    );
    let message = error_of(&results, &model, &config(q(4), Some("cash")));
    assert!(
        message.contains("is unavailable (missing_input)"),
        "{message}"
    );
}

#[test]
fn finite_inputs_cannot_produce_an_infinite_ratio() {
    let (mut results, model) = fixture();
    results
        .set_series(
            "ebitda",
            [q(1), q(2), q(3), q(4)]
                .iter()
                .map(|id| (*id, 1e-320))
                .collect(),
        )
        .expect("finite fixture values");
    let error = capital_structure_summary(&results, &model, &config(q(4), None))
        .expect_err("summary must fail");
    assert!(
        error.to_string().contains("Decimal conversion overflow"),
        "{error}"
    );
}

#[test]
fn rejects_tranches_in_more_than_one_currency() {
    let (mut results, model) = fixture();
    results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .insert(
            "SUB".to_string(),
            [(q(4), CashflowBreakdown::with_currency(Currency::EUR))]
                .into_iter()
                .collect(),
        );
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("no implicit FX"), "{message}");
}

#[test]
fn rejects_trailing_interest_in_another_currency() {
    let (mut results, model) = fixture();
    results
        .cs_cashflows
        .as_mut()
        .expect("cashflows")
        .by_instrument
        .get_mut("SUB")
        .expect("bond")
        .insert(q(1), CashflowBreakdown::with_currency(Currency::EUR));
    let message = error_of(&results, &model, &config(q(4), None));
    assert!(message.contains("no implicit FX"), "{message}");
}

#[test]
fn rejects_monetary_nodes_in_another_currency() {
    for node in ["ebitda", "cash"] {
        let (mut results, model) = fixture();
        results.node_value_types.insert(
            node.to_string(),
            NodeValueType::Monetary {
                currency: Currency::EUR,
            },
        );
        results.set_money_series(
            node,
            [q(1), q(2), q(3), q(4)]
                .iter()
                .map(|id| {
                    let value = results.get(node, id).expect("fixture value");
                    (
                        *id,
                        Money::new(value, Currency::EUR).expect("finite amount"),
                    )
                })
                .collect(),
        );
        let message = error_of(&results, &model, &config(q(4), Some("cash")));
        assert!(message.contains("no implicit FX"), "{node}: {message}");
    }
}

#[test]
fn config_rejects_unknown_fields_and_defaults_cash_to_none() {
    let config: CapitalStructureSummaryConfig =
        serde_json::from_str(r#"{"period": "2025Q4", "ebitda_node": "ebitda"}"#)
            .expect("valid config");
    assert_eq!(config.period, q(4));
    assert_eq!(config.cash_node, None);
    assert!(config.other_claims.is_empty());
    assert!(
        serde_json::from_str::<CapitalStructureSummaryConfig>(
            r#"{"period": "2025Q4", "ebitda_node": "ebitda", "cash": "cash"}"#
        )
        .is_err()
    );
}

#[test]
fn summary_round_trips_through_its_wire_form() {
    let (results, model) = fixture();
    let summary =
        capital_structure_summary(&results, &model, &config(q(4), Some("cash"))).expect("summary");
    let text = serde_json::to_string(&summary).expect("serialize");
    let back: CapitalStructureSummary = serde_json::from_str(&text).expect("deserialize");
    assert_eq!(back, summary);
    let wire: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(wire["as_of"], "2025Q4");
    assert_eq!(wire["tranches"][0]["kind"], "term_loan");
    assert_eq!(wire["tranches"][0]["maturity"], "2029-06-30");
}

#[test]
fn multicurrency_fx_consolidation_revolver_liquidity_amortization_wall_and_other_claims() {
    let quarters_2025 = [q(1), q(2), q(3), q(4)];
    let q26_1 = PeriodId::quarter(2026, 1).expect("2026Q1");
    let q26_2 = PeriodId::quarter(2026, 2).expect("2026Q2");
    let q27_1 = PeriodId::quarter(2027, 1).expect("2027Q1");
    let all_periods = [q(1), q(2), q(3), q(4), q26_1, q26_2, q27_1];

    let mut pay_fixed_swap = InterestRateSwap::example().expect("example swap");
    pay_fixed_swap.side = PayReceive::Pay;
    pay_fixed_swap.notional = usd(200.0);
    pay_fixed_swap.fixed_leg.start = date!(2025 - 01 - 01);
    pay_fixed_swap.fixed_leg.end = date!(2028 - 12 - 31);

    let model = model_of(
        "2025Q1..2027Q1",
        vec![
            ("TLA", term_loan(date!(2029 - 06 - 30))),
            ("RCF", revolver(date!(2028 - 06 - 30))),
            ("EUR_NOTES", bond(date!(2030 - 06 - 30))),
            (
                "HEDGE",
                FinancialStatementInstrument::InterestRateSwap(pay_fixed_swap),
            ),
        ],
        vec![
            class("1L", 0, &["TLA", "RCF", "HEDGE"]),
            class("2L", 1, &["EUR_NOTES"]),
        ],
    );

    let mut cashflows = CapitalStructureCashflows::new();
    cashflows.reporting_currency = Some(Currency::USD);
    for &p in &all_periods {
        cashflows.fx_conversions.insert(
            p,
            vec![FxConversionRecord {
                from: Currency::EUR,
                to: Currency::USD,
                rate: 1.25,
                date: date!(2025 - 12 - 31),
                source: "direct".to_string(),
            }],
        );
    }

    // TLA: USD 400 at 2025Q4, scheduled amortization 25 in 2026Q1, 25 in 2026Q2, 50 in 2027Q1 -> 300 residual in 2029.
    let mut tla_rows = rows(&all_periods, 400.0, 6.0, 0.0);
    tla_rows.get_mut(&q26_1).unwrap().scheduled_principal_due = Some(usd(25.0));
    tla_rows.get_mut(&q26_2).unwrap().scheduled_principal_due = Some(usd(25.0));
    tla_rows.get_mut(&q27_1).unwrap().scheduled_principal_due = Some(usd(50.0));
    cashflows.by_instrument.insert("TLA".into(), tla_rows);

    // RCF: USD 100 drawn, 300 commitment, 20 LC, 180 undrawn.
    let mut rcf_rows = rows(&all_periods, 100.0, 2.0, 0.0);
    for b in rcf_rows.values_mut() {
        b.commitment = Some(usd(300.0));
        b.lc_outstanding = Some(usd(20.0));
        b.undrawn_capacity = Some(usd(180.0));
    }
    cashflows.by_instrument.insert("RCF".into(), rcf_rows);

    // EUR_NOTES: EUR 200 (= USD 250 at 1.25), EUR 4 cash + EUR 1 PIK per quarter (= USD 20 cash + USD 5 PIK LTM).
    let eur_rows: IndexMap<PeriodId, CashflowBreakdown> = all_periods
        .iter()
        .map(|&p| {
            (
                p,
                CashflowBreakdown {
                    interest_expense_cash: eur(4.0),
                    interest_expense_pik: eur(1.0),
                    debt_balance: eur(200.0),
                    ..CashflowBreakdown::with_currency(Currency::EUR)
                },
            )
        })
        .collect();
    cashflows.by_instrument.insert("EUR_NOTES".into(), eur_rows);

    let mut results = StatementResult::new();
    results.cs_cashflows = Some(cashflows);
    results
        .set_series("ebitda", quarters_2025.iter().map(|&p| (p, 50.0)).collect())
        .expect("ebitda");
    results
        .set_series("capex", quarters_2025.iter().map(|&p| (p, 10.0)).collect())
        .expect("capex");
    results
        .set_series("cash", quarters_2025.iter().map(|&p| (p, 70.0)).collect())
        .expect("cash");
    results
        .set_series(
            "lease_liab",
            quarters_2025.iter().map(|&p| (p, 50.0)).collect(),
        )
        .expect("lease");
    results
        .set_series(
            "pref_equity",
            quarters_2025.iter().map(|&p| (p, 100.0)).collect(),
        )
        .expect("pref");

    let cfg = CapitalStructureSummaryConfig {
        period: q(4),
        ebitda_node: "ebitda".into(),
        cash_node: Some("cash".into()),
        capex_node: Some("capex".into()),
        reporting_currency: Some(Currency::USD),
        other_claims: vec![
            CapitalStructureAdjustment {
                id: "OP_LEASE".into(),
                kind: DebtInstrumentKind::OperatingLease,
                rank: 0,
                payment_class: Some("1L".into()),
                balance_node: "lease_liab".into(),
                interest_node: None,
                maturity: Some(date!(2026 - 11 - 30)),
                rate_kind: Some(DebtRateKind::Fixed),
            },
            CapitalStructureAdjustment {
                id: "HOLDCO_PREF".into(),
                kind: DebtInstrumentKind::PreferredEquity,
                rank: 2,
                payment_class: Some("PREF".into()),
                balance_node: "pref_equity".into(),
                interest_node: None,
                maturity: None,
                rate_kind: Some(DebtRateKind::Fixed),
            },
        ],
    };

    let summary = capital_structure_summary(&results, &model, &cfg).expect("summary");
    assert_eq!(summary.currency, Currency::USD);
    // Total debt = 400 + 100 + 50 (lease) + 250 (EUR notes) + 100 (pref) = 900.
    assert_eq!(summary.total_debt, usd(900.0));
    assert_eq!(summary.total_commitment, usd(300.0));
    assert_eq!(summary.total_undrawn_capacity, usd(180.0));
    // Total liquidity = 70 cash + 180 undrawn = 250.
    assert_eq!(summary.total_liquidity, Some(usd(250.0)));
    assert_eq!(summary.fx_conversions.len(), 1);
    assert_eq!(summary.fx_conversions[0].from, Currency::EUR);

    // EUR_NOTES native vs reporting balance.
    let eur_tranche = summary
        .tranches
        .iter()
        .find(|t| t.id == "EUR_NOTES")
        .expect("EUR_NOTES");
    assert_eq!(eur_tranche.native_balance, eur(200.0));
    assert_eq!(eur_tranche.balance, usd(250.0));
    assert_eq!(eur_tranche.ltm_cash_interest, Some(usd(20.0)));
    assert_eq!(eur_tranche.ltm_pik_interest, Some(usd(5.0)));

    // RCF utilization = (100 + 20) / 300 = 0.40.
    let rcf_tranche = summary
        .tranches
        .iter()
        .find(|t| t.id == "RCF")
        .expect("RCF");
    assert_close(rcf_tranche.utilization, 0.40);

    // Cash interest total: TLA 24 + RCF 8 + EUR_NOTES 20 = 52.
    // LTM EBITDA = 200, LTM CapEx = 40 -> (200 - 40) / 52.
    assert_close(summary.total_cash_coverage, 3.8461538461538463);
    assert_close(summary.ebitda_less_capex_coverage, 3.076923076923077);

    // Scheduled maturity wall:
    //   2026: TLA 25 + 25 + OP_LEASE 50 = 100
    //   2027: TLA 50 = 50
    //   2028: RCF 100 = 100
    //   2029: TLA residual 300 = 300
    //   2030: EUR_NOTES 250 = 250
    //   (HOLDCO_PREF has maturity=None, excluded from maturity wall)
    assert_eq!(summary.near_term_maturities_12m, usd(100.0));
    assert_eq!(summary.near_term_maturities_24m, usd(150.0));
    let wall_map: BTreeMap<i32, f64> = summary
        .scheduled_maturity_wall
        .iter()
        .map(|b| (b.year, b.amount.amount()))
        .collect();
    assert_eq!(
        wall_map,
        BTreeMap::from([
            (2026, 100.0),
            (2027, 50.0),
            (2028, 100.0),
            (2029, 300.0),
            (2030, 250.0),
        ])
    );

    // Active pay-fixed swap notional USD 200 captured in rate_mix.
    assert_eq!(summary.rate_mix.hedged_notional, usd(200.0));
    // ACT/365.25 from 31 December 2025, weighting the 2029 loan,
    // 2028 revolver, 2030 notes and 2026 lease by 400/100/250/50.
    assert_close(summary.weighted_average_maturity_years, 3.5222450376454484);
    assert!(summary.to_table().expect("valid table").get_columns().len() >= 20);
}
