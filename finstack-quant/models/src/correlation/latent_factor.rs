//! Factor models for correlated behavior in credit portfolios.
//!
//! **Naming note:** This module's [`LatentFactorKind`] enum is distinct from the
//! portfolio-risk factor framework in the `finstack-quant-factor` crate.
//! Here, "factor model" refers to *latent-variable models* used to generate
//! correlated default/prepayment events in Monte Carlo simulations (the
//! Gaussian copula family). The core/portfolio factor model instead provides
//! market-risk factor definitions, covariance, and sensitivity-based Euler
//! risk decomposition.
//!
//! Factor models drive the correlation between prepayment and default events
//! through common systematic factors. This module provides:
//!
//! - [`LatentFactorKind`] enum: Closed dispatch over the concrete factor models
//! - [`LatentSingleFactor`]: One-factor model (common market factor)
//! - [`LatentTwoFactor`]: Two-factor model (prepayment + credit factors)
//! - [`LatentMultiFactor`]: N-factor model with custom correlation matrix
//!
//! Innovation order is credit then prepayment residual for a named pair.
//! For authored matrices both axes follow the supplied labels. Systematic
//! variance for standardized correlated exposures is βᵀRβ. A zero scale
//! suppresses that output and leaves its Pearson correlation undefined.
//!
//! # References
//!
//! - Factor-model and covariance interpretation: `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
//!
//! - Portfolio-risk and dependence context: `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//!

use crate::correlation::{Error, Result};
use finstack_quant_core::math::linalg::{CorrelationError, PsdFactor, factor_correlation_matrix};

/// Closed enum over the concrete factor models for correlated behavior.
///
/// Replaces a former `FactorModel` trait object: the set of factor models is
/// fixed and small, so a `match`-dispatched enum avoids the heap allocation
/// and dynamic dispatch of `Box<dyn FactorModel>` while keeping the same
/// six-method query surface.
#[derive(Debug, Clone)]
pub enum LatentFactorKind {
    /// Single common-market-factor model.
    Single(LatentSingleFactor),
    /// Two-factor prepayment/credit model.
    Two(LatentTwoFactor),
    /// N-factor model with a custom correlation matrix.
    Multi(LatentMultiFactor),
}

impl LatentFactorKind {
    /// Number of factors in the model.
    ///
    /// # Returns
    ///
    /// The number of systematic factors in the model.
    #[must_use]
    pub fn num_factors(&self) -> usize {
        match self {
            LatentFactorKind::Single(m) => m.num_factors(),
            LatentFactorKind::Two(m) => m.num_factors(),
            LatentFactorKind::Multi(m) => m.num_factors(),
        }
    }

    /// Get the factor correlation matrix (flattened row-major).
    ///
    /// For n factors, returns n×n values where element `matrix[i,j] = correlation(Zᵢ, Zⱼ)`.
    ///
    /// # Returns
    ///
    /// The factor correlation matrix in row-major order.
    #[must_use]
    pub fn correlation_matrix(&self) -> &[f64] {
        match self {
            LatentFactorKind::Single(m) => &m.correlation_matrix,
            LatentFactorKind::Two(m) => &m.correlation_matrix,
            LatentFactorKind::Multi(m) => &m.correlation_matrix,
        }
    }

    /// Get factor volatilities.
    ///
    /// # Returns
    ///
    /// The factor volatilities in decimal form, aligned with the factor ordering.
    #[must_use]
    pub fn volatilities(&self) -> &[f64] {
        match self {
            LatentFactorKind::Single(m) => &m.volatilities,
            LatentFactorKind::Two(m) => &m.volatilities,
            LatentFactorKind::Multi(m) => &m.volatilities,
        }
    }

    /// Get factor names for reporting.
    ///
    /// # Returns
    ///
    /// Human-readable factor names aligned with [`Self::volatilities`].
    #[must_use]
    pub fn factor_names(&self) -> Vec<&str> {
        match self {
            LatentFactorKind::Single(_) => vec!["Market"],
            LatentFactorKind::Two(_) => vec!["Prepayment", "Credit"],
            LatentFactorKind::Multi(m) => m.labels.iter().map(String::as_str).collect(),
        }
    }

    /// Model name for diagnostics.
    ///
    /// # Returns
    ///
    /// A static human-readable model name.
    #[must_use]
    pub fn model_name(&self) -> &'static str {
        match self {
            LatentFactorKind::Single(_) => "Single Factor Model",
            LatentFactorKind::Two(_) => "Two-Factor Prepay-Credit Model",
            LatentFactorKind::Multi(_) => "Multi-Factor Model",
        }
    }

    /// Transform a complete vector in one operation, in the output order of
    /// [Self::factor_names]. Paired outputs are prepayment, then credit.
    ///
    /// # Arguments
    ///
    /// * `independent_z` - One finite standard normal innovation per factor.
    ///   Use credit then independent prepayment residual for a pair, or
    ///   the original label order for an authored matrix.
    pub fn generate_correlated_factors(&self, independent_z: &[f64]) -> Result<Vec<f64>> {
        if independent_z.len() != self.num_factors() {
            return Err(Error::FactorDrawLengthMismatch {
                expected: self.num_factors(),
                actual: independent_z.len(),
            });
        }
        for &z in independent_z {
            finstack_quant_core::validation::validate_f64_finite(z, "latent innovation")?;
        }
        let mut out = match self {
            Self::Single(_) => independent_z.to_vec(),
            Self::Two(pair) => vec![
                finstack_quant_core::math::summation::scaled_dot(
                    &[pair.cholesky_l10, pair.cholesky_l11],
                    independent_z,
                )?,
                independent_z[0],
            ],
            Self::Multi(m) => return m.generate_correlated_factors(independent_z),
        };
        apply_scales(&mut out, self.volatilities())?;
        Ok(out)
    }

    /// Variance of a linear exposure to the standardized factors, βᵀRβ.
    ///
    /// # Arguments
    ///
    /// * `loadings` - One finite coefficient per factor in output label order,
    ///   before any scenario scale is applied.
    pub fn systematic_variance(&self, loadings: &[f64]) -> Result<f64> {
        use finstack_quant_core::math::summation::scaled_dot;
        let n = self.num_factors();
        if loadings.len() != n {
            return Err(Error::FactorDrawLengthMismatch {
                expected: n,
                actual: loadings.len(),
            });
        }
        let projected = self
            .correlation_matrix()
            .chunks_exact(n)
            .map(|row| scaled_dot(row, loadings))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let variance = scaled_dot(loadings, &projected)?;
        if variance < 0.0 {
            return Err(finstack_quant_core::Error::Internal(
                "negative systematic variance".into(),
            )
            .into());
        }
        Ok(variance)
    }
}

fn apply_scales(values: &mut [f64], scales: &[f64]) -> Result<()> {
    for (index, (value, &scale)) in values.iter_mut().zip(scales).enumerate() {
        let product = *value * scale;
        if !product.is_finite() || (product == 0.0 && *value != 0.0 && scale != 0.0) {
            return Err(finstack_quant_core::Error::Internal(format!(
                "volatility scaling out of range for latent factor {index}"
            ))
            .into());
        }
        *value = product;
    }
    Ok(())
}

/// Factor model specification for configuration and serialization.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    try_from = "RawLatentFactorSpec"
)]
#[allow(clippy::enum_variant_names)]
#[non_exhaustive]
pub enum LatentFactorSpec {
    /// Single factor model (common market factor).
    SingleFactor {
        /// Finite non-negative factor volatility (decimal).
        volatility: f64,
    },

    /// Two-factor model for prepayment and credit.
    TwoFactor {
        /// Prepayment factor volatility
        prepay_vol: f64,
        /// Credit factor volatility
        credit_vol: f64,
        /// Correlation between prepayment and credit factors
        correlation: f64,
    },

    /// Multi-factor model with custom correlation matrix.
    MultiFactor {
        /// Unique, nonblank variable and innovation labels in original order.
        labels: Vec<String>,
        /// Numerical PSD tolerance for pivoted factorization.
        psd_tolerance: f64,
        /// Factor volatilities
        volatilities: Vec<f64>,
        /// Correlation matrix (flattened row-major)
        correlations: Vec<f64>,
    },
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RawLatentFactorSpec {
    #[serde(rename = "single_factor")]
    Single {
        #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
        /// Finite non-negative decimal factor volatility.
        volatility: f64,
    },
    #[serde(rename = "two_factor")]
    Two {
        #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
        /// Finite non-negative decimal prepayment-factor volatility.
        prepay_vol: f64,
        #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
        /// Finite non-negative decimal credit-factor volatility.
        credit_vol: f64,
        #[schemars(with = "finstack_quant_core::wire::CorrelationWire")]
        /// Gaussian correlation in [-1, 1], including endpoints.
        correlation: f64,
    },
    #[serde(rename = "multi_factor")]
    Multi {
        /// Original variable and innovation labels.
        #[schemars(length(min = 1))]
        labels: Vec<String>,
        /// Explicit numerical PSD tolerance.
        #[schemars(range(min = 0.0))]
        psd_tolerance: f64,
        #[schemars(with = "Vec<finstack_quant_core::wire::NonNegativeF64Wire>")]
        /// One finite non-negative decimal volatility per factor.
        volatilities: Vec<f64>,
        #[schemars(with = "Vec<finstack_quant_core::wire::CorrelationWire>")]
        /// Row-major square Gaussian correlation matrix with entries in [-1, 1].
        correlations: Vec<f64>,
    },
}

impl TryFrom<RawLatentFactorSpec> for LatentFactorSpec {
    type Error = Error;

    fn try_from(raw: RawLatentFactorSpec) -> Result<Self> {
        let spec = match raw {
            RawLatentFactorSpec::Single { volatility } => Self::SingleFactor { volatility },
            RawLatentFactorSpec::Two {
                prepay_vol,
                credit_vol,
                correlation,
            } => Self::TwoFactor {
                prepay_vol,
                credit_vol,
                correlation,
            },
            RawLatentFactorSpec::Multi {
                labels,
                psd_tolerance,
                volatilities,
                correlations,
            } => Self::MultiFactor {
                labels,
                psd_tolerance,
                volatilities,
                correlations,
            },
        };
        spec.build()?;
        Ok(spec)
    }
}

fn validate_volatility(index: usize, value: f64) -> Result<()> {
    finstack_quant_core::wire::NonNegativeF64Wire::try_from(value)
        .map(|_| ())
        .map_err(|_| Error::InvalidVolatility { index, value })
}

fn validate_two_factor(prepay_vol: f64, credit_vol: f64, correlation: f64) -> Result<()> {
    validate_volatility(0, prepay_vol)?;
    validate_volatility(1, credit_vol)?;
    finstack_quant_core::wire::CorrelationWire::try_from(correlation)
        .map(|_| ())
        .map_err(|_| {
            CorrelationError::OutOfBounds {
                i: 0,
                j: 1,
                value: correlation,
            }
            .into()
        })
}

fn validate_factor_volatilities(num_factors: usize, volatilities: &[f64]) -> Result<()> {
    if num_factors == 0 {
        return Err(Error::InvalidFactorCount { value: num_factors });
    }
    if volatilities.len() != num_factors {
        return Err(Error::VolatilityLengthMismatch {
            expected: num_factors,
            actual: volatilities.len(),
        });
    }
    for (index, value) in volatilities.iter().copied().enumerate() {
        validate_volatility(index, value)?;
    }
    Ok(())
}

impl LatentFactorSpec {
    /// Create a checked single-factor specification.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Finite, non-negative decimal factor volatility; zero
    ///   disables innovations and no upper cap is applied.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a negative or non-finite input.
    pub fn single_factor(volatility: f64) -> Result<Self> {
        validate_volatility(0, volatility)?;
        Ok(Self::SingleFactor { volatility })
    }

    /// Create a checked two-factor specification.
    ///
    /// # Arguments
    ///
    /// * `prepay_vol` - Finite, non-negative decimal prepayment-factor volatility.
    /// * `credit_vol` - Finite, non-negative decimal credit-factor volatility.
    /// * `correlation` - Gaussian factor correlation in `[-1, 1]`; perfect
    ///   correlation endpoints are accepted without altering them.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid volatility or correlation.
    pub fn two_factor(prepay_vol: f64, credit_vol: f64, correlation: f64) -> Result<Self> {
        validate_two_factor(prepay_vol, credit_vol, correlation)?;
        Ok(Self::TwoFactor {
            prepay_vol,
            credit_vol,
            correlation,
        })
    }

    /// Build a factor model from this specification.
    ///
    /// # Returns
    ///
    /// A [`LatentFactorKind`] variant matching the specification.
    ///
    /// # Errors
    ///
    /// Returns [`crate::correlation::Error`] if any specification contains a
    /// negative or non-finite volatility , an invalid
    /// correlation, a zero factor count, or inconsistent vector dimensions. Call
    /// [`finstack_quant_core::math::linalg::nearest_correlation`] explicitly before
    /// construction when projection is part of the caller's policy.
    pub fn build(&self) -> Result<LatentFactorKind> {
        Ok(match self {
            LatentFactorSpec::SingleFactor { volatility } => {
                LatentFactorKind::Single(LatentSingleFactor::new(*volatility)?)
            }
            LatentFactorSpec::TwoFactor {
                prepay_vol,
                credit_vol,
                correlation,
            } => LatentFactorKind::Two(LatentTwoFactor::new(
                *prepay_vol,
                *credit_vol,
                *correlation,
            )?),
            LatentFactorSpec::MultiFactor {
                labels,
                psd_tolerance,
                volatilities,
                correlations,
            } => LatentFactorKind::Multi(LatentMultiFactor::new(
                labels.clone(),
                *psd_tolerance,
                volatilities.clone(),
                correlations.clone(),
            )?),
        })
    }

    /// Get the number of factors.
    ///
    /// # Returns
    ///
    /// The factor count implied by the specification.
    pub fn num_factors(&self) -> usize {
        match self {
            LatentFactorSpec::SingleFactor { .. } => 1,
            LatentFactorSpec::TwoFactor { .. } => 2,
            LatentFactorSpec::MultiFactor { labels, .. } => labels.len(),
        }
    }
}

/// Single-factor model (common market factor).
///
/// Models all correlation through a single systematic factor.
/// Suitable for simple correlation structures.
#[derive(Debug, Clone)]
pub struct LatentSingleFactor {
    volatility: f64,
    correlation_matrix: Vec<f64>,
    volatilities: Vec<f64>,
}

impl LatentSingleFactor {
    /// Create a single-factor model.
    ///
    /// # Arguments
    /// * `volatility` - Finite, non-negative decimal factor volatility; no upper cap.
    ///
    /// # Returns
    ///
    /// A single-factor model preserving the validated inputs exactly.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::LatentSingleFactor;
    ///
    /// let model = LatentSingleFactor::new(0.25).expect("valid model inputs");
    /// assert!((model.volatility() - 0.25).abs() < 1e-10);
    /// ```
    pub fn new(volatility: f64) -> Result<Self> {
        validate_volatility(0, volatility)?;
        Ok(Self {
            volatility,
            correlation_matrix: vec![1.0],
            volatilities: vec![volatility],
        })
    }

    /// Number of factors in the model (always 1).
    ///
    /// # Returns
    ///
    /// The factor count, which is `1` for a single-factor model.
    #[must_use]
    pub fn num_factors(&self) -> usize {
        1
    }

    /// Get the volatility.
    ///
    /// # Returns
    ///
    /// The single-factor volatility in decimal form.
    pub fn volatility(&self) -> f64 {
        self.volatility
    }
}

/// Two-factor model for prepayment and credit.
///
/// Models prepayment and credit behavior through two correlated factors.
/// Captures the empirical negative correlation between prepayment and default.
#[derive(Debug, Clone)]
pub struct LatentTwoFactor {
    prepay_vol: f64,
    credit_vol: f64,
    correlation: f64,
    correlation_matrix: Vec<f64>,
    volatilities: Vec<f64>,
    // Cholesky lower triangular for correlated sampling: L[1][0], L[1][1]
    cholesky_l10: f64,
    cholesky_l11: f64,
}

impl LatentTwoFactor {
    /// Create a two-factor model.
    ///
    /// # Arguments
    /// * `prepay_vol` - Finite, non-negative decimal prepayment-factor volatility.
    /// * `credit_vol` - Finite, non-negative decimal credit-factor volatility.
    /// * `correlation` - Gaussian factor correlation in [-1, 1], including degenerate endpoints.
    ///
    /// # Returns
    ///
    /// A two-factor prepayment/credit model.
    pub fn new(prepay_vol: f64, credit_vol: f64, correlation: f64) -> Result<Self> {
        validate_two_factor(prepay_vol, credit_vol, correlation)?;
        Ok(Self {
            prepay_vol,
            credit_vol,
            correlation,
            correlation_matrix: vec![1.0, correlation, correlation, 1.0],
            volatilities: vec![prepay_vol, credit_vol],
            cholesky_l10: correlation,
            cholesky_l11: ((1.0 - correlation) * (1.0 + correlation)).sqrt(),
        })
    }

    /// Number of factors in the model (always 2).
    ///
    /// # Returns
    ///
    /// The factor count, which is `2` for a two-factor model.
    #[must_use]
    pub fn num_factors(&self) -> usize {
        2
    }

    /// Get prepayment factor volatility.
    ///
    /// # Returns
    ///
    /// The prepayment-factor volatility in decimal form.
    pub fn prepay_vol(&self) -> f64 {
        self.prepay_vol
    }

    /// Get credit factor volatility.
    ///
    /// # Returns
    ///
    /// The credit-factor volatility in decimal form.
    pub fn credit_vol(&self) -> f64 {
        self.credit_vol
    }

    /// Get factor correlation.
    ///
    /// # Returns
    ///
    /// The correlation between the prepayment and credit factors.
    pub fn correlation(&self) -> f64 {
        self.correlation
    }

    /// Get Cholesky `L[1][0]` coefficient for correlated factor generation.
    ///
    /// For generating correlated factors from independent normals (z1, z2):
    /// - Credit = z1 * credit_vol
    /// - Prepayment = (l10 * z1 + l11 * z2) * prepay_vol
    ///
    /// # Returns
    ///
    /// The off-diagonal Cholesky loading `L[1][0]`.
    pub fn cholesky_l10(&self) -> f64 {
        self.cholesky_l10
    }

    /// Get Cholesky `L[1][1]` coefficient for correlated factor generation.
    ///
    /// # Returns
    ///
    /// The diagonal Cholesky loading `L[1][1]`.
    pub fn cholesky_l11(&self) -> f64 {
        self.cholesky_l11
    }

    /// Loadings of a name on the two independent shocks, given its asset correlation.
    ///
    /// The credit shock is the first innovation and the independent
    /// prepayment residual has zero loading in credit quality.
    ///
    /// # Arguments
    ///
    /// * `asset_correlation` - Pairwise asset correlation `ρ` through the credit
    ///   factor, a decimal in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `asset_correlation` is not finite or lies
    /// outside `[0, 1]`.
    pub fn credit_loadings(&self, asset_correlation: f64) -> Result<[f64; 2]> {
        finstack_quant_core::validation::validate_f64_unit_interval(
            asset_correlation,
            "asset_correlation",
        )?;
        let scale = asset_correlation.sqrt();
        Ok([scale, 0.0])
    }
}

/// Multi-factor model with custom correlation structure.
///
/// Supports arbitrary number of factors with custom correlation matrix.
/// Uses pivoted Cholesky decomposition internally for generating correlated factors,
/// which handles near-singular and positive-semidefinite correlation matrices robustly.
///
/// # Correlation Matrix Requirements
///
/// The correlation matrix must be:
/// - Symmetric: ρᵢⱼ = ρⱼᵢ
/// - Unit diagonal: ρᵢᵢ = 1
/// - Positive semi-definite: All eigenvalues ≥ 0
///
/// Invalid matrices are rejected; correlation repair is an explicit caller policy.
#[derive(Debug, Clone)]
pub struct LatentMultiFactor {
    labels: Vec<String>,
    num_factors: usize,
    volatilities: Vec<f64>,
    correlation_matrix: Vec<f64>,
    /// Pivoted Cholesky factor (lower-triangular in original variable order) for
    /// correlated sampling. Generates correlated factors from independent normals:
    /// `correlated_z = L · z`.
    cholesky_factor: PsdFactor,
}

impl LatentMultiFactor {
    /// Original variable and innovation names in matrix order.
    pub fn factor_names(&self) -> &[String] {
        &self.labels
    }

    /// Create a multi-factor model.
    ///
    /// # Arguments
    /// * `labels` - Unique nonblank names in original variable and innovation order.
    /// * `psd_tolerance` - Finite nonnegative numerical PSD tolerance.
    /// * `volatilities` - Factor volatilities (one per factor)
    /// * `correlations` - Correlation matrix (flattened row-major, n×n values)
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error`] if the matrix is invalid.
    ///
    /// # Returns
    ///
    /// A validated multi-factor model.
    pub fn new(
        labels: Vec<String>,
        psd_tolerance: f64,
        volatilities: Vec<f64>,
        correlations: Vec<f64>,
    ) -> Result<Self> {
        let n = labels.len();
        validate_factor_volatilities(n, &volatilities)?;
        if n.checked_mul(n) != Some(correlations.len()) {
            return Err(CorrelationError::InvalidSize {
                expected: n,
                actual: correlations.len(),
            }
            .into());
        }
        for (index, value) in correlations.iter().copied().enumerate() {
            if finstack_quant_core::wire::CorrelationWire::try_from(value).is_err() {
                return Err(CorrelationError::OutOfBounds {
                    i: index / n,
                    j: index % n,
                    value,
                }
                .into());
            }
        }

        let mut seen = std::collections::HashSet::new();
        if labels
            .iter()
            .any(|label| label.trim().is_empty() || !seen.insert(label.as_str()))
        {
            return Err(finstack_quant_core::Error::Validation(
                "factor labels must be unique and nonblank".into(),
            )
            .into());
        }
        let cholesky = factor_correlation_matrix(&correlations, n, psd_tolerance)?;

        Ok(Self {
            num_factors: n,
            labels,
            volatilities,
            correlation_matrix: correlations,
            cholesky_factor: cholesky,
        })
    }

    /// Create an uncorrelated (identity) multi-factor model.
    ///
    /// All factors are independent (correlation = 0 for i ≠ j).
    ///
    /// # Returns
    ///
    /// A multi-factor model with an identity correlation matrix.
    /// # Arguments
    /// * `labels` - Unique nonblank names in original variable and innovation order.
    /// * `psd_tolerance` - Finite nonnegative numerical PSD tolerance.
    /// * `volatilities` - One finite, non-negative decimal volatility per factor;
    ///   zero values and arbitrarily large finite values are preserved.
    ///
    /// # Errors
    /// Returns the same volatility-validation errors as [`Self::new`].
    pub fn uncorrelated(
        labels: Vec<String>,
        psd_tolerance: f64,
        volatilities: Vec<f64>,
    ) -> Result<Self> {
        let n = labels.len();
        validate_factor_volatilities(n, &volatilities)?;
        let size = n.checked_mul(n).ok_or_else(|| {
            Error::Core(finstack_quant_core::Error::Validation(
                "factor matrix dimension overflows usize".into(),
            ))
        })?;
        let mut correlations = Vec::new();
        correlations.try_reserve_exact(size).map_err(|error| {
            Error::Core(finstack_quant_core::Error::Internal(format!(
                "cannot allocate factor correlation matrix: {error}"
            )))
        })?;
        correlations.resize(size, 0.0);
        for i in 0..n {
            correlations[i * n + i] = 1.0;
        }
        Self::new(labels, psd_tolerance, volatilities, correlations)
    }

    /// Number of factors in the model.
    ///
    /// # Returns
    ///
    /// The number of systematic factors.
    #[must_use]
    pub fn num_factors(&self) -> usize {
        self.num_factors
    }

    /// Get the factor correlation matrix (flattened row-major).
    ///
    /// For n factors, returns n×n values where `matrix[i,j] = correlation(Zᵢ, Zⱼ)`.
    ///
    /// # Returns
    ///
    /// The correlation matrix in row-major order.
    #[must_use]
    pub fn correlation_matrix(&self) -> &[f64] {
        &self.correlation_matrix
    }

    /// Get factor volatilities.
    ///
    /// # Returns
    ///
    /// The factor volatilities in decimal form, aligned with the factor ordering.
    #[must_use]
    pub fn volatilities(&self) -> &[f64] {
        &self.volatilities
    }

    /// Get the Cholesky factor for correlated factor generation.
    ///
    /// Returns the [`PsdFactor`] holding the lower-triangular L in original
    /// variable ordering. To generate n correlated factors from n independent standard
    /// normals z:
    /// ```text
    /// correlated_z = L · z
    /// factor_i = correlated_z[i] * volatility[i]
    /// ```
    ///
    /// # Returns
    ///
    /// The cached Cholesky factor in original variable order.
    #[must_use]
    pub fn cholesky_factor(&self) -> &PsdFactor {
        &self.cholesky_factor
    }

    /// Generate correlated factor values, rejecting a draw vector of the
    /// wrong length instead of panicking.
    ///
    /// # Arguments
    ///
    /// * `independent_z` - Independent standard normal draws, exactly one per
    ///   factor, in factor order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::FactorDrawLengthMismatch`] if `independent_z` does not
    /// hold exactly [`Self::num_factors`] entries. Non-finite draws are
    /// validation errors. Overflow in either the correlation transform or
    /// volatility scaling is a computation error.
    pub fn generate_correlated_factors(&self, independent_z: &[f64]) -> Result<Vec<f64>> {
        if independent_z.len() != self.num_factors {
            return Err(Error::FactorDrawLengthMismatch {
                expected: self.num_factors,
                actual: independent_z.len(),
            });
        }
        let mut out = vec![0.0; self.num_factors];
        self.cholesky_factor.apply(independent_z, &mut out)?;
        apply_scales(&mut out, &self.volatilities)?;
        Ok(out)
    }
}
