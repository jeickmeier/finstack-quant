import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './portfolio/schema.js';

// Rust `Portfolio::from_materialization` / `validate_materialization` borrow a
// cache; the published statics make it optional (the Rust parameter is
// declared optional for TypeScript). wasm-bindgen 0.2.130 cannot
// express an optional borrowed handle (`Option<&T>`), and an owned
// `Option<InstrumentArtifactCache>` would consume the caller's reusable JS
// handle, so the omitted case lives here. Omitted, `undefined` or `null` means
// a per-call cache with the Rust default bounds (the Python `cache=None`
// twin). The statics are patched in place so the namespace keeps exporting
// the one `Portfolio` class that wasm-bindgen instantiates. The `= undefined`
// default keeps `Function.length` at the declared required arity (1).
const withCache =
  (call) =>
  (bundle, cache = undefined) => {
    if (cache != null) {
      return call(bundle, cache);
    }
    const ephemeral = new wasm.InstrumentArtifactCache();
    try {
      return call(bundle, ephemeral);
    } finally {
      ephemeral.free();
    }
  };
wasm.Portfolio.fromMaterialization = withCache(
  wasm.Portfolio.fromMaterialization.bind(wasm.Portfolio)
);
wasm.Portfolio.validateMaterialization = withCache(
  wasm.Portfolio.validateMaterialization.bind(wasm.Portfolio)
);

/**
 * Namespaced TypeScript entry points for portfolio calculations and types.
 * @example
 * ```typescript
 * import init, { portfolio } from "finstack-quant-wasm";
 * await init();
 * const cache = new portfolio.InstrumentArtifactCache(32);
 * console.log(cache.size);
 * cache.free();
 * ```
 */
export const portfolio = {
  InstrumentArtifactCache: wasm.InstrumentArtifactCache,
  Portfolio: wasm.Portfolio,
  Position: wasm.Position,
  FactorModel: wasm.FactorModel,
  girrQuoteDelta: wasm.girrQuoteDelta,
  csrQuoteDelta: wasm.csrQuoteDelta,
  instrumentExposureProfile: wasm.instrumentExposureProfile,
  portfolioExposureProfile: wasm.portfolioExposureProfile,
  portfolioFrtbSensitivities: wasm.portfolioFrtbSensitivities,
  portfolioMargin: wasm.portfolioMargin,
  brinsonFachler: wasm.brinsonFachler,
  carinoLink: wasm.carinoLink,
  brinsonLinked: wasm.brinsonLinked,
  campisiAttribution: wasm.campisiAttribution,
  campisiCarinoLink: wasm.campisiCarinoLink,
  fiAttributionResultReconciliationCheck: wasm.fiAttributionResultReconciliationCheck,
  cellReturnsFromReference: wasm.cellReturnsFromReference,
  cellReturnsFromCurves: wasm.cellReturnsFromCurves,
  excessReturns: wasm.excessReturns,
  gridAttribution: wasm.gridAttribution,
  gridCarinoLink: wasm.gridCarinoLink,
  factorBrinsonAttribution: wasm.factorBrinsonAttribution,
  twrrModifiedDietz: wasm.twrrModifiedDietz,
  twrrLinked: wasm.twrrLinked,
  mwrXirr: wasm.mwrXirr,
  mwrXirrFromPeriod: wasm.mwrXirrFromPeriod,
  aggregateMetrics: wasm.aggregateMetrics,
  portfolioResultNew: wasm.portfolioResultNew,
  portfolioMetricsSeries: wasm.portfolioMetricsSeries,
  aggregateByBook: wasm.aggregateByBook,
  valuePortfolio: wasm.valuePortfolio,
  valuePortfolioWithMetrics: wasm.valuePortfolioWithMetrics,
  aggregateFullCashflows: wasm.aggregateFullCashflows,
  netInCurrencyByDate: wasm.netInCurrencyByDate,
  collapseToBaseByDateKind: wasm.collapseToBaseByDateKind,
  applyScenarioAndRevalue: wasm.applyScenarioAndRevalue,
  attributeScenarioPnl: wasm.attributeScenarioPnl,
  scenarioPnl: wasm.scenarioPnl,
  historicalRiskSource: wasm.historicalRiskSource,
  scenarioPnlTotalReturn: wasm.scenarioPnlTotalReturn,
  optimizePortfolio: wasm.optimizePortfolio,
  rebalanceFromSpec: wasm.rebalanceFromSpec,
  replayPortfolio: wasm.replayPortfolio,
  computeFactorSensitivities: wasm.computeFactorSensitivities,
  computePnlProfiles: wasm.computePnlProfiles,
  // Takes the computeFactorSensitivities wire object; malformed dimensions
  // throw a validation Error.
  PortfolioBuilder: wasm.PortfolioBuilder,
  allocateWeights: wasm.allocateWeights,
  validateWeightAllocationResult: wasm.validateWeightAllocationResult,
  creditAllocation: wasm.creditAllocation,
  creditPolicies: wasm.creditPolicies,
  buildCreditVolReport: wasm.buildCreditVolReport,
  validateCreditVolReport: wasm.validateCreditVolReport,
  // Raw export is prefixed: `primitiveExposures` is also the composite
  // namespace name (valuations.composite), so the raw names must differ.
  primitiveExposures: wasm.portfolioPrimitiveExposures,
  attributePortfolioPnl: wasm.attributePortfolioPnl,
  attributePortfolioPnlWithReport: wasm.attributePortfolioPnlWithReport,
  // Rust methods on result types; WASM results are plain objects, so each
  // takes the object (or its JSON) as the first argument.
  portfolioAttributionExplainText: wasm.portfolioAttributionExplainText,
  portfolioAttributionPctOfTotal: wasm.portfolioAttributionPctOfTotal,
  portfolioAttributionExplainedPctOfTotal: wasm.portfolioAttributionExplainedPctOfTotal,
  portfolioAttributionPctOfTotalByBucket: wasm.portfolioAttributionPctOfTotalByBucket,
  portfolioAttributionReconciliationCheck: wasm.portfolioAttributionReconciliationCheck,
  portfolioValuationGetPositionValue: wasm.portfolioValuationGetPositionValue,
  portfolioValuationGetEntityValue: wasm.portfolioValuationGetEntityValue,
  portfolioMetricsGetMetric: wasm.portfolioMetricsGetMetric,
  portfolioMetricsGetPositionMetrics: wasm.portfolioMetricsGetPositionMetrics,
  portfolioMetricsGetTotal: wasm.portfolioMetricsGetTotal,
  portfolioOptimizationResultNewPositionTrades: wasm.portfolioOptimizationResultNewPositionTrades,
  portfolioOptimizationResultBindingConstraints: wasm.portfolioOptimizationResultBindingConstraints,
  portfolioOptimizationResultToTradeList: wasm.portfolioOptimizationResultToTradeList,
  portfolioOptimizationResultIsFeasible: wasm.portfolioOptimizationResultIsFeasible,
  optimizationStatusIsFeasible: wasm.optimizationStatusIsFeasible,
  portfolioMetricsRequireTotal: wasm.portfolioMetricsRequireTotal,
  constraintExposureLimit: wasm.constraintExposureLimit,
  constraintExposureMinimum: wasm.constraintExposureMinimum,
  constraintLabel: wasm.constraintLabel,
  schema,
};
