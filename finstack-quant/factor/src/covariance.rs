//! Factor covariance matrix storage and validation.
//!
//! [`FactorCovarianceMatrix`] stores a row-major symmetric PSD matrix with
//! canonical factor ordering. See the type-level docs for the units contract
//! and validation guarantees.

use super::FactorId;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::math::linalg::validate_covariance_matrix;
use serde::{Deserialize, Deserializer, Serialize};

/// User-supplied factor covariance matrix with row-major storage.
///
/// The factor ID order is part of the contract: row `i`, column `j`
/// corresponds to `factor_ids[i]` and `factor_ids[j]`.
///
/// # Units contract
///
/// Entries are **(co)variances of factor moves expressed in each
/// factor's canonical bump unit** — the same unit the sensitivity engines use
/// for deltas (see [`crate::BumpSizeConfig`] / [`crate::FactorType::bump_units`]):
/// basis points for rates/credit/inflation, percent for equity/commodity/FX,
/// vol points for volatility. With sensitivities `s` in P&L-per-canonical-unit
/// and `Σ` in canonical-unit², `sᵀΣs` gives P&L variance over the matrix horizon.
/// Credit calibration produces annual covariance. A forecast matrix already
/// covers the requested year fraction. The credit matching config carries
/// that fraction in `horizon_years` for the residual risk calculation.
/// Mixing conventions — e.g. a covariance in decimal² (`0.0001²` per bp²)
/// against per-bp sensitivities — mis-scales portfolio variance by `1e8`.
/// The credit calibrator produces matrices in this convention from the spread
/// panel's native units; hand-built matrices must match it.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorCovarianceMatrix {
    /// Factor identifiers, in the row and column order of `data`.
    factor_ids: Vec<FactorId>,
    /// Matrix dimension. Equals `factor_ids.len()`.
    n: usize,
    /// Horizon (co)variances in row-major order, `n * n` entries, each in
    /// its factors' canonical bump units squared. The matrix is symmetric, so
    /// `data[i * n + j]` equals `data[j * n + i]`.
    data: Vec<f64>,
    /// Factor-to-row lookup, rebuilt on deserialization rather than carried on
    /// the wire.
    #[serde(skip)]
    index: FxHashMap<FactorId, usize>,
    /// Cached `√max(variance, 0)` per factor, rebuilt with [`Self::new`].
    #[serde(skip)]
    stdevs: Vec<f64>,
}

impl FactorCovarianceMatrix {
    /// Construct a covariance matrix with full validation.
    ///
    /// Validation checks:
    /// - `data.len() == n * n`
    /// - factor identifiers are unique
    /// - the matrix is exactly symmetric
    /// - the matrix is positive semi-definite according to a Cholesky-style test,
    ///   which also rejects every non-finite entry
    ///
    /// Deserialization goes through this constructor too, so every matrix has
    /// finite entries and serializes to JSON without loss.
    ///
    /// The `data` vector is row-major in the exact `factor_ids` order. Its
    /// entries must use the canonical covariance units described on
    /// [`FactorCovarianceMatrix`]; this constructor validates structure and
    /// numerical matrix properties, not market-unit consistency.
    ///
    /// # Arguments
    ///
    /// * `factor_ids` - Ordered, unique factor identifiers defining both matrix axes.
    /// * `data` - Row-major covariance entries for a common horizon in the exact
    ///   `factor_ids` order. Length must equal the squared identifier count.
    ///
    /// # Errors
    ///
    /// Returns an error if the data is not square for the supplied identifiers,
    /// an identifier is duplicated, the matrix is asymmetric or nonfinite, or
    /// its positive-variance block fails the PSD check in correlation units.
    pub fn new(factor_ids: Vec<FactorId>, data: Vec<f64>) -> finstack_quant_core::Result<Self> {
        let n = factor_ids.len();
        if n.checked_mul(n) != Some(data.len()) {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        }

        let index = Self::build_index(&factor_ids)?;
        validate_covariance_matrix(&data, n)?;

        let stdevs = (0..n)
            .map(|i| {
                let variance = data[i * n + i];
                if variance > 0.0 { variance.sqrt() } else { 0.0 }
            })
            .collect();

        Ok(Self {
            factor_ids,
            n,
            data,
            index,
            stdevs,
        })
    }

    /// Number of factors represented by the matrix.
    #[must_use]
    pub fn n_factors(&self) -> usize {
        self.n
    }

    /// Ordered factor identifiers corresponding to the matrix axes.
    #[must_use]
    pub fn factor_ids(&self) -> &[FactorId] {
        &self.factor_ids
    }

    /// Borrow the raw row-major covariance storage.
    #[must_use]
    pub fn as_slice(&self) -> &[f64] {
        &self.data
    }

    /// Row/column index of `factor`, or a not-found error naming it.
    fn index_of(&self, factor: &FactorId) -> finstack_quant_core::Result<usize> {
        self.index.get(factor).copied().ok_or_else(|| {
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: format!("factor '{factor}' in covariance matrix"),
            })
        })
    }

    /// Variance at a known axis index.
    ///
    /// # Arguments
    ///
    /// * `idx` - Row/column in `[0, n_factors)`.
    ///
    /// # Panics
    ///
    /// Panics when `idx` is out of bounds.
    #[must_use]
    pub(crate) fn variance_at(&self, idx: usize) -> f64 {
        assert!(
            idx < self.n,
            "idx {idx} out of bounds for {} factors",
            self.n
        );
        self.data[idx * self.n + idx]
    }

    /// Covariance at a known pair of axis indices.
    ///
    /// # Arguments
    ///
    /// * `i` - Row index in `[0, n_factors)`.
    /// * `j` - Column index in `[0, n_factors)`.
    ///
    /// # Panics
    ///
    /// Panics when `i` or `j` is out of bounds.
    #[must_use]
    pub fn covariance_at(&self, i: usize, j: usize) -> f64 {
        assert!(
            i < self.n && j < self.n,
            "covariance index ({i}, {j}) out of bounds for {} factors",
            self.n
        );
        self.data[i * self.n + j]
    }

    /// Covariance entries as one row per factor, in [`Self::factor_ids`]
    /// order.
    #[must_use]
    pub fn to_rows(&self) -> Vec<Vec<f64>> {
        if self.n == 0 {
            return Vec::new();
        }
        self.data.chunks(self.n).map(<[f64]>::to_vec).collect()
    }

    /// Correlation at a known pair of axis indices, using cached standard
    /// deviations.
    ///
    /// # Arguments
    ///
    /// * `i` - Row index in `[0, n_factors)`.
    /// * `j` - Column index in `[0, n_factors)`.
    ///
    /// # Panics
    ///
    /// Panics when `i` or `j` is out of bounds.
    #[must_use]
    pub(crate) fn correlation_at(&self, i: usize, j: usize) -> f64 {
        assert!(
            i < self.n && j < self.n,
            "correlation index ({i}, {j}) out of bounds for {} factors",
            self.n
        );
        if i == j {
            return if self.variance_at(i) > 0.0 { 1.0 } else { 0.0 };
        }
        match finstack_quant_core::math::linalg::covariance_pair_correlation(
            self.data[i * self.n + j],
            self.variance_at(i),
            self.variance_at(j),
        ) {
            Ok(Some(rho)) => rho,
            _ => 0.0,
        }
    }

    /// Return the variance of a factor.
    ///
    /// # Arguments
    ///
    /// * `factor` - Factor whose diagonal variance is requested, exactly as
    ///   listed in [`Self::factor_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] when `factor` is
    /// not a row of this matrix, so a mistyped identifier cannot read as zero
    /// risk.
    pub fn variance(&self, factor: &FactorId) -> finstack_quant_core::Result<f64> {
        Ok(self.variance_at(self.index_of(factor)?))
    }

    /// Return the covariance between two factors.
    ///
    /// # Arguments
    ///
    /// * `lhs` - First factor, exactly as listed in [`Self::factor_ids`].
    /// * `rhs` - Second factor, exactly as listed in [`Self::factor_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] when either
    /// factor is not a row of this matrix.
    pub fn covariance(&self, lhs: &FactorId, rhs: &FactorId) -> finstack_quant_core::Result<f64> {
        Ok(self.covariance_at(self.index_of(lhs)?, self.index_of(rhs)?))
    }

    /// Return the correlation between two factors, or `0.0` when either has
    /// zero variance.
    ///
    /// # Arguments
    ///
    /// * `lhs` - First factor, exactly as listed in [`Self::factor_ids`].
    /// * `rhs` - Second factor, exactly as listed in [`Self::factor_ids`].
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] when either
    /// factor is not a row of this matrix.
    pub fn correlation(&self, lhs: &FactorId, rhs: &FactorId) -> finstack_quant_core::Result<f64> {
        Ok(self.correlation_at(self.index_of(lhs)?, self.index_of(rhs)?))
    }

    /// Export the covariance matrix as a labelled square table (`factor_id` + factor columns).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let ids: Vec<String> = self.factor_ids.iter().map(ToString::to_string).collect();
        let n = ids.len();
        let mut columns = Vec::with_capacity(n + 1);
        columns.push(TableColumn::new(
            "factor_id",
            TableColumnData::String(ids.clone()),
        ));
        for (j, id) in ids.into_iter().enumerate() {
            let col: Vec<f64> = (0..n).map(|i| self.covariance_at(i, j)).collect();
            columns.push(TableColumn::new(id, TableColumnData::Float64(col)));
        }
        TableEnvelope::new(columns, Default::default())
    }

    /// Export each factor's variance and volatility, one row per factor in
    /// matrix order.
    ///
    /// Columns are `factor_id`, `variance` (the diagonal entry, in the
    /// factor's bump units squared over the matrix horizon) and `volatility`
    /// (its square root, in bump units).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn variance_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let variances: Vec<f64> = (0..self.n).map(|i| self.variance_at(i)).collect();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "factor_id",
                    TableColumnData::String(
                        self.factor_ids.iter().map(ToString::to_string).collect(),
                    ),
                ),
                TableColumn::new("variance", TableColumnData::Float64(variances.clone())),
                TableColumn::new(
                    "volatility",
                    TableColumnData::Float64(variances.iter().map(|v| v.sqrt()).collect()),
                ),
            ],
            Default::default(),
        )
    }

    fn build_index(
        factor_ids: &[FactorId],
    ) -> finstack_quant_core::Result<FxHashMap<FactorId, usize>> {
        let mut index = FxHashMap::with_capacity_and_hasher(factor_ids.len(), Default::default());
        for (idx, factor_id) in factor_ids.iter().enumerate() {
            if index.insert(factor_id.clone(), idx).is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Duplicate factor id '{factor_id}' in covariance matrix"
                )));
            }
        }
        Ok(index)
    }
}

impl<'de> Deserialize<'de> for FactorCovarianceMatrix {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct FactorCovarianceMatrixSerde {
            /// Factor identifiers, in the row and column order of `data`.
            factor_ids: Vec<FactorId>,
            /// Matrix dimension. Must equal `factor_ids.len()`.
            n: usize,
            /// Covariances in row-major order, `n * n` entries. The matrix is
            /// symmetric, so `data[i * n + j]` equals `data[j * n + i]`.
            data: Vec<f64>,
        }

        let helper = FactorCovarianceMatrixSerde::deserialize(deserializer)?;
        if helper.factor_ids.len() != helper.n {
            return Err(serde::de::Error::custom(
                "Factor covariance matrix factor count does not match n",
            ));
        }

        FactorCovarianceMatrix::new(helper.factor_ids, helper.data)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn variance_table_lists_the_diagonal_in_matrix_order() {
        use finstack_quant_core::table::TableColumnData;
        let matrix = FactorCovarianceMatrix::new(
            vec![FactorId::new("a"), FactorId::new("b")],
            vec![0.04, 0.0, 0.0, 0.01],
        )
        .unwrap();
        let table = matrix.variance_table().unwrap();
        assert_eq!(
            table.column("variance").map(|column| &column.data),
            Some(&TableColumnData::Float64(vec![0.04, 0.01]))
        );
        assert_eq!(
            table.column("volatility").map(|column| &column.data),
            Some(&TableColumnData::Float64(vec![0.2, 0.1]))
        );
    }

    #[test]
    fn covariance_validation_is_scale_and_axis_order_invariant() {
        // Rank-one pairs [2^-20, 2^-3, 2^14] at exact binary scales
        // 2^-26, 2^-13, 1, 2^13 and 2^26, plus a 1:4 variance ratio.
        for [low, cov, high] in [
            [1.4210854715202004e-14, 1.862645149230957e-9, 0.000244140625],
            [1.1641532182693481e-10, 0.0000152587890625, 2.],
            [0.00000095367431640625, 0.125, 16384.],
            [0.0078125, 1024., 134217728.],
            [64., 8388608., 1099511627776.],
            [1e-8, 2e-8, 4e-8],
            [1e-4, 2e-4, 4e-4],
            [1., 2., 4.],
            [1e4, 2e4, 4e4],
            [1e8, 2e8, 4e8],
        ] {
            validate_covariance_matrix(&[low, cov, cov, high], 2).unwrap();
            validate_covariance_matrix(&[high, cov, cov, low], 2).unwrap();
        }
        for [variance, cov] in [[1e-8, 3e-8], [1e-4, 3e-4], [1., 3.], [1e4, 3e4], [1e8, 3e8]] {
            assert!(validate_covariance_matrix(&[variance, cov, cov, variance], 2).is_err());
        }
    }

    #[test]
    fn decimal_boundary_rejects_rounded_up_covariance_in_either_order() {
        // Binary64 0.1 exceeds one tenth while binary64 1e-6 is below
        // one millionth. Thus the exact determinant is negative even
        // when the normalized correlation rounds to one.
        for data in [[1e-6, 0.1, 0.1, 1e4], [1e4, 0.1, 0.1, 1e-6]] {
            assert!(validate_covariance_matrix(&data, 2).is_err());
        }
    }

    #[test]
    fn covariance_validation_rejects_invalid_storage_and_non_finite_entries() {
        assert!(validate_covariance_matrix(&[1.0, 0.0, 1.0], 2).is_err());
        assert!(validate_covariance_matrix(&[1.0, f64::NAN, 0.0, 1.0], 2).is_err());
        assert!(validate_covariance_matrix(&[f64::INFINITY], 1).is_err());
        assert!(validate_covariance_matrix(&[], usize::MAX).is_err());
    }

    #[test]
    fn covariance_symmetry_check_is_exact() {
        assert!(validate_covariance_matrix(&[1e8, 2e8, 2e8 + 1e-4, 4e8], 2).is_err());
        assert!(validate_covariance_matrix(&[1e-8, 2e-8, 2e-8 + 1e-9, 4e-8], 2).is_err());
    }

    fn two_factor_ids() -> Vec<FactorId> {
        vec![FactorId::new("Rates"), FactorId::new("Credit")]
    }

    fn valid_two_factor_covariance() -> impl Strategy<Value = (f64, f64, f64)> {
        prop::sample::select(vec![
            (1.0e-10, 1.0e-10, 9.99e-11),
            (1.0e-10, 0.01, 9.99e-7),
            (1.0e-6, 1.0, 9.99e-4),
            (0.01, 1.0, 9.99e-2),
            (0.25, 0.64, 0.3996),
            (1.0, 1.0, 0.999),
        ])
        .prop_flat_map(|(va, vb, limit)| (Just(va), Just(vb), (-limit)..=limit))
    }

    fn invalid_two_factor_covariance() -> impl Strategy<Value = (f64, f64, f64)> {
        prop::sample::select(vec![
            (1.0e-6, 1.0e-6, 1.001e-6, 2.0e-6),
            (1.0e-6, 1.0, 1.001e-3, 0.5),
            (0.01, 1.0, 0.1001, 0.5),
            (0.25, 0.64, 0.4004, 0.6),
            (1.0, 1.0, 1.001, 2.0),
        ])
        .prop_flat_map(|(va, vb, lo, hi)| (Just(va), Just(vb), prop_oneof![lo..hi, (-hi)..(-lo)]))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        #[test]
        fn two_factor_psd_covariance_accepts_valid_correlation(
            (variance_a, variance_b, covariance) in valid_two_factor_covariance(),
        ) {
            let matrix = FactorCovarianceMatrix::new(
                two_factor_ids(),
                vec![variance_a, covariance, covariance, variance_b],
            )
            .unwrap();

            let ids = two_factor_ids();
            prop_assert!((matrix.variance(&ids[0]).unwrap() - variance_a).abs() < 1e-12);
            prop_assert!((matrix.variance(&ids[1]).unwrap() - variance_b).abs() < 1e-12);
            prop_assert_eq!(matrix.covariance_at(0, 1), covariance);
            prop_assert!(matrix.correlation_at(0, 1).abs() < 1.0);
        }

        #[test]
        fn two_factor_covariance_rejects_out_of_bounds_correlation(
            (variance_a, variance_b, covariance) in invalid_two_factor_covariance(),
        ) {
            let result = FactorCovarianceMatrix::new(
                two_factor_ids(),
                vec![variance_a, covariance, covariance, variance_b],
            );

            prop_assert!(result.is_err());
        }
    }

    #[test]
    fn known_two_factor_correlations() {
        // Exact variance and covariance tuples across equal and 1e-6:1.0 scale
        // ratios, including near-boundary |rho| = 0.9999 and 1.001.
        for (a, b, c, rho) in [
            (1e-10, 0.01, -9.99e-7, -0.999),
            (1e-10, 1e-10, 9.99e-11, 0.999),
            (1e-6, 1e-6, 9.999e-7, 0.9999),
            (1e-6, 1e-6, -9.999e-7, -0.9999),
            (1e-6, 1.0, 9.999e-4, 0.9999),
            (1e-6, 1.0, -9.999e-4, -0.9999),
            (1.0, 1.0, 0.9999, 0.9999),
            (1.0, 1.0, -0.9999, -0.9999),
            (0.16, 0.09, -0.06, -0.5),
            (0.04, 0.09, 0.0, 0.0),
        ] {
            let m = FactorCovarianceMatrix::new(two_factor_ids(), vec![a, c, c, b]).unwrap();
            assert!((m.correlation_at(0, 1) - rho).abs() < 1e-10);
        }
        for (a, b, c) in [
            (0.04, 0.09, -0.061),
            (0.16, 0.09, 0.121),
            (1e-6, 0.01, 0.00011),
            (1e-6, 1e-6, 1.001e-6),
            (1e-6, 1e-6, -1.001e-6),
            (1e-6, 1.0, 1.001e-3),
            (1e-6, 1.0, -1.001e-3),
            (1.0, 1.0, 1.001),
            (1.0, 1.0, -1.001),
        ] {
            assert!(FactorCovarianceMatrix::new(two_factor_ids(), vec![a, c, c, b]).is_err());
        }
    }
    #[test]
    fn test_variance_accessor() {
        let rates = FactorId::new("Rates");
        let credit = FactorId::new("Credit");
        let data = [0.04, 0.01, 0.01, 0.09];
        let covariance = FactorCovarianceMatrix::new(two_factor_ids(), data.to_vec())
            .expect("valid two-factor covariance matrix");
        assert_eq!(covariance.n_factors(), 2);
        assert_eq!(covariance.as_slice(), &data);

        assert!((covariance.variance(&rates).unwrap() - 0.04).abs() < 1e-12);
        assert!((covariance.variance(&credit).unwrap() - 0.09).abs() < 1e-12);
        assert!((covariance.variance_at(0) - 0.04).abs() < 1e-12);
        assert!((covariance.variance_at(1) - 0.09).abs() < 1e-12);
        assert!((covariance.covariance(&rates, &credit).unwrap() - 0.01).abs() < 1e-12);
        assert!((covariance.covariance_at(0, 1) - 0.01).abs() < 1e-12);
        assert!(
            (covariance.correlation(&rates, &credit).unwrap() - 0.16666666666666666).abs() < 1e-10
        );
        assert!((covariance.correlation_at(0, 1) - 0.16666666666666666).abs() < 1e-10);
    }

    #[test]
    fn lookups_reject_an_unknown_factor_and_keep_a_known_zero() {
        use finstack_quant_core::{Error, InputError};
        let ids = two_factor_ids();
        let matrix = FactorCovarianceMatrix::new(ids.clone(), vec![0.04, 0.0, 0.0, 0.0]).unwrap();
        let missing = FactorId::new("rates");

        for result in [
            matrix.variance(&missing),
            matrix.covariance(&missing, &ids[0]),
            matrix.covariance(&ids[0], &missing),
            matrix.correlation(&missing, &ids[0]),
            matrix.correlation(&ids[0], &missing),
        ] {
            assert!(matches!(
                result,
                Err(Error::Input(InputError::NotFound { id })) if id.contains("'rates'")
            ));
        }
        // A factor the matrix holds may have zero variance, which is no error.
        assert_eq!(matrix.variance(&ids[1]).unwrap(), 0.0);
        assert_eq!(matrix.covariance(&ids[0], &ids[1]).unwrap(), 0.0);
        assert_eq!(matrix.correlation(&ids[0], &ids[1]).unwrap(), 0.0);
    }

    #[test]
    fn exact_cauchy_boundary_reports_unit_correlation() -> finstack_quant_core::Result<()> {
        for (sign, cross) in [(-1.0, -36.0), (1.0, 36.0)] {
            let ids = two_factor_ids();

            let covariance =
                FactorCovarianceMatrix::new(ids.clone(), vec![18.0, cross, cross, 72.0])?;
            assert_eq!(covariance.correlation(&ids[0], &ids[1])?, sign);
        }
        Ok(())
    }

    #[test]
    fn test_deserialize_rejects_non_psd_matrix() {
        let json = r#"{
            "factor_ids":["Rates","Credit"],
            "n":2,
            "data":[1.0,2.0,2.0,1.0]
        }"#;
        let result: Result<FactorCovarianceMatrix, _> = serde_json::from_str(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_wrong_dimensions_rejected() {
        let ids = two_factor_ids();
        let data = vec![0.04, 0.01, 0.01];
        assert!(FactorCovarianceMatrix::new(ids, data).is_err());
    }

    #[test]
    fn test_asymmetric_matrix_rejected() {
        let ids = two_factor_ids();
        let data = vec![0.04, 0.02, 0.01, 0.09];
        assert!(FactorCovarianceMatrix::new(ids, data).is_err());
    }

    #[test]
    fn test_not_psd_rejected() {
        let ids = two_factor_ids();
        let data = vec![1.0, 3.0, 3.0, 1.0];
        assert!(FactorCovarianceMatrix::new(ids, data).is_err());
    }

    #[test]
    fn test_single_factor() {
        let ids = vec![FactorId::new("Only")];
        let data = vec![0.25];
        let covariance_result = FactorCovarianceMatrix::new(ids, data);
        assert!(covariance_result.is_ok());
        let Ok(covariance) = covariance_result else {
            return;
        };
        assert!((covariance.variance(&FactorId::new("Only")).unwrap() - 0.25).abs() < 1e-12);
    }

    #[test]
    fn test_serde_roundtrip() {
        let ids = two_factor_ids();
        let data = vec![0.04, 0.01, 0.01, 0.09];
        let covariance_result = FactorCovarianceMatrix::new(ids, data);
        assert!(covariance_result.is_ok());
        let Ok(covariance) = covariance_result else {
            return;
        };

        let json_result = serde_json::to_string(&covariance);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<FactorCovarianceMatrix, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };
        assert_eq!(covariance.as_slice(), back.as_slice());
        assert_eq!(covariance.n_factors(), back.n_factors());
        assert_eq!(
            covariance
                .covariance(&FactorId::new("Rates"), &FactorId::new("Credit"))
                .unwrap(),
            back.covariance(&FactorId::new("Rates"), &FactorId::new("Credit"))
                .unwrap()
        );
    }
}
