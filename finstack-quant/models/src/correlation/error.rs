//! Models-owned correlation errors.
//!
//! Matrix validation and nearest-correlation failures come from
//! [`finstack_quant_core::math::linalg::CorrelationError`]. This enum adds the
//! credit-domain variants that core never constructs: factor volatilities,
//! recovery inputs, and Student-t degrees of freedom.

use finstack_quant_core::math::linalg::{CholeskyError, CorrelationError};

/// Convenience result type for models correlation constructors.
pub type Result<T> = std::result::Result<T, Error>;

/// Error type for models correlation constructors and matrix validation.
///
/// Matrix failures wrap [`CorrelationError`] via [`From`]. Domain variants are
/// raised only by latent-factor, recovery, and copula constructors. Cholesky
/// failures preserve the canonical core error and its structured diagnostics.
#[derive(Debug, Clone, PartialEq, thiserror::Error, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Error {
    /// Canonical core failure, preserving its validation or computation kind.
    #[error(transparent)]
    Core(#[from] finstack_quant_core::Error),
    /// Mean-reversion speed is negative or non-finite.
    #[error("Invalid mean reversion {value}: must be finite and non-negative")]
    InvalidMeanReversion {
        /// Offending speed per year.
        value: f64,
    },
    /// A factor model requires at least one factor.
    #[error("Invalid factor count {value}: must be positive")]
    InvalidFactorCount {
        /// Offending number of factors.
        value: usize,
    },
    /// Matrix validation or nearest-correlation failure from core.
    #[error(transparent)]
    Matrix(
        /// Analytics matrix-validation or nearest-correlation failure.
        #[from]
        CorrelationError,
    ),
    /// Cholesky factorization failure from core linear algebra.
    #[error(transparent)]
    Cholesky(
        /// Canonical factorization error, including dimensions or the offending
        /// row, column, value, diagonal, and numerical threshold where relevant.
        #[from]
        CholeskyError,
    ),
    /// Volatility vector length does not match number of factors.
    ///
    /// Returned by validated factor-model constructors when the caller supplies
    /// a volatility vector whose length disagrees with the declared number of
    /// factors.
    #[error("Volatility vector length mismatch: expected {expected}, got {actual}")]
    VolatilityLengthMismatch {
        /// Expected number of factors.
        expected: usize,
        /// Length of the volatility vector supplied by the caller.
        actual: usize,
    },
    /// Volatility value is negative or non-finite.
    ///
    /// Returned by validated factor-model constructors when a volatility entry
    /// is `< 0.0` or non-finite.
    #[error("Invalid volatility at index {index}: {value} (must be finite and >= 0.0)")]
    InvalidVolatility {
        /// Index of the offending volatility value.
        index: usize,
        /// The offending value.
        value: f64,
    },
    /// Recovery-model input is invalid.
    #[error("Invalid recovery input `{field}` = {value}: {requirement}")]
    InvalidRecoveryInput {
        /// Name of the invalid recovery input field.
        field: String,
        /// The offending value.
        value: f64,
        /// Human-readable requirement violated by the value.
        requirement: String,
    },
    /// A factor-draw vector does not hold one entry per factor.
    #[error(
        "independent draws length mismatch: expected {expected} (one per factor), got {actual}"
    )]
    FactorDrawLengthMismatch {
        /// Number of factors in the model.
        expected: usize,
        /// Number of draws supplied by the caller.
        actual: usize,
    },
    /// Student-t degrees of freedom is invalid.
    #[error("Invalid Student-t degrees of freedom {value}: must be in (2, 1e8]")]
    InvalidStudentTDegreesOfFreedom {
        /// The offending degrees-of-freedom value.
        value: f64,
    },
    /// Random-factor-loading volatility is non-finite or outside its range.
    #[error("Invalid RFL loading_volatility {value}: must be finite and in [0, 0.5]")]
    InvalidLoadingVolatility {
        /// The offending loading standard deviation.
        value: f64,
    },
}

impl From<Error> for finstack_quant_core::Error {
    /// Fold a correlation error into the canonical core error taxonomy.
    ///
    /// Matrix and Cholesky failures delegate to their core `From` impls so
    /// numerical/iterative failures preserve [`finstack_quant_core::ErrorKind::Computation`],
    /// wrapped core errors retain their original kind, and domain input-validation
    /// variants map explicitly to [`finstack_quant_core::Error::Validation`].
    fn from(error: Error) -> Self {
        match error {
            Error::Matrix(matrix) => matrix.into(),
            Error::Cholesky(cholesky) => cholesky.into(),
            Error::Core(core) => core,
            Error::InvalidMeanReversion { .. }
            | Error::InvalidFactorCount { .. }
            | Error::VolatilityLengthMismatch { .. }
            | Error::InvalidVolatility { .. }
            | Error::InvalidRecoveryInput { .. }
            | Error::FactorDrawLengthMismatch { .. }
            | Error::InvalidStudentTDegreesOfFreedom { .. }
            | Error::InvalidLoadingVolatility { .. } => {
                finstack_quant_core::Error::Validation(error.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::ErrorKind;

    #[test]
    fn core_failures_preserve_their_kind_and_diagnostics() {
        let source = finstack_quant_core::Error::Internal("recovery integration failed".into());
        let folded: finstack_quant_core::Error = Error::Core(source.clone()).into();
        assert_eq!(folded, source);
        assert_eq!(folded.kind(), ErrorKind::Computation);
    }

    #[test]
    fn convergence_failures_fold_to_computation_kind() {
        let err: finstack_quant_core::Error = Error::Matrix(CorrelationError::DidNotConverge {
            max_iter: 10,
            tol: 1e-8,
            residuals: [Some(0.1), Some(0.02), None],
        })
        .into();
        assert_eq!(err.kind(), ErrorKind::Computation);
        assert!(err.to_string().contains("10 iterations"));
        let err: finstack_quant_core::Error = Error::Matrix(CorrelationError::Computation {
            reason: "eigendecomposition failed".into(),
        })
        .into();
        assert_eq!(err.kind(), ErrorKind::Computation);
    }

    #[test]
    fn validation_failures_fold_to_validation_kind() {
        let err: finstack_quant_core::Error =
            Error::InvalidStudentTDegreesOfFreedom { value: 1.0 }.into();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("degrees of freedom"));
        let err: finstack_quant_core::Error = Error::Matrix(CorrelationError::DiagonalNotOne {
            index: 0,
            value: 2.0,
        })
        .into();
        assert_eq!(err.kind(), ErrorKind::Validation);
    }

    #[test]
    fn cholesky_failures_preserve_computation_and_validation_kinds() {
        let not_pd: finstack_quant_core::Error =
            Error::Cholesky(CholeskyError::NotPositiveDefinite { diag: -0.1, row: 1 }).into();
        assert_eq!(not_pd.kind(), ErrorKind::Computation);
        assert!(not_pd.to_string().contains("not positive semi-definite"));

        let singular: finstack_quant_core::Error = Error::Cholesky(CholeskyError::Singular {
            value: 1e-18,
            row: 2,
            col: 2,
            threshold: 1e-12,
        })
        .into();
        assert_eq!(singular.kind(), ErrorKind::Computation);

        let non_finite_out: finstack_quant_core::Error =
            Error::Cholesky(CholeskyError::NonFiniteOutput {
                value: f64::INFINITY,
                row: 0,
            })
            .into();
        assert_eq!(non_finite_out.kind(), ErrorKind::Computation);

        let dim_mismatch: finstack_quant_core::Error =
            Error::Cholesky(CholeskyError::DimensionMismatch {
                expected: 3,
                actual: 4,
            })
            .into();
        assert_eq!(dim_mismatch.kind(), ErrorKind::Validation);
    }
}
