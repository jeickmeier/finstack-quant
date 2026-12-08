//! Integration tests for this crate.
//!
//! Former top-level `tests/*.rs` binaries are modules of this one target
//! so the crate links once instead of once per file.

#[path = "audit_regressions.rs"]
mod audit_regressions;
#[path = "correctness_regressions.rs"]
mod correctness_regressions;
#[path = "performance_smoke.rs"]
mod performance_smoke;
#[path = "result_tables.rs"]
mod result_tables;
#[cfg(feature = "json-schema")]
#[path = "schema_contract.rs"]
mod schema_contract;
#[path = "support.rs"]
mod support;
