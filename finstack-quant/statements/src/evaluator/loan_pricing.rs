//! Applies pricing grids and default interest once a period has closed.

use super::EvaluationContext;
use super::capital_structure_runtime::Instruments;
use crate::capital_structure::period_flows::period_snapshot_date;
use crate::capital_structure::waterfall::eval_input;
use crate::capital_structure::{
    CapitalStructureState, FacilitySelection, LoanPricingChange, LoanPricingSource, MissingMetric,
    PricingGridSpec,
};
use crate::error::{Error, Result};
use crate::evaluator::value::Value;
use crate::types::CapitalStructureSpec;
use finstack_quant_core::dates::{Date, Period};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCredit;
use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
use rust_decimal::Decimal;

/// Set the pricing the grids and default interest require after `period`.
///
/// All statement and `cs.*` values of `period` are final in `context`. A change
/// is posted only when it starts on or after `forecast_start`: actual periods keep
/// the loan's own terms. The caller rebuilds the schedules of the facilities in
/// the returned changes.
pub(super) fn update_loan_pricing(
    state: &mut CapitalStructureState,
    spec: &CapitalStructureSpec,
    instruments: &Instruments,
    context: &mut EvaluationContext,
    period: &Period,
    forecast_start: Option<Date>,
) -> Result<Vec<LoanPricingChange>> {
    let mut changes = Vec::new();
    let Some(forecast_start) = forecast_start else {
        return Ok(changes);
    };
    for grid in &spec.pricing_grids {
        // Delivery counts from the last day of the period; the period itself is
        // closed to repricing.
        let certificate = period_snapshot_date(period)
            .checked_add(time::Duration::days(i64::from(grid.delivery_days)))
            .ok_or_else(|| Error::capital_structure("pricing grid date is out of range"))?
            .max(period.get_end());
        // Read the metric only when some facility still has a period to reprice.
        let mut tier = None;
        for (id, facility) in selected(instruments, &grid.facilities) {
            let starts = facility.interest_period_starts()?;
            let Some(effective) = starts.into_iter().find(|start| *start >= certificate) else {
                continue;
            };
            // A replacement that is still to come starts on the tier in force; one
            // that was not issued on its date has no loan to price.
            let never_issued =
                state.unissued.contains(id) && facility.issue_date() < period.get_end();
            if never_issued
                || effective < forecast_start
                || !facility.runs_past(effective, state, id)
            {
                continue;
            }
            let tier = match tier {
                Some(tier) => tier,
                None => *tier.insert(selected_tier(grid, context, period)?),
            };
            changes.extend(state.set_pricing(LoanPricingChange {
                instrument_id: id.to_string(),
                source: LoanPricingSource::PricingGrid,
                effective_date: effective,
                margin_delta_bp: tier.margin_delta_bp,
                commitment_fee_delta_bp: match facility {
                    Facility::Loan(_) => Decimal::ZERO,
                    Facility::Revolver(_) => tier.commitment_fee_delta_bp,
                },
            })?);
        }
    }

    let effective = period.get_end();
    if let Some(default_rate) = &spec.default_rate
        && effective >= forecast_start
    {
        for (id, facility) in selected(instruments, &default_rate.facilities) {
            if state.unissued.contains(id) || !facility.runs_past(effective, state, id) {
                continue;
            }
            let covenant_default = default_rate.on_covenant_default
                && state.active_covenant_flags.default
                && spec
                    .covenants
                    .as_ref()
                    .is_some_and(|covenants| covenants.consequence_targets.includes(id));
            let in_default = covenant_default || has_arrears(state, id);
            changes.extend(state.set_pricing(LoanPricingChange {
                instrument_id: id.to_string(),
                source: LoanPricingSource::DefaultInterest,
                effective_date: effective,
                margin_delta_bp: if in_default {
                    default_rate.margin_step_bp
                } else {
                    Decimal::ZERO
                },
                commitment_fee_delta_bp: Decimal::ZERO,
            })?);
        }
    }
    Ok(changes)
}

/// A facility whose schedule can be rebuilt on new pricing.
#[derive(Clone, Copy)]
enum Facility<'a> {
    Loan(&'a TermLoan),
    Revolver(&'a RevolvingCredit),
}

impl Facility<'_> {
    fn issue_date(self) -> Date {
        match self {
            Self::Loan(loan) => loan.issue_date,
            Self::Revolver(revolver) => revolver.issue_date,
        }
    }

    fn interest_period_starts(self) -> Result<Vec<Date>> {
        Ok(match self {
            Self::Loan(loan) => loan.coupon_period_starts()?,
            Self::Revolver(revolver) => revolver.coupon_period_starts()?,
        })
    }

    /// Whether the facility is still outstanding on `date`. An acceleration may
    /// have brought its maturity forward.
    fn runs_past(self, date: Date, state: &CapitalStructureState, id: &str) -> bool {
        let maturity = match self {
            Self::Loan(loan) => loan.maturity,
            Self::Revolver(revolver) => revolver.maturity,
        };
        date < state
            .accelerated_maturities
            .get(id)
            .map_or(maturity, |accelerated| maturity.min(*accelerated))
    }
}

/// Term loans and deterministic revolvers under `facilities`.
fn selected<'a>(
    instruments: &'a Instruments,
    facilities: &'a FacilitySelection,
) -> impl Iterator<Item = (&'a str, Facility<'a>)> {
    instruments.iter().filter_map(|(id, instrument)| {
        if !facilities.includes(id) {
            return None;
        }
        let any = instrument.as_any();
        let facility = if let Some(loan) = any.downcast_ref::<TermLoan>() {
            Facility::Loan(loan)
        } else {
            let revolver = any.downcast_ref::<RevolvingCredit>()?;
            revolver
                .is_deterministic()
                .then_some(Facility::Revolver(revolver))?
        };
        Some((id.as_str(), facility))
    })
}

/// Whether any fee, interest or principal of the facility is due and unpaid.
fn has_arrears(state: &CapitalStructureState, id: &str) -> bool {
    let open = |amount: &Money| amount.amount_decimal() > Decimal::ZERO;
    state.fee_shortfall.get(id).is_some_and(open)
        || state.interest_shortfall.get(id).is_some_and(open)
        || state
            .principal_shortfall
            .get(id)
            .is_some_and(|claims| claims.iter().any(|claim| open(&claim.amount)))
}

fn selected_tier<'a>(
    grid: &'a PricingGridSpec,
    context: &mut EvaluationContext,
    period: &Period,
) -> Result<&'a crate::capital_structure::PricingTier> {
    let mut warnings = Vec::new();
    let value = eval_input(context, &grid.metric, &mut warnings)?;
    context.warnings.append(&mut warnings);
    let problem = match value {
        Value::Money(money) => return tier_of(grid, money.amount()),
        Value::Scalar(metric) | Value::Number(metric) if metric.is_finite() => {
            return tier_of(grid, metric);
        }
        Value::Scalar(metric) | Value::Number(metric) => format!("is {metric}"),
        Value::Bool(_) => {
            return Err(Error::capital_structure(format!(
                "pricing grid metric '{}' is a condition, not a number",
                grid.metric
            )));
        }
        Value::Unavailable(reason) => format!("has no value ({})", reason.as_str()),
    };
    match (grid.missing_metric, grid.tiers.last()) {
        (MissingMetric::HighestTier, Some(tier)) => Ok(tier),
        _ => Err(Error::capital_structure(format!(
            "pricing grid metric '{}' {problem} in period {}. Set `missing_metric` to \
             `highest_tier` to charge the last tier instead.",
            grid.metric,
            period.get_id()
        ))),
    }
}

fn tier_of(grid: &PricingGridSpec, metric: f64) -> Result<&crate::capital_structure::PricingTier> {
    grid.tier(metric).ok_or_else(|| {
        Error::capital_structure(format!(
            "pricing grid on '{}' has no tier for {metric}",
            grid.metric
        ))
    })
}
