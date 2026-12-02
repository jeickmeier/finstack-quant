//! PCA decomposition of yield curve changes.
//!
//! Extracts orthogonal principal components from historical yield changes,
//! typically interpreted as level, slope, and curvature shocks. Enables
//! scenario generation, P&L attribution, and risk decomposition along
//! independent curve dimensions.
//!
//! # Model
//!
//! Given a T x N matrix of yield changes Delta_y, PCA finds orthogonal
//! directions (loadings) such that:
//! ```text
//! Delta_y(t) ~ sum_{k=1}^{K} score_k(t) * loading_k
//! ```
//!
//! where loadings are eigenvectors of the covariance matrix of Delta_y,
//! ordered by eigenvalue (variance explained, descending).
//!
//! # References
//!
//! - Litterman, R., & Scheinkman, J. (1991). "Common Factors Affecting
//!   Bond Returns." *Journal of Fixed Income*, 1(1), 54-61. `docs/REFERENCES.md#litterman-scheinkman-1991`
//! - Rebonato, R. (2018). *Bond Pricing and Yield Curve Modeling:
//!   A Structural Approach*. Cambridge UP. Ch. 4. `docs/REFERENCES.md#rebonato-2004-volatility-correlation`

use nalgebra::{DMatrix, DVector, SymmetricEigen};
use serde::{Deserialize, Serialize};

use super::types::{YieldPanel, rows_to_dmatrix, validate_tenors};

fn validate_components(
    eigenvalues: &[f64],
    variance_explained: &[f64],
    cumulative_variance: &[f64],
) -> finstack_quant_core::Result<()> {
    let k = eigenvalues.len();
    if k == 0 || variance_explained.len() != k || cumulative_variance.len() != k {
        return Err(finstack_quant_core::Error::Validation(
            "YieldPca component eigenvalues and variance vectors must be nonempty and aligned"
                .into(),
        ));
    }
    if eigenvalues.iter().any(|v| !v.is_finite() || *v < 0.0)
        || eigenvalues.windows(2).any(|pair| pair[0] < pair[1])
        || variance_explained
            .iter()
            .chain(cumulative_variance.iter())
            .any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0 + 1e-10)
        || cumulative_variance.windows(2).any(|pair| pair[0] > pair[1])
    {
        return Err(finstack_quant_core::Error::Validation(
            "YieldPca requires descending non-negative finite eigenvalues and valid explained-variance fractions".into(),
        ));
    }
    Ok(())
}

/// Serializable view of the leading components of a [`YieldPca`] fit.
///
/// Produced by [`YieldPca::truncated`]; this is the wire form the language
/// bindings hand out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawYieldPcaView")]
#[cfg_attr(feature = "json-schema", schemars(!try_from))]
pub struct YieldPcaView {
    /// Row-major loadings `loadings[tenor][k]` for the leading components.
    pub loadings: Vec<Vec<f64>>,
    /// Row-major scores `scores[t][k]` (one row per yield-change observation).
    pub scores: Vec<Vec<f64>>,
    /// Leading eigenvalues in descending order.
    pub eigenvalues: Vec<f64>,
    /// Fraction of total variance explained by each leading component.
    pub explained_variance_ratio: Vec<f64>,
    /// Cumulative explained-variance fraction through each leading component.
    pub cumulative_variance: Vec<f64>,
    /// Column means subtracted from the yield changes before PCA (one per tenor).
    pub mean_change: Vec<f64>,
    /// Tenor grid in years, in loading-row order.
    pub tenors: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldPcaView {
    loadings: Vec<Vec<f64>>,
    scores: Vec<Vec<f64>>,
    eigenvalues: Vec<f64>,
    explained_variance_ratio: Vec<f64>,
    cumulative_variance: Vec<f64>,
    mean_change: Vec<f64>,
    tenors: Vec<f64>,
}

impl TryFrom<RawYieldPcaView> for YieldPcaView {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldPcaView) -> finstack_quant_core::Result<Self> {
        validate_tenors(&raw.tenors)?;
        validate_components(
            &raw.eigenvalues,
            &raw.explained_variance_ratio,
            &raw.cumulative_variance,
        )?;
        let (n, k) = (raw.tenors.len(), raw.eigenvalues.len());
        if n < 2
            || k > n
            || raw.loadings.len() != n
            || raw.mean_change.len() != n
            || raw.scores.len() < 2
            || raw
                .loadings
                .iter()
                .chain(raw.scores.iter())
                .any(|row| row.len() != k || row.iter().any(|v| !v.is_finite()))
            || raw.mean_change.iter().any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldPcaView loadings, scores, means, tenors, and components must have aligned finite dimensions".into(),
            ));
        }
        Ok(Self {
            loadings: raw.loadings,
            scores: raw.scores,
            eigenvalues: raw.eigenvalues,
            explained_variance_ratio: raw.explained_variance_ratio,
            cumulative_variance: raw.cumulative_variance,
            mean_change: raw.mean_change,
            tenors: raw.tenors,
        })
    }
}

fn pca_loadings_table(
    tenors: &[f64],
    n_components: usize,
    value: impl Fn(usize, usize) -> f64,
) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let mut columns = Vec::with_capacity(n_components + 1);
    columns.push(TableColumn::new(
        "tenor",
        TableColumnData::Float64(tenors.to_vec()),
    ));
    for k in 0..n_components {
        let col: Vec<f64> = (0..tenors.len()).map(|i| value(i, k)).collect();
        columns.push(TableColumn::new(
            format!("PC{}", k + 1),
            TableColumnData::Float64(col),
        ));
    }
    TableEnvelope::new(columns, Default::default())
}

impl YieldPcaView {
    /// Export truncated PCA loadings as a table indexed by `tenor` with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        let n_components = self.loadings.first().map_or(0, Vec::len);
        pca_loadings_table(&self.tenors, n_components, |i, k| self.loadings[i][k])
    }

    /// Export truncated PCA factor scores as a table with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_scores_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let n_components = self.eigenvalues.len();
        let mut columns = Vec::with_capacity(n_components);
        for k in 0..n_components {
            let col: Vec<f64> = self.scores.iter().map(|row| row[k]).collect();
            columns.push(TableColumn::new(
                format!("PC{}", k + 1),
                TableColumnData::Float64(col),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

/// PCA decomposition of yield curve changes.
///
/// See module-level documentation for details.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawYieldPca")]
#[cfg_attr(feature = "json-schema", schemars(!try_from))]
pub struct YieldPca {
    /// Eigenvalues in descending order (one per tenor, including zero-variance components).
    eigenvalues: Vec<f64>,
    /// Loadings matrix: N tenors x K components (columns are eigenvectors).
    #[cfg_attr(feature = "json-schema", schemars(with = "(Vec<f64>, usize, usize)"))]
    loadings: DMatrix<f64>,
    /// Scores matrix: (T-1) dates x K components.
    #[cfg_attr(feature = "json-schema", schemars(with = "(Vec<f64>, usize, usize)"))]
    scores: DMatrix<f64>,
    /// Tenor grid (length N).
    tenors: Vec<f64>,
    /// Fraction of total variance explained by each component.
    variance_explained: Vec<f64>,
    /// Cumulative fraction of variance explained.
    cumulative_variance: Vec<f64>,
    /// Mean yield change vector (length N), subtracted before PCA.
    #[cfg_attr(feature = "json-schema", schemars(with = "(Vec<f64>, usize, ())"))]
    mean_change: DVector<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldPca {
    eigenvalues: Vec<f64>,
    loadings: DMatrix<f64>,
    scores: DMatrix<f64>,
    tenors: Vec<f64>,
    variance_explained: Vec<f64>,
    cumulative_variance: Vec<f64>,
    mean_change: DVector<f64>,
}

impl TryFrom<RawYieldPca> for YieldPca {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldPca) -> finstack_quant_core::Result<Self> {
        validate_tenors(&raw.tenors)?;
        validate_components(
            &raw.eigenvalues,
            &raw.variance_explained,
            &raw.cumulative_variance,
        )?;
        let n = raw.tenors.len();
        if n < 2
            || raw.eigenvalues.len() != n
            || raw.loadings.shape() != (n, n)
            || raw.scores.nrows() < 2
            || raw.scores.ncols() != n
            || raw.mean_change.len() != n
            || raw
                .loadings
                .iter()
                .chain(raw.scores.iter())
                .chain(raw.mean_change.iter())
                .any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldPca loadings, scores, means, tenors, and components must have aligned finite dimensions".into(),
            ));
        }
        Ok(Self {
            eigenvalues: raw.eigenvalues,
            loadings: raw.loadings,
            scores: raw.scores,
            tenors: raw.tenors,
            variance_explained: raw.variance_explained,
            cumulative_variance: raw.cumulative_variance,
            mean_change: raw.mean_change,
        })
    }
}

impl YieldPca {
    /// Export full PCA loadings as a table indexed by `tenor` with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        pca_loadings_table(&self.tenors, self.loadings.ncols(), |i, k| {
            self.loadings[(i, k)]
        })
    }

    /// Fit PCA to a yield panel.
    ///
    /// Computes first differences of the yield panel, then performs
    /// eigendecomposition of the sample covariance matrix.
    ///
    /// # Errors
    /// - Fewer than 3 observations (need at least 2 yield changes)
    /// - Fewer than 2 tenors
    /// - Covariance matrix is degenerate (all-zero yield changes)
    ///
    /// # Arguments
    ///
    /// * `panel` - Aligned feature panel whose observations are transformed.
    pub fn fit(panel: &YieldPanel) -> finstack_quant_core::Result<Self> {
        Self::fit_changes(panel.yield_changes(), panel.tenors.clone())
    }

    /// Fit PCA directly from row-major yield changes.
    ///
    /// The changes are decomposed as supplied; no level panel is rebuilt.
    /// Changes alone do not identify the maturities, so [`Self::tenors`]
    /// reports the 1-based column positions `1..=N` as placeholders, not
    /// year fractions. Use [`Self::fit`] with a [`YieldPanel`] when the
    /// tenor grid should be carried on the result.
    ///
    /// # Errors
    /// - Yield-change rows are empty or ragged, or hold a non-finite value
    /// - Fewer than two yield-change rows or fewer than two tenors are supplied
    /// - The covariance matrix is degenerate
    ///
    /// # Arguments
    ///
    /// * `yield_changes` - `yield_changes[date_idx][tenor_idx]` first
    ///   differences of decimal yields, one row per observation interval and
    ///   one column per tenor.
    pub fn fit_yield_changes(yield_changes: Vec<Vec<f64>>) -> finstack_quant_core::Result<Self> {
        let changes = rows_to_dmatrix(&yield_changes, "yield_changes")?;
        for (i, row) in yield_changes.iter().enumerate() {
            if let Some(j) = row.iter().position(|change| !change.is_finite()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Non-finite yield change at row {i}, col {j}: {}",
                    row[j]
                )));
            }
        }
        let tenors = (1..=changes.ncols()).map(|i| i as f64).collect();
        Self::fit_changes(changes, tenors)
    }

    /// Eigendecomposition of the sample covariance of `changes` (one row per
    /// observation interval, one column per entry of `tenors`).
    fn fit_changes(changes: DMatrix<f64>, tenors: Vec<f64>) -> finstack_quant_core::Result<Self> {
        let n = changes.ncols();
        let m = changes.nrows();

        if n < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 2 tenors for PCA, got {n}"
            )));
        }
        if m < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 3 observations for PCA (to get 2 yield changes), got {}",
                m + 1
            )));
        }

        let mut mean_change = DVector::zeros(n);
        for j in 0..n {
            let mut sum = 0.0;
            for i in 0..m {
                sum += changes[(i, j)];
            }
            mean_change[j] = sum / m as f64;
        }

        let mut centered = changes;
        for i in 0..m {
            for j in 0..n {
                centered[(i, j)] -= mean_change[j];
            }
        }

        // Sample covariance matrix: (1/(m-1)) * centered' * centered
        let ct = centered.transpose();
        let cov = (&ct * &centered) / (m as f64 - 1.0).max(1.0);

        let trace = (0..n).map(|i| cov[(i, i)]).sum::<f64>();
        if !trace.is_finite() || trace < 1e-30 {
            return Err(finstack_quant_core::Error::Validation(
                "Covariance matrix is degenerate (all-zero yield changes)".into(),
            ));
        }

        let eigen = SymmetricEigen::new(cov);

        // nalgebra returns eigenvalues in ascending order; we want descending
        let k = n; // number of components = number of tenors
        let raw_eigenvalues = eigen.eigenvalues;
        let raw_eigenvectors = eigen.eigenvectors;

        let mut indices: Vec<usize> = (0..k).collect();
        indices.sort_by(|&a, &b| {
            raw_eigenvalues[b]
                .partial_cmp(&raw_eigenvalues[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut eigenvalues = Vec::with_capacity(k);
        let mut loadings = DMatrix::zeros(n, k);

        for (new_col, &old_col) in indices.iter().enumerate() {
            let ev = raw_eigenvalues[old_col].max(0.0); // clamp negative eigenvalues
            eigenvalues.push(ev);
            for row in 0..n {
                loadings[(row, new_col)] = raw_eigenvectors[(row, old_col)];
            }
        }

        // Enforce sign convention: first non-trivial element of each loading
        // should be positive (convention for interpretability)
        for col in 0..k {
            let first_nonzero = (0..n)
                .find(|&row| loadings[(row, col)].abs() > 1e-12)
                .unwrap_or(0);
            if loadings[(first_nonzero, col)] < 0.0 {
                for row in 0..n {
                    loadings[(row, col)] = -loadings[(row, col)];
                }
            }
        }

        let scores = &centered * &loadings;

        let total_var: f64 = eigenvalues.iter().sum();
        let variance_explained: Vec<f64> = eigenvalues
            .iter()
            .map(|&ev| if total_var > 0.0 { ev / total_var } else { 0.0 })
            .collect();

        let mut cumulative_variance = Vec::with_capacity(k);
        let mut cum = 0.0;
        for &ve in &variance_explained {
            cum += ve;
            cumulative_variance.push(cum);
        }

        Ok(Self {
            eigenvalues,
            loadings,
            scores,
            tenors,
            variance_explained,
            cumulative_variance,
            mean_change,
        })
    }

    /// The leading `n_components` components as plain nested vectors.
    ///
    /// Row-major `loadings[tenor][k]` and `scores[t][k]` are truncated to
    /// `n_components`; `eigenvalues`, `explained_variance_ratio` and
    /// `cumulative_variance` are the leading `n_components` entries.
    ///
    /// # Arguments
    ///
    /// * `n_components` - Number of leading components to keep, in
    ///   `1..=num_components()`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `n_components`
    /// is zero or exceeds [`Self::num_components`].
    pub fn truncated(&self, n_components: usize) -> finstack_quant_core::Result<YieldPcaView> {
        if n_components == 0 || n_components > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "n_components must be in [1, {}], got {n_components}",
                self.num_components()
            )));
        }
        let take_cols = |m: &DMatrix<f64>| -> Vec<Vec<f64>> {
            (0..m.nrows())
                .map(|row| (0..n_components).map(|k| m[(row, k)]).collect())
                .collect()
        };
        Ok(YieldPcaView {
            loadings: take_cols(self.loadings()),
            scores: take_cols(self.scores()),
            eigenvalues: self.eigenvalues()[..n_components].to_vec(),
            explained_variance_ratio: self.variance_explained()[..n_components].to_vec(),
            cumulative_variance: self.cumulative_variance()[..n_components].to_vec(),
            mean_change: self.mean_change().iter().copied().collect(),
            tenors: self.tenors().to_vec(),
        })
    }

    /// Number of components extracted (min(T-1, N)).
    #[must_use]
    pub fn num_components(&self) -> usize {
        self.eigenvalues.len()
    }

    /// Eigenvalues in descending order.
    #[must_use]
    pub fn eigenvalues(&self) -> &[f64] {
        &self.eigenvalues
    }

    /// Loading vectors: N x K matrix. Column k is the k-th loading vector.
    #[must_use]
    pub fn loadings(&self) -> &DMatrix<f64> {
        &self.loadings
    }

    /// Loading vector for component k (0-indexed). Length N.
    ///
    /// # Errors
    /// - k >= num_components
    pub fn loading(&self, k: usize) -> finstack_quant_core::Result<DVector<f64>> {
        if k >= self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Component index {k} out of range (have {} components)",
                self.num_components()
            )));
        }
        Ok(self.loadings.column(k).into_owned())
    }

    /// Score time series: (T-1) x K matrix. Column k is the k-th score series.
    #[must_use]
    pub fn scores(&self) -> &DMatrix<f64> {
        &self.scores
    }

    /// Fraction of variance explained by each component.
    #[must_use]
    pub fn variance_explained(&self) -> &[f64] {
        &self.variance_explained
    }

    /// Cumulative fraction of variance explained.
    #[must_use]
    pub fn cumulative_variance(&self) -> &[f64] {
        &self.cumulative_variance
    }

    /// Number of components needed to explain at least `threshold` fraction
    /// of total variance.
    #[must_use]
    pub fn components_for_threshold(&self, threshold: f64) -> usize {
        for (i, &cv) in self.cumulative_variance.iter().enumerate() {
            if cv >= threshold {
                return i + 1;
            }
        }
        self.num_components()
    }

    /// Generate a yield change scenario by shocking principal components.
    ///
    /// Reconstructs a yield change vector as:
    ///   Delta_y = sum_k shocks\[k\] * sqrt(eigenvalue_k) * loading_k
    ///
    /// where shocks are in units of standard deviations.
    ///
    /// # Errors
    /// - shocks length exceeds num_components
    pub fn scenario(&self, shocks: &[f64]) -> finstack_quant_core::Result<Vec<f64>> {
        if shocks.len() > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Shocks length {} exceeds number of components {}",
                shocks.len(),
                self.num_components()
            )));
        }
        if shocks.iter().any(|s| !s.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "PCA scenario shocks must be finite".into(),
            ));
        }

        let n = self.tenors.len();
        let mut result = vec![0.0; n];

        for (k, &shock) in shocks.iter().enumerate() {
            let sigma_k = self.eigenvalues[k].max(0.0).sqrt();
            for (i, value) in result.iter_mut().enumerate() {
                *value += shock * sigma_k * self.loadings[(i, k)];
            }
        }

        Ok(result)
    }

    /// Reconstruct yield changes from a truncated set of K components.
    ///
    /// # Errors
    /// - num_components == 0 or exceeds available components
    pub fn reconstruct(&self, num_components: usize) -> finstack_quant_core::Result<DMatrix<f64>> {
        if num_components == 0 || num_components > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "num_components must be in [1, {}], got {num_components}",
                self.num_components()
            )));
        }

        let m = self.scores.nrows();
        let n = self.tenors.len();

        // Reconstruct: scores[:, :K] * loadings[:, :K]'
        let scores_k = self.scores.columns(0, num_components);
        let loadings_k = self.loadings.columns(0, num_components);
        let reconstructed = scores_k * loadings_k.transpose();

        let mut result = DMatrix::zeros(m, n);
        for i in 0..m {
            for j in 0..n {
                result[(i, j)] = reconstructed[(i, j)] + self.mean_change[j];
            }
        }

        Ok(result)
    }

    /// Apply a scenario shock to a base yield curve, producing shifted yields.
    ///
    /// # Errors
    /// - base_yields length != N
    /// - shocks length exceeds num_components
    pub fn apply_scenario(
        &self,
        base_yields: &[f64],
        shocks: &[f64],
    ) -> finstack_quant_core::Result<Vec<f64>> {
        let n = self.tenors.len();
        if base_yields.len() != n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "base_yields length {} does not match number of tenors {n}",
                base_yields.len()
            )));
        }
        if base_yields.iter().any(|y| !y.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "base_yields must be finite".into(),
            ));
        }

        let delta = self.scenario(shocks)?;
        Ok(base_yields
            .iter()
            .zip(delta.iter())
            .map(|(b, d)| b + d)
            .collect())
    }

    /// Tenor grid.
    #[must_use]
    pub fn tenors(&self) -> &[f64] {
        &self.tenors
    }

    /// Mean yield change vector (length N).
    #[must_use]
    pub fn mean_change(&self) -> &DVector<f64> {
        &self.mean_change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::DMatrix;

    /// Generate synthetic yield changes from known orthogonal factors.
    ///
    /// Creates a T x N yield level matrix whose first differences are
    /// driven by `num_factors` orthogonal loadings with specified variances.
    fn make_synthetic_panel(
        num_dates: usize,
        tenors: &[f64],
        factor_variances: &[f64],
    ) -> YieldPanel {
        let n = tenors.len();
        let k = factor_variances.len();
        let m = num_dates - 1; // number of yield changes

        // Deterministic "random" scores using sin/cos patterns
        let mut scores = DMatrix::zeros(m, k);
        for t in 0..m {
            for f in 0..k {
                scores[(t, f)] =
                    ((t as f64 + 1.0) * (f as f64 + 1.0) * 0.7).sin() * factor_variances[f].sqrt();
            }
        }

        // Construct orthogonal loadings via a simple scheme
        let mut loadings = DMatrix::zeros(n, k);
        for f in 0..k {
            for i in 0..n {
                loadings[(i, f)] = match f {
                    0 => 1.0 / (n as f64).sqrt(), // level: flat
                    1 => {
                        // slope: linearly decreasing
                        let x = 2.0 * (i as f64) / (n as f64 - 1.0) - 1.0;
                        -x / (n as f64).sqrt()
                    }
                    2 => {
                        // curvature: quadratic
                        let x = 2.0 * (i as f64) / (n as f64 - 1.0) - 1.0;
                        (1.0 - 3.0 * x * x) / (n as f64).sqrt()
                    }
                    _ => 0.0,
                };
            }
        }

        // yield changes = scores * loadings'
        let changes = &scores * loadings.transpose();

        // Integrate to levels (cumsum + base)
        let mut yields = DMatrix::zeros(num_dates, n);
        for j in 0..n {
            yields[(0, j)] = 0.03 + 0.001 * (j as f64); // base curve
        }
        for i in 0..m {
            for j in 0..n {
                yields[(i + 1, j)] = yields[(i, j)] + changes[(i, j)];
            }
        }

        YieldPanel::new(yields, tenors.to_vec(), None).unwrap()
    }

    fn standard_tenors() -> Vec<f64> {
        vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0]
    }

    #[test]
    fn pca_fit_basic() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(52, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        assert_eq!(pca.num_components(), tenors.len());
        assert_eq!(pca.tenors().len(), tenors.len());
        assert_eq!(pca.eigenvalues().len(), tenors.len());

        for i in 1..pca.eigenvalues().len() {
            assert!(
                pca.eigenvalues()[i] <= pca.eigenvalues()[i - 1] + 1e-15,
                "Eigenvalues not descending at index {i}"
            );
        }

        let total: f64 = pca.variance_explained().iter().sum();
        assert!((total - 1.0).abs() < 1e-10);

        for i in 1..pca.cumulative_variance().len() {
            assert!(pca.cumulative_variance()[i] >= pca.cumulative_variance()[i - 1] - 1e-15);
        }
    }

    fn pinned_changes() -> Vec<Vec<f64>> {
        (0..9)
            .map(|t| {
                (0..4)
                    .map(|j| {
                        let x = (t as f64 + 1.0) * (j as f64 + 1.0);
                        0.001 * (x * 0.7).sin() + 0.0004 * (x * 0.31).cos() - 0.0001 * j as f64
                    })
                    .collect()
            })
            .collect()
    }

    fn assert_close(actual: f64, expected: f64) {
        let scale = expected.abs().max(1e-300);
        assert!(
            ((actual - expected) / scale).abs() < 1e-12,
            "{actual:e} vs pinned {expected:e}"
        );
    }

    /// Pins captured when `fit_yield_changes` still integrated the changes
    /// into a level panel and differenced them again. Fitting the changes
    /// directly removes that round trip, so results agree to floating-point
    /// noise (1e-12 relative) rather than bit for bit.
    #[test]
    fn fit_yield_changes_reproduces_the_level_round_trip_results() {
        let pca = YieldPca::fit_yield_changes(pinned_changes()).unwrap();

        let eigenvalues = [
            1.055981924606919e-6,
            8.442745805936783e-7,
            6.267413491204975e-7,
            4.68981098875056e-7,
        ];
        let variance_explained = [
            0.352466402836503,
            0.2818025739776959,
            0.20919417623140554,
            0.15653684695439554,
        ];
        let mean_change = [
            6.849969446589403e-6,
            -0.00014822655957679386,
            -0.00019181831635650952,
            -0.00034553700826074206,
        ];
        let loadings = [
            vec![
                0.9206130839661846,
                0.017510200302497638,
                0.18063150760068367,
                0.3457415233632509,
            ],
            vec![
                0.2724105331443984,
                -0.6229759605048468,
                0.0692772385215657,
                -0.729995971418935,
            ],
            vec![
                -0.2796537009744855,
                -0.5639348207188076,
                0.6419365983665702,
                0.4378227143372939,
            ],
            vec![
                0.007606483650721816,
                -0.5418227233138866,
                -0.7419503530306366,
                0.39481635166860607,
            ],
        ];
        let scores = [
            vec![
                0.001005625724220893,
                -0.001722541131161227,
                0.0006017591155451812,
                4.0418432536739056e-5,
            ],
            vec![
                0.0016114746058386953,
                0.000751987435289683,
                0.00030188762686492724,
                -0.0007146706845834998,
            ],
            vec![
                0.0008600643497129949,
                0.0005038425950250538,
                -0.0005219388114502738,
                0.0011255885684793325,
            ],
            vec![
                2.7498094595144394e-5,
                0.0007321621109878491,
                0.0009688013647787895,
                0.0007084056035010233,
            ],
            vec![
                2.7839410415840665e-5,
                -0.00045908956879923474,
                -0.0016924211767795421,
                -0.00017701447004363766,
            ],
            vec![
                -0.0008566322148343199,
                -0.00018852371264143117,
                0.0005776232139149116,
                -0.0008819027620784428,
            ],
            vec![
                -0.0015847187344957066,
                -0.0006593009428068896,
                0.0002147179248450164,
                0.0006269882288659027,
            ],
            vec![
                -0.0009047568411239273,
                0.001298015309211864,
                -0.00017939241234225605,
                -0.00032138490497099243,
            ],
            vec![
                -0.00018639439432961447,
                -0.00025655209510566727,
                -0.00027103684537675406,
                -0.00040642801170642486,
            ],
        ];

        assert_eq!(pca.tenors(), [1.0, 2.0, 3.0, 4.0]);
        for (actual, expected) in pca.eigenvalues().iter().zip(eigenvalues) {
            assert_close(*actual, expected);
        }
        for (actual, expected) in pca.variance_explained().iter().zip(variance_explained) {
            assert_close(*actual, expected);
        }
        for (actual, expected) in pca.mean_change().iter().zip(mean_change) {
            assert_close(*actual, expected);
        }
        for (actual_row, expected_row) in finstack_quant_core::math::linalg::rows_of(pca.loadings())
            .iter()
            .zip(&loadings)
        {
            for (actual, expected) in actual_row.iter().zip(expected_row) {
                assert_close(*actual, *expected);
            }
        }
        for (actual_row, expected_row) in finstack_quant_core::math::linalg::rows_of(pca.scores())
            .iter()
            .zip(&scores)
        {
            for (actual, expected) in actual_row.iter().zip(expected_row) {
                assert_close(*actual, *expected);
            }
        }
    }

    #[test]
    fn fit_yield_changes_rejects_non_finite_and_too_short_input() {
        let mut changes = pinned_changes();
        changes[2][1] = f64::NAN;
        let err = YieldPca::fit_yield_changes(changes).expect_err("NaN change must be rejected");
        assert!(err.to_string().contains("row 2, col 1"), "{err}");
        assert!(YieldPca::fit_yield_changes(vec![vec![0.001, 0.002]]).is_err());
        assert!(YieldPca::fit_yield_changes(vec![vec![0.001], vec![0.002]]).is_err());
        assert!(YieldPca::fit_yield_changes(Vec::new()).is_err());
    }

    #[test]
    fn fit_yield_changes_matches_panel_fit() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(52, &tenors, &[0.01, 0.005, 0.002]);
        let rows = finstack_quant_core::math::linalg::rows_of(&panel.yield_changes());

        let from_panel = YieldPca::fit(&panel).unwrap();
        let from_changes = YieldPca::fit_yield_changes(rows).unwrap();

        for (a, b) in from_panel
            .eigenvalues()
            .iter()
            .zip(from_changes.eigenvalues())
        {
            assert!((a - b).abs() < 1e-14);
        }
    }

    #[test]
    fn pca_three_factor_explains_most_variance() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(100, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        assert!(
            pca.cumulative_variance()[2] > 0.90,
            "First 3 PCs explain only {:.1}% of variance",
            pca.cumulative_variance()[2] * 100.0
        );
    }

    #[test]
    fn pca_components_for_threshold() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(100, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        let k = pca.components_for_threshold(0.99);
        assert!(k <= pca.num_components());
        assert!(k >= 1);
    }

    #[test]
    fn pca_reconstruction_fidelity() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(50, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        let changes = panel.yield_changes();
        let reconstructed = pca.reconstruct(pca.num_components()).unwrap();

        let m = changes.nrows();
        let n = changes.ncols();
        for i in 0..m {
            for j in 0..n {
                assert!(
                    (changes[(i, j)] - reconstructed[(i, j)]).abs() < 1e-8,
                    "Reconstruction error at ({i}, {j}): original={}, reconstructed={}",
                    changes[(i, j)],
                    reconstructed[(i, j)]
                );
            }
        }
    }

    #[test]
    fn pca_scenario_round_trip() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(50, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        for component in 0..pca.num_components() {
            let mut shocks = vec![0.0; pca.num_components()];
            shocks[component] = 1.0;
            let delta = pca.scenario(&shocks).unwrap();
            assert_eq!(delta.len(), tenors.len());

            let magnitude = delta.iter().map(|value| value * value).sum::<f64>().sqrt();
            let expected = pca.eigenvalues()[component].sqrt();
            let tolerance = 1e-12 + 1e-10 * expected.abs();
            assert!(
                (magnitude - expected).abs() <= tolerance,
                "component {component} scenario norm {magnitude} differs from sqrt(eigenvalue) {expected}"
            );
        }

        for left in 0..pca.num_components() {
            let left_loading = pca.loading(left).unwrap();
            for right in 0..pca.num_components() {
                let right_loading = pca.loading(right).unwrap();
                let expected = if left == right { 1.0 } else { 0.0 };
                let dot = left_loading.dot(&right_loading);
                assert!(
                    (dot - expected).abs() <= 1e-10,
                    "loading dot product ({left}, {right}) was {dot}, expected {expected}"
                );
            }
        }
    }

    #[test]
    fn pca_apply_scenario() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(50, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        let base: Vec<f64> = tenors.iter().map(|&t| 0.03 + 0.002 * t).collect();
        let shocked = pca.apply_scenario(&base, &[2.0, -1.0]).unwrap();

        assert_eq!(shocked.len(), tenors.len());
        let max_diff: f64 = base
            .iter()
            .zip(shocked.iter())
            .map(|(b, s)| (b - s).abs())
            .fold(0.0_f64, f64::max);
        assert!(max_diff > 0.0, "Scenario had no effect");
    }

    #[test]
    fn pca_loading_access() {
        let tenors = standard_tenors();
        let panel = make_synthetic_panel(50, &tenors, &[0.01, 0.005, 0.002]);
        let pca = YieldPca::fit(&panel).unwrap();

        let l0 = pca.loading(0).unwrap();
        assert_eq!(l0.len(), tenors.len());

        assert!(pca.loading(tenors.len()).is_err());
    }

    #[test]
    fn pca_too_few_observations() {
        let data = DMatrix::from_row_slice(2, 3, &[0.01, 0.02, 0.03, 0.02, 0.03, 0.04]);
        let panel = YieldPanel::new(data, vec![1.0, 2.0, 3.0], None).unwrap();
        assert!(YieldPca::fit(&panel).is_err());
    }

    #[test]
    fn pca_too_few_tenors() {
        let data = DMatrix::from_row_slice(5, 1, &[0.01, 0.02, 0.03, 0.04, 0.05]);
        let panel = YieldPanel::new(data, vec![1.0], None);
        if let Ok(p) = panel {
            assert!(YieldPca::fit(&p).is_err());
        }
    }

    #[test]
    fn pca_scenario_too_many_shocks() {
        let tenors = vec![1.0, 2.0, 5.0];
        let data = DMatrix::from_fn(10, 3, |i, j| {
            0.03 + 0.001 * ((i as f64) * (j as f64 + 1.0) * 0.7).sin()
                + 0.002 * (j as f64)
                + 0.001 * (i as f64)
        });
        let panel = YieldPanel::new(data, tenors, None).unwrap();
        let pca = YieldPca::fit(&panel).unwrap();

        // More shocks than components should error
        assert!(pca.scenario(&[1.0, 2.0, 3.0, 4.0]).is_err());
    }

    #[test]
    fn pca_reconstruct_invalid_components() {
        let tenors = vec![1.0, 2.0, 5.0];
        let data = DMatrix::from_fn(10, 3, |i, j| {
            0.03 + 0.001 * ((i as f64) * (j as f64 + 1.0) * 0.7).sin()
                + 0.002 * (j as f64)
                + 0.001 * (i as f64)
        });
        let panel = YieldPanel::new(data, tenors, None).unwrap();
        let pca = YieldPca::fit(&panel).unwrap();

        assert!(pca.reconstruct(0).is_err());
        assert!(pca.reconstruct(pca.num_components() + 1).is_err());
    }
}
