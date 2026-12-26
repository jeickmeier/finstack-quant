import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const requests = JSON.parse(
  readFileSync(new URL('./golden/sculpting_requests.json', import.meta.url), 'utf8')
);

const references = JSON.parse(
  readFileSync(new URL('./golden/sculpting_references.json', import.meta.url), 'utf8')
);

function assertPeriods(periods, expected, tolerance) {
  assert.equal(periods.length, expected.length);
  for (const [index, { end, ...amounts }] of expected.entries()) {
    const period = periods[index];
    assert.equal(period.accrual_end, end);
    for (const [field, usd] of Object.entries(amounts)) {
      assert.equal(period[field].currency, 'USD');
      assert.ok(Math.abs(Number(period[field].amount) - usd) < tolerance, `${end} ${field}`);
    }
  }
}

for (const name of ['lagged', 'tied']) {
  test(`sculptDebt assigns ${name} cashflows to their earning periods`, () => {
    const { periods, schedule } = cashflows.sculptDebt(requests[name]);
    assertPeriods(periods, references[name], 1e-9);
    if (name === 'lagged') {
      assert.equal(periods[0].payment_date, '2025-04-17');
      assert.equal(schedule.flows.find((row) => row.kind === 'fee').date, '2025-04-15');
    } else {
      assert.deepEqual(
        periods.map((p) => p.payment_date),
        ['2025-04-04', '2025-04-04']
      );
    }
    for (const p of periods) {
      const earned = schedule.flows.filter((row) => row.accrual?.end === p.accrual_end);
      assert.deepEqual(
        p.interest,
        earned.find((row) => ['fixed', 'stub'].includes(row.kind)).amount
      );
      assert.deepEqual(p.fees, earned.find((row) => row.kind === 'fee').amount);
      const principal = schedule.flows.find(
        (row) => row.kind === 'amortization' && row.principal_date === p.accrual_end
      );
      assert.deepEqual(p.scheduled_principal, principal.amount);
      assert.ok(Math.abs(p.actual_dscr - 1.25) < 1e-12);
    }
  });
}

test('sculptDebt preserves opt-in capitalization when replayed from signed terms', () => {
  const request = requests.capitalizing;
  const result = cashflows.sculptDebt(request);
  const first = result.periods[0];
  assertPeriods(result.periods, references.capitalizing, 1e-12);
  assert.ok(result.periods.every((p) => Math.abs(p.actual_dscr - 1.3) < 1e-12));
  const pik = result.schedule.flows.find((row) => row.kind === 'pik');
  assert.deepEqual(pik.principal_delta, first.capitalized_interest);
  assert.equal(Number(pik.amount.amount), 0);
  assert.deepEqual(result.amortization.sculpted.items[0], [
    // Binary64 sized principal 391.7061170979726, 7% annual coupon and decimal
    // service 15.384615384615383 leave 12.034812812242699, posted to 12 places.
    '2026-01-01',
    { amount: '-12.034812812243', currency: 'USD' },
  ]);
  const builder = cashflows.CashFlowSchedule.builder();
  const replay = builder
    .principal(result.sized_principal, request.issue_date, request.maturity)
    .amortization(result.amortization)
    .fixedCf({ ...request.schedule, rate: '0.07', coupon_type: 'cash' })
    .build();
  try {
    assert.deepEqual(replay.getFlows(), result.schedule.flows);
  } finally {
    replay.free();
    builder.free();
  }
  const ordinary = cashflows.sculptDebt({ ...request, constraints: {} });
  assert.ok(ordinary.amortization.custom_principal);
  assert.ok(ordinary.periods.every((p) => Number(p.capitalized_interest.amount) === 0));
});

test('sculptDebt defers the entire fractional coupon at balance precision', () => {
  const request = structuredClone(requests.lagged);
  request.periodic_fee_bp = '0';
  request.constraints = { non_negative_principal: false };
  request.cfads[1][1].amount = '0';
  const { periods, schedule } = cashflows.sculptDebt(request);
  assert.equal(Number(periods[1].total_debt_service.amount), 0);
  // Offline 6% ACT/360 backward discount of the two remaining USD 32k payments.
  assert.ok(Math.abs(Number(periods[1].capitalized_interest.amount) - 934.61419039686) < 1e-9);
  assert.deepEqual(periods[1].closing_balance, periods[2].opening_balance);
  const pik = schedule.flows.find((row) => row.kind === 'pik');
  assert.deepEqual(pik.principal_delta, periods[1].capitalized_interest);
});

// The first year's 20 / 1.3 of debt service pays a 10% fee on at most 153.846.
test('sculptDebt sizes to the cash fees when interest capitalization is allowed', () => {
  const result = cashflows.sculptDebt({ ...requests.capitalizing, periodic_fee_bp: '1000' });
  const near = (money, expected) =>
    assert.ok(Math.abs(Number(money.amount) - expected) < 1e-11, `${money.amount} vs ${expected}`);
  near(result.sized_principal, 153.84615384615384);
  near(result.periods[0].fees, 15.384615384615385);
  near(result.periods[0].interest, 0);
  near(result.periods[0].capitalized_interest, 10.76923076923077);
  near(result.periods[0].scheduled_principal, 0);
});
