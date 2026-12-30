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
    /// Returns the errors of [`Self::conditional_default_prob`] for the first failing point.
    pub fn conditional_default_curve(
        &self,
        marginal_pd: f64,
        factor_values: &[f64],
        other_factors: &[f64],
        correlation: f64,
    ) -> CoreResult<Vec<f64>> {
        let marginal = self.spec.prepare_marginal(marginal_pd)?;
        let mut coordinates = Vec::with_capacity(1 + other_factors.len());
        factor_values
            .iter()
            .map(|&z| {
                coordinates.clear();
                coordinates.push(z);
                coordinates.extend_from_slice(other_factors);
                self.conditional_default_prob_prepared(marginal, &coordinates, correlation)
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

impl PreparedCopula {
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
                law.offset = common * (1.0 - sector_share).sqrt() * z
                    + common * sector_share.sqrt() * factors[1];
            }
            CopulaSpec::RandomFactorLoading { loading_volatility } => {
                if let Some(location) = self.loading_location {
                    let beta = loading_volatility.mul_add(factors[1], location);
                    let complement = (-loading_volatility).mul_add(factors[1], 1.0 - location);
                    if beta <= 0.0 {
                        law.offset = 0.0;
                        law.residual = 1.0;
                        law.independent = true;
                    } else if complement <= 0.0 {
                        law.offset = z;
                        law.residual = 0.0;
                    } else {
                        law.offset = beta * z;
                        law.residual = (complement * (1.0 + beta)).sqrt();
                    }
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
        if marginal.student_df != self.student_df {
            return Err(CoreError::Validation(
                "prepared marginal belongs to another copula law".into(),
            ));
        }
        Ok(())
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

    pub(crate) fn event(&self, threshold: f64, residual: f64) -> CoreResult<bool> {
        if !residual.is_finite() || threshold.is_nan() {
            return Err(CoreError::Validation("invalid copula event inputs".into()));
        }
        Ok(self.residual.mul_add(residual, self.offset) <= threshold * self.scale)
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
        Ok(self.residual.mul_add(residual, self.offset) <= barrier)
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
