//! Stochastic configuration helpers for StructuredCredit.
//!
//! This module provides methods to enable and configure stochastic
//! prepayment, default and recovery modeling for structured credit instruments.

use super::{DealType, StructuredCredit};
use crate::structured_credit::pricing::stochastic::calibrations::{
    abs_auto_correlation_structure, clo_correlation_structure, clo_default_spec, clo_prepay_spec,
    cmbs_correlation_structure, rmbs_correlation_structure, rmbs_default_spec, rmbs_prepay_spec,
};
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::Result;
use finstack_quant_models::credit::pool::{StochasticDefaultSpec, StochasticPrepaySpec};

impl StructuredCredit {
    // Stochastic configuration helpers

    /// Check if stochastic modeling is enabled.
    ///
    /// Returns true if a stochastic prepayment, default, recovery or correlation
    /// specification is set, including a recovery-only configuration.
    pub fn is_stochastic(&self) -> bool {
        self.credit_model.stochastic_prepay_spec.is_some()
            || self.credit_model.stochastic_default_spec.is_some()
            || self.credit_model.stochastic_recovery_spec.is_some()
            || self.credit_model.correlation_structure.is_some()
    }

    /// Enable full stochastic modeling with default calibrations.
    ///
    /// Applies deal-type-appropriate stochastic models:
    /// - RMBS: Agency prepay model, low asset correlation
    /// - CLO: Corporate default correlation, sectored structure
    /// - CMBS: Moderate correlation, property-type focused
    /// - ABS: Low correlation, consumer-focused
    ///
    /// # Arguments
    /// * `granularity` - Realize individual defaults or apply each conditional probability as a fraction.
    ///
    /// # Errors
    ///
    /// Returns an error if an embedded deal-type correlation preset is invalid,
    /// or an ABS/auto/card deal has a nonconstant default model that cannot supply
    /// the flat annual CDR required by its Gaussian-copula preset.
    pub fn enable_stochastic(
        &mut self,
        granularity: finstack_quant_models::credit::pool::PoolGranularity,
    ) -> Result<&mut Self> {
        let (prepay, default, corr) = match self.deal_type {
            DealType::Rmbs => (
                // Pool WAC is the coupon side of the Richard-Roll incentive;
                // market rate arrives via `tree_config.market_refi_rate`. A pool
                // with no fixed-rate balance has no WAC; the model takes zero.
                rmbs_prepay_spec(self.pool.wac().unwrap_or(0.0))?,
                rmbs_default_spec()?,
                rmbs_correlation_structure()?,
            ),
            DealType::Clo | DealType::Cbo => (
                clo_prepay_spec()?,
                clo_default_spec()?,
                clo_correlation_structure()?,
            ),
            DealType::Cmbs => (
                // CMBS has minimal prepayment due to lockout/defeasance
                StochasticPrepaySpec::Deterministic(PrepaymentModelSpec::constant_cpr(0.02)?),
                StochasticDefaultSpec::gaussian_copula(0.02, 0.20),
                cmbs_correlation_structure()?,
            ),
            DealType::Abs | DealType::Auto | DealType::Card => (
                StochasticPrepaySpec::factor_correlated(
                    self.credit_model.prepayment_spec.clone(),
                    0.30,
                    0.15,
                ),
                StochasticDefaultSpec::gaussian_copula(match &self.credit_model.default_spec {
                    DefaultModelSpec::Constant { cdr } => *cdr,
                    _ => return Err(finstack_quant_core::Error::Validation(
                        "ABS/auto/card Gaussian-copula preset requires a constant default model; configure a stochastic default specification explicitly for a seasoning curve".into()
                    )),
                }, 0.10),
                abs_auto_correlation_structure()?,
            ),
        };

        self.instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity = Some(granularity);
        self.credit_model.stochastic_prepay_spec = Some(prepay);
        self.credit_model.stochastic_default_spec = Some(default);
        self.credit_model.correlation_structure = Some(corr);
        Ok(self)
    }

    /// Clear prepayment, default, recovery and correlation specifications,
    /// reverting to deterministic pricing. Repeated calls have no further effect.
    pub fn disable_stochastic(&mut self) -> &mut Self {
        self.instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity = None;
        self.credit_model.stochastic_prepay_spec = None;
        self.credit_model.stochastic_default_spec = None;
        self.credit_model.stochastic_recovery_spec = None;
        self.credit_model.correlation_structure = None;
        self
    }
}
