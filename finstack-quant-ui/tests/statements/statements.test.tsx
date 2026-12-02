import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { startWorker } from "../shared/worker/harness.mjs";
import { unwrap } from "@/workers/finstack-contract";
import { createContext } from "@/workers/services/context";
import { createStatementsService } from "@/workers/services/statements";
import { financialModelModule } from "@/components/finstack/statements/components/financial-model-editor/model";
import {
  adaptStatementResult,
  displayStatementCell,
  statementRows,
} from "@/components/finstack/statements/components/statement-grid/projection";
import type { FinancialModelSpecWire } from "@/lib/finstack/generated/types/financial_model_spec";
import { budget } from "../shared/budget";

const native = createRequire(import.meta.url)(
  "../../../finstack-quant-wasm/pkg-node/finstack_quant_wasm.js",
);
const fixture = readFileSync(
  new URL(
    "../../src/generated/examples/financial_model_spec.json",
    import.meta.url,
  ),
  "utf8",
);
const analystFixture = readFileSync(
  new URL("../../src/fixtures/statements/analyst-model.json", import.meta.url),
  "utf8",
);
const analystChecks = readFileSync(
  new URL("../../src/fixtures/statements/analyst-checks.json", import.meta.url),
  "utf8",
);
const market = readFileSync(
  new URL(
    "../../../finstack-quant/valuations/tests/instruments/pricing-market.json",
    import.meta.url,
  ),
  "utf8",
);
let harness: Awaited<ReturnType<typeof startWorker>>;
beforeAll(async () => {
  harness = await startWorker();
});
afterAll(async () => harness?.close());

it("forwards the original suite JSON to native execution", async () => {
  const validateCheckSuiteSpecJson = vi.fn(native.validateCheckSuiteSpecJson);
  const runChecks = vi.fn(native.runChecks);
  const service = createStatementsService(
    {
      statements: { ...native, validateCheckSuiteSpecJson },
      statements_analytics: { ...native, runChecks },
    },
    createContext({
      initialize: async () => undefined,
      core: { MarketContext: native.MarketContext },
      portfolio: { Portfolio: native.Portfolio },
    }),
  );
  const request = {
    modelJson: analystFixture,
    suiteSpecJson: analystChecks,
    resultsJson: readFileSync(
      new URL(
        "../../src/fixtures/statements/analyst-result.json",
        import.meta.url,
      ),
      "utf8",
    ),
  };
  const report = unwrap(await service.runChecks(request));
  expect(report.summary.total_checks).toBeGreaterThan(0);
  expect(runChecks).toHaveBeenCalledExactlyOnceWith(
    request.modelJson,
    request.suiteSpecJson,
    request.resultsJson,
  );
  expect(validateCheckSuiteSpecJson).not.toHaveBeenCalled();
  expect(unwrap(await service.validateCheckSuiteSpec(analystChecks))).toBe(
    native.validateCheckSuiteSpecJson(analystChecks),
  );
  expect(validateCheckSuiteSpecJson).toHaveBeenCalledExactlyOnceWith(
    analystChecks,
  );
});

it("validates and evaluates the canonical model through the real worker", async () => {
  const canonical = unwrap(await harness.proxy.validateStatementModel(fixture));
  expect(canonical).toBe(native.validateFinancialModelJson(fixture));
  const result = unwrap(
    await harness.proxy.evaluateStatement({ modelJson: canonical }),
  );
  expect(result).toEqual(new native.Evaluator().evaluate(canonical));
  const checked = adaptStatementResult(result);
  const model = financialModelModule.codec.parse(
    canonical,
  ) as FinancialModelSpecWire;
  const rows = statementRows(model, checked);
  expect(rows[0]?.cells["2025Q1"]?.text).toBe("100000");
  expect(checked.meta).toEqual(result.meta);
});

it("preserves money precision, absent cells, and unavailable cells", async () => {
  const model = financialModelModule.codec.parse(
    fixture,
  ) as FinancialModelSpecWire;
  model.nodes.cash = {
    node_id: "cash",
    node_type: "value",
    value_type: { type: "monetary", currency: "USD" },
    values: { "2025Q1": { amount: "123.456789", currency: "USD" } },
  };
  model.nodes.lagged = {
    node_id: "lagged",
    node_type: "calculated",
    formula_text: "lag(revenue, 1)",
  };
  const modelJson = JSON.stringify(model);
  const result = unwrap(await harness.proxy.evaluateStatement({ modelJson }));
  expect(result).toEqual(new native.Evaluator().evaluate(modelJson));
  const checked = adaptStatementResult(result);
  const rows = statementRows(model, checked);
  expect(rows.find((row) => row.nodeId === "cash")?.cells["2025Q1"]?.text).toBe(
    "USD 123.456789",
  );
  expect(
    displayStatementCell(
      rows.find((row) => row.nodeId === "cash")?.cells["2025Q1"],
      "millions",
    ),
  ).toBe("USD 0.0m");
  expect(
    rows.find((row) => row.nodeId === "lagged")?.cells["2025Q1"],
  ).toMatchObject({ present: false, status: "unavailable", text: "—" });
  expect(
    rows.find((row) => row.nodeId === "revenue")?.cells["2025Q2"],
  ).toBeUndefined();
});

it("projects the native cell source of every evaluated cell, including a where mask", async () => {
  const model = financialModelModule.codec.parse(
    analystFixture,
  ) as FinancialModelSpecWire;
  model.nodes.masked_capex = {
    node_id: "masked_capex",
    node_type: "calculated",
    value_type: { type: "monetary", currency: "USD" },
    formula_text: "capex",
    where_text: "revenue < 0 * revenue",
  };
  const modelJson = JSON.stringify(model);
  const result = unwrap(await harness.proxy.evaluateStatement({ modelJson }));
  expect(result).toEqual(new native.Evaluator().evaluate(modelJson));
  const rows = statementRows(model, adaptStatementResult(result));
  const source = (nodeId: string, periodId: string) =>
    rows.find((row) => row.nodeId === nodeId)?.cells[periodId]?.source;
  expect(source("revenue", "2024Q1")).toBe("value");
  expect(source("revenue", "2025Q2")).toBe("forecast");
  expect(source("ebitda", "2024Q1")).toBe("formula");
  // A masked cell has no value and no source; its native status says why.
  const masked = rows.find((row) => row.nodeId === "masked_capex")!;
  expect(
    model.periods.periods.map((period) => masked.cells[period.id]),
  ).toEqual(
    model.periods.periods.map((period) => ({
      periodId: period.id,
      present: false,
      status: "masked",
      text: "—",
      value: undefined,
    })),
  );
  // Every returned cell carries the status and source Rust recorded for it.
  for (const row of rows)
    for (const [periodId, cell] of Object.entries(row.cells)) {
      const native = result.cells[row.nodeId]?.[periodId];
      expect(cell.status).toBe(native?.status);
      expect(cell.source).toBe(native?.source);
      expect(cell.present).toBe(native?.status === "value");
    }
});

it("evaluates the analyst model with the node ids Rust credit analytics read", () => {
  const canonical: string = native.validateFinancialModelJson(analystFixture);
  expect(JSON.parse(canonical).meta.currency).toBe("USD");
  const resultsJson = JSON.stringify(
    new native.Evaluator().evaluate(canonical),
  );
  const assessment = native.creditAssessment(resultsJson, "2025Q4");
  expect(assessment.leverage_ratio).not.toBeNull();
  expect(assessment.interest_coverage).not.toBeNull();
  expect(assessment.free_cash_flow).not.toBeNull();
  expect(Number.isFinite(assessment.leverage_ratio)).toBe(true);
  expect(Number.isFinite(assessment.free_cash_flow)).toBe(true);
});

it("uses exact market and date inputs and rejects incomplete requests", async () => {
  const modelJson = unwrap(await harness.proxy.validateStatementModel(fixture));
  const request = { modelJson, marketJson: market, asOf: "2025-04-02" };
  const actual = unwrap(await harness.proxy.evaluateStatement(request));
  expect(actual).toEqual(
    new native.Evaluator().evaluateWithMarket(
      modelJson,
      market,
      request.asOf,
      "full_snapshot",
    ),
  );
  const incomplete = await harness.proxy.evaluateStatement({
    modelJson,
    marketJson: market,
  });
  expect(incomplete.ok).toBe(false);
  if (!incomplete.ok)
    expect(incomplete.error.message).toMatch(/supplied together/);
});

it("routes formula, explanation and check semantics to WASM", async () => {
  const model = financialModelModule.codec.parse(
    fixture,
  ) as FinancialModelSpecWire;
  model.nodes.margin = {
    node_id: "margin",
    node_type: "calculated",
    formula_text: "revenue * 0.2",
  };
  const modelJson = JSON.stringify(model);
  const preview = unwrap(
    await harness.proxy.validateStatementFormula("revenue * 0.2"),
  );
  expect(preview).toBe(native.parseFormula("revenue * 0.2"));
  expect(preview).toBe("revenue * 0.2");
  const invalid = await harness.proxy.validateStatementFormula("revenue +");
  expect(invalid.ok).toBe(false);
  const result = unwrap(await harness.proxy.evaluateStatement({ modelJson }));
  const resultsJson = JSON.stringify(result);
  const explanation = {
    modelJson,
    resultsJson,
    nodeId: "margin",
    period: "2025Q1",
  };
  expect(unwrap(await harness.proxy.explainStatement(explanation))).toEqual(
    native.explainFormula(modelJson, resultsJson, "margin", "2025Q1"),
  );
  expect(
    unwrap(await harness.proxy.traceStatement({ modelJson, nodeId: "margin" })),
  ).toEqual(new native.DependencyTracer(modelJson).dependencyTree("margin"));
  const configJson = JSON.stringify({
    name: "empty",
    builtin_checks: [],
    formula_checks: [],
  });
  expect(unwrap(await harness.proxy.validateCheckSuiteSpec(configJson))).toBe(
    native.validateCheckSuiteSpecJson(configJson),
  );
  const negative = await harness.proxy.validateCheckSuiteSpec(
    JSON.stringify({
      name: "negative",
      builtin_checks: [],
      formula_checks: [],
      config: { default_tolerance: -1 },
    }),
  );
  expect(negative.ok).toBe(false);
  if (!negative.ok) expect(negative.error.message).toMatch(/default_tolerance/);
  const report = unwrap(
    await harness.proxy.runChecks({
      modelJson,
      resultsJson,
      suiteSpecJson: configJson,
    }),
  );
  expect(report).toEqual(
    native.runChecks(
      modelJson,
      native.validateCheckSuiteSpecJson(configJson),
      resultsJson,
    ),
  );
  expect(report.summary.total_checks).toBe(0);
});

it("evaluates the complete analyst example, returned ratios, checks and supplied roll forwards", async () => {
  const canonical = unwrap(
    await harness.proxy.validateStatementModel(analystFixture),
  );
  const result = unwrap(
    await harness.proxy.evaluateStatement({ modelJson: canonical }),
  );
  expect(result).toEqual(new native.Evaluator().evaluate(canonical));
  expect(result.meta?.num_nodes).toBe(26);
  expect(result.meta?.num_periods).toBe(8);
  expect(result.cells.leverage?.["2025Q4"]?.status).toBe("value");
  const report = unwrap(
    await harness.proxy.runChecks({
      modelJson: canonical,
      resultsJson: JSON.stringify(result),
      suiteSpecJson: analystChecks,
    }),
  );
  expect(report).toEqual(
    native.runChecks(
      canonical,
      native.validateCheckSuiteSpecJson(analystChecks),
      JSON.stringify(result),
    ),
  );
  for (const periodId of ["2025Q2", "2025Q3", "2025Q4"]) {
    const updated = readFileSync(
      new URL(
        `../../src/fixtures/statements/roll-forward-${periodId}.json`,
        import.meta.url,
      ),
      "utf8",
    );
    const model = JSON.parse(updated) as FinancialModelSpecWire;
    expect(
      model.periods.periods.find((period) => period.id === periodId)?.is_actual,
    ).toBe(true);
    const evaluated = unwrap(
      await harness.proxy.evaluateStatement({ modelJson: updated }),
    );
    expect(evaluated).toEqual(new native.Evaluator().evaluate(updated));
  }
});

it("routes scenario sets, rollups and data-gap checks to WASM", async () => {
  const canonical = unwrap(
    await harness.proxy.validateStatementModel(analystFixture),
  );
  const scenarioSetJson = JSON.stringify({
    scenarios: {
      base: {},
      downside: {
        parent: "base",
        forecast_overrides: {
          revenue: { method: "growth_pct", params: { rate: -0.05 } },
        },
      },
    },
  });
  const scenarios = unwrap(
    await harness.proxy.evaluateStatementScenarios({
      modelJson: canonical,
      scenarioSetJson,
    }),
  );
  expect(scenarios).toEqual(
    native.evaluateScenarioSet(canonical, scenarioSetJson),
  );
  expect(scenarios.downside.cells.revenue["2025Q3"].value).not.toEqual(
    scenarios.base.cells.revenue["2025Q3"].value,
  );
  const asOf = "2025-07-01";
  expect(
    unwrap(
      await harness.proxy.evaluateStatementScenarios({
        modelJson: canonical,
        scenarioSetJson,
        marketJson: market,
        asOf,
        observationCutoff: "full_snapshot",
      }),
    ),
  ).toEqual(
    native.evaluateScenarioSet(
      canonical,
      scenarioSetJson,
      market,
      asOf,
      "full_snapshot",
    ),
  );
  // @ts-expect-error Validate an incomplete request from an untyped caller.
  const incomplete = await harness.proxy.evaluateStatementScenarios({
    modelJson: canonical,
    scenarioSetJson,
    marketJson: market,
    asOf,
  });
  expect(incomplete.ok).toBe(false);
  if (!incomplete.ok)
    expect(incomplete.error.message).toContain("must be supplied together");

  const dated = new native.ModelBuilder("dated-scenario");
  dated.periods("2025Q1..Q2", "2025Q1");
  dated.valueScalar("revenue", { "2025Q1": 100 });
  dated.availabilityDates("revenue", { "2025Q1": "2025-04-25" });
  dated.sourceSnapshot("quarterly-filings");
  const cut = unwrap(
    await harness.proxy.evaluateStatementScenarios({
      modelJson: JSON.stringify(dated.build()),
      scenarioSetJson: JSON.stringify({ scenarios: { base: {} } }),
      marketJson: market,
      asOf,
      observationCutoff: "2025-04-24",
    }),
  );
  expect(cut.base.cells.revenue["2025Q1"]).toEqual({
    status: "unavailable",
    reason: "hidden_by_cutoff",
  });
  expect(cut.base.provenance?.valuation_date).toBe(asOf);

  const resultsJson = JSON.stringify(
    new native.Evaluator().evaluate(canonical),
  );
  const specJson = JSON.stringify({
    frequency: "annual",
    methods: { total_debt: "period_end", leverage: "formula" },
  });
  const annual = unwrap(
    await harness.proxy.rollupStatement({
      modelJson: canonical,
      resultsJson,
      specJson,
    }),
  );
  expect(annual).toEqual(
    native.statementResultRollup(resultsJson, canonical, specJson),
  );
  expect(Object.keys(annual.cells.revenue)).toEqual(["2024", "2025"]);
  expect(annual.periods?.calendar).toEqual("gregorian");
  expect(annual.periods?.periods).toEqual([
    {
      id: "2024",
      start: "2024-01-01",
      end: "2025-01-01",
      is_actual: true,
    },
    {
      id: "2025",
      start: "2025-01-01",
      end: "2026-01-01",
      is_actual: false,
    },
  ]);
  expect(
    unwrap(
      await harness.proxy.defaultRollupSpec({
        modelJson: canonical,
        frequency: "annual",
      }),
    ),
  ).toEqual(native.rollupSpecDeclaredMethods(canonical, "annual"));

  const report = unwrap(
    await harness.proxy.runChecks({
      modelJson: canonical,
      resultsJson,
      suiteSpecJson: JSON.stringify({
        name: "growth",
        builtin_checks: [],
        formula_checks: [
          {
            id: "yoy",
            name: "Revenue up year on year",
            category: "internal_consistency",
            severity: "error",
            mode: "predicate",
            scope: "all_periods",
            formula: "revenue > lag(revenue, 4)",
            message_template: "Revenue fell year on year in {period}",
          },
        ],
      }),
    }),
  );
  const gaps = report.results[0].findings.filter((finding) => finding.coverage);
  expect(gaps.map((finding) => finding.period)).toEqual([
    "2024Q1",
    "2024Q2",
    "2024Q3",
    "2024Q4",
  ]);
  expect(gaps.every((finding) => finding.severity === "warning")).toBe(true);
});
