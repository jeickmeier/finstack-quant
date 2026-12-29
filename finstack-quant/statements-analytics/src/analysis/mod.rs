//! Analysis tools for financial statement models.
//!
//! This module provides tools for:
//!
//! - DCF corporate valuation and the orchestrated analysis pipeline
//! - Covenant forecasting, credit coverage metrics and the debt stack by seniority
//! - Scenario sets, sensitivity sweeps, and variance
//! - Dependency tracing and formula explanation ([`DependencyTracer`], [`explain_formula`])
//! - Formatted P&L summaries and credit assessment reports ([`PLSummaryReport`])
//! - Root-finding for target metric values ([`goal_seek()`])
//! - Forecast accuracy metrics ([`backtest_forecast`])
//! - Domain-level validation checks ([`three_statement_checks`] and the check types)
//! - Expected credit loss (IFRS 9 staging and CECL, per exposure)
//!
//! ## Where To Start
//!
//! - Use [`crate::analysis::CorporateAnalysisBuilder`] when you want one orchestrated pipeline
//!   that evaluates statements and optionally adds equity plus credit analysis.
//! - Use [`crate::analysis::evaluate_dcf`] for direct DCF valuation from a statement
//!   model.
//! - Use [`crate::analysis::ScenarioSet`] and [`crate::analysis::run_variance`] when comparing multiple
//!   operating cases.
//! - Use [`crate::analysis::forecast_statement_covenants`] and [`crate::analysis::evaluate_credit_context`] for lender-style
//!   compliance and coverage analysis.
//!
//! ## Conventions
//!
//! - Ratios such as DSCR, coverage, leverage, and valuation multiples are
//!   returned as plain scalars, so `2.0` means `2.0x`.
//! - Percentage-style inputs, such as WACC or growth assumptions, follow the
//!   crate-wide decimal convention: `0.10` means `10%`.
//! - Scenario overrides are deterministic full-period scalar overrides unless a
//!   lower-level API states otherwise.

pub(crate) mod valuation;

pub(crate) mod credit;

pub(crate) mod scenarios;

mod units;

mod checks;

pub(crate) mod ecl;

pub(crate) mod comps;

mod backtesting;
mod financial_review;
mod goal_seek;
mod introspection;
mod reports;

pub use backtesting::{ForecastMetrics, backtest_forecast};
pub use credit::capital_structure::{
    CapitalStructureAdjustment, CapitalStructureSummary, CapitalStructureSummaryConfig,
    CapitalStructureTranche, DebtInstrumentKind, DebtRateKind, DebtRateMix, MaturityWallBucket,
    capital_structure_summary,
};
pub use credit::covenant_bridge::{
    CovenantBridge, CovenantBridgePoint, CovenantBridgeSide, covenant_bridge,
};
pub use credit::credit_context::{
    CreditContextReport, CreditContextSpec, CreditMeasure, CreditMeasureCoverage, CreditMeasureRow,
    CreditMeasureValue, CreditReferenceValue, evaluate_credit_context,
};
pub use credit::downside::{
    CreditDownside, CreditDownsideSpec, DownsideConstraint, DownsideExposure, DownsideFacility,
    DownsidePath, DownsidePeriod, DownsidePeriodResult, DownsideScenario, FirstConstraint,
    credit_downside,
};
pub use credit::recovery_waterfall::{
    GroupClaim, GroupEntity, GroupPool, RecoveryCaseResult, RecoveryGroup, RecoveryTrancheClaim,
    RecoveryValuationCase, RecoveryWaterfallReport, RecoveryWaterfallSpec,
    RevolverDefaultDrawPolicy, TrancheRecovery, ValuationInput, recovery_waterfall,
};
pub use credit::scoring_bridge::{
    CreditScoringModel, score_series_table, score_statement, score_statement_series,
};
pub use credit::verified_covenants::{
    CovenantCushionBinding, CovenantCushionRow, StatementCovenantAssessment,
    StatementCovenantForecast, StatementCovenantPeriod, StatementCovenantSpec,
    assess_statement_covenants, compute_covenant_cushions, forecast_statement_covenants,
};
pub use credit::watchlist::{
    CreditWatchlistSpec, WatchReason, WatchStatus, WatchlistBorrower, WatchlistRow,
    credit_watchlist,
};
pub use financial_review::{
    FinancialObservation, FinancialPlan, FinancialQuarter, FinancialReview, FinancialReviewSpec,
    ReviewAdjustment, ReviewPeer, ReviewPeerExclusion, ReviewPeerReport, ReviewPeerScreen,
    ReviewPlanKind, ReviewTotals, ReviewVariance, SaleLine, SalesBridge, financial_review,
};
pub use goal_seek::{
    ExtremeKind, GoalSeekDriver, GoalSeekResult, GoalSeekSearch, GoalSeekSpec, GoalSeekTarget,
    goal_seek,
};
pub use introspection::{
    DependencyTracer, DependencyTree, Explanation, ExplanationStep, explain_formula,
    render_tree_ascii, render_tree_detailed,
};
pub use reports::{CreditAssessment, CreditAssessmentPoint, PLSummaryReport, credit_assessment};
pub use scenarios::scenario_set::{
    DcfScenarioResults, MarketRateShock, ScenarioDefinition, ScenarioDiff, ScenarioResults,
    ScenarioSet, evaluate_dcf_scenarios, evaluate_scenario_set, scenario_diff,
};
pub use scenarios::sensitivity::{generate_tornado_entries, run_sensitivity};
pub use scenarios::types::{
    ParameterSpec, PathShockMode, RateShockCurveKind, SensitivityConfig, SensitivityMode,
    SensitivityResult, SensitivityScenario, SensitivityTarget, TornadoEntry,
};
pub use scenarios::variance::{
    BridgeChart, BridgeStep, VarianceConfig, VarianceReport, VarianceRow, run_variance,
    variance_bridge,
};
pub use valuation::corporate::dcf::{evaluate_dcf, evaluate_dcf_from_results};
pub use valuation::corporate::goal_seek::{
    DcfDriver, DcfGoalSeekResult, DcfGoalSeekSpec, DcfTarget, dcf_goal_seek,
};
pub use valuation::corporate::path::{
    DcfDistributionResult, DcfPathQuantile, DcfPathValue, evaluate_dcf_monte_carlo,
};
pub use valuation::corporate::sensitivity::{
    DcfMultipleShocks, DcfRateShocks, DcfSensitivityEndpoint, DcfSensitivityGridResult,
    DcfSensitivityGridSpec, DcfSensitivityPair, DcfSensitivityShocks, DcfShockReport,
    DcfTerminalShocks, dcf_sensitivity_grid, dcf_sensitivity_on_results,
    evaluate_dcf_with_sensitivity,
};
pub use valuation::corporate::types::{
    CorporateDcfRequest, CorporateValuationResult, DEFAULT_UFCF_NODE, DcfInputs, DcfOptions,
    DcfPeriodRow, DcfProjection, StatementValuationCut, TerminalFcffBasis,
};
pub use valuation::corporate::wacc::{WaccInputs, wacc};
pub use valuation::lbo::{
    LboAcquisition, LboCheckPolicies, LboCheckSuite, LboDebtFunding, LboEarnings, LboEarningsBasis,
    LboExitBridge, LboFunding, LboFundingResult, LboQualification, LboRequest, LboResult,
    evaluate_lbo,
};
pub use valuation::orchestrator::{
    CorporateAnalysis, CorporateAnalysisBuilder, CorporateAnalysisOptions, CorporateCreditRequest,
    run_corporate_analysis,
};

pub use checks::consistency::growth_rate::GrowthRateConsistency;
pub use checks::consistency::tax_rate::EffectiveTaxRateCheck;
pub use checks::consistency::working_capital::WorkingCapitalConsistency;
pub use checks::credit::coverage::CoverageFloorCheck;
pub use checks::credit::fcf_sign::FcfSignCheck;
pub use checks::credit::leverage::LeverageRangeCheck;
pub use checks::credit::liquidity::LiquidityRunwayCheck;
pub use checks::credit::trend::{TrendCheck, TrendDirection};
pub use checks::policy::{CreditPolicy, STANDARD_ITEMS, ThreeStatementPolicy};
pub use checks::reconciliation::capex::CapexReconciliation;
pub use checks::reconciliation::depreciation::DepreciationReconciliation;
pub use checks::reconciliation::dividends::{DividendReconciliation, DividendsPayable};
pub use checks::reconciliation::interest::InterestExpenseReconciliation;
pub use checks::renderer::render_check_report_text;
pub use checks::suites::{credit_underwriting_checks, lbo_model_checks, three_statement_checks};

pub use ecl::cecl::{CeclConfig, CeclEngine, CeclMethodology, CeclResult, ReversionMethod};
pub use ecl::engine::{
    EclBucket, EclConfig, EclResult, EclScenarioMeasurement, EclScenarioOutcome, LgdType,
    MacroScenario, WeightedEclResult, compute_ecl_from_curve,
};
pub use ecl::recovery::{
    ImpairedEclMeasurement, ImpairedEclOutcome, ImpairedEclResult, ImpairedEclScenario,
    ImpairedExposure, RecoveryEvidence, WeightedImpairedEclResult, compute_impaired_ecl,
    compute_impaired_ecl_weighted,
};
pub use ecl::request::{
    EclScenario, classify_stage, compute_cecl, compute_ecl, compute_ecl_weighted,
};
pub use ecl::staging::{StageResult, StagingConfig, StagingTrigger};
pub use ecl::types::{Exposure, PdTermStructure, QualitativeFlags, RawPdCurve, Stage};

pub use comps::multiples::compute_multiple;
pub use comps::peer_set::{PeerFilter, PeerSet};
pub use comps::report::{
    CompositeExclusion, RelativeValueCompany, RelativeValueDimension, RelativeValueMultiple,
    RelativeValuePoint, RelativeValueReport, RelativeValueReportConfig, relative_value_report,
};
pub use comps::scoring::{
    DimensionExclusion, DimensionScore, MetricExtractor, RelativeValueResult, ScoreDirection,
    ScoringDimension, score_relative_value,
};
pub use comps::stats::{
    PeerStats, RegressionResult, peer_stats, percentile_rank, regression_fair_value, z_score,
};
pub use comps::types::{CompanyId, CompanyMetrics, Multiple, PeriodBasis};
