//! Pricer infrastructure: the core dispatch and registry types plus the
//! closed-world assembly.
//!
//! The dispatch types ([`InstrumentType`],
//! [`ModelKey`], [`PricerKey`],
//! [`Pricer`], [`PricerRegistry`],
//! [`PricingDispatch`], [`Family`])
//! are defined in `finstack_quant_valuations_core::pricer` and re-exported here.
//! This module adds what needs every instrument family: the
//! [`FAMILIES`] list, the [`STANDARD`]
//! umbrella family and its registries, and the JSON pricing entry points
//! ([`parse_boxed_instrument_from_json`],
//! [`price_instrument`] and friends).

pub use finstack_quant_valuations_core::pricer::*;

mod catalog;
mod json;
mod ladder;
mod standard;
#[cfg(test)]
mod tests;
mod var;

pub use catalog::{
    MetricCoordinate, MetricMetadata, list_models, list_models_grouped, list_standard_metrics,
    list_standard_metrics_grouped, metric_metadata, metrics_for_instrument,
};
pub use json::dispatch::{
    InstrumentEnvelopeInput, ParsedInstrument, PriceExtras, STANDARD_OPTION_GREEKS,
    instrument_envelope_from_spec, parse_boxed_instrument_from_json,
    parse_boxed_instruments_from_json, parse_instrument_from_json, parse_typed_instrument_json,
    price_instrument, price_metric_values, standard_option_greeks, validate_instrument_json,
};
pub use ladder::{RiskLadder, risk_ladder};
pub use standard::{FAMILIES, STANDARD};
pub use var::calculate_var;
