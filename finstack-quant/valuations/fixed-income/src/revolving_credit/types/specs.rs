//! Draw/repayment schedules and stochastic process specifications for revolving credit.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::validation;

/// Draw and repayment specification.
///
/// Determines whether the facility uses a known (deterministic) schedule
/// or stochastic utilization for Monte Carlo pricing.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DrawRepaySpec {
    /// Deterministic schedule of draws and repayments.
    Deterministic(Vec<DrawRepayEvent>),

    /// Stochastic utilization for Monte Carlo simulation.
    Stochastic(Box<StochasticUtilizationSpec>),
}

/// A single draw or repayment event.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrawRepayEvent {
    /// Date of the draw or repayment.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,

    /// Amount being drawn or repaid (absolute value).
    pub amount: Money,

    /// True if this is a draw, false if it's a repayment.
    pub is_draw: bool,
}

/// Specification for stochastic utilization modeling.
///
/// Defines the stochastic process for Monte Carlo pricing with uncertain
/// draw/repayment patterns. Credit risk is incorporated via hazard-rate
/// survival weighting (no explicit default events). The estimator count,
/// antithetic flag and seed label are pricing settings, read from
/// `instrument_pricing_overrides.model_config` (`mc_paths`, `mc_antithetic`,
/// `mc_seed_scenario`); see [`RevolvingCreditMcRun::resolve`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StochasticUtilizationSpec {
    /// Utilization process specification.
    pub utilization_process: UtilizationProcess,

    /// Advanced Monte Carlo configuration (optional).
    ///
    /// When present, enables multi-factor modeling with credit spread
    /// and interest rate dynamics, correlation, and default modeling.
    pub mc_config: Option<McConfig>,
}

/// Resolved Monte Carlo sampling settings for a stochastic revolver.
///
/// Simulation is always deterministic: the seed is derived from the facility
/// id and the seed label, so bump-and-reprice sensitivities (DV01/CS01/Theta)
/// reuse the same random variates for base and bumped valuations (common
/// random numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevolvingCreditMcRun {
    /// Number of independent estimators; antithetic sampling simulates two
    /// paths per estimator.
    pub num_paths: usize,
    /// Root RNG seed; every estimator draws from its own stream of it.
    pub seed: u64,
    /// Whether each estimator pairs its path with the sign-flipped mirror.
    pub antithetic: bool,
}

impl RevolvingCreditMcRun {
    /// Minimum number of independent Monte Carlo estimators.
    pub const MIN_ESTIMATORS: usize = 2;
    /// Maximum number of independent Monte Carlo estimators (Record 11 §9).
    pub const MAX_ESTIMATORS: usize = 5_000_000;

    /// Resolve explicit sampling settings from a facility's model configuration.
    ///
    /// All three controls are required with no implicit defaults (Record 11 §9):
    /// `mc_paths` in `2..=5_000_000`, explicit `mc_antithetic`, and an explicit
    /// non-empty `mc_seed_scenario` (derived via FNV-1a from `facility_id` and
    /// the scenario label).
    ///
    /// # Arguments
    ///
    /// * `facility_id` - Facility identifier hashed into the seed.
    /// * `model_config` - The facility's
    ///   `instrument_pricing_overrides.model_config` (`mc_paths`,
    ///   `mc_antithetic`, `mc_seed_scenario`).
    ///
    /// # Errors
    ///
    /// Returns a validation error when `mc_paths`, `mc_antithetic`, or
    /// `mc_seed_scenario` is absent, blank, or outside `2..=5_000_000`.
    pub fn resolve(
        facility_id: &finstack_quant_core::types::InstrumentId,
        model_config: &finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig,
    ) -> finstack_quant_core::Result<Self> {
        let num_paths = model_config.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "stochastic revolving credit requires explicit \
                 instrument_pricing_overrides.model_config.mc_paths in 2..=5_000_000"
                    .to_string(),
            )
        })?;
        if !(Self::MIN_ESTIMATORS..=Self::MAX_ESTIMATORS).contains(&num_paths) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic revolving credit mc_paths must be in {}..={}, got {num_paths}",
                Self::MIN_ESTIMATORS,
                Self::MAX_ESTIMATORS
            )));
        }
        let antithetic = model_config.mc_antithetic.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "stochastic revolving credit requires explicit \
                 instrument_pricing_overrides.model_config.mc_antithetic"
                    .to_string(),
            )
        })?;
        let scenario = model_config
            .mc_seed_scenario
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "stochastic revolving credit requires explicit non-empty \
                     instrument_pricing_overrides.model_config.mc_seed_scenario"
                        .to_string(),
                )
            })?;
        Ok(Self {
            num_paths,
            seed: finstack_quant_models::monte_carlo::seed::derive_seed(facility_id, scenario),
            antithetic,
        })
    }
}

/// Advanced Monte Carlo configuration for revolving credit facilities.
///
/// Enables multi-factor modeling with credit risk, interest rate dynamics,
/// correlation between factors, and default modeling.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct McConfig {
    /// Correlation matrix (3x3) between [utilization, rate, credit].
    ///
    /// Must be symmetric, positive definite, with ones on diagonal.
    /// If None, factors are assumed independent.
    pub correlation_matrix: Option<[[f64; 3]; 3]>,

    /// Credit spread process specification. Recovery on default is the
    /// facility's `recovery_rate`; the hazard-to-spread mapping reads it there.
    pub credit_spread_process: CreditSpreadProcessSpec,

    /// Interest rate process specification (for floating rates).
    ///
    /// If absent, floating facilities use deterministic index forwards.
    pub interest_rate_process: Option<InterestRateProcessSpec>,

    /// Optional utilization–credit correlation used when `correlation_matrix` is None.
    ///
    /// If provided, builds a 3×3 matrix with:
    ///   [ [1, 0, rho], [0, 1, 0], [rho, 0, 1] ]
    /// representing correlation between utilization and credit, with the rate
    /// factor uncorrelated (kept fixed in 2‑factor mode).
    #[serde(default)]
    pub util_credit_corr: Option<f64>,
}

impl McConfig {
    /// Validate the configuration parameters.
    ///
    /// Checks that:
    /// - Correlation matrix (if provided) is positive semi-definite
    /// - Exactly one correlation source is supplied, or both are absent
    /// - Credit spread parameters are valid
    ///
    /// # Returns
    ///
    /// `Ok(())` if all parameters are valid, otherwise returns an error
    /// describing the validation failure.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        // Validate correlation matrix if provided
        if let Some(corr) = self.correlation_matrix {
            validation::require_or(
                self.util_credit_corr.is_none(),
                finstack_quant_core::Error::Validation(
                    "choose the correlation matrix or the utilization-credit shorthand".into(),
                ),
            )?;
            finstack_quant_core::math::linalg::factor_correlation_matrix(
                corr.as_flattened(),
                3,
                0.0,
            )?;
        }

        // Validate util_credit_corr if provided
        if let Some(rho) = self.util_credit_corr {
            validation::require_or(
                rho.is_finite() && rho.abs() <= 1.0,
                finstack_quant_core::Error::Validation(
                    "util_credit_corr must lie in [-1, 1]".to_string(),
                ),
            )?;
        }

        // Validate credit spread process parameters
        match &self.credit_spread_process {
            CreditSpreadProcessSpec::Cir {
                kappa,
                theta,
                sigma,
                initial,
            } => {
                validation::require_or(
                    kappa.is_finite()
                        && theta.is_finite()
                        && sigma.is_finite()
                        && initial.is_finite()
                        && *kappa > 0.0
                        && *theta >= 0.0
                        && *sigma >= 0.0
                        && *initial >= 0.0,
                    finstack_quant_core::Error::Validation(
                        "CIR credit spread process needs finite kappa > 0 and non-negative theta, sigma and initial"
                            .to_string(),
                    ),
                )?;
            }
            CreditSpreadProcessSpec::Constant(spread) => {
                validation::require_or(
                    spread.is_finite() && *spread >= 0.0,
                    finstack_quant_core::Error::Validation(
                        "constant credit spread must be finite and non-negative".to_string(),
                    ),
                )?;
            }
            CreditSpreadProcessSpec::MarketAnchored {
                kappa,
                implied_vol,
                tenor_years,
                ..
            } => {
                validation::require_or(
                    kappa.is_finite()
                        && implied_vol.is_finite()
                        && *kappa > 0.0
                        && *implied_vol >= 0.0,
                    finstack_quant_core::Error::Validation(
                        "market-anchored credit spread process needs finite kappa > 0 and non-negative implied_vol"
                            .to_string(),
                    ),
                )?;
                if let Some(tenor) = tenor_years {
                    validation::require_or(
                        tenor.is_finite() && *tenor > 0.0,
                        finstack_quant_core::Error::Validation(
                            "market-anchored tenor_years must be finite and positive".to_string(),
                        ),
                    )?;
                }
            }
        }

        // Validate interest rate process if provided
        if let Some(InterestRateProcessSpec::HullWhite1F {
            hw1f_mean_reversion: kappa,
            hw1f_sigma: sigma,
            ..
        }) = &self.interest_rate_process
        {
            validation::require_or(
                kappa.is_finite() && sigma.is_finite() && *kappa >= 0.0 && *sigma >= 0.0,
                finstack_quant_core::Error::Validation(
                    "Hull-White process needs finite nonnegative mean reversion and sigma"
                        .to_string(),
                ),
            )?;
        }

        Ok(())
    }
}

impl serde::Serialize for McConfig {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for McConfig {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Self::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

/// Credit spread process specification.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditSpreadProcessSpec {
    /// CIR process for stochastic credit spread/hazard rate.
    ///
    /// Models credit spread as: dλ_t = κ(θ - λ_t)dt + σ√λ_t dW_t
    Cir {
        /// Mean reversion speed (κ)
        kappa: f64,
        /// Long-term mean (θ)
        theta: f64,
        /// Volatility (σ)
        sigma: f64,
        /// Initial credit spread
        initial: f64,
    },
    /// Constant credit spread (no dynamics).
    Constant(f64),

    /// Market-anchored credit spread process calibrated to a hazard curve and CDS option vol.
    ///
    /// At the simulation anchor (the later of valuation and commitment date),
    /// the initial spread is set from the contemporaneous hazard and the mean
    /// level is anchored to conditional survival over the remaining tenor.
    /// Volatility is scaled from the CDS index option implied volatility.
    MarketAnchored {
        /// Credit curve identifier in `MarketContext` used to anchor spreads.
        credit_curve_id: CurveId,
        /// Mean reversion speed (κ) of the CIR process.
        kappa: f64,
        /// Annualized CDS (index) option implied volatility for spreads.
        implied_vol: f64,
        /// Optional tenor in years; if None, uses facility maturity horizon.
        #[serde(default)]
        tenor_years: Option<f64>,
    },
}

impl CreditSpreadProcessSpec {
    /// Short wire-style name of the process variant, for diagnostics.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Cir { .. } => "cir",
            Self::Constant(_) => "constant",
            Self::MarketAnchored { .. } => "market_anchored",
        }
    }
}

/// Interest rate process specification (for floating rates).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InterestRateProcessSpec {
    /// Hull-White 1-factor model for short rate.
    ///
    /// Models short rate as: dr_t = κ[θ(t) - r_t]dt + σ dW_t
    ///
    /// The discount curve determines the initial rate and fitted shift,
    /// including the deterministic zero-volatility limit.
    #[serde(rename = "hull_white_1f")]
    HullWhite1F {
        /// Hull-White 1F mean reversion speed κ per year. Zero selects the Ho–Lee limit.
        hw1f_mean_reversion: f64,
        /// Hull-White 1F short-rate volatility σ, absolute annual decimal
        /// (`0.01` = 100 bp).
        hw1f_sigma: f64,
    },
}

/// Utilization process for stochastic draws/repayments.
///
/// For the 80/20 implementation, we support a single mean-reverting process.
/// This can be extended in the future to support other processes (jump-diffusion,
/// regime-switching, etc.).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum UtilizationProcess {
    /// Mean-reverting utilization rate process.
    ///
    /// Models utilization as reverting to a long-run level `theta` at speed
    /// `kappa` with volatility `sigma`. Uses Ornstein-Uhlenbeck dynamics:
    /// dU(t) = kappa * (theta - U(t)) * dt + sigma * dW(t)
    ///
    /// The simulated process is a **clamped** OU: each step uses the exact OU
    /// transition and is then clamped to `[0, 1]`. When `theta` is well
    /// inside the interval and `sigma` is moderate the clamp fires only
    /// on rare tail excursions, but with `theta` near 0 or 1 and/or
    /// high `sigma` the clamp binds frequently and biases the simulated
    /// mean toward the interior. Keep the stationary standard deviation
    /// `sigma / sqrt(2 * kappa)` small relative to the distance from
    /// `theta` to the nearest boundary.
    MeanReverting {
        /// Long-run utilization level θ, as a fraction in `[0, 1]`.
        theta: f64,
        /// Mean-reversion speed κ, per year.
        kappa: f64,
        /// Utilization volatility σ, annualized (absolute utilization units).
        sigma: f64,
        /// Sensitivity of the utilization target to the simulated credit
        /// spread (adverse selection), as a decimal per unit of relative
        /// spread change.
        ///
        /// The target used by the OU step becomes
        /// `θ(t) = clamp(theta + spread_sensitivity · (s(t) / s(0) − 1), 0, 1)`
        /// where `s(t)` is the simulated spread and `s(0)` its initial level,
        /// so a spread that doubles raises the target by `spread_sensitivity`.
        /// Defaults to `0.0` (no link); the utilization/credit shock
        /// correlation in `McConfig` applies on top of it. Ignored when the
        /// facility has no credit-spread process.
        #[serde(default)]
        spread_sensitivity: f64,
    },
}
