//! Integration tests for `finstack-quant-cashflows`.

mod audit_regressions;
/// Cashflow builder, schedule generation, amortization, and credit model tests.
mod builder;
#[path = "../performance/history.rs"]
mod ccm_history;
mod coupon_grid;
mod coupon_spec_strictness;
mod decimal_range;
#[path = "../e2e_invariants/mod.rs"]
mod e2e_invariants;
/// Shared tolerances for rates, factors, and amounts.
mod helpers;
mod installments;
mod overnight_method;
#[path = "../performance/accrual.rs"]
mod performance_accrual;
mod principal_credit_regressions;
mod production_fixing_roll;
mod provider;
/// JSON schema serialization roundtrip tests.
mod schema_roundtrip;
/// DSCR / target-coverage debt sculpting solver tests.
mod sculpting;
