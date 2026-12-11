//! Integration tests for this crate.
//!
//! Former top-level `tests/*.rs` binaries are modules of this one target
//! so the crate links once instead of once per file.

#[path = "audit_regressions.rs"]
mod audit_regressions;
/// Cashflow builder, schedule generation, amortization, and credit model tests.
#[path = "cashflows/builder/mod.rs"]
mod builder;
#[path = "performance/history.rs"]
mod ccm_history;
#[path = "coupon_spec_strictness.rs"]
mod coupon_spec_strictness;
mod e2e_invariants;
/// Shared tolerances for rates, factors, and amounts.
#[path = "cashflows/helpers.rs"]
mod helpers;
#[path = "performance/accrual.rs"]
mod performance_accrual;
#[path = "principal_credit_regressions.rs"]
mod principal_credit_regressions;
#[path = "production_fixing_roll.rs"]
mod production_fixing_roll;
/// JSON schema serialization roundtrip tests.
#[path = "cashflows/schema_roundtrip.rs"]
mod schema_roundtrip;
/// DSCR / target-coverage debt sculpting solver tests.
#[path = "cashflows/sculpting.rs"]
mod sculpting;
