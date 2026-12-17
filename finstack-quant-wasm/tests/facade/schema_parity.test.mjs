/**
 * Facade tests for the `*.schema` namespaces bound by parity slice PX1: the
 * per-crate `index` / `get` / `validate` registries, the whole-workspace
 * `schema` namespace, the cashflow resources and the instrument validation reports.
 *
 * Expected values come from `schema_parity.golden.json`, which this suite
 * writes through the WASM binding when `UPDATE_SCHEMA_PARITY_GOLDEN=1` (in
 * `mise run gen-write`), and which
 * `finstack-quant-py/tests/test_schema_wasm_parity.py` asserts through the
 * Python binding, so each case is a cross-host golden. Python returns JSON text
 * where WASM returns plain objects.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import init, * as facade from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const GOLDEN = new URL('./schema_parity.golden.json', import.meta.url);

/** Facade namespace path (`""` is the workspace registry) -> artifact exercised. */
const REGISTRIES = {
  analytics: 'correlation_result.schema.json',
  core: 'period_plan.schema.json',
  attribution: 'attribution.schema.json',
  calibration: 'calibration.schema.json',
  cashflows: 'amortization_spec.schema.json',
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
const schemaAt = (path) =>
  path.split('.').reduce((node, key) => (key ? node[key] : node), facade).schema;

/** Identity of a schema document: enough to tell both hosts read the same one. */
const summary = (document) => ({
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

/** Collect plain results for the golden comparison and detailed diagnostics. */
function readCases() {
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
          llm: summary(schema.get(selector, 'llm')),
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

// Run the expensive registry scan inside the first selected test, once per file.
let results;
const cases = () => (results ??= readCases());

if (process.env.UPDATE_SCHEMA_PARITY_GOLDEN === '1') {
  const { format, resolveConfig } = await import('prettier');
  const filepath = fileURLToPath(GOLDEN);
  const formatted = await format(JSON.stringify(cases().actual, null, 2), {
    ...(await resolveConfig(filepath)),
    filepath,
  });
  let current = null;
  try {
    current = readFileSync(GOLDEN, 'utf8');
  } catch {
    /* missing */
  }
  if (current !== formatted) writeFileSync(GOLDEN, formatted);
}
const golden = JSON.parse(readFileSync(GOLDEN, 'utf8'));

test('WASM matches the cross-host golden', () => {
  assert.deepEqual(cases().actual, golden);
});

for (const [path, expected] of Object.entries(golden.registries)) {
  const label = path ? `${path}.schema` : 'schema';
  test(`${label} index/get/validate return the Python documents`, () => {
    const schema = schemaAt(path);
    const { selector } = expected;
    const { actual, indices } = cases();
    assert.equal(Object.getPrototypeOf(indices[path]), Object.prototype);
    assert.deepEqual(actual.registries[path], expected);
    assert.deepEqual(summary(schema.get(selector, 'canonical')), expected.canonical);
    assert.deepEqual(
      schema.validate(selector, JSON.parse(golden.invalid_payload)),
      expected.report
    );
  });

  test(`${label} reports bad selectors, profiles and payloads by kind`, () => {
    const schema = schemaAt(path);
    const { selector } = expected;
    assert.throws(
      () => schema.get('no_such_schema.json'),
      (error) => error.kind === 'not_found'
    );
    assert.throws(
      () => schema.validate('no_such_schema.json', {}),
      (error) => error.kind === 'not_found'
    );
    assert.throws(
      () => schema.get(selector, 'nope'),
      (error) => error.kind === 'validation' && /unknown schema profile/.test(error.message)
    );
    assert.throws(
      () => schema.validate(selector, '{"unterminated":'),
      (error) => error.kind === 'validation'
    );
    assert.throws(
      () => schema.get(42),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
    assert.throws(
      () => schema.validate(selector, 42),
      (error) => error instanceof TypeError && error.kind === 'invalid_type'
    );
  });
}

test('a schema example validates against its own schema', () => {
  const { bond } = cases();
  assert.deepEqual(facade.valuations.schema.validate('bond.schema.json', bond.examples[0]), []);
  assert.deepEqual(facade.schema.validate('bond.schema.json', bond.examples[0]), []);
});

test('schema.domains lists the domains of the workspace index', () => {
  const { actual, indices } = cases();
  assert.deepEqual(actual.domains, golden.domains);
  const { artifacts } = indices[''];
  const domains = new Set(artifacts.map((row) => row.domain));
  assert.deepEqual([...domains].sort(), golden.domains);

  // The models and factor crates both contribute to the models domain.
  for (const name of ['almgren_chriss_model', 'position_risk_request']) {
    const path = `schemas/models/1/${name}.schema.json`;
    const row = artifacts.find((entry) => entry.path === path);
    assert.equal(row?.domain, 'models', path);
    assert.equal(facade.schema.get(row.$id).$id, row.$id);
  }

  const selector = 'almgren_chriss_model.schema.json';
  const params = { gamma: 0, eta: 1e-5, delta: 1 };
  assert.deepEqual(facade.schema.validate(selector, params), []);
  const failures = facade.schema.validate(selector, { ...params, delta: 0 });
  assert.equal(failures.length, 1);
  assert.equal(failures[0].pointer, '/delta');
});

test('the cashflow schema registry resolves every indexed URI', () => {
  const { actual, indices } = cases();
  const ids = indices.cashflows.artifacts.map(({ $id }) => $id);
  assert.deepEqual(ids.sort(), Object.keys(golden.cashflows_resources).sort());
  for (const [uri, expected] of Object.entries(golden.cashflows_resources)) {
    assert.deepEqual(actual.cashflows_resources[uri], expected, uri);
  }
});

test('instrument schema validation accepts the published example and reports field-level failures', () => {
  const { schema } = facade.valuations;
  const { json, envelope, typed } = golden.instrument;
  assert.deepEqual(envelope, []);
  assert.deepEqual(typed, []);
  assert.deepEqual(cases().actual.instrument.envelope, envelope);
  assert.deepEqual(schema.validate('bond.schema.json', JSON.parse(json)), typed);

  const broken = JSON.parse(json);
  delete broken.instrument.spec.maturity;
  for (const selector of ['instrument.schema.json', 'bond.schema.json']) {
    const failures = schema.validate(selector, broken);
    assert.equal(failures.length, 1);
    assert.equal(failures[0].pointer, '/instrument/spec');
    assert.match(failures[0].message, /maturity/);
  }
});

for (const family of ['rate', 'cds', 'cds_tranche', 'inflation', 'vol', 'xccy']) {
  test(`published calibration ${family} quote examples validate`, () => {
    const selector = `${family}_quote.schema.json`;
    const { examples } = facade.calibration.schema.get(selector);
    assert.ok(examples.length > 0);
    for (const example of examples) {
      assert.deepEqual(facade.calibration.schema.validate(selector, example), []);
      if (family === 'cds_tranche') assert.equal(example.upfront_fraction, 0.0425);
    }
  });
}
