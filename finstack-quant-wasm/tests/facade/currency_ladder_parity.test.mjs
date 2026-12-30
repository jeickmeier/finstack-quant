/**
 * Cross-host fixture for `valuations.instruments.calendarYearLadderByCurrency`.
 *
 * The Python twin is `finstack-quant-py/tests/test_currency_ladder_parity.py`:
 * both hosts read the same pinned envelope and compare to the same ladders.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { facade, plain } from './statements_parity_support.mjs';

const PINNED = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/fixtures/currency_ladder.json', import.meta.url)
  )
);

test('calendarYearLadderByCurrency matches the ladders pinned for both hosts', () => {
  const actual = facade.valuations.instruments.calendarYearLadderByCurrency(PINNED.envelope);
  assert.deepEqual(plain(actual), PINNED.ladders);
});

test('nativePvByPeriod groups the admitted native currency values', () => {
  const amounts = facade.valuations.instruments.nativePvByPeriod(PINNED.envelope, [
    { id: '2026', start: '2026-01-01', end: '2027-01-01', is_actual: false },
  ]);
  assert.equal(Number(amounts['2026'].EUR.amount), 9);
  assert.equal(Number(amounts['2026'].USD.amount), 18);
});
