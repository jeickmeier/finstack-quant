/**
 * Cross-host fixture for term-loan outputs bound through both hosts.
 *
 * The Python twin is `finstack-quant-py/tests/test_term_loan_cross_host.py`:
 * both hosts price the shared example term loan on the shared market and compare
 * to the same pinned values.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { facade } from './statements_parity_support.mjs';

const INSTRUMENT = readFileSync(
  new URL(
    '../../../finstack-quant/valuations/tests/instruments/json_examples/term_loan.json',
    import.meta.url
  ),
  'utf8'
);
const PINNED = JSON.parse(
  readFileSync(
    new URL('../../../finstack-quant-py/tests/fixtures/term_loan_cross_host.json', import.meta.url)
  )
);
const REL = 1e-12;

test('oid_eir_rate matches the value pinned for both hosts', () => {
  const result = facade.valuations.instruments.priceInstrument(
    INSTRUMENT,
    JSON.stringify(PINNED.market),
    PINNED.as_of,
    PINNED.model,
    ['oid_eir_rate']
  );
  const actual = result.measures.oid_eir_rate;
  assert.ok(
    Math.abs(actual - PINNED.oid_eir_rate) <= REL * Math.abs(PINNED.oid_eir_rate),
    `${actual}`
  );
});

test('cashflow balances match the values pinned for both hosts', () => {
  const envelope = facade.valuations.instruments.instrumentCashflows(
    INSTRUMENT,
    JSON.stringify(PINNED.market),
    PINNED.as_of,
    PINNED.model
  );
  // Quarterly repayments of 2.5% of remaining face, then final redemption.
  assert.deepEqual(envelope.opening, {
    opening_date: '2024-01-01',
    balance: { amount: '0', currency: 'USD' },
    through_date: '2029-01-01',
  });
  const rows = envelope.flows.filter((row) => Number(row.principal_delta?.amount) < 0);
  assert.equal(rows.length, PINNED.closing_principal.length);
  // The balance after the last installment is the redemption cash.
  // Both movements share the same economic close under CASHFLOWS-012.
  const [installment, redemption] = rows.slice(-2);
  assert.equal(installment.kind, 'amortization');
  assert.equal(redemption.kind, 'notional');
  assert.equal(installment.principal_date, '2029-01-01');
  assert.equal(redemption.principal_date, '2029-01-01');
  assert.ok(
    Math.abs(Number(redemption.native_amount.amount) - PINNED.terminal_redemption) <=
      Math.max(REL * Math.abs(PINNED.terminal_redemption), 1e-6)
  );
  rows.forEach((row, index) => {
    const closing = PINNED.closing_principal[index];
    assert.equal(row.closing_outstanding.currency, 'USD');
    assert.ok(
      Math.abs(Number(row.closing_outstanding.amount) - closing) <=
        Math.max(REL * Math.abs(closing), 1e-6)
    );
    assert.equal(row.beginning_balance, undefined);
    assert.equal(row.ending_balance, undefined);
  });
});
