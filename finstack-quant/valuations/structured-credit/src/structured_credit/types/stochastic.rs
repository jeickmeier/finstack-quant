//! Stochastic configuration helpers for StructuredCredit.
//!
//! This module provides methods to enable and configure stochastic
//! prepayment, default and recovery modeling for structured credit instruments.

use super::StructuredCredit;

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
