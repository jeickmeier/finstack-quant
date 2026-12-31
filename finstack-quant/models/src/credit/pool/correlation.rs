//! Correlation structures for structured credit.
//!
//! This module provides correlation specifications that capture:
//! - Asset correlation (intra-pool default correlation)
//! - Sector correlation (intra vs inter-sector)
//!
//! Prepayments and defaults share one systematic factor in the pool models, so
//! no separate correlation links them.
//!
//! # Industry Standard Calibrations
//!
//! ## RMBS
//! - Asset correlation: 5-10% (diversified mortgage pools)
//!
//! ## CLO
//! - Intra-sector correlation: 25-35%
//! - Inter-sector correlation: 10-15%
//!
//! ## CMBS
//! - Asset correlation: 15-25% (concentrated property types)

/// Correlation structure specification.
///
/// Captures the various correlation parameters needed for
/// stochastic structured credit modeling.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "structure",
    deny_unknown_fields,
    rename_all = "snake_case",
    try_from = "RawCorrelationStructure"
)]
#[non_exhaustive]
pub enum CorrelationStructure {
    /// Flat (homogeneous) correlation structure.
    ///
    /// All assets have the same pairwise correlation.
    Flat {
        /// Asset (default) correlation
        asset_correlation: f64,
    },

    /// Sectored correlation structure.
    ///
    /// Different correlation within vs. between sectors.
    Sectored {
        /// Intra-sector asset correlation
        intra_sector: f64,
        /// Inter-sector asset correlation
        inter_sector: f64,
    },

    /// Full correlation matrix.
    ///
    /// Custom correlation structure for bespoke deals.
    Matrix {
        /// Flattened correlation matrix (row-major)
        correlations: Vec<f64>,
        /// Labels for matrix rows/columns
        labels: Vec<String>,
        /// Explicit PSD pivot tolerance in [0, 1) for unit-diagonal coefficients.
        #[schemars(range(min=0.0), extend("exclusiveMaximum"=1.0))]
        psd_tolerance: f64,
    },
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "structure", deny_unknown_fields, rename_all = "snake_case")]
enum RawCorrelationStructure {
    Flat {
        asset_correlation: f64,
    },
    Sectored {
        intra_sector: f64,
        inter_sector: f64,
    },
    Matrix {
        correlations: Vec<f64>,
        labels: Vec<String>,
        /// Explicit PSD pivot tolerance in [0, 1) for unit-diagonal coefficients.
        #[schemars(range(min=0.0), extend("exclusiveMaximum"=1.0))]
        psd_tolerance: f64,
    },
}

impl TryFrom<RawCorrelationStructure> for CorrelationStructure {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawCorrelationStructure) -> Result<Self, Self::Error> {
        match raw {
            RawCorrelationStructure::Flat { asset_correlation } => Self::flat(asset_correlation),
            RawCorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => Self::sectored(intra_sector, inter_sector),
            RawCorrelationStructure::Matrix {
                correlations,
                labels,
                psd_tolerance,
            } => Self::matrix(correlations, labels, psd_tolerance),
        }
    }
}

impl CorrelationStructure {
    /// Create and validate a flat correlation structure.
    ///
    /// # Arguments
    ///
    /// * `asset_correlation` - Pairwise default correlation in `[0, 1.0]`.
    ///
    /// # Errors
    ///
    /// Returns an error when the correlation is non-finite or outside its range.
    pub fn flat(asset_correlation: f64) -> finstack_quant_core::Result<Self> {
        let structure = Self::Flat { asset_correlation };
        structure.validate()?;
        Ok(structure)
    }

    /// Create and validate a sectored correlation structure.
    ///
    /// # Arguments
    ///
    /// * `intra_sector` - Same-sector default correlation in `[0, 1.0]`.
    /// * `inter_sector` - Cross-sector default correlation in `[0, 1.0]`.
    ///
    /// # Errors
    ///
    /// Returns an error when a correlation is non-finite or outside its range.
    pub fn sectored(intra_sector: f64, inter_sector: f64) -> finstack_quant_core::Result<Self> {
        let structure = Self::Sectored {
            intra_sector,
            inter_sector,
        };
        structure.validate()?;
        Ok(structure)
    }

    /// Create and validate a custom correlation matrix.
    ///
    /// # Arguments
    ///
    /// * `correlations` - Flattened row-major square correlation matrix.
    /// * `labels` - Unique nonblank row and column labels in the matrix order.
    /// * `psd_tolerance` - Finite pivot tolerance in [0, 1), in unit-diagonal
    ///   coordinates. The same threshold applies on restore and after shocks.
    ///
    /// # Errors
    ///
    /// Returns an error for shape, range, diagonal, symmetry, or PSD failures.
    pub fn matrix(
        correlations: Vec<f64>,
        labels: Vec<String>,
        psd_tolerance: f64,
    ) -> finstack_quant_core::Result<Self> {
        let structure = Self::Matrix {
            correlations,
            labels,
            psd_tolerance,
        };
        structure.validate()?;
        Ok(structure)
    }

    /// Return the pair correlation for an explicitly flat structure.
    /// A scalar pricer cannot preserve a sector split or an ordered matrix.
    pub fn asset_correlation(&self) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        match self {
            Self::Flat { asset_correlation } => Ok(*asset_correlation),
            _ => Err(finstack_quant_core::Error::Validation(
                "scalar pool pricing requires flat asset correlation".into(),
            )),
        }
    }

    /// Bump asset correlation by the given parallel amount.
    ///
    /// For flat structures, bumps the single asset correlation by `delta`.
    /// For sectored structures, bumps both `intra_sector` and `inter_sector` by `delta`.
    /// For matrix structures, bumps all off-diagonal elements by `delta` and
    /// checks positive semidefiniteness via
    /// [`finstack_quant_core::math::linalg::validate_correlation_matrix`].
    /// When `delta == 0.0`, validates the existing structure and returns it
    /// unchanged so a zero bump on any valid structure (including PSD matrices
    /// with off-diagonal `1.0`) remains a no-op.
    ///
    /// # Arguments
    ///
    /// * `delta` - Amount to add to each correlation parameter, in correlation
    ///   points (`0.05` moves 0.20 to 0.25).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `delta` is
    /// non-finite, the existing structure is invalid when `delta == 0.0`, any
    /// nonzero bumped parameter leaves its valid range (`[0, 1.0]` for
    /// flat/sectored, `[-1.0, 1.0]` for matrix off-diagonals), a sectored
    /// bump yields `inter_sector > intra_sector`, or a matrix bump fails
    /// symmetry, bounds, or positive-semidefiniteness validation.
    pub fn bump_asset(&self, delta: f64) -> finstack_quant_core::Result<Self> {
        self.validate()?;
        if !delta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "finite asset correlation shock required".into(),
            ));
        }
        if delta == 0.0 {
            return Ok(self.clone());
        }
        let shift = |rho: f64| {
            let moved = rho + delta;
            if moved.to_bits() == rho.to_bits() {
                return Err(finstack_quant_core::Error::Validation(
                    "asset correlation shock lost to rounding".into(),
                ));
            }
            Ok(moved)
        };
        match self {
            Self::Flat { asset_correlation } => Self::flat(shift(*asset_correlation)?),
            Self::Sectored {
                intra_sector,
                inter_sector,
            } => Self::sectored(shift(*intra_sector)?, shift(*inter_sector)?),
            Self::Matrix {
                correlations,
                labels,
                psd_tolerance,
            } => {
                let n = labels.len();
                if n < 2 {
                    return Err(finstack_quant_core::Error::Validation(
                        "matrix has no off-diagonal to shock".into(),
                    ));
                }
                let mut candidate = correlations.clone();
                for i in 0..n {
                    for j in 0..i {
                        let rho = shift(correlations[i * n + j])?;
                        candidate[i * n + j] = rho;
                        candidate[j * n + i] = rho;
                    }
                }
                Self::matrix(candidate, labels.clone(), *psd_tolerance)
            }
        }
    }

    /// Validate the correlation structure.
    ///
    /// For `Flat` and `Sectored` variants, checks that correlations are within
    /// \[0, 1.0\] (and `inter_sector <= intra_sector`). For `Matrix`, verifies that:
    /// - diagonal elements are 1.0
    /// - the matrix is symmetric
    /// - all entries are within \[-1, 1\]
    /// - the matrix is positive semidefinite
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] on the first validation failure found.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        match self {
            CorrelationStructure::Flat { asset_correlation } => {
                validate_correlation_value(*asset_correlation, 0.0, 1.0, "asset_correlation")
            }
            CorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => {
                validate_correlation_value(*intra_sector, 0.0, 1.0, "intra_sector")?;
                validate_correlation_value(*inter_sector, 0.0, 1.0, "inter_sector")?;
                if inter_sector > intra_sector {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Correlation inter_sector = {inter_sector} cannot exceed intra_sector = {intra_sector}"
                    )));
                }
                Ok(())
            }
            CorrelationStructure::Matrix {
                correlations,
                labels,
                psd_tolerance,
            } => {
                let n = labels.len();
                let mut seen = std::collections::HashSet::new();
                if n == 0
                    || n.checked_mul(n) != Some(correlations.len())
                    || labels
                        .iter()
                        .any(|l| l.trim().is_empty() || !seen.insert(l))
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "expected a square matrix with unique nonblank labels".into(),
                    ));
                }
                for i in 0..n {
                    if correlations[i * n + i].to_bits() != 1.0_f64.to_bits() {
                        return Err(finstack_quant_core::Error::Validation(
                            "Diagonal correlation must equal one".into(),
                        ));
                    }
                    for j in 0..i {
                        let value = correlations[i * n + j];
                        validate_correlation_value(value, -1.0, 1.0, "matrix off-diagonal")?;
                        if (value - correlations[j * n + i]).abs() != 0.0 {
                            return Err(finstack_quant_core::Error::Validation(
                                "correlation matrix must be exactly symmetric".into(),
                            ));
                        }
                    }
                }
                finstack_quant_core::math::linalg::validate_correlation_matrix(
                    correlations,
                    n,
                    *psd_tolerance,
                )
                .map_err(Into::into)
            }
        }
    }
}

/// Validate that a single correlation value is within an inclusive range.
fn validate_correlation_value(
    rho: f64,
    lo: f64,
    hi: f64,
    name: &str,
) -> finstack_quant_core::Result<()> {
    if !(lo..=hi).contains(&rho) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Correlation {name} = {rho} outside valid range [{lo}, {hi}]"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flat_correlation() {
        let corr = CorrelationStructure::flat(0.10).expect("valid flat correlation");

        assert!((corr.asset_correlation().unwrap() - 0.10).abs() < 1e-10);
        assert!(matches!(corr, CorrelationStructure::Flat { .. }));
    }

    #[test]
    fn test_sectored_correlation() {
        let corr = CorrelationStructure::sectored(0.30, 0.10).expect("valid sector correlation");

        let CorrelationStructure::Sectored {
            intra_sector,
            inter_sector,
        } = corr
        else {
            panic!("should be sectored");
        };
        assert_eq!(intra_sector, 0.30);
        assert_eq!(inter_sector, 0.10);
    }

    #[test]
    fn constructors_and_serde_reject_invalid_input() {
        assert!(CorrelationStructure::flat(1.5).is_err());
        assert!(CorrelationStructure::sectored(0.3, -0.1).is_err());
        assert!(
            CorrelationStructure::matrix(
                vec![1.0, 0.2, 0.2],
                vec!["A".to_string(), "B".to_string()],
                1e-10,
            )
            .is_err()
        );

        for invalid in [
            r#"{"structure":"flat","asset_correlation":1.5}"#,
            // Prepayments and defaults share one factor, so no such field exists.
            r#"{"structure":"flat","asset_correlation":0.2,"prepay_default_correlation":-0.3}"#,
        ] {
            assert!(serde_json::from_str::<CorrelationStructure>(invalid).is_err());
        }
    }

    #[test]
    fn flat_endpoints_are_literal_and_lost_moves_fail() {
        let one = CorrelationStructure::flat(1.0).unwrap();
        assert_eq!(one.asset_correlation().unwrap(), 1.0);
        assert!(one.bump_asset(-1e-30).is_err());
        assert!(
            CorrelationStructure::sectored(0.8, 0.1)
                .unwrap()
                .asset_correlation()
                .is_err()
        );
    }

    #[test]
    fn test_bump_asset_flat() {
        let corr = CorrelationStructure::flat(0.20).expect("valid flat correlation");
        let bumped = corr.bump_asset(0.05).expect("valid bump");

        assert!((bumped.asset_correlation().unwrap() - 0.25).abs() < 1e-10);
    }

    #[test]
    fn test_bump_asset_sectored() {
        let corr = CorrelationStructure::sectored(0.30, 0.10).expect("valid sector correlation");
        let bumped = corr.bump_asset(0.10).expect("valid bump");

        let CorrelationStructure::Sectored {
            intra_sector,
            inter_sector,
        } = bumped
        else {
            panic!("should be sectored");
        };
        assert!((intra_sector - 0.40).abs() < 1e-10);
        assert!((inter_sector - 0.20).abs() < 1e-10);
    }

    #[test]
    fn test_bump_asset_rejects_out_of_range_and_non_psd() {
        let flat = CorrelationStructure::flat(0.95).expect("valid flat correlation");
        assert!(flat.bump_asset(0.10).is_err());
        assert!(flat.bump_asset(f64::NAN).is_err());

        let invalid_sectored = CorrelationStructure::Sectored {
            intra_sector: 0.20,
            inter_sector: 0.30,
        };
        assert!(invalid_sectored.validate().is_err());
        assert!(invalid_sectored.bump_asset(0.05).is_err());

        let identity = CorrelationStructure::matrix(
            vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            vec!["A".into(), "B".into(), "C".into()],
            1e-10,
        )
        .expect("identity matrix");
        assert!(identity.bump_asset(-0.60).is_err());
    }

    #[test]
    fn test_validate_flat_ok() {
        let corr = CorrelationStructure::flat(0.20).expect("valid flat correlation");
        assert!(corr.validate().is_ok());
    }

    #[test]
    fn test_validate_matrix_ok() {
        let corr = CorrelationStructure::matrix(
            vec![1.0, 0.5, 0.5, 1.0],
            vec!["A".to_string(), "B".to_string()],
            1e-10,
        )
        .expect("valid correlation matrix");
        assert!(corr.validate().is_ok());
    }

    #[test]
    fn test_validate_matrix_diagonal_not_one() {
        let corr = CorrelationStructure::Matrix {
            correlations: vec![0.9, 0.5, 0.5, 1.0],
            labels: vec!["A".to_string(), "B".to_string()],
            psd_tolerance: 1e-10,
        };
        let result = corr.validate();
        assert!(result.is_err());
        assert!(
            result
                .expect_err("expected validation error for non-unit diagonal")
                .to_string()
                .contains("Diagonal")
        );
    }

    #[test]
    fn test_validate_matrix_not_symmetric() {
        let corr = CorrelationStructure::Matrix {
            correlations: vec![1.0, 0.5, 0.3, 1.0],
            labels: vec!["A".to_string(), "B".to_string()],
            psd_tolerance: 1e-10,
        };
        let result = corr.validate();
        assert!(result.is_err());
        assert!(
            result
                .expect_err("expected validation error for non-symmetric matrix")
                .to_string()
                .contains("symmetric")
        );
    }

    #[test]
    fn matrix_admission_rejects_label_and_symmetry_errors_and_scalar_reduction() {
        for labels in [vec!["A".into(), "A".into()], vec!["A".into(), " ".into()]] {
            assert!(CorrelationStructure::matrix(vec![1.0, 0.2, 0.2, 1.0], labels, 1e-10).is_err());
        }
        let labels = vec!["A".into(), "B".into()];
        assert!(
            CorrelationStructure::matrix(
                vec![1.0, 0.2, 0.2_f64.next_up(), 1.0],
                labels.clone(),
                1e-10
            )
            .is_err()
        );
        let matrix = CorrelationStructure::matrix(vec![1.0, 0.2, 0.2, 1.0], labels, 1e-10).unwrap();
        assert!(matrix.asset_correlation().is_err());
    }

    #[test]
    fn test_bump_asset_zero_preserves_psd_unit_off_diagonal_matrix() {
        let corr = CorrelationStructure::matrix(
            vec![1.0, 1.0, 1.0, 1.0],
            vec!["A".to_string(), "B".to_string()],
            1e-10,
        )
        .expect("PSD matrix with unit off-diagonals is valid");
        let unchanged = corr
            .bump_asset(0.0)
            .expect("zero delta must remain a no-op on valid PSD matrix");
        assert_eq!(unchanged, corr);
        assert!(corr.bump_asset(0.01).is_err());
    }

    #[test]
    fn matrix_requires_a_selected_psd_tolerance_and_preserves_it_through_shocks() {
        let input = serde_json::json!({"structure":"matrix","labels":["A","B"],"correlations":[1.0,0.25,0.25,1.0]});
        assert!(serde_json::from_value::<CorrelationStructure>(input).is_err());
        for bad in [-0.1, 1.0, f64::NAN] {
            assert!(
                CorrelationStructure::matrix(
                    vec![1.0, 0.25, 0.25, 1.0],
                    vec!["A".into(), "B".into()],
                    bad
                )
                .is_err()
            );
        }
        let matrix = CorrelationStructure::matrix(
            vec![1.0, 0.25, 0.25, 1.0],
            vec!["A".into(), "B".into()],
            1e-12,
        )
        .unwrap();
        let shocked = matrix.bump_asset(0.125).unwrap();
        let wire = serde_json::to_value(&shocked).unwrap();
        assert_eq!(wire["psd_tolerance"], 1e-12);
        assert_eq!(
            wire["correlations"],
            serde_json::json!([1.0, 0.375, 0.375, 1.0])
        );
        assert_eq!(
            serde_json::from_value::<CorrelationStructure>(wire).unwrap(),
            shocked
        );
    }
}
