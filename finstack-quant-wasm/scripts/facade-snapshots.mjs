// Read-only observations of the published facade. These describe schema
// transport and exported members, not the correctness of financial results.
import { readFileSync } from 'node:fs';
import init, * as facade from '../index.js';

await init({
  module_or_path: readFileSync(new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});
export { facade };
export const PARITY = new URL('../tests/facade/schema_parity.json', import.meta.url);
export const SNAPSHOT = new URL('../facade-surface.json', import.meta.url);

/** Facade namespace path (`""` is the workspace registry) -> artifact exercised. */
const REGISTRIES = {
  analytics: 'correlation_result.schema.json',
  core: 'period_plan.schema.json',
  attribution: 'attribution.schema.json',
  calibration: 'calibration.schema.json',
  cashflows: 'amortization_spec.schema.json',
  covenants: 'covenant_engine.schema.json',
  econ: 'linear_fit.schema.json',
  margin: 'schemas/margin/1/ead_result.schema.json',
  'models.factor': 'factor_model_config.schema.json',
  portfolio: 'cell_config.schema.json',
  scenarios: 'scenario.schema.json',
  statements: 'financial_model_spec.schema.json',
  valuations: 'bond.schema.json',
  '': 'https://finstack_quant.dev/schemas/instrument/1/fixed_income/bond.schema.json',
};
/** A payload no published object schema accepts, sent as JSON text by both hosts. */
const INVALID_PAYLOAD = '{"not_a_field": 1}';

/** The `schema` namespace at a facade path (`""` is the workspace registry). */
export const schemaAt = (path) =>
  path.split('.').reduce((node, key) => (key ? node[key] : node), facade).schema;

/** Identity of a schema document: enough to tell both hosts read the same one. */
export const summary = (document) => ({
  id: document.$id ?? null,
  title: document.title ?? null,
  keys: Object.keys(document).sort(),
  definitions: Object.keys(document.$defs ?? {}).sort(),
});

/** An index without its prose columns: `bytes` pins each rendered document's size. */
const INDEX_COLUMNS = ['domain', 'path', '$id', 'type_name', 'kind', 'bytes'];
const indexSummary = (index) => ({
  schema_index_version: index.schema_index_version,
  artifacts: index.artifacts.map((row) =>
    Object.fromEntries(INDEX_COLUMNS.filter((key) => key in row).map((key) => [key, row[key]]))
  ),
});

/** Collect plain results for the fixture comparison and detailed diagnostics. */
export function readCases() {
  const indices = {};
  const bond = facade.valuations.schema.get(REGISTRIES.valuations);
  const registries = Object.fromEntries(
    Object.entries(REGISTRIES).map(([path, selector]) => {
      const schema = schemaAt(path);
      indices[path] = schema.index();
      return [
        path,
        {
          selector,
          index: indexSummary(indices[path]),
          canonical: summary(path === 'valuations' ? bond : schema.get(selector)),
          compact: summary(schema.get(selector, 'compact')),
          report: schema.validate(selector, INVALID_PAYLOAD),
        },
      ];
    })
  );
  const { schema } = facade.valuations;
  const json = JSON.stringify(bond.examples[0]);
  const cashflows = facade.cashflows.schema;
  const actual = {
    invalid_payload: INVALID_PAYLOAD,
    registries,
    domains: facade.schema.domains(),
    cashflows_resources: Object.fromEntries(
      indices.cashflows.artifacts.map(({ $id }) => [$id, summary(cashflows.get($id))])
    ),
    instrument: {
      json,
      envelope: schema.validate('instrument.schema.json', json),
      typed: schema.validate('bond.schema.json', json),
    },
  };
  return { actual, indices, bond };
}

// wasm-bindgen plumbing and ownership members that are not part of the API.
export const skipMember = (name) => name.startsWith('__') || name === 'constructor';

function isClass(value) {
  return typeof value === 'function' && /^class\b/.test(Function.prototype.toString.call(value));
}

// wasm-bindgen emits a JavaScript `constructor(...)` only for a Rust
// `#[wasm_bindgen(constructor)]`; every other class is built by its statics.
const hasConstructor = (cls) => /^ {4}constructor\(/m.test(Function.prototype.toString.call(cls));

function classSurface(cls) {
  const statics = Object.getOwnPropertyNames(cls)
    .filter((name) => !['length', 'name', 'prototype'].includes(name) && !skipMember(name))
    .sort();
  const methods = [];
  const getters = [];
  for (const name of Object.getOwnPropertyNames(cls.prototype)) {
    if (skipMember(name)) continue;
    const descriptor = Object.getOwnPropertyDescriptor(cls.prototype, name);
    (descriptor.get ? getters : methods).push(name);
  }
  return {
    kind: 'class',
    constructor: hasConstructor(cls),
    statics,
    methods: methods.sort(),
    getters: getters.sort(),
  };
}

export function runtimeSurface() {
  const out = {};
  const visit = (path, value) => {
    if (isClass(value)) {
      out[path] = classSurface(value);
    } else if (typeof value === 'function') {
      out[path] = { kind: 'function' };
    } else if (value && typeof value === 'object') {
      out[path] = { kind: 'namespace', keys: Object.keys(value).sort() };
      for (const key of Object.keys(value)) visit(`${path}.${key}`, value[key]);
    }
  };
  for (const key of Object.keys(facade).sort()) {
    if (key !== 'default') visit(key, facade[key]);
  }
  return out;
}
