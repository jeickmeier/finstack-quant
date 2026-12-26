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

    /// Bump asset correlation by the given amount and report whether any
    /// underlying field was clamped.
    ///
    /// For flat structures, bumps the single asset correlation.
    /// For sectored structures, bumps intra-sector by `delta` and inter-sector by `delta * 0.5`.
    /// For matrix structures, bumps all off-diagonal elements.
    ///
    /// Scenario adapters surface the clamp report as a warning. The clamp is detected at the underlying field level
    /// (`asset_correlation`, `intra_sector`, `inter_sector`, or each off-diagonal
    /// matrix entry) rather than at the aggregated
    /// [`Self::asset_correlation`] value, which for `Sectored` averages
    /// intra/inter and would not move by the requested `delta` even without
    /// clamping.
    ///
    /// # Returns
    ///
    /// `(new_structure, clamp_info)`. `clamp_info` is `Some` iff at least one
    /// underlying field required clamping; the string describes which field(s)
    /// were clamped and to what value.
    ///
    /// # Arguments
    ///
    /// * `delta` - Amount to add to the correlation, in correlation points
    ///   (`0.05` moves 0.20 to 0.25); each bumped field is clamped to
    ///   `[0, 0.99]`.
    pub fn bump_asset(&self, delta: f64) -> (Self, Option<String>) {
        const LO: f64 = 0.0;
        const HI: f64 = 0.99;
        match self {
            CorrelationStructure::Flat { asset_correlation } => {
                let target = asset_correlation + delta;
                let new_asset = target.clamp(LO, HI);
                let clamp_info = if (new_asset - target).abs() > 1e-12 {
                    Some(format!(
                        "asset_correlation clamped to {new_asset:.4} (requested {target:.4})"
                    ))
                } else {
                    None
                };
                (
                    CorrelationStructure::Flat {
                        asset_correlation: new_asset,
                    },
                    clamp_info,
                )
            }
            CorrelationStructure::Sectored {
                intra_sector,
                inter_sector,
            } => {
                let intra_target = intra_sector + delta;
                let inter_target = inter_sector + delta * 0.5;
                let new_intra = intra_target.clamp(LO, HI);
                let new_inter = inter_target.clamp(LO, HI);
                let intra_clamped = (new_intra - intra_target).abs() > 1e-12;
                let inter_clamped = (new_inter - inter_target).abs() > 1e-12;
                let clamp_info = match (intra_clamped, inter_clamped) {
                    (false, false) => None,
                    (true, false) => Some(format!(
                        "intra_sector clamped to {new_intra:.4} (requested {intra_target:.4})"
                    )),
                    (false, true) => Some(format!(
                        "inter_sector clamped to {new_inter:.4} (requested {inter_target:.4})"
                    )),
                    (true, true) => Some(format!(
                        "intra_sector clamped to {new_intra:.4} (requested {intra_target:.4}) \
                         and inter_sector clamped to {new_inter:.4} (requested {inter_target:.4})"
                    )),
                };
                (
                    CorrelationStructure::Sectored {
                        intra_sector: new_intra,
                        inter_sector: new_inter,
                    },
                    clamp_info,
                )
            }
            CorrelationStructure::Matrix {
                correlations,
                labels,
            } => {
                const MATRIX_LO: f64 = -0.99;
                let n = labels.len();
                let mut new_corrs = correlations.clone();
                let mut clamp_count: usize = 0;
                for i in 0..n {
                    for j in 0..n {
                        if i != j {
                            let idx = i * n + j;
                            if let Some(rho) = new_corrs.get_mut(idx) {
                                let target = *rho + delta;
                                let clamped = target.clamp(MATRIX_LO, HI);
                                if (clamped - target).abs() > 1e-12 {
                                    clamp_count += 1;
                                }
                                *rho = clamped;
                            }
                        }
                    }
                }
                let clamp_info = if clamp_count > 0 {
                    Some(format!(
                        "{clamp_count} matrix off-diagonal entr{} clamped to [{MATRIX_LO}, {HI}]",
                        if clamp_count == 1 { "y" } else { "ies" }
                    ))
                } else {
                    None
                };
                (
                    CorrelationStructure::Matrix {
                        correlations: new_corrs,
                        labels: labels.clone(),
                    },
                    clamp_info,
                )
            }
        }
    }

    /// Validate the correlation structure.
    ///
    /// For `Flat` and `Sectored` variants, checks that correlations are within
    /// \[0, 0.99\]. For `Matrix`, verifies that:
    /// - diagonal elements are 1.0
    /// - the matrix is symmetric
    /// - all entries are within \[-1, 1\]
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
                validate_correlation_value(*inter_sector, 0.0, 0.99, "inter_sector")
            }
            CorrelationStructure::Matrix {
                correlations,
                labels,
            } => finstack_quant_core::math::linalg::validate_correlation_matrix(
                correlations,
                labels.len(),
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
        let bumped = corr.bump_asset(0.05).0;

        assert!((bumped.asset_correlation() - 0.25).abs() < 1e-10);
    }

    #[test]
    fn test_bump_asset_sectored() {
        let corr = CorrelationStructure::sectored(0.30, 0.10).expect("valid sector correlation");
        let bumped = corr.bump_asset(0.10).0;

        let CorrelationStructure::Sectored {
            intra_sector,
            inter_sector,
        } = bumped
        else {
            panic!("should be sectored");
        };
        // Intra bumps by full delta
        assert!((intra_sector - 0.40).abs() < 1e-10);
        // Inter bumps by half delta
        assert!((inter_sector - 0.15).abs() < 1e-10);
    }

    #[test]
    fn test_bump_asset_clamping() {
        let corr = CorrelationStructure::flat(0.95).expect("valid flat correlation");
        let bumped = corr.bump_asset(0.10).0;

        assert!(bumped.asset_correlation() <= 0.99);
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
}
