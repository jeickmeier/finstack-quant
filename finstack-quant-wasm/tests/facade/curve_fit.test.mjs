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

const INPUTS = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant/curve_fit/tests/data/pooled_rows.json', import.meta.url),
    'utf8'
  )
);
const pooledSpec = () => ({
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
      knots: { kind: 'fixed', values: INPUTS.knots },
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
      lambda: { scalar: INPUTS.lambda_spline },
      ridge: { scalar: INPUTS.lambda_ridge },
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
const pooledTable = () => ({
  row_count: INPUTS.x.length,
  columns: [
    floats('x', INPUTS.x),
    floats('y', INPUTS.y),
    floats('w', INPUTS.weight),
    strings('level', INPUTS.level),
  ],
});
const typeError = (pattern) => (error) =>
  error instanceof TypeError && error.kind === 'invalid_type' && pattern.test(error.message);

test('diagnostics report every declared cohort as a plain value', () => {
  const spec = pooledSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  const table = pooledTable();
  table.columns.push(
    strings(
      'rating',
      INPUTS.x.map(() => 'A')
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
    assert.equal(fitted.observations, INPUTS.x.length);
    assert.equal(fitted.iterations, 0);
    // Fixed knots are every cohort's knots; a cohort with no rows has none.
    assert.deepEqual(fitted.knots, INPUTS.knots);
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
    const unfitted = pooledTable();
    unfitted.columns.push(
      strings(
        'rating',
        INPUTS.x.map(() => 'BBB')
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
  const free = curve_fit.fit(pooledSpec(), pooledTable());
  const lowest = free.getDiagnostics().cohorts[0].min_curve_value;
  const unmoved = pooledSpec();
  unmoved.constraints = [floorAt('loose', lowest - 1)];
  const spec = pooledSpec();
  spec.constraints = [floorAt('loose', lowest - 1), floorAt('tight', lowest + 0.5)];
  const loose = curve_fit.fit(unmoved, pooledTable());
  const held = curve_fit.fit(spec, pooledTable());
  try {
    // A floor the free curve clears changes nothing, to the bit.
    assert.deepEqual(loose.predict(pooledTable()), free.predict(pooledTable()));
    assert.equal(loose.getDiagnostics().cohorts[0].binding_rows, 0);

    const diagnostics = held.getDiagnostics();
    assert.notDeepEqual(held.predict(pooledTable()), free.predict(pooledTable()));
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
  const spec = pooledSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [floorAt('a_floor', 0, 'A'), floorAt('bbb_floor', 0, 'BBB')];
  const table = pooledTable();
  table.columns.push(
    strings(
      'rating',
      INPUTS.x.map(() => 'A')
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
  const spec = pooledSpec();
  const cap = floorAt('cap', 0);
  [cap.high, cap.low] = [{ kind: 'constant', value: 0 }, cap.high];
  spec.constraints = [floorAt('floor', 1), cap];
  assert.throws(
    () => curve_fit.fit(spec, pooledTable()),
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
    () => curve_fit.fit(spec, pooledTable()),
    validation(/constraint 'other_pin' .* at x 5 is an equality that contradicts the other/)
  );
});

const pinAt = (name, at, value, cohort = 'ALL') => ({
  ...floorAt(name, value, cohort),
  relation: 'eq',
  grid: { column: 'x', points: { kind: 'fixed', values: [at] }, pairing: 'same' },
});

test('unresolved distinct pins fail the solve without rejecting the constraints', () => {
  const spec = pooledSpec();
  // A line satisfies both pins, but the solver cannot resolve their separation.
  spec.constraints = [pinAt('pin', 5, 10), pinAt('other_pin', 5.0000001, 11)];
  const unresolved = curve_fit.fit(spec, pooledTable());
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
  const model = curve_fit.fit(spec, pooledTable());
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
  const spec = pooledSpec();
  const held = floorAt('held', 10);
  held.relation = 'eq';
  held.grid.points.step = 0.05;
  spec.constraints = [held];
  const model = curve_fit.fit(spec, pooledTable());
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
  const pinned = curve_fit.fit(spec, pooledTable());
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
    const predicted = pinned.predict(pooledTable());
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
  const spec = pooledSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [pinAt('low_pin', 5, 0, 'A'), pinAt('high_pin', 5.001, 1e9, 'A')];
  const rows = INPUTS.x.length;
  const twice = (values) => [...values, ...values];
  const ratings = (rating) => INPUTS.x.map(() => rating);
  const columns = (rating) => [
    floats('x', INPUTS.x),
    floats('y', INPUTS.y),
    floats('w', INPUTS.weight),
    strings('level', INPUTS.level),
    strings('rating', ratings(rating)),
  ];
  const both = {
    row_count: 2 * rows,
    columns: [
      floats('x', twice(INPUTS.x)),
      floats('y', twice(INPUTS.y)),
      floats('w', twice(INPUTS.weight)),
      strings('level', twice(INPUTS.level)),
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
    const alone = curve_fit.fit(pooledSpec(), pooledTable());
    try {
      withinRelative(predicted, alone.predict(pooledTable()), 1e-12, 'the other cohort');
    } finally {
      alone.free();
    }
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
  const spec = pooledSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.constraints = [floorAt('a_floor', -1000, 'A'), floorAt('bbb_floor', -1000, 'BBB')];
  const table = pooledTable();
  table.columns.push(
    strings(
      'rating',
      INPUTS.x.map(() => 'A')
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
  const absent = pooledTable();
  absent.columns = absent.columns.filter((column) => column.name !== 'w');
  assert.throws(() => curve_fit.fit(pooledSpec(), absent), validation(/'w' is not in the table/));

  const nonFinite = pooledTable();
  nonFinite.columns[1].data.values[4] = Number.NaN;
  assert.throws(() => curve_fit.fit(pooledSpec(), nonFinite), validation(/'y'.*row 4/));

  const missing = pooledTable();
  missing.columns[3].data = { type: 'nullable_string', values: [...INPUTS.level] };
  missing.columns[3].data.values[5] = null;
  assert.throws(() => curve_fit.fit(pooledSpec(), missing), validation(/'level'.*row 5/));

  const wrongType = pooledTable();
  wrongType.columns[0] = strings('x', INPUTS.level);
  assert.throws(() => curve_fit.fit(pooledSpec(), wrongType), validation(/'x'/));

  const misshapen = pooledTable();
  misshapen.columns[0].data.type = 'float32';
  assert.throws(() => curve_fit.fit(pooledSpec(), misshapen), validation(/error: data: /));
  assert.throws(() => curve_fit.fit(pooledSpec(), '{'), validation(/error: data: /));
  assert.throws(() => curve_fit.fit(pooledSpec(), 42), typeError(/^data: /));

  const invalid = pooledSpec();
  invalid.terms[0].knots.values = [1, 1, 2];
  assert.throws(() => curve_fit.fit(invalid, pooledTable()), validation(/strictly increasing/));
});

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
/** A two-cohort fit of the pooled rows, all of them in cohort `A`. */
const byRating = (unseen = 'zero') => {
  const spec = pooledSpec();
  spec.cohort = { mode: 'independent', column: 'rating', levels: ['A', 'BBB'] };
  spec.terms[1].unseen = unseen;
  const table = pooledTable();
  table.columns.push(
    strings(
      'rating',
      INPUTS.x.map(() => 'A')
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
  const spec = pooledSpec();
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

test('the shared degrees of freedom belong to a joint fit that converged', () => {
  const spec = pooledSpec();
  spec.cohort = { mode: 'joint', column: 'rating', levels: ['A', 'BBB'] };
  Object.assign(spec.terms[1], { scope: 'shared', unseen: 'error' });
  const rows = INPUTS.x.length;
  const table = {
    row_count: 2 * rows,
    columns: pooledTable().columns.map(({ name, data }) => ({
      name,
      data: { type: data.type, values: [...data.values, ...data.values] },
    })),
  };
  table.columns.push(strings('rating', [...Array(rows).fill('A'), ...Array(rows).fill('BBB')]));
  const model = curve_fit.fit(spec, table);
  try {
    assert.equal(typeof model.getDiagnostics().shared_degrees_of_freedom, 'number');
  } finally {
    model.free();
  }

  // A joint fit that did not converge has no shared number, and a curve
  // that claims one for it does not load.
  spec.loss = { kind: 'huber', multiple: 1, floor: 0.01, burn_in: 1 };
  spec.control.max_iterations = 2;
  const stalled = curve_fit.fit(spec, table);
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
      ['EUR', 'GBP', 'USD'].map((level) => ['ccy', level])
    );
    assert.equal(cohorts[1].summary.min_curve_value, null);
    assert.ok(cohorts[0].summary.tabulation_error < 1e-9);
    const expectedSpec = pooledSpec();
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
          1e-8,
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
      1e-8,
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
      1e-8,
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

test('publish takes an ISO date and nothing else', () => {
  const model = curve_fit.fit(pooledSpec(), pooledTable());
  try {
    assert.throws(() => model.publish('12 December 2026'), validation(/12 December 2026/));
    assert.throws(() => model.publish('2026-13-01'), validation(/2026-13-01/));
    assert.throws(() => model.publish(20261212), typeError(/^asOf/));
    assert.throws(() => model.publish(), typeError(/^asOf/));
  } finally {
    model.free();
  }
});

test('Kish weights at floating-point limits', () => {
  const spec = pooledSpec();
  spec.weights.kind = 'effective_sample_size';
  spec.terms = spec.terms.slice(0, 1);
  spec.terms[0].knots.values = [0, 1, 2];
  spec.search.values = { lambda: { scalar: 0 } };
  const table = (weights) => ({
    row_count: 3,
    columns: [floats('x', [0, 1, 2]), floats('y', [1, 4, 3]), floats('w', weights)],
  });

  // Equal weights have Kish count three. One observation per knot and no
  // curvature penalty give the identity design. Allow 1e-13 bp for floating
  // point operations in the basis and the linear solve.
  const training = table([1e-310, 1e-310, 1e-310]);
  const model = curve_fit.fit(spec, training);
  try {
    assert.equal(model.getDiagnostics().cohorts[0].effective_sample_size, 3);
    const predictions = model.predict(training);
    assert.equal(predictions.length, 3);
    [1, 4, 3].forEach((level, i) => assert.ok(Math.abs(predictions[i] - level) <= 1e-13));
  } finally {
    model.free();
  }

  // CURVE-FIT-001 and 003 give W = diag(2/3, 4/3, 2/3) and
  // K = (3/2) d d' for d = (1, -2, 1). The exact solution of
  // (W + K) theta = W y is (1.9, 3.1, 3.9). Same rounding budget.
  const penalized = structuredClone(spec);
  penalized.search.values.lambda.scalar = 1;
  const unequal = table([1e-310, 2e-310, 1e-310]);
  const smoothed = curve_fit.fit(penalized, unequal);
  try {
    const kish = smoothed.getDiagnostics().cohorts[0].effective_sample_size;
    assert.ok(Math.abs(kish - 2.6666666666666665) <= 1e-13);
    const predictions = smoothed.predict(unequal);
    assert.equal(predictions.length, 3);
    [1.9, 3.1, 3.9].forEach((level, i) => assert.ok(Math.abs(predictions[i] - level) <= 1e-13));
  } finally {
    smoothed.free();
  }

  assert.throws(() => curve_fit.fit(spec, table([1e308, 1e308, 1e308])), {
    name: 'FinstackError',
    kind: 'computation',
    message: /weight sum/,
  });
  assert.throws(() => curve_fit.fit(spec, table([1e-310, 1e308, 1])), {
    name: 'FinstackError',
    kind: 'computation',
    message: /fitting weight/,
  });
});

test('the stepped grid limit counts points after merging', () => {
  // CURVE-FIT-009 §4 counts the endpoints and off-step knots.
  const spec = pooledSpec();
  const floor = floorAt('floor', 0);
  floor.grid.points.step = 1;
  spec.constraints = [floor];
  const table = {
    row_count: 3,
    columns: [
      floats('x', [0, 5000, 9999]),
      floats('y', [5, 5, 5]),
      floats('w', [1, 1, 1]),
      strings('level', ['USD', 'USD', 'USD']),
    ],
  };

  spec.terms[0].knots.values = [0, 5000.001, 9999];
  const model = curve_fit.fit(spec, table);
  try {
    const { rows } = model.getDiagnostics().constraints[0];
    assert.equal(rows.length, 10000);
    assert.equal(rows[5000].high_x, 5000.001);
  } finally {
    model.free();
  }

  spec.terms[0].knots.values = [0, 5000.5, 9999];
  assert.throws(
    () => curve_fit.fit(spec, table),
    validation(/constraint 'floor'.*more than 10000 points/)
  );
});
