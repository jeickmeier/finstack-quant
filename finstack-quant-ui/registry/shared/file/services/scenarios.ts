import type { attribution, scenarios } from "finstack-quant-wasm";
import type { ScenariosApi } from "../finstack-contract";
import type { ServiceContext } from "./context";
/** scenarios facade members this slice reads. */
export type ScenariosNative = {
  scenarios: Pick<
    typeof scenarios,
    | "parseScenarioSpec"
    | "applyMarketScenario"
    | "computeHorizonReturn"
    | "horizonResultExplainText"
    | "listBuiltinTemplateMetadata"
    | "buildFromTemplate"
    | "buildTemplateComponent"
    | "composeScenarios"
  >;
  attribution: Pick<typeof attribution, "pnlAttributionPctOfTotalByBucket">;
};
/** ScenariosApi over the scenarios facade namespace. */
export function createScenariosService(
  native: ScenariosNative,
  context: ServiceContext,
): ScenariosApi {
  const api = native.scenarios;
  return {
    applyMarketScenario(request) {
      return context.result(() =>
        api.applyMarketScenario(
          request.scenarioJson,
          request.marketJson,
          request.asOf,
          request.instrumentJson,
        ),
      );
    },
    horizonReturn(request) {
      return context.result(() => {
        // Omitted method, config and calendar stay unset so Rust applies its defaults.
        const report = api.computeHorizonReturn(
          request.instrumentJson,
          request.marketJson,
          request.asOf,
          request.scenarioJson,
          request.method ?? undefined,
          undefined,
          request.calendarId ?? undefined,
        );
        return {
          report,
          explain: api.horizonResultExplainText(report),
          attributionBuckets:
            native.attribution.pnlAttributionPctOfTotalByBucket(
              report.attribution,
            ),
        };
      });
    },
    parseScenarioSpec(json) {
      return context.result(() => JSON.stringify(api.parseScenarioSpec(json)));
    },
    listBuiltinTemplateMetadata() {
      return context.result(() => api.listBuiltinTemplateMetadata());
    },
    buildFromTemplate(templateId) {
      return context.result(() => api.buildFromTemplate(templateId));
    },
    buildTemplateComponent(request) {
      return context.result(() =>
        api.buildTemplateComponent(request.templateId, request.componentId),
      );
    },
    composeScenarios(specJsons) {
      // Each text is parsed for transport only; Rust validates and composes.
      return context.result(() =>
        api.composeScenarios(specJsons.map((json) => JSON.parse(json))),
      );
    },
  };
}
