import type {
  core,
  covenants,
  statements,
  statements_analytics,
} from "finstack-quant-wasm";
import type {
  CovenantsApi,
  StatementCovenantAssessmentRequest,
} from "../finstack-contract";
import type { ServiceContext } from "./context";

/** Native classes and verified routes used by the covenant worker. */
export type CovenantsNative = {
  core: Pick<typeof core, "MarketContext">;
  covenants: Pick<typeof covenants, "covenantTemplate" | "CovenantEngine">;
  statements: Pick<typeof statements, "Evaluator">;
  statements_analytics: Pick<
    typeof statements_analytics,
    "assessStatementCovenants" | "forecastStatementCovenants"
  >;
};

function evaluateObservations(
  native: CovenantsNative,
  req: StatementCovenantAssessmentRequest,
) {
  const observedThrough: unknown = JSON.parse(req.specJson)?.observed_through;
  if (typeof observedThrough !== "string")
    throw new TypeError(
      "Supply the statement covenant specification's observation cutoff",
    );
  const evaluator = new native.statements.Evaluator();
  const emptyMarket =
    req.marketJson === undefined ? new native.core.MarketContext() : undefined;
  try {
    return evaluator.evaluateWithMarket(
      req.modelJson,
      req.marketJson ?? emptyMarket!.toJson(),
      req.asOf ?? observedThrough,
      observedThrough,
    );
  } finally {
    emptyMarket?.free();
    evaluator.free();
  }
}

/** CovenantsApi over the covenants facade namespace and verified statement routes. */
export function createCovenantsService(
  native: CovenantsNative,
  context: ServiceContext,
): CovenantsApi {
  return {
    covenantTemplate(request) {
      return context.result(() => native.covenants.covenantTemplate(request));
    },
    validateCovenantEngine(json) {
      return context.result(() => {
        const engine = native.covenants.CovenantEngine.fromJson(json);
        try {
          engine.validate();
          return engine.toJson();
        } finally {
          engine.free();
        }
      });
    },
    assessStatementCovenants(request) {
      return context.result(() => {
        const engine = native.covenants.CovenantEngine.fromJson(
          request.engineJson,
        );
        try {
          return native.statements_analytics.assessStatementCovenants(
            engine,
            request.modelJson,
            evaluateObservations(native, request),
            request.specJson,
          );
        } finally {
          engine.free();
        }
      });
    },
    forecastStatementCovenants(request) {
      return context.result(() => {
        const engine = native.covenants.CovenantEngine.fromJson(
          request.engineJson,
        );
        try {
          return native.statements_analytics.forecastStatementCovenants(
            engine,
            request.modelJson,
            evaluateObservations(native, request),
            request.specJson,
            request.configJson,
          );
        } finally {
          engine.free();
        }
      });
    },
  };
}
