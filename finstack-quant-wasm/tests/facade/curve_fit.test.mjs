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
  burnIn.loss.burn_in = 400;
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

const REFERENCE = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/curve_fit/tests/data/reference/categorical_fit.json',
      import.meta.url
    ),
    'utf8'
  )
);
const referenceSpec = () => ({
  schema: 'finstack_quant.curve_fit_spec/1',
  cohort: { mode: 'pooled', label: 'ALL' },
  response: { column: 'y', transform: 'identity', unit: 'bp' },
  weights: { kind: 'raw', column: 'w' },
  terms: [
    {
      kind: 'spline',
      name: 'base',
      x: 'x',
      basis: 'natural_cubic',
      knots: { kind: 'fixed', values: REFERENCE.inputs.knots },
      penalties: [{ kind: 'curvature', weight: 'lambda' }],
    },
    {
      kind: 'categorical',
      name: 'ccy',
      column: 'level',
      unseen: 'zero',
      penalties: [{ kind: 'ridge', weight: 'ridge' }],
    },
  ],
  loss: { kind: 'squared' },
  search: {
    kind: 'fixed',
    values: {
      lambda: { scalar: REFERENCE.inputs.lambda_spline },
      ridge: { scalar: REFERENCE.inputs.lambda_ridge },
    },
  },
  control: { tolerance: 1e-10, max_iterations: 200, min_pivot: 1e-10 },
});
const floats = (name, values) => ({ name, data: { type: 'float64', values: [...values] } });
const strings = (name, values) => ({ name, data: { type: 'string', values: [...values] } });
const referenceTable = () => ({
  row_count: REFERENCE.inputs.x.length,
  columns: [
    floats('x', REFERENCE.inputs.x),
    floats('y', REFERENCE.inputs.y),
    floats('w', REFERENCE.inputs.weight),
    strings('level', REFERENCE.inputs.level),
  ],
});
const typeError = (pattern) => (error) =>
  error instanceof TypeError && error.kind === 'invalid_type' && pattern.test(error.message);

test('a fit equals the independent reference, from an object and from JSON text', () => {
  const scale = Math.max(...REFERENCE.expected.fitted.map(Math.abs));
  const tolerance = REFERENCE.tolerance.relative * scale;
  const fromObjects = curve_fit.fit(referenceSpec(), referenceTable());
  const fromText = curve_fit.fit(JSON.stringify(referenceSpec()), JSON.stringify(referenceTable()));
  try {
    assert.ok(fromObjects instanceof curve_fit.FittedModel);
    const predicted = fromObjects.predict(referenceTable());
    assert.ok(predicted instanceof Float64Array);
    assert.equal(predicted.length, REFERENCE.expected.fitted.length);
    predicted.forEach((value, index) => {
      assert.ok(Math.abs(value - REFERENCE.expected.fitted[index]) <= tolerance, `row ${index}`);
    });
    assert.deepEqual(fromText.predict(JSON.stringify(referenceTable())), predicted);
    // predict needs neither the response nor the weights.
    const rows = referenceTable();
    rows.columns = rows.columns.filter((column) => ['x', 'level'].includes(column.name));
    assert.deepEqual(fromObjects.predict(rows), predicted);
  } finally {
    fromObjects.free();
    fromText.free();
  }
});

test('diagnostics report every declared cohort as a plain value', () => {
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  const table = referenceTable();
  table.columns.push(
    strings(
      'rating',
      REFERENCE.inputs.x.map(() => 'A')
    )
  );
  const model = curve_fit.fit(spec, table);
  try {
    const { cohorts } = model.getDiagnostics();
    assert.equal(cohorts.length, 2);
    const [fitted, empty] = cohorts;
    assert.equal(fitted.cohort, 'A');
    assert.deepEqual(fitted.outcome, { status: 'converged' });
    assert.equal(fitted.observations, REFERENCE.inputs.x.length);
    assert.equal(fitted.iterations, 0);
    assert.ok(fitted.degrees_of_freedom > 2 && fitted.degrees_of_freedom < 6);
    assert.equal(fitted.scale, null);
    assert.ok(fitted.min_pivot > 0 && fitted.min_pivot <= 1);
    assert.deepEqual(empty, {
      cohort: 'BBB',
      outcome: { status: 'no_data' },
      observations: 0,
      weight_sum: 0,
      effective_sample_size: 0,
      iterations: 0,
      degrees_of_freedom: null,
      scale: null,
      threshold: null,
      min_pivot: null,
    });
    const unfitted = referenceTable();
    unfitted.columns.push(
      strings(
        'rating',
        REFERENCE.inputs.x.map(() => 'BBB')
      )
    );
    assert.throws(() => model.predict(unfitted), validation(/BBB/));
  } finally {
    model.free();
  }
});

test('fit names the column and the row it rejects', () => {
  const absent = referenceTable();
  absent.columns = absent.columns.filter((column) => column.name !== 'w');
  assert.throws(
    () => curve_fit.fit(referenceSpec(), absent),
    validation(/'w' is not in the table/)
  );

  const nonFinite = referenceTable();
  nonFinite.columns[1].data.values[4] = Number.NaN;
  assert.throws(() => curve_fit.fit(referenceSpec(), nonFinite), validation(/'y'.*row 4/));

  const missing = referenceTable();
  missing.columns[3].data = { type: 'nullable_string', values: [...REFERENCE.inputs.level] };
  missing.columns[3].data.values[5] = null;
  assert.throws(() => curve_fit.fit(referenceSpec(), missing), validation(/'level'.*row 5/));

  const wrongType = referenceTable();
  wrongType.columns[0] = strings('x', REFERENCE.inputs.level);
  assert.throws(() => curve_fit.fit(referenceSpec(), wrongType), validation(/'x'/));

  const misshapen = referenceTable();
  misshapen.columns[0].data.type = 'float32';
  assert.throws(() => curve_fit.fit(referenceSpec(), misshapen), validation(/error: data: /));
  assert.throws(() => curve_fit.fit(referenceSpec(), '{'), validation(/error: data: /));
  assert.throws(() => curve_fit.fit(referenceSpec(), 42), typeError(/^data: /));

  const invalid = referenceSpec();
  invalid.terms[0].knots.values = [1, 1, 2];
  assert.throws(() => curve_fit.fit(invalid, referenceTable()), validation(/strictly increasing/));
});
