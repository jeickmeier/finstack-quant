import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { assertMatches, facade } from './statements_parity_support.mjs';

const { statements_analytics: sa } = facade;

function example(name) {
  const path = new URL(
    `../../../finstack-quant/statements-analytics/schemas/statements_analytics/1/${name}.schema.json`,
    import.meta.url
  );
  return JSON.parse(readFileSync(path, 'utf8')).examples[0];
}

test('financial review applies the disclosure date inclusively', () => {
  const spec = example('financial_review_spec');
  const original = sa.financialReview(spec);
  assertMatches(original, example('financial_review'), 'financialReview');
  const [quarter] = original.quarters;
  assert.equal(quarter.reported_ebitda, 200);
  assert.equal(quarter.ebitda_margin, 0.2);
  assert.equal(quarter.cash_conversion, 0.6);
  assert.equal(quarter.ttm, null);

  const revision = {
    ...spec.observations[0],
    source: 'restatement',
    revision: 1,
    available: '2025-06-01',
    ebitda: 150,
  };
  spec.observations.unshift(revision);
  assert.deepEqual(sa.financialReview(spec), original);
  spec.as_of = revision.available;
  const [updated] = sa.financialReview(spec).quarters;
  assert.equal(updated.observation.source, 'restatement');
  assert.equal(updated.reported_ebitda, 150);
  assert.equal(updated.cash_conversion, 0.8);
});

test('credit downside distinguishes equality, breaches and missing assumptions', () => {
  const spec = example('credit_downside_spec');
  const result = sa.creditDownside(spec);
  assertMatches(result, example('credit_downside'), 'creditDownside');
  assert.deepEqual([result.funded, result.committed, result.ead], [80, 100, 90]);
  assertMatches(result.base.expected_loss, 0.72, 'base.expected_loss');
  assert.equal(result.base.periods[0].ebitda_boundary, 80);
  assert.equal(result.downside.first_breach, null);
  const { severe } = result;
  assert.equal(severe.first_breach, '2026-03-31');
  assert.equal(severe.first_cash_shortfall, '2026-03-31');
  assert.equal(severe.first_maturity_gap, '2026-03-31');
  assert.deepEqual(result.base.first_constraint, { status: 'none' });
  assert.deepEqual(severe.first_constraint, {
    status: 'reached',
    date: '2026-03-31',
    constraints: ['covenant_breach', 'cash_shortfall', 'maturity_gap'],
  });
  assert.equal(severe.periods[0].cash_shortfall, 30);
  assert.equal(severe.periods[0].cash_headroom, -30);
  assert.equal(severe.recovery.allocations.length, 1);

  spec.severe.periods[0].ebitda = null;
  spec.severe.pd = null;
  spec.severe.estate = null;
  const missing = sa.creditDownside(spec).severe;
  assert.equal(missing.first_unavailable_leverage, '2026-03-31');
  assert.deepEqual(missing.first_constraint, {
    status: 'leverage_unavailable',
    date: '2026-03-31',
  });
  assert.equal(missing.periods[0].breach, null);
  assert.equal(missing.expected_loss, null);
  assert.equal(missing.recovery, null);
});

test('watchlist ranks borrowers and keeps missing tests unresolved', () => {
  const spec = example('credit_watchlist_spec');
  const [row] = sa.creditWatchlist(spec);
  assertMatches(row, example('watchlist_row'), 'creditWatchlist');
  assert.deepEqual([row.rank, row.status, row.headroom], [1, 'unresolved', null]);
  assert.equal(row.reasons[0].detail, 'covenant_tests');

  const [filed] = spec.borrowers;
  const other = { ...filed, review: { ...filed.review, issuer: 'Aardvark', quarters: [] } };
  const names = sa
    .creditWatchlist({ ...spec, borrowers: [filed, other] })
    .map((borrower) => borrower.issuer);
  assert.deepEqual(names, [...names].sort());
  assert.throws(() => sa.creditWatchlist({ ...spec, borrowers: [filed, filed] }), {
    kind: 'validation',
  });
  assert.throws(() => sa.creditWatchlist({ ...spec, as_of: '2030-01-01' }), {
    kind: 'validation',
  });
});

test('borrower review requires plain specs, known keys and aligned forecast dates', () => {
  for (const [run, name] of [
    [sa.financialReview, 'financial_review_spec'],
    [sa.creditDownside, 'credit_downside_spec'],
    [sa.creditWatchlist, 'credit_watchlist_spec'],
  ]) {
    const spec = example(name);
    assert.throws(() => run(JSON.stringify(spec)), { kind: 'invalid_type' });
    assert.throws(() => run({ ...spec, extra_key: 1 }), { kind: 'validation' });
  }
  const spec = example('credit_downside_spec');
  spec.severe.periods[0].date = '2026-04-01';
  assert.throws(() => sa.creditDownside(spec), { kind: 'validation' });
});
