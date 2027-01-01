//! Static factor correlation matrix storage and validation.

use crate::{FactorCovarianceMatrix, FactorId};
use finstack_quant_core::Error;
use finstack_quant_core::math::linalg::{covariance_to_correlation, validate_correlation_matrix};
use serde::{Deserialize, Serialize};

/// Static factor correlation matrix `ρ` derived from the calibrated covariance matrix.
///
/// `factor_ids` defines the row/column ordering; `data[i][j]` is
/// `Some(ρ_{i, j})` when both axes have strictly positive variance, and `None`
/// when either axis has zero variance (undefined Pearson correlation).
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorCorrelationMatrix {
    /// Factor IDs in row/column order.
    #[schemars(with = "Vec<String>", extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
    pub factor_ids: Vec<FactorId>,
    /// Row-major correlation entries (`None` when either axis has zero variance).
    pub data: Vec<Vec<Option<f64>>>,
}

#[derive(Deserialize)]
#[serde(remote = "FactorCorrelationMatrix", deny_unknown_fields)]
struct FactorCorrelationMatrixWire {
    factor_ids: Vec<FactorId>,
    data: Vec<Vec<Option<f64>>>,
}

impl<'de> Deserialize<'de> for FactorCorrelationMatrix {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let matrix = FactorCorrelationMatrixWire::deserialize(deserializer)?;
        matrix.check_structure().map_err(serde::de::Error::custom)?;
        Ok(matrix)
    }
}

impl FactorCorrelationMatrix {
    /// Construct and validate a correlation matrix.
    ///
    /// # Errors
    ///
    /// Returns `Err` when:
    /// - `data.len() != factor_ids.len()` or any row has length `!= factor_ids.len()`
    /// - `factor_ids` contains blank or duplicate identifiers
    /// - any diagonal entry is not `Some(1.0)` or `None`
    /// - an inactive (`None` diagonal) axis has a `Some(_)` entry
    /// - active entries violate finiteness, exact symmetry, `[-1, 1]`, or PSD admissibility.
    ///
    /// # Arguments
    ///
    /// * `factor_ids` - Factor identifiers aligned with the matrix axes.
    /// * `data` - Row-major `n × n` `Option<f64>` correlation matrix.
    pub fn new(
        factor_ids: Vec<FactorId>,
        data: Vec<Vec<Option<f64>>>,
    ) -> finstack_quant_core::Result<Self> {
        let matrix = Self { factor_ids, data };
        matrix.check_structure()?;
        Ok(matrix)
    }

    /// Derive the static correlation matrix directly from a validated covariance matrix.
    ///
    /// Zero-variance axes and any off-diagonals touching them map to `None`.
    ///
    /// # Errors
    ///
    /// Propagates validation errors from [`covariance_to_correlation`] and [`Self::new`].
    ///
    /// # Arguments
    ///
    /// * `covariance` - Validated [`FactorCovarianceMatrix`].
    pub fn from_covariance(
        covariance: &FactorCovarianceMatrix,
    ) -> finstack_quant_core::Result<Self> {
        let n = covariance.n_factors();
        if n == 0 {
            return Self::identity(Vec::new());
        }
        let flat = covariance_to_correlation(covariance.as_slice(), n)?;
        let data = flat.chunks(n).map(|row| row.to_vec()).collect();
        Self::new(covariance.factor_ids().to_vec(), data)
    }

    /// Construct an identity correlation matrix for active factors with the given IDs.
    ///
    /// # Arguments
    ///
    /// * `factor_ids` - Ordered, unique, nonblank identifiers of positive-variance factors.
    ///
    /// # Errors
    ///
    /// Rejects blank or duplicate identifiers and dimensions exceeding storage bounds.
    pub fn identity(factor_ids: Vec<FactorId>) -> finstack_quant_core::Result<Self> {
        let n = factor_ids.len();
        Self::check_ids(&factor_ids)?;
        let data = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| Some(if i == j { 1.0 } else { 0.0 }))
                    .collect()
            })
            .collect();
        Ok(Self { factor_ids, data })
    }

    fn check_ids(factor_ids: &[FactorId]) -> finstack_quant_core::Result<()> {
        let n = factor_ids.len();
        n.checked_mul(n)
            .and_then(|size| std::alloc::Layout::array::<Option<f64>>(size).ok())
            .ok_or_else(|| {
                Error::Validation("FactorCorrelationMatrix: dimensions overflow".into())
            })?;
        let mut seen = std::collections::BTreeSet::new();
        for fid in factor_ids {
            if fid.as_str().trim().is_empty() {
                return Err(Error::Validation(
                    "FactorCorrelationMatrix: blank factor_id".into(),
                ));
            }
            if !seen.insert(fid) {
                return Err(Error::Validation(format!(
                    "FactorCorrelationMatrix: duplicate factor_id {fid:?}"
                )));
            }
        }
        Ok(())
    }

    /// Validate the exact missing-value mask and the unmodified active block.
    pub(crate) fn check_structure(&self) -> finstack_quant_core::Result<()> {
        let n = self.factor_ids.len();
        Self::check_ids(&self.factor_ids)?;
        if self.data.len() != n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FactorCorrelationMatrix: expected {n} rows, got {}",
                self.data.len()
            )));
        }
        let mut active_axis = Vec::with_capacity(n);
        for (i, row) in self.data.iter().enumerate() {
            if row.len() != n {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FactorCorrelationMatrix: row {i} has length {}, expected {n}",
                    row.len()
                )));
            }
            active_axis.push(row[i].is_some());
        }

        let k = active_axis.iter().filter(|&&active| active).count();
        let mut block = Vec::with_capacity(k * k);
        for i in 0..n {
            for j in 0..n {
                match (active_axis[i] && active_axis[j], self.data[i][j]) {
                    (false, Some(val)) => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "FactorCorrelationMatrix: zero-variance axis cannot carry numeric correlation {val} at [{i}][{j}]"
                        )));
                    }
                    (true, None) => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "FactorCorrelationMatrix: positive-variance pair [{i}][{j}] is missing correlation"
                        )));
                    }
                    (true, Some(val)) => block.push(val),
                    (false, None) => {}
                }
            }
        }
        validate_correlation_matrix(&block, k, 0.0)?;
        Ok(())
    }
}
