//! Integration tests for `finstack-quant-statements-analytics`.

#[path = "../support/dcf.rs"]
mod dcf;
#[path = "../support/statement_result.rs"]
mod test_support;

#[path = "../analysis/mod.rs"]
mod analysis;
mod analysis_boundary_regressions;
mod analysis_corporate;
mod analysis_covenants;
mod analysis_ecl;
mod analysis_goal_seek;
mod analysis_monte_carlo;
mod analysis_orchestrator;
mod analysis_scenario_set;
mod analysis_schema_contract;
mod analysis_sensitivity;
#[path = "../checks/mod.rs"]
mod checks;
mod credit_monitoring;
#[path = "../extensions/extensions_full_execution_tests.rs"]
mod extensions;
mod extensions_scorecards;
#[path = "../forecast/forecast_backtesting_tests.rs"]
mod forecast;
mod integration_all;
mod mapped_borrower;
mod production_valuation_audit;
