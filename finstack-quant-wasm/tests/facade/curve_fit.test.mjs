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
  invalid.terms[0].knots.candidates = [1, 1, 2];
  assert.throws(
    () => curve_fit.modelSpecNew(invalid),
    validation(/candidate knots must be strictly increasing/)
  );

  const fixed = example();
  fixed.terms[0].knots = { kind: 'fixed', values: [1, 2] };
  assert.throws(
    () => curve_fit.modelSpecNew(fixed),
    validation(/fixed knots need at least three values, found 2/)
  );

  const uncounted = example();
  uncounted.terms[0].knots.min_count = 0;
  assert.throws(
    () => curve_fit.modelSpecNew(uncounted),
    validation(/min_count must be at least 1/)
  );

  const burnIn = example();
  burnIn.loss.burn_in = 400;
  assert.throws(() => curve_fit.modelSpecNew(burnIn), validation(/burn_in/));
});

test('a shared term belongs to a joint fit and takes one weight', () => {
  const shared = example();
  shared.terms[1].scope = 'shared';
  assert.throws(
    () => curve_fit.modelSpecNew(shared),
    validation(/scope 'shared' needs the cohort mode 'joint'/)
  );

  // The same spec under the joint mode is accepted and keeps its scopes.
  shared.cohort.mode = 'joint';
  assert.deepEqual(curve_fit.modelSpecNew(shared), shared);

  // A shared spline has one set of knots, so they cannot be chosen cohort
  // by cohort.
  const spline = structuredClone(shared);
  spline.terms[0].scope = 'shared';
  assert.throws(
    () => curve_fit.modelSpecNew(spline),
    validation(/support knots are chosen for each cohort and need the scope 'per_cohort'/)
  );

  // A weight per cohort belongs to a term each cohort owns.
  spline.terms[0].knots = { kind: 'fixed', values: [1, 5, 10] };
  assert.throws(
    () => curve_fit.modelSpecNew(spline),
    validation(/'lambda_s' weights a penalty of the shared term 'base'/)
  );
  spline.search.values.lambda_s = { scalar: 5 };
  assert.deepEqual(curve_fit.modelSpecNew(spline), spline);

  // A scope is one of two words, and every term states one.
  const unknown = example();
  unknown.terms[0].scope = 'global';
  assert.throws(() => curve_fit.modelSpecNew(unknown), validation(/global/));
  const missing = example();
  delete missing.terms[1].scope;
  assert.throws(() => curve_fit.modelSpecNew(missing), validation(/scope/));
});

test('a constraint is checked against the terms, the cohorts and the grid', () => {
  const change = (edit) => {
    const spec = example();
    edit(spec);
    return () => curve_fit.modelSpecNew(spec);
  };
  const cases = [
    [(spec) => (spec.control.feasibility_tolerance = 0), /feasibility_tolerance/],
    [(spec) => delete spec.constraints, /constraints/],
    [(spec) => (spec.constraints[0].name = ''), /name is empty/],
    [(spec) => (spec.constraints[0].high.cohort = 'CCC'), /which the spec does not declare/],
    [(spec) => (spec.constraints[0].high.effects = []), /does not say how term 'currency' enters/],
    [
      (spec) => (spec.constraints[0].high = { kind: 'constant', value: 1 }),
      /both sides are constants/,
    ],
    [
      (spec) =>
        (spec.constraints[0].low = {
          kind: 'row',
          cohort: 'AA',
          effects: [{ kind: 'average', term: 'currency' }],
        }),
      /needs the cohort mode 'joint'/,
    ],
    [(spec) => (spec.constraints[0].grid.column = 'spread'), /not the spline's x column/],
    [(spec) => (spec.constraints[0].grid.points.step = 0), /step must be finite and positive/],
    [(spec) => (spec.constraints[0].extra = 1), /extra/],
  ];
  for (const [edit, pattern] of cases) {
    assert.throws(change(edit), validation(pattern), String(pattern));
  }
});

test('a ladder is stated in full and belongs to a joint fit', () => {
  const ladder = {
    kind: 'ordered_ladder',
    name: 'rating_order',
    across: ['AAA', 'AA', 'A'],
    within: null,
    others: [{ kind: 'level', term: 'currency', level: 'USD' }],
    grid: {
      column: 'duration',
      points: { kind: 'stepped', over: 'union', step: 0.5 },
      pairing: 'same',
    },
    gap: 0,
  };
  const joint = example();
  joint.cohort.mode = 'joint';
  joint.constraints.push(ladder);
  assert.deepEqual(curve_fit.modelSpecNew(joint), joint);

  // Cohorts fitted one at a time cannot be held in order.
  const apart = structuredClone(joint);
  apart.cohort.mode = 'independent';
  assert.throws(
    () => curve_fit.modelSpecNew(apart),
    validation(/orders 3 cohorts, which needs the cohort mode 'joint'/)
  );

  // `within` takes null for an order across cohorts alone, and is written.
  const unstated = structuredClone(joint);
  delete unstated.constraints[1].within;
  assert.throws(() => curve_fit.modelSpecNew(unstated), validation(/within/));
  const byLevel = structuredClone(joint);
  byLevel.constraints[1].within = { term: 'currency', levels: ['USD', 'EUR'] };
  byLevel.constraints[1].others = [];
  assert.deepEqual(curve_fit.modelSpecNew(byLevel), byLevel);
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
  invalid.terms[0].knots.candidates = [1, 1, 2];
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
      scope: 'per_cohort',
      penalties: [{ kind: 'curvature', weight: 'lambda' }],
    },
    {
      kind: 'categorical',
      name: 'ccy',
      column: 'level',
      unseen: 'zero',
      scope: 'per_cohort',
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
  control: {
    tolerance: 1e-10,
    max_iterations: 200,
    min_pivot: 1e-10,
    feasibility_tolerance: 1e-9,
  },
  constraints: [],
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
    const { cohorts, constraints } = model.getDiagnostics();
    assert.equal(cohorts.length, 2);
    // A spec with no constraint has no row to bind and no summary of one.
    assert.deepEqual(constraints, []);
    assert.equal(cohorts[0].binding_rows, 0);
    const [fitted, empty] = cohorts;
    assert.equal(fitted.cohort, 'A');
    assert.deepEqual(fitted.outcome, { status: 'converged' });
    assert.equal(fitted.observations, REFERENCE.inputs.x.length);
    assert.equal(fitted.iterations, 0);
    // Fixed knots are every cohort's knots; a cohort with no rows has none.
    assert.deepEqual(fitted.knots, REFERENCE.inputs.knots);
    assert.ok(fitted.degrees_of_freedom > 2 && fitted.degrees_of_freedom < 6);
    assert.equal(fitted.scale, null);
    assert.ok(fitted.min_pivot > 0 && fitted.min_pivot <= 1);
    assert.deepEqual(empty, {
      cohort: 'BBB',
      outcome: { status: 'no_data' },
      observations: 0,
      weight_sum: 0,
      effective_sample_size: 0,
      knots: [],
      iterations: 0,
      degrees_of_freedom: null,
      binding_rows: null,
      scale: null,
      threshold: null,
      min_pivot: null,
      min_curve_value: null,
      tabulation_error: null,
    });
    assert.ok(fitted.min_curve_value > 0);
    assert.ok(fitted.tabulation_error >= 0 && fitted.tabulation_error < 1e-9);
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

const floorAt = (name, value, cohort = 'ALL') => ({
  kind: 'compare',
  name,
  high: { kind: 'row', cohort, effects: [{ kind: 'average', term: 'ccy' }] },
  low: { kind: 'constant', value },
  grid: {
    column: 'x',
    points: { kind: 'stepped', over: 'union', step: 0.25 },
    pairing: 'same',
  },
  relation: 'ge',
  gap: 0,
});

test('a constraint that binds moves the fit and reports every row', () => {
  const free = curve_fit.fit(referenceSpec(), referenceTable());
  const lowest = free.getDiagnostics().cohorts[0].min_curve_value;
  const unmoved = referenceSpec();
  unmoved.constraints = [floorAt('loose', lowest - 1)];
  const spec = referenceSpec();
  spec.constraints = [floorAt('loose', lowest - 1), floorAt('tight', lowest + 0.5)];
  const loose = curve_fit.fit(unmoved, referenceTable());
  const held = curve_fit.fit(spec, referenceTable());
  try {
    // A floor the free curve clears changes nothing, to the bit.
    assert.deepEqual(loose.predict(referenceTable()), free.predict(referenceTable()));
    assert.equal(loose.getDiagnostics().cohorts[0].binding_rows, 0);

    const diagnostics = held.getDiagnostics();
    assert.notDeepEqual(held.predict(referenceTable()), free.predict(referenceTable()));
    assert.equal(diagnostics.constraints.length, 2);
    diagnostics.constraints.forEach((summary, index) => {
      assert.deepEqual(Object.keys(summary).sort(), [
        'comparison',
        'max_violation',
        'outcome',
        'rows',
      ]);
      assert.deepEqual({ kind: 'compare', ...summary.comparison }, spec.constraints[index]);
      assert.deepEqual(summary.outcome, { status: 'enforced' });
      assert.ok(summary.rows.length > 0);
      for (const row of summary.rows) {
        assert.deepEqual(Object.keys(row).sort(), [
          'binding',
          'high_x',
          'low_x',
          'multiplier',
          'slack',
        ]);
        assert.equal(row.high_x, row.low_x);
        assert.ok(row.slack >= -1e-9);
        assert.equal(row.binding, Math.abs(row.slack) <= 1e-9);
        assert.ok(row.binding || row.multiplier === 0);
      }
    });
    const [looseRows, tightRows] = diagnostics.constraints.map((summary) => summary.rows);
    assert.ok(looseRows.every((row) => !row.binding));
    const binding = tightRows.filter((row) => row.binding).length;
    assert.ok(binding > 0);
    assert.equal(diagnostics.cohorts[0].binding_rows, binding);
    // Between its grid points the curve may dip under the floor, by far
    // less than the half unit it was raised.
    assert.equal(diagnostics.constraints[0].max_violation, 0);
    assert.ok(
      diagnostics.constraints[1].max_violation >= 0 &&
        diagnostics.constraints[1].max_violation < 0.05
    );
    assert.ok(diagnostics.cohorts[0].min_curve_value > lowest + 0.45);
  } finally {
    free.free();
    loose.free();
    held.free();
  }
});

test('a comparison that cannot be made is skipped with its reason', () => {
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [floorAt('a_floor', 0, 'A'), floorAt('bbb_floor', 0, 'BBB')];
  const table = referenceTable();
  table.columns.push(
    strings(
      'rating',
      REFERENCE.inputs.x.map(() => 'A')
    )
  );
  const model = curve_fit.fit(spec, table);
  try {
    const [made, skipped] = model.getDiagnostics().constraints;
    assert.deepEqual(made.outcome, { status: 'enforced' });
    const comparison = structuredClone(spec.constraints[1]);
    delete comparison.kind;
    assert.deepEqual(skipped, {
      comparison,
      outcome: { status: 'skipped', reason: 'cohort_not_fitted' },
      rows: [],
      max_violation: null,
    });
  } finally {
    model.free();
  }
});

test('constraints no fit satisfies are an error naming the constraint and the point', () => {
  const spec = referenceSpec();
  const cap = floorAt('cap', 0);
  [cap.high, cap.low] = [{ kind: 'constant', value: 0 }, cap.high];
  spec.constraints = [floorAt('floor', 1), cap];
  assert.throws(
    () => curve_fit.fit(spec, referenceTable()),
    validation(/constraint '(floor|cap)' \(.*\) at x .* cannot all hold/)
  );

  // Two pins of one point to two values contradict one another.
  const pin = {
    ...floorAt('pin', 10),
    relation: 'eq',
    grid: { column: 'x', points: { kind: 'fixed', values: [5] }, pairing: 'same' },
  };
  const other = { ...structuredClone(pin), name: 'other_pin' };
  other.low.value = 11;
  spec.constraints = [pin, other];
  assert.throws(
    () => curve_fit.fit(spec, referenceTable()),
    validation(/constraint 'other_pin' .* at x 5 is an equality that contradicts the other/)
  );
});

const pinAt = (name, at, value, cohort = 'ALL') => ({
  ...floorAt(name, value, cohort),
  relation: 'eq',
  grid: { column: 'x', points: { kind: 'fixed', values: [at] }, pairing: 'same' },
});

test('pins too close to hold together are an error naming the second', () => {
  const spec = referenceSpec();
  // One apart in value, at a point a ten-millionth away: the second repeats
  // the first to within one part in 100,000 and asks for another value.
  spec.constraints = [pinAt('pin', 5, 10), pinAt('other_pin', 5 + 1e-7, 11)];
  assert.throws(
    () => curve_fit.fit(spec, referenceTable()),
    validation(
      /constraint 'other_pin' .* at x 5\.0000001 is an equality that contradicts the other/
    )
  );
  // A thousandth apart the curve passes through both.
  spec.constraints = [pinAt('pin', 5, 10), pinAt('other_pin', 5.001, 11)];
  const model = curve_fit.fit(spec, referenceTable());
  try {
    assert.deepEqual(
      model.getDiagnostics().constraints.map((summary) => summary.outcome),
      [{ status: 'enforced' }, { status: 'enforced' }]
    );
  } finally {
    model.free();
  }
});

test('an equality on a grid denser than the spline is held and measured at its points', () => {
  const spec = referenceSpec();
  const held = floorAt('held', 10);
  held.relation = 'eq';
  held.grid.points.step = 0.05;
  spec.constraints = [held];
  const model = curve_fit.fit(spec, referenceTable());
  try {
    const [summary] = model.getDiagnostics().constraints;
    assert.deepEqual(summary.outcome, { status: 'enforced' });
    assert.ok(summary.rows.length > 100);
    const worst = Math.max(...summary.rows.map((row) => Math.abs(row.slack)));
    assert.ok(worst <= 1e-9);
    assert.ok(Math.abs(summary.max_violation - worst) <= 1e-12);
  } finally {
    model.free();
  }

  // One pin is met at its point, and the rest of the curve is not measured
  // against it.
  spec.constraints = [pinAt('pin', 5, 10)];
  const pinned = curve_fit.fit(spec, referenceTable());
  try {
    assert.ok(pinned.getDiagnostics().constraints[0].max_violation <= 1e-9);
    const away = pinned.predict(referenceTable()).map((value) => Math.abs(value - 10));
    assert.ok(Math.max(...away) > 1);
  } finally {
    pinned.free();
  }
});

test("a solve the constraints defeat is that cohort's outcome and the others are fitted", () => {
  // Two cohorts with the same rows. `A` is pinned to zero at one point and
  // to a billion a thousandth away, which puts coefficients near a trillion,
  // where no slack can be shown to be within a billionth.
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [pinAt('low_pin', 5, 0, 'A'), pinAt('high_pin', 5.001, 1e9, 'A')];
  const rows = REFERENCE.inputs.x.length;
  const twice = (values) => [...values, ...values];
  const ratings = (rating) => REFERENCE.inputs.x.map(() => rating);
  const columns = (rating) => [
    floats('x', REFERENCE.inputs.x),
    floats('y', REFERENCE.inputs.y),
    floats('w', REFERENCE.inputs.weight),
    strings('level', REFERENCE.inputs.level),
    strings('rating', ratings(rating)),
  ];
  const both = {
    row_count: 2 * rows,
    columns: [
      floats('x', twice(REFERENCE.inputs.x)),
      floats('y', twice(REFERENCE.inputs.y)),
      floats('w', twice(REFERENCE.inputs.weight)),
      strings('level', twice(REFERENCE.inputs.level)),
      strings('rating', [...ratings('A'), ...ratings('BBB')]),
    ],
  };
  const model = curve_fit.fit(spec, both);
  try {
    const { cohorts, constraints } = model.getDiagnostics();
    assert.deepEqual(cohorts[0].outcome, {
      status: 'solve_failed',
      failure: 'row_outside_tolerance',
    });
    assert.equal(cohorts[0].degrees_of_freedom, null);
    assert.equal(cohorts[0].binding_rows, null);
    assert.deepEqual(cohorts[1].outcome, { status: 'converged' });
    assert.deepEqual(
      constraints.map((summary) => summary.outcome),
      [
        { status: 'skipped', reason: 'cohort_not_fitted' },
        { status: 'skipped', reason: 'cohort_not_fitted' },
      ]
    );

    // The other cohort is the fit it would have been, and is served.
    const predicted = model.predict({ row_count: rows, columns: columns('BBB') });
    withinRelative(predicted, REFERENCE.expected.fitted, 1e-8, 'the other cohort');
    assert.throws(
      () => model.predict({ row_count: rows, columns: columns('A') }),
      validation(/cohort 'A', which has no converged fit \(outcome: solve_failed\)/)
    );
    const curve = model.publish(AS_OF);
    try {
      assert.deepEqual(
        curve.cohorts.map((cohort) => cohort.curve === null),
        [true, false]
      );
      const loaded = curve_fit.PublishedCurve.fromJson(curve.toJson());
      try {
        assert.equal(loaded.toJson(), curve.toJson());
      } finally {
        loaded.free();
      }
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }
});

test('a published curve says what each comparison came to', () => {
  // `A` is held at or above a floor it clears; `BBB` has no rows, so the same
  // floor on it cannot be compared.
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [floorAt('a_floor', -1000, 'A'), floorAt('bbb_floor', -1000, 'BBB')];
  const table = referenceTable();
  table.columns.push(
    strings(
      'rating',
      REFERENCE.inputs.x.map(() => 'A')
    )
  );
  const model = curve_fit.fit(spec, table);
  try {
    const curve = model.publish(AS_OF);
    try {
      const [held, skipped] = curve.constraints;
      assert.deepEqual(Object.keys(held), ['comparison', 'outcome', 'max_violation']);
      assert.deepEqual({ kind: 'compare', ...held.comparison }, spec.constraints[0]);
      assert.deepEqual(held.outcome, { status: 'enforced' });
      assert.equal(held.max_violation, 0);
      assert.equal(skipped.comparison.name, 'bbb_floor');
      assert.deepEqual(skipped.outcome, { status: 'skipped', reason: 'cohort_not_fitted' });
      assert.equal(skipped.max_violation, null);
      // Each entry is the diagnostics' entry without its grid rows.
      assert.deepEqual(
        curve.constraints,
        model.getDiagnostics().constraints.map((entry) => ({
          comparison: entry.comparison,
          outcome: entry.outcome,
          max_violation: entry.max_violation,
        }))
      );

      const document = JSON.parse(curve.toJson());
      assert.deepEqual(document.constraints, curve.constraints);
      const loaded = curve_fit.PublishedCurve.fromJson(document);
      try {
        assert.deepEqual(loaded.constraints, curve.constraints);
      } finally {
        loaded.free();
      }
      // The loader holds the list to the spec's comparisons.
      document.constraints.pop();
      assert.throws(
        () => curve_fit.PublishedCurve.fromJson(document),
        (error) => /constraints must be the 2 comparisons/.test(error.message)
      );
    } finally {
      curve.free();
    }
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

const SERVING = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/curve_fit/tests/data/reference/serving_curve.json',
      import.meta.url
    ),
    'utf8'
  )
);
const AS_OF = '2026-12-12';
const notFound = (pattern) => (error) =>
  error instanceof Error &&
  error.name === 'FinstackError' &&
  error.kind === 'not_found' &&
  pattern.test(error.message);
const query = (cohort, x, level) => ({
  cohort,
  x,
  levels: level === undefined ? {} : { ccy: level },
});
const withinRelative = (ours, reference, relative, what) => {
  const size = Math.max(...reference.map(Math.abs));
  assert.equal(ours.length, reference.length, what);
  ours.forEach((value, index) => {
    assert.ok(Math.abs(value - reference[index]) <= relative * size, `${what} ${index}`);
  });
};
/** A two-cohort fit of the reference rows, all of them in cohort `A`. */
const byRating = (unseen = 'zero') => {
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.terms[1].unseen = unseen;
  const table = referenceTable();
  table.columns.push(
    strings(
      'rating',
      REFERENCE.inputs.x.map(() => 'A')
    )
  );
  return curve_fit.fit(spec, table);
};
const publishByRating = (unseen) => {
  const model = byRating(unseen);
  try {
    return model.publish(AS_OF);
  } finally {
    model.free();
  }
};

const JOINT = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/curve_fit/tests/data/reference/joint_fit.json',
      import.meta.url
    ),
    'utf8'
  )
);

test('support knots are chosen for each cohort from its own rows', () => {
  // `A` holds eight rows around each of 1, 2, 3 and 5; `BBB` around each of
  // 3, 5, 7 and 10; `BB` holds two rows around each of 3, 5 and 7.
  const centers = { A: [1, 2, 3, 5], BBB: [3, 5, 7, 10], BB: [3, 5, 7] };
  const rows = [
    ['A', 8],
    ['BBB', 8],
    ['BB', 2],
  ].flatMap(([rating, count]) =>
    centers[rating].flatMap((center) =>
      Array.from({ length: count }, (_, index) => [
        rating,
        center + 0.05 * (index - (count - 1) / 2),
      ])
    )
  );
  const table = {
    row_count: rows.length,
    columns: [
      strings(
        'rating',
        rows.map(([rating]) => rating)
      ),
      floats(
        'x',
        rows.map(([, x]) => x)
      ),
      floats(
        'y',
        rows.map(([, x]) => 100 + 20 * Math.log1p(x) + Math.sin(7 * x))
      ),
      floats(
        'w',
        rows.map(() => 1)
      ),
      strings(
        'level',
        rows.map((_, index) => ['USD', 'EUR'][index % 2])
      ),
    ],
  };
  const spec = referenceSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB', 'BB'] };
  spec.terms[0].knots = {
    kind: 'support',
    candidates: [1, 2, 3, 5, 7, 10, 15],
    min_count: 5,
  };
  assert.deepEqual(curve_fit.modelSpecNew(spec), spec);

  const model = curve_fit.fit(spec, table);
  try {
    assert.deepEqual(
      model.getDiagnostics().cohorts.map((cohort) => cohort.outcome),
      [{ status: 'converged' }, { status: 'converged' }, { status: 'unidentified', check: 'knots' }]
    );
    // The nodes are the knots a cohort kept and the two ends of its rows.
    const curve = model.publish('2026-06-30');
    try {
      const nodes = curve.cohorts.map((cohort) => cohort.curve?.nodes.map((node) => node.x));
      withinRelative(nodes[0], [0.825, 1, 2, 3, 5, 5.175], 1e-12, 'A');
      withinRelative(nodes[1], [2.825, 3, 5, 7, 10, 10.175], 1e-12, 'BBB');
      assert.equal(nodes[2], undefined);
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }
});

test('a joint fit equals the reference and counts its shared term once', () => {
  const { inputs, expected } = JOINT;
  const spec = referenceSpec();
  spec.cohort = { mode: 'joint', column: 'rating', levels: inputs.cohorts };
  spec.terms[0].knots.values = inputs.knots;
  Object.assign(spec.terms[1], { scope: 'shared', unseen: 'error' });
  spec.search.values = {
    lambda: { per_cohort: inputs.lambda_spline },
    ridge: { scalar: inputs.lambda_ridge },
  };
  Object.assign(spec.control, {
    tolerance: inputs.tolerance,
    max_iterations: inputs.max_iterations,
  });
  const table = (response) => ({
    row_count: inputs.x.length,
    columns: [
      strings('rating', inputs.cohort),
      floats('x', inputs.x),
      floats('y', response),
      floats('w', inputs.weight),
      strings('level', inputs.level),
    ],
  });
  const relative = JOINT.tolerance.relative;
  const size = Math.max(...expected.fitted.map(Math.abs));
  const model = curve_fit.fit(spec, table(inputs.y));
  try {
    model.predict(table(inputs.y)).forEach((value, index) => {
      assert.ok(Math.abs(value - expected.fitted[index]) <= relative * size, `row ${index}`);
    });

    // The degrees of freedom are split: each cohort's own, and the shared
    // term's once, beside them.
    const diagnostics = model.getDiagnostics();
    const edf = expected.degrees_of_freedom;
    for (const cohort of diagnostics.cohorts) {
      assert.deepEqual(cohort.outcome, { status: 'converged' });
      withinRelative([cohort.degrees_of_freedom], [edf[cohort.cohort]], relative, cohort.cohort);
    }
    withinRelative([diagnostics.shared_degrees_of_freedom], [edf.shared], relative, 'shared');

    // Every cohort publishes the one set of effects, and the curve carries
    // the shared number through its stored form.
    const curve = model.publish(AS_OF);
    try {
      const [first, second] = curve.cohorts.map((cohort) => cohort.curve.effects);
      assert.deepEqual(first, second);
      assert.deepEqual(
        first.map((effect) => effect.level),
        expected.levels
      );
      first.forEach((effect, index) => {
        assert.ok(
          Math.abs(effect.value - expected.effects[index]) <= relative * size,
          effect.level
        );
      });
      assert.equal(curve.sharedDegreesOfFreedom, diagnostics.shared_degrees_of_freedom);
      const stored = curve_fit.PublishedCurve.fromJson(curve.toJson());
      try {
        assert.equal(stored.sharedDegreesOfFreedom, curve.sharedDegreesOfFreedom);
      } finally {
        stored.free();
      }
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }

  // A joint fit that did not converge has no shared number, and a curve
  // that claims one for it does not load.
  spec.loss = { kind: 'huber', multiple: 1.345, floor: 0.01, burn_in: 1 };
  spec.control.max_iterations = 2;
  const stalled = curve_fit.fit(spec, table(inputs.y_huber));
  try {
    const diagnostics = stalled.getDiagnostics();
    assert.deepEqual(
      diagnostics.cohorts.map((cohort) => cohort.outcome),
      [{ status: 'not_converged' }, { status: 'not_converged' }]
    );
    assert.equal(diagnostics.shared_degrees_of_freedom, null);
    const curve = stalled.publish(AS_OF);
    try {
      assert.equal(curve.sharedDegreesOfFreedom, undefined);
      const claimed = { ...JSON.parse(curve.toJson()), shared_degrees_of_freedom: 1 };
      assert.throws(
        () => curve_fit.PublishedCurve.fromJson(claimed),
        (error) =>
          contractError('contract/semantic-invalid')(error) &&
          /shared_degrees_of_freedom/.test(error.message)
      );
    } finally {
      curve.free();
    }
  } finally {
    stalled.free();
  }
});

test('the serving fixture fits the rows of the categorical fixture', () => {
  for (const key of ['x', 'y', 'weight', 'level', 'knots', 'lambda_spline', 'lambda_ridge']) {
    assert.deepEqual(SERVING.inputs[key], REFERENCE.inputs[key], key);
  }
});

test('value equals predict past the range on both sides, for an object and for text', () => {
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  const curve = model.publish(AS_OF);
  try {
    assert.ok(curve instanceof curve_fit.PublishedCurve);
    const low = Math.min(...REFERENCE.inputs.x);
    const high = Math.max(...REFERENCE.inputs.x);
    const grid = Array.from({ length: 81 }, (_, step) => low - 2 + ((high - low + 4) * step) / 80);
    grid.push(low, high);
    for (const level of [...SERVING.expected.levels, 'JPY']) {
      const predicted = model.predict({
        row_count: grid.length,
        columns: [
          floats('x', grid),
          strings(
            'level',
            grid.map(() => level)
          ),
        ],
      });
      const served = grid.map((x) => curve.value(query('ALL', x, level)));
      withinRelative(served, Array.from(predicted), 1e-13, level);
      assert.deepEqual(
        grid.map((x) => curve.value(JSON.stringify(query('ALL', x, level)))),
        served
      );
    }
    // Flat outside the range.
    assert.equal(curve.value(query('ALL', low - 50)), curve.value(query('ALL', low)));
    assert.equal(curve.value(query('ALL', high + 50)), curve.value(query('ALL', high)));
  } finally {
    curve.free();
    model.free();
  }
});

test('value equals an independent interpolation of the reference fit', () => {
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  const curve = model.publish(AS_OF);
  try {
    const relative = SERVING.tolerance.fit_relative;
    const { query_x: queryX } = SERVING.inputs;
    withinRelative(
      queryX.map((x) => curve.value(query('ALL', x))),
      SERVING.expected.base_values,
      relative,
      'base'
    );
    for (const level of SERVING.expected.levels) {
      withinRelative(
        queryX.map((x) => curve.value(query('ALL', x, level))),
        SERVING.expected.level_values[level],
        relative,
        level
      );
    }
    const [{ curve: stored }] = curve.cohorts;
    assert.deepEqual(
      stored.nodes.map((node) => node.x),
      SERVING.expected.node_x
    );
    assert.equal(stored.x_min, SERVING.expected.x_min);
    assert.equal(stored.x_max, SERVING.expected.x_max);
    withinRelative(
      stored.nodes.map((node) => node.value),
      SERVING.expected.node_values,
      relative,
      'node'
    );
  } finally {
    curve.free();
    model.free();
  }
});

test('a published curve lists every declared cohort and loads back to equal text', () => {
  const curve = publishByRating();
  try {
    assert.equal(curve.asOf, AS_OF);
    const { cohorts } = curve;
    assert.deepEqual(
      cohorts.map(({ summary }) => [summary.cohort, summary.outcome.status]),
      [
        ['A', 'converged'],
        ['BBB', 'no_data'],
      ]
    );
    assert.equal(cohorts[1].curve, null);
    assert.deepEqual(Object.keys(cohorts[0].curve), ['x_min', 'x_max', 'nodes', 'effects']);
    assert.deepEqual(
      cohorts[0].curve.effects.map((effect) => [effect.term, effect.level]),
      SERVING.expected.levels.map((level) => ['ccy', level])
    );
    assert.equal(cohorts[1].summary.min_curve_value, null);
    assert.ok(cohorts[0].summary.tabulation_error < 1e-9);
    const expectedSpec = referenceSpec();
    expectedSpec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
    assert.deepEqual(curve.spec, curve_fit.modelSpecNew(expectedSpec));

    const text = curve.toJson();
    const document = JSON.parse(text);
    assert.deepEqual(Object.keys(document), [
      'schema',
      'as_of',
      'spec',
      'cohorts',
      'shared_degrees_of_freedom',
      'constraints',
    ]);
    // Cohorts fitted one at a time share no term.
    assert.equal(document.shared_degrees_of_freedom, null);
    // A spec with no constraint has no comparison to report.
    assert.deepEqual(document.constraints, []);
    assert.deepEqual(curve.constraints, []);
    assert.equal(document.schema, 'finstack_quant.curve_fit_published_curve/1');
    assert.equal(document.as_of, AS_OF);
    assert.deepEqual(document.cohorts, cohorts);
    for (const input of [text, document]) {
      const loaded = curve_fit.PublishedCurve.fromJson(input);
      try {
        assert.equal(loaded.toJson(), text);
        assert.equal(loaded.value(query('A', 5, 'EUR')), curve.value(query('A', 5, 'EUR')));
      } finally {
        loaded.free();
      }
    }
    // Equal inputs give equal published text.
    const again = publishByRating();
    try {
      assert.equal(again.toJson(), text);
    } finally {
      again.free();
    }
  } finally {
    curve.free();
  }
});

test('fromJson goes through the strict loader and reports contract findings', () => {
  const curve = publishByRating();
  const document = JSON.parse(curve.toJson());
  curve.free();
  const changed = (change) => {
    const copy = structuredClone(document);
    change(copy);
    return copy;
  };
  const cases = [
    [
      changed((copy) => {
        copy.schema = 'finstack_quant.curve_fit_published_curve/2';
      }),
      'contract/version-unsupported',
      /unsupported contract version/,
    ],
    [
      changed((copy) => {
        copy.cohorts[0].curve.extra = 1;
      }),
      'contract/structure-invalid',
      /extra/,
    ],
    [
      changed((copy) => {
        copy.cohorts[0].curve.nodes.reverse();
      }),
      'contract/semantic-invalid',
      /strictly ascending/,
    ],
    [
      changed((copy) => {
        copy.cohorts[0].curve = null;
      }),
      'contract/semantic-invalid',
      /has no curve/,
    ],
    [
      changed((copy) => {
        copy.cohorts.reverse();
      }),
      'contract/semantic-invalid',
      /declared order/,
    ],
    [
      changed((copy) => {
        copy.spec.control.max_iterations = 0;
      }),
      'contract/semantic-invalid',
      /max_iterations/,
    ],
  ];
  for (const [invalid, code, pattern] of cases) {
    for (const input of [invalid, JSON.stringify(invalid)]) {
      assert.throws(
        () => curve_fit.PublishedCurve.fromJson(input),
        (error) => contractError(code)(error) && pattern.test(error.message),
        code
      );
    }
  }
  assert.throws(() => curve_fit.PublishedCurve.fromJson('{'), contractError());
  assert.throws(() => curve_fit.PublishedCurve.fromJson(42), typeError(/^json: /));
});

test('value names what the curve does not hold', () => {
  const curve = publishByRating();
  const strict = publishByRating('error');
  try {
    assert.throws(() => curve.value(query('CCC', 5)), notFound(/cohort 'CCC'/));
    assert.throws(
      () => curve.value({ cohort: 'A', x: 5, levels: { sector: 'TECH' } }),
      notFound(/categorical term 'sector'/)
    );
    assert.throws(
      () => curve.value({ cohort: 'A', x: 5, levels: { base: 'x' } }),
      notFound(/categorical term 'base'/)
    );
    assert.throws(() => curve.value(query('BBB', 5)), validation(/'BBB'.*no_data/));
    // JSON has no non-finite number, so one in an object is refused before
    // the query is read.
    for (const x of [Number.NaN, Infinity, -Infinity]) {
      assert.throws(() => curve.value(query('A', x)), typeError(/^query/));
    }
    // An unseen level reads the base curve under `zero` and is an error
    // under `error`.
    assert.equal(curve.value(query('A', 5, 'JPY')), curve.value(query('A', 5)));
    assert.throws(
      () => strict.value(query('A', 5, 'JPY')),
      notFound(/level 'JPY' of term 'ccy' in cohort 'A'/)
    );
    assert.equal(strict.value(query('A', 5, 'EUR')), curve.value(query('A', 5, 'EUR')));

    assert.throws(() => curve.value({ cohort: 'A', x: 5 }), validation(/error: query: /));
    for (const unknown of [
      { cohort: 'A', x: 5, levels: {}, extra: 1 },
      JSON.stringify({ cohort: 'A', x: 5, levels: {}, extra: 1 }),
    ]) {
      assert.throws(() => curve.value(unknown), validation(/error: query: .*extra/));
    }
    assert.throws(() => curve.value('{'), validation(/error: query: /));
    assert.throws(() => curve.value(42), typeError(/^query: /));
  } finally {
    curve.free();
    strict.free();
  }
});

test('the table views agree with the cohorts', () => {
  const curve = publishByRating();
  try {
    const [{ curve: stored }] = curve.cohorts;
    const rows = curve.getCurveRows();
    assert.equal(rows.row_count, stored.nodes.length);
    assert.deepEqual(
      rows.columns.map((column) => [column.name, column.data.type]),
      [
        ['cohort', 'string'],
        ['x', 'float64'],
        ['value', 'float64'],
      ]
    );
    assert.deepEqual(
      rows.columns[0].data.values,
      stored.nodes.map(() => 'A')
    );
    assert.deepEqual(
      rows.columns[1].data.values,
      stored.nodes.map((node) => node.x)
    );
    assert.deepEqual(
      rows.columns[2].data.values,
      stored.nodes.map((node) => node.value)
    );

    const effects = curve.getEffectRows();
    assert.equal(effects.row_count, stored.effects.length);
    assert.deepEqual(
      effects.columns.map((column) => column.name),
      ['cohort', 'term', 'level', 'value', 'unit']
    );
    assert.deepEqual(
      effects.columns[2].data.values,
      stored.effects.map((effect) => effect.level)
    );
    assert.deepEqual(
      effects.columns[3].data.values,
      stored.effects.map((effect) => effect.value)
    );
    assert.deepEqual(
      effects.columns[4].data.values,
      stored.effects.map(() => 'bp')
    );
  } finally {
    curve.free();
  }
});

test('publish takes an ISO date and nothing else', () => {
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  try {
    assert.throws(() => model.publish('12 December 2026'), validation(/12 December 2026/));
    assert.throws(() => model.publish('2026-13-01'), validation(/2026-13-01/));
    assert.throws(() => model.publish(20261212), typeError(/^asOf/));
    assert.throws(() => model.publish(), typeError(/^asOf/));
  } finally {
    model.free();
  }
});
