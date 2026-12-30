//! Static factor correlation matrix storage and validation.

use crate::{FactorCovarianceMatrix, FactorId};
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
    /// - `factor_ids` contains duplicates
    /// - any diagonal entry is not `Some(1.0)` (within `1e-9`) or `None`
    /// - an inactive (`None` diagonal) axis has a `Some(_)` entry
    /// - active entries violate finiteness, symmetry (`1e-9`), `[-1, 1]`, or PSD admissibility.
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
            return Ok(Self::identity(Vec::new()));
        }
        let flat = covariance_to_correlation(covariance.as_slice(), n)?;
        let data = flat.chunks(n).map(|row| row.to_vec()).collect();
        Self::new(covariance.factor_ids().to_vec(), data)
    }

    /// Construct an identity correlation matrix for active factors with the given IDs.
    #[must_use]
    pub fn identity(factor_ids: Vec<FactorId>) -> Self {
        let n = factor_ids.len();
        let data = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| Some(if i == j { 1.0 } else { 0.0 }))
                    .collect()
            })
            .collect();
        Self { factor_ids, data }
    }

    /// Check the structural and PSD validity of `&self`.
    ///
    /// # Errors
    ///
    /// Returns `Err` for duplicate factor IDs, shape mismatch, non-finite or out-of-range
    /// values, inconsistent zero-variance masks, asymmetry beyond `1e-9`, or active-block
    /// PSD validation failure.
    pub(crate) fn check_structure(&self) -> finstack_quant_core::Result<()> {
        let n = self.factor_ids.len();
        let mut seen = std::collections::BTreeSet::new();
        for fid in &self.factor_ids {
            if !seen.insert(fid) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FactorCorrelationMatrix: duplicate factor_id {fid:?}"
                )));
            }
        }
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
            match row[i] {
                Some(diag) => {
                    if !diag.is_finite() || (diag - 1.0).abs() > 1e-9 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "FactorCorrelationMatrix: diagonal entry [{i}][{i}] = {diag}, expected 1.0"
                        )));
                    }
                    active_axis.push(true);
                }
                None => active_axis.push(false),
            }
        }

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
                    (true, Some(val)) => {
                        if !val.is_finite() || (i != j && val.abs() > 1.0 + 1e-10) {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "FactorCorrelationMatrix: entry [{i}][{j}] = {val} is invalid or outside [-1, 1]"
                            )));
                        }
                    }
                    (false, None) => {}
                }
            }
        }

        for i in 0..n {
            for j in (i + 1)..n {
                if let (Some(lo), Some(hi)) = (self.data[i][j], self.data[j][i])
                    && (lo - hi).abs() > 1e-9
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "FactorCorrelationMatrix: not symmetric at [{i}][{j}]: {lo} vs {hi}"
                    )));
                }
            }
        }

        let active_indices: Vec<usize> = active_axis
            .iter()
            .enumerate()
            .filter_map(|(idx, &active)| active.then_some(idx))
            .collect();
        let k = active_indices.len();
        if k > 0 {
            let mut active_flat = Vec::with_capacity(k * k);
            for (ai, &i) in active_indices.iter().enumerate() {
                for (aj, &j) in active_indices.iter().enumerate() {
                    if ai == aj {
                        active_flat.push(1.0);
                    } else {
                        let lo = self.data[i][j].unwrap_or(0.0);
                        let hi = self.data[j][i].unwrap_or(0.0);
                        let sym = 0.5 * (lo + hi);
                        active_flat.push(sym.clamp(-1.0, 1.0));
                    }
                }
            }
            validate_correlation_matrix(&active_flat, k, 1e-10).map_err(|e| {
                finstack_quant_core::Error::Validation(format!(
                    "FactorCorrelationMatrix: active block is not positive semidefinite: {e}"
                ))
            })?;
        }

        Ok(())
    }
}
