//! Integration tests for `finstack-quant-valuations`.

mod canonical_contracts;
mod cashflow_export_schema;
#[path = "../cashflows/mod.rs"]
mod cashflows;
#[path = "../core/mod.rs"]
mod core_framework;
mod default_attribute_consistency;
mod field_units;
#[path = "../golden/mod.rs"]
mod golden;
#[path = "../instruments/mod.rs"]
mod instruments;
#[path = "../integration/mod.rs"]
mod integration;
mod metric_request_contract;
#[path = "../metrics/mod.rs"]
mod metrics;
#[path = "../performance/context_bump.rs"]
mod performance_context_bump;
mod phase2_strictness;
#[path = "../pins/mod.rs"]
mod pins;
mod production_audit;
mod production_barrier_ndf_audit;
mod production_inflation_audit;
mod production_risk_audit;
mod production_simm_sensitivity_audit;
mod production_simplicity_regressions;
mod registry_snapshot;
#[path = "../sanity_invariants/mod.rs"]
mod sanity_invariants;
mod schema_audit;

mod payment_boundaries;
