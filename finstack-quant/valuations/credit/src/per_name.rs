//! A default measure of a multi-name position, one value per surviving name.

use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use std::collections::BTreeMap;

/// The default of each surviving name, one at a time.
pub(crate) struct PerName {
    /// Average over the surviving names, each name counted once.
    pub(crate) average: f64,
    /// Value by reference entity; empty when the names are anonymous, equal
    /// slices of one curve, which all share the average.
    pub(crate) by_name: BTreeMap<String, f64>,
}

impl PerName {
    /// Average identified names, zero when none survives.
    pub(crate) fn identified(by_name: BTreeMap<String, f64>) -> Self {
        Self {
            average: by_name.values().sum::<f64>() / by_name.len().max(1) as f64,
            by_name,
        }
    }

    /// The common value of anonymous names.
    pub(crate) fn anonymous(value: f64) -> Self {
        Self {
            average: value,
            by_name: BTreeMap::new(),
        }
    }

    /// Store the values under `id::<name>` and return the average.
    pub(crate) fn publish(
        self,
        context: &mut MetricContext,
        id: &MetricId,
    ) -> finstack_quant_core::Result<f64> {
        for (name, value) in &self.by_name {
            context.insert_computed(MetricId::composite(id, &[name]), *value)?;
        }
        Ok(self.average)
    }
}
