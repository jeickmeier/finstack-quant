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

test('unresolved distinct pins fail the solve without rejecting the constraints', () => {
  const spec = referenceSpec();
  // A line satisfies both pins, but the solver cannot resolve their separation.
  spec.constraints = [pinAt('pin', 5, 10), pinAt('other_pin', 5.0000001, 11)];
  const unresolved = curve_fit.fit(spec, referenceTable());
  try {
    const diagnostics = unresolved.getDiagnostics();
    assert.deepEqual(diagnostics.cohorts[0].outcome, {
      status: 'solve_failed',
      failure: 'stopped',
    });
    assert.deepEqual(
      diagnostics.constraints.map((summary) => summary.outcome),
      [
        { status: 'skipped', reason: 'cohort_not_fitted' },
        { status: 'skipped', reason: 'cohort_not_fitted' },
      ]
    );
  } finally {
    unresolved.free();
  }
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
    // Both endpoints, 189 interior steps and the four fixed spline knots.
    assert.equal(summary.rows.length, 195);
    for (const row of summary.rows) assert.ok(Math.abs(row.slack) <= 1e-9);
    assert.ok(Math.abs(summary.max_violation) <= 1e-12);
    // The reported worst violation is the largest slack among the rows it
    // was measured at, not a separately derived figure.
    const worst = Math.max(...summary.rows.map((row) => Math.abs(row.slack)));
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
    // Independent SciPy natural cubic basis and two-point Gauss integration
    // of curvature. The weighted ridge KKT system fixes the spline at x=5.
    // Allow 1e-8 bp for the different linear solvers.
    const expected = [
      13.117341986478241, 75.32417483448748, 30.528760293585677, 40.87514330117734,
      102.30787148708066, 3.721583643506438, 67.19782529403876, 47.012505802749814,
      20.813597787771705, 137.1068860312831, 19.906327558890098, 43.591366379360544,
      82.75930786249822, 3.7350781628571728, 76.576995619021, 40.748633582807685,
      31.476124119467894, 107.85936414808617, 12.884852796688206, 54.21946026360768,
      64.39470843069995, 17.69686347585819, 85.64867723676834, 19.20943782899584,
      43.323614138751026, 87.86435782747972, 10.034910840176124, 72.9425521688657,
      47.78464802488183, 17.759852535123002, 127.25725760841193, 9.895101424171013,
      54.650781953679214, 77.67721707615091, 11.92698542997096, 73.18590380530188,
      33.49970147823956, 29.085249471840555, 107.03335169824724, 13.376199201528784,
      64.90027159279678, 50.93890867763539, 18.663110580271834, 132.91782333069293,
      22.110443623972067, 49.89174744319434, 87.28853778746179, 3.2936979446071044,
      74.40377142303284, 35.14961551479144, 28.78601576478743, 121.61532249952042,
      14.187449295272994, 51.803180009055225, 68.59299362253515, 7.113599213751808,
      83.5161512042151, 30.879912420811603, 40.514394140700304, 92.53077562245674,
    ];
    const predicted = pinned.predict(referenceTable());
    assert.equal(predicted.length, expected.length);
    predicted.forEach((value, i) => assert.ok(Math.abs(value - expected[i]) <= 1e-8, `row ${i}`));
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
  const rows = [
    [0.825, 111.5450070599395],
    [0.875, 112.41464675743934],
    [0.925, 113.28915997386198],
    [0.975, 114.12705958909366],
    [1.025, 114.88960666806466],
    [1.075, 115.54559492097978],
    [1.125, 116.07521516980405],
    [1.175, 116.47253189616839],
    [1.825, 120.9772864932138],
    [1.875, 121.65107792431091],
    [1.925, 122.25455140331827],
    [1.975, 122.75655107033714],
    [2.025, 123.13750624484516],
    [2.075, 123.39182875878888],
    [2.125, 123.52861362979044],
    [2.175, 123.57055819478346],
    [2.825, 127.63005729179345],
    [2.875, 128.04761292644213],
    [2.925, 128.34583420787126],
    [2.975, 128.51973609471997],
    [3.025, 128.57901110719828],
    [3.075, 128.54686406051084],
    [3.125, 128.45720799672944],
    [3.175, 128.3505613396691],
    [4.825, 135.94824810063764],
    [4.875, 135.83328053477678],
    [4.925, 135.66603931053507],
    [4.975, 135.48737928498582],
    [5.025, 135.33936658259603],
    [5.075, 135.260180783815],
    [5.125, 135.27948830270947],
    [5.175, 135.41484795515115],
    [2.825, 127.63005729179345],
    [2.875, 128.04761292644213],
    [2.925, 128.34583420787126],
    [2.975, 128.51973609471997],
    [3.025, 128.57901110719828],
    [3.075, 128.54686406051084],
    [3.125, 128.45720799672944],
    [3.175, 128.3505613396691],
    [4.825, 135.94824810063764],
    [4.875, 135.83328053477678],
    [4.925, 135.66603931053507],
    [4.975, 135.48737928498582],
    [5.025, 135.33936658259603],
    [5.075, 135.260180783815],
    [5.125, 135.27948830270947],
    [5.175, 135.41484795515115],
    [6.825, 140.540404886756],
    [6.875, 140.43179338657916],
    [6.925, 140.42448049841545],
    [6.975, 140.5347118167292],
    [7.025, 140.76438343956409],
    [7.075, 141.10081326938754],
    [7.125, 141.5182799642033],
    [7.175, 141.9811429346303],
    [9.825, 147.3036422039177],
    [9.875, 147.73929299576525],
    [9.925, 148.17331313388752],
    [9.975, 148.56420384461435],
    [10.025, 148.87564514595107],
    [10.075, 149.08090027427141],
    [10.125, 149.16605809565675],
    [10.175, 149.13172034478836],
    [2.975, 128.51973609471997],
    [3.025, 128.57901110719828],
    [4.975, 135.48737928498582],
    [5.025, 135.33936658259603],
    [6.975, 140.5347118167292],
    [7.025, 140.76438343956409],
  ];
  const table = {
    row_count: rows.length,
    columns: [
      strings('rating', [...Array(32).fill('A'), ...Array(32).fill('BBB'), ...Array(6).fill('BB')]),
      floats(
        'x',
        rows.map(([x]) => x)
      ),
      floats(
        'y',
        rows.map(([, y]) => y)
      ),
      floats('w', Array(70).fill(1)),
      strings('level', Array(35).fill(['USD', 'EUR']).flat()),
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
    withinRelative(model.predict(table(inputs.y)), expected.fitted, relative, 'joint predictions');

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

test('value equals predict past the range on both sides, for an object and for text', () => {
  const model = curve_fit.fit(referenceSpec(), referenceTable());
  const curve = model.publish(AS_OF);
  try {
    assert.ok(curve instanceof curve_fit.PublishedCurve);
    // SciPy CubicSpline with natural boundaries on the independently fitted
    // R nodes from serving_curve.json. Hold the end nodes flat beyond support.
    // Columns are x, EUR, GBP, USD and the base curve for unobserved JPY.
    const reference = [
      [-1.07239051025, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.903721466395, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.735052422541, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.566383378686, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.397714334831, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.229045290977, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [-0.060376247122, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.108292796733, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.276961840588, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.445630884442, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.614299928297, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.782968972152, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [0.951638016006, 64.32973536699, 77.069764472307, 69.206012208982, 68.936183434602],
      [1.120307059861, 64.909535824934, 77.649564930252, 69.785812666926, 69.515983892546],
      [1.288976103716, 65.487542284318, 78.227571389636, 70.36381912631, 70.09399035193],
      [1.45764514757, 66.061263185981, 78.801292291299, 70.937540027974, 70.667711253594],
      [1.626314191425, 66.628197143429, 79.368226248747, 71.504473985422, 71.234645211042],
      [1.79498323528, 67.185842770167, 79.925871875485, 72.06211961216, 71.79229083778],
      [1.963652279134, 67.731698679701, 80.471727785018, 72.607975521693, 72.338146747313],
      [2.132321322989, 68.263263485534, 81.003292590852, 73.139540327527, 72.869711553147],
      [2.300990366844, 68.778035801174, 81.518064906492, 73.654312643166, 73.384483868786],
      [2.469659410698, 69.273514240125, 82.013543345442, 74.149791082117, 73.879962307737],
      [2.638328454553, 69.747197415892, 82.48722652121, 74.623474257884, 74.353645483504],
      [2.806997498408, 70.196583941981, 82.936613047298, 75.072860783973, 74.803032009593],
      [2.975666542263, 70.619172431897, 83.359201537214, 75.495449273889, 75.225620499509],
      [3.144335586117, 71.012986563622, 83.75301566894, 75.889263405615, 75.619434631235],
      [3.313004629972, 71.379304574585, 84.119333679903, 76.255581416578, 75.985752642198],
      [3.481673673827, 71.720650035674, 84.460679140991, 76.596926877666, 76.327098103286],
      [3.650342717681, 72.039549033737, 84.779578139055, 76.915825875729, 76.645997101349],
      [3.819011761536, 72.338527655624, 85.078556760942, 77.214804497617, 76.944975723237],
      [3.987680805391, 72.620111988185, 85.360141093502, 77.496388830177, 77.226560055797],
      [4.156349849245, 72.886828118267, 85.626857223585, 77.76310496026, 77.49327618588],
      [4.3250188931, 73.141202132721, 85.881231238039, 78.017478974713, 77.747650200333],
      [4.493687936955, 73.385760118395, 86.125789223713, 78.262036960388, 77.992208186008],
      [4.662356980809, 73.623028162139, 86.363057267457, 78.499305004132, 78.229476229752],
      [4.831026024664, 73.855532350802, 86.59556145612, 78.731809192794, 78.461980418414],
      [4.999695068519, 74.085798771232, 86.82582787655, 78.962075613225, 78.692246838845],
      [5.168364112373, 74.315933137321, 87.055962242638, 79.192209979313, 78.922381204933],
      [5.337033156228, 74.546350526577, 87.286379631894, 79.422627368569, 79.152798594189],
      [5.505702200083, 74.777041058862, 87.517070164179, 79.653317900854, 79.383489126474],
      [5.674371243938, 75.007994854034, 87.748023959351, 79.884271696026, 79.614442921646],
      [5.843040287792, 75.239202031951, 87.979231137268, 80.115478873943, 79.845650099563],
      [6.011709331647, 75.470652712471, 88.210681817789, 80.346929554464, 80.077100780084],
      [6.180378375502, 75.702337015453, 88.442366120771, 80.578613857446, 80.308785083066],
      [6.349047419356, 75.934245060755, 88.674274166073, 80.810521902748, 80.540693128368],
      [6.517716463211, 76.166366968235, 88.906396073553, 81.042643810228, 80.772815035848],
      [6.686385507066, 76.398692857752, 89.13872196307, 81.274969699744, 81.005140925364],
      [6.85505455092, 76.631212849163, 89.371241954481, 81.507489691155, 81.237660916775],
      [7.023723594775, 76.863917062327, 89.603946167644, 81.740193904319, 81.470365129939],
      [7.19239263863, 77.096795617102, 89.836824722419, 81.973072459094, 81.703243684714],
      [7.361061682484, 77.329838633346, 90.069867738663, 82.206115475338, 81.936286700958],
      [7.529730726339, 77.563036230917, 90.303065336235, 82.439313072909, 82.16948429853],
      [7.698399770194, 77.796378529674, 90.536407634992, 82.672655371667, 82.402826597287],
      [7.867068814048, 78.029855649475, 90.769884754793, 82.906132491468, 82.636303717088],
      [8.035737857903, 78.263457710179, 91.003486815496, 83.139734552171, 82.869905777791],
      [8.204406901758, 78.497174831642, 91.23720393696, 83.373451673635, 83.103622899255],
      [8.373075945613, 78.730997133725, 91.471026239042, 83.607273975717, 83.337445201337],
      [8.541744989467, 78.964914736284, 91.704943841602, 83.841191578276, 83.571362803896],
      [8.710414033322, 79.198917759178, 91.938946864496, 84.075194601171, 83.805365826791],
      [8.879083077177, 79.432996322266, 92.173025427583, 84.309273164258, 84.039444389878],
      [9.047752121031, 79.667140545405, 92.407169650722, 84.543417387397, 84.273588613017],
      [9.216421164886, 79.901340548454, 92.641369653771, 84.777617390446, 84.507788616066],
      [9.385090208741, 80.13558645127, 92.875615556588, 85.011863293263, 84.742034518883],
      [9.553759252595, 80.369868373714, 93.109897479031, 85.246145215706, 84.976316441326],
      [9.72242829645, 80.604176435641, 93.344205540959, 85.480453277633, 85.210624503253],
      [9.891097340305, 80.838500756911, 93.578529862229, 85.714777598904, 85.444948824524],
      [10.059766384159, 81.072831530644, 93.812860635962, 85.949108372636, 85.679279598256],
      [10.228435428014, 81.307162747599, 94.047191852916, 86.183439589591, 85.913610815211],
      [10.397104471869, 81.541493964553, 94.281523069871, 86.417770806546, 86.147942032166],
      [10.565773515723, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [10.734442559578, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [10.903111603433, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.071780647288, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.240449691142, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.409118734997, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.577787778852, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.746456822706, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [11.915125866561, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.083794910416, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.25246395427, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [12.421132998125, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
      [0.927609489750007, 64.247115667657, 76.987144772975, 69.123392509649, 68.85356373527],
      [10.421132998125051, 81.5748766984, 94.314905803718, 86.451153540393, 86.181324766013],
    ];
    const grid = reference.map(([x]) => x);
    const tolerance = SERVING.tolerance.fit_relative;
    for (const [level, column] of [
      ['EUR', 1],
      ['GBP', 2],
      ['USD', 3],
      ['JPY', 4],
    ]) {
      const expected = reference.map((row) => row[column]);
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
      withinRelative(predicted, expected, tolerance, level);
      withinRelative(served, expected, tolerance, level);
      // Published interpolation and the evaluator must also agree more
      // tightly than the external fit tolerance permits.
      withinRelative(served, Array.from(predicted), 1e-13, level);
      assert.deepEqual(
        grid.map((x) => curve.value(JSON.stringify(query('ALL', x, level)))),
        served
      );
    }
    // The first and last R nodes anchor the tails even far beyond support.
    withinRelative(
      [curve.value(query('ALL', -49.07239051024999)), curve.value(query('ALL', 60.42113299812505))],
      [68.8535637352695, 86.18132476601281],
      tolerance,
      'flat tails'
    );
    // Flat extrapolation holds the endpoint exactly.
    assert.equal(
      curve.value(query('ALL', -49.07239051024999)),
      curve.value(query('ALL', SERVING.expected.x_min))
    );
    assert.equal(
      curve.value(query('ALL', 60.42113299812505)),
      curve.value(query('ALL', SERVING.expected.x_max))
    );
  } finally {
    curve.free();
    model.free();
  }
});

test('value equals an independent interpolation of the reference fit', () => {
  for (const key of ['x', 'y', 'weight', 'level', 'knots', 'lambda_spline', 'lambda_ridge']) {
    assert.deepEqual(SERVING.inputs[key], REFERENCE.inputs[key], key);
  }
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
        // The five-year R node with the EUR effect, in basis points.
        withinRelative(
          [loaded.value(query('A', 5, 'EUR'))],
          [74.08621456263722],
          SERVING.tolerance.fit_relative,
          'reloaded EUR'
        );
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
    withinRelative(
      [curve.value(query('A', 5, 'JPY')), curve.value(query('A', 5))],
      [78.69266263024969, 78.69266263024969],
      SERVING.tolerance.fit_relative,
      'unseen JPY'
    );
    assert.equal(curve.value(query('A', 5, 'JPY')), curve.value(query('A', 5)));
    assert.throws(
      () => strict.value(query('A', 5, 'JPY')),
      notFound(/level 'JPY' of term 'ccy' in cohort 'A'/)
    );
    withinRelative(
      [strict.value(query('A', 5, 'EUR')), curve.value(query('A', 5, 'EUR'))],
      [74.08621456263722, 74.08621456263722],
      SERVING.tolerance.fit_relative,
      'EUR'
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

test('the table views match the independent nodes and currency effects', () => {
  const curve = publishByRating();
  try {
    const { expected, tolerance } = SERVING;
    const rows = curve.getCurveRows();
    assert.equal(rows.row_count, expected.node_x.length);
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
      expected.node_x.map(() => 'A')
    );
    assert.deepEqual(rows.columns[1].data.values, expected.node_x);
    withinRelative(
      rows.columns[2].data.values,
      expected.node_values,
      tolerance.fit_relative,
      'nodes'
    );

    const effects = curve.getEffectRows();
    assert.equal(effects.row_count, expected.levels.length);
    assert.deepEqual(
      effects.columns.map((column) => column.name),
      ['cohort', 'term', 'level', 'value', 'unit']
    );
    assert.deepEqual(effects.columns[0].data.values, ['A', 'A', 'A']);
    assert.deepEqual(effects.columns[1].data.values, ['ccy', 'ccy', 'ccy']);
    assert.deepEqual(effects.columns[2].data.values, expected.levels);
    withinRelative(
      effects.columns[3].data.values,
      expected.effects,
      tolerance.fit_relative,
      'effects'
    );
    assert.deepEqual(effects.columns[4].data.values, ['bp', 'bp', 'bp']);

    // Export preserves each fitted value exactly across the two views.
    const [{ curve: stored }] = curve.cohorts;
    assert.deepEqual(
      rows.columns[2].data.values,
      stored.nodes.map((node) => node.value)
    );
    assert.deepEqual(
      effects.columns[3].data.values,
      stored.effects.map((effect) => effect.value)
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
