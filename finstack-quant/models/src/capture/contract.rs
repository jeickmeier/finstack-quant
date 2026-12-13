//! Admission and restoration contracts shared by all numerical pricing methods.
use super::{PathDataset, PathRequest, PricingEvent, TreeDataset, TreeWindow};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Diagnostics to collect during base pricing. At least one selection is required.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureRequest {
    /// Actual physical trajectories, including retained economic observations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<PathRequest>,
    /// Consecutive complete levels of the actual pricing lattice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<TreeWindow>,
}

impl CaptureRequest {
    /// Validate the request before performing any simulation or calibration.
    pub fn validate(&self) -> Result<()> {
        if self.paths.is_none() && self.tree.is_none() {
            return Err(Error::Validation("capture requires paths or tree".into()));
        }
        if let Some(request) = &self.paths {
            request.validate()?;
        }
        if let Some(window) = self.tree {
            window.validate()?;
        }
        Ok(())
    }
}

finstack_quant_core::wire_fields! {
    /// Diagnostics of the base valuation. A failed capture cannot expose a partial dataset.
    #[derive(Debug, Clone, Default, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PricingCapture {
        /// Instrument ID of the contributing leg for a composite, absent for a direct price.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub source: Option<String>,
        /// Selected physical trajectories and their outcomes, when retained in memory.
        pub paths: Option<PathDataset>,
        /// Selected lattice levels, when the engine uses a tree.
        pub tree: Option<TreeDataset>,
        /// Decisions made on the aggregate valuation, after any individual
        /// trajectories have settled, such as comparison to exercise today.
        #[serde(default)]
        pub events: Vec<PricingEvent>,
        /// Number of paths successfully delivered to the export callback instead of retained.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub streamed_paths: usize,
        /// Diagnostic failure, independent of the validity of the financial price.
        pub error: Option<String>,
    }
    #[serde(remote = "PricingCapture", deny_unknown_fields)]
    struct PricingCaptureWire;
}

impl PricingCapture {
    /// Number of physical legs in the pricing run, including unretained
    /// sample members or all delivered chunks. Absent for a tree alone or
    /// for a failed capture.
    pub fn path_count(&self) -> Option<usize> {
        self.paths
            .as_ref()
            .map(|data| data.num_paths_total)
            .or((self.streamed_paths > 0).then_some(self.streamed_paths))
    }

    /// Construct a diagnostic failure without retaining partially observed data.
    ///
    /// # Arguments
    ///
    /// * `message` - Reason the requested data could not be completed.
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            ..Self::default()
        }
    }

    // A decision at the valuation instant can settle the entire position before simulation.
    fn validate_status(&self) -> Result<()> {
        let has_data = self.paths.is_some()
            || self.tree.is_some()
            || self.streamed_paths > 0
            || !self.events.is_empty();
        if self.error.is_some() == has_data
            || (self.streamed_paths > 0 && self.paths.is_some())
            || self
                .paths
                .as_ref()
                .is_some_and(|data| data.chunk_start.is_some())
            || self.source.as_ref().is_some_and(|s| s.trim().is_empty())
            || self.error.as_ref().is_some_and(|s| s.trim().is_empty())
            || self.events.iter().any(|event| !event.is_valid())
        {
            return Err(Error::Validation(
                "inconsistent pricing capture status".into(),
            ));
        }
        Ok(())
    }

    /// Check mutually exclusive delivery modes and validate the complete data.
    pub fn validate(&self) -> Result<()> {
        self.validate_status()?;
        if let Some(data) = &self.paths {
            data.validate()?;
        }
        if let Some(data) = &self.tree {
            data.validate()?;
        }
        Ok(())
    }
}

impl Serialize for PricingCapture {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        // The dataset serializers independently validate their rows and topology.
        self.validate_status().map_err(serde::ser::Error::custom)?;
        PricingCaptureWire::serialize(self, serializer)
    }
}
impl<'de> Deserialize<'de> for PricingCapture {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = PricingCaptureWire::deserialize(deserializer)?;
        value.validate_status().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}
