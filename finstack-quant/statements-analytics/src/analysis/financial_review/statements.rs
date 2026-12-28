//! Resolve mapped observations through the statement engine's date and unit contracts.
use super::{FinancialObservation, FinancialReviewSpec, ReviewTotals, review::invalid};
use crate::analysis::{ThreeStatementPolicy, reports::trailing_sum_at, three_statement_checks};
use finstack_quant_core::{
    Result,
    dates::{PeriodId, build_fiscal_periods, build_periods},
    market_data::context::MarketContext,
    money::Money,
};
use finstack_quant_statements::{
    adjustments::{Adjustment, NormalizationConfig, merge_into_results},
    builder::ModelBuilder,
    checks::DatedOpening,
    evaluator::{Evaluator, ObservationCutoff, StatementResult},
    registry::Registry,
    types::{AmountOrScalar, RollupMethod},
};
use indexmap::IndexMap;
use std::collections::BTreeMap;

type Line = (&'static str, fn(&FinancialObservation) -> Option<f64>);

const FLOWS: &[Line] = &[
    ("revenue", |r| r.revenue),
    ("ebitda", |r| r.ebitda),
    ("contractual_ebitda", |r| r.contractual_ebitda),
    ("free_cash_flow", |r| r.free_cash_flow),
    ("cfo", |r| r.operating_cash_flow),
    ("capex", |r| r.capex),
    ("net_income", |r| r.net_income),
    ("cash_interest", |r| r.cash_interest),
    ("pik_interest", |r| r.pik_interest),
    ("cogs", |r| r.cogs),
    ("net_change_in_cash", |r| r.cash_change),
];

const BALANCES: &[Line] = &[
    ("total_assets", |r| r.total_assets),
    ("total_liabilities", |r| r.total_liabilities),
    ("total_equity", |r| r.total_equity),
    ("total_debt", |r| r.total_debt),
    ("cash", |r| r.cash),
    ("opening_cash", |r| r.opening_cash),
    ("accounts_receivable", |r| r.accounts_receivable),
    ("inventory", |r| r.inventory),
    ("accounts_payable", |r| r.accounts_payable),
];

pub(super) fn evaluate(
    spec: &FinancialReviewSpec,
    selected: &BTreeMap<PeriodId, &FinancialObservation>,
) -> Result<StatementResult> {
    let Some((&first, first_row)) = selected.first_key_value() else {
        return Err(invalid(
            "no financial observations published by the decision date",
        ));
    };
    let last = selected.last_key_value().map_or(first, |(id, _)| *id);
    let range = format!("{first}..{last}");
    let end = last.to_string();
    let plan = match spec.fiscal {
        Some(fiscal) => build_fiscal_periods(&range, fiscal, Some(&end))?,
        None => build_periods(&range, Some(&end))?,
    };
    let mut builder = ModelBuilder::new(&spec.issuer);
    let sources: Vec<_> = selected
        .values()
        .map(|row| (row.period, row.available, row.revision, &row.source))
        .collect();
    let snapshot = serde_json::to_string(&sources).map_err(|e| invalid(&e.to_string()))?;
    builder
        .periods_explicit(plan)?
        .source_snapshot(snapshot)
        .currency(spec.currency);
    for (lines, method) in [
        (FLOWS, RollupMethod::Sum),
        (BALANCES, RollupMethod::PeriodEnd),
    ] {
        for &(id, read) in lines {
            let mut values = Vec::new();
            let mut dates = Vec::new();
            for row in selected.values() {
                if let Some(amount) = read(row) {
                    values.push((row.period, Money::new(amount, spec.currency)?));
                    dates.push((row.period, row.available));
                }
            }
            if !values.is_empty() {
                builder
                    .value_money(id, &values)
                    .availability_dates(id, &dates)?
                    .rollup(id, method)?;
            }
        }
    }
    builder.add_available_metrics(&Registry::with_builtins()?);
    let model = builder.build()?;
    let mut result = Evaluator::new().evaluate_with_market(
        &model,
        &MarketContext::new(),
        spec.as_of,
        ObservationCutoff::Through(spec.as_of),
    )?;
    // Verify the original statement before applying any analyst adjustments.
    // The cash check carries prior closing cash across adjacent periods, so a
    // rewritten opening cannot mask a broken inter-quarter roll-forward.
    let mut policy = ThreeStatementPolicy::default();
    if let (Some(slot), Some(cash)) = (result.get_periods().first(), first_row.opening_cash) {
        policy.opening_cash = Some(DatedOpening {
            date: slot.get_start(),
            value: AmountOrScalar::amount(cash, spec.currency)?,
        });
    }
    result.check_report = Some(three_statement_checks(&model, policy)?.run(&model, &result)?);
    if result.has_node("ebitda") {
        // An adjustment ID groups the same economic item across dates. A
        // duplicate on one date is rejected before building the series.
        let mut amounts = IndexMap::<&str, IndexMap<PeriodId, AmountOrScalar>>::new();
        for row in selected.values() {
            for item in &row.adjustments {
                amounts.entry(&item.id).or_default().insert(
                    row.period,
                    AmountOrScalar::amount(item.amount, spec.currency)?,
                );
            }
        }
        let mut config = NormalizationConfig::new("ebitda", "adjusted_ebitda");
        config.adjustments = amounts
            .into_iter()
            .map(|(id, entries)| Adjustment::fixed(id, id, entries))
            .collect();
        merge_into_results(&mut result, &config)?;
    }
    Ok(result)
}

pub(super) fn totals(results: &StatementResult, through: PeriodId) -> Result<ReviewTotals> {
    Ok(ReviewTotals {
        through,
        revenue: trailing_sum_at(results, "revenue", &through)?,
        reported_ebitda: trailing_sum_at(results, "ebitda", &through)?,
        adjusted_ebitda: trailing_sum_at(results, "adjusted_ebitda", &through)?,
        contractual_ebitda: trailing_sum_at(results, "contractual_ebitda", &through)?,
        free_cash_flow: trailing_sum_at(results, "free_cash_flow", &through)?,
        cash_conversion: results.get("fin.fcf_conversion", &through),
        net_leverage: results.get("fin.net_debt_to_ebitda", &through),
        cash_interest_coverage: results.get("fin.cash_interest_coverage", &through),
        dso: results.get("fin.dso", &through),
        dio: results.get("fin.dio", &through),
        dpo: results.get("fin.dpo", &through),
        cash_conversion_cycle: results.get("fin.cash_conversion_cycle", &through),
    })
}
