//! Integration tests for this crate.
//!
//! Former top-level `tests/*.rs` binaries are modules of this one target
//! so the crate links once instead of once per file.

#[path = "support/dcf.rs"]
mod dcf;

#[path = "analysis_boundary_regressions.rs"]
mod analysis_boundary_regressions;
#[path = "analysis_corporate.rs"]
mod analysis_corporate;
#[path = "analysis_covenants.rs"]
mod analysis_covenants;
#[path = "analysis_ecl.rs"]
mod analysis_ecl;
#[path = "analysis_goal_seek.rs"]
mod analysis_goal_seek;
#[path = "analysis_monte_carlo.rs"]
mod analysis_monte_carlo;
#[path = "analysis_orchestrator.rs"]
mod analysis_orchestrator;
#[path = "analysis_scenario_set.rs"]
mod analysis_scenario_set;
#[path = "analysis_schema_contract.rs"]
mod analysis_schema_contract;
#[path = "analysis_sensitivity.rs"]
mod analysis_sensitivity;
#[path = "checks_all.rs"]
mod checks_all;
#[path = "extensions_all.rs"]
mod extensions_all;
#[path = "extensions_scorecards.rs"]
mod extensions_scorecards;
#[path = "forecast_all.rs"]
mod forecast_all;
#[path = "integration_all.rs"]
mod integration_all;
#[path = "mapped_borrower.rs"]
mod mapped_borrower;
#[path = "production_valuation_audit.rs"]
mod production_valuation_audit;

/// Monte Carlo over every node of the model, for tests that predate the
/// explicit metric list.
pub(crate) trait AllMetrics {
    fn evaluate_all_metrics(
        &mut self,
        model: &finstack_quant_statements::types::FinancialModelSpec,
        config: &finstack_quant_statements::evaluator::MonteCarloConfig,
    ) -> finstack_quant_statements::Result<finstack_quant_statements::evaluator::MonteCarloResults>;
}

impl AllMetrics for finstack_quant_statements::evaluator::Evaluator {
    fn evaluate_all_metrics(
        &mut self,
        model: &finstack_quant_statements::types::FinancialModelSpec,
        config: &finstack_quant_statements::evaluator::MonteCarloConfig,
    ) -> finstack_quant_statements::Result<finstack_quant_statements::evaluator::MonteCarloResults>
    {
        let config = finstack_quant_statements::evaluator::MonteCarloConfig {
            metrics: model.nodes.keys().map(ToString::to_string).collect(),
            ..config.clone()
        };
        self.evaluate_monte_carlo(model, &config, None)
    }
}
