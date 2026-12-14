//! Integration tests for `finstack-quant-valuations-structured-credit`: one target so the crate links once.

#[path = "../support/mod.rs"]
mod support;

#[path = "../asset_backed_facility/mod.rs"]
mod asset_backed_facility;
#[path = "../cmo/mod.rs"]
mod cmo;
mod production_structured_audit;
mod production_structured_metrics_audit;
mod production_waterfall_audit;
#[path = "../structured_credit/mod.rs"]
mod structured_credit;
