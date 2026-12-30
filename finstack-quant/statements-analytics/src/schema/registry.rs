//! The statements-analytics schema registry and its external definitions.

use finstack_quant_core::Result;
use finstack_quant_core::schema::{
    ExternalSchemaDefinition, SchemaArtifact, externalize_schema_definitions,
};
use finstack_quant_statements::adjustments::NormalizationConfig;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::results::ValuationResult;
use serde_json::Value;

/// Published contracts from other crates that statements-analytics roots embed.
const EXTERNAL_DEFINITIONS: &[ExternalSchemaDefinition] = &[
    ExternalSchemaDefinition::new::<FinancialModelSpec>(
        "FinancialModelSpec",
        finstack_quant_statements::statements_schema_id!("financial_model_spec.schema.json"),
    ),
    ExternalSchemaDefinition::new::<InstrumentJson>(
        "InstrumentJson",
        "https://finstack_quant.dev/schemas/common/1/instrument_json.schema.json",
    ),
    ExternalSchemaDefinition::new::<NormalizationConfig>(
        "NormalizationConfig",
        finstack_quant_statements::statements_schema_id!("normalization_config.schema.json"),
    ),
    ExternalSchemaDefinition::new::<StatementResult>(
        "StatementResult",
        finstack_quant_statements::statements_schema_id!("statement_result.schema.json"),
    ),
    ExternalSchemaDefinition::new::<ValuationResult>(
        "ValuationResult",
        "https://finstack_quant.dev/schemas/results/1/valuation_result.schema.json",
    ),
];

/// Replace embedded statements, instruments and valuation results with
/// references resolvable by the workspace schema registry.
///
/// Model definitions such as the recovery waterfall result stay embedded
/// because the workspace schema registry does not expose the models domain.
///
/// # Arguments
///
/// * `schema` - Generated statements-analytics schema to repoint in place.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if a replaced definition
/// is not assertion-equivalent to the published artifact.
pub fn package_schema(schema: &mut Value) -> Result<()> {
    externalize_schema_definitions(schema, EXTERNAL_DEFINITIONS)
}

use crate::analysis::{
    CovenantBridge, CreditDownside, CreditDownsideSpec, CreditWatchlistSpec, WatchlistRow,
};
use crate::{
    analysis::BridgeChart, analysis::CapitalStructureSummary,
    analysis::CapitalStructureSummaryConfig, analysis::CeclConfig, analysis::CeclResult,
    analysis::CorporateAnalysis, analysis::CorporateAnalysisOptions, analysis::CorporateDcfRequest,
    analysis::CovenantCushionBinding, analysis::CovenantCushionRow, analysis::CreditAssessment,
    analysis::CreditContextReport, analysis::CreditContextSpec, analysis::CreditScoringModel,
    analysis::DcfDistributionResult, analysis::DcfGoalSeekResult, analysis::DcfGoalSeekSpec,
    analysis::DcfInputs, analysis::DcfOptions, analysis::DcfProjection,
    analysis::DcfScenarioResults, analysis::DcfSensitivityGridResult,
    analysis::DcfSensitivityGridSpec, analysis::DcfSensitivityShocks, analysis::DcfShockReport,
    analysis::DependencyTree, analysis::EclConfig, analysis::EclScenario,
    analysis::EclScenarioOutcome, analysis::Explanation, analysis::Exposure,
    analysis::FinancialReview, analysis::FinancialReviewSpec, analysis::ForecastMetrics,
    analysis::GoalSeekResult, analysis::GoalSeekSpec, analysis::ImpairedEclResult,
    analysis::ImpairedEclScenario, analysis::ImpairedExposure, analysis::LboDebtFunding,
    analysis::LboEarnings, analysis::LboExitBridge, analysis::LboFunding,
    analysis::LboFundingResult, analysis::LboRequest, analysis::LboResult, analysis::PeerFilter,
    analysis::PeerSet, analysis::PeerStats, analysis::RecoveryEvidence,
    analysis::RecoveryWaterfallReport, analysis::RecoveryWaterfallSpec, analysis::RegressionResult,
    analysis::RelativeValueReport, analysis::RelativeValueReportConfig,
    analysis::RelativeValueResult, analysis::ScenarioDiff, analysis::ScenarioResults,
    analysis::ScenarioSet, analysis::ScoreSeries, analysis::ScoringDimension,
    analysis::SensitivityResult, analysis::StageResult, analysis::StagingConfig,
    analysis::StatementCovenantAssessment, analysis::StatementCovenantForecast,
    analysis::StatementCovenantSpec, analysis::StatementValuationCut, analysis::TerminalFcffBasis,
    analysis::TornadoEntry, analysis::VarianceConfig, analysis::WaccInputs,
    analysis::WeightedEclResult, analysis::WeightedImpairedEclResult, extensions::CorkscrewConfig,
    extensions::CorkscrewReport, extensions::ScorecardConfig, extensions::ScorecardReport,
    extensions::ScorecardTemplate, templates::cash_tax::LeveragedTaxNodes,
    templates::cash_tax::LeveragedTaxSpec, templates::real_estate::LeaseSpec,
    templates::real_estate::ManagementFeeSpec, templates::real_estate::PropertyTemplateNodes,
    templates::working_capital::WorkingCapitalNodes,
    templates::working_capital::WorkingCapitalSpec,
};

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        BridgeChart,
        "statements_analytics",
        "bridge_chart",
        Component,
        "Bridge chart for a single target metric and period."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::bridge_chart_examples),
    finstack_quant_core::schema_artifact!(
        CapitalStructureSummary,
        "statements_analytics",
        "capital_structure_summary",
        Output,
        "Debt stack by seniority at one period: leverage and coverage through each payment class, and the maturity wall."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::capital_structure_summary_examples),
    finstack_quant_core::schema_artifact!(
        CapitalStructureSummaryConfig,
        "statements_analytics",
        "capital_structure_summary_config",
        Input,
        "Reporting period and statement nodes for a capital structure summary."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::capital_structure_summary_config_examples),
    finstack_quant_core::schema_artifact!(
        CeclConfig,
        "statements_analytics",
        "cecl_config",
        Input,
        "Configuration for CECL (US GAAP ASC 326) calculation."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::cecl_config_examples),
    finstack_quant_core::schema_artifact!(
        CeclResult,
        "statements_analytics",
        "cecl_result",
        Output,
        "CECL result for a single exposure."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::cecl_result_examples),
    finstack_quant_core::schema_artifact!(
        CorkscrewConfig,
        "statements_analytics",
        "corkscrew_config",
        Input,
        "Configuration for corkscrew analysis."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::corkscrew_config_examples),
    finstack_quant_core::schema_artifact!(
        CorkscrewReport,
        "statements_analytics",
        "corkscrew_report",
        Output,
        "Report produced by `CorkscrewExtension::execute`."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::corkscrew_report_examples),
    finstack_quant_core::schema_artifact!(
        CorporateAnalysis,
        "statements_analytics",
        "corporate_analysis",
        Output,
        "Unified analysis result combining statement, equity, and credit perspectives."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::corporate_analysis_examples),
    finstack_quant_core::schema_artifact!(
        CorporateAnalysisOptions,
        "statements_analytics",
        "corporate_analysis_options",
        Input,
        "Optional dated DCF, borrowing-scoped credit requests, and financial checks for one statement run."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::corporate_analysis_options_examples),
    finstack_quant_core::schema_artifact!(
        CreditContextSpec,
        "statements_analytics",
        "credit_context_spec",
        Input,
        "Explicit same-run borrowing, ratio selections and reference valuations."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_context_spec_examples),
    finstack_quant_core::schema_artifact!(
        CreditContextReport,
        "statements_analytics",
        "credit_context_report",
        Output,
        "Borrower credit observations and available minima on selected periods."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_context_report_examples),
    finstack_quant_core::schema_artifact!(
        CreditDownsideSpec,
        "statements_analytics",
        "credit_downside_spec",
        Input,
        "One borrower, disjoint facility exposures and three dated statement paths."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_downside_spec_examples),
    finstack_quant_core::schema_artifact!(
        CreditDownside,
        "statements_analytics",
        "credit_downside",
        Output,
        "Funding gaps, leverage boundaries, physical losses and priority recoveries by scenario."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_downside_examples),
    finstack_quant_core::schema_artifact!(
        CreditScoringModel,
        "statements_analytics",
        "credit_scoring_model",
        Input,
        "Elected statistical credit model and any matching market-equity observation."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_scoring_model_examples),
    finstack_quant_core::schema_artifact!(
        ScoreSeries,
        "statements_analytics",
        "score_series",
        Output,
        "Fiscal periods and their native credit scores in request order."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::score_series_examples),
    finstack_quant_core::schema_artifact!(
        CreditAssessment,
        "statements_analytics",
        "credit_assessment",
        Component,
        "Structured credit assessment: gross/net leverage, total/cash/EBITDA-less-CapEx coverage, FCF/Debt, free cash flow, and liquidity plus a per-period trend series."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::credit_assessment_examples),
    finstack_quant_core::schema_artifact!(
        CorporateDcfRequest,
        "statements_analytics",
        "corporate_dcf_request",
        Input,
        "Named cash-flow and terminal assumptions on an explicit statement valuation cut."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::corporate_dcf_request_examples),
    finstack_quant_core::schema_artifact!(
        StatementValuationCut,
        "statements_analytics",
        "statement_valuation_cut",
        Component,
        "Effective valuation and information dates and a reporting currency."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::statement_valuation_cut_examples),
    finstack_quant_core::schema_artifact!(
        DcfProjection,
        "statements_analytics",
        "dcf_projection",
        Input,
        "Authored terminal horizon, cash-flow basis and optional forward remainder."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_projection_examples),
    finstack_quant_core::schema_artifact!(
        TerminalFcffBasis,
        "statements_analytics",
        "terminal_fcff_basis",
        Component,
        "Explicit annual cash flow or the complete additive trailing forecast."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::terminal_fcff_basis_examples),
    finstack_quant_core::schema_artifact!(
        DcfShockReport,
        "statements_analytics",
        "dcf_shock_report",
        Output,
        "Ranked DCF sensitivity pairs preserving unavailable endpoints."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_shock_report_examples),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityShocks,
        "statements_analytics",
        "dcf_sensitivity_shocks",
        Input,
        "Independent WACC and terminal value assumption shocks."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_sensitivity_shocks_examples),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityGridSpec,
        "statements_analytics",
        "dcf_sensitivity_grid_spec",
        Input,
        "Ordered WACC and terminal parameter axes."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_sensitivity_grid_spec_examples),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityGridResult,
        "statements_analytics",
        "dcf_sensitivity_grid_result",
        Output,
        "Rectangular enterprise-value results and unavailable endpoints."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_sensitivity_grid_result_examples),
    finstack_quant_core::schema_artifact!(
        DcfDistributionResult,
        "statements_analytics",
        "dcf_distribution_result",
        Output,
        "Coherent repriced Monte Carlo enterprise and equity values by path and quantile."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_distribution_result_examples),
    finstack_quant_core::schema_artifact!(
        DcfGoalSeekSpec,
        "statements_analytics",
        "dcf_goal_seek_spec",
        Input,
        "DCF input to solve, target output, tolerances and optional search range of a `dcf_goal_seek` solve."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_goal_seek_spec_examples),
    finstack_quant_core::schema_artifact!(
        DcfGoalSeekResult,
        "statements_analytics",
        "dcf_goal_seek_result",
        Output,
        "Solved DCF input with the achieved output and the full valuation at that input."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_goal_seek_result_examples),
    finstack_quant_core::schema_artifact!(
        DcfScenarioResults,
        "statements_analytics",
        "dcf_scenario_results",
        Output,
        "Corporate DCF valuation of every scenario in a `ScenarioSet`, keyed by scenario name."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_scenario_results_examples),
    finstack_quant_core::schema_artifact!(
        LboRequest,
        "statements_analytics",
        "lbo_request",
        Input,
        "Acquisition and exit dates, recognized funding and projected exit assumptions."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_request_examples),
    finstack_quant_core::schema_artifact!(
        LboResult,
        "statements_analytics",
        "lbo_result",
        Output,
        "Reconciled sources and uses and qualified sponsor returns."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_result_examples),
    finstack_quant_core::schema_artifact!(
        LboEarnings,
        "statements_analytics",
        "lbo_earnings",
        Component,
        "Matched earnings basis and purchase or exit multiple."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_earnings_examples),
    finstack_quant_core::schema_artifact!(
        LboDebtFunding,
        "statements_analytics",
        "lbo_debt_funding",
        Component,
        "Actual closing proceeds and contractual opening face."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_debt_funding_examples),
    finstack_quant_core::schema_artifact!(
        LboFunding,
        "statements_analytics",
        "lbo_funding",
        Component,
        "Dated closing cash sources and uses."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_funding_examples),
    finstack_quant_core::schema_artifact!(
        LboFundingResult,
        "statements_analytics",
        "lbo_funding_result",
        Component,
        "Reconciled funding gap and identified debt proportions."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_funding_result_examples),
    finstack_quant_core::schema_artifact!(
        LboExitBridge,
        "statements_analytics",
        "lbo_exit_bridge",
        Component,
        "Signed exit equity and available sized and funded returns."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::lbo_exit_bridge_examples),
    finstack_quant_core::schema_artifact!(
        DcfInputs,
        "statements_analytics",
        "dcf_inputs",
        Input,
        "Headline DCF assumptions: decimal WACC, terminal value, unlevered free cash flow node and optional net-debt override."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_inputs_examples),
    finstack_quant_core::schema_artifact!(
        DcfOptions,
        "statements_analytics",
        "dcf_options",
        Input,
        "Optional configuration for DCF valuation beyond the core WACC/terminal parameters."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::dcf_options_examples),
    finstack_quant_core::schema_artifact!(
        DependencyTree,
        "statements_analytics",
        "dependency_tree",
        Component,
        "Hierarchical dependency tree structure."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::dependency_tree_examples),
    finstack_quant_core::schema_artifact!(
        EclConfig,
        "statements_analytics",
        "ecl_config",
        Input,
        "Configuration for ECL calculation."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::ecl_config_examples),
    finstack_quant_core::schema_artifact!(
        Explanation,
        "statements_analytics",
        "explanation",
        Component,
        "Detailed explanation of a node's calculation."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::explanation_examples),
    finstack_quant_core::schema_artifact!(
        Exposure,
        "statements_analytics",
        "exposure",
        Component,
        "A single credit exposure for ECL computation."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::exposure_examples),
    finstack_quant_core::schema_artifact!(
        FinancialReview,
        "statements_analytics",
        "financial_review",
        Output,
        "Dated borrower financial spread, normalized earnings and variance evidence."
    )
    .with_packager(package_schema)
    .with_examples(super::review::financial_review_examples),
    finstack_quant_core::schema_artifact!(
        FinancialReviewSpec,
        "statements_analytics",
        "financial_review_spec",
        Input,
        "Borrower quarterly revisions, budgets, forecasts and peer comparisons."
    )
    .with_packager(package_schema)
    .with_examples(super::review::financial_review_spec_examples),
    finstack_quant_core::schema_artifact!(
        ForecastMetrics,
        "statements_analytics",
        "forecast_metrics",
        Component,
        "Forecast accuracy metrics."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::forecast_metrics_examples),
    finstack_quant_core::schema_artifact!(
        GoalSeekResult,
        "statements_analytics",
        "goal_seek_result",
        Output,
        "Outcome of a `goal_seek` solve."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::goal_seek_result_examples),
    finstack_quant_core::schema_artifact!(
        GoalSeekSpec,
        "statements_analytics",
        "goal_seek_spec",
        Input,
        "Driver (single cell, forecast path, or parallel rate curve shift), target (cell or horizon min/max), tolerances, and search bounds of a `goal_seek` solve."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::goal_seek_spec_examples),
    finstack_quant_core::schema_artifact!(
        StatementCovenantForecast,
        "statements_analytics",
        "statement_covenant_forecast",
        Output,
        "Qualified forecast, breach evidence and per-period coverage."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::statement_covenant_forecast_examples),
    finstack_quant_core::schema_artifact!(
        StatementCovenantAssessment,
        "statements_analytics",
        "statement_covenant_assessment",
        Output,
        "Effective covenant terms and available evidence by dated period."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::statement_covenant_assessment_examples),
    finstack_quant_core::schema_artifact!(
        StatementCovenantSpec,
        "statements_analytics",
        "statement_covenant_spec",
        Input,
        "Named covenants, result periods, publication cutoff and units."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::statement_covenant_spec_examples),
    finstack_quant_core::schema_artifact!(
        CovenantBridge,
        "statements_analytics",
        "covenant_bridge",
        Output,
        "One covenant ratio on two dates or filing vintages, split into numerator, denominator and interaction effects."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::covenant_bridge_examples),
    finstack_quant_core::schema_artifact!(
        CreditWatchlistSpec,
        "statements_analytics",
        "credit_watchlist_spec",
        Input,
        "Borrower reviews and covenant tests at one date with the caller's follow-up thresholds."
    )
    .with_packager(package_schema)
    .with_examples(super::review::credit_watchlist_spec_examples),
    finstack_quant_core::schema_artifact!(
        WatchlistRow,
        "statements_analytics",
        "watchlist_row",
        Output,
        "One borrower's follow-up rank with every reason behind it."
    )
    .with_packager(package_schema)
    .with_examples(super::review::watchlist_row_examples),
    finstack_quant_core::schema_artifact!(
        CovenantCushionBinding,
        "statements_analytics",
        "covenant_cushion_binding",
        Input,
        "Statement node identifiers supplying a covenant's numerator and denominator for cushion and cure sizing."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::covenant_cushion_binding_examples),
    finstack_quant_core::schema_artifact!(
        CovenantCushionRow,
        "statements_analytics",
        "covenant_cushion_row",
        Output,
        "Per-period covenant headroom, EBITDA cushion, equity cure required, and debt paydown required."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::covenant_cushion_row_examples),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallSpec,
        "statements_analytics",
        "recovery_waterfall_spec",
        Input,
        "Enterprise-value and EBITDA-multiple recovery waterfall specification with revolver draw, admin cost, and market price assumptions."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::recovery_waterfall_spec_examples),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallReport,
        "statements_analytics",
        "recovery_waterfall_report",
        Output,
        "Absolute-priority tranche recovery waterfall across valuation cases with fulcrum detection and market-implied creation multiples."
    )
    .with_packager(package_schema)
    .with_examples(super::credit::recovery_waterfall_report_examples),
    finstack_quant_core::schema_artifact!(
        ImpairedEclResult,
        "statements_analytics",
        "impaired_ecl_result",
        Output,
        "Signed recovery shortfall and nonnegative credit-impaired allowance."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::impaired_ecl_result_examples),
    finstack_quant_core::schema_artifact!(
        RecoveryEvidence,
        "statements_analytics",
        "recovery_evidence",
        Input,
        "Sourced expected recovery and dated receipt."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::recovery_evidence_examples),
    finstack_quant_core::schema_artifact!(
        ImpairedExposure,
        "statements_analytics",
        "impaired_exposure",
        Input,
        "Sourced carrying exposure, qualified report date, original effective rate and clock."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::impaired_exposure_examples),
    finstack_quant_core::schema_artifact!(
        WeightedImpairedEclResult,
        "statements_analytics",
        "weighted_impaired_ecl_result",
        Output,
        "Weighted impairment and dated recovery scenario contributions."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::weighted_impaired_ecl_result_examples),
    finstack_quant_core::schema_artifact!(
        ImpairedEclScenario,
        "statements_analytics",
        "impaired_ecl_scenario",
        Input,
        "Exact scenario probability and its scoped dated expected recovery."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::impaired_ecl_scenario_examples),
    finstack_quant_core::schema_artifact!(
        LeaseSpec,
        "statements_analytics",
        "lease_spec",
        Input,
        "Richer lease spec for rent roll generation: - rent steps (explicit bumps) - arbitrary free-rent windows - optional renewal with downtime + probability"
    )
    .with_packager(package_schema)
    .with_examples(super::templates::lease_spec_examples),
    finstack_quant_core::schema_artifact!(
        ManagementFeeSpec,
        "statements_analytics",
        "management_fee_spec",
        Input,
        "Management fee specification."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::management_fee_spec_examples),
    finstack_quant_core::schema_artifact!(
        PeerFilter,
        "statements_analytics",
        "peer_filter",
        Component,
        "Criteria for filtering companies into a peer set."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::peer_filter_examples),
    finstack_quant_core::schema_artifact!(
        PeerSet,
        "statements_analytics",
        "peer_set",
        Component,
        "A set of comparable companies with their metrics."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::peer_set_examples),
    finstack_quant_core::schema_artifact!(
        PeerStats,
        "statements_analytics",
        "peer_stats",
        Output,
        "Descriptive statistics for a peer set metric."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::peer_stats_examples),
    finstack_quant_core::schema_artifact!(
        PropertyTemplateNodes,
        "statements_analytics",
        "property_template_nodes",
        Output,
        "Standard node ids for a full property operating statement template."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::property_template_nodes_examples),
    finstack_quant_core::schema_artifact!(
        RegressionResult,
        "statements_analytics",
        "regression_result",
        Output,
        "OLS regression result for fair-value estimation."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::regression_result_examples),
    finstack_quant_core::schema_artifact!(
        RelativeValueReport,
        "statements_analytics",
        "relative_value_report",
        Output,
        "Comps table, peer statistics, regression scatter and composite rich/cheap score of a subject against its filtered peers."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::relative_value_report_examples),
    finstack_quant_core::schema_artifact!(
        RelativeValueReportConfig,
        "statements_analytics",
        "relative_value_report_config",
        Input,
        "Peer filter, period basis, scoring dimensions and multiple columns for a relative value report."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::relative_value_report_config_examples),
    finstack_quant_core::schema_artifact!(
        RelativeValueResult,
        "statements_analytics",
        "relative_value_result",
        Output,
        "Composite relative value result."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::relative_value_result_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioDiff,
        "statements_analytics",
        "scenario_diff",
        Component,
        "Variance-style diff between two evaluated scenarios."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scenario_diff_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioResults,
        "statements_analytics",
        "scenario_results",
        Component,
        "Evaluated results for all scenarios in a `ScenarioSet`."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scenario_results_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioSet,
        "statements_analytics",
        "scenario_set",
        Component,
        "Registry of named scenarios built on top of a base model."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scenario_set_examples),
    finstack_quant_core::schema_artifact!(
        ScorecardConfig,
        "statements_analytics",
        "scorecard_config",
        Input,
        "A scorecard template applied to one borrower and period."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scorecard_config_examples),
    finstack_quant_core::schema_artifact!(
        ScorecardReport,
        "statements_analytics",
        "scorecard_report",
        Output,
        "Internal credit score with its groups, factors and adjustments."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scorecard_report_examples),
    finstack_quant_core::schema_artifact!(
        ScorecardTemplate,
        "statements_analytics",
        "scorecard_template",
        Input,
        "Versioned method for an internal credit score."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::scorecard_template_examples),
    finstack_quant_core::schema_artifact!(
        ScoringDimension,
        "statements_analytics",
        "scoring_dimension",
        Component,
        "Configuration for a single rich/cheap scoring dimension."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::scoring_dimension_examples),
    finstack_quant_core::schema_artifact!(
        SensitivityResult,
        "statements_analytics",
        "sensitivity_result",
        Output,
        "Results of sensitivity analysis."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::sensitivity_result_examples),
    finstack_quant_core::schema_artifact!(
        StageResult,
        "statements_analytics",
        "stage_result",
        Output,
        "IFRS 9 stage classification with its ordered trigger audit trail."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::stage_result_examples),
    finstack_quant_core::schema_artifact!(
        StagingConfig,
        "statements_analytics",
        "staging_config",
        Input,
        "Configuration for IFRS 9 stage classification."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::staging_config_examples),
    finstack_quant_core::schema_artifact!(
        TornadoEntry,
        "statements_analytics",
        "tornado_entry",
        Output,
        "Downside and upside metric impacts for one sensitivity parameter."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::tornado_entry_examples),
    finstack_quant_core::schema_artifact!(
        VarianceConfig,
        "statements_analytics",
        "variance_config",
        Input,
        "Configuration for variance analysis between two `StatementResult`."
    )
    .with_packager(package_schema)
    .with_examples(super::analysis::variance_config_examples),
    finstack_quant_core::schema_artifact!(
        WaccInputs,
        "statements_analytics",
        "wacc_inputs",
        Input,
        "Capital-structure inputs of a weighted-average cost of capital calculation."
    )
    .with_packager(package_schema)
    .with_examples(super::valuation::wacc_inputs_examples),
    finstack_quant_core::schema_artifact!(
        EclScenario,
        "statements_analytics",
        "ecl_scenario",
        Input,
        "Named cumulative-PD and LGD assumptions with an exact scenario probability."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::ecl_scenario_examples),
    finstack_quant_core::schema_artifact!(
        EclScenarioOutcome,
        "statements_analytics",
        "ecl_scenario_outcome",
        Output,
        "A scenario weight and its measured or unavailable allowance."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::ecl_scenario_outcome_examples),
    finstack_quant_core::schema_artifact!(
        WeightedEclResult,
        "statements_analytics",
        "weighted_ecl_result",
        Output,
        "Probability-weighted ECL across macro scenarios with the per-scenario audit trail."
    )
    .with_packager(package_schema)
    .with_examples(super::ecl::weighted_ecl_result_examples),
    finstack_quant_core::schema_artifact!(
        WorkingCapitalSpec,
        "statements_analytics",
        "working_capital_spec",
        Input,
        "DSO, DIO, and DPO driver configuration for generating a working-capital and delta-NWC schedule."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::working_capital_spec_examples),
    finstack_quant_core::schema_artifact!(
        WorkingCapitalNodes,
        "statements_analytics",
        "working_capital_nodes",
        Output,
        "Generated node identifiers for a working-capital schedule."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::working_capital_nodes_examples),
    finstack_quant_core::schema_artifact!(
        LeveragedTaxSpec,
        "statements_analytics",
        "leveraged_tax_spec",
        Input,
        "IRC 163(j) interest-limitation and NOL carryforward cash-tax schedule configuration."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::leveraged_tax_spec_examples),
    finstack_quant_core::schema_artifact!(
        LeveragedTaxNodes,
        "statements_analytics",
        "leveraged_tax_nodes",
        Output,
        "Generated node identifiers for a leveraged cash-tax schedule."
    )
    .with_packager(package_schema)
    .with_examples(super::templates::leveraged_tax_nodes_examples),
];
