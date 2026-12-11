//! Schema registry for the statements-analytics crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_statements_analytics_schemas` binary writes one JSON Schema per
//! entry, and the WASM package generates its TypeScript declarations from
//! them. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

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
        "https://finstack_quant.dev/schemas/statements/1/financial_model_spec.schema.json",
    ),
    ExternalSchemaDefinition::new::<InstrumentJson>(
        "InstrumentJson",
        "https://finstack_quant.dev/schemas/common/1/instrument_json.schema.json",
    ),
    ExternalSchemaDefinition::new::<NormalizationConfig>(
        "NormalizationConfig",
        "https://finstack_quant.dev/schemas/statements/1/normalization_config.schema.json",
    ),
    ExternalSchemaDefinition::new::<StatementResult>(
        "StatementResult",
        "https://finstack_quant.dev/schemas/statements/1/statement_result.schema.json",
    ),
    ExternalSchemaDefinition::new::<ValuationResult>(
        "ValuationResult",
        "https://finstack_quant.dev/schemas/results/1/valuation_result.schema.json",
    ),
];

/// Replace embedded statement-model, statement-result, instrument and
/// valuation-result definitions with references to their published artifacts.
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

use crate::{
    analysis::BridgeChart, analysis::CapexReconciliation, analysis::CapitalStructureSummary,
    analysis::CapitalStructureSummaryConfig, analysis::CeclConfig, analysis::CeclResult,
    analysis::CorporateAnalysis, analysis::CorporateAnalysisOptions, analysis::CorporateDcfRequest,
    analysis::CovenantCushionBinding, analysis::CovenantCushionRow, analysis::CoverageFloorCheck,
    analysis::CreditAssessment, analysis::CreditAssessmentConfig, analysis::CreditContextReport,
    analysis::CreditContextSpec, analysis::CreditScoringModel, analysis::DcfDistributionResult,
    analysis::DcfInputs, analysis::DcfOptions, analysis::DcfProjection,
    analysis::DcfSensitivityGridResult, analysis::DcfSensitivityGridSpec,
    analysis::DcfSensitivityShocks, analysis::DcfShockReport, analysis::DependencyTree,
    analysis::DepreciationReconciliation, analysis::DividendReconciliation, analysis::EclConfig,
    analysis::EclScenario, analysis::EclScenarioOutcome, analysis::EffectiveTaxRateCheck,
    analysis::Explanation, analysis::Exposure, analysis::FcfSignCheck, analysis::ForecastMetrics,
    analysis::GoalSeekResult, analysis::GoalSeekSpec, analysis::GrowthRateConsistency,
    analysis::ImpairedEclResult, analysis::ImpairedEclScenario, analysis::ImpairedExposure,
    analysis::InterestExpenseReconciliation, analysis::LboDebtFunding, analysis::LboEarnings,
    analysis::LboExitBridge, analysis::LboFunding, analysis::LboFundingResult,
    analysis::LboRequest, analysis::LboResult, analysis::LeverageRangeCheck,
    analysis::LiquidityRunwayCheck, analysis::PeerFilter, analysis::PeerSet, analysis::PeerStats,
    analysis::RatingPdMap, analysis::RecoveryEvidence, analysis::RecoveryWaterfallReport,
    analysis::RecoveryWaterfallSpec, analysis::RegressionResult, analysis::RelativeValueReport,
    analysis::RelativeValueReportConfig, analysis::RelativeValueResult, analysis::ScenarioDiff,
    analysis::ScenarioResults, analysis::ScenarioSet, analysis::ScoringDimension,
    analysis::SensitivityResult, analysis::StageResult, analysis::StagingConfig,
    analysis::StatementCovenantAssessment, analysis::StatementCovenantForecast,
    analysis::StatementCovenantSpec, analysis::StatementScoringMapping,
    analysis::StatementValuationCut, analysis::TerminalFcffBasis, analysis::TornadoEntry,
    analysis::TrendCheck, analysis::VarianceConfig, analysis::WaccInputs,
    analysis::WeightedEclResult, analysis::WeightedImpairedEclResult,
    analysis::WorkingCapitalConsistency, extensions::CorkscrewConfig, extensions::CorkscrewReport,
    extensions::ScorecardConfig, extensions::ScorecardReport,
    templates::cash_tax::LeveragedTaxNodes, templates::cash_tax::LeveragedTaxSpec,
    templates::real_estate::LeaseSpec, templates::real_estate::ManagementFeeSpec,
    templates::real_estate::PropertyTemplateNodes, templates::working_capital::WorkingCapitalNodes,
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
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CapexReconciliation,
        "statements_analytics",
        "capex_reconciliation",
        Component,
        "Verifies that cash-flow-statement capex equals the sum of PP&E additions and intangible additions."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CapitalStructureSummary,
        "statements_analytics",
        "capital_structure_summary",
        Output,
        "Debt stack by seniority at one period: leverage and coverage through each payment class, and the maturity wall."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CapitalStructureSummaryConfig,
        "statements_analytics",
        "capital_structure_summary_config",
        Input,
        "Reporting period and statement nodes for a capital structure summary."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CeclConfig,
        "statements_analytics",
        "cecl_config",
        Input,
        "Configuration for CECL (US GAAP ASC 326) calculation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CeclResult,
        "statements_analytics",
        "cecl_result",
        Output,
        "CECL result for a single exposure."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CorkscrewConfig,
        "statements_analytics",
        "corkscrew_config",
        Input,
        "Configuration for corkscrew analysis."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CorkscrewReport,
        "statements_analytics",
        "corkscrew_report",
        Output,
        "Report produced by `CorkscrewExtension::execute`."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CorporateAnalysis,
        "statements_analytics",
        "corporate_analysis",
        Output,
        "Unified analysis result combining statement, equity, and credit perspectives."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CorporateAnalysisOptions,
        "statements_analytics",
        "corporate_analysis_options",
        Input,
        "Optional dated DCF, borrowing-scoped credit requests, and financial checks for one statement run."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CoverageFloorCheck,
        "statements_analytics",
        "coverage_floor_check",
        Component,
        "Flags periods where a coverage ratio (e.g."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CreditContextSpec,
        "statements_analytics",
        "credit_context_spec",
        Input,
        "Explicit same-run borrowing, ratio selections and reference valuations."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CreditContextReport,
        "statements_analytics",
        "credit_context_report",
        Output,
        "Borrower credit observations and available minima on selected periods."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CreditScoringModel,
        "statements_analytics",
        "credit_scoring_model",
        Input,
        "Elected statistical credit model and any matching market-equity observation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StatementScoringMapping,
        "statements_analytics",
        "statement_scoring_mapping",
        Input,
        "Monetary statement stock and LTM flow sources for a canonical credit score."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CreditAssessmentConfig,
        "statements_analytics",
        "credit_assessment_config",
        Input,
        "Explicit statement node bindings for credit assessment ratios and liquidity."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CreditAssessment,
        "statements_analytics",
        "credit_assessment",
        Component,
        "Structured credit assessment: gross/net leverage, total/cash/EBITDA-less-CapEx coverage, FCF/Debt, free cash flow, and liquidity plus a per-period trend series."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CorporateDcfRequest,
        "statements_analytics",
        "corporate_dcf_request",
        Input,
        "Named cash-flow and terminal assumptions on an explicit statement valuation cut."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StatementValuationCut,
        "statements_analytics",
        "statement_valuation_cut",
        Component,
        "Effective valuation and information dates and a reporting currency."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfProjection,
        "statements_analytics",
        "dcf_projection",
        Input,
        "Authored terminal horizon, cash-flow basis and optional forward remainder."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        TerminalFcffBasis,
        "statements_analytics",
        "terminal_fcff_basis",
        Component,
        "Explicit annual cash flow or the complete additive trailing forecast."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfShockReport,
        "statements_analytics",
        "dcf_shock_report",
        Output,
        "Ranked DCF sensitivity pairs preserving unavailable endpoints."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityShocks,
        "statements_analytics",
        "dcf_sensitivity_shocks",
        Input,
        "Independent WACC and terminal value assumption shocks."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityGridSpec,
        "statements_analytics",
        "dcf_sensitivity_grid_spec",
        Input,
        "Ordered WACC and terminal parameter axes."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfSensitivityGridResult,
        "statements_analytics",
        "dcf_sensitivity_grid_result",
        Output,
        "Rectangular enterprise-value results and unavailable endpoints."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfDistributionResult,
        "statements_analytics",
        "dcf_distribution_result",
        Output,
        "Coherent repriced Monte Carlo enterprise and equity values by path and quantile."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboRequest,
        "statements_analytics",
        "lbo_request",
        Input,
        "Acquisition and exit dates, recognized funding and projected exit assumptions."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboResult,
        "statements_analytics",
        "lbo_result",
        Output,
        "Reconciled sources and uses and qualified sponsor returns."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboEarnings,
        "statements_analytics",
        "lbo_earnings",
        Component,
        "Matched earnings basis and purchase or exit multiple."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboDebtFunding,
        "statements_analytics",
        "lbo_debt_funding",
        Component,
        "Actual closing proceeds and contractual opening face."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboFunding,
        "statements_analytics",
        "lbo_funding",
        Component,
        "Dated closing cash sources and uses."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboFundingResult,
        "statements_analytics",
        "lbo_funding_result",
        Component,
        "Reconciled funding gap and identified debt proportions."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LboExitBridge,
        "statements_analytics",
        "lbo_exit_bridge",
        Component,
        "Signed exit equity and available sized and funded returns."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfInputs,
        "statements_analytics",
        "dcf_inputs",
        Input,
        "Headline DCF assumptions: decimal WACC, terminal value, unlevered free cash flow node and optional net-debt override."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DcfOptions,
        "statements_analytics",
        "dcf_options",
        Input,
        "Optional configuration for DCF valuation beyond the core WACC/terminal parameters."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DependencyTree,
        "statements_analytics",
        "dependency_tree",
        Component,
        "Hierarchical dependency tree structure."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DepreciationReconciliation,
        "statements_analytics",
        "depreciation_reconciliation",
        Component,
        "Verifies PP&E(t) = PP&E(t−1) + Capex(t) − D&A(t) − Disposals(t)."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        DividendReconciliation,
        "statements_analytics",
        "dividend_reconciliation",
        Component,
        "Verifies that dividends on the cash flow statement equal the dividends charged against equity."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        EclConfig,
        "statements_analytics",
        "ecl_config",
        Input,
        "Configuration for ECL calculation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        EffectiveTaxRateCheck,
        "statements_analytics",
        "effective_tax_rate_check",
        Component,
        "Verifies that the effective tax rate (tax expense / pretax income) falls within an expected range."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        Explanation,
        "statements_analytics",
        "explanation",
        Component,
        "Detailed explanation of a node's calculation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        Exposure,
        "statements_analytics",
        "exposure",
        Component,
        "A single credit exposure for ECL computation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        FcfSignCheck,
        "statements_analytics",
        "fcf_sign_check",
        Component,
        "Tracks consecutive periods of negative free cash flow and flags at configurable thresholds."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ForecastMetrics,
        "statements_analytics",
        "forecast_metrics",
        Component,
        "Forecast accuracy metrics."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        GoalSeekResult,
        "statements_analytics",
        "goal_seek_result",
        Output,
        "Outcome of a `goal_seek` solve."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        GoalSeekSpec,
        "statements_analytics",
        "goal_seek_spec",
        Input,
        "Driver (single cell, forecast path, or parallel rate curve shift), target (cell or horizon min/max), tolerances, and search bounds of a `goal_seek` solve."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        GrowthRateConsistency,
        "statements_analytics",
        "growth_rate_consistency",
        Component,
        "Flags line items whose period-over-period growth exceeds configurable upper / lower bounds."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        InterestExpenseReconciliation,
        "statements_analytics",
        "interest_expense_reconciliation",
        Component,
        "Reconciles interest expense against debt balances or the capital-structure interest schedule."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StatementCovenantForecast,
        "statements_analytics",
        "statement_covenant_forecast",
        Output,
        "Qualified forecast, breach evidence and per-period coverage."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StatementCovenantAssessment,
        "statements_analytics",
        "statement_covenant_assessment",
        Output,
        "Effective covenant terms and available evidence by dated period."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StatementCovenantSpec,
        "statements_analytics",
        "statement_covenant_spec",
        Input,
        "Named covenants, result periods, publication cutoff and units."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CovenantCushionBinding,
        "statements_analytics",
        "covenant_cushion_binding",
        Input,
        "Statement node identifiers supplying a covenant's numerator and denominator for cushion and cure sizing."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        CovenantCushionRow,
        "statements_analytics",
        "covenant_cushion_row",
        Output,
        "Per-period covenant headroom, EBITDA cushion, equity cure required, and debt paydown required."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallSpec,
        "statements_analytics",
        "recovery_waterfall_spec",
        Input,
        "Enterprise-value and EBITDA-multiple recovery waterfall specification with revolver draw, admin cost, and market price assumptions."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallReport,
        "statements_analytics",
        "recovery_waterfall_report",
        Output,
        "Absolute-priority tranche recovery waterfall across valuation cases with fulcrum detection and market-implied creation multiples."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ImpairedEclResult,
        "statements_analytics",
        "impaired_ecl_result",
        Output,
        "Signed recovery shortfall and nonnegative credit-impaired allowance."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RecoveryEvidence,
        "statements_analytics",
        "recovery_evidence",
        Input,
        "Sourced expected recovery and dated receipt."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ImpairedExposure,
        "statements_analytics",
        "impaired_exposure",
        Input,
        "Sourced carrying exposure, qualified report date, original effective rate and clock."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WeightedImpairedEclResult,
        "statements_analytics",
        "weighted_impaired_ecl_result",
        Output,
        "Weighted impairment and dated recovery scenario contributions."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ImpairedEclScenario,
        "statements_analytics",
        "impaired_ecl_scenario",
        Input,
        "Exact scenario probability and its scoped dated expected recovery."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LeaseSpec,
        "statements_analytics",
        "lease_spec",
        Input,
        "Richer lease spec for rent roll generation: - rent steps (explicit bumps) - arbitrary free-rent windows - optional renewal with downtime + probability"
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LeverageRangeCheck,
        "statements_analytics",
        "leverage_range_check",
        Component,
        "Flags periods where Debt / TTM EBITDA falls outside configurable warning and error ranges."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LiquidityRunwayCheck,
        "statements_analytics",
        "liquidity_runway_check",
        Component,
        "Estimates the liquidity runway in months and flags periods that fall below configurable warning and error thresholds."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ManagementFeeSpec,
        "statements_analytics",
        "management_fee_spec",
        Input,
        "Management fee specification."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        PeerFilter,
        "statements_analytics",
        "peer_filter",
        Component,
        "Criteria for filtering companies into a peer set."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        PeerSet,
        "statements_analytics",
        "peer_set",
        Component,
        "A set of comparable companies with their metrics."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        PeerStats,
        "statements_analytics",
        "peer_stats",
        Output,
        "Descriptive statistics for a peer set metric."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        PropertyTemplateNodes,
        "statements_analytics",
        "property_template_nodes",
        Output,
        "Standard node ids for a full property operating statement template."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RatingPdMap,
        "statements_analytics",
        "rating_pd_map",
        Component,
        "Rating-keyed map of cumulative PD curves."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RegressionResult,
        "statements_analytics",
        "regression_result",
        Output,
        "OLS regression result for fair-value estimation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RelativeValueReport,
        "statements_analytics",
        "relative_value_report",
        Output,
        "Comps table, peer statistics, regression scatter and composite rich/cheap score of a subject against its filtered peers."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RelativeValueReportConfig,
        "statements_analytics",
        "relative_value_report_config",
        Input,
        "Peer filter, period basis, scoring dimensions and multiple columns for a relative value report."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        RelativeValueResult,
        "statements_analytics",
        "relative_value_result",
        Output,
        "Composite relative value result."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScenarioDiff,
        "statements_analytics",
        "scenario_diff",
        Component,
        "Variance-style diff between two evaluated scenarios."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScenarioResults,
        "statements_analytics",
        "scenario_results",
        Component,
        "Evaluated results for all scenarios in a `ScenarioSet`."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScenarioSet,
        "statements_analytics",
        "scenario_set",
        Component,
        "Registry of named scenarios built on top of a base model."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScorecardConfig,
        "statements_analytics",
        "scorecard_config",
        Input,
        "Configuration for credit scorecard analysis."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScorecardReport,
        "statements_analytics",
        "scorecard_report",
        Output,
        "Report produced by `CreditScorecardExtension::execute`."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        ScoringDimension,
        "statements_analytics",
        "scoring_dimension",
        Component,
        "Configuration for a single rich/cheap scoring dimension."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        SensitivityResult,
        "statements_analytics",
        "sensitivity_result",
        Output,
        "Results of sensitivity analysis."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StageResult,
        "statements_analytics",
        "stage_result",
        Output,
        "IFRS 9 stage classification with its ordered trigger audit trail."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        StagingConfig,
        "statements_analytics",
        "staging_config",
        Input,
        "Configuration for IFRS 9 stage classification."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        TornadoEntry,
        "statements_analytics",
        "tornado_entry",
        Output,
        "Downside and upside metric impacts for one sensitivity parameter."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        TrendCheck,
        "statements_analytics",
        "trend_check",
        Component,
        "Flags a metric that has been deteriorating for `lookback_periods` consecutive periods."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        VarianceConfig,
        "statements_analytics",
        "variance_config",
        Input,
        "Configuration for variance analysis between two `StatementResult`."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WaccInputs,
        "statements_analytics",
        "wacc_inputs",
        Input,
        "Capital-structure inputs of a weighted-average cost of capital calculation."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        EclScenario,
        "statements_analytics",
        "ecl_scenario",
        Input,
        "Named cumulative-PD and LGD assumptions with an exact scenario probability."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        EclScenarioOutcome,
        "statements_analytics",
        "ecl_scenario_outcome",
        Output,
        "A scenario weight and its measured or unavailable allowance."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WeightedEclResult,
        "statements_analytics",
        "weighted_ecl_result",
        Output,
        "Probability-weighted ECL across macro scenarios with the per-scenario audit trail."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WorkingCapitalConsistency,
        "statements_analytics",
        "working_capital_consistency",
        Component,
        "Verifies that the change in working capital on the cash flow statement equals the negative delta of net working capital on the balance sheet."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WorkingCapitalSpec,
        "statements_analytics",
        "working_capital_spec",
        Input,
        "DSO, DIO, and DPO driver configuration for generating a working-capital and delta-NWC schedule."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        WorkingCapitalNodes,
        "statements_analytics",
        "working_capital_nodes",
        Output,
        "Generated node identifiers for a working-capital schedule."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LeveragedTaxSpec,
        "statements_analytics",
        "leveraged_tax_spec",
        Input,
        "IRC 163(j) interest-limitation and NOL carryforward cash-tax schedule configuration."
    )
    .with_packager(package_schema),
    finstack_quant_core::schema_artifact!(
        LeveragedTaxNodes,
        "statements_analytics",
        "leveraged_tax_nodes",
        Output,
        "Generated node identifiers for a leveraged cash-tax schedule."
    )
    .with_packager(package_schema),
];
