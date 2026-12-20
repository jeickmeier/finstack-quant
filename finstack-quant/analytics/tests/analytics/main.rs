//! Integration tests for `finstack-quant-analytics`.

use finstack_quant_test_utils::assert::{matches_risk, matches_risk_abs};

mod audit_regressions;
mod correctness_regressions;
mod numerical_parity;
mod performance_smoke;
mod result_tables;
mod risk_inputs;
mod rolling_qualification;
mod schema_contract;
mod support;
