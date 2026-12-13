//! Typed table projections for credit models and their results.

use super::lgd::{BetaRecovery, WorkoutLgd, WorkoutLgdResult};
use super::liability_management::{ExchangeOfferAnalysis, LeverageImpact, LmeAnalysis};
use super::migration::{GeneratorMatrix, RatingScale, TransitionMatrix};
use super::pd::{MasterScale, MasterScaleResult};
use super::recovery_waterfall::{RecoveryAllocation, RecoveryWaterfallResult};
use super::scoring::ScoringResult;
use super::{DynamicRecoverySpec, EndogenousHazardSpec, MertonModel, SimulatedPaths};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

fn strings(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableString(values.into_iter().map(Some).collect()),
    )
}

// These UTF-8 columns carry variant labels or, for parameterized variants,
// the full compact JSON specification as a single cell value.
fn specification_cell(value: &impl serde::Serialize) -> Result<String> {
    let value = serde_json::to_value(value).map_err(|error| Error::Internal(error.to_string()))?;
    Ok(match value {
        serde_json::Value::String(label) => label,
        specification => specification.to_string(),
    })
}

impl MasterScaleResult {
    /// Export this PD mapping as a single row with its assigned grade and PDs.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the grade index cannot fit in signed 64 bits.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::table_from_rows(std::slice::from_ref(self))
    }

    /// Export PD mappings in input order, with decimal PDs and zero-based grade indices.
    ///
    /// # Arguments
    ///
    /// * `rows` - Previously mapped PDs, in export order. An empty slice keeps the column schema.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a grade index cannot fit in signed 64 bits.
    pub fn table_from_rows(rows: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                strings("grade", rows.iter().map(|row| row.grade.clone())),
                TableColumn::try_nullable_i64(
                    "grade_index",
                    rows.iter().map(|row| row.grade_index),
                )?,
                TableColumn::nullable_finite_f64("input_pd", rows.iter().map(|row| row.input_pd)),
                TableColumn::nullable_finite_f64(
                    "central_pd",
                    rows.iter().map(|row| row.central_pd),
                ),
            ],
            Default::default(),
        )
    }
}

impl MasterScale {
    /// Export ordered rating labels, inclusive upper PDs and central PDs as decimal fractions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = self.grades();
        TableEnvelope::new(
            vec![
                strings("label", rows.iter().map(|row| row.label.clone())),
                TableColumn::nullable_finite_f64("upper_pd", rows.iter().map(|row| row.upper_pd)),
                TableColumn::nullable_finite_f64(
                    "central_pd",
                    rows.iter().map(|row| row.central_pd),
                ),
            ],
            Default::default(),
        )
    }
}

impl WorkoutLgd {
    /// Export collateral classes, book values in exposure units, and decimal haircut fractions.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = self.collateral();
        let labels = rows
            .iter()
            .map(|row| serde_label(&row.collateral_type))
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                strings("collateral_type", labels),
                TableColumn::nullable_finite_f64(
                    "book_value",
                    rows.iter().map(|row| row.book_value),
                ),
                TableColumn::nullable_finite_f64("haircut", rows.iter().map(|row| row.haircut)),
            ],
            Default::default(),
        )
    }
}

impl DynamicRecoverySpec {
    /// Export the reference recovery fraction, reference notional and model specification.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::nullable_finite_f64("base_recovery", [self.base_recovery()]),
                TableColumn::nullable_finite_f64("base_notional", [self.base_notional()]),
                strings("model", [specification_cell(self.model())?]),
            ],
            Default::default(),
        )
    }
}

impl EndogenousHazardSpec {
    /// Export the reference hazard rate, reference leverage ratio and hazard mapping specification.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::nullable_finite_f64("base_hazard_rate", [self.base_hazard_rate()]),
                TableColumn::nullable_finite_f64("base_leverage", [self.base_leverage()]),
                strings(
                    "leverage_hazard_map",
                    [specification_cell(self.leverage_hazard_map())?],
                ),
            ],
            Default::default(),
        )
    }
}

impl RecoveryAllocation {
    /// Export this allocation as one row of claim amounts and decimal recovery rates.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        allocation_table(std::slice::from_ref(self))
    }
}

impl RecoveryWaterfallResult {
    /// Export per-claim allocations ordered by priority, then input order within each priority.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        allocation_table(&self.allocations)
    }
}

fn allocation_table(rows: &[RecoveryAllocation]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            strings("id", rows.iter().map(|row| row.id.clone())),
            strings("seniority", rows.iter().map(|row| row.seniority.clone())),
            TableColumn::new(
                "priority",
                TableColumnData::NullableInt64(
                    rows.iter()
                        .map(|row| Some(i64::from(row.priority)))
                        .collect(),
                ),
            ),
            TableColumn::nullable_finite_f64("total_claim", rows.iter().map(|row| row.total_claim)),
            TableColumn::nullable_finite_f64(
                "collateral_recovery",
                rows.iter().map(|row| row.collateral_recovery),
            ),
            TableColumn::nullable_finite_f64(
                "general_recovery",
                rows.iter().map(|row| row.general_recovery),
            ),
            TableColumn::nullable_finite_f64(
                "total_recovery",
                rows.iter().map(|row| row.total_recovery),
            ),
            TableColumn::nullable_finite_f64(
                "recovery_rate",
                rows.iter().map(|row| row.recovery_rate),
            ),
            TableColumn::nullable_finite_f64("deficiency", rows.iter().map(|row| row.deficiency)),
        ],
        Default::default(),
    )
}

impl MertonModel {
    /// Export firm asset and barrier values, decimal rates and volatility, and process specifications.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::nullable_finite_f64("asset_value", [self.asset_value()]),
                TableColumn::nullable_finite_f64("asset_vol", [self.asset_vol()]),
                TableColumn::nullable_finite_f64("debt_barrier", [self.debt_barrier()]),
                TableColumn::nullable_finite_f64("risk_free_rate", [self.risk_free_rate()]),
                TableColumn::nullable_finite_f64("payout_rate", [self.payout_rate()]),
                strings("barrier_type", [specification_cell(self.barrier_type())?]),
                strings("dynamics", [specification_cell(self.dynamics())?]),
            ],
            Default::default(),
        )
    }
}

impl ExchangeOfferAnalysis {
    /// Export one comparison with exact decimal amount strings and a common currency.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid exchange label or table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let offer = &self.offer;
        let text = |name: &str, value: String| {
            TableColumn::new(name, TableColumnData::String(vec![value]))
        };
        let amount = |name: &str, value: finstack_quant_core::money::Money| {
            text(name, value.amount_decimal().to_string())
        };
        TableEnvelope::new(
            vec![
                text("position_id", offer.position_id.clone()),
                TableColumn::new(
                    "valuation_date",
                    TableColumnData::Date(vec![offer.valuation_date]),
                ),
                text("exchange_type", serde_label(&offer.exchange_type)?),
                text("currency", offer.holdout_pv.currency().to_string()),
                amount("holdout_pv", offer.holdout_pv),
                amount("replacement_claims_pv", offer.replacement_claims_pv),
                amount("tender_cash_pv", offer.tender_cash_pv),
                amount("equity_pv", offer.equity_pv),
                amount("minimum_gain", offer.minimum_gain),
                TableColumn::new(
                    "old_par",
                    TableColumnData::NullableString(vec![
                        offer.old_par.map(|v| v.amount_decimal().to_string()),
                    ]),
                ),
                amount("tender_pv", self.tender_pv),
                amount("pv_gain", self.pv_gain),
                amount("breakeven_holdout_pv", self.breakeven_holdout_pv),
                TableColumn::new(
                    "tender_pv_per_old_par",
                    TableColumnData::NullableFloat64(vec![self.tender_pv_per_old_par]),
                ),
                TableColumn::new(
                    "clears_hurdle",
                    TableColumnData::Boolean(vec![self.clears_hurdle]),
                ),
            ],
            Default::default(),
        )
    }
}

impl LeverageImpact {
    /// Export pre/post total debt, leverage multiples, and leverage reduction as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "pre_total_debt",
                    TableColumnData::Float64(vec![self.pre_total_debt]),
                ),
                TableColumn::new(
                    "post_total_debt",
                    TableColumnData::Float64(vec![self.post_total_debt]),
                ),
                TableColumn::new(
                    "pre_leverage",
                    TableColumnData::Float64(vec![self.pre_leverage]),
                ),
                TableColumn::new(
                    "post_leverage",
                    TableColumnData::Float64(vec![self.post_leverage]),
                ),
                TableColumn::new(
                    "leverage_reduction",
                    TableColumnData::Float64(vec![self.leverage_reduction]),
                ),
            ],
            Default::default(),
        )
    }
}

impl LmeAnalysis {
    /// Export liability management exercise economics and optional leverage impact as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns an error if the exercise type label cannot be serialized or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let lme_type = serde_label(&self.lme_type)?;
        let leverage = self.leverage_impact.as_ref();
        TableEnvelope::new(
            vec![
                TableColumn::new("lme_type", TableColumnData::String(vec![lme_type])),
                TableColumn::new("cost", TableColumnData::Float64(vec![self.cost])),
                TableColumn::new(
                    "notional_reduction",
                    TableColumnData::Float64(vec![self.notional_reduction]),
                ),
                TableColumn::new(
                    "discount_capture",
                    TableColumnData::Float64(vec![self.discount_capture]),
                ),
                TableColumn::new(
                    "discount_capture_fraction",
                    TableColumnData::NullableFloat64(vec![self.discount_capture_fraction]),
                ),
                TableColumn::new(
                    "remaining_holder_impact_fraction",
                    TableColumnData::Float64(vec![self.remaining_holder_impact_fraction]),
                ),
                TableColumn::new(
                    "pre_total_debt",
                    TableColumnData::NullableFloat64(vec![leverage.map(|l| l.pre_total_debt)]),
                ),
                TableColumn::new(
                    "post_total_debt",
                    TableColumnData::NullableFloat64(vec![leverage.map(|l| l.post_total_debt)]),
                ),
                TableColumn::new(
                    "pre_leverage",
                    TableColumnData::NullableFloat64(vec![leverage.map(|l| l.pre_leverage)]),
                ),
                TableColumn::new(
                    "post_leverage",
                    TableColumnData::NullableFloat64(vec![leverage.map(|l| l.post_leverage)]),
                ),
                TableColumn::new(
                    "leverage_reduction",
                    TableColumnData::NullableFloat64(vec![leverage.map(|l| l.leverage_reduction)]),
                ),
            ],
            Default::default(),
        )
    }
}

impl ScoringResult {
    /// Export the credit score, distress zone label, and optional implied PD as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns an error if the distress zone label cannot be serialized or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let zone = serde_label(&self.zone)?;
        TableEnvelope::new(
            vec![
                TableColumn::new("model", TableColumnData::String(vec![self.model.clone()])),
                TableColumn::new("score", TableColumnData::Float64(vec![self.score])),
                TableColumn::new("zone", TableColumnData::String(vec![zone])),
                TableColumn::new(
                    "implied_pd",
                    TableColumnData::NullableFloat64(vec![self.implied_pd]),
                ),
            ],
            Default::default(),
        )
    }
}

impl SimulatedPaths {
    /// Export simulated asset paths as a long-format table (`path`, `time`, `asset_value`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if a path index overflows `i64` or dimensions disagree.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let per_path = self.values_per_path();
        let n = self.num_paths * per_path;
        let mut path_col = Vec::with_capacity(n);
        let mut time_col = Vec::with_capacity(n);
        for p in 0..self.num_paths {
            let p_i64 = i64::try_from(p)
                .map_err(|e| Error::Validation(format!("path index overflow: {e}")))?;
            for &time in &self.times {
                path_col.push(p_i64);
                time_col.push(time);
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("path", TableColumnData::Int64(path_col)),
                TableColumn::new("time", TableColumnData::Float64(time_col)),
                TableColumn::new(
                    "asset_value",
                    TableColumnData::Float64(self.asset_values.clone()),
                ),
            ],
            Default::default(),
        )
    }
}

impl BetaRecovery {
    /// Export distribution moments and Beta shape parameters as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("mean", TableColumnData::Float64(vec![self.mean()])),
                TableColumn::new("std_dev", TableColumnData::Float64(vec![self.std_dev()])),
                TableColumn::new("alpha", TableColumnData::Float64(vec![self.alpha()])),
                TableColumn::new(
                    "beta_param",
                    TableColumnData::Float64(vec![self.beta_param()]),
                ),
            ],
            Default::default(),
        )
    }
}

impl WorkoutLgdResult {
    /// Export workout net recovery, LGD, and recovery rate as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "net_recovery",
                    TableColumnData::Float64(vec![self.net_recovery]),
                ),
                TableColumn::new("lgd", TableColumnData::Float64(vec![self.lgd])),
                TableColumn::new(
                    "recovery_rate",
                    TableColumnData::Float64(vec![self.recovery_rate]),
                ),
            ],
            Default::default(),
        )
    }
}

fn labelled_square_table(scale: &RatingScale, data: &DMatrix<f64>) -> Result<TableEnvelope> {
    let labels = scale.labels().to_vec();
    let mut columns = Vec::with_capacity(labels.len() + 1);
    columns.push(TableColumn::new(
        "from_state",
        TableColumnData::String(labels.clone()),
    ));
    for (col, label) in labels.into_iter().enumerate() {
        let values: Vec<f64> = (0..data.nrows()).map(|row| data[(row, col)]).collect();
        columns.push(TableColumn::new(label, TableColumnData::Float64(values)));
    }
    TableEnvelope::new(columns, Default::default())
}

impl TransitionMatrix {
    /// Export transition probabilities as a labelled square table (`from_state` + destination columns).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        labelled_square_table(self.scale(), self.as_matrix())
    }
}

impl GeneratorMatrix {
    /// Export transition intensities as a labelled square table (`from_state` + destination columns).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        labelled_square_table(self.scale(), self.as_matrix())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credit_tables_keep_empty_schema_and_missing_float_values() -> Result<()> {
        let empty = MasterScaleResult::table_from_rows(&[])?;
        assert_eq!(empty.row_count, 0);
        assert_eq!(
            empty.columns,
            [
                TableColumn::new("grade", TableColumnData::NullableString(vec![])),
                TableColumn::new("grade_index", TableColumnData::NullableInt64(vec![])),
                TableColumn::new("input_pd", TableColumnData::NullableFloat64(vec![])),
                TableColumn::new("central_pd", TableColumnData::NullableFloat64(vec![])),
            ]
        );
        let mapped = MasterScaleResult {
            grade: "BB".into(),
            grade_index: 0,
            input_pd: f64::NAN,
            central_pd: 0.02,
        }
        .to_table()?;
        assert_eq!(
            mapped.columns[2].data,
            TableColumnData::NullableFloat64(vec![None])
        );
        assert_eq!(
            mapped.columns[3].data,
            TableColumnData::NullableFloat64(vec![Some(0.02)])
        );
        Ok(())
    }

    #[test]
    fn credit_tables_keep_specification_text_cells() -> Result<()> {
        let constant = DynamicRecoverySpec::constant(0.4)?.to_table()?;
        assert_eq!(
            constant.columns[2].data,
            TableColumnData::NullableString(vec![Some("constant".into())]),
        );
        let decline = DynamicRecoverySpec::linear_decline(0.4, 100.0, 0.5, 0.1)?.to_table()?;
        assert_eq!(
            decline.columns[2].data,
            TableColumnData::NullableString(vec![Some(
                r#"{"linear_decline":{"floor":0.1,"sensitivity":0.5}}"#.into()
            )]),
        );
        let hazard = EndogenousHazardSpec::tabular(vec![2.0, 6.0], vec![0.01, 0.05])?.to_table()?;
        assert_eq!(
            hazard.columns[2].data,
            TableColumnData::NullableString(vec![Some(
                r#"{"tabular":{"hazard_points":[0.01,0.05],"leverage_points":[2.0,6.0]}}"#.into()
            )]),
        );
        Ok(())
    }
}
