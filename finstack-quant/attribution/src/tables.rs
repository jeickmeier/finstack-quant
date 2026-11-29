//! Typed column projections for attribution results.

use crate::long_rows::{
    LongDetailRow, pnl_attribution_carry_rows, pnl_attribution_credit_factor_rows,
    pnl_attribution_long_rows, pnl_attribution_sensitivity_step_rows,
    pnl_attribution_waterfall_step_rows, pnl_attribution_wide_row,
};
use crate::{PnlAttribution, ReturnContributionResult};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

// The table schemas are nullable even when a row field is always present.
// Non-finite amounts that serialized as null before keep the same table value.
fn optional_text<'a, R>(
    rows: &'a [R],
    name: &str,
    value: impl Fn(&'a R) -> Option<&'a str>,
) -> TableColumn {
    let values = rows
        .iter()
        .map(|row| value(row).map(str::to_owned))
        .collect();
    TableColumn::new(name, TableColumnData::NullableString(values))
}

fn text<'a, R>(rows: &'a [R], name: &str, value: impl Fn(&'a R) -> &'a str) -> TableColumn {
    optional_text(rows, name, |row| Some(value(row)))
}

fn optional_amount<R>(rows: &[R], name: &str, value: impl Fn(&R) -> Option<f64>) -> TableColumn {
    let values = rows
        .iter()
        .map(|row| value(row).filter(|value| value.is_finite()))
        .collect();
    TableColumn::new(name, TableColumnData::NullableFloat64(values))
}

fn amount<R>(rows: &[R], name: &str, value: impl Fn(&R) -> f64) -> TableColumn {
    optional_amount(rows, name, |row| Some(value(row)))
}

fn count<R>(rows: &[R], name: &str, value: impl Fn(&R) -> usize) -> Result<TableColumn> {
    let values = rows
        .iter()
        .map(|row| {
            let value = value(row);
            i64::try_from(value).map(Some).map_err(|_| {
                Error::Validation(format!(
                    "column '{name}' expected int64 or null, got {value}"
                ))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(TableColumn::new(
        name,
        TableColumnData::NullableInt64(values),
    ))
}

fn flag<R>(rows: &[R], name: &str, value: impl Fn(&R) -> bool) -> TableColumn {
    let values = rows.iter().map(|row| Some(value(row))).collect();
    TableColumn::new(name, TableColumnData::NullableBoolean(values))
}

fn detail_table(rows: &[LongDetailRow]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            text(rows, "kind", |row| row.kind),
            text(rows, "factor", |row| row.factor),
            text(rows, "sub", |row| row.sub),
            text(rows, "key_a", |row| &row.key_a),
            optional_text(rows, "key_b", |row| row.key_b.as_deref()),
            amount(rows, "amount", |row| row.amount),
            text(rows, "currency", |row| &row.currency),
        ],
        Default::default(),
    )
}

impl PnlAttribution {
    /// Export one wide row with aggregate factor P&L amounts and report metadata.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent currencies or a repricing
    /// count that exceeds the signed 64-bit table column range.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::compare([self])
    }

    /// Export the wide aggregate rows for several attributions.
    ///
    /// # Arguments
    ///
    /// * `attributions` - Results in the intended row order. Each result
    ///   contributes one row labeled with its own currency. An empty input
    ///   produces the same typed columns with zero rows.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent currencies within a result
    /// or a repricing count that exceeds the signed 64-bit table column range.
    pub fn compare<'a>(attributions: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let rows = attributions
            .into_iter()
            .map(pnl_attribution_wide_row)
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                text(&rows, "instrument_id", |row| &row.instrument_id),
                text(&rows, "method", |row| &row.method),
                text(&rows, "t0", |row| &row.t0),
                text(&rows, "t1", |row| &row.t1),
                text(&rows, "currency", |row| &row.currency),
                amount(&rows, "total_pnl", |row| row.total_pnl),
                optional_amount(&rows, "mark_to_market_pnl", |row| row.mark_to_market_pnl),
                optional_amount(&rows, "pv_t0", |row| row.pv_t0),
                optional_amount(&rows, "pv_t1", |row| row.pv_t1),
                amount(&rows, "carry", |row| row.carry),
                amount(&rows, "rates_curves_pnl", |row| row.rates_curves_pnl),
                amount(&rows, "credit_curves_pnl", |row| row.credit_curves_pnl),
                amount(&rows, "inflation_curves_pnl", |row| {
                    row.inflation_curves_pnl
                }),
                amount(&rows, "correlations_pnl", |row| row.correlations_pnl),
                amount(&rows, "fx_pnl", |row| row.fx_pnl),
                amount(&rows, "fx_translation_pnl", |row| row.fx_translation_pnl),
                amount(&rows, "vol_pnl", |row| row.vol_pnl),
                amount(&rows, "cross_factor_pnl", |row| row.cross_factor_pnl),
                amount(&rows, "model_params_pnl", |row| row.model_params_pnl),
                amount(&rows, "market_scalars_pnl", |row| row.market_scalars_pnl),
                amount(&rows, "residual", |row| row.residual),
                amount(&rows, "residual_pct", |row| row.residual_pct),
                count(&rows, "num_repricings", |row| row.num_repricings)?,
                flag(&rows, "result_invalid", |row| row.result_invalid),
            ],
            Default::default(),
        )
    }

    /// Export one long-format row per populated detail item in factor order.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the detail columns cannot form a table.
    pub fn to_long_table(&self) -> Result<TableEnvelope> {
        detail_table(&pnl_attribution_long_rows(self))
    }

    /// Export the applied waterfall steps with their running PVs and P&L.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a step index exceeds the signed 64-bit
    /// table column range.
    pub fn to_waterfall_steps_table(&self) -> Result<TableEnvelope> {
        let rows = pnl_attribution_waterfall_step_rows(self);
        TableEnvelope::new(
            vec![
                count(&rows, "step_index", |row| row.step_index)?,
                text(&rows, "factor", |row| row.factor),
                amount(&rows, "pv_before", |row| row.pv_before),
                amount(&rows, "pv_after", |row| row.pv_after),
                amount(&rows, "step_pnl", |row| row.step_pnl),
                text(&rows, "currency", |row| &row.currency),
            ],
            Default::default(),
        )
    }

    /// Export the sensitivity factor steps and any nested key-rate buckets.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a step index exceeds the signed 64-bit
    /// table column range.
    pub fn to_sensitivity_steps_table(&self) -> Result<TableEnvelope> {
        let rows = pnl_attribution_sensitivity_step_rows(self);
        TableEnvelope::new(
            vec![
                count(&rows, "step_index", |row| row.step_index)?,
                text(&rows, "factor", |row| &row.factor),
                optional_amount(&rows, "tenor_years", |row| row.tenor_years),
                optional_text(&rows, "move_unit", |row| row.move_unit),
                optional_amount(&rows, "sensitivity", |row| row.sensitivity),
                optional_amount(&rows, "market_move", |row| row.market_move),
                optional_amount(&rows, "explained_pnl", |row| row.explained_pnl),
                optional_amount(&rows, "gamma_pnl", |row| row.gamma_pnl),
                optional_amount(&rows, "repriced_pv", |row| row.repriced_pv),
                text(&rows, "currency", |row| &row.currency),
            ],
            Default::default(),
        )
    }

    /// Export the carry components in the shared long-format detail schema.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the detail columns cannot form a table.
    pub fn to_carry_detail_table(&self) -> Result<TableEnvelope> {
        detail_table(&pnl_attribution_carry_rows(self))
    }

    /// Export the credit factor hierarchy in the shared long-format detail schema.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the detail columns cannot form a table.
    pub fn to_credit_factor_table(&self) -> Result<TableEnvelope> {
        detail_table(&pnl_attribution_credit_factor_rows(self))
    }
}

impl ReturnContributionResult {
    /// Export one row per instrument with its weight, return and contribution.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the instrument columns cannot form a table.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.instrument_contribution;
        TableEnvelope::new(
            vec![
                text(rows, "id", |row| &row.id),
                amount(rows, "weight", |row| row.weight),
                amount(rows, "return", |row| row.period_return),
                amount(rows, "contribution", |row| row.contribution),
                optional_amount(rows, "active_contribution", |row| row.active_contribution),
            ],
            Default::default(),
        )
    }

    /// Export one row per factor with its exposure, return and contribution.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the factor columns cannot form a table.
    pub fn to_factor_table(&self) -> Result<TableEnvelope> {
        let rows = &self.factor_contribution;
        TableEnvelope::new(
            vec![
                text(rows, "factor", |row| &row.factor),
                amount(rows, "exposure", |row| row.exposure),
                amount(rows, "factor_return", |row| row.factor_return),
                amount(rows, "contribution", |row| row.contribution),
            ],
            Default::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AttributionMethod;
    use finstack_quant_core::{currency::Currency, money::Money};
    use time::macros::date;

    #[test]
    fn wide_projection_preserves_null_cells() {
        let mut result = PnlAttribution::new(
            Money::from((100_i64, Currency::USD)),
            "BOND-1",
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 02),
            AttributionMethod::Parallel,
        );
        result.meta.residual_pct = f64::NAN;

        let table = result.to_table().expect("wide table");
        assert_eq!(table.row_count, 1);
        for name in ["pv_t0", "pv_t1", "residual_pct"] {
            assert_eq!(
                table.column(name).map(|column| &column.data),
                Some(&TableColumnData::NullableFloat64(vec![None])),
            );
        }
    }
}
