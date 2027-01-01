/**
 * Cross-host fixture for the `curve_fit` namespace.
 *
 * Wire parity values come from
 * `finstack-quant-py/tests/data/curve_fit_wasm_parity.json`, which holds the
 * Python outputs of one synthetic fit, of the same rows fitted jointly with a
 * shared term, of that joint fit held to constraints, and of the first fit
 * with each cohort's knots chosen by support, and is asserted by
 * `finstack-quant-py/tests/test_curve_fit_wasm_parity.py`, so each case is a
 * cross-host fixture: both hosts call the same Rust entry point.
 *
 * Structure, order, strings and error kinds are compared exactly. Numbers
 * are compared at the tolerance the file states. Numerical controls below
 * come from separate spline and constrained optimization calculations.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { curve_fit } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const PARITY = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/data/curve_fit_wasm_parity.json', import.meta.url),
    'utf8'
  )
);
const EXPECTED = PARITY.expected;
const RELATIVE = PARITY.tolerance.relative;
// Independent SciPy natural cubic cardinal splines and exact two-point
// Gauss integration of squared curvature. Use Kish-normalized weights and
// sector contrasts orthogonal to weighted shares. Freeze weighted MAD after
// five Huber steps. Solve the constrained dual by nonnegative least squares.
// The support knots are [1,2,3,5,7,9,11] and [2,3,5,7] by midpoint counts.
// A 1e-5 bp absolute bound allows 1e-8 relative solver stopping error and
// propagation through extrapolation for spreads around 100 to 200 bp.
const controls = {
  independent: [
    93.02976142233256, 112.391985077737, 141.7971303305187, 171.0043346360221, 205.3549820110021,
    222.18579286850544,
  ],
  joint: [
    94.03211983883403, 111.48570311760142, 141.69606695815008, 170.5608787836322,
    205.90309794974996, 221.90690567819772,
  ],
  support: [
    92.84299743348342, 112.37741562082778, 141.78937099375787, 171.2260362369883,
    204.95680616592398, 222.8804086314721,
  ],
  constrained: [
    90.21006039589783, 109.37795522875732, 142.96541760325903, 178.48239489918632,
    205.77184222814097, 223.73411998877611,
  ],
};

function checkLevels(model, reference) {
  const values = model.predict(PARITY.probe);
  assert.equal(values.length, reference.length);
  values.forEach((value, i) => {
    assert.ok(
      Math.abs(value - reference[i]) <= 1e-5,
      `row ${i} expected ${reference[i]} received ${value}`
    );
  });
}

// Run before the first constrained solve because web-time caches the clock.
test('an absent performance clock only blocks the quadratic solver', () => {
  const clock = Object.getOwnPropertyDescriptor(globalThis, 'performance');
  try {
    Reflect.deleteProperty(globalThis, 'performance');
    assert.equal(globalThis.performance, undefined);
    // The unconstrained joint fit and a floor it already clears both
    // reach the SciPy reference without needing a quadratic solve.
    const loose = structuredClone(PARITY.joint_spec);
    loose.constraints.push({
      kind: 'compare',
      name: 'floor',
      high: { kind: 'row', cohort: 'A', effects: [{ kind: 'average', term: 'sector' }] },
      low: { kind: 'constant', value: 0 },
      grid: { column: 'duration', points: { kind: 'fixed', values: [5] }, pairing: 'same' },
      relation: 'ge',
      gap: 0,
    });
    for (const spec of [PARITY.joint_spec, loose]) {
      const joint = curve_fit.fit(spec, PARITY.data);
      try {
        checkLevels(joint, controls.joint);
      } finally {
        joint.free();
      }
    }
    assert.throws(() => curve_fit.fit(PARITY.constrained_spec, PARITY.data), {
      name: 'FinstackError',
      kind: 'computation',
      message: /performance\.now/,
    });
  } finally {
    if (clock) Object.defineProperty(globalThis, 'performance', clock);
  }

  const constrained = curve_fit.fit(PARITY.constrained_spec, PARITY.data);
  try {
    checkLevels(constrained, controls.constrained);
  } finally {
    constrained.free();
  }
});

// The error kind each Python exception type corresponds to.
const KINDS = { KeyError: 'not_found', ValueError: 'validation' };
// A message without the prefix that names its kind.
const core = (message) => message.replace(/^(Validation error|Requested item not found): /, '');

/** Equal structure, order, strings and flags; numbers within the fixture's tolerance. */
function assertMatches(actual, expected, path = '$') {
  if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual) || ArrayBuffer.isView(actual), path);
    assert.equal(actual.length, expected.length, path);
    expected.forEach((value, index) => assertMatches(actual[index], value, `${path}[${index}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.ok(actual !== null && typeof actual === 'object', path);
    assert.deepEqual(Object.keys(actual), Object.keys(expected), path);
    for (const [key, value] of Object.entries(expected)) {
      assertMatches(actual[key], value, `${path}.${key}`);
    }
  } else if (typeof expected === 'number') {
    assert.equal(typeof actual, 'number', path);
    const bound = RELATIVE * Math.max(1, Math.abs(actual), Math.abs(expected));
    assert.ok(Math.abs(actual - expected) <= bound, `${path}: ${actual} vs ${expected}`);
  } else {
    assert.equal(actual, expected, path);
  }
}

const publish = (spec) => {
  const model = curve_fit.fit(spec, PARITY.data);
  try {
    return model.publish(PARITY.as_of);
  } finally {
    model.free();
  }
};

test('getDiagnostics returns the Python diagnostics', () => {
  const model = curve_fit.fit(PARITY.spec, PARITY.data);
  try {
    assertMatches(model.getDiagnostics(), EXPECTED.diagnostics);
    assert.deepEqual(
      model.getDiagnostics().cohorts.map((cohort) => cohort.outcome),
      [
        { status: 'converged' },
        { status: 'converged' },
        { status: 'unidentified', check: 'distinct_x' },
        { status: 'no_data' },
      ]
    );
  } finally {
    model.free();
  }
});

test('publish returns the Python published curve', () => {
  const curve = publish(PARITY.spec);
  try {
    assertMatches(JSON.parse(curve.toJson()), EXPECTED.published);
    assertMatches(curve.cohorts, EXPECTED.published.cohorts);
    assert.equal(curve.asOf, PARITY.as_of);
    assert.deepEqual(curve.spec, PARITY.spec);
  } finally {
    curve.free();
  }
});

test('predict returns the Python predictions', () => {
  const model = curve_fit.fit(PARITY.spec, PARITY.data);
  try {
    assertMatches(model.predict(PARITY.probe), EXPECTED.predicted);
    checkLevels(model, controls.independent);
    assertMatches(model.predict(JSON.stringify(PARITY.probe)), EXPECTED.predicted);
  } finally {
    model.free();
  }
});

test('value returns the Python values for every query', () => {
  const curve = publish(PARITY.spec);
  try {
    assert.equal(EXPECTED.queries.length, 110);
    assert.ok(EXPECTED.queries.some(({ query }) => query.levels.sector === 'ENERGY'));
    for (const { query, value } of EXPECTED.queries) {
      assertMatches(curve.value(query), value, JSON.stringify(query));
      assert.equal(curve.value(JSON.stringify(query)), curve.value(query));
    }
  } finally {
    curve.free();
  }
});

test('the stored curve loads and serves its queries', () => {
  for (const input of [EXPECTED.published, JSON.stringify(EXPECTED.published)]) {
    const stored = curve_fit.PublishedCurve.fromJson(input);
    try {
      for (const { query, value } of EXPECTED.queries) {
        assertMatches(stored.value(query), value, JSON.stringify(query));
      }
    } finally {
      stored.free();
    }
  }
});

test('a joint fit with a shared term returns the Python results', () => {
  const model = curve_fit.fit(PARITY.joint_spec, PARITY.data);
  try {
    const diagnostics = model.getDiagnostics();
    assertMatches(diagnostics, EXPECTED.joint.diagnostics);
    assert.equal(typeof diagnostics.shared_degrees_of_freedom, 'number');
    assertMatches(model.predict(PARITY.probe), EXPECTED.joint.predicted);
    checkLevels(model, controls.joint);
    const curve = model.publish(PARITY.as_of);
    try {
      assertMatches(JSON.parse(curve.toJson()), EXPECTED.joint.published);
      // Both fitted cohorts carry the one set of shared effects.
      const [first, second] = curve.cohorts;
      assert.deepEqual(first.curve.effects, second.curve.effects);
      assert.deepEqual(curve.spec, PARITY.joint_spec);
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }
});

test('a fit on support knots returns the Python results', () => {
  const model = curve_fit.fit(PARITY.support_spec, PARITY.data);
  try {
    assertMatches(model.getDiagnostics(), EXPECTED.support.diagnostics);
    assertMatches(model.predict(PARITY.probe), EXPECTED.support.predicted);
    checkLevels(model, controls.support);
    const curve = model.publish(PARITY.as_of);
    try {
      assertMatches(JSON.parse(curve.toJson()), EXPECTED.support.published);
      assert.deepEqual(curve.spec, PARITY.support_spec);
      // The two fitted cohorts kept different candidates.
      const [first, second] = curve.cohorts.map((cohort) => cohort.curve?.nodes.length);
      assert.deepEqual([first, second], [9, 6]);
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }

  // At a stricter count neither cohort keeps three knots.
  const sparse = curve_fit.fit(PARITY.sparse_spec, PARITY.data);
  try {
    assertMatches(sparse.getDiagnostics(), EXPECTED.support.sparse_diagnostics);
    assert.deepEqual(
      sparse.getDiagnostics().cohorts.map((cohort) => cohort.outcome),
      [
        { status: 'unidentified', check: 'knots' },
        { status: 'unidentified', check: 'knots' },
        { status: 'unidentified', check: 'distinct_x' },
        { status: 'no_data' },
      ]
    );
  } finally {
    sparse.free();
  }
});

test('a constrained fit returns the Python results', () => {
  const model = curve_fit.fit(PARITY.constrained_spec, PARITY.data);
  try {
    const diagnostics = model.getDiagnostics();
    assertMatches(diagnostics, EXPECTED.constrained.diagnostics);
    assert.deepEqual(
      diagnostics.constraints.map((summary) => [summary.comparison.name, summary.outcome.status]),
      [
        ['rating_order', 'enforced'],
        ['rating_order', 'skipped'],
        ['a_rises', 'enforced'],
        ['utility_premium', 'enforced'],
      ]
    );
    // The optimal gap holds at the five early rating-grid points
    // and the sector premium binds. No monotonicity row binds.
    assert.deepEqual(
      diagnostics.constraints.map((summary) =>
        summary.rows.filter((row) => row.binding).map((row) => row.high_x)
      ),
      [[1.5, 1.6, 2.1, 2.6, 3], [], [], [4]]
    );
    assert.equal(diagnostics.cohorts[0].binding_rows, 6);
    assertMatches(model.predict(PARITY.probe), EXPECTED.constrained.predicted);
    checkLevels(model, controls.constrained);
    const curve = model.publish(PARITY.as_of);
    try {
      assertMatches(JSON.parse(curve.toJson()), EXPECTED.constrained.published);
      assert.deepEqual(curve.spec, PARITY.constrained_spec);
    } finally {
      curve.free();
    }
  } finally {
    model.free();
  }
});

test('constraints no fit satisfies are rejected as Python rejects them', () => {
  const { exception, message } = EXPECTED.constrained.infeasible;
  assert.throws(
    () => curve_fit.fit(PARITY.infeasible_spec, PARITY.data),
    (error) =>
      error instanceof Error &&
      error.name === 'FinstackError' &&
      error.kind === KINDS[exception] &&
      error.message.includes(core(message))
  );
});

test('value rejects what Python value rejects, with the matching kind', () => {
  for (const [which, spec] of [
    ['published', PARITY.spec],
    ['strict', PARITY.strict_spec],
  ]) {
    const curve = publish(spec);
    try {
      const cases = EXPECTED.errors[which];
      assert.ok(cases.length > 0);
      for (const { query, exception, message } of cases) {
        assert.throws(
          () => curve.value(query),
          (error) =>
            error instanceof Error &&
            error.name === 'FinstackError' &&
            error.kind === KINDS[exception] &&
            error.message.includes(core(message)),
          `${which}: ${JSON.stringify(query)}`
        );
      }
    } finally {
      curve.free();
    }
  }
});

for (const unseen of ['zero', 'error']) {
  test(`shared effects are served but constraints require local support (${unseen})`, () => {
    const { spec, data, probe } = JSON.parse(
      readFileSync(
        new URL(
          '../../../finstack-quant/curve_fit/tests/data/shared_support.json',
          import.meta.url
        ),
        'utf8'
      )
    );
    spec.terms[1].unseen = unseen;
    const model = curve_fit.fit(spec, data);
    try {
      // A has no EUR rows. Even a zero EUR share names the level.
      const expected = [
        { status: 'skipped', reason: 'unseen_level' },
        { status: 'skipped', reason: 'unseen_level' },
        { status: 'enforced' },
      ];
      const held = model.getDiagnostics().constraints;
      assert.deepEqual(
        held.map((summary) => summary.outcome),
        expected
      );
      assert.deepEqual(
        held.map((summary) => summary.rows.length),
        [0, 0, 1]
      );
      const curve = model.publish('2026-06-30');
      try {
        assert.deepEqual(
          curve.constraints.map((summary) => summary.outcome),
          expected
        );
        // Constant splines and BBB's shared 20 bp EUR premium achieve zero
        // loss and penalty. Allow 1e-10 bp for the solve and interpolation.
        const predictions = model.predict(probe);
        assert.equal(predictions.length, 1);
        assert.ok(Math.abs(predictions[0] - 100) <= 1e-10);
        const served = curve.value({ cohort: 'A', x: 4, levels: { ccy: 'EUR' } });
        assert.ok(Math.abs(served - 100) <= 1e-10);
      } finally {
        curve.free();
      }
    } finally {
      model.free();
    }
  });
}
