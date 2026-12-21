//! Columnar views of a normalization bridge across its periods.

use crate::adjustments::types::NormalizationResult;
use crate::error::Result;
use crate::types::AmountOrScalar;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;

fn value(amount: Option<&AmountOrScalar>) -> Option<f64> {
    amount.map(AmountOrScalar::value)
}

fn currency(result: &NormalizationResult) -> Option<String> {
    match result.value_type {
        crate::types::NodeValueType::Monetary { currency } => Some(currency.to_string()),
        crate::types::NodeValueType::Scalar => None,
    }
}

/// Export one row per period of a normalization bridge, in bridge order.
///
/// Columns: `period`, `base_value` (reported value), `total_raw_adjustments`,
/// `total_applied_adjustments`, `total_cap_haircut`, `final_value` (adjusted
/// value), `currency` (ISO code, null for a scalar bridge) and `unavailable`
/// (the reason a period has no adjusted value, null otherwise). Amounts are
/// float views in the target's units; an unavailable period has null amounts.
///
/// # Arguments
///
/// * `walk` - Per-period results of [`normalize`](super::normalize) or
///   [`merge_into_results`](super::merge_into_results), in timeline order.
///
/// # Errors
///
/// Returns an error if an unavailable reason cannot be written as its wire
/// label or the columns fail table validation.
pub fn normalization_table(walk: &[NormalizationResult]) -> Result<TableEnvelope> {
    let amount = |name: &str, read: fn(&NormalizationResult) -> Option<&AmountOrScalar>| {
        TableColumn::nullable_finite_f64(name, walk.iter().map(|row| value(read(row))))
    };
    let reasons = walk
        .iter()
        .map(|row| row.unavailable.as_ref().map(serde_label).transpose())
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    Ok(TableEnvelope::new(
        vec![
            TableColumn::new(
                "period",
                TableColumnData::String(walk.iter().map(|row| row.period.to_string()).collect()),
            ),
            amount("base_value", |row| row.base_value.as_ref()),
            amount("total_raw_adjustments", |row| {
                row.total_raw_adjustments.as_ref()
            }),
            amount("total_applied_adjustments", |row| {
                row.total_applied_adjustments.as_ref()
            }),
            amount("total_cap_haircut", |row| row.total_cap_haircut.as_ref()),
            amount("final_value", |row| row.final_value.as_ref()),
            TableColumn::nullable_string("currency", walk.iter().map(currency)),
            TableColumn::new("unavailable", TableColumnData::NullableString(reasons)),
        ],
        Default::default(),
    )?)
}

/// Export one row per applied adjustment across every period of a bridge, in
/// period order and then declaration order.
///
/// Columns: `period`, `adjustment_id`, `name`, `raw_amount` (signed amount
/// before its cap), `cap_base` and `cap_limit` (null without a cap),
/// `capped_amount` (signed amount applied), `is_capped`, `adjusted_value`
/// (target through this row) and `currency` (ISO code, null for a scalar
/// bridge). Amounts are float views in the target's units. An unavailable
/// period has no rows.
///
/// # Arguments
///
/// * `walk` - Per-period results of [`normalize`](super::normalize) or
///   [`merge_into_results`](super::merge_into_results), in timeline order.
///
/// # Errors
///
/// Returns an error if the columns fail table validation.
pub fn normalization_adjustments_table(walk: &[NormalizationResult]) -> Result<TableEnvelope> {
    let rows: Vec<_> = walk
        .iter()
        .flat_map(|result| result.adjustments.iter().map(move |row| (result, row)))
        .collect();
    let text = |name: &str,
                read: fn(
        &NormalizationResult,
        &crate::adjustments::AppliedAdjustment,
    ) -> String| {
        TableColumn::new(
            name,
            TableColumnData::String(rows.iter().map(|(result, row)| read(result, row)).collect()),
        )
    };
    let amount =
        |name: &str,
         read: fn(&crate::adjustments::AppliedAdjustment) -> Option<&AmountOrScalar>| {
            TableColumn::nullable_finite_f64(name, rows.iter().map(|(_, row)| value(read(row))))
        };
    Ok(TableEnvelope::new(
        vec![
            text("period", |result, _| result.period.to_string()),
            text("adjustment_id", |_, row| row.adjustment_id.clone()),
            text("name", |_, row| row.name.clone()),
            amount("raw_amount", |row| Some(&row.raw_amount)),
            amount("cap_base", |row| row.cap_base.as_ref()),
            amount("cap_limit", |row| row.cap_limit.as_ref()),
            amount("capped_amount", |row| Some(&row.capped_amount)),
            TableColumn::new(
                "is_capped",
                TableColumnData::Boolean(rows.iter().map(|(_, row)| row.is_capped).collect()),
            ),
            amount("adjusted_value", |row| Some(&row.adjusted_value)),
            TableColumn::nullable_string(
                "currency",
                rows.iter().map(|(result, _)| currency(result)),
            ),
        ],
        Default::default(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::{normalization_adjustments_table, normalization_table};
    use crate::adjustments::NormalizationResult;
    use finstack_quant_core::table::TableColumnData;

    fn walk() -> Vec<NormalizationResult> {
        // One available period with a capped add-back (30 asked, 18 allowed
        // under a 15% cap on 120) and one unavailable period.
        serde_json::from_value(serde_json::json!([
            {
                "value_type": {"type": "scalar"},
                "period": "2025Q1",
                "base_value": 120.0,
                "adjustments": [
                    {"adjustment_id": "fee", "name": "Management fee", "raw_amount": 20.0,
                     "capped_amount": 20.0, "is_capped": false, "adjusted_value": 140.0},
                    {"adjustment_id": "syn", "name": "Synergies", "raw_amount": 30.0,
                     "cap_base": 120.0, "cap_limit": 18.0, "capped_amount": 18.0,
                     "is_capped": true, "adjusted_value": 158.0}
                ],
                "final_value": 158.0,
                "total_raw_adjustments": 50.0,
                "total_applied_adjustments": 38.0,
                "total_cap_haircut": 12.0
            },
            {
                "value_type": {"type": "scalar"},
                "period": "2025Q2",
                "unavailable": "missing_input"
            }
        ]))
        .expect("literal normalization results")
    }

    #[test]
    fn period_table_has_one_row_per_period() {
        let table = normalization_table(&walk()).expect("table");
        let column = |name: &str| table.column(name).expect(name).data.clone();
        assert_eq!(
            column("period"),
            TableColumnData::String(vec!["2025Q1".into(), "2025Q2".into()])
        );
        assert_eq!(
            column("final_value"),
            TableColumnData::NullableFloat64(vec![Some(158.0), None])
        );
        assert_eq!(
            column("unavailable"),
            TableColumnData::NullableString(vec![None, Some("missing_input".into())])
        );
        assert_eq!(
            column("currency"),
            TableColumnData::NullableString(vec![None, None])
        );
    }

    #[test]
    fn adjustments_table_lists_rows_of_available_periods() {
        let table = normalization_adjustments_table(&walk()).expect("table");
        let column = |name: &str| table.column(name).expect(name).data.clone();
        assert_eq!(
            column("adjustment_id"),
            TableColumnData::String(vec!["fee".into(), "syn".into()])
        );
        assert_eq!(
            column("capped_amount"),
            TableColumnData::NullableFloat64(vec![Some(20.0), Some(18.0)])
        );
        assert_eq!(
            column("cap_limit"),
            TableColumnData::NullableFloat64(vec![None, Some(18.0)])
        );
        assert_eq!(
            column("is_capped"),
            TableColumnData::Boolean(vec![false, true])
        );
    }
}
