//! Typed table projections for credit models and their results.

use super::entity_recovery::EntityRecovery;
use super::lgd::{BetaRecovery, WorkoutLgd, WorkoutLgdResult};
use super::liability_management::{ExchangeOfferAnalysis, LeverageImpact, LmeAnalysis};
use super::lme_recovery::{LmeClaimChange, LmeRecovery};
use super::migration::{GeneratorMatrix, RatingScale, TransitionMatrix};
use super::pd::{MasterScale, MasterScaleResult};
use super::scoring::ScoringResult;
use super::{DynamicRecoverySpec, EndogenousHazardSpec, MertonModel, SimulatedPaths};
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use nalgebra::DMatrix;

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
        for row in rows {
            row.validate()?;
        }
        TableEnvelope::new(
            vec![
                TableColumn::nullable_string_values(
                    "grade",
                    rows.iter().map(|row| row.grade.clone()),
                ),
                TableColumn::try_nullable_i64(
                    "grade_index",
                    rows.iter().map(|row| row.grade_index),
                )?,
                TableColumn::nullable_finite_f64("input_pd", rows.iter().map(|row| row.input_pd)),
                TableColumn::nullable_finite_f64(
                    "central_pd",
                    rows.iter().map(|row| row.central_pd),
                ),
                TableColumn::nullable_string_values(
                    "scale_id",
                    rows.iter().map(|row| row.scale.snapshot().id.clone()),
                ),
                TableColumn::nullable_string_values(
                    "scale_version",
                    rows.iter().map(|row| row.scale.snapshot().version.clone()),
                ),
                TableColumn::nullable_string_values(
                    "probability_basis",
                    rows.iter()
                        .map(|row| row.scale.probability_basis().to_owned()),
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
                TableColumn::nullable_string_values(
                    "label",
                    rows.iter().map(|row| row.label.clone()),
                ),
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
            .map(|row| serde_label(&row.collateral_type()))
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::float64(
                    "id",
                    rows.iter()
                        .map(|row| f64::from(row.id()))
                        .collect::<Vec<_>>(),
                ),
                TableColumn::nullable_string_values("collateral_type", labels),
                TableColumn::nullable_finite_f64(
                    "book_value",
                    rows.iter().map(|row| row.book_value()),
                ),
                TableColumn::nullable_finite_f64("haircut", rows.iter().map(|row| row.haircut())),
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
                TableColumn::nullable_string_values("model", [specification_cell(self.model())?]),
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
                TableColumn::nullable_string_values(
                    "leverage_hazard_map",
                    [specification_cell(self.leverage_hazard_map())?],
                ),
            ],
            Default::default(),
        )
    }
}

impl EntityRecovery {
    /// Export one row per claim in input order, with the currency of its amounts
    /// and a decimal recovery rate that is null for a zero claim.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.claims;
        TableEnvelope::new(
            vec![
                TableColumn::nullable_string_values("id", rows.iter().map(|row| row.id.clone())),
                TableColumn::nullable_string_values(
                    "currency",
                    rows.iter().map(|row| row.amount.currency().to_string()),
                ),
                TableColumn::nullable_finite_f64(
                    "amount",
                    rows.iter().map(|row| row.amount.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "recovered",
                    rows.iter().map(|row| row.recovered.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "shortfall",
                    rows.iter().map(|row| row.shortfall.amount()),
                ),
                TableColumn::nullable_finite_f64(
                    "recovery_rate",
                    rows.iter().map(|row| row.recovery_rate),
                ),
            ],
            Default::default(),
        )
    }
}

impl LmeRecovery {
    /// Export one row per claim after the exercise, with what its holders held and
    /// recovered before and after. `original` is null for new debt.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.claims;
        let amounts = |name: &str, pick: fn(&LmeClaimChange) -> Money| {
            TableColumn::nullable_finite_f64(name, rows.iter().map(|row| pick(row).amount()))
        };
        TableEnvelope::new(
            vec![
                TableColumn::nullable_string_values("id", rows.iter().map(|row| row.id.clone())),
                TableColumn::nullable_string(
                    "original",
                    rows.iter().map(|row| row.original.clone()),
                ),
                TableColumn::nullable_string_values(
                    "currency",
                    rows.iter().map(|row| row.change.currency().to_string()),
                ),
                amounts("amount_before", |row| row.amount_before),
                amounts("amount_after", |row| row.amount_after),
                amounts("recovered_before", |row| row.recovered_before),
                amounts("recovered_after", |row| row.recovered_after),
                amounts("change", |row| row.change),
            ],
            Default::default(),
        )
    }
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
                TableColumn::nullable_string_values(
                    "barrier_type",
                    [specification_cell(self.barrier_type())?],
                ),
                TableColumn::nullable_string_values(
                    "dynamics",
                    [specification_cell(self.dynamics())?],
                ),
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
                    "currency",
                    TableColumnData::String(vec![self.pre_total_debt.currency().to_string()]),
                ),
                TableColumn::new(
                    "pre_total_debt",
                    TableColumnData::String(vec![
                        self.pre_total_debt.amount_decimal().normalize().to_string(),
                    ]),
                ),
                TableColumn::new(
                    "post_total_debt",
                    TableColumnData::String(vec![
                        self.post_total_debt
                            .amount_decimal()
                            .normalize()
                            .to_string(),
                    ]),
                ),
                TableColumn::float64("pre_leverage", [self.pre_leverage]),
                TableColumn::float64("post_leverage", [self.post_leverage]),
                TableColumn::float64("leverage_reduction", [self.leverage_reduction]),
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
        self.validate()?;
        let leverage = self.leverage_impact.as_ref();
        let text = |name: &str, value: Option<String>| {
            TableColumn::new(name, TableColumnData::NullableString(vec![value]))
        };
        let amount = |name: &str, value: Option<finstack_quant_core::money::Money>| {
            text(
                name,
                value.map(|v| v.amount_decimal().normalize().to_string()),
            )
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "lme_type",
                    TableColumnData::String(vec![serde_label(&self.lme_type)?]),
                ),
                TableColumn::new(
                    "currency",
                    TableColumnData::String(vec![self.cost.currency().to_string()]),
                ),
                amount("cost", Some(self.cost)),
                amount("participating_par", Some(self.participating_par)),
                amount("remaining_target_par", self.remaining_target_par),
                amount("notional_reduction", Some(self.notional_reduction)),
                amount("discount_capture", self.discount_capture),
                text(
                    "discount_capture_fraction",
                    self.discount_capture_fraction
                        .map(|v| v.normalize().to_string()),
                ),
                text(
                    "transfer_fraction",
                    self.transfer_fraction.map(|v| v.normalize().to_string()),
                ),
                amount("pre_total_debt", leverage.map(|l| l.pre_total_debt)),
                amount("post_total_debt", leverage.map(|l| l.post_total_debt)),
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
    /// Export the credit score, distress zone label, and optional model probability as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns an error if the distress zone label cannot be serialized or table validation fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let zone = self.zone.as_ref().map(serde_label).transpose()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "model",
                    TableColumnData::String(vec![serde_label(&self.model)?]),
                ),
                TableColumn::float64("score", [self.score]),
                TableColumn::new("zone", TableColumnData::NullableString(vec![zone])),
                TableColumn::new(
                    "model_probability",
                    TableColumnData::NullableFloat64(vec![self.model_probability]),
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
                TableColumn::float64("time", time_col),
                TableColumn::float64("asset_value", self.asset_values.clone()),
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
                TableColumn::float64("mean", [self.mean()]),
                TableColumn::float64("std_dev", [self.std_dev()]),
                TableColumn::float64("alpha", [self.alpha()]),
                TableColumn::float64("beta_param", [self.beta_param()]),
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
                TableColumn::float64("signed_proceeds", [self.signed_proceeds]),
                TableColumn::float64("net_recovery", [self.net_recovery]),
                TableColumn::float64("lgd", [self.lgd]),
                TableColumn::float64("recovery_rate", [self.recovery_rate]),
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
        columns.push(TableColumn::float64(label, values));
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
        assert_eq!(empty.get_row_count(), 0);
        assert_eq!(
            empty.get_columns(),
            [
                TableColumn::new("grade", TableColumnData::NullableString(vec![])),
                TableColumn::new("grade_index", TableColumnData::NullableInt64(vec![])),
                TableColumn::new("input_pd", TableColumnData::NullableFloat64(vec![])),
                TableColumn::new("central_pd", TableColumnData::NullableFloat64(vec![])),
                TableColumn::new("scale_id", TableColumnData::NullableString(vec![])),
                TableColumn::new("scale_version", TableColumnData::NullableString(vec![])),
                TableColumn::new("probability_basis", TableColumnData::NullableString(vec![])),
            ]
        );
        let scale: MasterScale =
            serde_json::from_str(include_str!("../../tests/data/pd_scale.json")).unwrap();
        let mut mapped = scale.map_pd(0.02, "corporate_1y_default_ttc")?;
        mapped.input_pd = f64::NAN;
        assert!(mapped.to_table().is_err());
        Ok(())
    }

    #[test]
    fn credit_tables_keep_specification_text_cells() -> Result<()> {
        let constant = DynamicRecoverySpec::constant(0.4)?.to_table()?;
        assert_eq!(
            constant.get_columns()[2].data,
            TableColumnData::NullableString(vec![Some("constant".into())]),
        );
        let decline = DynamicRecoverySpec::linear_decline(0.4, 100.0, 0.5, 0.1)?.to_table()?;
        assert_eq!(
            decline.get_columns()[2].data,
            TableColumnData::NullableString(vec![Some(
                r#"{"linear_decline":{"floor":0.1,"sensitivity":0.5}}"#.into()
            )]),
        );
        let hazard = EndogenousHazardSpec::tabular(vec![2.0, 6.0], vec![0.01, 0.05])?.to_table()?;
        assert_eq!(
            hazard.get_columns()[2].data,
            TableColumnData::NullableString(vec![Some(
                r#"{"tabular":{"hazard_points":[0.01,0.05],"leverage_points":[2.0,6.0]}}"#.into()
            )]),
        );
        Ok(())
    }
}
