import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { scenarios, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function fixture(name) {
  return JSON.parse(
    readFileSync(
      new URL(`../../../finstack-quant/valuations/tests/fixtures/${name}.json`, import.meta.url)
    )
  );
}

function emptyUsdFixings(index) {
  return {
    id: `FIXING:${index}`,
    currency: 'USD',
    interpolation: 'step',
    extrapolation: 'error',
    observations: [],
  };
}

test('time roll preserves the raw crossed fixing and supports repeated rolls', () => {
  const f = fixture('production_quanto_range');
  f.market.curves = f.market.curves.filter((curve) => curve.id === 'USD-OIS');
  f.market.curves[0].knot_points = [
    [0, 1],
    [1, 1],
    [10, 1],
  ];
  f.market.series.push(emptyUsdFixings('USD-SOFR-3M'));
  const bond = valuations.instruments.Bond.floatingWithConvention(
    {
      id: 'ROLL-FRN',
      notional: { amount: '1000000', currency: 'USD' },
      forward_curve_id: 'USD-SOFR-3M',
      spread_bp: '150',
      issue_date: '2025-01-03',
      maturity: '2026-01-03',
      frequency: { count: 3, unit: 'months' },
      day_count: 'act_360',
      quote_compounding: { periodic: 4 },
      discount_curve_id: 'USD-OIS',
    },
    'us_corporate'
  );
  const instrument = JSON.parse(bond.toJson());
  instrument.instrument.spec.cashflow_spec.floating.rate_spec.reset_lag_days = 0;
  f.market.curves.push({
    type: 'forward',
    id: 'USD-SOFR-3M',
    base: f.as_of,
    day_count: 'act_360',
    index_tenor: { count: 3, unit: 'months' },
    // ACT/360 projection factors for a flat 3% continuous forward.
    knot_points: [
      [0, 1],
      [1, 0.9704455335485082],
      [2, 0.9417645335842487],
    ],
    interp_style: 'log_linear',
    extrapolation: 'extend',
    rate_calibration: null,
    fx_policy: null,
  });
  const spec = {
    id: 'cross-reset',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '4D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: true, hazard_rolls: [] },
      },
    ],
  };
  const result = scenarios.applyScenario(
    JSON.stringify(spec),
    JSON.stringify(f.market),
    f.as_of,
    undefined,
    JSON.stringify([instrument])
  );
  assert.deepEqual(result.report.time_roll.failed_instruments, []);
  const observed = result.market.series.find((series) => series.id === 'FIXING:USD-SOFR-3M');
  assert.ok(observed, 'crossed reset must have a fixing series');
  assert.deepEqual(observed.observations, []);
  assert.equal(observed.model_fixings.length, 1);
  const [quote] = observed.model_fixings;
  assert.equal(quote.date, '2025-01-03');
  assert.equal(quote.as_of, f.as_of);
  assert.equal(quote.index_id, 'USD-SOFR-3M');
  assert.equal(quote.source, 'USD-SOFR-3M');
  const rate = quote.value;
  // Flat 3% continuous factor curve. The T+2 Jan 7 to Apr 7 deposit is 90/360.
  const expected = 0.030112781778135755;
  assert.ok(
    Math.abs(rate - expected) < 1e-12,
    `${rate} versus ${expected}: the 150bp spread must not enter the index fixing`
  );
  spec.operations[0].period = '1D';
  const next = scenarios.applyScenario(
    JSON.stringify(spec),
    JSON.stringify(result.market),
    result.report.time_roll.new_date,
    undefined,
    JSON.stringify(result.instruments)
  );
  assert.deepEqual(next.report.time_roll.failed_instruments, []);
  assert.deepEqual(
    next.market.series.find((series) => series.id === observed.id),
    observed
  );
});

test('overnight time roll records daily raw observations across a weekend', () => {
  const f = fixture('production_hw');
  const option = f.instrument.instrument.spec;
  const fixed = { ...option.underlying_fixed_leg, start: '2025-01-02', end: '2026-01-02' };
  const floating = { ...option.underlying_float_leg, start: fixed.start, end: fixed.end };
  f.market.curves[0].knot_points = [
    [0, 1],
    [1, 0.9607894391523232],
    [2, 0.9231163463866358],
  ];
  const instrument = {
    schema: 'finstack_quant.instrument/1',
    instrument: {
      type: 'interest_rate_swap',
      spec: {
        id: 'ROLL-OIS',
        notional: option.notional,
        side: 'pay',
        fixed_leg: fixed,
        float_leg: floating,
        attributes: {},
      },
    },
  };
  // The direct roll has inventory. The horizon API uses its held instrument
  // for fixing discovery and measures horizon cash independently of inventory carry.
  const scenario = (carry) => ({
    id: 'overnight-roll',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '5D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry, hazard_rolls: [] },
      },
    ],
  });
  f.market.series.push(emptyUsdFixings('USD-OIS'));
  for (const afterRelease of [false, true]) {
    const market = structuredClone(f.market);
    if (afterRelease) market.published_fixings = { 'USD-OIS': f.as_of };
    const result = scenarios.applyScenario(
      JSON.stringify(scenario(true)),
      JSON.stringify(market),
      f.as_of,
      undefined,
      JSON.stringify([instrument])
    );
    assert.deepEqual(result.report.time_roll.failed_instruments, []);
    assert.equal(result.report.time_roll.new_date, '2025-01-06');
    const series = result.market.series.find((row) => row.id === 'FIXING:USD-OIS');
    assert.deepEqual(series.observations, []);
    const observations = series.model_fixings;
    // One- and three-day ACT/365F resets at 4% continuous, excluding the
    // coupon spread. Monday's same-day release adds one further observation.
    const expected = [
      ['2025-01-02', 0.040002191860889165],
      ['2025-01-03', 0.040006576063110456],
    ];
    if (afterRelease) expected.push(['2025-01-06', 0.040002191860889165]);
    assert.equal(observations.length, expected.length);
    for (const [i, [date, rate]] of expected.entries()) {
      assert.equal(observations[i].date, date);
      assert.equal(observations[i].index_id, 'USD-OIS');
      assert.equal(observations[i].as_of, f.as_of);
      assert.ok(Math.abs(observations[i].value - rate) < 1e-11, date);
    }
    const horizon = scenarios.computeHorizonReturn(
      JSON.stringify(instrument),
      JSON.stringify(market),
      f.as_of,
      JSON.stringify(scenario(false)),
      {
        method: 'parallel',
        execution_policy: 'parallel',
        full_cross_attribution: false,
        residual_abs: 1,
        residual_fraction: 0.001,
      }
    );
    const closing = valuations.instruments.priceInstrument(
      JSON.stringify(instrument),
      JSON.stringify(result.market),
      result.report.time_roll.new_date
    ).value;
    assert.deepEqual(horizon.terminal_value, closing);
  }
});

function swapExample(name) {
  return JSON.parse(
    readFileSync(
      new URL(
        `../../../finstack-quant/valuations/tests/instruments/json_examples/${name}.json`,
        import.meta.url
      )
    )
  );
}

function flatRollMarket() {
  const f = fixture('production_quanto_range');
  f.market.curves = f.market.curves.filter((curve) => curve.id === 'USD-OIS');
  f.market.curves[0].knot_points = [
    [0, 1],
    [1, 1],
    [10, 1],
  ];
  return f;
}

function addForward(market, id, knots) {
  market.curves.push({
    type: 'forward',
    id,
    base: '2025-01-02',
    day_count: 'act_360',
    knot_points: knots,
    interp_style: 'log_linear',
    extrapolation: 'extend',
    rate_calibration: null,
    fx_policy: null,
  });
}

test('basis swap rolls both raw overnight indices without spread contamination', () => {
  const f = flatRollMarket();
  const instrument = swapExample('basis_swap');
  const spec = instrument.instrument.spec;
  // Independent ACT/360 factors and three-day Friday resets from 44-digit
  // decimal compounding, at 3% and 4% continuous rates respectively.
  const cases = [
    {
      leg: spec.primary_leg,
      knots: [
        [0, 1],
        [1, 0.9704455335485082],
        [10, 0.7408182206817179],
      ],
      friday: 0.030003750312519534,
    },
    {
      leg: spec.reference_leg,
      knots: [
        [0, 1],
        [1, 0.9607894391523232],
        [10, 0.6703200460356393],
      ],
      friday: 0.04000666740746914,
    },
  ];
  for (const { leg, knots } of cases) {
    leg.start = '2025-01-03';
    leg.end = '2026-01-03';
    leg.compounding = { compounded_in_arrears: { lookback_days: 0 } };
    addForward(f.market, leg.forward_curve_id, knots);
    f.market.series.push(emptyUsdFixings(leg.index_id));
  }
  const scenario = {
    id: 'basis-roll',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '4D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: true, hazard_rolls: [] },
      },
    ],
  };
  const result = scenarios.applyScenario(
    JSON.stringify(scenario),
    JSON.stringify(f.market),
    f.as_of,
    undefined,
    JSON.stringify([instrument])
  );
  assert.deepEqual(result.report.time_roll.failed_instruments, []);
  for (const { leg, friday } of cases) {
    const series = result.market.series.find((row) => row.id === `FIXING:${leg.index_id}`);
    assert.deepEqual(series.observations, []);
    assert.equal(series.model_fixings.length, 1);
    const [quote] = series.model_fixings;
    assert.equal(quote.date, '2025-01-03');
    assert.equal(quote.index_id, leg.index_id);
    assert.equal(quote.source, leg.forward_curve_id);
    assert.equal(quote.as_of, f.as_of);
    assert.ok(Math.abs(quote.value - friday) < 1e-10, leg.forward_curve_id);
  }
});

test('crossed fixing projection reports a missing dependency before rolling the market', () => {
  const f = flatRollMarket();
  const instrument = swapExample('basis_swap');
  for (const leg of [
    instrument.instrument.spec.primary_leg,
    instrument.instrument.spec.reference_leg,
  ]) {
    leg.start = '2025-01-03';
    leg.end = '2026-01-03';
  }
  const before = JSON.stringify(f.market);
  const scenario = {
    id: 'missing-projection',
    operations: [
      {
        kind: 'time_roll_forward',
        period: '4D',
        apply_shocks: false,
        roll_mode: 'calendar_days',
        policy: { fixings: 'project', volatility: 'preserve', carry: true, hazard_rolls: [] },
      },
    ],
  };
  assert.throws(
    () =>
      scenarios.applyScenario(
        JSON.stringify(scenario),
        before,
        f.as_of,
        undefined,
        JSON.stringify([instrument])
      ),
    (error) =>
      error?.kind === 'not_found' || /missing pre-roll projection/i.test(error?.message ?? '')
  );
  assert.equal(JSON.stringify(f.market), before);
});
