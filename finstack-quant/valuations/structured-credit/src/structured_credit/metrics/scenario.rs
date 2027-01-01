//! Scenario / yield table for structured-credit tranches.
//!
//! Sweeps a grid of behavioral assumptions (CPR × CDR × severity) and reprices
//! a single tranche in each cell, returning a structured table of price, WAL and
//! principal writedown. This is the standard way structured-credit tranches are
//! quoted and stress-analysed on a trading desk.

use crate::structured_credit::StructuredCredit;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_valuations_core::instruments::Instrument;
use serde::{Deserialize, Serialize};

use super::calculate_tranche_wal;

/// Grid of behavioral scenarios to evaluate.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioGrid {
    /// Annual CPR values (decimal) to sweep.
    pub cprs: Vec<f64>,
    /// Annual CDR values (decimal) to sweep.
    pub cdrs: Vec<f64>,
    /// Loss severities (decimal); recovery = `1 - severity`.
    pub severities: Vec<f64>,
    /// Recovery lag (months) applied in every scenario. When `None`, the deal's
    /// own recovery lag is used; set it to override (e.g. `Some(0)` for
    /// immediate recoveries).
    #[serde(default)]
    pub recovery_lag: Option<u32>,
}

/// One evaluated cell of the scenario table.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioCell {
    /// Annual CPR (decimal) for this cell.
    pub cpr: f64,
    /// Annual CDR (decimal) for this cell.
    pub cdr: f64,
    /// Loss severity (decimal) for this cell.
    pub severity: f64,
    /// Clean settlement price as a percentage of the tranche's CURRENT
    /// balance (the factor-adjusted quote basis): the model dirty value at
    /// buyer settlement less accrued, the same figure as
    /// `TrancheMetrics::clean_price_pct`.
    pub price: f64,
    /// ACT/365F years to payment weighted by retired par, absent without qualifying repayments.
    pub wal: Option<f64>,
    /// Total principal writedown, in units of [`ScenarioTable::currency`].
    pub writedown: f64,
}

/// Fraction of current pool balance governed by each deal-level scenario axis
/// (versus asset-level overrides or instrument hazard curves), per Record 21
/// item 7. A `0.0` fraction indicates that axis is completely overridden by
/// asset-level assumptions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioExposureSummary {
    /// Total normalized current pool balance evaluated (in [`ScenarioTable::currency`]).
    pub total_pool_balance: f64,
    /// Fraction of pool balance affected by scenario CPR (`[0, 1]`).
    pub cpr_affected_fraction: f64,
    /// Fraction of pool balance affected by scenario CDR (`[0, 1]`).
    pub cdr_affected_fraction: f64,
    /// Fraction of pool balance affected by scenario severity (`[0, 1]`).
    pub severity_affected_fraction: f64,
}

/// Scenario table for a single tranche.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioTable {
    /// Identifier of the tranche evaluated.
    pub tranche_id: String,
    /// Currency of the tranche, which each cell's `writedown` is denominated in.
    pub currency: Currency,
    /// Pool exposure share affected by each deal-fallback scenario axis.
    pub affected_exposure: ScenarioExposureSummary,
    /// Evaluated cells, in CPR-major, then CDR, then severity order.
    pub cells: Vec<ScenarioCell>,
}

impl ScenarioTable {
    /// Export the evaluated cells in their existing scenario order.
    ///
    /// Every column remains present when the grid has no cells. Nonfinite
    /// values in manually constructed cells are represented as null.
    ///
    /// # Errors
    ///
    /// Returns a validation error if column names or row counts are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let values = |field: fn(&ScenarioCell) -> f64| {
            self.cells
                .iter()
                .map(field)
                .map(|value| value.is_finite().then_some(value))
                .collect()
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "tranche_id",
                    TableColumnData::NullableString(vec![
                        Some(self.tranche_id.clone());
                        self.cells.len()
                    ]),
                ),
                TableColumn::new(
                    "cpr",
                    TableColumnData::NullableFloat64(values(|cell| cell.cpr)),
                ),
                TableColumn::new(
                    "cdr",
                    TableColumnData::NullableFloat64(values(|cell| cell.cdr)),
                ),
                TableColumn::new(
                    "severity",
                    TableColumnData::NullableFloat64(values(|cell| cell.severity)),
                ),
                TableColumn::new(
                    "price",
                    TableColumnData::NullableFloat64(values(|cell| cell.price)),
                ),
                TableColumn::new(
                    "wal",
                    TableColumnData::NullableFloat64(
                        self.cells
                            .iter()
                            .map(|cell| cell.wal.filter(|v| v.is_finite()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "writedown",
                    TableColumnData::NullableFloat64(values(|cell| cell.writedown)),
                ),
            ],
            Default::default(),
        )
    }
}

/// Build a scenario table for one tranche across a CPR × CDR × severity grid.
///
/// Each cell clones the deal, overrides the deterministic prepayment, default
/// and recovery assumptions, projects the tranche once, and records its clean
/// settlement price (as a percentage of current balance), WAL and principal
/// writedown.
///
/// # Arguments
///
/// * `deal` - The structured-credit deal owning the tranche.
/// * `tranche_id` - Identifier of the tranche to evaluate.
/// * `market` - Market context for cashflow projection and discounting.
/// * `as_of` - Valuation date used for every projected/repriced CPR, CDR, and
///   severity scenario cell.
/// * `grid` - The scenario grid to sweep.
///
/// # Errors
///
/// Returns an error if the tranche is missing, a cell fails to reprice, or a
/// cell field is non-finite.
pub fn tranche_scenario_table(
    deal: &StructuredCredit,
    tranche_id: &str,
    market: &MarketContext,
    as_of: Date,
    grid: &ScenarioGrid,
) -> Result<ScenarioTable> {
    deal.validate_for_pricing()?;
    let deal = deal.resolved_for_pricing()?;
    // Prices are per CURRENT face (the factor-adjusted quote basis).
    let current_balance = deal.tranches.require(tranche_id)?.current_balance;
    let currency = current_balance.currency();
    let current_balance = current_balance.amount();

    // Cap grid size before allocating: each cell clones and reprices the deal.
    // Use checked mul so a huge product cannot wrap on wasm32 `usize`.
    const MAX_SCENARIO_CELLS: usize = 10_000;
    let cell_count = grid
        .cprs
        .len()
        .checked_mul(grid.cdrs.len())
        .and_then(|n| n.checked_mul(grid.severities.len()))
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("scenario grid size overflows usize".to_string())
        })?;
    if cell_count > MAX_SCENARIO_CELLS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "scenario grid requests {cell_count} cells ({} CPR x {} CDR x {} \
             severity), exceeding the {MAX_SCENARIO_CELLS} cap; each cell \
             reprices the entire deal",
            grid.cprs.len(),
            grid.cdrs.len(),
            grid.severities.len()
        )));
    }

    for (name, values) in [
        ("CPR", &grid.cprs),
        ("CDR", &grid.cdrs),
        ("severity", &grid.severities),
    ] {
        for &value in values {
            finstack_quant_core::validation::validate_f64_unit_interval(value, name)?;
        }
    }
    let affected_exposure = compute_affected_exposure(&deal)?;
    let disc = market.get_discount(deal.discount_curve_id.as_str())?;
    let mut cells = Vec::with_capacity(cell_count);
    for &cpr in &grid.cprs {
        for &cdr in &grid.cdrs {
            for &severity in &grid.severities {
                let mut scenario = deal.clone();
                scenario.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(cpr)?;
                scenario.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr)?;
                // Inherit the deal's recovery lag unless the grid overrides it.
                let lag = grid
                    .recovery_lag
                    .unwrap_or(deal.credit_model.recovery_spec.get_lag_months());
                scenario.credit_model.recovery_spec =
                    RecoveryModelSpec::constant(1.0 - severity, lag)?;

                let cashflows = (scenario).tranche_cashflows(tranche_id, market, as_of)?;
                let quote = super::quote::SettlementQuote::for_tranche(
                    &scenario,
                    as_of,
                    current_balance,
                    &cashflows,
                )?;
                let price = quote.clean_price(quote.model_dirty_for_deal(
                    &scenario,
                    &cashflows.cashflows,
                    disc.as_ref(),
                )?)?;
                let wal = calculate_tranche_wal(&cashflows, as_of)?;

                cells.push(ScenarioCell {
                    cpr,
                    cdr,
                    severity,
                    price,
                    wal,
                    writedown: cashflows.total_writedown.amount(),
                });
            }
        }
    }

    let table = ScenarioTable {
        tranche_id: tranche_id.to_string(),
        currency,
        affected_exposure,
        cells,
    };
    super::finite::ensure_scenario_table_finite(&table)?;
    Ok(table)
}

/// Measure what share of current pool balance is governed by deal-fallback
/// CPR, CDR, and recovery severity (versus asset-level overrides, defaulted
/// assets, NPL workouts, or instrument hazard curves).
fn compute_affected_exposure(deal: &StructuredCredit) -> Result<ScenarioExposureSummary> {
    let normalized = deal.pool.normalized(deal.closing_date)?;
    let mut total = 0.0_f64;
    let mut cpr_affected = 0.0_f64;
    let mut cdr_affected = 0.0_f64;
    let mut severity_affected = 0.0_f64;

    if let Some(instruments) = &deal.pool.instruments {
        for bond in &instruments.bonds {
            let bal = bond.notional.amount().max(0.0);
            total += bal;
            cpr_affected += bal;
            if bond.credit_curve_id.is_none() {
                cdr_affected += bal;
                severity_affected += bal;
            }
        }
        for loan in &instruments.term_loans {
            let bal = loan.notional_limit.amount().max(0.0);
            total += bal;
            cpr_affected += bal;
            if loan.credit_curve_id.is_none() {
                cdr_affected += bal;
                severity_affected += bal;
            }
        }
        for rev in &instruments.revolvers {
            let bal = rev.drawn.amount().max(0.0);
            total += bal;
            cpr_affected += bal;
            if rev.credit_curve_id.is_none() {
                cdr_affected += bal;
                severity_affected += bal;
            }
        }
    } else {
        for asset in &normalized.assets {
            let bal = asset.balance.amount().max(0.0);
            total += bal;
            if asset.defaulted || asset.liquidation.is_some() {
                continue;
            }
            if asset.smm_override.is_none() {
                cpr_affected += bal;
            }
            if asset.mdr_override.is_none() {
                cdr_affected += bal;
            }
            if asset.recovery_rate.is_none() {
                severity_affected += bal;
            }
        }
    }

    if total <= 0.0 {
        return Ok(ScenarioExposureSummary {
            total_pool_balance: 0.0,
            cpr_affected_fraction: 0.0,
            cdr_affected_fraction: 0.0,
            severity_affected_fraction: 0.0,
        });
    }
    Ok(ScenarioExposureSummary {
        total_pool_balance: total,
        cpr_affected_fraction: cpr_affected / total,
        cdr_affected_fraction: cdr_affected / total,
        severity_affected_fraction: severity_affected / total,
    })
}

#[cfg(test)]
mod scenario_guard_tests {
    use super::*;

    /// Oversized scenario grids are rejected before allocation / repricing.
    #[test]
    fn oversized_scenario_grid_is_rejected() {
        let deal = StructuredCredit::example().expect("example");
        let market = MarketContext::new();
        let as_of = deal.closing_date;

        let grid = ScenarioGrid {
            cprs: vec![0.05; 100],
            cdrs: vec![0.02; 100],
            severities: vec![0.4; 100],
            recovery_lag: None,
        };
        let err = tranche_scenario_table(&deal, "CLONOTES-A", &market, as_of, &grid)
            .expect_err("a 1,000,000-cell grid must be rejected");
        let msg = err.to_string();
        assert!(
            msg.contains("1000000") && msg.contains("cap"),
            "the error must state the requested cell count and the cap; got: {msg}"
        );
    }
    /// `recovery_lag` is the only `#[serde(default)]` field on [`ScenarioGrid`],
    /// which made it the one key whose misspelling changed recovery timing
    /// without any error: the typo was ignored and the deal's own lag silently
    /// applied. `deny_unknown_fields` converts that into a parse failure.
    #[test]
    fn typo_in_scenario_grid_recovery_lag_is_rejected() {
        let json = r#"{
            "cprs": [0.05],
            "cdrs": [0.02],
            "severities": [0.4],
            "recovery_leg": 0
        }"#;
        let err = serde_json::from_str::<ScenarioGrid>(json)
            .expect_err("a misspelled recovery_lag must not be silently ignored");
        let msg = err.to_string();
        assert!(
            msg.contains("recovery_leg"),
            "the error must name the offending key so the typo is findable; got: {msg}"
        );
    }

    /// The correctly spelled optional field must still be accepted, so the
    /// strictness above has not made a legitimate override unreachable.
    #[test]
    fn correctly_spelled_scenario_grid_recovery_lag_is_accepted() {
        let json = r#"{
            "cprs": [0.05],
            "cdrs": [0.02],
            "severities": [0.4],
            "recovery_lag": 3
        }"#;
        let grid: ScenarioGrid =
            serde_json::from_str(json).expect("a well-formed grid must still parse");
        assert_eq!(grid.recovery_lag, Some(3));
    }

    /// Omitting the optional field entirely remains valid and still means
    /// "use the deal's own recovery lag".
    #[test]
    fn scenario_grid_recovery_lag_remains_optional() {
        let json = r#"{"cprs": [0.05], "cdrs": [0.02], "severities": [0.4]}"#;
        let grid: ScenarioGrid =
            serde_json::from_str(json).expect("recovery_lag must stay optional");
        assert_eq!(grid.recovery_lag, None);
    }
}
