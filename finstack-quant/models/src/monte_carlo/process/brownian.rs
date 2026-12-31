//! Brownian motion (Wiener) processes for generic time series modeling.
//!
//! Provides additive Gaussian processes that are useful beyond financial pricing,
//! e.g., generic diffusion dynamics for continuous time series.
//!
//! # Dynamics
//!
//! The one-dimensional process follows
//!
//! ```text
//! dX_t = μ dt + σ dW_t
//! ```
//!
//! where `μ` is the drift per year and `σ` is the diffusion scale per square
//! root year. The multi-dimensional variant applies the same form componentwise
//! and can attach an optional row-major correlation matrix for downstream
//! metadata consumers.

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use crate::monte_carlo::traits::ProcessMetadata;

finstack_quant_core::wire_fields! {
/// Parameters for one-dimensional Brownian motion with drift.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct BrownianParams {
    /// Constant drift per year.
    pub(crate) mu: f64,
    /// Constant diffusion scale per square root year.
    #[schemars(range(min=0.0))]
    pub(crate) sigma: f64,
}

#[serde(remote="BrownianParams",deny_unknown_fields)]
struct BrownianParamsWire;
}
finstack_quant_core::checked_wire!(BrownianParams, BrownianParamsWire, BrownianParams::validate);
impl BrownianParams {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        Self::new(self.mu, self.sigma).map(|_| ())
    }

    /// Create Brownian-motion parameters.
    ///
    /// # Arguments
    ///
    /// * `mu` - Constant drift per year.
    /// * `sigma` - Constant diffusion scale per square root year.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `mu` is non-finite or `sigma` is
    /// non-finite or negative.
    pub fn new(mu: f64, sigma: f64) -> finstack_quant_core::Result<Self> {
        if !mu.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Brownian mu (drift) must be finite, got {mu}"
            )));
        }
        if !sigma.is_finite() || sigma < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Brownian sigma (diffusion scale) must be finite and non-negative, got {sigma}"
            )));
        }
        Ok(Self { mu, sigma })
    }
}

/// One-dimensional additive Brownian motion with constant drift and diffusion.
#[derive(Debug, Clone)]
pub struct BrownianProcess {
    params: BrownianParams,
}

impl BrownianProcess {
    /// Create a Brownian process from explicit parameters.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated annual additive drift and diffusion in state units.
    pub fn new(params: BrownianParams) -> Self {
        Self { params }
    }

    /// Drift parameter μ.
    pub fn mu(&self) -> f64 {
        self.params.mu
    }

    /// Diffusion parameter σ.
    pub fn sigma(&self) -> f64 {
        self.params.sigma
    }
}

impl StochasticProcess for BrownianProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_brownian")
    }
    fn validate_initial_domain(&self, _state: &[f64]) -> finstack_quant_core::Result<()> {
        BrownianParams::new(self.mu(), self.sigma()).map(|_| ())
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        // dX = μ dt + σ dW
        out[0] = self.params.mu;
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        out[0] = self.params.sigma;
        Ok(())
    }
}

impl ProcessMetadata for BrownianProcess {
    fn metadata(&self) -> ProcessParams {
        let mut p = ProcessParams::new("Brownian");
        p.add_param("mu", self.params.mu);
        p.add_param("sigma", self.params.sigma);
        p.with_factors(vec!["x".to_string()])
    }
}

/// Multi-dimensional Brownian motion.
///
/// Correlation, when present, is metadata describing the relationship between
/// the components. Simulation code that needs correlated shocks should apply the
/// appropriate transformation before calling a diagonal discretization scheme.
#[derive(Debug, Clone)]
pub struct MultiBrownianProcess {
    mus: Vec<f64>,
    sigmas: Vec<f64>,
    /// Optional row-major `n x n` correlation matrix.
    correlation: Option<Vec<f64>>,
    /// Conditional-variance tolerance in [0, 1), supplied only with a correlation matrix.
    pivot_tolerance: Option<f64>,
}

impl MultiBrownianProcess {
    /// Create a multi-dimensional Brownian motion.
    ///
    /// # Arguments
    ///
    /// * `mus` - Per-component drifts per year.
    /// * `sigmas` - Per-component diffusion scales per square root year.
    /// * `correlation` - Optional row-major `n x n` correlation matrix.
    /// * `pivot_tolerance` - Finite conditional-variance threshold in [0, 1), required with a driver matrix and omitted otherwise.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `mus` is empty, `sigmas` has a
    /// different length, any drift is non-finite, any diffusion scale is
    /// non-finite or negative, or `correlation` is not a valid `n x n`
    /// correlation matrix.
    pub fn new(
        mus: Vec<f64>,
        sigmas: Vec<f64>,
        correlation: Option<Vec<f64>>,
        pivot_tolerance: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let n = mus.len();
        if n == 0 || sigmas.len() != n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "MultiBrownian mus and sigmas must be non-empty and equally sized, got {n} and {}",
                sigmas.len()
            )));
        }
        if mus.iter().any(|mu| !mu.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "MultiBrownian mus (drifts) must be finite".to_string(),
            ));
        }
        if sigmas
            .iter()
            .any(|sigma| !sigma.is_finite() || *sigma < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "MultiBrownian sigmas (diffusion scales) must be finite and non-negative"
                    .to_string(),
            ));
        }
        super::validate_driver(correlation.as_deref(), n, pivot_tolerance)?;
        Ok(Self {
            mus,
            sigmas,
            correlation,
            pivot_tolerance,
        })
    }

    /// Dimension.
    pub fn dim(&self) -> usize {
        self.mus.len()
    }

    /// Correlation matrix if present.
    pub fn correlation(&self) -> Option<&[f64]> {
        self.correlation.as_deref()
    }
}

impl StochasticProcess for MultiBrownianProcess {
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_brownian")
    }

    fn dim(&self) -> usize {
        self.mus.len()
    }

    fn num_factors(&self) -> usize {
        self.mus.len()
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        out.copy_from_slice(&self.mus);
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        out.copy_from_slice(&self.sigmas);
        Ok(())
    }

    fn correlation_tolerance(&self) -> Option<f64> {
        self.pivot_tolerance
    }

    fn factor_correlation(&self) -> Option<Vec<f64>> {
        self.correlation.clone()
    }
}

impl ProcessMetadata for MultiBrownianProcess {
    fn metadata(&self) -> ProcessParams {
        let mut p = ProcessParams::new("MultiBrownian");
        for (i, (&mu, &sigma)) in self.mus.iter().zip(self.sigmas.iter()).enumerate() {
            p.add_param(format!("mu_{}", i), mu);
            p.add_param(format!("sigma_{}", i), sigma);
        }
        if let Some(tol) = self.pivot_tolerance {
            p.add_param("pivot_tolerance", tol);
        }
        let p = if let Some(ref corr) = self.correlation {
            p.with_correlation(corr.clone())
        } else {
            p
        };
        let factor_names: Vec<String> = (0..self.mus.len()).map(|i| format!("x_{}", i)).collect();
        p.with_factors(factor_names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_brownian_drift_diffusion() {
        let proc = crate::monte_carlo::process::brownian::BrownianParams::new(0.1, 0.3)
            .map(BrownianProcess::new)
            .unwrap();
        let mut mu = [0.0];
        let mut sig = [0.0];
        proc.drift(0.0, &[0.0], &mut mu).expect("valid drift");
        proc.diffusion(0.0, &[0.0], &mut sig)
            .expect("valid diffusion");
        assert!((mu[0] - 0.1).abs() < 1e-12);
        assert!((sig[0] - 0.3).abs() < 1e-12);
        assert!(proc.factor_correlation().is_none());
    }

    #[test]
    fn test_multi_brownian_metadata() {
        let mu = vec![0.1, -0.2];
        let sig = vec![0.3, 0.5];
        let corr = vec![1.0, 0.2, 0.2, 1.0];
        let proc = MultiBrownianProcess::new(mu, sig, Some(corr), Some(0.0)).unwrap();
        assert_eq!(proc.dim(), 2);
        let md = proc.metadata();
        assert_eq!(md.process_type, "MultiBrownian");
        assert_eq!(md.parameters.get("mu_0"), Some(&0.1));
        assert_eq!(md.parameters.get("sigma_1"), Some(&0.5));
        assert!(md.correlation.is_some());
        assert_eq!(md.factor_names, vec!["x_0".to_string(), "x_1".to_string()]);
    }

    #[test]
    fn invalid_brownian_inputs_are_errors() {
        assert!(BrownianParams::new(f64::NAN, 0.1).is_err());
        assert!(BrownianParams::new(0.0, -0.1).is_err());
        assert!(MultiBrownianProcess::new(vec![], vec![], None, None).is_err());
        assert!(MultiBrownianProcess::new(vec![0.0, 0.0], vec![0.1], None, None).is_err());
        assert!(MultiBrownianProcess::new(vec![0.0, 0.0], vec![0.1, -0.1], None, None).is_err());
        assert!(
            MultiBrownianProcess::new(vec![0.0, 0.0], vec![0.1, 0.1], Some(vec![1.0]), Some(0.0))
                .is_err()
        );
    }
}
