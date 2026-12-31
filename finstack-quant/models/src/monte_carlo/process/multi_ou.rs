//! Multi-dimensional Ornstein–Uhlenbeck (OU) process for generic time series.
//!
//! State dynamics for each component i:
//! dX_i = κ_i (θ_i - X_i) dt + σ_i dW_i
//! with optional correlation across the driving Brownian motions.
//!
//! `κ_i` is the mean-reversion speed per year, `θ_i` is the long-run level in
//! state units, and `σ_i` is the diffusion scale per square root year.

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use crate::monte_carlo::traits::ProcessMetadata;

finstack_quant_core::wire_fields! {
/// Parameters for a multi-dimensional Ornstein-Uhlenbeck process.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct MultiOuParams {
    /// Mean-reversion speeds `κ_i` per year.
    pub(crate) kappas: Vec<f64>,
    /// Long-run means `θ_i` in state units.
    pub(crate) thetas: Vec<f64>,
    /// Diffusion scales `σ_i` per square root year.
    pub(crate) sigmas: Vec<f64>,
    /// Optional row-major `n x n` correlation matrix.
    pub(crate) correlation: Option<Vec<f64>>,
    /// Conditional-variance tolerance in [0, 1), supplied only with a correlation matrix.
    pub(crate) pivot_tolerance: Option<f64>,
}

#[serde(remote="MultiOuParams",deny_unknown_fields)]
struct MultiOuParamsWire;
}
finstack_quant_core::checked_wire!(MultiOuParams, MultiOuParamsWire, MultiOuParams::validate);
impl MultiOuParams {
    /// Create OU parameters.
    ///
    /// # Arguments
    ///
    /// * `kappas` - Mean-reversion speeds per year.
    /// * `thetas` - Long-run levels in state units.
    /// * `sigmas` - Diffusion scales per square root year.
    /// * `correlation` - Optional row-major `n x n` correlation matrix.
    /// * `pivot_tolerance` - Finite conditional-variance threshold in [0, 1), required with a driver matrix and omitted otherwise.
    ///
    /// # Errors
    ///
    /// Returns the validation errors of [`Self::validate`].
    pub fn new(
        kappas: Vec<f64>,
        thetas: Vec<f64>,
        sigmas: Vec<f64>,
        correlation: Option<Vec<f64>>,
        pivot_tolerance: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let params = Self {
            kappas,
            thetas,
            sigmas,
            correlation,
            pivot_tolerance,
        };
        params.validate()?;
        Ok(params)
    }

    /// Check the shape and range of every parameter.
    ///
    /// The wire format uses this same check on input and output.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `kappas` is empty, `thetas` or
    /// `sigmas` has a different length, any value is non-finite, any diffusion
    /// scale is negative, or `correlation` is not a valid `n x n` correlation
    /// matrix.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let n = self.kappas.len();
        if n == 0 || self.thetas.len() != n || self.sigmas.len() != n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MultiOU kappas, thetas and sigmas must be non-empty and equally sized, \
                 got {n}, {} and {}",
                self.thetas.len(),
                self.sigmas.len()
            )));
        }
        if self.kappas.iter().any(|&k| k < 0.0) {
            return Err(finstack_quant_core::Error::Validation(
                "MultiOU speeds must be nonnegative".into(),
            ));
        }
        if self
            .kappas
            .iter()
            .chain(&self.thetas)
            .any(|value| !value.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "MultiOU kappas and thetas must be finite".to_string(),
            ));
        }
        if self
            .sigmas
            .iter()
            .any(|sigma| !sigma.is_finite() || *sigma < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "MultiOU sigmas (diffusion scales) must be finite and non-negative".to_string(),
            ));
        }
        super::validate_driver(self.correlation.as_deref(), n, self.pivot_tolerance)?;
        Ok(())
    }
}

/// Multi-dimensional Ornstein-Uhlenbeck process.
#[derive(Debug, Clone)]
pub struct MultiOuProcess {
    pub(crate) params: MultiOuParams,
}

impl MultiOuProcess {
    /// Create a multi-dimensional Ornstein-Uhlenbeck process.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated mean-reversion, level and diffusion vectors in state order.
    pub fn new(params: MultiOuParams) -> Self {
        Self { params }
    }

    /// Return the number of state variables in the process.
    pub fn dim(&self) -> usize {
        self.params.kappas.len()
    }

    /// Borrow the optional row-major correlation matrix.
    pub fn correlation(&self) -> Option<&[f64]> {
        self.params.correlation.as_deref()
    }
}

impl StochasticProcess for MultiOuProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_multi_ou")
    }
    fn validate_initial_domain(&self, _state: &[f64]) -> finstack_quant_core::Result<()> {
        self.params.validate()
    }

    fn dim(&self) -> usize {
        self.dim()
    }

    fn num_factors(&self) -> usize {
        self.dim()
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        for i in 0..self.dim() {
            out[i] = super::scaled_difference(self.params.thetas[i], x[i], self.params.kappas[i])?;
        }
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        out.copy_from_slice(&self.params.sigmas);
        Ok(())
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        self.params.correlation.clone()
    }
}

impl ProcessMetadata for MultiOuProcess {
    fn metadata(&self) -> ProcessParams {
        let mut p = ProcessParams::new("MultiOU");
        for i in 0..self.dim() {
            p.add_param(format!("kappa_{}", i), self.params.kappas[i]);
            p.add_param(format!("theta_{}", i), self.params.thetas[i]);
            p.add_param(format!("sigma_{}", i), self.params.sigmas[i]);
        }
        if let Some(tol) = self.params.pivot_tolerance {
            p.add_param("pivot_tolerance", tol);
        }
        let p = if let Some(ref corr) = self.params.correlation {
            p.with_correlation(corr.clone())
        } else {
            p
        };
        let factor_names: Vec<String> = (0..self.dim()).map(|i| format!("x_{}", i)).collect();
        p.with_factors(factor_names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multi_ou_drift_diffusion() {
        let params =
            MultiOuParams::new(vec![2.0, 1.0], vec![1.0, -1.0], vec![0.3, 0.4], None, None)
                .unwrap();
        let proc = MultiOuProcess::new(params);
        let x = [0.0, 0.0];
        let mut mu = [0.0, 0.0];
        let mut sig = [0.0, 0.0];
        proc.drift(0.0, &x, &mut mu).expect("valid drift");
        proc.diffusion(0.0, &x, &mut sig).expect("valid diffusion");
        // Initial deviations of +/-1 at mean-reversion speeds 2 and 1.
        assert!((mu[0] - 2.0).abs() < 1e-12);
        assert!((mu[1] + 1.0).abs() < 1e-12);
        assert!((sig[0] - 0.3).abs() < 1e-12);
        assert!((sig[1] - 0.4).abs() < 1e-12);
    }

    #[test]
    fn invalid_multi_ou_params_are_errors() {
        assert!(MultiOuParams::new(vec![], vec![], vec![], None, None).is_err());
        assert!(MultiOuParams::new(vec![1.0, 1.0], vec![0.0], vec![0.1, 0.1], None, None).is_err());
        assert!(MultiOuParams::new(vec![1.0], vec![0.0], vec![-0.1], None, None).is_err());
        assert!(MultiOuParams::new(vec![f64::NAN], vec![0.0], vec![0.1], None, None).is_err());
        assert!(
            MultiOuParams::new(
                vec![1.0, 1.0],
                vec![0.0, 0.0],
                vec![0.1, 0.1],
                Some(vec![1.0]),
                Some(0.0)
            )
            .is_err()
        );
    }
}
