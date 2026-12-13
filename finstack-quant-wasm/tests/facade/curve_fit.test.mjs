import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { curve_fit } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const EXAMPLE = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/curve_fit/tests/data/model_spec.json', import.meta.url),
    'utf8'
  )
);
const example = () => structuredClone(EXAMPLE);
const validation = (pattern) => (error) =>
  error instanceof Error &&
  error.name === 'FinstackError' &&
  error.kind === 'validation' &&
  pattern.test(error.message);
const contractError = (code) => (error) =>
  error instanceof Error &&
  error.name === 'ContractValidationError' &&
  error.kind === 'validation' &&
  (code === undefined || error.report.diagnostics[0].code === code);

test('the documented example is accepted as an object and as JSON text', () => {
  const fromObject = curve_fit.modelSpecNew(example());
  assert.deepEqual(fromObject, EXAMPLE);
  assert.deepEqual(curve_fit.modelSpecNew(JSON.stringify(EXAMPLE)), EXAMPLE);
  // The result is itself a spec the function accepts.
  assert.deepEqual(curve_fit.modelSpecNew(fromObject), fromObject);
});

test('map order in the input does not reach the output', () => {
  const reordered = example();
  const values = reordered.search.values;
  reordered.search.values = { lambda_s: values.lambda_s, lambda_a: values.lambda_a };
  assert.equal(
    JSON.stringify(curve_fit.modelSpecNew(reordered)),
    JSON.stringify(curve_fit.modelSpecNew(example()))
  );
});

test('an object of the wrong shape or breaking a rule is a validation error', () => {
  const unknown = example();
  unknown.terms[0].penalties[0].extra = 1;
  assert.throws(() => curve_fit.modelSpecNew(unknown), validation(/extra/));

  const missing = example();
  delete missing.control;
  assert.throws(() => curve_fit.modelSpecNew(missing), validation(/control/));

  const invalid = example();
  invalid.terms[0].knots.values = [1, 1, 2];
  assert.throws(() => curve_fit.modelSpecNew(invalid), validation(/strictly increasing/));

  const burnIn = example();
  burnIn.loss.burn_in = 100;
  assert.throws(() => curve_fit.modelSpecNew(burnIn), validation(/burn_in/));
});

test('JSON text goes through the strict loader and reports contract findings', () => {
  const newer = example();
  newer.schema = 'finstack_quant.curve_fit_spec/2';
  assert.throws(
    () => curve_fit.modelSpecNew(JSON.stringify(newer)),
    contractError('contract/version-unsupported')
  );

  const unknown = example();
  unknown.terms[0].penalties[0].extra = 1;
  assert.throws(
    () => curve_fit.modelSpecNew(JSON.stringify(unknown)),
    contractError('contract/structure-invalid')
  );

  const invalid = example();
  invalid.terms[0].knots.values = [1, 1, 2];
  assert.throws(
    () => curve_fit.modelSpecNew(JSON.stringify(invalid)),
    (error) =>
      contractError('contract/semantic-invalid')(error) && /strictly increasing/.test(error.message)
  );

  assert.throws(() => curve_fit.modelSpecNew('{'), contractError());
});

test('a spec that is neither an object nor a string is a type error', () => {
  assert.throws(
    () => curve_fit.modelSpecNew(42),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
});
