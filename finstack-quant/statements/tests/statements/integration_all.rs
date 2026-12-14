//! Integration tests for statements components.
//!
//! Registered by the single integration-test target in `main.rs`.

#[path = "../integration/dated_cashflow_export_tests.rs"]
mod dated_cashflow_export_tests;

#[path = "../integration/money_integration_tests.rs"]
mod money_integration_tests;

#[path = "../integration/period_flows.rs"]
mod period_flows;

#[path = "../integration/term_loan_integration_tests.rs"]
mod term_loan_integration_tests;
