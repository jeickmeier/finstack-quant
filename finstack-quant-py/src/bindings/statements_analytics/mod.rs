//! Python bindings for the `finstack-quant-statements-analytics` crate.
//!
//! Exposes financial statement analysis: sensitivity, variance, scenario sets,
//! backtesting, goal seek, introspection, DCF/LBO valuation, corporate
//! analysis pipeline, reports, check suites, comparable-company analysis,
//! ECL, the corkscrew and credit-scorecard extensions, and the roll-forward /
//! vintage / real-estate templates.

mod analysis;
mod capital_structure;
mod checks;
mod comps;
pub(crate) mod corkscrew;
mod covenants;
mod credit_context;
pub(crate) mod ecl;
mod lbo;
mod recovery_waterfall;
mod relative_value;
mod reports;
mod review;
mod scorecards;
mod scoring;
mod templates;
pub(crate) mod templates_real_estate;
pub(crate) mod valuation;

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the `statements_analytics` submodule on the parent module.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "statements_analytics")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics", "__module__"),
    )?;

    analysis::register(py, &m)?;
    lbo::register(&m)?;
    valuation::register(py, &m)?;
    checks::register(py, &m)?;
    capital_structure::register(py, &m)?;
    recovery_waterfall::register(py, &m)?;
    relative_value::register(py, &m)?;
    covenants::register(py, &m)?;
    credit_context::register(&m)?;
    reports::register(py, &m)?;
    review::register(&m)?;
    ecl::register(py, &m)?;
    comps::register(py, &m)?;
    scorecards::register(py, &m)?;
    scoring::register(&m)?;
    corkscrew::register(py, &m)?;
    templates::register(py, &m)?;
    templates_real_estate::register(py, &m)?;

    let all = PyList::new(
        py,
        [
            "AccountType",
            "BridgeChart",
            "BridgeStep",
            "CapitalStructureSummary",
            "CapitalStructureTranche",
            "CompanyMetrics",
            "CorkscrewAccount",
            "CorkscrewConfig",
            "CorkscrewExtension",
            "CorkscrewReport",
            "CorporateAnalysis",
            "CorporateValuationResult",
            "CovenantCushionRow",
            "CreditContextSpec",
            "CreditContextReport",
            "CreditMeasureRow",
            "evaluate_credit_context",
            "CreditScoringModel",
            "score_statement",
            "score_statement_series",
            "score_series_table",
            "CreditAssessment",
            "CreditAssessmentPoint",
            "CreditPolicy",
            "CreditScorecardExtension",
            "DependencyTracer",
            "DependencyTree",
            "DimensionScore",
            "EclBucket",
            "EclResult",
            "EquityBridge",
            "Explanation",
            "ExplanationStep",
            "Exposure",
            "ForecastMetrics",
            "FreeRentWindowSpec",
            "GoalSeekResult",
            "GoalSeekSpec",
            "LboCheckPolicies",
            "LeaseGrowthConvention",
            "LeaseSpec",
            "LeveragedTaxNodes",
            "ManagementFeeBase",
            "ManagementFeeSpec",
            "MaturityWallBucket",
            "PLSummaryReport",
            "ParameterSpec",
            "PeerFilter",
            "PeerSet",
            "PeerStats",
            "PropertyTemplateNodes",
            "QualitativeFlags",
            "RecoveryWaterfallReport",
            "RegressionResult",
            "RelativeValueCompany",
            "RelativeValueDimension",
            "RelativeValueMultiple",
            "RelativeValuePoint",
            "RelativeValueReport",
            "RelativeValueResult",
            "RenewalSpec",
            "RentRollOutputNodes",
            "RentStepSpec",
            "ScenarioDiff",
            "ScenarioResults",
            "ScenarioSet",
            "ScorecardConfig",
            "ScorecardReport",
            "ScoringDimension",
            "SensitivityConfig",
            "SensitivityResult",
            "Stage",
            "StageResult",
            "StagingConfig",
            "TerminalValueSpec",
            "ThreeStatementPolicy",
            "TornadoEntry",
            "ValuationDiscounts",
            "VarianceConfig",
            "VarianceReport",
            "VarianceRow",
            "ImpairedEclScenario",
            "WeightedImpairedEclResult",
            "compute_impaired_ecl_weighted",
            "ImpairedExposure",
            "RecoveryEvidence",
            "ImpairedEclResult",
            "compute_impaired_ecl",
            "CeclConfig",
            "CeclResult",
            "EclConfig",
            "EclScenario",
            "EclScenarioOutcome",
            "WeightedEclResult",
            "WorkingCapitalNodes",
            "add_leveraged_tax_schedule",
            "add_ncf_buildup",
            "add_noi_buildup",
            "add_property_operating_statement",
            "add_rent_roll",
            "add_roll_forward",
            "add_vintage_buildup",
            "add_working_capital_schedule",
            "backtest_forecast",
            "capital_structure_summary",
            "classify_stage",
            "compute_cecl",
            "compute_covenant_cushions",
            "covenant_bridge",
            "covenant_cushions_table",
            "compute_ecl",
            "compute_ecl_weighted",
            "compute_multiple",
            "credit_assessment",
            "credit_downside",
            "credit_downside_table",
            "credit_watchlist",
            "StatementCovenantSpec",
            "StatementCovenantAssessment",
            "StatementCovenantForecast",
            "assess_statement_covenants",
            "forecast_statement_covenants",
            "DcfInputs",
            "DcfOptions",
            "StatementValuationCut",
            "TerminalFcffBasis",
            "DcfProjection",
            "CorporateDcfRequest",
            "DcfSensitivityGridSpec",
            "DcfSensitivityGridResult",
            "DcfSensitivityEndpoint",
            "DcfSensitivityPair",
            "DcfShockReport",
            "evaluate_dcf_from_results",
            "dcf_sensitivity_grid",
            "dcf_sensitivity_on_results",
            "DcfDistributionResult",
            "evaluate_dcf_monte_carlo",
            "evaluate_dcf",
            "evaluate_dcf_scenarios",
            "DcfScenarioResults",
            "DcfGoalSeekSpec",
            "DcfGoalSeekResult",
            "dcf_goal_seek",
            "LboEarnings",
            "LboDebtFunding",
            "LboFunding",
            "LboRequest",
            "LboFundingResult",
            "LboExitBridge",
            "LboResult",
            "evaluate_lbo",
            "evaluate_scenario_set",
            "explain_formula",
            "financial_review",
            "financial_review_table",
            "financial_review_variance_table",
            "financial_review_flags_table",
            "generate_tornado_entries",
            "goal_seek",
            "internal_scorecard_template",
            "peer_stats",
            "percentile_rank",
            "pl_summary_report",
            "recovery_waterfall",
            "regression_fair_value",
            "relative_value_report",
            "render_check_report_text",
            "run_checks",
            "run_corporate_analysis",
            "run_credit_underwriting_checks",
            "run_sensitivity",
            "run_three_statement_checks",
            "run_variance",
            "scenario_diff",
            "score_relative_value",
            "variance_bridge",
            "WaccInputs",
            "wacc",
            "z_score",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
