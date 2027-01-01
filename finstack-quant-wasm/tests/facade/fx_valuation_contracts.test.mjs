/** Typed FX result serialization and financial-unit contracts. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

function instrument(kind) {
  return JSON.parse(
    readFileSync(
      new URL(
        `../../../finstack-quant/valuations/tests/instruments/json_examples/${kind}.json`,
        import.meta.url
      )
    )
  );
}

function market() {
  const state = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  ).market;
  state.curves = [
    ['USD-OIS', 0.6703200460356393], // 4% flat continuous
    ['EUR-OIS', 0.8187307530779818], // 2% flat continuous
  ].map(([id, discount]) => ({
    ...state.curves[0],
    id,
    base: '2024-01-01',
    knot_points: [
      [0, 1],
      [10, discount],
    ],
  }));
  state.prices = { 'EURUSD-SPOT': { unitless: 1.1 } };
  state.fx = {
    config: { pivot_currency: null },
    quotes: [['EUR', 'USD', 1.1]],
    provider_quotes: [],
    provider_pinned_quotes: [],
    pinned_quotes: [],
  };
  return state;
}

test('typed FX Monte Carlo pricing preserves full-width seeds like generic pricing', () => {
  const envelope = instrument('fx_barrier_option');
  envelope.instrument.spec.position = 'long';
  envelope.instrument.spec.spot_basis = { type: 'cash' };
  envelope.instrument.spec.payment_date = envelope.instrument.spec.expiry;
  envelope.instrument.spec.instrument_pricing_overrides = {
    model_config: { mc_paths: 32 },
    market_quotes: { implied_volatility: 0.2 },
  };
  const instrumentJson = JSON.stringify(envelope);
  const marketJson = JSON.stringify(market());
  const asOf = '2024-01-01';
  const model = 'monte_carlo_gbm';
  const generic = valuations.instruments.priceInstrument(instrumentJson, marketJson, asOf, model);
  assert.equal(generic.details.type, 'monte_carlo');
  assert.equal(typeof generic.details.data.seed, 'string');
  assert.ok(BigInt(generic.details.data.seed) > BigInt(Number.MAX_SAFE_INTEGER));

  const typed = valuations.instruments.FxBarrierOption.fromJson(instrumentJson);
  try {
    const result = typed.price(marketJson, asOf, model);
    assert.deepEqual(result.value, generic.value);
    assert.deepEqual(result.measures, generic.measures);
    assert.deepEqual(result.details, generic.details);
    assert.deepEqual(typed.price(marketJson, asOf, model).details, result.details);
  } finally {
    typed.free();
  }
});

test('typed FX Greeks use volatility points, basis points, and daily theta', () => {
  const envelope = instrument('fx_option');
  envelope.instrument.spec.expiry = '2025-01-01';
  envelope.instrument.spec.instrument_pricing_overrides = {
    market_quotes: { implied_volatility: 0.2 },
  };
  const asOf = '2024-01-02';
  const model = 'default';
  // Offline Garman-Kohlhagen derivatives, EUR 1m call at 1.12, spot 1.10,
  // 365 ACT/365F days at 20% vol. USD per vol point, bp and calendar day.
  // Relative error covers the engine's discrete bumps versus analytic slopes.
  const expected = {
    vega: 4275.567804519067,
    rho: 49.9418028474173,
    foreign_rho: -58.62906277303352,
    theta: -139.7440729576737,
  };
  const typed = valuations.instruments.FxOption.fromJson(JSON.stringify(envelope));
  try {
    const marketJson = JSON.stringify(market());
    for (const [metric, expectedValue] of Object.entries(expected)) {
      const actual = typed.price(marketJson, asOf, model, [metric]).measures[metric];
      assert.ok(Math.abs(actual) > 1, `${metric} probe must have material exposure`);
      assert.ok(
        Math.abs(actual - expectedValue) < Math.abs(expectedValue) * 1e-5,
        `${metric}: ${actual} versus analytical ${expectedValue}`
      );
    }
  } finally {
    typed.free();
  }
});

test('typed quanto theta preserves configured period P&L and the capped horizon', () => {
  const envelope = instrument('quanto_option');
  envelope.instrument.spec.position = 'long';
  envelope.instrument.spec.spot_basis = { type: 'cash' };
  envelope.instrument.spec.expiry = '2025-01-01';
  envelope.instrument.spec.payment_date = '2025-01-01';
  const quantoMarket = (base, clock) => {
    const state = market();
    state.curves[1].id = 'JPY-OIS';
    for (const curve of state.curves) curve.base = base;
    state.prices = {
      'NKY-SPOT': { price: { amount: '35000', currency: 'JPY' } },
      'NKY-DIV': { unitless: 0.01 },
      'JPYUSD-SPOT': { unitless: 0.007142857142857143 },
    };
    const grid = state.surfaces[0];
    const ncols = grid.secondary_values.length;
    const expiries = [0.001, ...grid.expiries];
    const surface = {
      ...grid,
      expiries,
      vols_row_major: [...grid.vols_row_major.slice(0, ncols), ...grid.vols_row_major],
      expiry_clock: clock,
    };
    state.surfaces = [
      { ...surface, id: 'NKY-VOL', secondary_values: [25000, 35000, 45000] },
      {
        ...surface,
        id: 'JPYUSD-VOL',
        secondary_values: [0.005, 0.007142857142857143, 0.01],
        vols_row_major: surface.vols_row_major.map(() => 0.1),
      },
    ];
    state.fx.quotes = [['JPY', 'USD', 0.007142857142857143]];
    return state;
  };
  const price = (instrument, date, state, metrics = []) =>
    valuations.instruments.priceInstrument(
      JSON.stringify(instrument),
      JSON.stringify(state),
      date,
      'default',
      metrics
    );
  // Offline Black quanto call values at 366, 365, 359, 2 and 0 ACT/365F days.
  // Fixed FX of 1/140, 4% domestic discounting and 1.4% adjusted asset carry.
  // The 1e-10 relative tolerance allows for cancellation in the daily USD P&L.
  // Across expiry/payment, dated theta rolls through the full 7-day horizon
  // with terminal settlement cashflow (0 intrinsic here) and discharged PV=0.
  for (const [period, asOf, expectedDays, expected, opening] of [
    [null, '2024-01-01', 1, -116.88247825362487, 84149.64928837802],
    [{ count: 1, unit: 'weeks' }, '2024-01-01', 7, -821.6927855179674, 84149.64928837802],
    [{ count: 1, unit: 'weeks' }, '2024-12-30', 7, -5943.513201146313, 5943.513201146303],
  ]) {
    const configured = structuredClone(envelope);
    configured.instrument.spec.metric_pricing_overrides = { theta_period: period };
    const typed = valuations.instruments.QuantoOption.fromJson(JSON.stringify(configured));
    try {
      // Both admitted input forms must price the entire roll. The dated
      // quotes are observed at the opening cut, including the FX forward.
      for (const clock of [{ reference_date: asOf, day_count: 'act_365f', context: {} }, null]) {
        const state = quantoMarket(asOf, clock);
        const generic = price(configured, asOf, state, ['theta', 'theta_period_days']);
        assert.ok(Math.abs(Number(generic.value.amount) - opening) < 1e-8);
        assert.equal(generic.measures.theta_period_days, expectedDays);
        for (const theta of [
          generic.measures.theta,
          typed.price(JSON.stringify(state), asOf, null, ['theta']).measures.theta,
          valuations.instruments.standardOptionGreeks(configured, state, asOf).theta,
        ]) {
          assert.ok(Math.abs(theta - expected) < Math.abs(expected) * 1e-10);
        }
      }
    } finally {
      typed.free();
    }
  }
});

test('FX authoring preserves observed lifecycle and exact contractual terms on copy', () => {
  const names = [
    'FxSwap',
    'Ndf',
    'QuantoOption',
    'FxDigitalOption',
    'FxTouchOption',
    'FxBarrierOption',
  ];
  for (const name of names) {
    const original = valuations.instruments[name].example();
    const before = original.toDict();
    const updated = original.toBuilder().id('EDITED-FX').build();
    try {
      assert.deepEqual(original.toDict(), before);
      assert.deepEqual(updated.toDict(), { ...before, id: 'EDITED-FX' });
    } finally {
      updated.free();
      original.free();
    }
  }
});

test('Repo authoring preserves the exact decimal annual rate on copy and wire', () => {
  const original = valuations.instruments.Repo.example();
  const rate = '0.052501234567890123';
  const updated = original.toBuilder().repoRate(rate).build();
  try {
    assert.equal(updated.repoRate, rate);
    assert.equal(updated.toDict().repo_rate, rate);
    assert.notEqual(original.repoRate, rate);
  } finally {
    updated.free();
    original.free();
  }
});
