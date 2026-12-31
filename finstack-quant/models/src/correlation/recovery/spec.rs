//! Recovery model enum, specification enum, and input validation.

use super::CorrelatedRecovery;
use crate::correlation::{Error, Result};

/// Concrete recovery rate model for credit portfolio pricing.
///
/// Provides both unconditional expected recovery and recovery conditional on
/// the systematic market factor without heap allocation or virtual dispatch.
#[derive(Debug, Clone, Copy)]
pub struct RecoveryModel(RecoveryKind);

#[derive(Debug, Clone, Copy)]
enum RecoveryKind {
    /// Fixed recovery rate invariant to market state.
    Constant {
        /// Recovery rate in [0, 1].
        rate: f64,
    },
    /// Logistic-normal recovery correlated with the systematic factor.
    LogisticNormal(CorrelatedRecovery),
}

impl RecoveryModel {
    /// Expected (unconditional) recovery rate.
    ///
    /// This is the average recovery used for simple calculations
    /// and as the baseline for stochastic models.
    ///
    /// # Returns
    ///
    /// The unconditional recovery rate in decimal form.
    pub fn expected_recovery(&self) -> f64 {
        match &self.0 {
            RecoveryKind::Constant { rate } => *rate,
            RecoveryKind::LogisticNormal(model) => model.expected_recovery(),
        }
    }

    /// Recovery rate conditional on the systematic market factor.
    ///
    /// For stochastic models, recovery varies with the supplied latent-factor
    /// realization. For constant models, this equals [`Self::expected_recovery`].
    ///
    /// # Arguments
    ///
    /// * `market_factor` - A latent-factor realization supplied by the caller.
    ///
    /// # Returns
    ///
    /// The conditional expected recovery in decimal form.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite factor, or a core computation
    /// error if conditional integration fails.
    pub fn conditional_recovery(&self, market_factor: f64) -> Result<f64> {
        match &self.0 {
            RecoveryKind::Constant { rate } => {
                validate_finite_recovery_input("market_factor", market_factor)?;
                Ok(*rate)
            }
            RecoveryKind::LogisticNormal(model) => model.conditional_recovery(market_factor),
        }
    }

    /// Conditional recovery rates along a grid of the market factor.
    ///
    /// Evaluates [`Self::conditional_recovery`] at each value, in order.
    ///
    /// # Arguments
    ///
    /// * `market_factors` - Latent-factor realizations; low values represent credit stress.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Self::conditional_recovery`] for the first failing value.
    pub fn conditional_recovery_curve(&self, market_factors: &[f64]) -> Result<Vec<f64>> {
        market_factors
            .iter()
            .map(|&z| self.conditional_recovery(z))
            .collect()
    }

    /// Sample the canonical bounded recovery law for one obligor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization shared
    ///   across obligors in the period; low values represent credit stress.
    /// * `idiosyncratic_normal` - Finite independent standard-normal realization
    ///   for this obligor. Constant and perfectly systematic models ignore it.
    ///
    /// # Errors
    ///
    /// Returns a validation error if either factor is non-finite.
    pub fn sample_recovery(&self, market_factor: f64, idiosyncratic_normal: f64) -> Result<f64> {
        match &self.0 {
            RecoveryKind::Constant { rate } => {
                validate_finite_recovery_input("market_factor", market_factor)?;
                validate_finite_recovery_input("idiosyncratic_normal", idiosyncratic_normal)?;
                Ok(*rate)
            }
            RecoveryKind::LogisticNormal(model) => {
                model.sample_recovery(market_factor, idiosyncratic_normal)
            }
        }
    }

    /// Whether sampling needs an independent obligor recovery draw.
    ///
    /// False for constant distributions and perfect systematic correlation.
    pub fn has_idiosyncratic_dispersion(&self) -> bool {
        match &self.0 {
            RecoveryKind::Constant { .. } => false,
            RecoveryKind::LogisticNormal(model) => model.has_idiosyncratic_dispersion(),
        }
    }

    /// Loss given default = 1 - recovery.
    ///
    /// # Returns
    ///
    /// The unconditional LGD in decimal form.
    pub fn lgd(&self) -> f64 {
        match &self.0 {
            RecoveryKind::Constant { rate } => 1.0 - rate,
            RecoveryKind::LogisticNormal(model) => model.lgd(),
        }
    }

    /// Conditional LGD given market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - A latent-factor realization supplied by the caller.
    ///
    /// # Returns
    ///
    /// The conditional expected LGD in decimal form.
    ///
    /// # Errors
    ///
    /// Propagates validation and computation errors from conditional recovery.
    pub fn conditional_lgd(&self, market_factor: f64) -> Result<f64> {
        match &self.0 {
            RecoveryKind::Constant { .. } => Ok(1.0 - self.conditional_recovery(market_factor)?),
            RecoveryKind::LogisticNormal(model) => model.conditional_lgd(market_factor),
        }
    }

    /// Logit scale of the selected logistic-normal law.
    ///
    /// Returns `0.0` for constant models.
    ///
    /// # Returns
    ///
    /// The scale in log-odds units, or zero for a constant.
    pub fn get_logit_scale(&self) -> f64 {
        match &self.0 {
            RecoveryKind::Constant { .. } => 0.0,
            RecoveryKind::LogisticNormal(model) => model.get_logit_scale(),
        }
    }

    /// Model name for diagnostics.
    ///
    /// # Returns
    ///
    /// A static human-readable model name.
    pub fn model_name(&self) -> &'static str {
        match &self.0 {
            RecoveryKind::Constant { .. } => "Constant Recovery",
            RecoveryKind::LogisticNormal(model) => model.model_name(),
        }
    }

    /// Whether the recovery law has positive dispersion.
    pub fn is_stochastic(&self) -> bool {
        matches!(self.0, RecoveryKind::LogisticNormal(_))
    }

    pub(in crate::correlation) fn uses_systematic_factor(&self) -> bool {
        matches!(self.0, RecoveryKind::LogisticNormal(model) if model.uses_systematic_factor())
    }

    pub(in crate::correlation) fn sample_loss_amount(
        &self,
        notional: f64,
        market: f64,
        residual: f64,
    ) -> finstack_quant_core::Result<f64> {
        match self.0 {
            RecoveryKind::Constant { rate } => fixed_loss_amount(notional, 1.0 - rate),
            RecoveryKind::LogisticNormal(model) => {
                model.sample_loss_amount(notional, market, residual)
            }
        }
    }
}

/// An explicitly selected common recovery law.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", try_from = "RawRecoverySpec")]
pub enum RecoverySpec {
    /// Deterministic recovery.
    Constant {
        /// Decimal recovery fraction in [0, 1].
        rate: f64,
    },
    /// Recovery with affine log-odds driven by independent normal shocks.
    LogisticNormal {
        /// Zero-shock recovery and unconditional median in (0, 1).
        center: f64,
        /// Positive standard deviation of log odds.
        logit_scale: f64,
        /// Signed loading on the common normal coordinate in [-1, 1].
        systematic_loading: f64,
    },
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum RawRecoverySpec {
    Constant {
        #[schemars(with = "finstack_quant_core::wire::ClosedUnitIntervalF64Wire")]
        rate: f64,
    },
    LogisticNormal {
        #[schemars(with = "finstack_quant_core::wire::OpenUnitIntervalF64Wire")]
        center: f64,
        #[schemars(with = "finstack_quant_core::wire::PositiveF64Wire")]
        logit_scale: f64,
        #[schemars(with = "finstack_quant_core::wire::CorrelationWire")]
        systematic_loading: f64,
    },
}

impl TryFrom<RawRecoverySpec> for RecoverySpec {
    type Error = Error;
    fn try_from(raw: RawRecoverySpec) -> Result<Self> {
        match raw {
            RawRecoverySpec::Constant { rate } => Self::constant(rate),
            RawRecoverySpec::LogisticNormal {
                center,
                logit_scale,
                systematic_loading,
            } => Self::logistic_normal(center, logit_scale, systematic_loading),
        }
    }
}

impl RecoverySpec {
    /// Select constant recovery.
    ///
    /// # Arguments
    ///
    /// * `rate` - Finite decimal recovery fraction in [0, 1].
    pub fn constant(rate: f64) -> Result<Self> {
        validate_recovery_input("rate", rate, 0.0, 1.0)?;
        Ok(Self::Constant { rate })
    }

    /// Select a logistic-normal recovery distribution.
    ///
    /// # Arguments
    ///
    /// * `center` - Zero-shock recovery and median, a decimal in (0, 1).
    /// * `logit_scale` - Positive finite standard deviation in log-odds units.
    /// * `systematic_loading` - Signed common Gaussian loading in [-1, 1].
    pub fn logistic_normal(center: f64, logit_scale: f64, systematic_loading: f64) -> Result<Self> {
        validate_correlated_inputs(center, logit_scale, systematic_loading)?;
        Ok(Self::LogisticNormal {
            center,
            logit_scale,
            systematic_loading,
        })
    }

    /// Check every parameter before model construction.
    pub fn validate(&self) -> Result<()> {
        match *self {
            Self::Constant { rate } => validate_recovery_input("rate", rate, 0.0, 1.0),
            Self::LogisticNormal {
                center,
                logit_scale,
                systematic_loading,
            } => validate_correlated_inputs(center, logit_scale, systematic_loading),
        }
    }

    /// Construct a checked law and cache its unconditional expectations.
    pub fn build(&self) -> Result<RecoveryModel> {
        Ok(RecoveryModel(match *self {
            Self::Constant { rate } => {
                self.validate()?;
                RecoveryKind::Constant { rate }
            }
            Self::LogisticNormal {
                center,
                logit_scale,
                systematic_loading,
            } => RecoveryKind::LogisticNormal(CorrelatedRecovery::new(
                center,
                logit_scale,
                systematic_loading,
            )?),
        }))
    }
}

pub(super) fn validate_correlated_inputs(
    center: f64,
    logit_scale: f64,
    systematic_loading: f64,
) -> Result<()> {
    if !(center > 0.0 && center < 1.0) {
        return Err(Error::InvalidRecoveryInput {
            field: "center".into(),
            value: center,
            requirement: "must be in (0, 1)".into(),
        });
    }
    if !logit_scale.is_finite() || logit_scale <= 0.0 {
        return Err(Error::InvalidRecoveryInput {
            field: "logit_scale".into(),
            value: logit_scale,
            requirement: "must be positive and finite".into(),
        });
    }
    validate_recovery_input("systematic_loading", systematic_loading, -1.0, 1.0)
}

pub(super) fn validate_finite_recovery_input(field: &str, value: f64) -> Result<()> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(Error::InvalidRecoveryInput {
            field: field.to_string(),
            value,
            requirement: "must be finite".to_string(),
        })
    }
}

pub(super) fn validate_recovery_input(field: &str, value: f64, min: f64, max: f64) -> Result<()> {
    validate_finite_recovery_input(field, value)?;
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(Error::InvalidRecoveryInput {
            field: field.to_string(),
            value,
            requirement: format!("must be in [{min}, {max}]"),
        })
    }
}

/// Scale an exact zero or a representable LGD without losing a positive payment.
pub(in crate::correlation) fn fixed_loss_amount(
    notional: f64,
    lgd: f64,
) -> finstack_quant_core::Result<f64> {
    let amount = notional * lgd;
    if amount == 0.0 && notional > 0.0 && lgd > 0.0 {
        return Err(crate::invalid_input(
            "positive fixed loss cannot be represented",
        ));
    }
    Ok(amount)
}
