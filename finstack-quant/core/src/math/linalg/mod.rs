//! Linear algebra utilities for correlation and covariance matrices.
//!
//! Provides essential matrix operations for financial modeling, particularly
//! Cholesky decomposition for generating correlated random variables in Monte
//! Carlo simulations and portfolio risk calculations.
//!
//! # Algorithms
//!
//! - **Cholesky decomposition** (unpivoted): Factorize Σ = L L^T for positive definite
//!   matrices. Used for solver normal equations via [`cholesky_decomposition`] and
//!   [`cholesky_solve`]. The two triangular solves it is made of are
//!   [`solve_lower_triangular`] and [`solve_lower_triangular_transpose`], and
//!   [`cholesky_solve_many`] solves for several right-hand sides at once.
//! - **Pivoted Cholesky for correlation matrices**: Numerically robust factorization via
//!   [`cholesky_correlation`] using relative-tolerance diagonal pivoting. Handles
//!   near-singular and positive-semidefinite correlation matrices safely. The permutation
//!   is internalized; the returned [`CorrelationFactor`] applies shocks in original
//!   variable order.
//! - **Pivoted Cholesky for solvers**: The same elimination via [`cholesky_pivoted`], which
//!   returns the factor in elimination order with the order, the rank and every pivot, for a
//!   caller that judges the matrix by its smallest pivot and solves against the factor.
//! - **Correlation application**: Transform independent normals to correlated via L
//! - **Matrix validation**: Check unit diagonal, coefficient bounds, symmetry and
//!   positive semidefiniteness with [`validate_correlation_matrix`]. Use
//!   [`factor_correlation_matrix`] to obtain the validated shock factor.
//! - **Nearest correlation repair**: Higham (2002) alternating projections via
//!   [`nearest_correlation()`] for matrices with small PSD / unit-diagonal defects
//! - **Ledoit-Wolf shrinkage**: Well-conditioned covariance estimation via [`ledoit_wolf_shrinkage`]
//!   (Ledoit & Wolf 2004, identity-scaled target, analytic optimal intensity)
//!
//! # Use Cases
//!
//! - **Monte Carlo**: Generate correlated asset paths with [`factor_correlation_matrix`].
//! - **Portfolio risk**: Covariance matrix factorization for VaR
//! - **Factor models**: Decompose returns into systematic factors
//! - **Copula models**: Correlation structure in credit derivatives
//!
//! # Examples
//!
//! ```
//! use finstack_quant_core::math::linalg::factor_correlation_matrix;
//!
//! // 2x2 correlation matrix: [[1.0, 0.5], [0.5, 1.0]]
//! let corr = vec![1.0, 0.5, 0.5, 1.0];
//! let factor = factor_correlation_matrix(&corr, 2).expect("valid correlation matrix");
//!
//! // Transform independent standard normals to correlated
//! let z = vec![1.0, 0.0]; // Independent N(0,1) shocks
//! let mut z_corr = vec![0.0; 2];
//! factor.apply(&z, &mut z_corr).unwrap();
//! // z_corr now contains correlated shocks with correlation 0.5
//! ```
//!
//! # References
//!
//! - **Pivoted Cholesky**:
//! - Higham, N. J. (2002). *Accuracy and Stability of Numerical Algorithms* (2nd ed.).
//!   SIAM. Algorithm 10.2 (Cholesky with complete pivoting). `docs/REFERENCES.md#higham-accuracy-and-stability`
//! - Golub, G. H., & Van Loan, C. F. (2013). *Matrix Computations* (4th ed.).
//!   Johns Hopkins University Press. Algorithm 4.2.5. `docs/REFERENCES.md#golub-van-loan-matrix-computations`
//!
//! - **Correlation Matrices**:
//! - Rebonato, R., & Jäckel, P. (2000). "The Most General Methodology to Create
//!   a Valid Correlation Matrix for Risk Management and Option Pricing Purposes."
//!   *Journal of Risk*, 2(2), 17-27. `docs/REFERENCES.md#rebonato-2004-volatility-correlation`
//!
//! - **Monte Carlo Applications**:
//! - Glasserman, P. (2003). *Monte Carlo Methods in Financial Engineering*.
//!   Springer. Section 2.4 (Generating multivariate samples). `docs/REFERENCES.md#glasserman-2004-monte-carlo`

mod cholesky;
mod errors;
mod factor;
mod nearest_correlation;
mod quad;
mod shrinkage;
mod svd;
#[cfg(test)]
mod tests;

pub use cholesky::{
    apply_lower_triangular, apply_lower_triangular_many, cholesky_decomposition, cholesky_solve,
    cholesky_solve_many, factor_correlation_matrix, flatten_square_matrix, rows_of,
    solve_lower_triangular, solve_lower_triangular_transpose, symmetric_eigen, unflatten_square,
    validate_correlation_matrix,
};
use errors::square_len;
pub use errors::{CholeskyError, CorrelationError};
pub use factor::{
    CorrelationFactor, PivotedCholesky, cholesky_correlation, cholesky_pivoted,
    covariance_from_correlation, covariance_pair_correlation, covariance_to_correlation,
    pearson_correlation_matrix, validate_covariance_matrix,
};
pub use nearest_correlation::{NearestCorrelationOpts, nearest_correlation};
pub use quad::{
    QUADRATIC_BYTES_PER_AXIS, SymmetricQuadraticForm, combine_risk_with_residual,
    combine_scaled_variances, exact_risk_shares, implied_scaled_variance, symmetric_quadratic_form,
    symmetric_quadratic_form_excluding,
};
pub use shrinkage::{
    LedoitWolfResult, ledoit_wolf_shrinkage, ledoit_wolf_shrinkage_with_multiplier,
    sample_and_ledoit_wolf_covariance, sample_covariance_matrix,
};
pub use svd::{
    BoundedSvd, ColumnScaledDesign, RankCutoff, SvdConditioning, SvdOptions, condition_svd,
    condition_weighted_matrix, whitened_derivative_solve,
};
