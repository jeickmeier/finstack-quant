/**
 * Facade tests for the `*.schema` namespaces bound by parity slice PX1: the
 * per-crate `index` / `get` / `validate` registries, the whole-workspace
 * `schema` namespace, the cashflow resources and the instrument validation reports.
 *
 * Python and WASM check the same committed schema transport record.
 * Only the separate generation command can replace this record.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { PARITY, facade, readCases, schemaAt, summary } from '../../scripts/facade-snapshots.mjs';

// Run the expensive registry scan inside the first selected test, once per file.
let results;
const cases = () => (results ??= readCases());

const parity = JSON.parse(readFileSync(PARITY, 'utf8'));

test('WASM matches the cross-host fixture', () => {
  assert.deepEqual(cases().actual, parity);
});

for (const [path, expected] of Object.entries(parity.registries)) {
  const label = path ? `${path}.schema` : 'schema';
  test(`${label} index/get/validate return the Python documents`, () => {
    const schema = schemaAt(path);
    const { selector } = expected;
    const { actual, indices } = cases();
    assert.equal(Object.getPrototypeOf(indices[path]), Object.prototype);
    assert.deepEqual(actual.registries[path], expected);
    assert.deepEqual(summary(schema.get(selector, 'canonical')), expected.canonical);
    assert.deepEqual(
      schema.validate(selector, JSON.parse(parity.invalid_payload)),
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
      () => schema.validate(selector, '{"a/b~": 1, "a/b~": 2}'),
      (error) =>
        error.kind === 'validation' &&
        error.report.has_errors &&
        error.report.diagnostics[0].pointer === '/a~1b~0'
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
  assert.deepEqual(
    facade.valuations.schema.validate('bond.schema.json', bond.examples[0]).has_errors,
    false
  );
  assert.deepEqual(facade.schema.validate('bond.schema.json', bond.examples[0]).has_errors, false);
});

test('schema.domains lists the domains of the workspace index', () => {
  const { actual, indices } = cases();
  assert.deepEqual(actual.domains, parity.domains);
  const { artifacts } = indices[''];
  const domains = new Set(artifacts.map((row) => row.domain));
  assert.deepEqual([...domains].sort(), parity.domains);

  // The factor crate publishes its own domain, apart from the models crate's.
  for (const [domain, name] of [
    ['models', 'almgren_chriss_model'],
    ['factor_model', 'position_risk_request'],
  ]) {
    const path = `schemas/${domain}/1/${name}.schema.json`;
    const row = artifacts.find((entry) => entry.path === path);
    assert.equal(row?.domain, domain, path);
    assert.equal(facade.schema.get(row.$id).$id, row.$id);
  }

  const selector = 'almgren_chriss_model.schema.json';
  const params = { gamma: 0, eta: 1e-5, delta: 1 };
  assert.deepEqual(facade.schema.validate(selector, params).has_errors, false);
  const failures = facade.schema.validate(selector, { ...params, delta: 0 });
  assert.equal(failures.diagnostics.length, 1);
  assert.equal(failures.diagnostics[0].pointer, '/delta');
});

test('the cashflow schema registry resolves every indexed URI', () => {
  const { actual, indices } = cases();
  const ids = indices.cashflows.artifacts.map(({ $id }) => $id);
  assert.deepEqual(ids.sort(), Object.keys(parity.cashflows_resources).sort());
  for (const [uri, expected] of Object.entries(parity.cashflows_resources)) {
    assert.deepEqual(actual.cashflows_resources[uri], expected, uri);
  }
});

test('instrument schema validation accepts the published example and reports root union failures', () => {
  const { schema } = facade.valuations;
  const { json, envelope, typed } = parity.instrument;
  assert.equal(envelope.has_errors, false);
  assert.equal(typed.has_errors, false);
  assert.deepEqual(cases().actual.instrument.envelope, envelope);
  assert.deepEqual(schema.validate('bond.schema.json', JSON.parse(json)), typed);

  const broken = JSON.parse(json);
  delete broken.instrument.spec.maturity;
  for (const selector of ['instrument.schema.json', 'bond.schema.json']) {
    const failures = schema.validate(selector, broken);
    assert.equal(failures.diagnostics.length, 1);
    assert.equal(failures.diagnostics[0].pointer, '/instrument');
    assert.equal(failures.diagnostics[0].code, 'schema/invalid');
  }
});

for (const family of ['rate', 'cds', 'cds_tranche', 'inflation', 'vol', 'xccy']) {
  test(`published calibration ${family} quote examples validate`, () => {
    const selector = `${family}_quote.schema.json`;
    const { examples } = facade.calibration.schema.get(selector);
    assert.ok(examples.length > 0);
    for (const example of examples) {
      assert.deepEqual(facade.calibration.schema.validate(selector, example).has_errors, false);
      if (family === 'cds_tranche') assert.equal(example.upfront_fraction, 0.0425);
    }
  });
}
