import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { resolve } from "node:path";

const native = createRequire(import.meta.url)(
  "../../../finstack-quant-wasm/pkg-node/finstack_quant_wasm.js",
);

const readCovenantFixture = (name) =>
  readFileSync(
    resolve(import.meta.dirname, `../../src/fixtures/covenants/${name}`),
    "utf8",
  );
export const modelJson = readFileSync(
  resolve(
    import.meta.dirname,
    "../../src/fixtures/statements/analyst-model.json",
  ),
  "utf8",
);
export const specJson = readCovenantFixture("analyst-assessment-spec.json");
export const forecastSpecJson = readCovenantFixture(
  "analyst-forecast-spec.json",
);
export const cutoff = JSON.parse(specJson).observed_through;
export const deterministicConfigJson = JSON.stringify({
  reference_date: cutoff,
});

export function evaluatedObservations(
  source = modelJson,
  asOf = cutoff,
  observedThrough = cutoff,
) {
  const evaluator = new native.Evaluator();
  const market = new native.MarketContext();
  try {
    return evaluator.evaluateWithMarket(
      source,
      market.toJson(),
      asOf,
      observedThrough,
    );
  } finally {
    evaluator.free();
    market.free();
  }
}

export function reportSeries(assessment) {
  return assessment.periods.map(({ date, assessments }) => ({
    as_of: date,
    reports: Object.fromEntries(
      assessments.flatMap(({ covenant_id, report }) =>
        report === null || report === undefined ? [] : [[covenant_id, report]],
      ),
    ),
  }));
}
