import type {
  core,
  statements,
  statements_analytics,
} from "finstack-quant-wasm";
import type { core as coreWire } from "finstack-quant-wasm/types";
import type { GoalSeekRequest, StatementsApi } from "../finstack-contract";
import { attempt, type ServiceContext } from "./context";
/** statements and statements_analytics facade members this slice reads. */
export type StatementsNative = {
  core: Pick<typeof core, "MarketContext">;
  statements: Pick<
    typeof statements,
    | "validateFinancialModelJson"
    | "validateCheckSuiteSpecJson"
    | "parseAndCompile"
    | "parseFormula"
    | "Evaluator"
    | "statementResultRollup"
    | "rollupSpecDeclaredMethods"
    | "monteCarloBreachProbability"
    | "statementResultToTableWide"
    | "statementResultToTableLong"
    | "validateNormalizationConfigJson"
    | "normalize"
  >;
  statements_analytics: Pick<
    typeof statements_analytics,
    | "explainFormula"
    | "DependencyTracer"
    | "runChecks"
    | "runThreeStatementChecks"
    | "runCreditUnderwritingChecks"
    | "evaluateScenarioSet"
    | "scenarioDiff"
    | "scenarioSetTrace"
    | "creditAssessment"
    | "plSummaryReport"
    | "evaluateDcfFromResults"
    | "dcfSensitivityOnResults"
    | "evaluateLbo"
    | "capitalStructureSummary"
    | "relativeValueReport"
    | "runSensitivity"
    | "generateTornadoEntries"
    | "goalSeek"
    | "runVariance"
    | "varianceBridge"
    | "backtestForecast"
    | "wacc"
  >;
};
/** StatementsApi over the statements and statements_analytics facade namespaces. */
export function createStatementsService(
  native: StatementsNative,
  context: ServiceContext,
): StatementsApi {
  return {
    validateStatementModel(json) {
      return context.result(() =>
        native.statements.validateFinancialModelJson(json),
      );
    },
    validateStatementFormula(formula) {
      return context.result(() => {
        native.statements.parseAndCompile(formula);
        return native.statements.parseFormula(formula);
      });
    },
    validateCheckSuiteSpec(json) {
      return context.result(() =>
        native.statements.validateCheckSuiteSpecJson(json),
      );
    },
    evaluateStatement(request) {
      return context.result(() => {
        const evaluator = new native.statements.Evaluator();
        try {
          if (request.marketJson !== undefined || request.asOf !== undefined) {
            if (request.marketJson === undefined || request.asOf === undefined)
              throw new TypeError(
                "Statement market JSON and as-of date must be supplied together",
              );
            return evaluator.evaluateWithMarket(
              request.modelJson,
              request.marketJson,
              request.asOf,
              "full_snapshot",
            );
          }
          return evaluator.evaluate(request.modelJson);
        } finally {
          evaluator.free();
        }
      });
    },
    explainStatement(request) {
      return context.result(() =>
        native.statements_analytics.explainFormula(
          request.modelJson,
          request.resultsJson,
          request.nodeId,
          request.period,
        ),
      );
    },
    traceStatement(request) {
      return context.result(() => {
        const tracer = new native.statements_analytics.DependencyTracer(
          request.modelJson,
        );
        try {
          return tracer.dependencyTree(request.nodeId);
        } finally {
          tracer.free();
        }
      });
    },
    runChecks(request) {
      return context.result(() =>
        native.statements_analytics.runChecks(
          request.modelJson,
          native.statements.validateCheckSuiteSpecJson(request.suiteSpecJson),
          request.resultsJson,
        ),
      );
    },
    runThreeStatementChecks(request) {
      return context.result(() =>
        native.statements_analytics.runThreeStatementChecks(
          request.modelJson,
          request.mappingJson,
          request.resultsJson,
        ),
      );
    },
    runCreditUnderwritingChecks(request) {
      return context.result(() =>
        native.statements_analytics.runCreditUnderwritingChecks(
          request.modelJson,
          request.mappingJson,
          request.resultsJson,
        ),
      );
    },
    evaluateStatementScenarios(request) {
      return context.result(() =>
        native.statements_analytics.evaluateScenarioSet(
          request.modelJson,
          request.scenarioSetJson,
          request.marketJson,
          request.asOf,
          request.observationCutoff,
        ),
      );
    },
    diffStatementScenarios(request) {
      return context.result(() =>
        request.pairs.map((pair) =>
          native.statements_analytics.scenarioDiff(
            request.resultsJson,
            pair.baseline,
            pair.comparison,
            [...request.metrics],
            [...request.periods],
          ),
        ),
      );
    },
    traceStatementScenario(request) {
      return context.result(() =>
        native.statements_analytics.scenarioSetTrace(
          request.scenarioSetJson,
          request.scenario,
        ),
      );
    },
    creditAssessment(request) {
      return context.result(() =>
        native.statements_analytics.creditAssessment(
          request.resultsJson,
          request.period,
        ),
      );
    },
    plSummaryReport(request) {
      return context.result(() =>
        native.statements_analytics.plSummaryReport(
          request.resultsJson,
          [...request.lineItems],
          [...request.periods],
        ),
      );
    },
    validateNormalizationConfig(json) {
      return context.result(() =>
        native.statements.validateNormalizationConfigJson(json),
      );
    },
    normalize(request) {
      return context.result(() =>
        native.statements.normalize(request.resultJson, request.configJson),
      );
    },
    statementResultToTableWide(resultJson) {
      return context.result(() =>
        native.statements.statementResultToTableWide(resultJson),
      );
    },
    statementResultToTableLong(resultJson) {
      return context.result(() =>
        native.statements.statementResultToTableLong(resultJson),
      );
    },
    wacc(request) {
      return context.result(() => native.statements_analytics.wacc(request));
    },
    evaluateDcf({ modelJson, request, marketJson, shocks }) {
      return context.result(() => {
        const evaluator = new native.statements.Evaluator();
        let emptyMarket:
          InstanceType<typeof native.core.MarketContext> | undefined;
        try {
          const market =
            marketJson ??
            (emptyMarket = new native.core.MarketContext()).toJson();
          const { as_of, observed_through } = request.cut;
          const statement = evaluator.evaluateWithMarket(
            modelJson,
            market,
            as_of,
            observed_through,
          );
          const valuation = native.statements_analytics.evaluateDcfFromResults(
            modelJson,
            statement,
            request,
          );
          if (shocks === undefined) return { valuation };
          const sensitivity = attempt(() =>
            native.statements_analytics.dcfSensitivityOnResults(
              modelJson,
              statement,
              request,
              shocks,
            ),
          );
          return { valuation, sensitivity };
        } finally {
          evaluator.free();
          emptyMarket?.free();
        }
      });
    },
    evaluateLbo(request) {
      return context.result(() =>
        native.statements_analytics.evaluateLbo(
          request.modelJson,
          request.requestJson,
        ),
      );
    },
    capitalStructureSummary(request) {
      return context.result(() =>
        native.statements_analytics.capitalStructureSummary(
          request.resultJson,
          request.modelJson,
          request.configJson,
        ),
      );
    },
    relativeValueReport(request) {
      return context.result(() =>
        native.statements_analytics.relativeValueReport(
          request.subjectJson,
          request.universeJson,
          request.configJson,
        ),
      );
    },
    runSensitivity(request) {
      return context.result(() => {
        const api = native.statements_analytics;
        const result = api.runSensitivity(request.modelJson, request.config);
        return {
          result,
          tornado: api.generateTornadoEntries(
            result,
            request.targetMetric,
            request.period,
          ),
        };
      });
    },
    goalSeek(request) {
      // The Rust goal-seek boundary validates codes authored in the form.
      const toAmount = (value: GoalSeekRequest["targetValue"]) =>
        typeof value === "number"
          ? value
          : {
              amount: value.amount,
              currency: value.currency as coreWire.Currency,
            };
      return context.result(() =>
        native.statements_analytics.goalSeek(
          request.modelJson,
          {
            target: { node: request.targetNode, period: request.targetPeriod },
            target_value: toAmount(request.targetValue),
            target_tolerance: toAmount(request.targetTolerance),
            driver: { node: request.driverNode, period: request.driverPeriod },
            driver_tolerance: request.driverTolerance,
            max_iterations: request.maxIterations,
            as_of: request.asOf,
            observed_through: request.observedThrough,
            update_model: request.updateModel,
            search: {
              kind: "bracket",
              lower: request.bounds[0],
              upper: request.bounds[1],
            },
          },
          request.marketJson,
        ),
      );
    },
    runVariance(request) {
      return context.result(() =>
        native.statements_analytics.runVariance(
          request.baseJson,
          request.comparisonJson,
          request.configJson,
        ),
      );
    },
    varianceBridge(request) {
      return context.result(() =>
        native.statements_analytics.varianceBridge(
          request.baseJson,
          request.comparisonJson,
          request.targetMetric,
          request.period,
          [...request.drivers],
          request.baselineLabel,
          request.comparisonLabel,
        ),
      );
    },
    backtestForecast(request) {
      return context.result(() =>
        native.statements_analytics.backtestForecast(
          [...request.actual],
          [...request.forecast],
        ),
      );
    },
    evaluateMonteCarlo(request) {
      return context.result(() => {
        const evaluator = new native.statements.Evaluator();
        try {
          return evaluator.evaluateMonteCarlo(
            request.modelJson,
            request.configJson,
          );
        } finally {
          evaluator.free();
        }
      });
    },
    monteCarloBreachProbability(request) {
      // Rust's None (no path data for the metric) crosses as undefined; the envelope carries null.
      return context.result(
        () =>
          native.statements.monteCarloBreachProbability(
            request.resultsJson,
            request.metric,
            request.threshold,
          ) ?? null,
      );
    },
    rollupStatement(request) {
      return context.result(() =>
        native.statements.statementResultRollup(
          request.resultsJson,
          request.modelJson,
          request.specJson,
        ),
      );
    },
    defaultRollupSpec(request) {
      return context.result(() =>
        native.statements.rollupSpecDeclaredMethods(
          request.modelJson,
          request.frequency,
        ),
      );
    },
  };
}
