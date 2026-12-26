//! Positions × factors sensitivity matrix layout.
//!
//! [`SensitivityMatrix`] is the canonical row-major dense layout used by the
//! delta-based and full-repricing factor sensitivity engines.

use crate::FactorId;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Positions x factors sensitivity matrix stored in row-major order.
///
/// Serializes as `{position_ids, factor_ids, data}`, where `data` contains one
/// nested row per position and one finite entry per factor. Deserialization
/// validates the complete shape through [`SensitivityMatrix::from_rows`] before
/// flattening rows into engine storage. Host bindings exchange the
/// reporting-currency-tagged [`SensitivityMatrixJson`] row layout, which
/// converts back into a matrix through the same constructor.
///
/// # Invariants
///
/// - The storage holds exactly `n_positions() * n_factors()` values.
#[derive(Debug, Clone, PartialEq)]
pub struct SensitivityMatrix {
    position_ids: Vec<String>,
    factor_ids: Vec<FactorId>,
    data: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SensitivityMatrixWire {
    position_ids: Vec<String>,
    factor_ids: Vec<FactorId>,
    data: Vec<Vec<f64>>,
}

impl Serialize for SensitivityMatrix {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let n_factors = self.n_factors();
        let rows: Vec<&[f64]> = (0..self.n_positions())
            .map(|index| &self.data[index * n_factors..(index + 1) * n_factors])
            .collect();
        let mut state = serializer.serialize_struct("SensitivityMatrix", 3)?;
        state.serialize_field("position_ids", &self.position_ids)?;
        state.serialize_field("factor_ids", &self.factor_ids)?;
        state.serialize_field("data", &rows)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for SensitivityMatrix {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = SensitivityMatrixWire::deserialize(deserializer)?;
        Self::from_rows(wire.position_ids, wire.factor_ids, wire.data)
            .map_err(serde::de::Error::custom)
    }
}

impl SensitivityMatrix {
    /// Build a matrix from one row of factor sensitivities per position.
    ///
    /// Row `i` holds the sensitivities of `position_ids[i]` to each factor in
    /// `factor_ids` order, in the same monetary units as the engine output
    /// (PV change per factor bump). Values are stored unchanged and must be
    /// finite.
    ///
    /// # Arguments
    ///
    /// * `position_ids` - Ordered position identifiers, one per row.
    /// * `factor_ids` - Ordered factor identifiers, one per column.
    /// * `rows` - Row-major finite sensitivities, `rows[position][factor]`;
    ///   there must be one row per position and each row must hold one value
    ///   per factor. An empty factor axis requires empty rows, and an empty
    ///   position axis requires no rows.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the row count
    /// differs from the number of positions, when a row's length differs from
    /// the number of factors (the error names the offending row), when an
    /// entry is non-finite, or when the dimensions' product overflows `usize`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_factor::{FactorId, SensitivityMatrix};
    ///
    /// let matrix = SensitivityMatrix::from_rows(
    ///     vec!["A".into(), "B".into()],
    ///     vec![FactorId::new("Rates"), FactorId::new("Credit")],
    ///     vec![vec![1.0, 2.0], vec![3.0, -1.0]],
    /// )?;
    /// assert_eq!(matrix.delta(1, 0)?, 3.0);
    /// assert!(SensitivityMatrix::from_rows(
    ///     vec!["A".into(), "B".into()],
    ///     vec![FactorId::new("Rates")],
    ///     vec![vec![1.0]],
    /// )
    /// .is_err());
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn from_rows(
        position_ids: Vec<String>,
        factor_ids: Vec<FactorId>,
        rows: Vec<Vec<f64>>,
    ) -> finstack_quant_core::Result<Self> {
        let n_positions = position_ids.len();
        let n_factors = factor_ids.len();
        let length = n_positions.checked_mul(n_factors).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "sensitivity matrix dimensions overflow usize".to_string(),
            )
        })?;
        if rows.len() != n_positions {
            return Err(finstack_quant_core::Error::Validation(format!(
                "sensitivity data has {} row(s) but position_ids declares {n_positions} \
                 position(s)",
                rows.len()
            )));
        }
        for (position_index, row) in rows.iter().enumerate() {
            if row.len() != n_factors {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "sensitivity data row {position_index} has {} element(s) but factor_ids \
                     declares {n_factors} factor(s)",
                    row.len()
                )));
            }
            if let Some(factor_index) = row.iter().position(|value| !value.is_finite()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "sensitivity for position '{}' on factor '{}' must be finite",
                    position_ids[position_index], factor_ids[factor_index]
                )));
            }
        }
        let mut data = Vec::with_capacity(length);
        data.extend(rows.into_iter().flatten());
        Ok(Self {
            position_ids,
            factor_ids,
            data,
        })
    }

    /// Create a zero-initialized matrix with the provided axes.
    ///
    /// # Arguments
    ///
    /// * `position_ids` - Ordered position identifiers defining the matrix rows.
    /// * `factor_ids` - Ordered factor identifiers defining the matrix columns.
    #[must_use]
    pub fn zeros(position_ids: Vec<String>, factor_ids: Vec<FactorId>) -> Self {
        let n_positions = position_ids.len();
        let n_factors = factor_ids.len();
        Self {
            position_ids,
            factor_ids,
            data: vec![0.0; n_positions * n_factors],
        }
    }

    /// Return the ordered position identifiers.
    #[must_use]
    pub fn position_ids(&self) -> &[String] {
        &self.position_ids
    }

    /// Return the ordered factor identifiers.
    #[must_use]
    pub fn factor_ids(&self) -> &[FactorId] {
        &self.factor_ids
    }

    /// Return the number of positions.
    #[must_use]
    pub fn n_positions(&self) -> usize {
        self.position_ids.len()
    }

    /// Return the number of factors.
    #[must_use]
    pub fn n_factors(&self) -> usize {
        self.factor_ids.len()
    }

    /// Set a matrix element.
    ///
    /// # Arguments
    ///
    /// * `position_idx` - Zero-based position row index.
    /// * `factor_idx` - Zero-based factor column index.
    /// * `value` - Sensitivity in the matrix's exposure and factor bump units.
    ///
    /// # Panics
    ///
    /// Panics when either index is out of bounds. The checks are hard
    /// asserts (not `debug_assert!`): with row-major storage an
    /// out-of-range `factor_idx` can land inside another position's row,
    /// and a silent wrong write in release builds is a risk bug.
    pub fn set_delta(&mut self, position_idx: usize, factor_idx: usize, value: f64) {
        let n_factors = self.n_factors();
        assert!(
            position_idx < self.n_positions(),
            "position_idx {position_idx} out of bounds for {} positions",
            self.n_positions()
        );
        assert!(
            factor_idx < n_factors,
            "factor_idx {factor_idx} out of bounds for {n_factors} factors"
        );
        self.data[position_idx * n_factors + factor_idx] = value;
    }

    fn check_position(&self, position_idx: usize) -> finstack_quant_core::Result<()> {
        if position_idx < self.n_positions() {
            return Ok(());
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "position_idx {position_idx} out of bounds for {} positions",
            self.n_positions()
        )))
    }

    fn check_factor(&self, factor_idx: usize) -> finstack_quant_core::Result<()> {
        let n_factors = self.n_factors();
        if factor_idx < n_factors {
            return Ok(());
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "factor_idx {factor_idx} out of bounds for {n_factors} factors"
        )))
    }

    /// Read a matrix element, rejecting an out-of-range index.
    ///
    /// With row-major storage an out-of-range `factor_idx` would otherwise
    /// land inside another position's row, so both indices are checked.
    ///
    /// # Arguments
    ///
    /// * `position_idx` - Zero-based row index into [`Self::position_ids`].
    /// * `factor_idx` - Zero-based column index into [`Self::factor_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] naming the index and
    /// the axis length when either index is out of bounds.
    pub fn delta(
        &self,
        position_idx: usize,
        factor_idx: usize,
    ) -> finstack_quant_core::Result<f64> {
        self.check_position(position_idx)?;
        self.check_factor(factor_idx)?;
        Ok(self.data[position_idx * self.n_factors() + factor_idx])
    }

    /// Return one position's row across all factors, rejecting an out-of-range index.
    ///
    /// # Arguments
    ///
    /// * `position_idx` - Zero-based row index into [`Self::position_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `position_idx`
    /// is out of bounds.
    pub fn position_deltas(&self, position_idx: usize) -> finstack_quant_core::Result<&[f64]> {
        self.check_position(position_idx)?;
        let n_factors = self.n_factors();
        let start = position_idx * n_factors;
        Ok(&self.data[start..start + n_factors])
    }

    /// Return one factor's column across all positions, rejecting an out-of-range index.
    ///
    /// # Arguments
    ///
    /// * `factor_idx` - Zero-based column index into [`Self::factor_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `factor_idx` is
    /// out of bounds.
    pub fn factor_deltas(&self, factor_idx: usize) -> finstack_quant_core::Result<Vec<f64>> {
        self.check_factor(factor_idx)?;
        Ok(self
            .data
            .iter()
            .skip(factor_idx)
            .step_by(self.n_factors())
            .copied()
            .collect())
    }

    /// Return the underlying row-major storage.
    #[must_use]
    pub fn as_slice(&self) -> &[f64] {
        &self.data
    }

    /// Look up the zero-based row index for a position identifier.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Exact position identifier to locate in [`Self::position_ids`].
    #[must_use]
    pub fn position_index(&self, position_id: &str) -> Option<usize> {
        self.position_ids.iter().position(|id| id == position_id)
    }

    /// Look up the zero-based column index for a factor identifier.
    ///
    /// # Arguments
    ///
    /// * `factor_id` - Exact factor identifier string to locate in [`Self::factor_ids`].
    #[must_use]
    pub fn factor_index(&self, factor_id: &str) -> Option<usize> {
        self.factor_ids
            .iter()
            .position(|id| id.as_str() == factor_id)
    }

    /// Export the sensitivity matrix as a wide table with `position_id` followed
    /// by one `Float64` column per factor in [`Self::factor_ids`] order.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if factor names repeat
    /// or column validation fails.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut columns = Vec::with_capacity(1 + self.n_factors());
        columns.push(TableColumn::new(
            "position_id",
            TableColumnData::String(self.position_ids.clone()),
        ));
        for (factor_idx, factor_id) in self.factor_ids.iter().enumerate() {
            columns.push(TableColumn::new(
                factor_id.as_str(),
                TableColumnData::Float64(self.factor_deltas(factor_idx)?),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

/// Canonical wire form of a factor-sensitivity matrix, shared by both hosts.
///
/// Serializes as `{base_currency, position_ids, factor_ids, data}` with `data`
/// as nested rows, `data[position][factor]`. It is what the WASM
/// `computeFactorSensitivities` and `FactorModel.computeSensitivities` return and
/// `models.factor.risk.decomposeFactors` accepts, and what the Python
/// `SensitivityMatrix.to_json` / `from_json` emit and accept, so a matrix
/// produced by either host is readable by the other. Unknown keys are rejected
/// and `base_currency` must be an ISO-4217 code; converting to a
/// [`SensitivityMatrix`] (via [`TryFrom`]) validates the row dimensions.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_factor::{SensitivityMatrix, SensitivityMatrixJson};
///
/// let wire: SensitivityMatrixJson = serde_json::from_str(
///     r#"{"base_currency":"USD","position_ids":["A"],"factor_ids":["F1","F2"],"data":[[1.0,2.0]]}"#,
/// )?;
/// let matrix = SensitivityMatrix::try_from(wire)?;
/// assert_eq!(matrix.delta(0, 1)?, 2.0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SensitivityMatrixJson {
    /// Reporting currency of every monetary sensitivity.
    pub base_currency: Currency,
    /// Ordered position identifiers, one per row of `data`.
    pub position_ids: Vec<String>,
    /// Ordered factor identifiers, one per column of `data`.
    pub factor_ids: Vec<FactorId>,
    /// Sensitivities as nested rows, `data[position][factor]`.
    pub data: Vec<Vec<f64>>,
}

impl SensitivityMatrixJson {
    /// Tag a matrix with its monetary reporting currency for the wire.
    ///
    /// # Arguments
    ///
    /// * `matrix` - Position-by-factor monetary sensitivities to serialize.
    /// * `base_currency` - Currency in which all matrix entries were calculated.
    pub fn from_matrix(matrix: &SensitivityMatrix, base_currency: Currency) -> Self {
        let n_factors = matrix.n_factors();
        Self {
            base_currency,
            position_ids: matrix.position_ids().to_vec(),
            factor_ids: matrix.factor_ids().to_vec(),
            data: (0..matrix.n_positions())
                .map(|idx| matrix.as_slice()[idx * n_factors..(idx + 1) * n_factors].to_vec())
                .collect(),
        }
    }
}

impl TryFrom<SensitivityMatrixJson> for SensitivityMatrix {
    type Error = Error;

    /// Rebuild the matrix, validating its dimensions via
    /// [`SensitivityMatrix::from_rows`]; the reporting currency is dropped.
    fn try_from(wire: SensitivityMatrixJson) -> finstack_quant_core::Result<Self> {
        SensitivityMatrix::from_rows(wire.position_ids, wire.factor_ids, wire.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_roundtrip_preserves_axes_and_nested_rows() {
        let matrix = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
            vec![vec![2.0, -3.0], vec![4.0, 5.0]],
        )
        .expect("valid rows");
        let value = serde_json::to_value(&matrix).expect("serialize");
        assert_eq!(value["data"], serde_json::json!([[2.0, -3.0], [4.0, 5.0]]));
        assert!(value.get("n_factors").is_none());
        let restored: SensitivityMatrix = serde_json::from_value(value).expect("deserialize");
        assert_eq!(restored, matrix);
        assert_eq!(restored.delta(1, 0).expect("in range"), 4.0);
    }

    #[test]
    fn deserialization_rejects_inconsistent_shape_and_obsolete_storage_fields() {
        for data in [
            serde_json::json!([]),
            serde_json::json!([[], []]),
            serde_json::json!([[]]),
            serde_json::json!([[2.0, 3.0]]),
            serde_json::json!([2.0]),
        ] {
            let value = serde_json::json!({
                "position_ids": ["A"], "factor_ids": ["Rates"], "data": data,
            });
            assert!(serde_json::from_value::<SensitivityMatrix>(value).is_err());
        }
        let value = serde_json::json!({
            "position_ids": ["A"], "factor_ids": ["Rates"], "data": [[2.0]],
            "n_factors": 1,
        });
        assert!(serde_json::from_value::<SensitivityMatrix>(value).is_err());
    }

    #[test]
    fn from_rows_rejects_nonfinite_entries_before_risk_evaluation() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = SensitivityMatrix::from_rows(
                vec!["A".into()],
                vec![FactorId::new("Rates")],
                vec![vec![value]],
            );
            assert!(result.is_err());
        }
    }

    #[test]
    fn zero_factor_rows_survive_serde_roundtrip() {
        let matrix = SensitivityMatrix::zeros(vec!["A".into(), "B".into()], vec![]);
        let value = serde_json::to_value(&matrix).expect("serialize");
        assert_eq!(value["data"], serde_json::json!([[], []]));
        assert_eq!(
            serde_json::from_value::<SensitivityMatrix>(value).expect("deserialize"),
            matrix
        );
    }

    #[test]
    fn test_matrix_construction() {
        let matrix = SensitivityMatrix::zeros(
            vec!["pos-1".into(), "pos-2".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        );
        assert_eq!(matrix.n_positions(), 2);
        assert_eq!(matrix.n_factors(), 2);
        assert!(matrix.delta(0, 0).expect("in range").abs() < 1e-15);
    }

    #[test]
    fn test_matrix_set_and_get() {
        let mut matrix = SensitivityMatrix::zeros(
            vec!["pos-1".into()],
            vec![FactorId::new("Rates"), FactorId::new("Credit")],
        );
        matrix.set_delta(0, 0, 100.0);
        matrix.set_delta(0, 1, -50.0);

        assert!((matrix.delta(0, 0).expect("in range") - 100.0).abs() < 1e-12);
        assert!((matrix.delta(0, 1).expect("in range") - (-50.0)).abs() < 1e-12);

        let row = matrix.position_deltas(0).expect("row");
        assert_eq!(row.len(), 2);
        assert!((row[0] - 100.0).abs() < 1e-12);
        assert!((row[1] - (-50.0)).abs() < 1e-12);
    }

    #[test]
    fn test_factor_deltas_column() {
        let mut matrix = SensitivityMatrix::zeros(
            vec!["pos-1".into(), "pos-2".into()],
            vec![FactorId::new("Rates")],
        );
        matrix.set_delta(0, 0, 100.0);
        matrix.set_delta(1, 0, 200.0);

        let column = matrix.factor_deltas(0).expect("column");
        assert_eq!(column.len(), 2);
        assert!((column[0] - 100.0).abs() < 1e-12);
        assert!((column[1] - 200.0).abs() < 1e-12);
    }
    #[test]
    fn from_rows_stores_rows_in_row_major_order() {
        let matrix = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into()],
            vec![FactorId::new("F1"), FactorId::new("F2")],
            vec![vec![1.0, 2.0], vec![3.0, -1.0]],
        )
        .expect("well-formed rows");
        assert_eq!(matrix.as_slice(), &[1.0, 2.0, 3.0, -1.0]);
        assert_eq!(matrix.n_factors(), 2);
        assert_eq!(matrix.position_deltas(1).expect("row"), &[3.0, -1.0]);
    }

    #[test]
    fn from_rows_accepts_the_empty_matrix() {
        let matrix = SensitivityMatrix::from_rows(vec![], vec![], vec![]).expect("empty");
        assert_eq!(matrix.n_positions(), 0);
        assert_eq!(matrix.n_factors(), 0);
    }

    #[test]
    fn from_rows_rejects_too_few_rows() {
        let err = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into()],
            vec![FactorId::new("F1")],
            vec![vec![1.0]],
        )
        .expect_err("one row for two positions");
        assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
        assert!(err.to_string().contains("1 row(s)"), "{err}");
        assert!(err.to_string().contains("2 position(s)"), "{err}");
    }

    #[test]
    fn from_rows_rejects_too_many_rows() {
        let err = SensitivityMatrix::from_rows(
            vec!["A".into()],
            vec![FactorId::new("F1")],
            vec![vec![1.0], vec![2.0]],
        )
        .expect_err("two rows for one position");
        assert!(err.to_string().contains("2 row(s)"), "{err}");
    }

    #[test]
    fn from_rows_rejects_a_ragged_row_and_names_it() {
        for bad_row in [vec![3.0], vec![3.0, 4.0, 5.0]] {
            let err = SensitivityMatrix::from_rows(
                vec!["A".into(), "B".into()],
                vec![FactorId::new("F1"), FactorId::new("F2")],
                vec![vec![1.0, 2.0], bad_row.clone()],
            )
            .expect_err("ragged row");
            let message = err.to_string();
            assert!(message.contains("row 1"), "{message}");
            assert!(
                message.contains(&format!("{} element(s)", bad_row.len())),
                "{message}"
            );
            assert!(message.contains("2 factor(s)"), "{message}");
        }
    }

    #[test]
    fn accessors_reject_out_of_range_indices() {
        let matrix = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into()],
            vec![
                FactorId::new("F1"),
                FactorId::new("F2"),
                FactorId::new("F3"),
            ],
            vec![vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]],
        )
        .expect("matrix");
        assert_eq!(matrix.delta(1, 2).expect("in range"), 6.0);
        assert_eq!(matrix.position_deltas(1).expect("row"), &[4.0, 5.0, 6.0]);
        assert_eq!(matrix.factor_deltas(1).expect("column"), vec![2.0, 5.0]);
        assert_eq!(matrix.factor_deltas(2).expect("column"), vec![3.0, 6.0]);

        // Row-major storage: (0, 3) would silently read (1, 0) without the check.
        let err = matrix.delta(0, 3).expect_err("factor out of range");
        assert!(
            err.to_string()
                .contains("factor_idx 3 out of bounds for 3 factors")
        );
        let err = matrix.delta(2, 0).expect_err("position out of range");
        assert!(
            err.to_string()
                .contains("position_idx 2 out of bounds for 2 positions")
        );
        assert!(matrix.position_deltas(2).is_err());
        assert!(matrix.factor_deltas(3).is_err());

        let empty = SensitivityMatrix::zeros(vec![], vec![]);
        assert!(empty.position_deltas(0).is_err());
        assert!(empty.factor_deltas(0).is_err());
    }

    #[test]
    fn sensitivity_wire_round_trips_through_the_matrix() {
        let matrix = SensitivityMatrix::from_rows(
            vec!["A".into(), "B".into()],
            vec![FactorId::new("F1"), FactorId::new("F2")],
            vec![vec![1.0, 2.0], vec![3.0, -1.0]],
        )
        .expect("valid matrix");
        assert_eq!(matrix.as_slice(), &[1.0, 2.0, 3.0, -1.0]);

        let expected = serde_json::json!({
            "base_currency": "EUR",
            "position_ids": ["A", "B"],
            "factor_ids": ["F1", "F2"],
            "data": [[1.0, 2.0], [3.0, -1.0]],
        });
        let wire = SensitivityMatrixJson::from_matrix(&matrix, Currency::EUR);
        assert_eq!(serde_json::to_value(&wire).expect("serialize"), expected);

        let json = serde_json::to_string(&wire).expect("serialize string");
        let restored: SensitivityMatrixJson =
            serde_json::from_str(&json).expect("deserialize wire");
        assert_eq!(restored, wire);
        assert_eq!(restored.base_currency, Currency::EUR);
        assert_eq!(
            SensitivityMatrix::try_from(restored).expect("valid rows"),
            matrix
        );
    }

    #[test]
    fn sensitivity_wire_rejects_unknown_keys_and_bad_currency() {
        let unknown = serde_json::json!({
            "base_currency": "USD", "position_ids": [], "factor_ids": [], "data": [],
            "n_factors": 0
        })
        .to_string();
        let err = serde_json::from_str::<SensitivityMatrixJson>(&unknown).unwrap_err();
        assert!(
            err.to_string().contains("unknown field `n_factors`"),
            "{err}"
        );

        for invalid in [
            serde_json::json!({"base_currency": "NOT_A_CCY", "position_ids": [], "factor_ids": [], "data": []}),
            serde_json::json!({"position_ids": [], "factor_ids": [], "data": []}),
        ] {
            assert!(
                serde_json::from_str::<SensitivityMatrixJson>(&invalid.to_string()).is_err(),
                "expected invalid wire to fail: {invalid}"
            );
        }
    }

    #[test]
    fn sensitivity_wire_conversion_rejects_malformed_rows() {
        for data in [
            serde_json::json!([[1.0, 2.0]]),
            serde_json::json!([[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]]),
            serde_json::json!([[1.0, 2.0], [3.0]]),
        ] {
            let wire: SensitivityMatrixJson = serde_json::from_value(serde_json::json!({
                "base_currency": "USD",
                "position_ids": ["A", "B"],
                "factor_ids": ["F1", "F2"],
                "data": data
            }))
            .unwrap();
            let err = SensitivityMatrix::try_from(wire).unwrap_err();
            assert!(matches!(err, Error::Validation(_)), "{err}");
        }
    }
}
