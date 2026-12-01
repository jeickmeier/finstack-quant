// @vitest-environment jsdom
import { createRequire } from "node:module";
import { afterAll, afterEach, beforeAll, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { useState } from "react";
import { QueryClient, hashKey } from "@tanstack/react-query";
import model from "../../src/fixtures/statements/analyst-model.json";
import assumptions from "../../src/fixtures/statements/analyst-dcf-assumptions.json";
import captured from "../../src/fixtures/statements/analyst-dcf.json";
import capturedSensitivity from "../../src/fixtures/statements/analyst-dcf-sensitivity.json";
import {
  DcfReport,
  type CorporateValuationResultWire,
} from "@/components/finstack/statements/components/dcf-report/dcf-report";
import {
  DcfAssumptionsForm,
  type DcfAssumptions,
} from "@/components/finstack/statements/components/dcf-assumptions-form/dcf-assumptions-form";
import { TornadoChart } from "@/components/finstack/statements/components/tornado-chart/tornado-chart";
import { evaluateDcfOptions } from "@/hooks/statements/use-evaluate-dcf/use-evaluate-dcf";
import type { statements_analytics as wire } from "finstack-quant-wasm/types";
import type { FinstackClient } from "@/hooks/shared/use-finstack/client";
import {
  unwrap,
  type Envelope,
  type EvaluateDcfRequest,
  type WorkerApi,
} from "@/workers/finstack-contract";
import { createContext } from "@/workers/services/context";
import { createStatementsService } from "@/workers/services/statements";
import { serializeHost } from "../../src/codec.mjs";
import { labelFor } from "../../src/format/label.mjs";
import { formatExact, formatRawMoney } from "../../src/format/format";
import { startWorker } from "../shared/worker/harness.mjs";
import { budget } from "../shared/budget";

// Figures are drawn by the shared chart in the browser gates; here each one
// is a labelled placeholder.
vi.mock(
  "@/components/finstack/shared/chart/finstack-chart/finstack-chart",
  async (importOriginal) => ({
    ...(await importOriginal<object>()),
    FinstackChart: ({ ariaLabel }: { ariaLabel: string }) => (
      <div role="img" aria-label={ariaLabel} />
    ),
  }),
);
const native = createRequire(import.meta.url)(
  "../../../finstack-quant-wasm/pkg-node/finstack_quant_wasm.js",
);
const modelJson: string = native.validateFinancialModelJson(
  JSON.stringify(model),
);
const result = captured as unknown as CorporateValuationResultWire;
const sensitivity = capturedSensitivity as unknown as wire.DcfShockReport;
const election = assumptions as DcfAssumptions;
let harness: Awaited<ReturnType<typeof startWorker>>;
beforeAll(async () => {
  harness = await startWorker();
});
afterAll(async () => harness?.close());
afterEach(cleanup);

/** Client over the real worker that records every operation and argument it forwards. */
function recordingClient() {
  const calls: [keyof WorkerApi, unknown][] = [];
  const client = {
    call: async (method: keyof WorkerApi, argument: unknown) => {
      calls.push([method, argument]);
      const invoke = harness.proxy[method] as unknown as (
        argument: unknown,
      ) => Promise<Envelope<unknown>>;
      return unwrap(await invoke(argument));
    },
  } as unknown as FinstackClient;
  return { client, calls };
}

it("calls native DCF once per request without creating a statement evaluator", async () => {
  const evaluateDcf = vi.fn(native.evaluateDcf);
  const evaluateDcfWithSensitivity = vi.fn(native.evaluateDcfWithSensitivity);
  const Evaluator = vi.fn();
  const core = { MarketContext: native.MarketContext };
  const service = createStatementsService(
    {
      statements: { ...native, Evaluator },
      statements_analytics: {
        ...native,
        evaluateDcf,
        evaluateDcfWithSensitivity,
      },
    },
    createContext({
      initialize: async () => undefined,
      core,
      portfolio: { Portfolio: native.Portfolio },
    }),
  );

  const market = new native.MarketContext();
  const marketJson: string = market.toJson();
  market.free();
  for (const marketJsonInput of [undefined, marketJson]) {
    const report = unwrap(
      await service.evaluateDcf({
        modelJson,
        request: election.request,
        marketJson: marketJsonInput,
      }),
    );
    expect(JSON.parse(serializeHost(report.valuation))).toEqual(captured);
    expect(report.sensitivity).toBeUndefined();
  }
  expect(evaluateDcf.mock.calls).toEqual([
    [modelJson, election.request, undefined],
    [modelJson, election.request, marketJson],
  ]);
  const shocked = unwrap(
    await service.evaluateDcf({ modelJson, ...election, marketJson }),
  );
  expect(JSON.parse(serializeHost(shocked.valuation))).toEqual(captured);
  expect(
    shocked.sensitivity?.ok &&
      JSON.parse(serializeHost(shocked.sensitivity.value)),
  ).toEqual(capturedSensitivity);
  expect(evaluateDcfWithSensitivity.mock.calls).toEqual([
    [modelJson, election.request, election.shocks, marketJson],
  ]);
  expect(evaluateDcf).toHaveBeenCalledTimes(2);
  expect(Evaluator).not.toHaveBeenCalled();
});

it(
  "values and shocks the same verified statement run through the worker",
  async () => {
    const { client, calls } = recordingClient();
    const request = { modelJson, ...structuredClone(election) };
    const options = evaluateDcfOptions(client, 1, request);
    request.request.inputs.wacc = 0.2;
    const query = new QueryClient();
    try {
      const value = await query.fetchQuery(options);
      expect(JSON.parse(serializeHost(value.valuation))).toEqual(captured);
      expect(value.sensitivity?.ok).toBe(true);
      expect(
        value.sensitivity?.ok &&
          JSON.parse(serializeHost(value.sensitivity.value)),
      ).toEqual(capturedSensitivity);
      expect(calls).toEqual([["evaluateDcf", { modelJson, ...election }]]);

      const fetch = (input: EvaluateDcfRequest) =>
        query.fetchQuery(evaluateDcfOptions(client, 1, input));
      await expect(
        fetch({
          modelJson,
          request: {
            ...election.request,
            inputs: { ...election.request.inputs, wacc: Number.NaN },
          },
        }),
      ).rejects.toMatchObject({ name: "TypeError", kind: "invalid_type" });
      await expect(
        fetch({
          modelJson,
          request: {
            ...election.request,
            cut: { ...election.request.cut, observed_through: "2025-04-02" },
          },
        }),
      ).rejects.toMatchObject({ kind: "validation" });
      await expect(
        fetch({
          modelJson,
          request: { ...election.request, options: { bogus: 1 } as never },
        }),
      ).rejects.toThrow(/unknown field `bogus`/);
      const mismatchedShock = await fetch({
        modelJson,
        request: election.request,
        shocks: {
          wacc: { low: "0.01", high: "0.01" },
          terminal: {
            parameter: "exit_multiple",
            shocks: { kind: "absolute", low: "1", high: "1" },
          },
        },
      });
      expect(mismatchedShock.valuation).toEqual(value.valuation);
      expect(mismatchedShock.sensitivity).toMatchObject({
        ok: false,
        error: {
          kind: "validation",
          message: expect.stringContaining("DCF shock dimension"),
        },
      });
      const malformedShock = await fetch({
        modelJson,
        request: election.request,
        shocks: { unexpected: true } as never,
      });
      expect(malformedShock.valuation).toEqual(value.valuation);
      expect(malformedShock.sensitivity).toMatchObject({
        ok: false,
        error: {
          kind: "validation",
          message: expect.stringContaining("unknown field `unexpected`"),
        },
      });
    } finally {
      query.clear();
    }
  },
  budget(30000),
);

it("keys DCF by the authored election, market and worker session", () => {
  const { client } = recordingClient();
  const request = { modelJson, ...election };
  const key = (input: EvaluateDcfRequest, session = 1) =>
    hashKey(evaluateDcfOptions(client, session, input).queryKey);
  expect(key(request, 2)).not.toBe(key(request));
  expect(key({ ...request, shocks: undefined })).not.toBe(key(request));
  expect(key({ ...request, marketJson: "{}" })).not.toBe(key(request));
  const changedWacc = (wacc: number) => ({
    ...request,
    request: {
      ...request.request,
      inputs: { ...request.request.inputs, wacc },
    },
  });
  expect(key(changedWacc(Number.NaN))).not.toBe(
    key(changedWacc(null as never)),
  );
  expect(evaluateDcfOptions(client, 1, request).enabled).toBe(true);
  expect(evaluateDcfOptions(client, 1, null).enabled).toBe(false);
});

it("presents the returned valuation, bridge, periods, terminal value and tornado as returned", () => {
  render(<DcfReport result={result} sensitivity={sensitivity} />);
  const report = screen.getByRole("region", { name: "DCF valuation" });
  const tile = (name: string) =>
    within(report).getByRole("region", { name }).querySelector("p")!
      .textContent;
  expect(tile("Enterprise value")).toBe(
    formatRawMoney(result.enterprise_value),
  );
  expect(tile("Equity value")).toBe(formatRawMoney(result.equity_value));
  expect(tile("Equity value per share")).toBe(
    String(result.equity_value_per_share),
  );
  const inputs = within(report).getByLabelText("Equity bridge inputs");
  expect(
    within(inputs)
      .getAllByRole("term")
      .map((term) => term.textContent),
  ).toEqual(
    Object.keys(result.equity_bridge!).map((name) => `${labelFor(name)} (USD)`),
  );
  const periods = within(report).getByRole("table", {
    name: "Discounted unlevered free cash flow by period",
  });
  const rows = within(periods).getAllByRole("row");
  expect(rows).toHaveLength(result.periods!.length + 1);
  expect(
    within(rows[1]!)
      .getAllByRole("cell")
      .slice(0, 2)
      .map((cell) => cell.textContent),
  ).toEqual([result.periods![0]!.period_id, result.periods![0]!.date]);
  const terminal = within(report).getByLabelText("Returned terminal value");
  expect(
    within(terminal)
      .getAllByRole("definition")
      .map((item) => item.textContent),
  ).toContain(formatRawMoney(result.terminal_value_pv));
  const shocks = within(report).getByLabelText("Requested shocks");
  expect(
    within(shocks)
      .getAllByRole("definition")
      .map((item) => item.textContent),
  ).toEqual([
    formatRawMoney(sensitivity.baseline_enterprise_value),
    ...sensitivity.pairs.flatMap(({ low, high }) =>
      [low, high].map((endpoint) =>
        endpoint.status === "priced"
          ? formatRawMoney(endpoint.change)
          : endpoint.reason,
      ),
    ),
  ]);
  const tornado = within(report).getByRole("table", {
    name: "Enterprise value change by assumption",
  });
  expect(within(tornado).getAllByRole("row")).toHaveLength(
    sensitivity.pairs.length + 1,
  );
});

it("shows native errors and preserves unavailable shock reasons", () => {
  const { rerender } = render(
    <DcfReport result={null} error="Bad WACC" sensitivityError="Bad growth" />,
  );
  expect(screen.getAllByRole("alert").map((node) => node.textContent)).toEqual([
    "Bad WACC",
    "Bad growth",
  ]);
  const pair = sensitivity.pairs[0]!;
  const high = pair.high;
  if (high.status !== "priced") throw new Error("Expected a priced high shock");
  const reason = "Assumption outside the valuation domain";
  rerender(
    <DcfReport
      result={result}
      sensitivity={{
        ...sensitivity,
        pairs: [
          { ...pair, low: { status: "unavailable", level: 0.025, reason } },
        ],
      }}
    />,
  );
  expect(
    within(screen.getByLabelText("Requested shocks")).getByText(reason),
  ).toBeTruthy();
  const tornado = screen.getByRole("table", {
    name: "Enterprise value change by assumption",
  });
  expect(within(tornado).getByText("Unavailable")).toBeTruthy();
  expect(
    within(tornado).getByText(formatExact(Number(high.change.amount))),
  ).toBeTruthy();
  expect(within(tornado).queryByText("NaN")).toBeNull();
});

it("renders an empty tornado without a chart", () => {
  render(
    <TornadoChart
      entries={[]}
      valueLabel="Value change"
      caption="Empty tornado"
    />,
  );
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.getByText("No tornado entries returned")).toBeTruthy();
});

it("submits the assumptions as typed, leaving unset optional values unset", async () => {
  const submit = vi.fn<(submission: DcfAssumptions) => void>();
  render(
    <DcfAssumptionsForm
      defaultAssumptions={assumptions as DcfAssumptions}
      nodeIds={Object.keys(model.nodes)}
      onSubmit={submit}
    />,
  );
  const value = screen.getByRole("button", { name: "Value" });
  await waitFor(() =>
    expect((value as HTMLButtonElement).disabled).toBe(false),
  );
  fireEvent.click(value);
  expect(submit).toHaveBeenLastCalledWith(election);
  // A cleared required number is NaN, never 0; switching the method sends its own fields.
  fireEvent.change(screen.getByRole("textbox", { name: "WACC" }), {
    target: { value: "" },
  });
  fireEvent.click(screen.getByRole("radio", { name: "Exit multiple" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Multiple" }), {
    target: { value: "9" },
  });
  fireEvent.change(screen.getByRole("combobox", { name: "UFCF node" }), {
    target: { value: "" },
  });
  fireEvent.click(value);
  const submitted = submit.mock.lastCall![0];
  expect(submitted.request.inputs).toEqual({
    wacc: Number.NaN,
    terminal_value: { type: "exit_multiple", multiple: 9 },
  });
  expect(submitted.request.projection.normalized_annual_fcff).toBeUndefined();
  expect(submitted.request.options).toEqual(election.request.options);
});

it("shows the default WACC until a host that holds the field sets its text", () => {
  // As the workbench's valuation panel: undefined until the calculator or an edit sets it.
  function Host() {
    const [wacc, setWacc] = useState<string | undefined>(undefined);
    return (
      <>
        <button type="button" onClick={() => setWacc("0.085")}>
          Apply
        </button>
        <DcfAssumptionsForm
          defaultAssumptions={assumptions as DcfAssumptions}
          nodeIds={Object.keys(model.nodes)}
          wacc={wacc}
          onWaccChange={setWacc}
          onSubmit={() => {}}
        />
      </>
    );
  }
  render(<Host />);
  const box = () =>
    screen.getByRole("textbox", { name: "WACC" }) as HTMLInputElement;
  expect(box().value).toBe(String(assumptions.request.inputs.wacc));
  fireEvent.change(box(), { target: { value: "0.12" } });
  expect(box().value).toBe("0.12");
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(box().value).toBe("0.085");
  // Once the host holds it, an empty field stays empty.
  fireEvent.change(box(), { target: { value: "" } });
  expect(box().value).toBe("");
});

it("leaves empty options unset", async () => {
  const submit = vi.fn<(submission: DcfAssumptions) => void>();
  render(<DcfAssumptionsForm nodeIds={[]} onSubmit={submit} />);
  const value = screen.getByRole("button", { name: "Value" });
  await waitFor(() =>
    expect((value as HTMLButtonElement).disabled).toBe(false),
  );
  fireEvent.click(value);
  expect(submit.mock.lastCall![0].request.options).toEqual({});
  expect(submit.mock.lastCall![0].request.inputs.wacc).toBeNaN();
});
