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
  const plan = facade.core.buildPeriods('2026..2026');
  const amounts = facade.valuations.instruments.nativePvByPeriod(PINNED.envelope, plan);
  assert.deepEqual(amounts.plan, plan);
  assert.equal(
    Number(facade.cashflows.periodAggregationGetAmount(amounts, '2026', 'EUR').amount),
    9
  );
  assert.equal(
    Number(facade.cashflows.periodAggregationGetAmount(amounts, '2026', 'USD').amount),
    18
  );
});

test('native totals preserve an extra cent above binary64 precision', () => {
  // Opposite USD 2^53 payments plus a cent carried only by the exact receipt.
  const envelope = PINNED.cent_cancellation;
  const instruments = facade.valuations.instruments;
  const cash = instruments.cashAmount(envelope, ['fixed'], '2026-01-01', '2026-12-31');
  assert.equal(Number(cash.amount), 0.01);
  assert.equal(instruments.calendarYearLadderByCurrency(envelope)[0].rows[0].pv, 0.01);
  const amounts = instruments.nativePvByPeriod(envelope, facade.core.buildPeriods('2026..2026'));
  assert.equal(
    Number(facade.cashflows.periodAggregationGetAmount(amounts, '2026', 'USD').amount),
    0.01
  );
});
