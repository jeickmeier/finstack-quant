//! Copula specification enum and the validated copula built from it.

use super::{random_factor_loading, student_t};
use crate::correlation::{Error, Result};

/// Fallible two-valued integrand over a copula factor realization.
pub type FactorPairIntegrand<'a> = dyn Fn(&[f64]) -> finstack_quant_core::Result<(f64, f64)> + 'a;

use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::{
    Error as CoreError, Result as CoreResult, validation::validate_f64_unit_interval,
};

/// Conditional default and tail diagnostics for a validated copula family.
///
/// Built by [`CopulaSpec::build`].
#[derive(Clone, Debug)]
pub struct Copula {
    spec: CopulaSpec,
}

impl Copula {
    /// Family and parameters used by the simulation and conditioning kernels.
    pub fn spec(&self) -> &CopulaSpec {
        &self.spec
    }

    /// Conditional probability given all common factors.
    ///
    /// # Arguments
    /// * `marginal_pd` - Unconditional default probability in [0, 1] for this period.
    /// * `factor_realization` - Gaussian `[Z]`, Student-t `[Z,W]` with positive scale, random loading `[Z,η]` or two-factor Gaussian `[global,sector]`. All coordinates must be finite.
    /// * `correlation` - Latent pair correlation in [0, 1].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::CopulaSpec;
    ///
    /// let copula = CopulaSpec::gaussian().build()?;
    /// let cond_pd = copula.conditional_default_prob(0.05, &[-1.0], 0.30).unwrap();
    ///
    /// assert!(cond_pd > 0.0 && cond_pd < 1.0);
    /// # Ok::<(), finstack_quant_models::correlation::Error>(())
    /// ```
    pub fn conditional_default_prob(
        &self,
        marginal_pd: f64,
        factor_realization: &[f64],
        correlation: f64,
    ) -> CoreResult<f64> {
        let marginal = self.spec.prepare_marginal(marginal_pd)?;
        self.conditional_default_prob_prepared(marginal, factor_realization, correlation)
    }

    /// Conditional default probabilities along a grid of the first common factor.
    ///
    /// Evaluates [`Self::conditional_default_prob`] at `[z, other_factors...]`
    /// for each `z`, inverting the marginal once.
    ///
    /// # Arguments
    /// * `marginal_pd` - Unconditional default probability in [0, 1] for this period.
    /// * `factor_values` - Values of the first common factor (the economy `Z`, or the global factor), in output order.
    /// * `other_factors` - The remaining common coordinates held fixed: empty for Gaussian, `[W]` for Student-t, `[η]` for random loading, `[sector]` for two-factor Gaussian.
    /// * `correlation` - Latent pair correlation in [0, 1].
    ///
    /// # Errors
    ///
    /// Rejects an empty grid or the first failing point of [`Self::conditional_default_prob`].
    pub fn conditional_default_curve(
        &self,
        marginal_pd: f64,
        factor_values: &[f64],
        other_factors: &[f64],
        correlation: f64,
    ) -> CoreResult<Vec<f64>> {
        let marginal = self.spec.prepare_marginal(marginal_pd)?;
        let prepared = self.spec.prepare(correlation)?;
        if factor_values.is_empty() {
            return Err(CoreError::Validation(
                "a nonempty copula factor grid is required".into(),
            ));
        }
        let mut coordinates = Vec::with_capacity(1 + other_factors.len());
        factor_values
            .iter()
            .map(|&z| {
                coordinates.clear();
                coordinates.push(z);
                coordinates.extend_from_slice(other_factors);
                prepared.condition(&coordinates)?.probability(marginal)
            })
            .collect()
    }

    /// Condition one inverted marginal, preparing the specified correlation for this call.
    ///
    /// For repeated factor nodes use [`CopulaSpec::prepare`] once and evaluate
    /// each node's [`ConditionalDefault::probability`] across the marginals.
    ///
    /// # Arguments
    /// * `marginal` - Validated probability and inverse for the copula's marginal law.
    /// * `factor_realization` - Full common coordinates as in [`Self::conditional_default_prob`].
    /// * `correlation` - Finite latent pair correlation in [0, 1].
    pub fn conditional_default_prob_prepared(
        &self,
        marginal: PreparedMarginal,
        factor_realization: &[f64],
        correlation: f64,
    ) -> CoreResult<f64> {
        self.spec
            .prepare(correlation)?
            .condition(factor_realization)?
            .probability(marginal)
    }

    /// Transform an open uniform into the shared mixing variable when required.
    ///
    /// One inverse-CDF draw per period keeps the realization deterministic and
    /// order-stable, with no rejection loop: the shared scale `W` for
    /// Student-t, the loading shock `η` for random loading, one otherwise.
    ///
    /// # Arguments
    /// * `u01` - Finite uniform draw strictly inside (0, 1).
    pub fn sample_mixing(&self, u01: f64) -> CoreResult<f64> {
        if !u01.is_finite() || u01 <= 0.0 || u01 >= 1.0 {
            return Err(CoreError::Validation(format!(
                "copula mixing requires a finite uniform draw strictly inside (0, 1), got {u01}"
            )));
        }
        match self.spec {
            CopulaSpec::StudentT { degrees_of_freedom } => {
                student_t::mixing_scale(degrees_of_freedom, u01)
            }
            CopulaSpec::RandomFactorLoading { .. } => random_factor_loading::loading_shock(u01),
            CopulaSpec::Gaussian | CopulaSpec::TwoFactorGaussian { .. } => Ok(1.0),
        }
    }

    /// Number of independent conditioning coordinates.
    pub fn num_factors(&self) -> usize {
        if self.spec.is_gaussian() { 1 } else { 2 }
    }

    /// Human-readable family name.
    pub fn model_name(&self) -> &'static str {
        match self.spec {
            CopulaSpec::Gaussian => "One-Factor Gaussian Copula",
            CopulaSpec::StudentT { .. } => "Student-t Copula",
            CopulaSpec::RandomFactorLoading { .. } => "Random Factor Loading Copula",
            CopulaSpec::TwoFactorGaussian { .. } => "Two-Factor Gaussian Copula",
        }
    }

    /// Common lower and upper pair tail coefficient.
    ///
    /// # Arguments
    /// * `correlation` - Finite latent pair correlation in [0, 1].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::CopulaSpec;
    ///
    /// let copula = CopulaSpec::student_t(5.0)?.build()?;
    /// let lambda = copula.tail_dependence(0.50).unwrap();
    ///
    /// assert!(lambda > 0.0);
    /// # Ok::<(), finstack_quant_models::correlation::Error>(())
    /// ```
    pub fn tail_dependence(&self, correlation: f64) -> CoreResult<f64> {
        validate_f64_unit_interval(correlation, "correlation")?;
        if correlation >= 1.0 {
            return Ok(1.0);
        }
        match self.spec {
            CopulaSpec::StudentT { degrees_of_freedom } => {
                student_t::tail_dependence(degrees_of_freedom, correlation)
            }
            CopulaSpec::RandomFactorLoading { loading_volatility }
                if loading_volatility > 0.0 && correlation > 0.0 =>
            {
                random_factor_loading::unit_loading_mass(loading_volatility, correlation)
            }
            _ => Ok(0.0),
        }
    }
}

/// A validated marginal paired with its normal or Student-t quantile.
#[derive(Clone, Copy, Debug)]
pub struct PreparedMarginal {
    pd: f64,
    threshold: f64,
    student_df: Option<u64>,
}

impl PreparedMarginal {
    fn check_law(self, student_df: Option<u64>) -> CoreResult<()> {
        if self.student_df != student_df {
            return Err(CoreError::Validation(
                "prepared marginal belongs to another copula law".into(),
            ));
        }
        Ok(())
    }

    /// Authored unconditional period probability as a decimal.
    pub fn get_probability(self) -> f64 {
        self.pd
    }
    /// Family quantile, including negative or positive infinity for literal endpoints.
    pub fn get_threshold(self) -> f64 {
        self.threshold
    }
}

/// Family parameters and immutable loading calibration reused for each period.
#[derive(Debug)]
pub struct PreparedCopula {
    spec: CopulaSpec,
    rho: f64,
    loading_location: Option<f64>,
}

/// One event law conditional on every common coordinate.
pub struct ConditionalDefault {
    student_df: Option<u64>,
    pub(super) offset: f64,
    residual: f64,
    scale: f64,
    independent: bool,
}

/// Fixed quadrature result for a scalar or a pair of simultaneous expectations.
#[derive(Debug, Clone, Copy)]
pub struct CopulaExpectation<const N: usize> {
    /// Normalized component integrals in callback order.
    pub values: [f64; N],
    /// Selected order on each independent standard normal axis.
    pub hermite_order: usize,
    /// Selected mixing order for Student-t only.
    pub laguerre_order: Option<u8>,
    /// Actual number of factor realizations passed to the callback.
    pub evaluations: usize,
}

// Keep both distances to the clipping boundaries until the residual
// standard deviation has been formed. Near one, the rounded loading alone
// cannot distinguish a positive residual from a genuine unit-loading atom.
pub(super) fn loading_coefficients(mu: f64, sigma: f64, eta: f64) -> CoreResult<(f64, f64)> {
    let beta = sigma.mul_add(eta, mu);
    let mut gap = (-sigma).mul_add(eta, 1. - mu);
    if beta == 0.0 || beta.to_bits() == 1.0_f64.to_bits() || gap == 0.0 {
        use finstack_quant_core::math::summation::scaled_dot;
        let difference = scaled_dot(&[1., -mu, -sigma], &[1., 1., eta])?;
        if difference <= 0.0 {
            return Ok((1., 0.));
        }
        gap = difference;
    }
    if beta <= 0. {
        return Ok((0., 1.));
    }
    if gap <= 0. {
        return Ok((1., 0.));
    }
    let residual = (gap * (1. + beta)).sqrt();
    if !residual.is_finite() || residual == 0. {
        return Err(CoreError::Internal("unresolved RFL residual".into()));
    }
    Ok((beta, residual))
}

impl PreparedCopula {
    /// Evaluate one or two quantities on a common fixed quadrature grid.
    /// Student-t and random loadings use the mixing variable as the outer
    /// axis. Two-factor Gaussian uses the global shock as its outer axis.
    /// Each axis is traversed in ascending order.
    ///
    /// # Arguments
    ///
    /// * `hermite_order` - Normal rule order, one of 5, 7, 10, 15 and 20.
    /// * `laguerre_order` - Required only for Student-t, in 10 through 64.
    /// * `max_evaluations` - Positive upper limit on total callbacks, checked before sampling.
    /// * `sample` - Fallible integrand receiving one conditioned law and returning
    ///   one or two finite unweighted samples. A failure stops traversal immediately.
    pub fn integrate<const N: usize>(
        &self,
        hermite_order: usize,
        laguerre_order: Option<u8>,
        max_evaluations: usize,
        mut sample: impl FnMut(ConditionalDefault) -> CoreResult<[f64; N]>,
    ) -> CoreResult<CopulaExpectation<N>> {
        use finstack_quant_core::math::{
            integration::GaussHermiteQuadrature, summation::scaled_dot,
        };
        use std::f64::consts::{PI, SQRT_2};
        if !(1..=2).contains(&N) || self.spec.is_student_t() != laguerre_order.is_some() {
            return Err(CoreError::Validation(
                "require one or two integrands and a mixing order only for Student-t".into(),
            ));
        }
        let rule = GaussHermiteQuadrature::new(hermite_order)?;
        let two = self.spec.is_two_factor_gaussian();
        let random = self.loading_location.is_some();
        let outer_count = match laguerre_order {
            Some(n) => usize::from(n),
            None if two || random => hermite_order,
            None => 1,
        };
        let count = outer_count
            .checked_mul(hermite_order)
            .filter(|&n| n <= max_evaluations)
            .ok_or_else(|| {
                CoreError::Validation("copula quadrature exceeds evaluation budget".into())
            })?;
        let normal: Vec<_> = rule
            .get_points()
            .iter()
            .zip(rule.get_weights())
            .map(|(&x, &w)| (SQRT_2 * x, w / PI.sqrt()))
            .collect();
        let outer = match (&self.spec, laguerre_order) {
            (CopulaSpec::StudentT { degrees_of_freedom }, Some(order)) => {
                student_t::student_t_mixing_quadrature(*degrees_of_freedom, order)?
            }
            _ if two || random => normal.clone(),
            _ => vec![(0., 1.)],
        };
        let mut components: [Vec<f64>; N] = std::array::from_fn(|_| Vec::with_capacity(count));
        let mut weights = Vec::with_capacity(count);
        for (x, wx) in outer {
            for &(y, wy) in &normal {
                let conditioned = if two {
                    self.condition(&[x, y])?
                } else if self.spec.is_gaussian() {
                    self.condition(&[y])?
                } else {
                    self.condition(&[y, x])?
                };
                let values = sample(conditioned)?;
                for (component, v) in components.iter_mut().zip(values) {
                    if !v.is_finite() {
                        return Err(CoreError::Internal(
                            "nonfinite copula quadrature sample".into(),
                        ));
                    }
                    component.push(v);
                }
                weights.push(wx * wy);
            }
        }
        let mut values = [0.; N];
        for (out, column) in values.iter_mut().zip(&components) {
            *out = scaled_dot(column, &weights)?;
        }
        Ok(CopulaExpectation {
            values,
            hermite_order,
            laguerre_order,
            evaluations: weights.len(),
        })
    }

    /// Calibrated location of the clipped Gaussian loading before the
    /// standard-normal shock. Constant loadings have no clipping boundaries
    /// to integrate and return `None`.
    pub fn get_loading_location(&self) -> Option<f64> {
        self.loading_location
    }

    pub(crate) fn validate_marginal(&self, marginal: PreparedMarginal) -> CoreResult<()> {
        marginal.check_law(self.spec.student_df())
    }

    pub(crate) fn requires_mixing(&self) -> bool {
        self.spec.is_student_t() || self.loading_location.is_some()
    }

    /// Freeze the common shocks once for every obligor sharing this realization.
    ///
    /// # Arguments
    /// * `factors` - Finite `[Z]` for Gaussian, `[Z,W]` with positive W for Student-t,
    ///   `[Z,η]` for random loading or `[global,sector]` for two-factor Gaussian.
    pub fn condition(&self, factors: &[f64]) -> CoreResult<ConditionalDefault> {
        let expected = if self.spec.is_gaussian() { 1 } else { 2 };
        if factors.len() != expected || factors.iter().any(|v| !v.is_finite()) {
            return Err(CoreError::Validation(format!(
                "copula requires {expected} finite factors, got {factors:?}"
            )));
        }
        let z = factors[0];
        let rho = self.rho;
        let mut law = ConditionalDefault {
            student_df: self.spec.student_df(),
            offset: rho.sqrt() * z,
            residual: (1.0 - rho).sqrt(),
            scale: 1.0,
            independent: rho == 0.0,
        };
        match self.spec {
            CopulaSpec::Gaussian => {}
            CopulaSpec::StudentT { .. } => {
                if factors[1] <= 0.0 {
                    return Err(CoreError::Validation(
                        "Student-t shared scale W must be positive".into(),
                    ));
                }
                law.scale = factors[1].sqrt();
                law.independent = false;
            }
            CopulaSpec::TwoFactorGaussian { sector_share } => {
                // Split the loading after taking the square root. The
                // variance of a component can underflow before its loading.
                let common = rho.sqrt();
                law.offset = finstack_quant_core::math::summation::scaled_dot(
                    &[
                        common * (1. - sector_share).sqrt(),
                        common * sector_share.sqrt(),
                    ],
                    factors,
                )?;
            }
            CopulaSpec::RandomFactorLoading { loading_volatility } => {
                if let Some(location) = self.loading_location {
                    let (beta, residual) =
                        loading_coefficients(location, loading_volatility, factors[1])?;
                    law.offset = beta * z;
                    law.residual = residual;
                    law.independent = beta == 0.;
                }
            }
        }
        if !law.offset.is_finite() || !law.residual.is_finite() {
            return Err(CoreError::Validation(
                "non-finite conditional copula geometry".into(),
            ));
        }
        Ok(law)
    }
}

impl ConditionalDefault {
    /// Whether an obligor keeps an idiosyncratic part under this realization.
    ///
    /// Without one, at correlation one or at a random loading clipped to one,
    /// default is a step at the marginal's threshold. An integral over the
    /// market factor has to split there.
    pub fn needs_residual(&self) -> bool {
        self.residual != 0.0
    }

    /// Reject a prepared marginal whose copula family or degrees of freedom do not match this law.
    #[inline]
    pub(crate) fn validate_marginal(&self, marginal: PreparedMarginal) -> CoreResult<()> {
        marginal.check_law(self.student_df)
    }

    /// Evaluate a previously inverted marginal under this factor realization.
    ///
    /// # Arguments
    /// * `marginal` - Validated period probability with a normal or matching Student-t quantile.
    #[inline]
    pub fn probability(&self, marginal: PreparedMarginal) -> CoreResult<f64> {
        self.validate_marginal(marginal)?;
        if self.independent {
            return Ok(marginal.pd);
        }
        self.conditional_probability(marginal.threshold)
    }

    pub(super) fn conditional_probability(&self, threshold: f64) -> CoreResult<f64> {
        if threshold.is_nan() {
            return Err(CoreError::Validation(
                "default threshold cannot be NaN".into(),
            ));
        }
        let barrier = threshold * self.scale;
        if self.residual == 0.0 {
            return Ok(f64::from(self.offset <= barrier));
        }
        norm_cdf((barrier - self.offset) / self.residual)
    }

    /// Determine whether one name defaults at the inclusive marginal threshold.
    ///
    /// # Arguments
    /// * `marginal` - Previously prepared period probability under the matching marginal law.
    /// * `residual` - One finite independent standard normal exactly when [Self::needs_residual] is true.
    pub fn default_event(
        &self,
        marginal: PreparedMarginal,
        residual: Option<f64>,
    ) -> CoreResult<bool> {
        self.validate_marginal(marginal)?;
        if residual.is_some() != self.needs_residual() {
            return Err(CoreError::Validation(
                "residual draw must match the conditional law".into(),
            ));
        }
        self.event(marginal.threshold, residual.unwrap_or(0.))
    }

    pub(crate) fn event(&self, threshold: f64, residual: f64) -> CoreResult<bool> {
        if !residual.is_finite() || threshold.is_nan() {
            return Err(CoreError::Validation("invalid copula event inputs".into()));
        }
        self.event_with_barrier(self.event_barrier(threshold)?, residual)
    }

    /// Precompute the scaled default barrier `threshold * scale` once for repeated events.
    pub(crate) fn event_barrier(&self, threshold: f64) -> CoreResult<f64> {
        if threshold.is_nan() {
            return Err(CoreError::Validation("invalid copula event inputs".into()));
        }
        Ok(threshold * self.scale)
    }

    #[inline]
    pub(crate) fn event_with_barrier(&self, barrier: f64, residual: f64) -> CoreResult<bool> {
        if !residual.is_finite() {
            return Err(CoreError::Validation("invalid copula event inputs".into()));
        }
        if barrier.is_infinite() {
            return Ok(barrier.is_sign_positive());
        }
        let value = self.residual.mul_add(residual, self.offset);
        if !value.eq(&barrier) {
            return Ok(value < barrier);
        }
        // The rounded numerator can tie even with a strictly positive excess.
        Ok(finstack_quant_core::math::summation::scaled_dot(
            &[self.residual, 1., -1.],
            &[residual, self.offset, barrier],
        )? <= 0.0)
    }
}

/// Copula model specification for configuration and serialization.
///
/// Allows copula selection without constructing the full model,
/// enabling deferred construction with market data.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
// Deserialization runs `CopulaSpec::validate` via `RawCopulaSpec`.
#[serde(tag = "type", rename_all = "snake_case", try_from = "RawCopulaSpec")]
pub enum CopulaSpec {
    /// One-factor Gaussian copula.
    ///
    /// Simple and fast, but lacks tail dependence.
    Gaussian,

    /// Student-t copula with specified degrees of freedom.
    ///
    /// Captures tail dependence - joint extreme defaults are more likely
    /// than Gaussian predicts. Lower df = more tail dependence.
    ///
    /// Typical calibration: df ∈ [4, 10] for CDX tranches.
    ///
    /// # Invariant
    ///
    /// `degrees_of_freedom` **must** be in `(2, 1e8]`. Programmatic
    /// construction and [`CopulaSpec::build`] both reject invalid values.
    StudentT {
        /// Degrees of freedom (must lie in `(2, 1e8]`)
        degrees_of_freedom: f64,
    },

    /// Random Factor Loading copula (stochastic correlation).
    ///
    /// One shared clipped-normal loading draw independent of the market factor.
    RandomFactorLoading {
        /// Standard deviation of the loading before clipping.
        #[schemars(range(min = 0.0, max = 0.5))]
        loading_volatility: f64,
    },

    /// Two-factor Gaussian copula with one global and one shared sector factor.
    TwoFactorGaussian {
        /// Fraction of shared variance assigned to the sector, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        sector_share: f64,
    },
}

// Unvalidated wire representation of `CopulaSpec` so `#[serde(try_from = ...)]`
// funnels deserialization through `CopulaSpec::validate`. Doc comments mirror
// `CopulaSpec` verbatim so derived JSON schemas stay byte-identical.
/// Copula model specification for configuration and serialization.
///
/// Allows copula selection without constructing the full model,
/// enabling deferred construction with market data.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(rename = "CopulaSpec")]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RawCopulaSpec {
    /// One-factor Gaussian copula.
    ///
    /// Simple and fast, but lacks tail dependence.
    Gaussian,
    /// Student-t copula with specified degrees of freedom.
    ///
    /// Captures tail dependence - joint extreme defaults are more likely
    /// than Gaussian predicts. Lower df = more tail dependence.
    ///
    /// Typical calibration: df ∈ [4, 10] for CDX tranches.
    ///
    /// # Invariant
    ///
    /// `degrees_of_freedom` **must** be in `(2, 1e8]`. Programmatic
    /// construction and [`CopulaSpec::build`] both reject invalid values.
    StudentT {
        /// Degrees of freedom (must lie in `(2, 1e8]`)
        #[schemars(extend("exclusiveMinimum"=2.0, "maximum"=100000000.0))]
        degrees_of_freedom: f64,
    },
    /// Random Factor Loading copula (stochastic correlation).
    ///
    /// One shared clipped-normal loading draw independent of the market factor.
    RandomFactorLoading {
        /// Standard deviation of the loading before clipping.
        #[schemars(range(min = 0.0, max = 0.5))]
        loading_volatility: f64,
    },
    /// Two-factor Gaussian copula with one global and one shared sector factor.
    TwoFactorGaussian {
        /// Fraction of shared variance assigned to the sector, in [0, 1].
        #[schemars(range(min = 0.0, max = 1.0))]
        sector_share: f64,
    },
}

impl TryFrom<RawCopulaSpec> for CopulaSpec {
    type Error = Error;

    fn try_from(raw: RawCopulaSpec) -> Result<Self> {
        let spec = match raw {
            RawCopulaSpec::Gaussian => Self::Gaussian,
            RawCopulaSpec::StudentT { degrees_of_freedom } => Self::StudentT { degrees_of_freedom },
            RawCopulaSpec::RandomFactorLoading { loading_volatility } => {
                Self::RandomFactorLoading { loading_volatility }
            }
            RawCopulaSpec::TwoFactorGaussian { sector_share } => {
                Self::TwoFactorGaussian { sector_share }
            }
        };
        spec.validate()?;
        Ok(spec)
    }
}

impl CopulaSpec {
    /// Canonical content digest of the validated law and all model parameters.
    /// This identifies the model in tranche source bindings without implying calibration.
    pub fn fingerprint(&self) -> finstack_quant_core::Result<String> {
        self.validate()
            .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))?;
        finstack_quant_core::canonical::content_hash(self)
    }

    /// Create a Gaussian copula specification.
    ///
    /// # Returns
    ///
    /// A [`CopulaSpec::Gaussian`] configuration.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::CopulaSpec;
    ///
    /// let spec = CopulaSpec::gaussian();
    /// assert!(spec.is_gaussian());
    /// ```
    pub fn gaussian() -> Self {
        CopulaSpec::Gaussian
    }

    /// Create a Student-t copula specification.
    ///
    /// # Arguments
    /// * `degrees_of_freedom` - Student-t degrees of freedom; must be finite
    ///   and in `(2, 1e8]`. Typical CDX tranche
    ///   calibrations land in 4-10.
    ///
    /// # Returns
    ///
    /// A [`CopulaSpec::StudentT`] configuration.
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error`] if `degrees_of_freedom` is not
    /// finite or outside `(2, 1e8]`.
    pub fn student_t(degrees_of_freedom: f64) -> Result<Self> {
        validate_student_t_degrees_of_freedom(degrees_of_freedom)?;
        Ok(CopulaSpec::StudentT { degrees_of_freedom })
    }

    /// Configure the clipped normal random factor loading law.
    ///
    /// # Arguments
    /// * `loading_vol` - Standard deviation of the pre-clipping loading in [0, 0.5].
    pub fn random_factor_loading(loading_vol: f64) -> Result<Self> {
        validate_rfl_loading_volatility(loading_vol)?;
        Ok(Self::RandomFactorLoading {
            loading_volatility: loading_vol,
        })
    }

    /// Configure a shared global and sector Gaussian pair.
    ///
    /// # Arguments
    /// * `sector_share` - Fraction of common variance assigned to the sector in [0, 1].
    pub fn two_factor_gaussian(sector_share: f64) -> Result<Self> {
        validate_f64_unit_interval(sector_share, "sector_share")?;
        Ok(Self::TwoFactorGaussian { sector_share })
    }

    /// Validate one correlation and calibrate the common loading for all factor realizations.
    ///
    /// # Arguments
    /// * `rho` - Finite pairwise latent asset correlation in [0, 1].
    pub fn prepare(&self, rho: f64) -> CoreResult<PreparedCopula> {
        self.validate()?;
        validate_f64_unit_interval(rho, "correlation")?;
        let loading_location = match *self {
            Self::RandomFactorLoading { loading_volatility }
                if loading_volatility > 0.0 && rho > 0.0 && rho < 1.0 =>
            {
                Some(random_factor_loading::loading_location(
                    loading_volatility,
                    rho,
                )?)
            }
            _ => None,
        };
        Ok(PreparedCopula {
            spec: self.clone(),
            rho,
            loading_location,
        })
    }

    /// Validate this specification's parameters without constructing a copula.
    ///
    /// # Errors
    ///
    /// Returns [`crate::correlation::Error`] when a Student-t spec has
    /// degrees of freedom outside `(2, 1e8]`, or when a Random Factor
    /// Loading spec has non-finite or out-of-range (`[0.0, 0.5]`) loading
    /// volatility. The sector share must lie in `[0, 1]`.
    pub fn validate(&self) -> Result<()> {
        match self {
            CopulaSpec::Gaussian => Ok(()),
            CopulaSpec::TwoFactorGaussian { sector_share } => {
                validate_f64_unit_interval(*sector_share, "sector_share")?;
                Ok(())
            }
            CopulaSpec::StudentT { degrees_of_freedom } => {
                validate_student_t_degrees_of_freedom(*degrees_of_freedom)
            }
            CopulaSpec::RandomFactorLoading { loading_volatility } => {
                validate_rfl_loading_volatility(*loading_volatility)
            }
        }
    }

    /// Build a copula from this specification.
    ///
    /// # Returns
    ///
    /// The validated [`Copula`] for this family.
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error`] for invalid Student-t degrees
    /// of freedom, RFL loading volatility or sector share.
    pub fn build(&self) -> Result<Copula> {
        self.validate()?;
        Ok(Copula { spec: self.clone() })
    }

    fn student_df(&self) -> Option<u64> {
        match self {
            Self::StudentT { degrees_of_freedom } => Some(degrees_of_freedom.to_bits()),
            _ => None,
        }
    }

    /// Invert a marginal once for repeated conditional evaluations under this law.
    ///
    /// # Arguments
    /// * `pd` - Finite unconditional period default probability in [0, 1].
    pub fn prepare_marginal(&self, pd: f64) -> CoreResult<PreparedMarginal> {
        Ok(PreparedMarginal {
            pd,
            threshold: self.default_threshold(pd)?,
            student_df: self.student_df(),
        })
    }

    /// Compute the default barrier (`Φ⁻¹(pd)` or `t_ν⁻¹(pd)`) for marginal default probability `pd`.
    ///
    /// Gaussian, RFL, and two-factor Gaussian copulas invert the standard normal CDF;
    /// the Student-t copula validates degrees of freedom in `(2, 1e8]` and inverts `t_ν`.
    ///
    /// # Arguments
    /// * `pd` - Marginal default probability in `[0, 1]`.
    ///
    /// # Returns
    ///
    /// Default threshold `c` such that `P(Aᵢ ≤ c) = pd`.
    ///
    /// # Errors
    /// Returns [`finstack_quant_core::Error::Validation`] if `pd` is non-finite or outside
    /// `[0, 1]` or if any family parameter is invalid.
    pub fn default_threshold(&self, pd: f64) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        validate_f64_unit_interval(pd, "default_probability")?;
        if pd == 0.0 {
            return Ok(f64::NEG_INFINITY);
        }
        if pd >= 1.0 {
            return Ok(f64::INFINITY);
        }
        match self {
            CopulaSpec::StudentT { degrees_of_freedom } => {
                finstack_quant_core::math::special_functions::student_t_inv_cdf(
                    pd,
                    *degrees_of_freedom,
                )
            }
            CopulaSpec::Gaussian
            | CopulaSpec::RandomFactorLoading { .. }
            | CopulaSpec::TwoFactorGaussian { .. } => {
                finstack_quant_core::math::special_functions::standard_normal_inv_cdf(pd)
            }
        }
    }

    /// Check if this is a Gaussian copula specification.
    ///
    /// # Returns
    ///
    /// `true` if this value is [`CopulaSpec::Gaussian`].
    pub fn is_gaussian(&self) -> bool {
        matches!(self, CopulaSpec::Gaussian)
    }

    /// Check if this is a Student-t copula specification.
    ///
    /// # Returns
    ///
    /// `true` if this value is [`CopulaSpec::StudentT`].
    pub fn is_student_t(&self) -> bool {
        matches!(self, CopulaSpec::StudentT { .. })
    }

    /// Check if this is a Random Factor Loading copula specification.
    ///
    /// # Returns
    ///
    /// `true` if this value is [`CopulaSpec::RandomFactorLoading`].
    pub fn is_rfl(&self) -> bool {
        matches!(self, CopulaSpec::RandomFactorLoading { .. })
    }

    /// Check if this is a two-factor Gaussian copula specification.
    ///
    /// # Returns
    ///
    /// `true` if this value is [`CopulaSpec::TwoFactorGaussian`].
    pub fn is_two_factor_gaussian(&self) -> bool {
        matches!(self, CopulaSpec::TwoFactorGaussian { .. })
    }
}

pub(super) fn validate_student_t_degrees_of_freedom(df: f64) -> Result<()> {
    if df > 2.0 && df <= finstack_quant_core::math::distributions::MAX_CHI_SQUARED_DF {
        Ok(())
    } else {
        Err(Error::InvalidStudentTDegreesOfFreedom { value: df })
    }
}

pub(super) fn validate_rfl_loading_volatility(loading_vol: f64) -> Result<()> {
    if loading_vol.is_finite() && (0.0..=0.5).contains(&loading_vol) {
        Ok(())
    } else {
        Err(Error::InvalidLoadingVolatility { value: loading_vol })
    }
}
