// Host-only TypeScript for the published package, appended to wasm-bindgen's
// pkg/finstack_quant_wasm.d.ts by the `typescript_custom_section` in src/lib.rs.
// It holds what no Rust export declares: the schema-generated types (imported
// so `unchecked_*_type` attributes can name them, and re-exported at the
// package root) and the JavaScript-side shapes the bindings accept or return
// (`JsonInput`, `NumericArray`, `FinstackError`, ...). Paths are relative to
// pkg/, which sits beside src/ and types/.

// --- JSON contract types (generated from the Rust JSON Schemas) ---
//
// Every Rust data type that crosses the boundary (spec, config, result) is
// typed by the TypeScript generated from its JSON Schema under
// `types/generated/<crate>/`, and re-exported here under its Rust type name.
// Hand-written declarations below are limited to host-only shapes: wasm-bindgen
// handle classes and namespaces, error objects, argument aliases, and the few
// results whose JavaScript form differs from the JSON wire (typed arrays,
// numeric non-finite values).
//
// Map key order: results keyed by an identifier (position, entity, node or
// period ids) are plain objects. JavaScript enumerates integer-like keys
// ("0".."4294967294") in ascending numeric order before all other keys, so a
// map keyed by ids such as "10" and "2" iterates differently from the Rust
// `IndexMap` insertion order that Python dicts preserve. Keyed lookup is
// unaffected; take ordering from the corresponding input (for example
// `spec.positions`) when it matters.
import type * as generated from '../types/generated/index.js';
import type {
  CalibrationEnvelope,
  CalibrationResultEnvelope,
  CalibrationValidationReport,
  StrictLoadDiagnostic,
} from '../types/generated/calibration/index.js';
import type {
  HazardCalibrationRecipe,
  InflationExpectedRelease,
  InflationObservation,
  InflationSeries,
  MarketDataHierarchy,
  MarketScalar,
  OvernightProjection,
  PeriodPlan,
  RateCalibrationRecipe,
  RatingLevel,
  RatingScaleEntry,
  SabrParameterData,
  ScheduleSpec,
  ScorecardScale,
} from '../types/generated/core/index.js';
import type {
  DrawdownEpisode,
  LookbackSample,
  CorrelationResult,
  PerformancePanel,
  PeriodicReturn,
} from '../types/generated/analytics/index.js';
import type { CovenantReport } from '../types/generated/covenants/index.js';
import type {
  CrossSectionalOp,
  PairwiseOp,
  PanelOperation,
  PanelTransformColumn,
  PanelTransformResult,
  PanelTransformSpec,
  TimeSeriesOp,
} from '../types/generated/features/index.js';
import type {
  ClearingStatus,
  CollateralAssetClass,
  ConcentrationBreach,
  CorrelationScenario,
  CsaSpec,
  DrcPosition,
  DrcSector,
  DrcSeniority,
  EadResult,
  EligibleCollateralSchedule,
  ExcessCollateral,
  ExposureDiagnostics,
  ExposureProfile,
  FrtbRiskClass,
  FrtbSbaResult,
  FrtbSensitivities as FrtbSensitivitiesWire,
  FundingConfig,
  Haircut01,
  ImCollateralResult,
  ImDecayProfile,
  ImMethodology,
  ImParameters,
  ImProfile,
  ImProjectionSpec,
  ImResult,
  MarginCall,
  MarginCallType,
  MarginConstants,
  MarginFundingCost,
  MarginFundingSpread,
  MarginTenor,
  MarginUtilization,
  MvaResult,
  NettingSetId,
  OtcMarginSpec,
  SaCcrNettingSetConfig,
  SaCcrTrade,
  SimmCreditClassification,
  SimmCurvatureSensitivity,
  SimmSensitivitiesJson,
  VmParameters,
  VmResult,
  XvaResult,
} from '../types/generated/margin/index.js';
import type {
  BumpSizeConfig,
  FactorContribution,
  FactorCovarianceMatrix,
  FactorDefinition,
  FactorModelConfig,
  FactorType,
  PositionEsContribution,
  PositionFactorContribution,
  PositionRiskDecomposition,
  PositionRiskRequest,
  PositionVarContribution,
  RiskDecomposition,
  RiskMeasure,
  SensitivityMatrixJson,
} from '../types/generated/factor/index.js';
import type {
  SabrCalibrationOutcome,
  BsGreeks,
  ExchangeOfferAnalysis,
  ForwardGreeks,
  ImpactEstimate,
  LeverageImpact,
  LmeAnalysis,
  LvarBangiaScalar,
  MoneyEstimate,
  CaptureRequest,
  DistributionSummary,
  PathRequest,
  TreeWindow,
  IvControls,
  OptionCalculation,
  OptionCalculationResult,
  OptionModel,
  SviParams,
  TrancheLossStatistics,
  VolatilityConvention,
} from '../types/generated/models/index.js';
import type {
  BorrowingBaseReport,
  CompositeExposureReport,
  CompositeHistoryRow,
  CompositeRebalanceResult,
  CompositeTrade,
  CurrencyLadder,
  ListedProductCoverage,
  MetricFieldUnit,
  MetricMetadata,
  OasResult,
  PoolReportFieldUnits,
  ScenarioTableFieldUnits,
  SimulationFieldUnits,
  EquityMetricsFieldUnits,
  StandardDealFamily,
  TrancheSolveFieldUnits,
  PrimitiveAggregate,
  PrimitiveExposure,
  ResultsMeta,
  ScenarioCell,
  ScenarioTable,
  TrancheCashflows,
  TrancheMetrics,
  ValidationReport,
} from '../types/generated/valuations/index.js';
import type {
  AttributionInputs,
  AttributionOptions,
  AttributionSpec,
  AttributionResultEnvelope,
  PnlAttribution,
  PnlBucketShare,
} from '../types/generated/attribution/index.js';
import type {
  CheckCategory,
  CheckFinding,
  CheckReport,
  CheckResult,
  CheckSeverity,
  CheckSummary,
  Materiality,
  StatementResult,
} from '../types/generated/statements/index.js';
import type {
  CreditAssessment,
  DependencyTree,
  DimensionScore,
  GoalSeekResult,
  PeerStats,
  RegressionResult,
  RelativeValueResult,
  ScenarioResults,
  SensitivityResult,
  TornadoEntry,
  VarianceReport,
} from '../types/generated/statements_analytics/index.js';
import type {
  AggregatedMetric,
  MetricSeriesEntry,
  BrinsonPeriodResult,
  CarinoLinkedAttribution,
  CreditVolReport,
  DurationCellTable,
  Entity,
  ExcessReturnResult,
  FactorAssignmentReport,
  FactorBrinsonResult,
  FactorPnlProfile,
  FiAttributionConfig,
  FiAttributionResult,
  FiCarinoLinkedResult,
  FiPositionSnapshot,
  FiQuote,
  FiQuoteLeg,
  ReportingBasis,
  GirrQuoteDelta,
  GirrQuoteTarget,
  GridAttributionResult,
  GridCarinoLinkedResult,
  LinkedReturn,
  MaterializationReport,
  NettingSetMargin,
  PortfolioAttribution,
  PortfolioCashflows,
  PortfolioMarginResult,
  PortfolioMetrics,
  PortfolioPrimitiveExposureReport,
  PositionChange,
  PositionMetrics,
  PositionSpec,
  ReconciliationReport,
  ScenarioPnlBatchItem,
  StressPnl,
  StressResult,
  TradeSpec,
  WeightAllocationResult,
  WeightAllocationSpec,
  WhatIfResult,
} from '../types/generated/portfolio/index.js';
import type {
  ApplicationEnvelope,
  ApplicationReport,
  AttributionFactor,
  Compounding,
  CurveKind,
  HierarchyTarget,
  HorizonResult,
  HorizonSummary,
  OperationSpec,
  RateBindingSpec,
  RollForwardReport,
  ScenarioChangeManifest,
  ScenarioSpec,
  TemplateMetadata,
  TenorMatchMode,
  TimeRollMode,
  Warning,
} from '../types/generated/scenarios/index.js';

type PartialCalibrationStepFields<T, K extends PropertyKey> = T extends unknown
  ? Omit<T, K> & Partial<Pick<T, Extract<K, keyof T>>>
  : never;

type CalibrationStepOutputDefaultKind =
  | 'discount'
  | 'forward'
  | 'hazard'
  | 'inflation'
  | 'parametric'
  | 'svi_surface'
  | 'swaption_vol'
  | 'vol_surface'
  | 'xccy_basis';

/** Kind-tagged authoring parameters with optional output identifiers and model defaults. */
export type CalibrationStepInput =
  | PartialCalibrationStepFields<
      Extract<generated.calibration.StepParams, { kind: CalibrationStepOutputDefaultKind }>,
      'curve_id' | 'vol_surface_id' | 'seniority' | 'model'
    >
  | Exclude<generated.calibration.StepParams, { kind: CalibrationStepOutputDefaultKind }>;

export type {
  CalibrationEnvelope,
  CalibrationResultEnvelope,
  CalibrationValidationReport,
  StrictLoadDiagnostic,
};
export type {
  CalibrationPlan,
  CalibrationReport,
  CalibrationResult,
  CalibrationStep,
  CdsTrancheQuote,
  CdsUpfrontParams,
  InflationQuote,
  MarketDatum,
  PriorMarketObject,
  StepParams,
  XccyQuote,
} from '../types/generated/calibration/index.js';
/**
 * Payload of a `MarketDatum` tagged `kind: "fx_spot"` (Rust `FxSpotDatum`); twin of Python `calibration.FxSpotDatum`.
 */
export type FxSpotDatum = Omit<
  Extract<generated.calibration.MarketDatum, { kind: 'fx_spot' }>,
  'kind'
>;
/**
 * Payload of a `MarketDatum` tagged `kind: "price"` (Rust `PriceDatum`); twin of Python `calibration.PriceDatum`.
 */
export type PriceDatum = Omit<
  Extract<generated.calibration.MarketDatum, { kind: 'price' }>,
  'kind'
>;
/**
 * Payload of a `MarketDatum` tagged `kind: "collateral"` (Rust `CollateralEntry`); twin of Python `calibration.CollateralEntry`.
 */
export type CollateralEntry = Omit<
  Extract<generated.calibration.MarketDatum, { kind: 'collateral' }>,
  'kind'
>;
export type {
  InflationExpectedRelease,
  InflationObservation,
  InflationSeries,
  MarketDataHierarchy,
  MarketScalar,
  OvernightProjection,
  PeriodPlan,
  ScheduleSpec,
  ScorecardScale,
};
export type { Period, RatingLevel, RatingScaleEntry } from '../types/generated/core/index.js';
export type {
  DrawdownEpisode,
  LookbackSample,
  CorrelationResult,
  PerformancePanel,
  PeriodicReturn,
};
export type { CovenantReport };
export type {
  AdfSpec,
  AdfTest,
  ArchLmSpec,
  ArchLmTest,
  ArdlFit,
  ArdlPrediction,
  ArdlPredictionSpec,
  ArdlSimulation,
  ArdlSimulationSpec,
  ArdlSpec,
  ArimaFit,
  ArimaSpec,
  BalanceFit,
  BalanceSpec,
  BellmanFit,
  BellmanSpec,
  BootstrapFit,
  BootstrapSpec,
  ChowTest,
  CombinationResult,
  CombinationSpec,
  ConditionalVarFit,
  ConditionalVarSpec,
  CorrelogramFit,
  CorrelogramSpec,
  CusumTest,
  DecompositionFit,
  DecompositionSpec,
  DeflatedSharpe,
  DeflatedSharpeSpec,
  DidFit,
  DidSpec,
  DistributionFit,
  DistributionSpec,
  EconomySpec,
  EngleGrangerSpec,
  EngleGrangerTest,
  EquilibriumFit,
  ExplanationSpec,
  FamaMacBethFit,
  FamaMacBethSpec,
  FeFit,
  FeSpec,
  ForecastEvaluation,
  ForecastEvaluationSpec,
  ForecastExplanation,
  ForwardReturns,
  ForwardSpec,
  GarchFit,
  GarchSpec,
  GmmFit,
  GmmSpec,
  HalfLifeInterval,
  HalfLifeSpec,
  HurstFit,
  InstrumentTest,
  IoFit,
  IoSpec,
  IvFit,
  IvSpec,
  JohansenSpec,
  JohansenTest,
  JointMetricSpec,
  JointMetricTest,
  KalmanFit,
  KalmanSpec,
  KpssSpec,
  KpssTest,
  LagSelection,
  LinearFit,
  LinearSpec,
  LogitFit,
  LogitSpec,
  MeanReversion,
  MetricSpec,
  MetricTest,
  NowcastFit,
  NowcastSpec,
  OuFit,
  PanelDependence,
  PanelIndex,
  PcaFit,
  PcaSpec,
  Prediction,
  QuantileFit,
  QuantilePrediction,
  QuantileSpec,
  RdFit,
  RdSpec,
  ReversionReport,
  ReversionSpec,
  RiskBacktest,
  RiskReplay,
  RiskReplaySpec,
  RiskSpec,
  RobustFit,
  RobustSpec,
  RollingFit,
  RollingSpec,
  SelectionSpec,
  SelectionTest,
  SharpeSpec,
  SharpeTest,
  SignalSpec,
  SignalStudy,
  SpreadStudy,
  SpreadStudySpec,
  VarFit,
  VarianceRatioTest,
  VarSpec,
  VolatilityForecast,
  VolatilitySpec,
  WaldSpec,
  WaldTest,
  WildClusterSpec,
  WildClusterTest,
  ArfimaFit,
  ArfimaSpec,
  BayesianVarFit,
  BayesianVarSpec,
  BekkFit,
  BekkSpec,
  ComponentsFit,
  ComponentsSpec,
  ConditionalVarianceFit,
  ConditionalVarianceSpec,
  FactorSystemFit,
  FactorSystemSpec,
  FactorVarFit,
  FactorVarSpec,
  GarchMidasFit,
  GarchMidasSpec,
  GeneralizedFactorsFit,
  GeneralizedFactorsSpec,
  GroupedNewsFit,
  GroupedNewsSpec,
  LinearStateFit,
  LinearStateSpec,
  MemoryTestFit,
  MemoryTestSpec,
  MixedVarFit,
  MixedVarSpec,
  QuantileFactorsFit,
  QuantileFactorsSpec,
  RiccatiFit,
  RiccatiSpec,
  SarimaFit,
  SarimaSpec,
  SeasonalComponents,
  SeasonalFit,
  SeasonalReconstructionSpec,
  SeasonalSpec,
  SimulationSmootherFit,
  SimulationSmootherSpec,
  SmoothTransitionFit,
  SmoothTransitionSpec,
  StaticFactorFit,
  StaticFactorSpec,
  StochasticVolatilityFit,
  StochasticVolatilitySpec,
  SwitchingFit,
  SwitchingSpec,
  ThresholdTestFit,
  ThresholdTestSpec,
  TvpVarFit,
  TvpVarSpec,
  VintageBridgeFit,
  VintageBridgeSpec,
  AccuracyFit,
  AccuracySpec,
  ArSpectrumFit,
  ArSpectrumSpec,
  ArdlBoundsFit,
  ArdlBoundsSpec,
  BaxterKingFit,
  BaxterKingSpec,
  BeveridgeNelsonFit,
  BeveridgeNelsonSpec,
  BoostedHpFit,
  BoostedHpSpec,
  BubbleFit,
  BubbleSpec,
  BurgSpectrumFit,
  BurgSpectrumSpec,
  CalendarFit,
  CalendarSpec,
  CointegratingFit,
  CointegratingSpec,
  CorrelatedComponentsFit,
  CorrelatedComponentsSpec,
  FilterResponseFit,
  FilterResponseSpec,
  FourierFilterFit,
  FourierFilterSpec,
  FundamentalnessFit,
  FundamentalnessSpec,
  HamiltonFit,
  HamiltonSpec,
  IdentificationFit,
  IdentificationSpec,
  LongRunFit,
  LongRunSpec,
  MidasFit,
  MidasSpec,
  PanelCausalityFit,
  PanelCausalitySpec,
  PanelCointFit,
  PanelCointSpec,
  PanelRootFit,
  PanelRootSpec,
  PanelVarFit,
  PanelVarSpec,
  PeriodogramTestFit,
  PeriodogramTestSpec,
  ProjectionStudyFit,
  ProjectionStudySpec,
  QuantileVarFit,
  QuantileVarSpec,
  ResidualCointFit,
  ResidualCointSpec,
  RootFit,
  RootSpec,
  SeparationFit,
  SeparationSpec,
  ShockFit,
  ShockSpec,
  ShockSummaryFit,
  ShockSummarySpec,
  ShockTestsFit,
  ShockTestsSpec,
  StabilityFit,
  StabilitySpec,
  StructuralProjectionFit,
  StructuralProjectionSpec,
  SvarmaFit,
  SvarmaSpec,
  SvecFit,
  SvecSpec,
  TransferFit,
  TransferSpec,
  VarAnalysisFit,
  VarAnalysisSpec,
  VarianceShiftFit,
  VarianceShiftSpec,
  VarianceTestsFit,
  VarianceTestsSpec,
  VecmSystemFit,
  VecmSystemSpec,
  AdoptionFit,
  AdoptionSpec,
  AndersonRubinSetFit,
  AndersonRubinSetSpec,
  AttentionFit,
  AttentionLogitFit,
  AttentionLogitSpec,
  AttentionSpec,
  AutocovarianceFit,
  AutocovarianceSpec,
  BaconFit,
  BaconSpec,
  BinscatterFit,
  BinscatterSpec,
  CensoredFit,
  CensoredSpec,
  ChoiceFit,
  ChoiceSpec,
  ComparisonFit,
  ComparisonSpec,
  CountFit,
  CountSpec,
  CustomCovarianceFit,
  CovarianceInput,
  CovarianceOutput,
  CustomCovarianceSpec,
  DensityFit,
  DensityJumpFit,
  DensityJumpSpec,
  DensitySpec,
  DiagnosticFit,
  DiagnosticSpec,
  DiscontinuityFit,
  DiscontinuitySpec,
  GoodnessFit,
  GoodnessSpec,
  HeckmanFit,
  HeckmanSpec,
  KClassFit,
  KClassSpec,
  LocalSmoothFit,
  LocalSmoothSpec,
  ModelSearchFit,
  ModelSearchSpec,
  MomentFit,
  MomentSpec,
  NormalityFit,
  NormalitySpec,
  PanelArdlFit,
  PanelArdlSpec,
  PanelChoiceFit,
  PanelChoiceSpec,
  PanelErrorsFit,
  PanelErrorsSpec,
  PanelIvFit,
  PanelIvSpec,
  PanelTestFit,
  PanelTestSpec,
  PenaltyPathFit,
  PenaltyPathSpec,
  QuantileInferenceFit,
  QuantileInferenceSpec,
  ResistantFit,
  ResistantSpec,
  HpFit,
  HpSpec,
  SpectrumFit,
  SpectrumSpec,
  SandwichFit,
  SandwichSpec,
  SmmSpec,
  SplineFit,
  SplineSpec,
  StaticPanelFit,
  StaticPanelSpec,
  SystemFit,
  SystemGmmFit,
  SystemGmmSpec,
  SystemSpec,
} from '../types/generated/econ/index.js';
export type {
  CrossSectionalOp,
  PairwiseOp,
  PanelOperation,
  PanelTransformColumn,
  PanelTransformResult,
  PanelTransformSpec,
  TimeSeriesOp,
};
export type {
  ClearingStatus,
  CollateralAssetClass,
  ConcentrationBreach,
  CorrelationScenario,
  CsaSpec,
  DrcPosition,
  DrcSector,
  DrcSeniority,
  EadResult,
  EligibleCollateralSchedule,
  ExcessCollateral,
  ExposureDiagnostics,
  ExposureProfile,
  FrtbRiskClass,
  FrtbSbaResult,
  FundingConfig,
  Haircut01,
  ImCollateralResult,
  ImDecayProfile,
  ImMethodology,
  ImParameters,
  ImProfile,
  ImProjectionSpec,
  ImResult,
  MarginCall,
  MarginCallType,
  MarginConstants,
  MarginFundingCost,
  MarginFundingSpread,
  MarginTenor,
  MarginUtilization,
  MvaResult,
  NettingSetId,
  OtcMarginSpec,
  SaCcrNettingSetConfig,
  SaCcrTrade,
  SimmCreditClassification,
  SimmCurvatureSensitivity,
  SimmSensitivitiesJson,
  VmParameters,
  VmResult,
  XvaResult,
};
export type {
  SabrCalibrationOutcome,
  BsGreeks,
  BumpSizeConfig,
  ExchangeOfferAnalysis,
  FactorContribution,
  FactorCovarianceMatrix,
  FactorDefinition,
  FactorModelConfig,
  FactorType,
  ForwardGreeks,
  ImpactEstimate,
  LeverageImpact,
  LmeAnalysis,
  LvarBangiaScalar,
  MoneyEstimate,
  CaptureRequest,
  DistributionSummary,
  PathRequest,
  TreeWindow,
  IvControls,
  OptionCalculation,
  OptionCalculationResult,
  OptionModel,
  PositionEsContribution,
  PositionFactorContribution,
  PositionRiskDecomposition,
  PositionRiskRequest,
  PositionVarContribution,
  RiskDecomposition,
  RiskMeasure,
  SensitivityMatrixJson,
  SviParams,
  TrancheLossStatistics,
  VolatilityConvention,
};
export type {
  BorrowingBaseReport,
  CompositeExposureReport,
  CompositeHistoryRow,
  CompositeRebalanceResult,
  CompositeTrade,
  CurrencyLadder,
  ListedProductCoverage,
  MetricFieldUnit,
  MetricMetadata,
  OasResult,
  PoolReportFieldUnits,
  ScenarioTableFieldUnits,
  SimulationFieldUnits,
  EquityMetricsFieldUnits,
  StandardDealFamily,
  TrancheSolveFieldUnits,
  PrimitiveAggregate,
  PrimitiveExposure,
  ResultsMeta,
  ScenarioCell,
  ScenarioTable,
  TrancheCashflows,
  TrancheMetrics,
  ValidationReport,
};
export type { Diagnostic } from '../types/generated/valuations/index.js';
export type {
  AttributionInputs,
  AttributionOptions,
  AttributionSpec,
  AttributionResultEnvelope,
  PnlAttribution,
  PnlBucketShare,
};
export type {
  CheckCategory,
  CheckFinding,
  CheckReport,
  CheckResult,
  CheckSeverity,
  CheckSummary,
  Materiality,
  StatementResult,
};
export type {
  CreditAssessment,
  DependencyTree,
  DimensionScore,
  GoalSeekResult,
  PeerStats,
  RegressionResult,
  RelativeValueResult,
  ScenarioResults,
  SensitivityResult,
  TornadoEntry,
  VarianceReport,
};
export type {
  AggregatedMetric,
  MetricSeriesEntry,
  BrinsonPeriodResult,
  CarinoLinkedAttribution,
  CreditVolReport,
  DurationCellTable,
  Entity,
  ExcessReturnResult,
  FactorAssignmentReport,
  FactorBrinsonResult,
  FactorPnlProfile,
  FiAttributionConfig,
  FiAttributionResult,
  FiCarinoLinkedResult,
  FiPositionSnapshot,
  FiQuote,
  FiQuoteLeg,
  ReportingBasis,
  GirrQuoteDelta,
  GirrQuoteTarget,
  GridAttributionResult,
  GridCarinoLinkedResult,
  LinkedReturn,
  MaterializationReport,
  NettingSetMargin,
  PortfolioAttribution,
  PortfolioCashflows,
  PortfolioMarginResult,
  PortfolioMetrics,
  PortfolioPrimitiveExposureReport,
  PositionChange,
  PositionMetrics,
  PositionSpec,
  ReconciliationReport,
  ScenarioPnlBatchItem,
  StressPnl,
  StressResult,
  TradeSpec,
  WeightAllocationResult,
  WeightAllocationSpec,
  WhatIfResult,
};
export type { MaterializationPhases } from '../types/generated/portfolio/index.js';
export type {
  ApplicationEnvelope,
  ApplicationReport,
  AttributionFactor,
  HorizonResult,
  HorizonSummary,
  OperationSpec,
  RollForwardReport,
  ScenarioChangeManifest,
  ScenarioSpec,
  TemplateMetadata,
  Warning,
};

/**
 * JSON sentinel strings (`"nan"`, `"inf"`, `"-inf"`) that the Rust wire uses for non-finite floats.
 */
export type NonFiniteSentinel = generated.analytics.NonFiniteSentinel;

/**
 * A generated result type whose top-level non-finite fields arrive as JavaScript numbers.
 *
 * The Rust type names those fields (`NonFiniteFields`); the binding turns their
 * JSON sentinel strings back into `NaN` / `±Infinity`, so the sentinel strings
 * never appear at runtime.
 */
export type NonFiniteNumbers<T> = { [K in keyof T]: Exclude<T[K], NonFiniteSentinel> };

/**
 * A generated type with some fields retyped for their JavaScript form; every other field, and
 * whether each field is optional, is unchanged.
 */
export type WithFields<T, R> = { [K in keyof T]: K extends keyof R ? R[K] : T[K] };

/**
 * Exact-decimal money `{amount, currency}` (Rust `Money` serde form): `amount` is a decimal string.
 *
 * Named `MoneyValue` in JavaScript because `Money` is the wasm-bindgen class.
 */
export type MoneyValue = generated.core.Money;

/**
 * Serialized state of a `DayCountContext` (`calendar`, `frequency`, `coupon_period`, `bus_basis`, `end_is_termination_date`).
 *
 * Named `DayCountContextValue` in JavaScript because `DayCountContext` is the wasm-bindgen class.
 */
export type DayCountContextValue = generated.core.DayCountContextState;

/**
 * Serialized expiry volatility clock `{reference_date, day_count, context}` (Rust `VolatilityClock` serde form).
 *
 * Named `VolatilityClockValue` in JavaScript because `VolatilityClock` is the wasm-bindgen class.
 */
export type VolatilityClockValue = generated.core.VolatilityClock;

/**
 * Ordered FX currency pair `BASE/QUOTE` accepted by `FxDeltaVolSurface`.
 *
 * Accepts a canonical pair string such as `"EUR/USD"`, a `[base, quote]` pair of `Currency` handles or ISO-4217 codes, or a `{ base, quote }` `CurrencyPair` object; base and quote must differ.
 */
export type CurrencyPairInput =
  string | readonly [Currency | string, Currency | string] | generated.core.CurrencyPair;

/**
 * Native float64 columns retain numeric NaN/infinity. A missing nullable cell is null.
 * Canonical JSON wire columns remain available under generated.core.TableColumnData.
 */
export type TableColumnData =
  | Exclude<generated.core.TableColumnData, { type: 'float64' | 'nullable_float64' }>
  | {
      /** Non-null floating-point storage; unavailable results remain numeric NaN. */
      type: 'float64';
      /** Native numeric values, including permitted NaN and signed infinities. */
      values: number[];
    }
  | {
      /** Nullable floating-point storage with distinct present and missing cells. */
      type: 'nullable_float64';
      /** Native numeric values, including NaN and signed infinities, or null for a missing cell. */
      values: (number | null)[];
    };

/** A native typed table column, preserving literal string values and metadata. */
export type TableColumn = WithFields<generated.core.TableColumn, { data: TableColumnData }>;

/**
 * A native column-oriented table with numeric float64 results and a shared row count.
 * Native int64 cells use safe integer numbers. An export outside that range throws.
 * Pass original wire JSON text to table inputs for full-width signed integers.
 */
export type TableEnvelope = WithFields<generated.core.TableEnvelope, { columns: TableColumn[] }>;

/** Monte Carlo output with its optional nested path table in native numeric form. */
export type MonteCarloResults = WithFields<
  generated.statements.MonteCarloResults,
  { path_data: TableEnvelope | null }
>;

/**
 * Lookback return estimates with native numeric columns and canonical sample coverage.
 */
export type LookbackReturns = WithFields<
  generated.analytics.LookbackReturns,
  {
    /** Calendar month-to-date estimates in ticker order. */
    mtd: number[];
    /** Calendar quarter-to-date estimates in ticker order. */
    qtd: number[];
    /** Calendar year-to-date estimates in ticker order. */
    ytd: number[];
    /** Fiscal year-to-date estimates in ticker order. */
    fytd: number[];
  }
>;

/**
 * Aggregate statistics for grouped periodic returns (Rust `PeriodStats`); non-finite ratios are numbers.
 */
export type PeriodStats = NonFiniteNumbers<generated.analytics.PeriodStats>;

/**
 * OLS beta with standard error and confidence interval (Rust `BetaResult`); non-finite values are numbers.
 */
export type BetaResult = NonFiniteNumbers<generated.analytics.BetaResult>;

/**
 * Benchmark regression alpha, beta and R² (Rust `GreeksResult`); non-finite values are numbers.
 */
export type GreeksResult = NonFiniteNumbers<generated.analytics.GreeksResult>;

/**
 * Multi-factor regression result (Rust `MultiFactorResult`); non-finite fit statistics are numbers.
 */
export type MultiFactorResult = NonFiniteNumbers<generated.analytics.MultiFactorResult>;

/**
 * Forecast accuracy metrics (Rust `ForecastMetrics`); a non-finite metric is `NaN` or `±Infinity`.
 */
export type ForecastMetrics = NonFiniteNumbers<generated.statements_analytics.ForecastMetrics>;

/**
 * One component of a formula explanation (Rust `ExplanationStep`); a non-finite `value` is a number.
 */
export type ExplanationStep = NonFiniteNumbers<generated.statements_analytics.ExplanationStep>;

/**
 * Structured formula explanation (Rust `Explanation`); non-finite values are numbers.
 */
export type Explanation = WithFields<
  NonFiniteNumbers<generated.statements_analytics.Explanation>,
  { breakdown: ExplanationStep[] }
>;

/**
 * One position's risk-budget row (Rust `PositionBudgetEntry`); a non-finite `utilization` is a number.
 */
export type PositionBudgetEntry = NonFiniteNumbers<generated.factor.PositionBudgetEntry>;

/**
 * Per-position risk-budget evaluation (Rust `RiskBudgetResult`).
 */
export type RiskBudgetResult = WithFields<
  generated.factor.RiskBudgetResult,
  { positions: PositionBudgetEntry[] }
>;

/**
 * Position risk with numeric budget utilization, including NaN and signed infinity.
 * The serialized JSON contract retains its string sentinels.
 */
export type PositionRiskReport = WithFields<
  generated.factor.PositionRiskReport,
  { budget: RiskBudgetResult | null }
>;


/** State coordinates and availability in simulation order. */
export type DensePaths = {
  /** Flattened path by time step by factor state values. */
  values: Float64Array;
  /** A byte per path and time step, equal to one for an observed point. */
  mask: Uint8Array;
  /** Number of time steps after padding early exits. */
  steps: number;
};

/** Live path dataset including non-enumerable table projections. */
export type PathDataset = generated.models.PathDataset & {
  /**
   * Each actual state observation with its physical path ID, time and model factors.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  pointsTable(): TableEnvelope;
  /**
   * Model drivers on their simulation grid, separate from contractual observations.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  simulationTable(): TableEnvelope;
  /**
   * Per-path discounted values and product-specific outcomes in simulation order.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  outcomesTable(): TableEnvelope;
  /**
   * Economic decisions at their actual observation times, including exercise choices.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  eventsTable(): TableEnvelope;
  /**
   * Signed cashflows with distinct event times and payment dates or times.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  cashflowsTable(): TableEnvelope;
};

/** Live tree dataset including non-enumerable table projections. */
export type TreeDataset = generated.models.TreeDataset & {
  /**
   * Lattice states and valuation decisions indexed by original level and node.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  nodesTable(): TableEnvelope;
  /**
   * Visible parent and child identities with their original branch probabilities.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  edgesTable(): TableEnvelope;
  /**
   * Economic actions and cashflows at visible lattice nodes.
   * @returns The corresponding columnar table in native model units.
   * @throws FinstackError for invalid data or a failed projection.
   */
  eventsTable(): TableEnvelope;
};

/** Canonical diagnostics with executable projections on retained datasets. */
export type PricingCapture = WithFields<
  generated.models.PricingCapture,
  { paths: PathDataset | null; tree: TreeDataset | null }
>;

/** Full-sample inference and any requested path diagnostics. */
export type MonteCarloResult = WithFields<
  generated.models.MonteCarloResult,
  { capture: PricingCapture | null }
>;

/** Held-out price with training diagnostics and optional valuation paths. */
export type LsmcResult = WithFields<
  generated.models.LsmcResult,
  { capture: PricingCapture | null }
>;

/** Structural bond price with optional asset trajectories. */
export type MertonMcResult = WithFields<
  generated.valuations.MertonMcResult,
  { capture: PricingCapture | null }
>;

/** Structured-credit economics with optional path-level projections. */
export type StochasticPricingResult = WithFields<
  generated.valuations.StochasticPricingResult,
  { capture: PricingCapture | null }
>;

type HostValuationResult = generated.valuations.ValuationResult;

/**
 * Valuation envelope returned by the `priceInstrument*` entry points (Rust `ValuationResult`).
 *
 * It is plain JSON data: every integer is a `number` and the 64-bit Monte
 * Carlo `seed` is a decimal string, so `JSON.stringify` and `JSON.parse`
 * carry it exactly. The emitted-field presence is stricter than the schema's
 * input view: `details`, `explanation` and `provenance` are omitted rather
 * than `null` when absent.
 * `provenance` is stamped on every priced result.
 */
export type ValuationResult = Omit<
  HostValuationResult,
  'details' | 'explanation' | 'provenance' | 'metric_failure' | 'capture'
> & {
  capture?: PricingCapture;
  metric_failure?: NonNullable<HostValuationResult['metric_failure']>;
  details?: NonNullable<HostValuationResult['details']>;
  explanation?: NonNullable<HostValuationResult['explanation']>;
  provenance?: NonNullable<HostValuationResult['provenance']>;
};

/**
 * One position's valuation (Rust `PositionValue`), with its embedded `ValuationResult` in host form.
 */
export type PositionValue = WithFields<
  generated.portfolio.PositionValue,
  { valuation_result?: ValuationResult | null }
>;

/**
 * Portfolio valuation (Rust `PortfolioValuation`), with each position's valuation in host form.
 */
export type PortfolioValuation = WithFields<
  generated.portfolio.PortfolioValuation,
  { position_values: { [positionId: string]: PositionValue } }
>;

/**
 * Reporting envelope whose metrics are derived from the embedded host valuation.
 */
export type PortfolioResult = WithFields<
  generated.portfolio.PortfolioResult,
  { valuation: PortfolioValuation }
>;

/**
 * Stressed portfolio valuation plus the scenario report (Rust `ScenarioRevalueView`).
 */
export type ScenarioRevalueView = WithFields<
  generated.portfolio.ScenarioRevalueView,
  { valuation: PortfolioValuation }
>;

/**
 * Market-then-contract scenario attribution with revaluation in host form.
 */
export type ScenarioAttributionView = WithFields<
  generated.portfolio.ScenarioAttributionView,
  { revaluation: ScenarioRevalueView }
>;

/**
 * One historical replay step (Rust `ReplayStep`), with its valuation in host form.
 */
export type ReplayStep = WithFields<
  generated.portfolio.ReplayStep,
  { valuation: PortfolioValuation }
>;

/**
 * Historical portfolio replay (Rust `ReplayResult`), with each step's valuation in host form.
 */
export type ReplayResult = WithFields<generated.portfolio.ReplayResult, { steps: ReplayStep[] }>;

/**
 * Solution of a portfolio optimization problem (Rust `PortfolioOptimizationResult`).
 */
export type PortfolioOptimizationResult = generated.portfolio.PortfolioOptimizationResult;

/**
 * A dated amount (Rust `DatedFlowJson`); in `CashFlowSchedule.outstandingByDate`
 * the amount is the outstanding balance after that date's flows.
 */
export interface DatedFlowJson {
  /**
   * ISO-8601 date at which the requested value or market quote applies.
   */
  date: string;
  /**
   * Amount with its currency.
   */
  amount: MoneyValue;
}

/**
 * One payment year's cash in one currency (Rust `CalendarYearCash`).
 */
export interface CalendarYearCash {
  /**
   * Gregorian year of the payment dates.
   */
  year: number;
  /**
   * Draws, repayments and exchanges paid in that year.
   */
  principal_cash: MoneyValue;
  /**
   * Coupons, fees, recoveries and settlements paid in that year.
   */
  other_cash: MoneyValue;
}

/**
 * Projected facility and residual cashflows of an asset-backed facility
 * (Rust `FacilityProjection`).
 */
export interface FacilityProjection {
  /**
   * Interest and principal paid to the facility note.
   */
  facility: Record<string, unknown>;
  /**
   * Cash paid to the residual class.
   */
  residual: Record<string, unknown>;
  /**
   * Commitment fees as `[isoDate, Money]` pairs.
   */
  commitment_fees: [string, MoneyValue][];
  /**
   * Lender draws (scheduled draws and re-advances) as `[isoDate, Money]` pairs.
   */
  draws: [string, MoneyValue][];
  /**
   * Per-period record of the synthetic structured-credit deal.
   */
  diagnostics: Record<string, unknown>;
}

/**
 * Return-contribution attribution result (Rust `ReturnContributionResult`).
 */
export interface ReturnContributionResult {
  /**
   * Total portfolio return, equal to the summed instrument contributions.
   */
  portfolio_return: number;
  /**
   * Per-instrument contribution rows.
   */
  instrument_contribution: Record<string, unknown>[];
  /**
   * Contribution rows by group dimension.
   */
  group_contribution: Record<string, Record<string, unknown>[]>;
  /**
   * Factor contribution rows.
   */
  factor_contribution: Record<string, unknown>[];
  /**
   * Idiosyncratic residual when factors are supplied.
   */
  specific_return?: number;
  /**
   * Benchmark-relative (Brinson) attribution when a benchmark is supplied.
   */
  benchmark_relative?: Record<string, unknown> | null;
  /**
   * Diagnostic warnings.
   */
  warnings?: string[];
}

/**
 * Horizon total return (Rust `HorizonReport`): the `HorizonResult` fields plus its derived `summary`.
 */
export type HorizonReport = HorizonResult & { summary: HorizonSummary };

// --- core -----------------------------------------------------------------

// wasm-bindgen declares `[Symbol.dispose](): void` on every class (an alias of
// `free()`, installed only when the host defines the symbol). Declaring the
// symbol here, as `@types/node` does, keeps the package's declarations valid
// for consumers compiling against `lib: ["ES2020"]` without
// `esnext.disposable`; it merges with that library's declaration when present.
declare global {
  interface SymbolConstructor {
    readonly dispose: unique symbol;
  }
}

/**
 * Lifecycle contract for a WebAssembly-backed value that owns a wasm heap allocation.
 */
export interface WasmOwned {
  /**
   * Release the underlying wasm heap allocation. Do not use this handle afterward.
   */
  free(): void;
}

/**
 * Named options for constructing a `DiscountCurve`. Unknown keys are rejected.
 */
export interface DiscountCurveOptions {
  /**
   * Curve identifier; the lookup key inside a `MarketContext`.
   */
  id: string;
  /**
   * ISO-8601 base date; knot times are year fractions from it under `dayCount`.
   */
  baseDate: string;
  /**
   * Flat `[t0, df0, t1, df1, …]` pairs: `t` in years, `df` strictly positive; even length.
   */
  knots: NumericArray;
  /**
   * Interpolation style between curve knots: `"linear"`, `"log_linear"`, `"monotone_convex"`, `"cubic_hermite"` or `"piecewise_quadratic_forward"`.
   */
  interp: string;
  /**
   * Extrapolation policy outside the knot range: `"flat"`, `"extend"`, or `"error"`, which rejects such queries.
   */
  extrapolation: string;
  /**
   * Day-count convention used to convert dates to curve times, such as `"act_365f"`; never inferred from the id.
   */
  dayCount: string;
  /**
   * Registered holiday calendar of the time axis (e.g. `"brbd"`); required with `"bus_252"`.
   */
  calendarId?: string;
}

/**
 * Named options for constructing a `HazardCurve`; unknown keys are rejected.
 */
export interface HazardCurveOptions {
  /**
   * Curve identifier; the lookup key inside a `MarketContext`.
   */
  id: string;
  /**
   * ISO-8601 base date; knot times are year fractions from it under `dayCount`.
   */
  baseDate: string;
  /**
   * Flat `[t0, lambda0, t1, lambda1, …]` pairs: strictly positive, strictly increasing ending times in years, and finite non-negative annual default intensities as decimals.
   */
  knots: NumericArray;
  /**
   * Recovery on default as a decimal fraction in `[0, 1]`.
   */
  recoveryRate: number;
  /**
   * Day-count convention for the time axis, such as `"act_365f"`; never inferred from the id.
   */
  dayCount: string;
  /**
   * Registered holiday calendar of the curve's time axis (required for `"bus_252"`, e.g. `"brbd"`).
   */
  calendarId?: string | null;
  /**
   * Issuer name metadata.
   */
  issuer?: string;
  /**
   * Debt seniority: `"senior_secured"`, `"senior"`, `"subordinated"` or `"junior"`.
   */
  seniority?: string;
  /**
   * ISO-4217 code of the protection-leg currency (metadata).
   */
  currency?: string;
}

/**
 * Named options for constructing a `ForwardCurve`.
 */
export interface ForwardCurveOptions {
  /**
   * Curve identifier stored on the constructed forward curve.
   */
  id: string;
  /**
   * ISO-8601 base or valuation date that anchors the curve time axis.
   */
  baseDate: string;
  /**
   * Flat `[time, factor]` pairs: strictly ascending year fractions and strictly positive projection factors; `(0, 1)` is prepended when absent, and a supplied `t = 0` factor must be `1`.
   */
  knots: NumericArray;
  /**
   * Interpolation style between knots: `"linear"`, `"log_linear"`, `"monotone_convex"`, `"cubic_hermite"` or `"piecewise_quadratic_forward"`.
   */
  interp: string;
  /**
   * Extrapolation policy outside the knots: `"extend"`, `"flat"`, or `"error"`, which rejects such queries.
   */
  extrapolation: string;
  /**
   * Day-count convention used to convert dates into year fractions; never inferred from the id.
   */
  dayCount: string;
  /**
   * Registered holiday calendar of the curve's time axis (required for `"bus_252"`, e.g. `"brbd"`).
   */
  calendarId?: string | null;
  /**
   * Accrual tenor of the projected index, such as `"3M"`; required by term-rate consumers.
   */
  indexTenor?: string | null;
}

/**
 * Identifier, display name and weekend rule of a built-in holiday calendar
 * (the Rust `CalendarMetadata`), as returned by `HolidayCalendar.metadata`.
 */
export interface CalendarMetadata {
  /**
   * Lowercase registry identifier of the calendar, such as `"nyse"`.
   */
  id: string;
  /**
   * Human-readable name of the calendar.
   */
  name: string;
  /**
   * What the calendar's business days represent. A `"holiday_labels"` calendar
   * names holidays but cannot roll or settle dates, or join another calendar.
   */
  purpose: CalendarPurpose;
  /**
   * Whether weekends are ignored when classifying holidays.
   */
  ignore_weekends: boolean;
  /**
   * Sorted inclusive coverage periods; dates in gaps are unsupported.
   */
  supported_periods: CalendarPeriod[];
  /**
   * Pinned primary sources of the calendar's dated data; empty when none is pinned yet.
   */
  sources: CalendarSource[];
}

/**
 * The use a calendar's data is qualified for.
 */
export type CalendarPurpose =
  | "banking_centre"
  | "exchange_trading"
  | "settlement"
  | "reference_rate"
  | "public_holidays"
  | "holiday_labels"
  | "date_convention";

/**
 * How a coverage period's dates were established: `"published"` from the
 * authority's holiday notices pinned in `sources`, `"recurring_rule"` from
 * statutory rules plus dated exceptions, `"secondary"` from secondary reports
 * because no primary notice is pinned, `"projected"` from rules applied past
 * the authority's published or legislated horizon.
 */
export type CoverageBasis = "published" | "recurring_rule" | "secondary" | "projected";

/**
 * One inclusive coverage period of a holiday calendar.
 */
export interface CalendarPeriod {
  /**
   * First covered date in YYYY-MM-DD form; null extends to the date domain limit.
   */
  from: string | null;
  /**
   * Last covered date in YYYY-MM-DD form; null extends to the date domain limit.
   */
  through: string | null;
  /**
   * Evidence basis of the period; null only for a calendar without recorded evidence.
   */
  basis: CoverageBasis | null;
}

/**
 * One pinned primary source of a built-in calendar's dated data.
 */
export interface CalendarSource {
  /**
   * Publisher and document title.
   */
  name: string;
  /**
   * Retrieval URL of the document.
   */
  url: string;
  /**
   * Edition or publication date stated by the document.
   */
  edition: string;
  /**
   * Retrieval date in YYYY-MM-DD form.
   */
  retrieved: string;
  /**
   * Lowercase hex SHA-256 digest of the retrieved document.
   */
  sha256: string;
}

/**
 * Named options for constructing an `InflationCurve`; unknown keys are rejected.
 */
export interface InflationCurveOptions {
  /** Publication identity and vintage shared by projections and observed records. */
  series: InflationSeries;
  /**
   * Curve identifier; the lookup key inside a `MarketContext`.
   */
  id: string;
  /**
   * ISO-8601 base date; knot times are year fractions from it under `dayCount`.
   */
  baseDate: string;
  /**
   * Flat `[0, I0, t1, I1, …]` pairs: explicit origin and at least one positive-time pillar; CPI levels must be finite and positive.
   */
  knots: NumericArray;
  /**
   * Required day-count convention for the source time axis.
   */
  dayCount: string;
  /**
   * Registered holiday calendar identifier, required for Bus/252.
   */
  calendarId?: string;
  /**
   * Required interpolation: `"linear"`, `"cubic_hermite"` or `"log_linear"`.
   */
  interp: string;
  /**
   * Required tail policy: `"flat"`, `"extend"` or `"error"`.
   */
  extrapolation: string;
}

/** Dated source levels with the same conventions as a numeric price curve. */
export interface DatedPriceCurveOptions extends Omit<PriceCurveOptions, 'knots'> {
  /** Ordered ISO date and native level pairs on or after the base date. */
  points: readonly (readonly [string, number])[];
}

/**
 * Named options for constructing a `PriceCurve`; unknown keys are rejected.
 */
export interface PriceCurveOptions {
  /**
   * Curve identifier; the lookup key inside a `MarketContext`.
   */
  id: string;
  /**
   * ISO-8601 base date; knot times are year fractions from it under `dayCount`.
   */
  baseDate: string;
  /**
   * At least two ordered `[t0, p0, t1, p1, …]` pairs. Times are finite nonnegative years, and levels are native signed prices or nonnegative index points.
   */
  knots: NumericArray;
  /**
   * Level family: `"price"` (any finite level) or `"vol_index"` (non-negative levels).
   */
  kind: 'price' | 'vol_index';
  /**
   * Registered holiday calendar for the source clock, required for Bus/252.
   */
  calendarId?: string;
  /**
   * Extrapolation policy beyond the pillar range.
   */
  extrapolation: string;
  /**
   * Interpolation style between pillars.
   */
  interp: string;
  /**
   * Day-count convention for the time axis.
   */
  dayCount: string;
}

/**
 * Required conventions and optional settings for the `VolSurface` constructor.
 */
export interface VolSurfaceOptions {
  /**
   * What `secondaryValues` holds: `"strike"` or `"tenor"`.
   */
  secondaryAxis: 'strike' | 'tenor';
  /**
   * Volatility quote convention: `"black_lognormal"`, `"shifted_black_lognormal"` or `"normal"`.
   */
  quoteType: 'black_lognormal' | 'shifted_black_lognormal' | 'normal';
  /**
   * Interpolation contract across the expiry axis: `"vol"` or `"total_variance"`.
   */
  interpolationMode: 'vol' | 'total_variance';
  /**
   * One shifted-Black displacement per expiry; required for `"shifted_black_lognormal"` quotes.
   */
  displacements?: NumericArray | null;
  /**
   * Optional volatility expiry clock mapping expiry dates to option expiry times.
   */
  expiryClock?: VolatilityClock | VolatilityClockValue | null;
}

/**
 * Optional 10-delta wings and expiry clock of an `FxDeltaVolSurface`.
 */
export interface FxDeltaVolSurfaceOptions {
  /**
   * 10-delta risk reversal per expiry; must match `expiries` length and be paired with `bf10d`.
   */
  rr10d?: NumericArray | null;
  /**
   * 10-delta butterfly per expiry; must match `expiries` length and be paired with `rr10d`.
   */
  bf10d?: NumericArray | null;
  /**
   * Optional volatility expiry clock mapping expiry dates to option expiry times.
   */
  expiryClock?: VolatilityClock | VolatilityClockValue | null;
}

/**
 * Counts of the market data held by a `MarketContext` (the Rust
 * `ContextStats`), as returned by `MarketContext.stats()`.
 */
export interface ContextStats {
  /**
   * Number of curves per curve type, keyed by the type label.
   */
  curve_counts: Record<string, number>;
  /**
   * Total number of curves of every type.
   */
  total_curves: number;
  /** Number of calibrated cap/floor Hull-White market models. */
  cap_floor_hw1f_model_count: number;
  /** Number of qualified tranche Student-t fits. */
  student_t_fit_count: number;
  /**
   * Whether an FX matrix is attached.
   */
  has_fx: boolean;
  /**
   * Number of volatility surfaces.
   */
  surface_count: number;
  /**
   * Number of SABR volatility cubes.
   */
  vol_cube_count: number;
  /**
   * Number of market scalars (prices and unitless values).
   */
  price_count: number;
  /**
   * Number of scalar time series.
   */
  series_count: number;
  /**
   * Number of inflation indices.
   */
  inflation_index_count: number;
  /**
   * Number of credit indices.
   */
  credit_index_count: number;
  /**
   * Number of dividend schedules.
   */
  dividend_schedule_count: number;
  /**
   * Number of FX delta-quoted volatility surfaces.
   */
  fx_delta_vol_surface_count: number;
}

/**
 * Any curve or surface handle that `MarketContext.insert` stores.
 */
export type MarketContextCurve =
  | DiscountCurve
  | ForwardCurve
  | HazardCurve
  | InflationCurve
  | PriceCurve
  | BaseCorrelationCurve
  | VolSurface
  | FxDeltaVolSurface
  | VolCube;

/**
 * Rendering of a published JSON Schema: the validation contract, the same
 * contract bundled with every referenced document, or the compact view
 * with shortened descriptions.
 */
export type SchemaProfile = 'canonical' | 'bundled' | 'compact';

/**
 * One published JSON Schema, as listed by a `schema.index()` call.
 */
export interface SchemaIndexRow {
  /**
   * Owning domain (`"core"`, `"valuations"`, …). Present only in the workspace-wide `schema.index()`.
   */
  domain?: string;
  /**
   * Registry path of the schema, e.g. `"schemas/dates/1/period_plan.schema.json"`.
   */
  path: string;
  /**
   * Absolute `$id` of the schema document.
   */
  $id: string;
  /**
   * `title` of the schema document.
   */
  title: string;
  /**
   * Rust root type the schema describes.
   */
  type_name: string;
  /**
   * One-line description of the contract.
   */
  summary: string;
  /**
   * Size of the canonical rendering in bytes.
   */
  bytes: number;
  /**
   * `input` for documents you author, `output` for documents the library emits, `component` for shared definitions.
   */
  kind: 'input' | 'output' | 'component';
}

/**
 * Result of a `schema.index()` call.
 */
export interface SchemaIndex {
  /**
   * One row per published schema.
   */
  artifacts: SchemaIndexRow[];
  /**
   * Version of the index layout.
   */
  schema_index_version: number;
}

// --- analytics ------------------------------------------------------------

/**
 * JavaScript `number[]` or `Float64Array` accepted by numeric WASM entry points.
 */
export type NumericArray = number[] | Float64Array;

/** Complete chronological price bars on one adjustment basis, with explicit estimation controls. */
export interface OhlcParams {
  /** Opening prices, one positive finite value per bar. */
  open: NumericArray;
  /** Highs at or above both open and close. */
  high: NumericArray;
  /** Positive lows at or below both open and close. */
  low: NumericArray;
  /** Closing prices, one positive finite value per bar. */
  close: NumericArray;
  /** Estimator applied to all complete bars. */
  method: 'close_to_close' | 'parkinson' | 'garman_klass' | 'rogers_satchell' | 'yang_zhang';
  /** Positive finite number of bars per year. */
  annualizationFactor: number;
  /** Positive close immediately before bar zero for close-to-close or Yang–Zhang, null otherwise. */
  previousClose: number | null;
}
/**
 * Nested numeric arrays represented as an outer collection of numeric vectors.
 * Each API specifies the semantic meaning and required length of the outer and inner dimensions.
 */
export type NumericMatrix = NumericArray[];

/**
 * Release columns may use dense typed buffers in place of JSON arrays.
 * Use the nullable array variants for missing cells or supply a present mask.
 */
export type PreparationInput = WithFields<
  generated.econ.PreparationSpec,
  {
    columns: Record<
      string,
      WithFields<
        generated.econ.PreparationColumn,
        {
          values:
            | generated.econ.PreparationValues
            | { float: Float64Array }
            | { integer: Int32Array };
        }
      >
    >;
  }
>;

/** Offline catalogue request accepting either JSON bytes or a UTF-8 byte buffer. */
export type DatasetInput = WithFields<
  generated.econ.DatasetSpec,
  {
    file: WithFields<generated.econ.DatasetFile, { bytes: number[] | Uint8Array }> | null;
  }
>;

/**
 * Dated rolling result derived from the Rust schema, with its numeric column
 * exposed as a typed array. Undefined windows contain `NaN`.
 * Dates and metric labels retain the generated Rust wire contract.
 */
export type DatedSeries = WithFields<
  generated.analytics.DatedSeries,
  {
    /** Rolling metric values, one per completed window. */
    values: Float64Array;
  }
>;

/**
 * Rolling greeks derived from the Rust schema, with numeric columns exposed as
 * typed arrays aligned with the generated window-end dates.
 */
export type RollingGreeks = WithFields<
  generated.analytics.RollingGreeks,
  {
    /** Annualized Jensen alpha at each window end, as decimal fractions. */
    alphas: Float64Array;
    /** OLS beta at each window end. */
    betas: Float64Array;
  }
>;

// --- features ---------------------------------------------------------------

/**
 * Feature observation: a finite number, or `null` for a missing value.
 */
export type FeatureValue = number | null;
/**
 * Operation-specific parameter object passed to feature transforms.
 */
export type FeatureParams = Record<string, unknown>;

/**
 * Exported class; construct instances via `CopulaSpec.build()` (no public `new`).
 */
export interface CopulaClass {
  /**
   * JavaScript prototype of `Copula`; construct instances via `CopulaSpec.build()`.
   */
  readonly prototype: Copula;
}

/**
 * Exported class; construct instances via `RecoverySpec.build()` (no public `new`).
 */
export interface RecoveryModelClass {
  /**
   * JavaScript prototype of `RecoveryModel`; construct instances via `RecoverySpec.build()`.
   */
  readonly prototype: RecoveryModel;
}

/**
 * Constructor and factory functions of `LatentFactorKind`.
 */
export interface LatentFactorKindClass {
  /**
   * JavaScript prototype of `LatentFactorKind`; instances are returned by other `correlation` calls.
   */
  readonly prototype: LatentFactorKind;
}

/**
 * Convergence and reproducibility diagnostics for a Monte Carlo valuation.
 */
export type MonteCarloValuationDetails = generated.valuations.MonteCarloValuationDetails;

/**
 * Model-specific native detail of a valuation, one variant per model family.
 */
export type ValuationDetails = generated.valuations.ValuationDetails;

/**
 * The credit-model keys of a structured-credit deal or asset-backed facility (Rust `CreditModelConfig`); on an instrument they sit beside its own keys.
 */
export type CreditModelConfig = generated.valuations.CreditModelConfig;

/**
 * Chronological composite history rows returned by `valuations.composite.history` and `historyFromSpec`.
 */
export type CompositeHistoryResult = CompositeHistoryRow[];

/**
 * Members shared by every FX instrument handle (`id`, `toJson`, `price`).
 */
export interface FxHandle extends WasmOwned {
  /**
   * Instrument identifier (mirrors the Python typed wrappers' `id` property).
   */
  readonly id: string;
  /**
   * Serialize to the canonical `finstack_quant.instrument/1` envelope.
   * @returns Compact canonical instrument envelope, byte-identical to the Python `to_json()` of the same instrument and accepted by `fromJson` and `priceInstrument`.
   * @throws Error - Throws a JavaScript exception if the instrument cannot be serialized.
   */
  toJson(): string;
  /**
   * Price this FX instrument against the supplied market.
   * @param marketJson - Canonical market-context JSON supplying curves, quotes, and FX data.
   * @param asOf - ISO-8601 valuation date used to select market inputs and date-dependent cashflows.
   * @param model - Optional pricing-model identifier; omit to use the instrument's default model.
   * @param metrics - Optional canonical metric IDs such as `"delta"`, `"vega"`, `"hvar"`, or `"expected_shortfall"`. Omit, `null`, or `undefined` for a valuation-only result.
   * @param extras - Optional `PriceExtras` (plain object or JSON text); omit, `null`, or `undefined` for none. Keys, each optional: `metric_pricing_overrides` - a `MetricPricingOverrides` JSON object patch applied before validation (only supplied fields replace stored overrides, `bump_config` fields merge, an explicit `null` clears a nullable field; omitted keeps the envelope configuration); `market_history` - a `MarketHistory` object required by historical risk metrics such as `"hvar"` (omitted prices without history); `explain` - boolean, default `false`; `true` attaches a step trace as `result.explanation`. Optional `capture` retains paths or a bounded tree window from the base price.
   * @returns Structured `ValuationResult` for the selected model; a Monte Carlo seed is a decimal string.
   * @throws Error - Throws a JavaScript exception if the instrument, market or `extras` JSON is invalid (including an unknown `extras` key); `metrics` is not a string array; `asOf`, `model`, or a metric identifier is invalid; required market data is missing; pricing or a metric calculation fails; or the valuation cannot be converted to JavaScript.
   */
  price(
    marketJson: JsonInput,
    asOf: string,
    model?: string | null,
    metrics?: string[] | null,
    extras?: generated.valuations.PriceExtras | JsonInput | null
  ): ValuationResult;
}

/**
 * Factories for typed FX instrument handles. A bare spec becomes a handle
 * through `fromJson(valuations.instruments.instrumentEnvelopeFromSpec(type, spec))`.
 * @example
 * ```typescript
 * import init, { valuations } from "finstack-quant-wasm";
 * await init();
 * const envelope = valuations.instruments.instrumentEnvelopeFromSpec("fx_spot", {
 *   id: "EURUSD-SPOT",
 *   base_currency: "EUR",
 *   quote_currency: "USD",
 *   settlement_date: "2025-01-17",
 *   quoted_spot: 1.1,
 *   notional: { amount: "1000000", currency: "EUR" },
 *   attributes: {},
 * });
 * const spot = valuations.instruments.FxSpot.fromJson(envelope);
 * console.log(JSON.parse(spot.toJson()).instrument.type);
 * spot.free();
 * ```
 */
export interface FxConstructor<T extends FxHandle> {
  /**
   * JavaScript prototype of the FX class; instances come from the static factories, not `new`.
   */
  readonly prototype: T;
  /**
   * Parse an FX instrument handle from canonical JSON.
   * @param json - Canonical FX instrument JSON accepted by `fromJson`.
   * @returns A typed FX instrument handle.
   */
  fromJson(json: JsonInput): T;
}

/**
 * Constructor and factory functions of `WorkoutLgdBuilder`.
 */
export interface WorkoutLgdBuilderClass {
  /**
   * JavaScript prototype of `WorkoutLgdBuilder`; instances are returned by other `credit` calls.
   */
  readonly prototype: WorkoutLgdBuilder;
}

/**
 * A structured input: JSON text, or the equivalent plain object or array.
 *
 * Objects are written to JSON by the binding before Rust parses them, so the
 * Rust type's unknown-field checks apply either way. `NaN`/`Infinity`, array
 * holes, functions, `bigint` values, `Map`/`Date`/class instances and WASM
 * handles throw a `TypeError` with `kind: "invalid_type"`; typed arrays are
 * written as arrays.
 *
 * The object arm is `object`, not `Record<string, unknown>`, so a value typed
 * as one of the generated interfaces (the `FinancialModelSpec` a builder
 * returns, a `MarketContextState`) is accepted without a cast.
 */
export type JsonInput = string | object;

// --- portfolio -------------------------------------------------------------

/**
 * Browser-native materialization input accepted without Node.js APIs.
 */
export type MaterializationBundleInput = string | Uint8Array;

/**
 * Error kind carried by every structured error the package throws.
 *
 * Mirrors Rust `finstack_quant_core::error::ErrorKind` (`not_found`,
 * `validation`, `computation`), which the Python binding maps to `KeyError`,
 * `ValueError` and `RuntimeError`. `invalid_type` marks a JavaScript argument
 * of the wrong type, thrown as a `TypeError` (Python raises `TypeError`).
 */
export type FinstackErrorKind = 'not_found' | 'validation' | 'computation' | 'invalid_type';

/**
 * Structured error thrown by the namespace functions and handle methods.
 *
 * `name` is `'FinstackError'`, or `'TypeError'` for an argument of the wrong
 * JavaScript type (`kind` `'invalid_type'`). `kind` is decided by the Rust
 * error type, never by the message text. `code` refines `kind` where the Rust
 * error defines one (portfolio contract failures: `'report'`,
 * `'limit_exceeded'`).
 */
export interface FinstackError extends Error {
  /**
   * `'FinstackError'`, or `'TypeError'` for a wrong-type argument.
   */
  name: 'FinstackError' | 'TypeError';
  /**
   * Rust-owned error kind.
   */
  kind: FinstackErrorKind;
  /**
   * Stable machine-readable refinement of `kind`, when the Rust error defines one.
   */
  code?: string;
}

/**
 * Structured error thrown by `calibration.calibrate`, `validateCalibration`,
 * `dryRun`.
 *
 * `kind` and `step_id` are independent: never use a step id as the category.
 */
export interface CalibrationEnvelopeError extends Error {
  /**
   * Stable public error class name.
   */
  name: 'CalibrationEnvelopeError';
  /**
   * Rust-owned execution category, such as `'strict_load'` or `'solver_not_converged'`.
   */
  kind: string;
  /**
   * Execution stage that failed.
   */
  stage: 'ingestion' | 'configuration' | 'context' | 'preflight' | 'target' | 'solver';
  /**
   * Offending step id, or `undefined` for a plan-wide failure.
   */
  step_id?: string;
  /**
   * Structured solver fit diagnostics, or `undefined` when unavailable.
   */
  solver_diagnostics?: Record<string, unknown>;
  /**
   * Strict-load diagnostics; empty unless ingestion rejected the document.
   */
  diagnostics: StrictLoadDiagnostic[];
  /**
   * JSON-serialized stable execution-error payload.
   */
  details: string;
  /**
   * The same stable execution-error payload as a structured object.
   */
  cause: unknown;
}

/**
 * Typed error thrown when a persisted contract cannot be loaded.
 *
 * A `FinstackError`-shaped error with a distinct `name`, `kind` `'validation'`
 * and a `code`.
 */
export interface ContractValidationError extends Error {
  /**
   * Stable public error class name.
   */
  name: 'ContractValidationError';
  /**
   * Rust error kind; a contract that cannot be loaded is always a validation failure.
   */
  kind: 'validation';
  /**
   * Rust error code: `"report"` when structured diagnostics are attached,
   * `"limit_exceeded"` when a resource limit was breached.
   */
  code: 'report' | 'limit_exceeded';
  /**
   * Structured diagnostics when `code` is `"report"`.
   */
  report?: ValidationReport;
}

/**
 * Successful strict materialization result.
 */
export interface PortfolioMaterializationResult {
  /**
   * Reusable WebAssembly portfolio handle.
   */
  portfolio: Portfolio;
  /**
   * Structured counts, diagnostics, cache hits, and phase timings.
   */
  report: MaterializationReport;
}

/** Native authoring fields for the `discount` calibration step. */
export type DiscountCurveParams = Omit<Extract<CalibrationStepInput, { kind: 'discount' }>, 'kind'>;
/** Native authoring fields for the `forward` calibration step. */
export type ForwardCurveParams = Omit<Extract<CalibrationStepInput, { kind: 'forward' }>, 'kind'>;
/** Native authoring fields for the `hazard` calibration step. */
export type HazardCurveParams = Omit<Extract<CalibrationStepInput, { kind: 'hazard' }>, 'kind'>;
/** Native authoring fields for the `inflation` calibration step. */
export type InflationCurveParams = Omit<
  Extract<CalibrationStepInput, { kind: 'inflation' }>,
  'kind'
>;
/** Native authoring fields for the `vol_surface` calibration step. */
export type VolSurfaceParams = Omit<Extract<CalibrationStepInput, { kind: 'vol_surface' }>, 'kind'>;
/** Native authoring fields for the `swaption_vol` calibration step. */
export type SwaptionVolParams = Omit<
  Extract<CalibrationStepInput, { kind: 'swaption_vol' }>,
  'kind'
>;
/** Native authoring fields for the `base_correlation` calibration step. */
export type BaseCorrelationParams = Omit<
  Extract<CalibrationStepInput, { kind: 'base_correlation' }>,
  'kind'
>;
/** Native authoring fields for the `student_t` calibration step. */
export type StudentTParams = Omit<Extract<CalibrationStepInput, { kind: 'student_t' }>, 'kind'>;
/** Native authoring fields for the `hull_white` calibration step. */
export type HullWhiteStepParams = Omit<
  Extract<CalibrationStepInput, { kind: 'hull_white' }>,
  'kind'
>;
/** Native authoring fields for the `cap_floor_hull_white` calibration step. */
export type CapFloorHullWhiteStepParams = Omit<
  Extract<CalibrationStepInput, { kind: 'cap_floor_hull_white' }>,
  'kind'
>;
/** Native authoring fields for the `svi_surface` calibration step. */
export type SviSurfaceParams = Omit<Extract<CalibrationStepInput, { kind: 'svi_surface' }>, 'kind'>;
/** Native authoring fields for the `xccy_basis` calibration step. */
export type XccyBasisParams = Omit<Extract<CalibrationStepInput, { kind: 'xccy_basis' }>, 'kind'>;
/** Native authoring fields for the `parametric` calibration step. */
export type ParametricCurveParams = Omit<
  Extract<CalibrationStepInput, { kind: 'parametric' }>,
  'kind'
>;
