//! Execution, exposure, and valuation reporting types for composites.

use super::instrument::CompositeInstrument;
use crate::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use crate::instruments::pricing_overrides::MetricPricingOverrides;
use crate::results::composite::{CompositeExposureReport, PrimitiveAggregate, PrimitiveExposure};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Primitive execution delta produced by initialization or rebalance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CompositeTrade {
    /// Primitive instrument identifier.
    pub instrument_id: InstrumentId,
    /// Canonical primitive instrument type discriminator.
    pub instrument_type: String,
    /// Signed change in primitive quantity.
    pub quantity_delta: f64,
}

/// Result of resolving a new composite holdings state.
///
/// On the wire, `instrument` is the canonical `finstack_quant.instrument/1`
/// envelope, so it can be passed straight back to any composite or pricing
/// entry point that takes an instrument envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CompositeRebalanceResult {
    /// Newly resolved, immutable, priceable composite, serialized as its
    /// canonical instrument envelope.
    #[serde(with = "composite_envelope")]
    #[cfg_attr(feature = "json-schema", schemars(with = "InstrumentEnvelope"))]
    pub instrument: CompositeInstrument,
    /// Net primitive execution deltas required to reach the new state.
    pub trades: Vec<CompositeTrade>,
}

impl CompositeRebalanceResult {
    /// Export primitive establishment or rebalance deltas in trade order.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table rejects its columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        trades_to_table(&self.trades)
    }
}

impl CompositeInstrument {
    /// Export frozen primitive quantity changes as a table.
    ///
    /// # Arguments
    ///
    /// * `previous` - Prior resolved composite used as the quantity baseline.
    ///   Without a baseline, the rows represent establishment trades.
    ///
    /// # Errors
    ///
    /// Returns an error when either resolved state is invalid, primitive
    /// definitions conflict, or the export table rejects its columns.
    pub fn execution_trades_table(&self, previous: Option<&Self>) -> Result<TableEnvelope> {
        trades_to_table(&self.execution_trades(previous)?)
    }
}

fn trades_to_table(rows: &[CompositeTrade]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "instrument_id",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.instrument_id.to_string()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "instrument_type",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.instrument_type.clone()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "quantity_delta",
                TableColumnData::NullableFloat64(
                    rows.iter().map(|row| Some(row.quantity_delta)).collect(),
                ),
            ),
        ],
        Default::default(),
    )
}

/// Serde adapter writing a [`CompositeInstrument`] as its canonical
/// instrument envelope and reading it back through the validating loader.
mod composite_envelope {
    use super::CompositeInstrument;
    use crate::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(
        instrument: &CompositeInstrument,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        InstrumentEnvelope::new(InstrumentJson::from(instrument.clone())).serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<CompositeInstrument, D::Error> {
        let envelope = InstrumentEnvelope::deserialize(deserializer)?;
        envelope
            .instrument
            .validate_for_pricing()
            .map_err(serde::de::Error::custom)?;
        CompositeInstrument::try_from(envelope.instrument).map_err(serde::de::Error::custom)
    }
}

/// Visit the same holdings, in the same order, for eligibility, basis and
/// valuation. Keep the definition borrowed until a live exposure needs it.
pub(super) fn visit_primitives<'a>(
    composite: &'a CompositeInstrument,
    multiplier: f64,
    inherited_metric_defaults: &MetricPricingOverrides,
    path: &mut Vec<&'a str>,
    visit: &mut impl FnMut(&'a InstrumentJson, f64, &MetricPricingOverrides, &[&str]) -> Result<()>,
) -> Result<()> {
    // Eligibility may be queried before pricing validates the resolution.
    if path.len() > super::MAX_COMPOSITE_DEPTH {
        return Err(Error::Validation(
            "composite exceeds maximum nesting depth".into(),
        ));
    }
    let mut metric_defaults = composite.metric_pricing_overrides.clone();
    metric_defaults.apply_defaults(inherited_metric_defaults);
    for (leg, state) in composite
        .spec
        .legs
        .iter()
        .zip(&composite.state.resolved_legs)
    {
        path.push(leg.instrument_id.as_str());
        let quantity = multiplier * state.quantity;
        match leg.instrument.as_ref() {
            InstrumentJson::Composite(nested) => {
                visit_primitives(nested, quantity, &metric_defaults, path, visit)?;
            }
            primitive => visit(primitive, quantity, &metric_defaults, path)?,
        }
        let _ = path.pop();
    }
    Ok(())
}

pub(super) fn aggregate_primitive_paths(
    reporting_currency: Currency,
    paths: Vec<PrimitiveExposure>,
) -> finstack_quant_core::Result<CompositeExposureReport> {
    let mut groups = BTreeMap::<&str, Vec<&PrimitiveExposure>>::new();
    for path in &paths {
        groups
            .entry(path.instrument_id.as_str())
            .or_default()
            .push(path);
    }
    let aggregates = groups
        .into_values()
        .map(|group| {
            let first = group[0];
            PrimitiveAggregate::from_paths(
                first.instrument_id.clone(),
                first.instrument_type.clone(),
                reporting_currency,
                group
                    .into_iter()
                    .map(|path| (path.quantity, path.value, &path.measures)),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(CompositeExposureReport {
        reporting_currency,
        paths,
        aggregates,
    })
}
