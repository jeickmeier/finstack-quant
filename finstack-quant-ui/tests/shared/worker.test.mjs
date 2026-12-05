import { beforeAll, afterAll, it, expect } from "vitest";
import { createRequire } from "node:module";
import { startWorker } from "./worker/harness.mjs";
import { QueryClient } from "@tanstack/react-query";
import { pricingCases } from "../browser/cases.mjs";
import { exportValuation } from "../../src/host";
import { formatMoney, formatRawMoney } from "../../src/format/format";
import { priceOptions } from "@/hooks/valuations/use-price-instrument/use-price-instrument";
import { errorValue, unwrap } from "@/workers/finstack-contract";
import { budget } from "./budget.ts";
import { priceExtras } from "./price-extras.mjs";
const native = createRequire(import.meta.url)(
  "../../../finstack-quant-wasm/pkg-node/finstack_quant_wasm.js",
);
let proxy, harness;
const requests = await pricingCases();
const history = JSON.stringify({
  base_date: requests.bond.asOf,
  window_days: 2,
  scenarios: [
    {
      date: "2024-12-30",
      shifts: [
        {
          factor: {
            type: "discount_rate",
            curve_id: "USD-OIS",
            tenor_years: 1,
            grid_years: [1],
          },
          shift: 0.001,
        },
      ],
    },
    {
      date: "2024-12-31",
      shifts: [
        {
          factor: {
            type: "discount_rate",
            curve_id: "USD-OIS",
            tenor_years: 1,
            grid_years: [1],
          },
          shift: -0.0005,
        },
      ],
    },
  ],
});
function direct(request) {
  try {
    return {
      ok: true,
      value: native.priceInstrument(
        native.validateInstrumentJson(
          request.instrumentJson,
          request.metricPricingOverrides == null
            ? undefined
            : JSON.parse(request.metricPricingOverrides),
        ),
        request.marketJson,
        request.asOf,
        request.model,
        request.metrics,
        priceExtras({ marketHistory: request.marketHistory }),
      ),
    };
  } catch (error) {
    return { ok: false, error: errorValue(error) };
  }
}
function same(actual, expected) {
  // Pricing metadata is deterministic: results carry no wall-clock timestamp.
  if (actual.ok) expect(actual.value.meta.timestamp).toBeUndefined();
  expect(actual).toEqual(expected);
}
beforeAll(async () => {
  harness = await startWorker();
  proxy = harness.proxy;
});
afterAll(async () => harness?.close());
it("exposes exactly initialize plus every crate slice's methods", async () => {
  const expected = [
    "initialize",
    // CoreApi
    "formatMoney",
    "validateMarket",
    "calendars",
    "curveQuery",
    // ValuationsApi
    "price",
    "metricValues",
    "validate",
    "cashflows",
    "scenarioTable",
    "standardDealFamilies",
    "newStandardDeal",
    "dealTranches",
    "trancheSchedule",
    "trancheMetrics",
    "trancheMetricFieldUnits",
    "trancheSolveFieldUnits",
    "scenarioTableFieldUnits",
    "bondWorkoutLadder",
    "convertibleSpotLadder",
    "computeQuotes",
    "poolReport",
    "poolReportFieldUnits",
    "bondQuoteSetFieldUnits",
    "runSimulation",
    "simulationFieldUnits",
    "equityMetrics",
    "equityMetricsFieldUnits",
    "trancheOas",
    "trancheDiscountMargin",
    "trancheBreakevenCdr",
    "models",
    "metrics",
    "metricMetadata",
    "priceDriverFields",
    "exportResult",
    // CashflowsApi
    "cashflowLadder",
    // CovenantsApi
    "covenantTemplate",
    "validateCovenantEngine",
    "assessStatementCovenants",
    "forecastStatementCovenants",
    // ScenariosApi
    "applyMarketScenario",
    "horizonReturn",
    "parseScenarioSpec",
    "listBuiltinTemplateMetadata",
    "buildFromTemplate",
    "buildTemplateComponent",
    "composeScenarios",
    // AttributionApi
    "attributePnlMany",
    "defaultWaterfallOrder",
    // AnalyticsApi
    "performanceReport",
    "correlationMatrix",
    "benchmarkReport",
    // PortfolioApi
    "valuePortfolio",
    "portfolioMetricsSeries",
    "validatePortfolio",
    "scenarioPnl",
    "applyScenarioAndRevalue",
    "portfolioMargin",
    "attributePortfolioPnl",
    "computeFactorSensitivities",
    "twrrLinked",
    "twrrModifiedDietz",
    "mwrXirr",
    "brinsonLinked",
    "primitiveExposures",
    // MarginApi
    "validateSimmSensitivities",
    "simmIm",
    "csaPreset",
    "validateCsa",
    "vm",
    "marginCalls",
    "marginCallDates",
    // CalibrationApi
    "validateCalibration",
    "dryRun",
    "calibrate",
    // ModelsApi
    "sampleCube",
    "sampleFxDelta",
    "materializeFxSurface",
    "cubeSlice",
    "cubeSmile",
    "checkSurface",
    "migrationMatrix",
    "migrationProjection",
    "validateMertonModel",
    "mertonReport",
    "creditScore",
    "optionCalculator",
    "analyzeExchangeOffer",
    "analyzeLme",
    "tenderRecommendationHurdle",
    "allocateRecovery",
    "workoutLgd",
    "seniorityRecoveryStats",
    "seniorityCalibrationIds",
    "positionRisk",
    "decomposeFactors",
    // StatementsApi
    "validateStatementModel",
    "validateStatementFormula",
    "validateCheckSuiteSpec",
    "evaluateStatement",
    "explainStatement",
    "traceStatement",
    "runChecks",
    "runThreeStatementChecks",
    "runCreditUnderwritingChecks",
    "evaluateStatementScenarios",
    "diffStatementScenarios",
    "traceStatementScenario",
    "rollupStatement",
    "defaultRollupSpec",
    "creditAssessment",
    "plSummaryReport",
    "wacc",
    "validateNormalizationConfig",
    "normalize",
    "statementResultToTableWide",
    "statementResultToTableLong",
    "evaluateDcf",
    "evaluateLbo",
    "capitalStructureSummary",
    "relativeValueReport",
    "runSensitivity",
    "goalSeek",
    "runVariance",
    "varianceBridge",
    "backtestForecast",
    "evaluateMonteCarlo",
    "monteCarloBreachProbability",
  ];
  expect((await proxy.methods()).sort()).toEqual(expected.sort());
});
it("compares real worker results and errors with the direct native facade", async () => {
  for (const request of Object.values(requests))
    same(await proxy.price(request), direct(request));
  const stochastic = unwrap(await proxy.price(requests.stochastic));
  expect(typeof stochastic.details.data.seed).toBe("bigint");
  expect(stochastic.details.data.seed).toBeGreaterThan(
    BigInt(Number.MAX_SAFE_INTEGER),
  );
  const exported = unwrap(await proxy.exportResult(stochastic));
  expect(exported).toContain(`"seed":${stochastic.details.data.seed}`);
  const cashflows = unwrap(await proxy.cashflows(requests.bond));
  expect(cashflows).toEqual(
    native.instrumentCashflows(
      requests.bond.instrumentJson,
      requests.bond.marketJson,
      requests.bond.asOf,
      requests.bond.model,
    ),
  );
  // One native ladder per row currency of the returned envelope.
  const ladder = unwrap(await proxy.cashflowLadder(cashflows));
  expect(ladder).toEqual([
    {
      currency: "USD",
      rows: native.calendarYearLadder(
        cashflows.flows.map((flow) => flow.date),
        cashflows.flows.map((flow) => flow.kind),
        cashflows.flows.map((flow) => flow.amount),
        cashflows.flows.map((flow) => Number(flow.native_pv?.amount ?? 0)),
      ),
    },
  ]);
  expect(cashflows.flows.every((flow) => flow.currency === "USD")).toBe(true);
});
it("keys every pricing input, preserves snapshots, and forwards native history", async () => {
  const query = new QueryClient();
  const client = {
    call: async (method, request) => unwrap(await proxy[method](request)),
  };
  const instrument = JSON.parse(requests.bond.instrumentJson);
  instrument.instrument.spec.id = "WORKER-OTHER";
  const inputs = [
    requests.bond,
    { ...requests.bond, instrumentJson: JSON.stringify(instrument) },
    { ...requests.bond, marketJson: requests.bond.marketJson + " " },
    { ...requests.bond, asOf: "2025-01-02" },
    { ...requests.bond, model: "hazard_rate" },
    { ...requests.bond, metrics: ["dv01"] },
    {
      ...requests.bond,
      metricPricingOverrides: '{"theta_period":{"count":1,"unit":"weeks"}}',
    },
    { ...requests.bond, marketHistory: history },
    { ...requests.bond, metrics: ["hvar"], marketHistory: history },
    { ...requests.bond, model: undefined },
    { ...requests.bond, metrics: undefined },
  ];
  const before = (await proxy.resources()).calls;
  for (const input of inputs) {
    const actual = await query.fetchQuery(priceOptions(client, 1, input));
    same({ ok: true, value: actual }, direct(input));
  }
  expect((await proxy.resources()).calls - before).toBe(inputs.length);
  await query.fetchQuery(
    priceOptions(client, 1, structuredClone(requests.bond)),
  );
  expect((await proxy.resources()).calls - before).toBe(inputs.length);
  const risk = await query.fetchQuery(priceOptions(client, 1, inputs[8]));
  expect(Number.isFinite(risk.measures.hvar)).toBe(true);
  expect(direct({ ...inputs[8], marketHistory: undefined }).ok).toBe(false);
  const mutable = { ...requests.bond, metrics: ["dv01"] };
  const options = priceOptions(client, 1, mutable);
  mutable.metrics.push("theta");
  expect(options.queryKey.at(-1).metrics).toEqual(["dv01"]);
  query.clear();
});
it("uses the exact native option registries and canonicalizes instrument text", async () => {
  expect(unwrap(await proxy.models())).toEqual(native.listModelsGrouped());
  for (const type of ["bond", "fx_option", "structured_credit"])
    expect(unwrap(await proxy.metrics(type))).toEqual(
      native.metricsForInstrument(type),
    );
  const unknown = await proxy.metrics("not_an_instrument");
  expect(unknown.ok).toBe(false);
  expect(unwrap(await proxy.calendars())).toEqual(native.availableCalendars());
  expect(unwrap(await proxy.validate(requests.bond.instrumentJson))).toBe(
    native.validateInstrumentJson(requests.bond.instrumentJson),
  );
  expect((await proxy.validate("{")).ok).toBe(false);
});
it("prepares and releases a single instrument for independent metric rows", async () => {
  const metrics = ["dv01", "not_a_metric", "hvar", "dv01"];
  const request = { ...requests.bond, marketHistory: history, metrics };
  const expected = metrics.map((metric) => {
    const outcome = direct({ ...request, metrics: [metric] });
    return {
      metric,
      value: outcome.ok
        ? { ok: true, value: outcome.value.measures[metric] }
        : outcome,
    };
  });
  const before = await proxy.resources();
  expect(unwrap(await proxy.metricValues(request))).toEqual(expected);
  const after = await proxy.resources();
  expect(after.instrumentPreparations - before.instrumentPreparations).toBe(1);
  expect(after.instrumentReleases - before.instrumentReleases).toBe(1);
  expect(after.metricBatches - before.metricBatches).toBe(1);
  expect(after.calls - before.calls).toBe(0);

  const malformedHistory = { ...request, marketHistory: "{" };
  const rows = unwrap(await proxy.metricValues(malformedHistory));
  expect(rows).toMatchObject(
    metrics.map((metric) => ({
      metric,
      value: {
        ok: false,
        error: {
          kind: "validation",
          message: expect.stringContaining("marketHistory"),
        },
      },
    })),
  );
  expect(
    unwrap(await proxy.metricValues({ ...malformedHistory, metrics: [] })),
  ).toEqual([]);
});
it("keeps four native handles, refreshes recency, frees evictions until worker termination", async () => {
  const local = await startWorker();
  try {
    const markets = Array.from({ length: 5 }, (_, i) => {
      const state = JSON.parse(requests.bond.marketJson);
      state.curves
        .find((curve) => curve.type === "discount")
        .knot_points.at(-1)[1] -= i * 0.005;
      const handle = native.MarketContext.fromJson(JSON.stringify(state));
      try {
        return handle.toJson();
      } finally {
        handle.free();
      }
    });
    for (const marketJson of markets.slice(0, 4))
      unwrap(await local.proxy.price({ ...requests.bond, marketJson }));
    unwrap(
      await local.proxy.price({ ...requests.bond, marketJson: markets[0] }),
    );
    unwrap(
      await local.proxy.price({ ...requests.bond, marketJson: markets[4] }),
    );
    expect(await local.proxy.resources()).toMatchObject({
      constructed: 5,
      freed: 1,
      calls: 6,
    });
    unwrap(
      await local.proxy.price({ ...requests.bond, marketJson: markets[0] }),
    );
    expect((await local.proxy.resources()).constructed).toBe(5);
    unwrap(
      await local.proxy.price({ ...requests.bond, marketJson: markets[1] }),
    );
    expect((await local.proxy.resources()).freed).toBe(2);
  } finally {
    await local.close();
  }
});
it("preserves initialization failure fields and rejects every later operation", async () => {
  const local = await startWorker({ fail: true });
  try {
    const initial = await local.proxy.initialize();
    expect(initial).toMatchObject({
      ok: false,
      error: {
        name: "TypeError",
        message: "Native initialization failed",
        kind: "init",
        report: { wasm: "missing" },
        cause: { name: "Error", message: "fixture cause" },
      },
    });
    expect(await local.proxy.price(requests.bond)).toEqual(initial);
    expect(() => unwrap(initial)).toThrow("Native initialization failed");
  } finally {
    await local.close();
  }
});

it("exports identical host values and rejects non-bigint seeds through both boundaries", async () => {
  const result = unwrap(await proxy.price(requests.stochastic));
  expect(result.details.type).toBe("monte_carlo");
  for (const seed of [result.details.data.seed, 0n, (1n << 64n) - 1n]) {
    const value = structuredClone(result);
    value.details.data.seed = seed;
    expect(unwrap(await proxy.exportResult(value))).toBe(
      exportValuation(value, native.valuationResultToJson),
    );
  }
  for (const seed of [0, 42, Number.MAX_SAFE_INTEGER, "42", -1n, 1n << 64n]) {
    const value = structuredClone(result);
    value.details.data.seed = seed;
    expect(() =>
      exportValuation(value, native.valuationResultToJson),
    ).toThrow();
    expect((await proxy.exportResult(value)).ok).toBe(false);
  }
});

it("retains validated canonical markets for pricing and cashflows and frees equivalent duplicates", async () => {
  const local = await startWorker();
  try {
    const canonical = unwrap(
      await local.proxy.validateMarket(requests.bond.marketJson),
    );
    const request = { ...requests.bond, marketJson: canonical };
    unwrap(await local.proxy.price(request));
    unwrap(await local.proxy.cashflows(request));
    expect(await local.proxy.resources()).toMatchObject({
      constructed: 1,
      freed: 0,
    });
    expect(unwrap(await local.proxy.validateMarket(canonical + " "))).toBe(
      canonical,
    );
    expect(await local.proxy.resources()).toMatchObject({
      constructed: 2,
      freed: 1,
    });
    expect((await local.proxy.validateMarket("{")).ok).toBe(false);
    unwrap(await local.proxy.price(request));
    expect(await local.proxy.resources()).toMatchObject({
      constructed: 2,
      freed: 1,
    });
  } finally {
    await local.close();
  }
});

it("frees failed canonicalization handles without caching them", async () => {
  const local = await startWorker({ failMarketSerialization: true });
  try {
    for (let i = 1; i <= 2; i++) {
      expect(
        await local.proxy.validateMarket(requests.bond.marketJson),
      ).toMatchObject({
        ok: false,
        error: { name: "TypeError", message: "Market serialization failed" },
      });
      expect(await local.proxy.resources()).toMatchObject({
        constructed: i,
        freed: i,
      });
    }
  } finally {
    await local.close();
  }
});
it("keeps native instrument and override validation ahead of market errors", async () => {
  for (const request of [
    { ...requests.bond, instrumentJson: "{", marketJson: "{" },
    { ...requests.bond, instrumentJson: "{}", marketJson: "{" },
  ])
    same(await proxy.price(request), direct(request));
  expect(
    await proxy.price({
      ...requests.bond,
      metricPricingOverrides: "{",
      marketJson: "{",
    }),
  ).toMatchObject({
    ok: false,
    error: {
      kind: "validation",
      message: expect.stringContaining("metricPricingOverrides"),
    },
  });
  const document = JSON.parse(requests.bond.instrumentJson);
  document.instrument.spec.metric_pricing_overrides = {
    theta_period: "invalid",
  };
  const request = {
    ...requests.bond,
    instrumentJson: JSON.stringify(document),
    metricPricingOverrides: '{"theta_period":{"count":1,"unit":"weeks"}}',
  };
  same(await proxy.price(request), direct(request));
  const bad = { ...requests.bond, instrumentJson: "{", marketJson: "{" };
  let error;
  try {
    native.instrumentCashflows(
      bad.instrumentJson,
      bad.marketJson,
      bad.asOf,
      bad.model,
    );
  } catch (e) {
    error = errorValue(e);
  }
  expect(error).toBeTruthy();
  expect(await proxy.cashflows(bad)).toEqual({ ok: false, error });
});
it("serves native metric metadata and exposes typed validation errors", async () => {
  const keys = [
    "ytm",
    "bucketed_dv01::A_x3a_x3aB::5y",
    "custom_metric",
    "pv01::USD-OIS",
    "ytm",
  ];
  expect(unwrap(await proxy.metricMetadata(keys))).toEqual(
    native.metricMetadata(keys),
  );
  const failed = await proxy.metricMetadata(["pv01::USD_x2dOIS"]);
  expect(failed.ok).toBe(false);
  expect(failed.error.name).toBe("FinstackError");
  expect(failed.error.kind).toBe("validation");
});
it("formats money natively through the worker and frees every constructed handle", async () => {
  const local = await startWorker();
  try {
    const before = await local.proxy.resources();
    const stamp = { mode: "bankers", output_scale_by_currency: { USD: 2 } };
    const stamped = {
      value: { amount: "1.245", currency: "USD" },
      rounding: stamp,
    };
    expect(unwrap(await local.proxy.formatMoney(stamped))).toBe(
      formatMoney(stamped.value, stamp, native),
    );
    expect(await local.proxy.resources()).toMatchObject({
      moneyConstructed: before.moneyConstructed + 1,
      moneyFreed: before.moneyFreed + 1,
    });
    const inexact = {
      value: { amount: "1.24500000000000000000000000001", currency: "USD" },
      rounding: stamp,
    };
    const failed = await local.proxy.formatMoney(inexact);
    expect(failed.ok).toBe(false);
    expect(failed.error.name).toBe("FinstackError");
    expect(failed.error.kind).toBe("validation");
    expect(await local.proxy.resources()).toMatchObject({
      moneyConstructed: before.moneyConstructed + 1,
      moneyFreed: before.moneyFreed + 1,
    });
    const badMode = {
      value: { amount: "1.245", currency: "USD" },
      rounding: { mode: "half_up", output_scale_by_currency: { USD: 2 } },
    };
    const badResult = await local.proxy.formatMoney(badMode);
    expect(badResult.ok).toBe(false);
    expect(badResult.error.kind).toBe("validation");
    expect(await local.proxy.resources()).toMatchObject({
      moneyConstructed: before.moneyConstructed + 2,
      moneyFreed: before.moneyFreed + 2,
    });
    for (const rounding of [
      { mode: undefined, output_scale_by_currency: { USD: 2 } },
      { mode: null, output_scale_by_currency: { USD: 2 } },
      { mode: "ceil", output_scale_by_currency: { USD: null } },
      { mode: "ceil", output_scale_by_currency: { USD: "2" } },
    ]) {
      const malformed = await local.proxy.formatMoney({
        value: { amount: "1.245", currency: "USD" },
        rounding,
      });
      expect(malformed.ok).toBe(false);
      expect(malformed.error.name).toBe("TypeError");
    }
    expect(await local.proxy.resources()).toMatchObject({
      moneyConstructed: before.moneyConstructed + 2,
      moneyFreed: before.moneyFreed + 2,
    });
    const wide = {
      amount: "12345678901234567890.123456789",
      currency: "USD",
    };
    const request = { value: wide };
    expect(unwrap(await local.proxy.formatMoney(request))).toBe(
      formatRawMoney(wide),
    );
    expect(wide.amount).toBe("12345678901234567890.123456789");
    expect(request).toEqual({ value: wide });
  } finally {
    await local.close();
  }
});
