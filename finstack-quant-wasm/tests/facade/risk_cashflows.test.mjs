/** Independent cash-flow references shared with Python test_risk_cashflows. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { cashflows, core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const base = '2025-01-06';
const quarter = {
  coupon_type: 'cash',
  schedule: {
    frequency: { count: 3, unit: 'months' },
    day_count: 'act_360',
    business_day_convention: 'unadjusted',
    calendar_id: 'weekends_only',
    stub: 'short_back',
    grid: 'natural',
    payment_lag_days: 0,
    adjust_accrual_dates: false,
  },
};
const initial = { amount: '1000000', currency: 'USD' };

function close(actual, target, tolerance) {
  assert.equal(typeof actual, 'number');
  assert.ok(Math.abs(actual - target) <= tolerance, `${actual} vs ${target}`);
}

function flows(spec, market = null, asOf = undefined) {
  const schedule = cashflows.buildCashflowSchedule(spec, market, asOf);
  try {
    return schedule.getFlows();
  } finally {
    schedule.free();
  }
}

function overnight(start, end, market) {
  const spec = {
    notional: { initial, amort: 'none', opening_date: start },
    principal_exchange: 'initial_and_final',
    issue_date: start,
    maturity: end,
    coupon_program: [
      {
        kind: 'floating',
        spec: {
          ...quarter,
          rate_spec: {
            index_id: 'TEST-ON',
            forward_curve_id: 'TEST-ON',
            spread_bp: '0',
            gearing: '1',
            gearing_includes_spread: true,
            overnight_index_constraints: 'daily',
            reset_lag_days: 0,
            compounding: 'simple_average',
            overnight_basis: 'act_360',
          },
        },
      },
    ],
  };
  const coupons = flows(spec, market, base).filter((flow) => flow.kind === 'floating');
  assert.equal(coupons.length, 1);
  assert.equal(coupons[0].date, end);
  return coupons[0].rate;
}

test('ACT/360 overnight fixings stay observed and only forward deposits convert from ACT/365F', () => {
  const market = new core.MarketContext();
  const curve = core.ForwardCurve.flat('TEST-ON', base, 0.04, 'act_365f');
  const series = new core.ScalarTimeSeries(
    'FIXING:TEST-ON',
    [
      ['2025-01-03', 0.041],
      [base, 0.042],
    ],
    'step',
    'error'
  );
  try {
    market.insert(curve);
    assert.throws(() => overnight('2025-01-03', '2025-01-04', market), /FIXING:TEST-ON/);
    market.insertSeries(series);
    const published = market.withPublishedFixings(base, ['TEST-ON']);
    try {
      // Rust overnight_projection_converts_curve_basis_but_preserves_observed_fixings.
      close(overnight('2025-01-03', '2025-01-04', published), 0.041, 1e-12);
      close(overnight(base, '2025-01-07', published), 0.042, 1e-12);
      close(overnight('2025-01-07', '2025-01-08', published), 0.03945421662991808, 1e-12);
    } finally {
      published.free();
    }
  } finally {
    series.free();
    curve.free();
    market.free();
  }
});

// 120-digit Decimal, exact binary64 projection factors on either side of par.
for (const [factor, rate] of [
  [0.9999999999999999, 3.996802888650564e-14],
  [1.0000000000000002, -7.993605777301126e-14],
]) {
  test(`overnight projection respects adjacent factor ${factor} and the curve range`, () => {
    const market = new core.MarketContext();
    const curve = new core.ForwardCurve({
      id: 'TEST-ON',
      baseDate: base,
      dayCount: 'act_365f',
      knots: [0, 1, 0.0027397260273972603, factor],
      interp: 'linear',
      extrapolation: 'error',
    });
    try {
      market.insert(curve);
      // One ACT/360 deposit still projects. Both shortest quotes need
      // 29 decimal places, outside CASHFLOWS-007 §8's admission domain.
      close(curve.rateBetweenDates(base, '2025-01-07', 0.002777777777777778), rate, 3e-28);
      assert.throws(
        () => overnight(base, '2025-01-07', market),
        /overnight input must be finite and representable as Decimal/
      );
      assert.throws(() => overnight('2025-01-07', '2025-01-08', market), /exceeds maximum knot/);
    } finally {
      curve.free();
      market.free();
    }
  });
}

// Decimal(120), exact binary64 factors and a one-day ACT/360 deposit.
// Four ulps cover division and annualization at this rate magnitude.
for (const [factor, rate] of [
  [0.999999999999, 3.5999203618111624e-10],
  [1.000000000001, -3.600320042092827e-10],
]) {
  test(`near-par overnight factor ${factor} reaches the coupon`, () => {
    const market = new core.MarketContext();
    const curve = new core.ForwardCurve({
      id: 'TEST-ON',
      baseDate: base,
      dayCount: 'act_365f',
      knots: [0, 1, 0.0027397260273972603, factor],
      interp: 'linear',
      extrapolation: 'error',
    });
    try {
      market.insert(curve);
      close(overnight(base, '2025-01-07', market), rate, 2.1e-25);
    } finally {
      curve.free();
      market.free();
    }
  });
}

function levelPayment(rate, periods) {
  return flows({
    notional: {
      initial,
      amort: { level_payment: { amortization_periods: periods } },
      opening_date: '2025-01-15',
    },
    principal_exchange: 'initial_and_final',
    issue_date: '2025-01-15',
    maturity: '2025-04-15',
    coupon_program: [{ kind: 'fixed', spec: { ...quarter, rate } }],
  });
}

// Independent 120-digit annuity over the 20 ACT/360 quarters from January 15, 2025.
for (const [rate, interest, principal, balloon] of [
  ['0', 0, 50000, 950000],
  ['0.000000000002', 0.0000005, 49999.99999976601, 950000.000000234],
  ['0.05', 12500, 44414.71783344695, 955585.2821665531],
]) {
  test(`level-payment synthetic tail at annual rate ${rate}`, () => {
    const rows = levelPayment(rate, 20);
    assert.equal(rows.length, 4);
    for (const [flow, kind, date, target] of [
      [rows[0], 'notional', '2025-01-15', -1000000],
      [rows[1], 'fixed', '2025-04-15', interest],
      [rows[2], 'amortization', '2025-04-15', principal],
      [rows[3], 'notional', '2025-04-15', balloon],
    ]) {
      assert.equal(flow.kind, kind);
      assert.equal(flow.date, date);
      close(Number(flow.amount.amount), target, 2e-15 * Math.abs(target));
    }
  });
}

test('level payments require a positive period count', () => {
  assert.throws(() => levelPayment('0.05', 0), /amortization_periods must be strictly positive/);
});

function example(name) {
  const url = new URL(
    `../../../finstack-quant/valuations/tests/instruments/json_examples/${name}.json`,
    import.meta.url
  );
  return JSON.parse(readFileSync(url, 'utf8'));
}

function marketJson() {
  const { market } = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant-py/tests/fixtures/term_loan_cross_host.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  return JSON.stringify(market);
}

function loanMeasures(face, coupon, fee) {
  const loan = example('term_loan');
  Object.assign(loan.instrument.spec, {
    issue_date: '2024-01-01',
    maturity: '2025-01-01',
    frequency: { count: 6, unit: 'months' },
    business_day_convention: 'unadjusted',
    yield_basis: 'act_365f',
    day_count: 'act_365f',
    amortization: 'none',
    notional_limit: { amount: face, currency: 'USD' },
    rate: { fixed: { rate: coupon } },
    upfront_fee: { amount: { amount: fee, currency: 'USD' } },
    oid_eir: { integral_fees: ['upfront_and_origination'] },
  });
  return valuations.instruments.priceInstrument(
    JSON.stringify(loan),
    marketJson(),
    '2024-01-01',
    'discounting',
    ['oid_eir_rate', 'effective_interest_adjustment']
  ).measures;
}

test('effective interest uses net funding and dated carrying amounts', () => {
  // Offline Decimal(120) bisection on USD 980k funded, coupons for 182 and
  // 184 ACT/365F days. USD tolerances propagate the 1e-12 log-root budget.
  const m = loanMeasures('1000000', '0.04', '20000');
  close(m.oid_eir_rate, 0.061786388820620215, 1e-12);
  close(m.effective_interest_adjustment, 20000, 1e-6);
  close(m['effective_interest_adjustment::2024-07-01'], 9793.456312223128, 1e-6);
  close(m['effective_interest_adjustment::2025-01-01'], 10206.543687776872, 1e-6);
  close(m['oid_eir_carrying_value::2024-07-01'], 989793.4563122231, 1e-6);
  close(m['oid_eir_carrying_value::2025-01-01'], 0, 1e-6);
});

test('tiny discount keeps both interest income rows', () => {
  // A zero coupon isolates interest income. Net funding is one binary64
  // step below USD 2^20. Decimal(120) powers use the 182/366 and 184/366 spans.
  const m = loanMeasures('1048576', '0', '0.00000000011641532182693481');
  close(m.oid_eir_rate, 1.1071896283830114e-16, 4e-31);
  close(m.effective_interest_adjustment, 1.1641532182693481e-10, 4e-25);
  close(m['effective_interest_adjustment::2024-07-01'], 5.788958626366704e-11, 2e-25);
  close(m['effective_interest_adjustment::2025-01-01'], 5.852573556326778e-11, 2e-25);
  assert.equal(m['oid_eir_carrying_value::2024-07-01'], 1048575.9999999999);
  assert.equal(m['oid_eir_carrying_value::2025-01-01'], 0);
});

// Rust monthly_principal_matches_independent_annuity_balances, 85-digit
// balances on USD 100m. Zero CPR isolates scheduled principal in the ledger.
for (const [wac, principal] of [
  [0.045, 131685.3098258807],
  [0, 277777.77777777775],
  [1.2e-14, 277777.7777777279],
]) {
  test(`mortgage first scheduled principal at WAC ${wac}`, () => {
    const pool = example('agency_mbs_passthrough');
    delete pool.instrument.spec.stated_delay_days;
    delete pool.instrument.spec.last_paid_accrual_end;
    delete pool.instrument.spec.factor_vintage;
    Object.assign(pool.instrument.spec, {
      original_face: { amount: '100000000', currency: 'USD' },
      current_face: { amount: '100000000', currency: 'USD' },
      issue_date: '2024-01-01',
      maturity: '2054-01-01',
      wam_months: 360,
      payment_rule: {
        month_offset: 1,
        payment_day: { exact_day: 25 },
        business_day_convention: 'following',
        calendar_id: 'usny',
      },
      prepayment_spec: { curve: 'constant', cpr: 0 },
      servicing_fee_bp: 0,
      guarantee_fee_bp: 0,
      coupon: wac,
      wac,
    });
    const schedule = valuations.instruments.instrumentCashflows(
      JSON.stringify(pool),
      marketJson(),
      '2024-01-01',
      'discounting'
    );
    const first = schedule.flows.find((row) => row.kind === 'amortization');
    assert.equal(first.date, '2024-02-26');
    assert.equal(first.prepayment_smm, 0);
    close(first.amount, principal, 1e-8);
  });
}

// Decimal(120) survival roots from exact binary64 probabilities, no round trips.
for (const [annual, monthly] of [
  [0.06, 0.005143012831822946],
  [1.2e-19, 1.0000000000000001e-20],
]) {
  test(`monthly default and prepayment probabilities at annual rate ${annual}`, () => {
    const defaults = cashflows.defaultModelSpecConstantCdr(annual);
    const prepayments = cashflows.prepaymentModelSpecConstantCpr(annual);
    close(cashflows.defaultModelSpecMdr(defaults, 1, null), monthly, 2e-15 * monthly);
    close(cashflows.prepaymentModelSpecSmm(prepayments, 1), monthly, 2e-15 * monthly);
  });
}

test('annual survival', () => {
  close(cashflows.monthlyToAnnual(0.005), 0.05837719308562418, 1e-16);
  close(cashflows.monthlyToAnnual(1e-20), 1.1999999999999999e-19, 2e-34);
});
