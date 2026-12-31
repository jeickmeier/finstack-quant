//! Scoped, coherent model parameter blocks stored in [`MarketContext`].
//!
//! Replaces unqualified global market scalars (`HESTON_*`, `ROUGH_HESTON_*`,
//! `ROUGH_BERGOMI_*`, and `{curve}_HW1F_*`) with typed parameter blocks bound
//! to their curve or underlying identifier, calibration origin date, and model
//! day-count clock.

use super::MarketContext;
use crate::dates::{Date, DayCount};
use crate::types::CurveId;
use crate::{Error, InputError, Result};
use std::sync::Arc;

/// Complete fitted constant-parameter Hull–White one-factor model for a
/// discount curve (swaption and bond tree family).
///
/// Exact zero `kappa` and `sigma` are admitted so callers supporting the
/// deterministic limit can represent it explicitly without fallback defaults.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "SwaptionHullWhiteModelWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct SwaptionHullWhiteModel {
    /// Discount curve identifier scoping this fitted parameter block.
    pub curve_id: CurveId,
    /// Calibration origin date at which the model clock starts.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub base_date: Date,
    /// Day-count convention defining the model clock.
    pub day_count: DayCount,
    /// Mean reversion speed `kappa` in inverse model years, finite and non-negative.
    pub kappa: f64,
    /// Absolute short-rate volatility `sigma` per square-root model year, finite and non-negative.
    pub sigma: f64,
}

/// Stochastic-volatility model family identifier for [`StochasticVolModelKey`].
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum StochasticVolModelKind {
    /// Classical Heston stochastic volatility `(v0, kappa, theta, vol_of_vol, rho)`.
    Heston,
    /// Rough Heston stochastic volatility `(v0, kappa, theta, vol_of_vol, rho, hurst)`.
    RoughHeston,
    /// Rough Bergomi stochastic volatility `(eta, hurst, rho)`.
    RoughBergomi,
}

impl StochasticVolModelKind {
    /// Canonical wire name of this stochastic-volatility model family.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Heston => "heston",
            Self::RoughHeston => "rough_heston",
            Self::RoughBergomi => "rough_bergomi",
        }
    }
}

/// Composite key scoping a stochastic-volatility parameter block to one model
/// family and one underlying identifier.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct StochasticVolModelKey {
    /// Stochastic-volatility model family.
    pub model: StochasticVolModelKind,
    /// Non-blank underlying identifier (for example, `"SPX"` or `"AAPL"`).
    pub underlying: String,
}

impl std::fmt::Display for StochasticVolModelKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "stochastic_vol/{}/{}:{}",
            self.model.as_str(),
            self.underlying.len(),
            self.underlying
        )
    }
}

/// Complete, typed stochastic-volatility parameter set.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StochasticVolParameters {
    /// Classical Heston parameter block.
    Heston {
        /// Initial instantaneous variance `v0 >= 0`.
        v0: f64,
        /// Mean-reversion speed `kappa > 0` in inverse model years.
        kappa: f64,
        /// Long-run variance `theta > 0`.
        theta: f64,
        /// Volatility of variance `vol_of_vol >= 0`.
        vol_of_vol: f64,
        /// Spot–variance correlation in `(-1, 1)`.
        rho: f64,
    },
    /// Rough Heston parameter block.
    RoughHeston {
        /// Initial instantaneous variance `v0 >= 0`.
        v0: f64,
        /// Mean-reversion speed `kappa > 0` in inverse model years.
        kappa: f64,
        /// Long-run variance `theta > 0`.
        theta: f64,
        /// Volatility of variance `vol_of_vol >= 0`.
        vol_of_vol: f64,
        /// Spot–variance correlation in `(-1, 1)`.
        rho: f64,
        /// Hurst exponent in `(0, 0.5)`.
        hurst: f64,
    },
    /// Rough Bergomi parameter block.
    RoughBergomi {
        /// Volatility-of-volatility scaling `eta >= 0`.
        eta: f64,
        /// Hurst exponent in `(0, 0.5)`.
        hurst: f64,
        /// Spot–volatility correlation in `(-1, 1)`.
        rho: f64,
    },
}

impl StochasticVolParameters {
    /// Return the model family matching this parameter variant.
    pub const fn kind(&self) -> StochasticVolModelKind {
        match self {
            Self::Heston { .. } => StochasticVolModelKind::Heston,
            Self::RoughHeston { .. } => StochasticVolModelKind::RoughHeston,
            Self::RoughBergomi { .. } => StochasticVolModelKind::RoughBergomi,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SwaptionHullWhiteModelWire {
    curve_id: CurveId,
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    base_date: Date,
    day_count: DayCount,
    kappa: f64,
    sigma: f64,
}

impl TryFrom<SwaptionHullWhiteModelWire> for SwaptionHullWhiteModel {
    type Error = Error;

    fn try_from(wire: SwaptionHullWhiteModelWire) -> Result<Self> {
        let model = Self {
            curve_id: wire.curve_id,
            base_date: wire.base_date,
            day_count: wire.day_count,
            kappa: wire.kappa,
            sigma: wire.sigma,
        };
        validate_swaption_hw1f(&model)?;
        Ok(model)
    }
}

/// Complete stochastic-volatility parameter block scoped to an underlying,
/// calibration origin date, and model clock.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "StochasticVolModelWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct StochasticVolModel {
    /// Non-blank underlying identifier (for example, `"SPX"` or `"AAPL"`).
    pub underlying: String,
    /// Calibration origin date at which the model parameters apply.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub base_date: Date,
    /// Day-count convention defining the model clock.
    pub day_count: DayCount,
    /// Complete model parameters for this underlying and clock.
    pub parameters: StochasticVolParameters,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StochasticVolModelWire {
    underlying: String,
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    base_date: Date,
    day_count: DayCount,
    parameters: StochasticVolParameters,
}

impl TryFrom<StochasticVolModelWire> for StochasticVolModel {
    type Error = Error;

    fn try_from(wire: StochasticVolModelWire) -> Result<Self> {
        let model = Self {
            underlying: wire.underlying,
            base_date: wire.base_date,
            day_count: wire.day_count,
            parameters: wire.parameters,
        };
        validate_stochastic_vol(&model)?;
        Ok(model)
    }
}

impl StochasticVolModel {
    /// Build the canonical lookup key for this parameter block.
    pub fn key(&self) -> StochasticVolModelKey {
        StochasticVolModelKey {
            model: self.parameters.kind(),
            underlying: self.underlying.clone(),
        }
    }
}

fn validate_heston_fields(
    label: &str,
    v0: f64,
    kappa: f64,
    theta: f64,
    vol_of_vol: f64,
    rho: f64,
) -> Result<()> {
    if !v0.is_finite() || v0 < 0.0 {
        return Err(Error::Validation(format!(
            "{label} v0 must be finite and non-negative, got {v0}"
        )));
    }
    if !kappa.is_finite() || kappa <= 0.0 {
        return Err(Error::Validation(format!(
            "{label} kappa must be finite and strictly positive, got {kappa}"
        )));
    }
    if !theta.is_finite() || theta <= 0.0 {
        return Err(Error::Validation(format!(
            "{label} theta must be finite and strictly positive, got {theta}"
        )));
    }
    if !vol_of_vol.is_finite() || vol_of_vol < 0.0 {
        return Err(Error::Validation(format!(
            "{label} vol_of_vol must be finite and non-negative, got {vol_of_vol}"
        )));
    }
    if !rho.is_finite() || !(-1.0 < rho && rho < 1.0) {
        return Err(Error::Validation(format!(
            "{label} rho must be finite and in (-1, 1), got {rho}"
        )));
    }
    Ok(())
}

fn validate_swaption_hw1f(model: &SwaptionHullWhiteModel) -> Result<()> {
    if model.curve_id.as_str().trim().is_empty() {
        return Err(Error::Validation(
            "swaption Hull-White model requires a non-blank curve_id".into(),
        ));
    }
    if !model.kappa.is_finite() || model.kappa < 0.0 {
        return Err(Error::Validation(format!(
            "swaption Hull-White kappa must be finite and non-negative, got {}",
            model.kappa
        )));
    }
    if !model.sigma.is_finite() || model.sigma < 0.0 {
        return Err(Error::Validation(format!(
            "swaption Hull-White sigma must be finite and non-negative, got {}",
            model.sigma
        )));
    }
    Ok(())
}

fn validate_stochastic_vol(model: &StochasticVolModel) -> Result<()> {
    if model.underlying.trim().is_empty() {
        return Err(Error::Validation(
            "stochastic volatility model requires a non-blank underlying identifier".into(),
        ));
    }
    match model.parameters {
        StochasticVolParameters::Heston {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
        } => {
            validate_heston_fields("Heston", v0, kappa, theta, vol_of_vol, rho)?;
        }
        StochasticVolParameters::RoughHeston {
            v0,
            kappa,
            theta,
            vol_of_vol,
            rho,
            hurst,
        } => {
            validate_heston_fields("rough Heston", v0, kappa, theta, vol_of_vol, rho)?;
            if !hurst.is_finite() || !(0.0 < hurst && hurst < 0.5) {
                return Err(Error::Validation(format!(
                    "rough Heston hurst must be finite and in (0, 0.5), got {hurst}"
                )));
            }
        }
        StochasticVolParameters::RoughBergomi { eta, hurst, rho } => {
            if !eta.is_finite() || eta < 0.0 {
                return Err(Error::Validation(format!(
                    "rough Bergomi eta must be finite and non-negative, got {eta}"
                )));
            }
            if !hurst.is_finite() || !(0.0 < hurst && hurst < 0.5) {
                return Err(Error::Validation(format!(
                    "rough Bergomi hurst must be finite and in (0, 0.5), got {hurst}"
                )));
            }
            if !rho.is_finite() || !(-1.0 < rho && rho < 1.0) {
                return Err(Error::Validation(format!(
                    "rough Bergomi rho must be finite and in (-1, 1), got {rho}"
                )));
            }
        }
    }
    Ok(())
}

impl MarketContext {
    /// Install a complete swaption/tree Hull–White parameter block atomically.
    ///
    /// # Arguments
    ///
    /// * `model` - Fitted mean reversion, absolute short-rate volatility,
    ///   calibration origin date, and model clock scoped to `curve_id`.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a blank `curve_id` or negative/non-finite parameters.
    pub fn insert_swaption_hw1f_mut(&mut self, model: SwaptionHullWhiteModel) -> Result<()> {
        validate_swaption_hw1f(&model)?;
        Arc::make_mut(&mut self.swaption_hw1f_models).insert(model.curve_id.clone(), model);
        self.invalidate_scratch_tokens();
        Ok(())
    }

    /// Builder-style variant of [`Self::insert_swaption_hw1f_mut`].
    ///
    /// # Arguments
    ///
    /// * `model` - Complete swaption Hull–White parameter block to store.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a blank `curve_id` or invalid parameters.
    pub fn insert_swaption_hw1f(mut self, model: SwaptionHullWhiteModel) -> Result<Self> {
        self.insert_swaption_hw1f_mut(model)?;
        Ok(self)
    }

    /// Every installed swaption Hull–White parameter block, in curve-ID order.
    pub fn swaption_hw1f_models(&self) -> impl Iterator<Item = &SwaptionHullWhiteModel> {
        self.swaption_hw1f_models.values()
    }

    /// Remove every installed swaption Hull–White parameter block.
    pub fn clear_swaption_hw1f_models_mut(&mut self) {
        if !self.swaption_hw1f_models.is_empty() {
            self.swaption_hw1f_models = Arc::default();
            self.invalidate_scratch_tokens();
        }
    }

    /// Read a complete swaption Hull–White parameter block for `curve_id`.
    ///
    /// # Arguments
    ///
    /// * `curve_id` - Discount curve identifier scoping the fitted block.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when no block is installed for `curve_id`.
    pub fn get_swaption_hw1f(&self, curve_id: &str) -> Result<&SwaptionHullWhiteModel> {
        self.swaption_hw1f_models.get(curve_id).ok_or_else(|| {
            InputError::NotFound {
                id: format!("swaption_hw1f/{curve_id}"),
            }
            .into()
        })
    }

    /// Install a complete stochastic-volatility parameter block atomically.
    ///
    /// # Arguments
    ///
    /// * `model` - Complete Heston, rough Heston, or rough Bergomi parameter
    ///   block with underlying identity, origin date, and model clock.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a blank `underlying` or parameters
    /// outside the model's admissible domain.
    pub fn insert_stochastic_vol_model_mut(&mut self, model: StochasticVolModel) -> Result<()> {
        validate_stochastic_vol(&model)?;
        let key = model.key();
        Arc::make_mut(&mut self.stochastic_vol_models).insert(key, model);
        self.invalidate_scratch_tokens();
        Ok(())
    }

    /// Builder-style variant of [`Self::insert_stochastic_vol_model_mut`].
    ///
    /// # Arguments
    ///
    /// * `model` - Complete stochastic-volatility parameter block to store.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` for a blank `underlying` or invalid parameters.
    pub fn insert_stochastic_vol_model(mut self, model: StochasticVolModel) -> Result<Self> {
        self.insert_stochastic_vol_model_mut(model)?;
        Ok(self)
    }

    /// Every installed stochastic-volatility parameter block, in key order.
    pub fn stochastic_vol_models(&self) -> impl Iterator<Item = &StochasticVolModel> {
        self.stochastic_vol_models.values()
    }

    /// Remove every installed stochastic-volatility parameter block.
    pub fn clear_stochastic_vol_models_mut(&mut self) {
        if !self.stochastic_vol_models.is_empty() {
            self.stochastic_vol_models = Arc::default();
            self.invalidate_scratch_tokens();
        }
    }

    /// Read a complete stochastic-volatility parameter block for `(model, underlying)`.
    ///
    /// # Arguments
    ///
    /// * `model` - Stochastic-volatility model family.
    /// * `underlying` - Underlying identifier scoping the parameter block.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when no block is installed for `(model, underlying)`.
    pub fn get_stochastic_vol_model(
        &self,
        model: StochasticVolModelKind,
        underlying: &str,
    ) -> Result<&StochasticVolModel> {
        let key = StochasticVolModelKey {
            model,
            underlying: underlying.to_string(),
        };
        self.stochastic_vol_models.get(&key).ok_or_else(|| {
            InputError::NotFound {
                id: key.to_string(),
            }
            .into()
        })
    }
}
