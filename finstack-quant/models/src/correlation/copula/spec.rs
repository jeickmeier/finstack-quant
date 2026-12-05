//! Copula trait, specification enum, and Gauss-Hermite quadrature helpers.

use super::{GaussianCopula, MultiFactorCopula, RandomFactorLoadingCopula, StudentTCopula};
use crate::correlation::{Error, Result};
use finstack_quant_core::math::integration::GaussHermiteQuadrature;

/// Fallible two-valued integrand over a copula factor realization.
pub type FactorPairIntegrand<'a> = dyn Fn(&[f64]) -> finstack_quant_core::Result<(f64, f64)> + 'a;

pub(super) fn validate_mixing_uniform(u01: f64) -> finstack_quant_core::Result<()> {
    if !u01.is_finite() || u01 <= 0.0 || u01 >= 1.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "copula mixing requires a finite uniform draw strictly inside (0, 1), got {u01}"
        )));
    }
    Ok(())
}

/// Copula model for portfolio default correlation.
///
/// Implementations provide the conditional default probability P(τᵢ ≤ t | M)
/// given the systematic factor(s) M, enabling integration over the factor space.
///
/// # Model Framework
///
/// All copula models follow the latent variable approach:
/// ```text
/// Aᵢ = f(M, εᵢ)  where M = systematic factors, εᵢ = idiosyncratic
/// Default: τᵢ ≤ t ⟺ Aᵢ ≤ threshold(PD(t))
/// ```
///
/// The copula determines the joint distribution of (M, εᵢ).
pub trait Copula: Send + Sync {
    /// Conditional default probability given factor realization(s).
    ///
    /// P(default | Z) = P(Aᵢ ≤ threshold | Z)
    ///
    /// # Arguments
    /// * `default_threshold` - Φ⁻¹(PD) or t⁻¹(PD) depending on copula
    /// * `factor_realization` - Systematic factor value(s)
    /// * `correlation` - Asset correlation parameter(s)
    ///
    /// # Returns
    ///
    /// A conditional default probability in `[0, 1]`.
    fn conditional_default_prob(
        &self,
        default_threshold: f64,
        factor_realization: &[f64],
        correlation: f64,
    ) -> f64;

    /// LHP conditional default probability given the *Gaussian* systematic
    /// draw `z` and the shared mixing draw `w`.
    ///
    /// This is the large-homogeneous-pool (`N → ∞`) limit of the per-name
    /// latent construction [`Self::latent_variable`] — the sampling
    /// counterpart computed in the **same** `(Z, W)` sigma-algebra as
    /// [`Self::latent_variable`], so a per-name pool and the LHP fast-path
    /// converge as `N → ∞`.
    ///
    /// It differs from [`Self::conditional_default_prob`]: that method takes
    /// the copula's *own systematic factor* (for the Student-t copula the
    /// `t(ν)`-distributed `M = Z/√W`, with `W` already integrated out). Here
    /// the caller passes the raw Gaussian `Z` and the explicitly-drawn `W`,
    /// matching how [`Self::latent_variable`] is fed by the per-name engine.
    ///
    /// # Arguments
    ///
    /// * `default_threshold` — the per-name default barrier `c` (`Φ⁻¹(PD)`
    ///   for Gaussian-marginal copulas, `t_ν⁻¹(PD)` for the Student-t copula).
    /// * `systematic` — the Gaussian systematic draw `Z ~ N(0,1)` for the
    ///   period, shared by every name.
    /// * `mixing` — the shared mixing variable `W` drawn via
    ///   [`Self::sample_mixing`] (`1.0` for copulas without a mixing
    ///   variable). Student-t requires a finite, strictly positive value;
    ///   invalid Student-t mixing inputs produce `NaN`.
    /// * `correlation` — the asset correlation `ρ`.
    ///
    /// # Implementation requirement
    ///
    /// This method is deliberately **required** (no trait default). A default
    /// forwarding `&[systematic]` to [`Self::conditional_default_prob`] is
    /// only correct for single-slot Gaussian-systematic copulas; for any
    /// multi-slot copula (`num_factors() > 1`, e.g. RFL or multi-factor) it
    /// silently passes a wrong-length factor vector — debug panic / biased
    /// release pricing. Each copula must state its own `(Z, W)` conditional:
    ///
    /// - Gaussian: `Φ((c − √ρ·Z)/√(1−ρ))`, mixing ignored.
    /// - Student-t: `Φ((c·√W − √ρ·Z)/√(1−ρ))`.
    /// - RFL: `Φ((c − β(η)·Z)/√(1−β(η)²))` with `mixing = η`.
    /// - Multi-factor: sector factor integrated out,
    ///   `Φ((c − β_G·Z)/√(1−β_G²))`.
    fn conditional_default_prob_given_systematic_and_mixing(
        &self,
        default_threshold: f64,
        systematic: f64,
        mixing: f64,
        correlation: f64,
    ) -> f64;

    /// Integrate a fallible function over the copula factor distribution.
    ///
    /// Uses the quadrature appropriate to the copula's factor distribution and
    /// stops at the first integrand error.
    ///
    /// # Arguments
    ///
    /// * `f` - Fallible integrand receiving the copula's factor vector, in the
    ///   coordinates documented on the concrete copula.
    ///
    /// # Returns
    ///
    /// The factor-space expectation of `f` when every evaluation succeeds.
    ///
    /// # Errors
    ///
    /// Returns the first error produced by `f` unchanged, or the quadrature's
    /// computation error when a sample is not finite or the weighted sum is
    /// not representable.
    fn integrate_fn(
        &self,
        f: &dyn Fn(&[f64]) -> finstack_quant_core::Result<f64>,
    ) -> finstack_quant_core::Result<f64>;

    /// Integrate a two-valued fallible integrand over the copula factors.
    ///
    /// The default implementation performs two independent
    /// [`Self::integrate_fn`] passes. Copulas whose quadrature is a
    /// product rule should override this to accumulate both components in
    /// one node sweep.
    ///
    /// # Arguments
    ///
    /// * `f` - Fallible integrand receiving the copula's factor vector and
    ///   returning a `(first, second)` pair in the same units as a scalar
    ///   [`Self::integrate_fn`] integrand.
    ///
    /// # Returns
    ///
    /// The factor-space expectation of each component when every evaluation
    /// succeeds.
    ///
    /// # Errors
    ///
    /// Returns the first error produced by `f`.
    fn try_integrate_pair(
        &self,
        f: &FactorPairIntegrand<'_>,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let first = self.integrate_fn(&|factors| f(factors).map(|pair| pair.0))?;
        let second = self.integrate_fn(&|factors| f(factors).map(|pair| pair.1))?;
        Ok((first, second))
    }

    /// Per-name latent variable `Aᵢ` for a finite-pool Monte Carlo draw.
    ///
    /// This realizes the copula's *own* latent-variable construction (the
    /// one documented in each model's module header) so a finite pool can be
    /// simulated name-by-name rather than collapsed to the large-homogeneous
    /// pool (LHP) limit. It is the sampling counterpart of
    /// [`Self::conditional_default_prob`], which only returns the analytic
    /// `P(default | Z)` and therefore cannot capture name-level lumpiness.
    ///
    /// # Arguments
    ///
    /// * `systematic` — a standard-normal draw `Z ~ N(0,1)` shared by every
    ///   name in the pool for this period.
    /// * `idiosyncratic` — a standard-normal draw `εᵢ ~ N(0,1)` unique to
    ///   name `i`.
    /// * `mixing` — the shared positive mixing variable `W` for copulas with
    ///   a variance-mixture representation (Student-t: `W ~ Gamma(ν/2, ν/2)`).
    ///   Pass `1.0` for copulas without a mixing variable (Gaussian); the
    ///   default implementation ignores it. Invalid Student-t mixing inputs
    ///   (non-finite or not strictly positive) produce `NaN`.
    /// * `correlation` — the asset correlation `ρ`.
    ///
    /// # Default implementation
    ///
    /// The Gaussian one-factor construction
    /// `Aᵢ = √ρ · Z + √(1−ρ) · εᵢ`.
    /// Copulas with a different latent structure (Student-t) override this.
    /// A name defaults when `Aᵢ ≤ threshold` where `threshold` is the copula's
    /// default threshold (`Φ⁻¹(PD)` for Gaussian, `t_ν⁻¹(PD)` for Student-t).
    fn latent_variable(
        &self,
        systematic: f64,
        idiosyncratic: f64,
        mixing: f64,
        correlation: f64,
    ) -> f64 {
        let _ = mixing;
        let rho = correlation.clamp(0.0, 1.0);
        rho.sqrt() * systematic + (1.0 - rho).sqrt() * idiosyncratic
    }

    /// Draw the shared mixing variable `W` for variance-mixture copulas.
    ///
    /// The default implementation returns
    /// `1.0` (no mixing — Gaussian). The Student-t copula overrides this to
    /// sample `W ~ Gamma(ν/2, ν/2)` so that `M = Z/√W` is `t(ν)`-distributed
    /// and the shared `W` induces tail dependence across every name. The RFL
    /// copula overrides it to sample the loading shock `η = Φ⁻¹(u01)`, drawn
    /// once per period and shared so the realized loading `β(η)` is common
    /// across the pool.
    ///
    /// # Arguments
    ///
    /// * `u01` - Finite uniform draw strictly inside `(0, 1)`. Endpoints are
    ///   rejected because inverse transforms can produce zero or infinite
    ///   mixing values there. The draw is consumed once per shared period.
    ///
    /// # Returns
    ///
    /// A finite shared factor: positive variance multiplier for Student-t,
    /// normal loading shock for RFL, or `1.0` for Gaussian copulas.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] for an invalid
    /// uniform draw or a failed numerical distribution transform.
    fn sample_mixing(&self, u01: f64) -> finstack_quant_core::Result<f64> {
        validate_mixing_uniform(u01)?;
        Ok(1.0)
    }

    /// Number of systematic factors in the model.
    ///
    /// # Returns
    ///
    /// The length of the factor vector expected by
    /// [`Self::conditional_default_prob`].
    fn num_factors(&self) -> usize;

    /// Checked conditional default probability for public/host boundaries.
    ///
    /// Concrete copulas retain their infallible hot-path implementation, while
    /// this wrapper rejects factor-shape mistakes and non-finite inputs before
    /// they can silently decondition a portfolio calculation.
    fn conditional_default_prob_checked(
        &self,
        default_threshold: f64,
        factor_realization: &[f64],
        correlation: f64,
    ) -> finstack_quant_core::Result<f64> {
        let expected = self.num_factors();
        if factor_realization.len() != expected {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} expects exactly {} systematic factors, got {}",
                self.model_name(),
                expected,
                factor_realization.len()
            )));
        }
        if !default_threshold.is_finite()
            || !correlation.is_finite()
            || factor_realization.iter().any(|value| !value.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} conditional default probability requires finite threshold, correlation, and factors",
                self.model_name()
            )));
        }
        if !(0.0..=1.0).contains(&correlation) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} correlation must lie within [0, 1], got {}",
                self.model_name(),
                correlation
            )));
        }
        let value =
            self.conditional_default_prob(default_threshold, factor_realization, correlation);
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} produced invalid conditional default probability {}",
                self.model_name(),
                value
            )));
        }
        Ok(value)
    }

    /// Model description for diagnostics.
    ///
    /// # Returns
    ///
    /// A static human-readable model name.
    fn model_name(&self) -> &'static str;

    /// Return a model-specific stress-correlation diagnostic.
    ///
    /// # Arguments
    ///
    /// * `correlation` - Base asset correlation as a decimal in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the concrete
    /// copula does not define this diagnostic.
    fn stress_correlation_proxy(&self, correlation: f64) -> finstack_quant_core::Result<f64> {
        let _ = correlation;
        Err(finstack_quant_core::Error::Validation(format!(
            "stress_correlation_proxy is only defined for the Random Factor Loading copula, got '{}'",
            self.model_name()
        )))
    }

    /// Lower-tail dependence coefficient at the given correlation.
    ///
    /// Strict definition:
    /// `λ_L = lim_{u→0} P(U₂ ≤ u | U₁ ≤ u)`.
    ///
    /// - Gaussian copula: λ_L = 0 (no tail dependence)
    /// - Student-t copula: λ_L > 0 (positive tail dependence)
    /// - Random Factor Loading copula: the probability of the perfect-loading
    ///   atom, `P(β = 1)`, in its calibrated clipped-normal loading distribution.
    ///
    /// Implementations that cannot supply a closed-form `λ_L` MUST return
    /// `f64::NAN` rather than a heuristic proxy. Callers should check
    /// `is_nan()` before using the result.
    ///
    /// # Returns
    ///
    /// The strict `λ_L`, or `f64::NAN` if the model has no closed form.
    ///
    /// # Arguments
    ///
    /// * `correlation` - Pairwise latent asset correlation in `[0, 1]`.
    fn tail_dependence(&self, correlation: f64) -> f64;
}

/// Copula model specification for configuration and serialization.
///
/// Allows copula selection without constructing the full model,
/// enabling deferred construction with market data.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
// Deserialization runs `CopulaSpec::validate` via `RawCopulaSpec`.
#[serde(tag = "type", rename_all = "snake_case", try_from = "RawCopulaSpec")]
pub enum CopulaSpec {
    /// One-factor Gaussian copula (market standard default).
    ///
    /// Simple and fast, but lacks tail dependence.
    #[default]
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
    /// Models correlation itself as random, capturing the empirical
    /// observation that correlation increases during market stress.
    RandomFactorLoading {
        /// Volatility of the factor loading (correlation vol proxy)
        loading_volatility: f64,
    },

    /// Two-factor Gaussian copula with one global and one shared sector factor.
    MultiFactor,
}

// Unvalidated wire representation of `CopulaSpec` so `#[serde(try_from = ...)]`
// funnels deserialization through `CopulaSpec::validate`. Doc comments mirror
// `CopulaSpec` verbatim so derived JSON schemas stay byte-identical.
/// Copula model specification for configuration and serialization.
///
/// Allows copula selection without constructing the full model,
/// enabling deferred construction with market data.
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "json-schema", schemars(rename = "CopulaSpec"))]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RawCopulaSpec {
    /// One-factor Gaussian copula (market standard default).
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
        #[cfg_attr(feature = "json-schema", schemars(extend("exclusiveMinimum"=2.0, "maximum"=100000000.0)))]
        degrees_of_freedom: f64,
    },
    /// Random Factor Loading copula (stochastic correlation).
    ///
    /// Models correlation itself as random, capturing the empirical
    /// observation that correlation increases during market stress.
    RandomFactorLoading {
        /// Volatility of the factor loading (correlation vol proxy)
        loading_volatility: f64,
    },
    /// Two-factor Gaussian copula with one global and one shared sector factor.
    MultiFactor,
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
            RawCopulaSpec::MultiFactor => Self::MultiFactor,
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

    /// Create a Random Factor Loading specification.
    ///
    /// # Arguments
    /// * `loading_vol` - Volatility of factor loading (0.05-0.20 typical)
    ///
    /// # Returns
    ///
    /// A [`CopulaSpec::RandomFactorLoading`] configuration with bounded
    /// loading volatility.
    pub fn random_factor_loading(loading_vol: f64) -> Self {
        CopulaSpec::RandomFactorLoading {
            loading_volatility: loading_vol.clamp(0.0, 0.5),
        }
    }

    /// Create a global-plus-sector Gaussian copula specification.
    ///
    /// # Returns
    ///
    /// A [`CopulaSpec::MultiFactor`] configuration with exactly two factors.
    pub fn multi_factor() -> Self {
        CopulaSpec::MultiFactor
    }

    /// Validate this specification's parameters without constructing a copula.
    ///
    /// # Errors
    ///
    /// Returns [`crate::correlation::Error`] when a Student-t spec has
    /// degrees of freedom outside `(2, 1e8]`, or when a Random Factor
    /// Loading spec has non-finite or out-of-range (`[0.0, 0.5]`) loading
    /// volatility.
    pub fn validate(&self) -> Result<()> {
        match self {
            CopulaSpec::Gaussian | CopulaSpec::MultiFactor => Ok(()),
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
    /// A boxed [`Copula`] implementation matching the spec variant.
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error`] for invalid Student-t degrees
    /// of freedom or non-finite/out-of-range RFL loading volatility.
    pub fn build(&self) -> Result<Box<dyn Copula>> {
        Ok(match self {
            CopulaSpec::Gaussian => Box::new(GaussianCopula::new()),
            CopulaSpec::StudentT { degrees_of_freedom } => {
                Box::new(StudentTCopula::new(*degrees_of_freedom)?)
            }
            CopulaSpec::RandomFactorLoading { loading_volatility } => {
                Box::new(RandomFactorLoadingCopula::new(*loading_volatility)?)
            }
            CopulaSpec::MultiFactor => Box::new(MultiFactorCopula::new()),
        })
    }

    /// Compute the default barrier (`Φ⁻¹(pd)` or `t_ν⁻¹(pd)`) for marginal default probability `pd`.
    ///
    /// Gaussian, RFL, and Multi-factor copulas invert the standard normal CDF;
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
    /// `[0, 1]`, or if a Student-t specification has invalid degrees of freedom.
    pub fn default_threshold(&self, pd: f64) -> finstack_quant_core::Result<f64> {
        finstack_quant_core::validation::validate_f64_unit_interval(pd, "default_probability")?;
        match self {
            CopulaSpec::StudentT { degrees_of_freedom } => {
                validate_student_t_degrees_of_freedom(*degrees_of_freedom)?;
                finstack_quant_core::math::special_functions::student_t_inv_cdf(
                    pd,
                    *degrees_of_freedom,
                )
            }
            CopulaSpec::Gaussian
            | CopulaSpec::RandomFactorLoading { .. }
            | CopulaSpec::MultiFactor => {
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

    /// Check if this is a Multi-factor copula specification.
    ///
    /// # Returns
    ///
    /// `true` if this value is [`CopulaSpec::MultiFactor`].
    pub fn is_multi_factor(&self) -> bool {
        matches!(self, CopulaSpec::MultiFactor)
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

/// Default quadrature order for copula integration.
///
/// Industry standard (QuantLib, Bloomberg) uses 20-50 points for tranche pricing.
pub(crate) const DEFAULT_QUADRATURE_ORDER: u8 = 20;

/// Shared default-order Gauss-Hermite rule.
/// Wrapped in `Arc` so copula clones are cheap (refcount bump instead of a rebuild).
pub(super) static DEFAULT_QUADRATURE: std::sync::OnceLock<std::sync::Arc<GaussHermiteQuadrature>> =
    std::sync::OnceLock::new();

pub(super) fn default_quadrature() -> std::sync::Arc<GaussHermiteQuadrature> {
    std::sync::Arc::clone(
        DEFAULT_QUADRATURE
            .get_or_init(|| std::sync::Arc::new(select_quadrature(DEFAULT_QUADRATURE_ORDER))),
    )
}

/// Build the Gauss-Hermite rule for a copula's fixed quadrature order.
#[allow(clippy::unreachable)] // Every copula passes a supported compile-time order.
pub(super) fn select_quadrature(order: u8) -> GaussHermiteQuadrature {
    GaussHermiteQuadrature::new(order as usize).unwrap_or_else(|_| {
        unreachable!("copula quadrature orders are supported Gauss-Hermite orders")
    })
}
