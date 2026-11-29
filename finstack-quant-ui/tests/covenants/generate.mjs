import { readFile } from "node:fs/promises";
import { serializeHost } from "../../src/codec.mjs";
import { emit } from "../../scripts/fixture-output.mjs";
import { native } from "../../scripts/fixture-inputs.mjs";
import {
  deterministicConfigJson,
  evaluatedObservations,
  forecastSpecJson,
  modelJson,
  reportSeries,
  specJson,
} from "./observations.mjs";

const fixtures = new URL("../../src/fixtures/", import.meta.url);
const read = (name) => readFile(new URL(name, fixtures), "utf8");
const results = evaluatedObservations();
const forecastConfig = await read("covenants/analyst-forecast-config.json");
const engine = native.CovenantEngine.fromJson(
  await read("covenants/analyst-covenants.json"),
);
let assessment;
try {
  assessment = native.assessStatementCovenants(
    engine,
    modelJson,
    results,
    specJson,
  );
} finally {
  engine.free();
}
const series = reportSeries(assessment);
await emit(
  new URL("covenants/analyst-covenant-series.json", fixtures),
  serializeHost(series),
);

const tight = native.CovenantEngine.fromJson(
  await read("covenants/analyst-covenants-tight.json"),
);
try {
  const forecast = (config) =>
    native.forecastStatementCovenants(
      tight,
      modelJson,
      results,
      forecastSpecJson,
      config,
    ).breaches;
  await emit(
    new URL("covenants/analyst-breach-forecast.json", fixtures),
    serializeHost({
      deterministic: forecast(deterministicConfigJson),
      stochastic: forecast(forecastConfig),
    }),
  );
} finally {
  tight.free();
}
