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

/// Primitive execution delta produced by initialization or rebalance.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeRebalanceResult {
    /// Newly resolved, immutable, priceable composite, serialized as its
    /// canonical instrument envelope.
    #[serde(with = "composite_envelope")]
    #[schemars(with = "InstrumentEnvelope")]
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
    let mut owned_defaults;
    let metric_defaults = if inherited_metric_defaults.is_empty() {
        &composite.metric_pricing_overrides
    } else {
        owned_defaults = composite.metric_pricing_overrides.clone();
        owned_defaults.apply_defaults(inherited_metric_defaults);
        &owned_defaults
    };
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
                visit_primitives(nested, quantity, metric_defaults, path, visit)?;
            }
            primitive => visit(primitive, quantity, metric_defaults, path)?,
        }
        let _ = path.pop();
    }
    Ok(())
}

pub(super) fn visit_primitives_leaves_first_while<'a>(
    composite: &'a CompositeInstrument,
    depth: usize,
    inherited_metric_defaults: &MetricPricingOverrides,
    visit: &mut impl FnMut(&'a InstrumentJson, &MetricPricingOverrides) -> Result<bool>,
) -> Result<bool> {
    if depth >= super::MAX_COMPOSITE_DEPTH {
        return Err(Error::Validation(
            "composite exceeds maximum nesting depth".into(),
        ));
    }
    let mut owned_defaults;
    let metric_defaults = if inherited_metric_defaults.is_empty() {
        &composite.metric_pricing_overrides
    } else {
        owned_defaults = composite.metric_pricing_overrides.clone();
        owned_defaults.apply_defaults(inherited_metric_defaults);
        &owned_defaults
    };
    let mut has_nested = false;
    for leg in &composite.spec.legs {
        match leg.instrument.as_ref() {
            InstrumentJson::Composite(_) => {
                has_nested = true;
            }
            primitive => {
                if !visit(primitive, metric_defaults)? {
                    return Ok(false);
                }
            }
        }
    }
    if has_nested {
        for leg in &composite.spec.legs {
            if let InstrumentJson::Composite(nested) = leg.instrument.as_ref()
                && !visit_primitives_leaves_first_while(nested, depth + 1, metric_defaults, visit)?
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

pub(super) fn aggregate_primitive_paths(
    reporting_currency: Currency,
    paths: Vec<PrimitiveExposure>,
) -> finstack_quant_core::Result<CompositeExposureReport> {
    let single_aggregate = |path: &PrimitiveExposure| -> Result<PrimitiveAggregate> {
        if !path.quantity.is_finite() {
            return Err(Error::Validation("non-finite composite quantity".into()));
        }
        if path.value.currency() != reporting_currency {
            return Err(Error::CurrencyMismatch {
                expected: reporting_currency,
                actual: path.value.currency(),
            });
        }
        let (net_measures, gross_measures) = if path.measures.is_empty() {
            (indexmap::IndexMap::new(), indexmap::IndexMap::new())
        } else {
            for (id, &value) in &path.measures {
                if !value.is_finite() {
                    return Err(Error::Validation(format!(
                        "non-finite composite measure for '{id}'"
                    )));
                }
            }
            let net_measures = path.measures.clone();
            let mut gross_measures = net_measures.clone();
            for value in gross_measures.values_mut() {
                *value = value.abs();
            }
            (net_measures, gross_measures)
        };
        Ok(PrimitiveAggregate {
            instrument_id: path.instrument_id.clone(),
            instrument_type: path.instrument_type.clone(),
            net_quantity: path.quantity,
            gross_quantity: path.quantity.abs(),
            net_value: path.value,
            gross_value: path.value.abs(),
            net_measures,
            gross_measures,
        })
    };

    let aggregates = if paths.is_empty() {
        Vec::new()
    } else if paths.len() == 1 {
        vec![single_aggregate(&paths[0])?]
    } else if paths
        .windows(2)
        .all(|w| w[0].instrument_id.as_str() < w[1].instrument_id.as_str())
    {
        let mut aggregates = Vec::with_capacity(paths.len());
        for path in &paths {
            aggregates.push(single_aggregate(path)?);
        }
        aggregates
    } else {
        let mut sorted: Vec<&PrimitiveExposure> = paths.iter().collect();
        sorted.sort_unstable_by(|a, b| a.instrument_id.as_str().cmp(b.instrument_id.as_str()));
        let mut aggregates = Vec::with_capacity(sorted.len());
        let mut start = 0;
        while start < sorted.len() {
            let id = sorted[start].instrument_id.as_str();
            let mut end = start + 1;
            while end < sorted.len() && sorted[end].instrument_id.as_str() == id {
                end += 1;
            }
            if end - start == 1 {
                aggregates.push(single_aggregate(sorted[start])?);
            } else {
                let first = sorted[start];
                aggregates.push(PrimitiveAggregate::from_paths(
                    first.instrument_id.clone(),
                    first.instrument_type.clone(),
                    reporting_currency,
                    sorted[start..end]
                        .iter()
                        .map(|path| (path.quantity, path.value, &path.measures)),
                )?);
            }
            start = end;
        }
        aggregates
    };
    Ok(CompositeExposureReport {
        reporting_currency,
        paths,
        aggregates,
    })
}
