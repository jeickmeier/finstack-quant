//! Columnar [`TableEnvelope`] exports for factor and position risk decomposition types.

use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

use super::budget::{PositionBudgetEntry, RiskBudgetResult};
use super::position::engine::{PositionEsContribution, PositionVarContribution};
use super::types::{
    FactorContribution, PositionFactorContribution, PositionResidualContribution,
    ResidualContributionSource, RiskDecomposition,
};

fn residual_source_parts(source: &ResidualContributionSource) -> (&'static str, Option<&str>) {
    match source {
        ResidualContributionSource::FromCreditModel { issuer_id } => {
            ("from_credit_model", Some(issuer_id.as_str()))
        }
        ResidualContributionSource::Other => ("other", None),
    }
}

impl FactorContribution {
    /// Export a single factor contribution as a one-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::table_from_rows(std::slice::from_ref(self))
    }

    /// Export factor contributions in slice order as a [`TableEnvelope`].
    ///
    /// Columns are `factor_id`, `absolute_risk`, `relative_risk`, `marginal_risk` and `variance_contribution`, `variance_derivative`.
    ///
    /// # Arguments
    ///
    /// * `rows` - Factor risk contributions to export; an empty slice yields an empty table with full schema.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn table_from_rows(rows: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "factor_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|c| c.factor_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "absolute_risk",
                    TableColumnData::Float64(rows.iter().map(|c| c.absolute_risk).collect()),
                ),
                TableColumn::new(
                    "relative_risk",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|c| c.relative_risk).collect(),
                    ),
                ),
                TableColumn::new(
                    "marginal_risk",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|c| c.marginal_risk).collect(),
                    ),
                ),
                TableColumn::new(
                    "variance_contribution",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|c| c.variance_contribution.as_f64())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "variance_derivative",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|c| c.variance_derivative.as_f64())
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl PositionFactorContribution {
    /// Export a single position-factor contribution as a one-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::table_from_rows(std::slice::from_ref(self))
    }

    /// Export position-factor contributions in slice order as a [`TableEnvelope`].
    ///
    /// Columns are `position_id`, `factor_id`, `risk_contribution` and `variance_contribution`.
    ///
    /// # Arguments
    ///
    /// * `rows` - Position-factor risk contributions to export; an empty slice retains the schema.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn table_from_rows(rows: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|c| c.position_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "factor_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|c| c.factor_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "risk_contribution",
                    TableColumnData::Float64(rows.iter().map(|c| c.risk_contribution).collect()),
                ),
                TableColumn::new(
                    "variance_contribution",
                    TableColumnData::NullableFloat64(
                        rows.iter()
                            .map(|c| c.variance_contribution.as_f64())
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl PositionResidualContribution {
    /// Export a single position residual contribution as a one-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::table_from_rows(std::slice::from_ref(self))
    }

    /// Export position residual contributions in slice order as a [`TableEnvelope`].
    ///
    /// Columns are `position_id`, `residual_variance`, `source_kind`, nullable `source_issuer_id` and signed `risk_contribution`.
    ///
    /// # Arguments
    ///
    /// * `rows` - Position residual contributions to export; an empty slice retains the schema.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn table_from_rows(rows: &[Self]) -> Result<TableEnvelope> {
        let (source_kinds, source_issuer_ids): (Vec<String>, Vec<Option<String>>) = rows
            .iter()
            .map(|c| {
                let (kind, issuer) = residual_source_parts(&c.source);
                (kind.to_owned(), issuer.map(str::to_owned))
            })
            .unzip();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|c| c.position_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "residual_variance",
                    TableColumnData::Float64(rows.iter().map(|c| c.residual_variance).collect()),
                ),
                TableColumn::new("source_kind", TableColumnData::String(source_kinds)),
                TableColumn::new(
                    "source_issuer_id",
                    TableColumnData::NullableString(source_issuer_ids),
                ),
                TableColumn::new(
                    "risk_contribution",
                    TableColumnData::Float64(rows.iter().map(|c| c.risk_contribution).collect()),
                ),
            ],
            Default::default(),
        )
    }
}

impl RiskDecomposition {
    /// Export factor-level risk contributions as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_factor_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        FactorContribution::table_from_rows(&self.factor_contributions)
    }

    /// Export position-by-factor risk contributions as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_position_factor_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        PositionFactorContribution::table_from_rows(&self.position_factor_contributions)
    }

    /// Export per-position residual risk contributions as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_position_residual_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        PositionResidualContribution::table_from_rows(&self.position_residual_contributions)
    }
}

// A standalone projection has no portfolio total. Check the invariants
// available on the row itself. Full report export also verifies magnitude,
// method, portfolio closure and ordered IDs.
fn check_loss_row(
    id: &str,
    component: f64,
    share: Option<f64>,
    marginal: Option<f64>,
) -> Result<()> {
    if id.trim().is_empty()
        || !component.is_finite()
        || marginal.is_some_and(|x| !x.is_finite())
        || !match share {
            None => component == 0. && marginal.is_none(),
            Some(s) if component == 0. => s == 0.,
            Some(s) => {
                s.is_finite() && s != 0. && s.is_sign_negative() != component.is_sign_negative()
            }
        }
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid signed position risk row".into(),
        ));
    }
    Ok(())
}

impl PositionVarContribution {
    /// Export this position VaR contribution as a one-row [`TableEnvelope`].
    ///
    /// Columns are `position_id`, `component_var`, `relative_var`, nullable
    /// `marginal_var`, and nullable `incremental_var`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid position, component or signed share,
    /// nonfinite values or inconsistent table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        check_loss_row(
            &self.position_id,
            self.component_var,
            self.relative_var,
            self.marginal_var,
        )?;
        if self.incremental_var.is_some_and(|x| !x.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "nonfinite removal VaR".into(),
            ));
        }
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(vec![self.position_id.as_str().to_owned()]),
                ),
                TableColumn::new(
                    "component_var",
                    TableColumnData::Float64(vec![self.component_var]),
                ),
                TableColumn::new(
                    "relative_var",
                    TableColumnData::NullableFloat64(vec![self.relative_var]),
                ),
                TableColumn::new(
                    "marginal_var",
                    TableColumnData::NullableFloat64(vec![self.marginal_var]),
                ),
                TableColumn::new(
                    "incremental_var",
                    TableColumnData::NullableFloat64(vec![self.incremental_var]),
                ),
            ],
            Default::default(),
        )
    }
}

impl PositionEsContribution {
    /// Export this position ES contribution as a one-row [`TableEnvelope`].
    ///
    /// Columns are `position_id`, `component_es`, `relative_es`, and nullable `marginal_es`.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid position, component or signed share,
    /// nonfinite values or inconsistent table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        check_loss_row(
            &self.position_id,
            self.component_es,
            self.relative_es,
            self.marginal_es,
        )?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(vec![self.position_id.as_str().to_owned()]),
                ),
                TableColumn::new(
                    "component_es",
                    TableColumnData::Float64(vec![self.component_es]),
                ),
                TableColumn::new(
                    "relative_es",
                    TableColumnData::NullableFloat64(vec![self.relative_es]),
                ),
                TableColumn::new(
                    "marginal_es",
                    TableColumnData::NullableFloat64(vec![self.marginal_es]),
                ),
            ],
            Default::default(),
        )
    }
}

impl PositionBudgetEntry {
    /// Export a single risk-budget entry as a one-row [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Rejects inconsistent budget rows or invalid table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::table_from_rows(std::slice::from_ref(self))
    }

    /// Export risk-budget entries in slice order as a [`TableEnvelope`].
    ///
    /// Columns are `position_id`, `actual_component_var`, `target_var_share`, `target_component_var`,
    /// `utilization`, `excess` and `breach` (utilization above the budget's
    /// threshold). `actual_component_var` keeps the
    /// decomposition's sign (losses negative); `target_component_var` is the
    /// nonnegative budget level; `utilization` and `excess` compare them on the
    /// consuming side, so an equity sleeve at -2.18m against a 1.44m target
    /// reads utilization 1.51 and excess 0.73m.
    ///
    /// # Arguments
    ///
    /// * `rows` - Position risk-budget entries to export; an empty slice retains the schema.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent budget rows or invalid table columns.
    pub fn table_from_rows(rows: &[Self]) -> Result<TableEnvelope> {
        rows.iter().try_for_each(PositionBudgetEntry::validate)?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(
                        rows.iter()
                            .map(|e| e.position_id.as_str().to_owned())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "actual_component_var",
                    TableColumnData::Float64(rows.iter().map(|e| e.actual_component_var).collect()),
                ),
                TableColumn::new(
                    "target_var_share",
                    TableColumnData::Float64(rows.iter().map(|e| e.target_var_share).collect()),
                ),
                TableColumn::new(
                    "target_component_var",
                    TableColumnData::Float64(rows.iter().map(|e| e.target_component_var).collect()),
                ),
                TableColumn::new(
                    "utilization",
                    TableColumnData::Float64(rows.iter().map(|e| e.utilization).collect()),
                ),
                TableColumn::new(
                    "excess",
                    TableColumnData::Float64(rows.iter().map(|e| e.excess).collect()),
                ),
                TableColumn::new(
                    "breach",
                    TableColumnData::Boolean(rows.iter().map(|e| e.breach).collect()),
                ),
            ],
            Default::default(),
        )
    }
}

impl RiskBudgetResult {
    /// Export per-position risk budget utilization rows as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Rejects invalid signed amounts, target shares, utilization, alerts or table columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        PositionBudgetEntry::table_from_rows(&self.positions)
    }
}
