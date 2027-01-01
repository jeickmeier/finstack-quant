//! Versioned persistence envelope for factor-model configuration.

use serde::{Deserialize, Serialize};

use crate::FactorModelConfig;

/// Exact schema marker accepted by [`FactorModelConfigEnvelope`].
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum FactorModelConfigSchema {
    /// The sole supported factor-model configuration contract.
    #[serde(rename = "finstack_quant.factor_model_config/1")]
    FactorModelConfig,
}

impl FactorModelConfigSchema {
    /// The exact marker required by every persisted factor-model envelope.
    pub const CURRENT: Self = Self::FactorModelConfig;
}

/// Versioned wrapper used when persisting factor-model configuration.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorModelConfigEnvelope {
    /// Exact factor-model configuration contract marker.
    pub schema: FactorModelConfigSchema,
    /// Bare configuration used by in-process analysis APIs.
    pub config: FactorModelConfig,
}

impl FactorModelConfigEnvelope {
    /// Wrap a factor-model configuration with the current schema marker.
    ///
    /// # Arguments
    ///
    /// * `config` - Bare factor-model configuration to persist.
    ///
    /// # Errors
    ///
    /// Rejects any invalid configuration, including mutations since construction.
    pub fn new(config: FactorModelConfig) -> finstack_quant_core::Result<Self> {
        config.validate()?;
        Ok(Self {
            schema: FactorModelConfigSchema::CURRENT,
            config,
        })
    }
}
