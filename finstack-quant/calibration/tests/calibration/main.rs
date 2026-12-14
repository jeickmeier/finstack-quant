//! Integration tests for `finstack-quant-calibration`.

#[path = "../support/calibration.rs"]
mod cal_utils;

mod base_correlation;
mod bloomberg_accuracy;
mod bootstrap;
mod builder;
mod config;
mod diagnostics;
mod engine_smoke;
mod envelope;
mod explainability;
mod failure_modes;
mod hull_white_regressions;
mod inflation;
mod lmm;
mod market_quote;
mod parametric;
mod quote_schemas;
mod reference_envelopes;
mod report;
mod schema_parity;
mod serialization;
mod svi_surface;
mod swaption_vol;
mod term_structures;
mod tolerances;
mod validation;
mod xccy_basis;
