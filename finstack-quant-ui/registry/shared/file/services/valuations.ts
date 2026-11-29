import type { valuations } from "finstack-quant-wasm";
import type { valuations as wire } from "finstack-quant-wasm/types";
import { exportValuation } from "@/lib/finstack/host";
import {
  errorValue,
  resolveModel,
  type ValuationsApi,
} from "../finstack-contract";
import { attempt, type ServiceContext } from "./context";
/** valuations facade members this slice reads. */
export type ValuationsNative = {
  valuations: Pick<typeof valuations, "valuationResultToJson"> & {
    instruments: Pick<
      typeof valuations.instruments,
      | "validateInstrumentJson"
      | "ParsedInstrument"
      | "trancheCashflowsTable"
      | "trancheScenarioTable"
      | "trancheMetrics"
      | "trancheOas"
      | "trancheDiscountMargin"
      | "trancheBreakevenCdr"
      | "StructuredCredit"
      | "listModelsGrouped"
      | "metricsForInstrument"
      | "metricMetadata"
      | "priceDriverFields"
      | "trancheMetricFieldUnits"
      | "trancheSolveFieldUnits"
      | "scenarioTableFieldUnits"
      | "simulationFieldUnits"
      | "equityMetricsFieldUnits"
      | "Bond"
      | "bondWorkoutLadder"
      | "ConvertibleBond"
      | "convertibleSpotLadder"
      | "computeQuotes"
      | "poolReport"
      | "poolReportFieldUnits"
      | "bondQuoteSetFieldUnits"
      | "standardDealFamilies"
    >;
  };
};
/**
 * The native pricing extras from the request's market-history JSON text.
 */
function historyExtras(marketHistory: string | null | undefined) {
  return {
    market_history:
      marketHistory == null ? undefined : JSON.parse(marketHistory),
  };
}

/** Decode the patch text from the pricing editor before native preparation. */
function metricPricingPatch(
  text: string | null | undefined,
): wire.MetricPricingOverridesPatch | undefined {
  return text == null ? undefined : JSON.parse(text);
}
/** ValuationsApi over the valuations facade namespace and the shared market cache. */
export function createValuationsService(
  native: ValuationsNative,
  context: ServiceContext,
): ValuationsApi {
  const instruments = native.valuations.instruments;
  type Prepared = InstanceType<typeof instruments.ParsedInstrument>;
  function withPrepared<T>(
    instrumentJson: string,
    overrides: string | null | undefined,
    call: (instrument: Prepared) => T,
  ): T {
    const instrument = new instruments.ParsedInstrument(
      instrumentJson,
      metricPricingPatch(overrides),
    );
    try {
      return call(instrument);
    } finally {
      instrument.free();
    }
  }
  type Deal = ReturnType<typeof instruments.StructuredCredit.fromJson>;
  /** Load the deal once per call and free its handle whatever the native call does. */
  function withDeal<T>(instrumentJson: string, call: (deal: Deal) => T): T {
    const deal = instruments.StructuredCredit.fromJson(instrumentJson);
    try {
      return call(deal);
    } finally {
      deal.free();
    }
  }
  return {
    price(request) {
      return context.result(() =>
        withPrepared(
          request.instrumentJson,
          request.metricPricingOverrides,
          (instrument) =>
            instrument.price(
              context.market(request.marketJson).handle,
              request.asOf,
              resolveModel(request.model),
              request.metrics == null ? request.metrics : [...request.metrics],
              historyExtras(request.marketHistory),
            ),
        ),
      );
    },
    metricValues(request) {
      return context.result(() =>
        withPrepared(
          request.instrumentJson,
          request.metricPricingOverrides,
          (instrument) => {
            const market = context.market(request.marketJson).handle;
            if (request.metrics.length === 0) return [];
            const values = attempt(() =>
              instrument.metricValues(
                market,
                request.asOf,
                [...request.metrics],
                resolveModel(request.model),
                historyExtras(request.marketHistory),
              ),
            );
            if (!values.ok)
              return request.metrics.map((metric) => ({
                metric,
                value: values,
              }));
            return values.value.map(({ metric, value }) => ({
              metric,
              value: value.ok
                ? value
                : { ok: false, error: errorValue(value.error) },
            }));
          },
        ),
      );
    },
    validate(instrumentJson) {
      return context.result(() =>
        instruments.validateInstrumentJson(instrumentJson),
      );
    },
    cashflows(request) {
      return context.result(() =>
        withPrepared(request.instrumentJson, undefined, (instrument) =>
          instrument.cashflows(
            context.market(request.marketJson).handle,
            request.asOf,
            resolveModel(request.model),
          ),
        ),
      );
    },
    standardDealFamilies: () =>
      context.result(() => instruments.standardDealFamilies()),
    newStandardDeal(request) {
      return context.result(() => {
        const deal = instruments.StructuredCredit.newStandard(
          request.dealType,
          request.paramsJson,
        );
        try {
          return deal.toJson();
        } finally {
          deal.free();
        }
      });
    },
    dealTranches(instrumentJson) {
      return context.result(() =>
        withDeal(instrumentJson, (deal) => deal.tranches),
      );
    },
    trancheSchedule(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) => {
          const { tranches } = deal.runSimulation(
            request.marketJson,
            request.asOf,
          );
          const cashflows =
            Object.hasOwn(tranches, request.trancheId) &&
            tranches[request.trancheId];
          if (!cashflows) {
            throw Object.assign(
              new Error(
                `Requested item not found: tranche ${JSON.stringify(request.trancheId)} of deal ${JSON.stringify(deal.id)}`,
              ),
              { name: "FinstackError", kind: "not_found" },
            );
          }
          return {
            cashflows,
            table: instruments.trancheCashflowsTable(cashflows),
          };
        }),
      );
    },
    scenarioTable(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.trancheScenarioTable(
            deal,
            request.trancheId,
            request.marketJson,
            request.asOf,
            request.gridJson,
          ),
        ),
      );
    },
    bondWorkoutLadder(request) {
      return context.result(() => {
        const bond = instruments.Bond.fromJson(request.instrumentJson);
        try {
          return instruments.bondWorkoutLadder(
            bond,
            request.marketJson,
            request.asOf,
          );
        } finally {
          bond.free();
        }
      });
    },
    convertibleSpotLadder(request) {
      return context.result(() => {
        const bond = instruments.ConvertibleBond.fromJson(
          request.instrumentJson,
        );
        try {
          return instruments.convertibleSpotLadder(
            bond,
            request.marketJson,
            request.asOf,
            request.spots as number[] | null | undefined,
          );
        } finally {
          bond.free();
        }
      });
    },
    computeQuotes(request) {
      return context.result(() => {
        const bond = instruments.Bond.fromJson(request.instrumentJson);
        try {
          return instruments.computeQuotes(
            bond,
            request.marketJson,
            request.asOf,
            request.quoteInput,
          );
        } finally {
          bond.free();
        }
      });
    },
    poolReport(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.poolReport(deal.pool, request.asOf),
        ),
      );
    },
    runSimulation(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          deal.runSimulation(request.marketJson, request.asOf),
        ),
      );
    },
    equityMetrics(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          deal.equityMetrics(
            request.marketJson,
            request.asOf,
            request.purchasePricePct,
          ),
        ),
      );
    },
    trancheMetrics(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.trancheMetrics(
            deal,
            request.trancheId,
            request.marketJson,
            request.asOf,
            request.marketPricePct,
            request.metrics == null ? request.metrics : [...request.metrics],
          ),
        ),
      );
    },
    trancheOas(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.trancheOas(
            deal,
            request.trancheId,
            request.marketJson,
            request.asOf,
            request.marketPricePct,
            request.configJson,
          ),
        ),
      );
    },
    trancheDiscountMargin(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.trancheDiscountMargin(
            deal,
            request.trancheId,
            request.marketJson,
            request.asOf,
            request.marketPricePct,
          ),
        ),
      );
    },
    trancheBreakevenCdr(request) {
      return context.result(() =>
        withDeal(request.instrumentJson, (deal) =>
          instruments.trancheBreakevenCdr(
            deal,
            request.trancheId,
            request.marketJson,
            request.asOf,
          ),
        ),
      );
    },
    models: () => context.result(() => instruments.listModelsGrouped()),
    metrics: (instrumentType) =>
      context.result(() => instruments.metricsForInstrument(instrumentType)),
    metricMetadata: (keys) =>
      context.result(() => instruments.metricMetadata([...keys])),
    priceDriverFields: () =>
      context.result(() => instruments.priceDriverFields()),
    trancheMetricFieldUnits: (currency) =>
      context.result(() => instruments.trancheMetricFieldUnits(currency)),
    scenarioTableFieldUnits: (currency) =>
      context.result(() => instruments.scenarioTableFieldUnits(currency)),
    simulationFieldUnits: (currency) =>
      context.result(() => instruments.simulationFieldUnits(currency)),
    equityMetricsFieldUnits: (currency) =>
      context.result(() => instruments.equityMetricsFieldUnits(currency)),
    bondQuoteSetFieldUnits: (currency) =>
      context.result(() => instruments.bondQuoteSetFieldUnits(currency)),
    poolReportFieldUnits: (currency) =>
      context.result(() => instruments.poolReportFieldUnits(currency)),
    trancheSolveFieldUnits: () =>
      context.result(() => instruments.trancheSolveFieldUnits()),
    exportResult: (value) =>
      context.result(() =>
        exportValuation(value, native.valuations.valuationResultToJson),
      ),
  };
}
