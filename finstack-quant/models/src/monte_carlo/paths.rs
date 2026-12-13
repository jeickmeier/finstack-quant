//! Model parameter metadata shared by pricing and standalone path simulation.

use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Metadata describing the process behind a captured dataset.
///
/// This structure is typically populated by
/// [`crate::monte_carlo::traits::ProcessMetadata`] implementations and stored in a
/// [`crate::capture::PathDataset`]. It describes how to interpret captured state vectors rather
/// than how to price the instrument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProcessParams {
    /// Process type identifier, such as `"GBM"` or `"Heston"`.
    pub process_type: String,
    /// Process parameters keyed by implementation-defined names such as `r`,
    /// `q`, `sigma`, `kappa`, or `theta`.
    pub parameters: BTreeMap<String, f64>,
    /// Optional row-major `n x n` correlation matrix.
    pub correlation: Option<Vec<f64>>,
    /// Names describing the order of captured state-vector entries.
    pub factor_names: Vec<String>,
    /// Outcome denomination when the pricing owner applies a position
    /// conversion after estimating per-unit path values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
}

impl ProcessParams {
    /// Create empty metadata for a process family.
    ///
    /// # Arguments
    ///
    /// * `process_type` - Model identifier for interpreting the captured state vector.
    pub fn new(process_type: impl Into<String>) -> Self {
        Self {
            process_type: process_type.into(),
            parameters: BTreeMap::default(),
            correlation: None,
            factor_names: Vec::new(),
            basis: None,
        }
    }

    /// Describe only known model coordinates. A custom factor name has no
    /// implied financial unit, even when the model reports a Money payoff.
    ///
    /// # Arguments
    ///
    /// * `recorder` - Recorder created with this process's ordered factor names.
    pub(crate) fn annotate(&self, recorder: &mut crate::capture::PathRecorder) {
        let dataset = recorder.dataset_mut();
        dataset.basis.clone_from(&self.basis);
        for factor in &mut dataset.factors {
            let unit = match (self.process_type.as_str(), factor.name.as_str()) {
                ("SchwartzSmith", "x") => "log_ratio",
                ("SchwartzSmith", "y") => "log_spot_quote",
                (
                    "GBM" | "PiecewiseGBM" | "GBMWithDividends" | "LocalVol" | "Heston"
                    | "RoughHeston" | "rBergomi",
                    "spot",
                ) => "spot_quote",
                ("MultiGBM", name) if name.starts_with("spot_") => "spot_quote",
                ("Heston" | "RoughHeston", "variance") => "annual_variance",
                ("CheyetteRoughVol", "variance") => "squared_rate",
                ("RevolvingCredit", "utilization") => "ratio",
                ("HullWhite1F" | "CIR" | "RevolvingCredit", "short_rate")
                | ("RevolvingCredit", "credit_spread")
                | ("CheyetteRoughVol", "rate")
                | ("CIR++", "x")
                | ("LMM", _) => "annual_decimal",
                _ => continue,
            };
            unit.clone_into(&mut factor.unit);
        }
    }

    /// Add a named process parameter.
    ///
    /// # Arguments
    ///
    /// * `key` - Stable model parameter name, replacing an existing entry of the same name.
    /// * `value` - Finite model-native parameter value, such as a decimal volatility.
    pub fn add_param(&mut self, key: impl Into<String>, value: f64) {
        self.parameters.insert(key.into(), value);
    }

    /// Attach a row-major correlation matrix.
    ///
    /// When `factor_names` is also present, its order must match the ordering of
    /// this matrix.
    ///
    /// # Arguments
    ///
    /// * `correlation` - Nonempty flattened square matrix in the model's factor order.
    pub fn with_correlation(mut self, correlation: Vec<f64>) -> Self {
        self.correlation = Some(correlation);
        self
    }

    /// Attach state-vector names in capture order.
    ///
    /// # Arguments
    ///
    /// * `names` - One label per raw state coordinate, in observation order.
    pub fn with_factors(mut self, names: Vec<String>) -> Self {
        self.factor_names = names;
        self
    }

    /// Infer the matrix dimension from `correlation`.
    pub fn dim(&self) -> Option<usize> {
        self.correlation.as_ref().and_then(|corr| {
            let dim = (corr.len() as f64).sqrt().round() as usize;
            if dim * dim == corr.len() {
                Some(dim)
            } else {
                None
            }
        })
    }

    /// Validate metadata consistency for captured-path consumers.
    ///
    /// # Errors
    ///
    /// Returns an error when:
    ///
    /// * `correlation` is present but is not a square matrix
    /// * `correlation` is present but empty
    /// * `factor_names` is present and its length does not match the implied
    ///   correlation dimension
    /// * process parameters or correlation entries are nonfinite
    pub fn validate(&self) -> Result<()> {
        if self
            .parameters
            .values()
            .chain(self.correlation.iter().flatten())
            .any(|x| !x.is_finite())
        {
            return Err(Error::Validation(
                "nonfinite captured process metadata".into(),
            ));
        }
        if let Some(correlation) = &self.correlation {
            let dim = self.dim().ok_or_else(|| {
                Error::Validation(
                    "ProcessParams correlation metadata must be a square matrix".to_string(),
                )
            })?;

            if !self.factor_names.is_empty() && self.factor_names.len() != dim {
                return Err(Error::Validation(format!(
                    "ProcessParams factor_names length {} does not match correlation dimension {}",
                    self.factor_names.len(),
                    dim
                )));
            }

            if correlation.is_empty() {
                return Err(Error::Validation(
                    "ProcessParams correlation metadata cannot be empty".to_string(),
                ));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_params() {
        let mut params = ProcessParams::new("GBM");
        params.add_param("r", 0.05);
        params.add_param("q", 0.02);
        params.add_param("sigma", 0.2);

        assert_eq!(params.process_type, "GBM");
        assert_eq!(params.parameters.get("r"), Some(&0.05));
        assert_eq!(params.parameters.get("sigma"), Some(&0.2));
    }

    #[test]
    fn test_process_params_serializes_parameters_in_key_order() {
        let mut params = ProcessParams::new("Heston");
        params.add_param("theta", 0.04);
        params.add_param("kappa", 2.0);
        params.add_param("vol_of_vol", 0.3);

        let json = serde_json::to_string(&params).expect("serialize process params");

        let kappa_idx = json.find("\"kappa\"").expect("kappa key present");
        let vol_of_vol_idx = json.find("\"vol_of_vol\"").expect("vol_of_vol key present");
        let theta_idx = json.find("\"theta\"").expect("theta key present");
        assert!(kappa_idx < theta_idx);
        assert!(theta_idx < vol_of_vol_idx);
    }

    #[test]
    fn test_process_params_rejects_non_square_correlation_metadata() {
        let params = ProcessParams::new("MultiGBM").with_correlation(vec![1.0, 0.5, 0.5]);

        let err = params
            .validate()
            .expect_err("non-square correlation metadata should be rejected");
        assert!(err.to_string().contains("square"));
    }

    #[test]
    fn test_process_params_rejects_factor_name_dimension_mismatch() {
        let params = ProcessParams::new("MultiGBM")
            .with_correlation(vec![1.0, 0.5, 0.5, 1.0])
            .with_factors(vec![
                "spot_0".to_string(),
                "spot_1".to_string(),
                "spot_2".to_string(),
            ]);

        let err = params
            .validate()
            .expect_err("factor name mismatch should be rejected");
        assert!(err.to_string().contains("factor_names"));
    }
}
