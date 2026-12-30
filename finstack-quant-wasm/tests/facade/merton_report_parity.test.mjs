/**
 * Cross-host fixtures for `models.credit.mertonReport`.
 *
 * The Python twin is `finstack-quant-py/tests/test_merton_report_parity.py`:
 * both hosts read the same inputs and compare to the same pinned reports.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { assertMatches, facade, plain } from './statements_parity_support.mjs';

const { models } = facade;

const fixture = (name) =>
  JSON.parse(
    readFileSync(new URL(`../../../finstack-quant-py/tests/fixtures/${name}`, import.meta.url))
  );
const INPUTS = fixture('merton_report_parity_inputs.json');
const EXPECTED = fixture('merton_report_parity_expected.json');

test('mertonReport returns the reports pinned for both hosts', () => {
  for (const [name, source] of Object.entries(INPUTS.sources)) {
    const report = models.credit.mertonReport({ source, ...INPUTS.terms });
    assertMatches(plain(report), EXPECTED[name], name);
  }
});

test('equity source defaults to the KMV default point', () => {
  const source = INPUTS.sources.equity;
  const report = plain(models.credit.mertonReport({ source, ...INPUTS.terms }));
  const point = models.credit.MertonModel.kmvDefaultPoint(
    source.short_term_debt,
    source.long_term_debt
  );
  assert.equal(point, 50.0);
  assert.equal(report.default_point, 50.0);
  assert.equal(report.model.debt_barrier, 50.0);
});

test('grades come from the default master scale and match analytical lognormal PDs', () => {
  const report = plain(
    models.credit.mertonReport({ source: INPUTS.sources.model, ...INPUTS.terms })
  );
  // NormalDist terminal lognormal CDF at 0.5, 1, 2, and 5 years with 60% leverage.
  const probabilities = [
    0.0019500516121412296, 0.0207598452593136, 0.07525079984505774, 0.18336584395798725,
  ];
  assert.equal(report.default_probabilities.length, probabilities.length);
  for (let i = 0; i < probabilities.length; i += 1) {
    assert.ok(
      Math.abs(report.default_probabilities[i] - probabilities[i]) <= 1e-12,
      `PD[${i}] mismatch: ${report.default_probabilities[i]} vs ${probabilities[i]}`
    );
  }
  const scale = models.credit.pd.MasterScale.defaultCalibration();
  try {
    assert.deepEqual(
      report.grades.map((row) => row.grade),
      ['BBB', 'B', 'CCC', 'CCC']
    );
    assert.deepEqual(
      probabilities.map((pd) => scale.mapPd(pd).grade),
      ['BBB', 'B', 'CCC', 'CCC']
    );
  } finally {
    scale.free();
  }
});

test('rejected first-passage measures keep their messages beside supported metrics', () => {
  const report = plain(
    models.credit.mertonReport({ source: INPUTS.sources.first_passage, ...INPUTS.terms })
  );
  assert.equal(report.debt_spread, null);
  assert.equal(report.implied_equity, null);
  assert.ok(report.errors.implied_equity.includes('terminal default barrier'));
  assert.ok(report.errors.debt_spread.includes('Terminal only'));
  assert.ok(Array.isArray(report.implied_spread) && report.implied_spread.length === 4);
});

test('mertonReport rejects a non-positive horizon and an unknown field', () => {
  const request = { source: INPUTS.sources.model, ...INPUTS.terms };
  assert.throws(() => models.credit.mertonReport({ ...request, horizons: [0] }), {
    kind: 'validation',
  });
  assert.throws(() => models.credit.mertonReport({ ...request, extra: 1 }), {
    kind: 'validation',
  });
});
