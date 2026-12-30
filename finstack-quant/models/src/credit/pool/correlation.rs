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
            } => Self::matrix(correlations, labels),
        }
    }
}

impl Default for CorrelationStructure {
    fn default() -> Self {
        CorrelationStructure::Flat {
            asset_correlation: 0.10,
        }
    }
}

impl CorrelationStructure {
    /// Create and validate a flat correlation structure.
    ///
    /// # Arguments
    ///
    /// * `asset_correlation` - Pairwise default correlation in `[0, 0.99]`.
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
    /// * `intra_sector` - Same-sector default correlation in `[0, 0.99]`.
    /// * `inter_sector` - Cross-sector default correlation in `[0, 0.99]`.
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
    /// * `labels` - Row/column labels aligned with the matrix dimensions.
    ///
    /// # Errors
    ///
    /// Returns an error for shape, range, diagonal, symmetry, or PSD failures.
    pub fn matrix(
        correlations: Vec<f64>,
        labels: Vec<String>,
    ) -> finstack_quant_core::Result<Self> {
        let structure = Self::Matrix {
            correlations,
            labels,
        };
        structure.validate()?;
        Ok(structure)
    }

    /// Get the asset (default) correlation.
    ///
    /// For sectored structures, returns the average correlation.
    pub fn asset_correlation(&self) -> f64 {
        match self {
            CorrelationStructure::Flat { asset_correlation } => *asset_correlation,
            CorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => {
                // Average correlation (simplified)
                0.5 * intra_sector + 0.5 * inter_sector
            }
            CorrelationStructure::Matrix {
                correlations,
                labels,
            } => {
                // Average off-diagonal correlation
                let n = labels.len();
                if n < 2 {
                    return 0.0;
                }
                let mut sum = 0.0;
                let mut count = 0;
                for i in 0..n {
                    for j in 0..n {
                        if i != j
                            && let Some(value) = correlations.get(i * n + j)
                        {
                            sum += *value;
                            count += 1;
                        }
                    }
                }
                if count > 0 { sum / count as f64 } else { 0.0 }
            }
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
    /// nonzero bumped parameter leaves its valid range (`[0, 0.99]` for
    /// flat/sectored, `[-0.99, 0.99]` for matrix off-diagonals), a sectored
    /// bump yields `inter_sector > intra_sector`, or a matrix bump fails
    /// symmetry, bounds, or positive-semidefiniteness validation.
    pub fn bump_asset(&self, delta: f64) -> finstack_quant_core::Result<Self> {
        const LO: f64 = 0.0;
        const HI: f64 = 0.99;
        if !delta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Correlation bump delta must be finite, got {delta}"
            )));
        }
        if delta == 0.0 {
            self.validate()?;
            return Ok(self.clone());
        }
        match self {
            CorrelationStructure::Flat { asset_correlation } => {
                let new_asset = asset_correlation + delta;
                validate_correlation_value(new_asset, LO, HI, "asset_correlation")?;
                Ok(CorrelationStructure::Flat {
                    asset_correlation: new_asset,
                })
            }
            CorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => {
                let new_intra = intra_sector + delta;
                let new_inter = inter_sector + delta;
                validate_correlation_value(new_intra, LO, HI, "intra_sector")?;
                validate_correlation_value(new_inter, LO, HI, "inter_sector")?;
                if new_inter > new_intra {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Correlation inter_sector = {new_inter} cannot exceed intra_sector = {new_intra}"
                    )));
                }
                Ok(CorrelationStructure::Sectored {
                    intra_sector: new_intra,
                    inter_sector: new_inter,
                })
            }
            CorrelationStructure::Matrix {
                correlations,
                labels,
            } => {
                const MATRIX_LO: f64 = -0.99;
                let n = labels.len();
                let mut new_corrs = correlations.clone();
                for i in 0..n {
                    for j in 0..n {
                        if i != j {
                            let idx = i * n + j;
                            if let Some(rho) = new_corrs.get_mut(idx) {
                                let bumped = *rho + delta;
                                validate_correlation_value(
                                    bumped,
                                    MATRIX_LO,
                                    HI,
                                    "matrix off-diagonal",
                                )?;
                                *rho = bumped;
                            }
                        }
                    }
                }
                finstack_quant_core::math::linalg::validate_correlation_matrix(
                    &new_corrs, n, 1e-10,
                )?;
                Ok(CorrelationStructure::Matrix {
                    correlations: new_corrs,
                    labels: labels.clone(),
                })
            }
        }
    }

    /// Validate the correlation structure.
    ///
    /// For `Flat` and `Sectored` variants, checks that correlations are within
    /// \[0, 0.99\] (and `inter_sector <= intra_sector`). For `Matrix`, verifies that:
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
                validate_correlation_value(*asset_correlation, 0.0, 0.99, "asset_correlation")
            }
            CorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => {
                validate_correlation_value(*intra_sector, 0.0, 0.99, "intra_sector")?;
                validate_correlation_value(*inter_sector, 0.0, 0.99, "inter_sector")?;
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
            } => finstack_quant_core::math::linalg::validate_correlation_matrix(
                correlations,
                labels.len(),
                1e-10,
            )
            .map_err(Into::into),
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

        assert!((corr.asset_correlation() - 0.10).abs() < 1e-10);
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
    fn test_default() {
        let corr = CorrelationStructure::default();
        assert!(matches!(corr, CorrelationStructure::Flat { .. }));
        assert!(corr.asset_correlation() > 0.0);
    }

    #[test]
    fn test_bump_asset_flat() {
        let corr = CorrelationStructure::flat(0.20).expect("valid flat correlation");
        let bumped = corr.bump_asset(0.05).expect("valid bump");

        assert!((bumped.asset_correlation() - 0.25).abs() < 1e-10);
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
        )
        .expect("valid correlation matrix");
        assert!(corr.validate().is_ok());
    }

    #[test]
    fn test_validate_matrix_diagonal_not_one() {
        // Bypass constructor fallback by building directly
        let corr = CorrelationStructure::Matrix {
            correlations: vec![0.9, 0.5, 0.5, 1.0],
            labels: vec!["A".to_string(), "B".to_string()],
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
    fn test_matrix_asset_correlation_uses_label_count() {
        let corr = CorrelationStructure::Matrix {
            correlations: vec![1.0, 0.3, 0.5],
            labels: vec!["A".to_string(), "B".to_string()],
        };

        assert!((corr.asset_correlation() - 0.4).abs() < 1e-10);
    }

    #[test]
    fn test_bump_asset_zero_preserves_psd_unit_off_diagonal_matrix() {
        let corr = CorrelationStructure::matrix(
            vec![1.0, 1.0, 1.0, 1.0],
            vec!["A".to_string(), "B".to_string()],
        )
        .expect("PSD matrix with unit off-diagonals is valid");
        let unchanged = corr
            .bump_asset(0.0)
            .expect("zero delta must remain a no-op on valid PSD matrix");
        assert_eq!(unchanged, corr);
        assert!(corr.bump_asset(0.01).is_err());
    }
}
