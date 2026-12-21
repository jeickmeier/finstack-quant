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
//! # Mathematical Framework
//!
//! For entity i, the latent variable depends on factors:
//! ```text
//! Aᵢ = β₁·Z₁ + β₂·Z₂ + ... + γᵢ·εᵢ
//! ```
//!
//! where:
//! - Zₖ are systematic factors (standard normal)
//! - βₖ are factor loadings
//! - εᵢ is the idiosyncratic component
//! - γᵢ = √(1 - Σβₖ²) ensures Var(Aᵢ) = 1
//!
//! # Correlation Matrix Requirements
//!
//! For `LatentMultiFactor`, the correlation matrix must be:
//! - **Symmetric**: ρᵢⱼ = ρⱼᵢ
//! - **Unit diagonal**: ρᵢᵢ = 1
//! - **Positive semi-definite**: All eigenvalues ≥ 0 (verified via Cholesky)
//!
//! # References
//!
//! - Factor-model and covariance interpretation: `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
//!
//! - Portfolio-risk and dependence context: `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//!

use crate::correlation::{Error, Result};
use finstack_quant_core::math::linalg::{
    CorrelationError, CorrelationFactor, factor_correlation_matrix,
};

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
    pub fn factor_names(&self) -> Vec<&'static str> {
        match self {
            LatentFactorKind::Single(_) => vec!["Market"],
            LatentFactorKind::Two(_) => vec!["Prepayment", "Credit"],
            LatentFactorKind::Multi(m) => vec!["Factor"; m.num_factors],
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

    /// Compute a single factor value given one standard normal draw.
    ///
    /// **Important:** For multi-factor models this returns only the *diagonal*
    /// Cholesky contribution `L[i,i] * z * vol[i]`, ignoring cross-factor
    /// correlation.  To generate properly correlated factor vectors, use
    /// [`LatentMultiFactor::generate_correlated_factors`] instead.
    ///
    /// # Arguments
    ///
    /// * `factor_index` - Index of the factor to evaluate.
    /// * `z` - One standard-normal draw for that diagonal contribution.
    ///
    /// # Returns
    ///
    /// The requested factor's diagonal contribution, scaled by its volatility.
    #[must_use]
    pub fn diagonal_factor_contribution(&self, factor_index: usize, z: f64) -> f64 {
        match self {
            LatentFactorKind::Single(m) => z * m.volatility,
            LatentFactorKind::Two(m) => match factor_index {
                // For the 2×2 correlation matrix: L[0,0] = 1, L[1,1] = √(1 − ρ²).
                0 => z * m.prepay_vol,
                1 => m.cholesky_l11 * z * m.credit_vol,
                _ => 0.0,
            },
            LatentFactorKind::Multi(m) => {
                if factor_index < m.num_factors {
                    let n = m.num_factors;
                    let l_ii = m.cholesky_factor.factor_matrix()[factor_index * n + factor_index];
                    z * l_ii * m.volatilities[factor_index]
                } else {
                    0.0
                }
            }
        }
    }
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
        /// Finite non-negative mean-reversion speed per year.
        mean_reversion: f64,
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
        /// Number of factors
        num_factors: usize,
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
        #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
        /// Finite non-negative mean-reversion speed per year.
        mean_reversion: f64,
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
        #[schemars(range(min = 1))]
        /// Positive number of factors.
        num_factors: usize,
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
            RawLatentFactorSpec::Single {
                volatility,
                mean_reversion,
            } => Self::SingleFactor {
                volatility,
                mean_reversion,
            },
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
                num_factors,
                volatilities,
                correlations,
            } => Self::MultiFactor {
                num_factors,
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

fn validate_single_factor(volatility: f64, mean_reversion: f64) -> Result<()> {
    validate_volatility(0, volatility)?;
    finstack_quant_core::wire::NonNegativeF64Wire::try_from(mean_reversion)
        .map(|_| ())
        .map_err(|_| Error::InvalidMeanReversion {
            value: mean_reversion,
        })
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

impl Default for LatentFactorSpec {
    fn default() -> Self {
        LatentFactorSpec::SingleFactor {
            volatility: 1.0,
            mean_reversion: 0.0,
        }
    }
}

impl LatentFactorSpec {
    /// Create a checked single-factor specification.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Finite, non-negative decimal factor volatility; zero
    ///   disables innovations and no upper cap is applied.
    /// * `mean_reversion` - Finite, non-negative speed per year; zero disables
    ///   mean reversion and no upper cap is applied.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a negative or non-finite input.
    pub fn single_factor(volatility: f64, mean_reversion: f64) -> Result<Self> {
        validate_single_factor(volatility, mean_reversion)?;
        Ok(Self::SingleFactor {
            volatility,
            mean_reversion,
        })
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
    /// negative or non-finite volatility or mean-reversion speed, an invalid
    /// correlation, a zero factor count, or inconsistent vector dimensions. Call
    /// [`finstack_quant_core::math::linalg::nearest_correlation`] explicitly before
    /// construction when projection is part of the caller's policy.
    pub fn build(&self) -> Result<LatentFactorKind> {
        Ok(match self {
            LatentFactorSpec::SingleFactor {
                volatility,
                mean_reversion,
            } => LatentFactorKind::Single(LatentSingleFactor::new(*volatility, *mean_reversion)?),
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
                num_factors,
                volatilities,
                correlations,
            } => LatentFactorKind::Multi(LatentMultiFactor::new(
                *num_factors,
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
            LatentFactorSpec::MultiFactor { num_factors, .. } => *num_factors,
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
    mean_reversion: f64,
    correlation_matrix: Vec<f64>,
    volatilities: Vec<f64>,
}

impl LatentSingleFactor {
    /// Create a single-factor model.
    ///
    /// # Arguments
    /// * `volatility` - Finite, non-negative decimal factor volatility; no upper cap.
    /// * `mean_reversion` - Finite non-negative mean-reversion speed per year; no upper cap.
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
    /// let model = LatentSingleFactor::new(0.25, 0.10).expect("valid model inputs");
    /// assert!((model.volatility() - 0.25).abs() < 1e-10);
    /// ```
    pub fn new(volatility: f64, mean_reversion: f64) -> Result<Self> {
        validate_single_factor(volatility, mean_reversion)?;
        Ok(Self {
            volatility,
            mean_reversion,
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

    /// Get the mean reversion speed.
    ///
    /// # Returns
    ///
    /// The mean-reversion speed.
    pub fn mean_reversion(&self) -> f64 {
        self.mean_reversion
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
            cholesky_l11: (1.0 - correlation * correlation).sqrt(),
        })
    }

    /// Standard RMBS calibration with negative prepay-credit correlation.
    ///
    /// Uses: prepay_vol=0.20, credit_vol=0.25, correlation=-0.30
    ///
    /// # Returns
    ///
    /// The crate's default RMBS-oriented two-factor calibration.
    pub fn rmbs_standard() -> Result<Self> {
        Self::new(0.20, 0.25, -0.30)
    }

    /// Standard CLO calibration.
    ///
    /// Uses: prepay_vol=0.15, credit_vol=0.30, correlation=-0.20
    ///
    /// # Returns
    ///
    /// The crate's default CLO-oriented two-factor calibration.
    pub fn clo_standard() -> Result<Self> {
        Self::new(0.15, 0.30, -0.20)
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
    /// - Factor 1 = z1 * prepay_vol
    /// - Factor 2 = (l10 * z1 + l11 * z2) * credit_vol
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
    /// The name's credit quality is `sqrt(ρ) C + sqrt(1 - ρ) ε`, where the
    /// credit factor `C = L10 z1 + L11 z2` is built from the two independent
    /// shocks. The loadings on `(z1, z2)` are therefore
    /// `[sqrt(ρ) L10, sqrt(ρ) L11]`, and two names with the same `ρ` have asset
    /// correlation `ρ` because `L10² + L11² = 1`.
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
        Ok([scale * self.cholesky_l10, scale * self.cholesky_l11])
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
    num_factors: usize,
    volatilities: Vec<f64>,
    correlation_matrix: Vec<f64>,
    /// Pivoted Cholesky factor (lower-triangular in original variable order) for
    /// correlated sampling. Generates correlated factors from independent normals:
    /// `correlated_z = L · z`.
    cholesky_factor: CorrelationFactor,
}

impl LatentMultiFactor {
    /// Create a multi-factor model.
    ///
    /// # Arguments
    /// * `num_factors` - Number of factors (must be ≥ 1)
    /// * `volatilities` - Factor volatilities (one per factor)
    /// * `correlations` - Correlation matrix (flattened row-major, n×n values)
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error`] if the matrix is invalid.
    ///
    /// # Returns
    ///
    /// A validated multi-factor model.
    pub fn new(num_factors: usize, volatilities: Vec<f64>, correlations: Vec<f64>) -> Result<Self> {
        let n = num_factors;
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

        let cholesky = factor_correlation_matrix(&correlations, n)?;

        Ok(Self {
            num_factors: n,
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
    /// * `num_factors` - Positive number of factors; zero is rejected.
    /// * `volatilities` - One finite, non-negative decimal volatility per factor;
    ///   zero values and arbitrarily large finite values are preserved.
    ///
    /// # Errors
    /// Returns the same volatility-validation errors as [`Self::new`].
    pub fn uncorrelated(num_factors: usize, volatilities: Vec<f64>) -> Result<Self> {
        let n = num_factors;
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
        Self::new(num_factors, volatilities, correlations)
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
    /// Returns the [`CorrelationFactor`] holding the lower-triangular L in original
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
    pub fn cholesky_factor(&self) -> &CorrelationFactor {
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
        for (index, (value, vol)) in out.iter_mut().zip(&self.volatilities).enumerate() {
            *value *= *vol;
            if !value.is_finite() {
                return Err(finstack_quant_core::Error::Internal(format!(
                    "volatility scaling overflowed for latent factor {index}"
                ))
                .into());
            }
        }
        Ok(out)
    }
}
