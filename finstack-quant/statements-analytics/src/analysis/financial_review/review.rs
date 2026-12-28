//! Point-in-time spread, sales attribution and earnings quality for one borrower.

use super::{
    comparison::{Baseline, compare, peers, plan},
    sales, statements,
    types::{
        FinancialObservation, FinancialQuarter, FinancialReview, FinancialReviewSpec,
        ReviewPlanKind,
    },
};
use crate::analysis::units::finite_ratio;
use finstack_quant_core::{
    Error, Result,
    currency::Currency,
    dates::{Date, PeriodId, PeriodKind},
    money::Money,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.to_owned())
}

pub(super) fn difference(
    actual: Option<f64>,
    baseline: Option<f64>,
    currency: Currency,
) -> Result<Option<f64>> {
    let Some((a, b)) = actual.zip(baseline) else {
        return Ok(None);
    };
    Ok(Some(
        Money::new(a, currency)?
            .checked_sub(Money::new(b, currency)?)?
            .amount(),
    ))
}

pub(super) fn ratio(numerator: Option<f64>, denominator: Option<f64>) -> Result<Option<f64>> {
    match numerator.zip(denominator) {
        Some((a, b)) if b > 0.0 => Ok(Some(finite_ratio(a, b)?)),
        _ => Ok(None),
    }
}

struct Filings<'a> {
    selected: BTreeMap<PeriodId, &'a FinancialObservation>,
    first_release: BTreeMap<PeriodId, Date>,
}

fn select(spec: &FinancialReviewSpec) -> Result<Filings<'_>> {
    if spec.issuer.trim().is_empty() || spec.conversion_floor.is_some_and(|x| !x.is_finite()) {
        return Err(invalid(
            "issuer must be nonblank and conversion floor finite",
        ));
    }
    let mut selected = BTreeMap::new();
    let mut first_release = BTreeMap::new();
    let mut history = BTreeMap::new();
    for row in spec
        .observations
        .iter()
        .filter(|row| row.available <= spec.as_of)
    {
        let next = row
            .period_end
            .next_day()
            .ok_or_else(|| invalid("invalid quarter end"))?;
        if row.source.trim().is_empty()
            || row.available < row.period_end
            || row.period
                != PeriodId::from_date(row.period_end, PeriodKind::Quarterly, spec.fiscal)?
            || row.period == PeriodId::from_date(next, PeriodKind::Quarterly, spec.fiscal)?
        {
            return Err(invalid(
                "quarter must match its closing date, source and publication date",
            ));
        }
        if history.insert((row.period, row.available), row).is_some() {
            return Err(invalid(
                "multiple filings on the same day have ambiguous ordering",
            ));
        }
    }
    for ((id, available), row) in history {
        first_release.entry(id).or_insert(available);
        if let Some(previous) = selected.insert(id, row)
            && previous.revision >= row.revision
        {
            return Err(invalid(
                "a later publication must increase the revision number",
            ));
        }
    }
    for row in selected.values() {
        let mut adjustments = BTreeSet::new();
        for item in &row.adjustments {
            if row.ebitda.is_none()
                || item.id.trim().is_empty()
                || item.source.trim().is_empty()
                || !item.amount.is_finite()
                || !adjustments.insert(&item.id)
            {
                return Err(invalid(
                    "duplicate or invalid adjustment, missing source or missing EBITDA",
                ));
            }
        }
        if [row.cogs, row.capex, row.cash_interest, row.pik_interest]
            .into_iter()
            .flatten()
            .any(|v| v < 0.0)
        {
            return Err(invalid(
                "expenses and capital outflows must use positive magnitudes",
            ));
        }
        sales::validate_sales(&row.sales)?;
    }
    Ok(Filings {
        selected,
        first_release,
    })
}

fn quality_flags(
    row: &FinancialQuarter,
    seen: &mut BTreeSet<String>,
    floor: Option<f64>,
) -> Vec<String> {
    let mut flags = Vec::new();
    let input = &row.observation;
    for item in &input.adjustments {
        if item.amount > 0.0 && !seen.insert(item.id.clone()) {
            flags.push(format!("repeated_addback:{}", item.id));
        }
    }
    for (name, value) in [
        ("revenue", input.revenue),
        ("ebitda", input.ebitda),
        ("total_assets", input.total_assets),
    ] {
        match value {
            None => flags.push(format!("missing:{name}")),
            Some(x) if x <= 0.0 => flags.push(format!("nonpositive:{name}")),
            _ => {}
        }
    }
    for (name, gap) in [
        ("balance", row.balance_gap),
        ("cash", row.cash_gap),
        ("free_cash_flow", row.free_cash_flow_gap),
    ] {
        match gap {
            None => flags.push(format!("unverified:{name}")),
            Some(x) if x.abs() > 0.0 => flags.push(format!("unreconciled:{name}")),
            _ => {}
        }
    }
    if row
        .cash_conversion
        .zip(floor)
        .is_some_and(|(actual, limit)| actual < limit)
    {
        flags.push("weak_cash_conversion".into());
    }
    if input.pik_interest.is_some_and(|x| x > 0.0) {
        flags.push("noncash_interest".into());
    }
    if row.accruals.is_some_and(|x| x > 0.0) {
        flags.push("earnings_exceed_operating_cash".into());
    }
    flags
}

/// Reconcile one borrower's quarterly filings, annual flows and plan comparisons.
///
/// Select the last complete snapshot published by the cutoff for each
/// quarter. A later revision never changes which forecasts were available
/// before the original filing. Gaps prevent a trailing or annual total.
///
/// # Arguments
///
/// * `spec` - Standardized discrete quarterly flows and closing balances in a single
///   reporting currency. Dates are inclusive. Sales volumes use comparable units
///   across products. The optional peer screen uses the same fiscal calendar.
///
/// # Errors
///
/// Returns a validation error for missing history, ambiguous dates, inconsistent fiscal
/// labels, nonfinite figures, duplicate adjustments or irreconcilable product grids.
/// Propagates errors from monetary arithmetic, statement evaluation and normalization.
pub fn financial_review(spec: &FinancialReviewSpec) -> Result<FinancialReview> {
    let Filings {
        selected,
        first_release,
    } = select(spec)?;
    let results = statements::evaluate(spec, &selected)?;
    let calendar = results.get_periods();
    let mut quarters = Vec::with_capacity(selected.len());
    let mut annual = Vec::new();
    let mut seen = BTreeSet::new();
    let mut findings = BTreeMap::new();
    if let Some(report) = &results.check_report {
        for finding in report.findings() {
            if let Some(period) = finding.period {
                findings
                    .entry(period)
                    .or_insert_with(Vec::new)
                    .push(format!("check:{}:{}", finding.check_id, finding.message));
            }
        }
    }
    let currency = spec.currency;
    let delta = |x, y| difference(x, y, currency);
    for (position, slot) in calendar.iter().enumerate() {
        let id = slot.get_id();
        let Some(&actual) = selected.get(&id) else {
            continue;
        };
        let first = *first_release
            .get(&id)
            .ok_or_else(|| invalid("missing original publication date"))?;
        let lag = |n| {
            position
                .checked_sub(n)
                .and_then(|i| calendar.get(i))
                .and_then(|slot| selected.get(&slot.get_id()).copied())
        };
        let ttm = if (1..=3).all(|n| lag(n).is_some()) {
            let totals = statements::totals(&results, id)?;
            if id.index() == 4 {
                annual.push(totals.clone());
            }
            Some(totals)
        } else {
            None
        };
        let variance = |kind| compare(actual, plan(&spec.plans, id, first, kind)?, currency);
        let mut row = FinancialQuarter {
            period: id,
            observation: actual.clone(),
            reported_ebitda: actual.ebitda,
            adjusted_ebitda: results.get("adjusted_ebitda", &id),
            contractual_ebitda: actual.contractual_ebitda,
            ebitda_margin: results.get("fin.ebitda_margin", &id),
            cogs_share: results.get("fin.cogs_as_pct_revenue", &id),
            net_margin: results.get("fin.net_margin", &id),
            debt_share: results.get("fin.debt_to_assets", &id),
            cash_share: ratio(actual.cash, actual.total_assets)?,
            cash_conversion: ratio(actual.free_cash_flow, actual.ebitda)?,
            accruals: delta(actual.net_income, actual.operating_cash_flow)?,
            balance_gap: delta(
                delta(actual.total_assets, actual.total_liabilities)?,
                actual.total_equity,
            )?,
            cash_gap: delta(delta(actual.cash, actual.opening_cash)?, actual.cash_change)?,
            free_cash_flow_gap: delta(
                actual.free_cash_flow,
                delta(actual.operating_cash_flow, actual.capex)?,
            )?,
            prior: compare(actual, lag(1).map(Baseline::from), currency)?,
            year_ago: compare(actual, lag(4).map(Baseline::from), currency)?,
            budget: variance(ReviewPlanKind::Budget)?,
            forecast: variance(ReviewPlanKind::Forecast)?,
            ttm,
            peers: spec
                .peer_screen
                .as_ref()
                .map(|screen| peers(screen, &spec.issuer, actual, spec.as_of))
                .transpose()?,
            flags: Vec::new(),
        };
        row.flags = quality_flags(&row, &mut seen, spec.conversion_floor);
        if let Some(entries) = findings.remove(&id) {
            row.flags.extend(entries);
        }
        quarters.push(row);
    }
    Ok(FinancialReview {
        issuer: spec.issuer.clone(),
        as_of: spec.as_of,
        currency,
        quarters,
        annual,
    })
}
