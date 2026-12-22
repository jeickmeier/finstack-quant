/** Valuation audit contracts shared with Python and exercised through the facade. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const referenceValues = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/host_valuation_references.json',
      import.meta.url
    ),
    'utf8'
  )
);

test('clean price patches match typed, envelope, and prepared pricing', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_icma.json',
        import.meta.url
      )
    )
  );
  const bond = valuations.instruments.Bond.fromJson(fixture.instrument);
  const wire = bond.toJson();
  const market = JSON.stringify(fixture.market);
  const metrics = ['clean_price', 'ytm'];
  const extras = {
    instrument_pricing_overrides: { market_quotes: { quoted_clean_price_pct: 98.25 } },
  };
  const priced = bond.price(market, '2024-05-01', 'discounting', metrics, extras);
  const viaEnvelope = valuations.instruments.priceInstrument(
    wire,
    market,
    '2024-05-01',
    'discounting',
    metrics,
    JSON.stringify(extras)
  );
  assert.deepEqual(priced.measures, viaEnvelope.measures);
  const original = bond.price(market, '2024-05-01', 'discounting', metrics);
  assert.notEqual(priced.measures.clean_price, original.measures.clean_price);
  const context = core.MarketContext.fromJson(market);
  const quote = extras.instrument_pricing_overrides;
  const prepared = new valuations.instruments.ParsedInstrument(wire, null, JSON.stringify(quote));
  const cleared = new valuations.instruments.ParsedInstrument(wire, null, {
    market_quotes: { quoted_clean_price_pct: null },
  });
  const withoutQuote = JSON.parse(wire);
  delete withoutQuote.instrument.spec.instrument_pricing_overrides;
  const unquoted = valuations.instruments.priceInstrument(
    withoutQuote,
    market,
    '2024-05-01',
    'discounting',
    metrics
  );
  try {
    assert.deepEqual(
      prepared.price(context, '2024-05-01', 'discounting', metrics).measures,
      viaEnvelope.measures
    );
    assert.deepEqual(
      cleared.price(context, '2024-05-01', 'discounting', metrics).measures,
      unquoted.measures
    );
  } finally {
    cleared.free();
    prepared.free();
    context.free();
  }
  assert.equal(bond.toJson(), wire);
  bond.free();
});

test('metric override patches preserve omitted fields and explicitly clear nullable fields', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_icma.json',
        import.meta.url
      )
    )
  );
  fixture.instrument.instrument.spec.metric_pricing_overrides = {
    theta_period: { count: 1, unit: 'weeks' },
    bump_config: { rate_bump_bp: 2, vol_bump_decimal: 0.02, adaptive_bumps: true },
  };
  fixture.market.curves[0].knot_points = [
    [0, 1],
    [2, 0.9417645335842487],
  ];
  const instrumentJson = JSON.stringify(fixture.instrument);
  const marketJson = JSON.stringify(fixture.market);
  const price = (patch) =>
    valuations.instruments.priceInstrument(
      instrumentJson,
      marketJson,
      '2024-05-01',
      'discounting',
      ['theta', 'theta_period_days'],
      patch === undefined ? undefined : JSON.stringify({ metric_pricing_overrides: patch })
    );
  const weekly = price();
  // The fixture has a fixed clean quote of 100 and zero settlement lag.
  // Offline ACT/ACT ICMA accrual for the $2 coupon over the 184-day
  // 29 Feb to 31 Aug period, within binary64 subtraction roundoff.
  assert.equal(weekly.measures.theta_period_days, 7);
  assert.ok(Math.abs(weekly.measures.theta - 0.07608695652173914) < 1e-12);
  for (const patch of [{}, { bump_config: { rate_bump_bp: 3 } }]) {
    const result = price(patch);
    assert.equal(result.measures.theta_period_days, 7);
    assert.ok(Math.abs(result.measures.theta - 0.07608695652173914) < 1e-12);
  }
  for (const patch of ['{}', []]) {
    assert.throws(
      () => price(patch),
      (error) => error.kind === 'validation'
    );
  }

  const prepared = JSON.parse(
    valuations.instruments.validateInstrumentJson(instrumentJson, {
      bump_config: { rate_bump_bp: 3 },
    })
  ).instrument.spec.metric_pricing_overrides;
  assert.deepEqual(prepared.theta_period, { count: 1, unit: 'weeks' });
  assert.equal(prepared.bump_config.rate_bump_bp, 3);
  assert.equal(prepared.bump_config.vol_bump_decimal, 0.02);
  assert.equal(prepared.bump_config.adaptive_bumps, true);

  const daily = price({ theta_period: null });
  assert.equal(daily.measures.theta_period_days, 1);
  assert.ok(Math.abs(daily.measures.theta - 0.010869565217391304) < 1e-12);
  const withoutHorizon = structuredClone(fixture.instrument);
  delete withoutHorizon.instrument.spec.metric_pricing_overrides.theta_period;
  const defaultHorizon = valuations.instruments.priceInstrument(
    JSON.stringify(withoutHorizon),
    marketJson,
    '2024-05-01',
    'discounting',
    ['theta', 'theta_period_days']
  );
  assert.equal(defaultHorizon.measures.theta_period_days, 1);
  assert.ok(Math.abs(defaultHorizon.measures.theta - 0.010869565217391304) < 1e-12);
});

// schema-rejection-test: behavior_overrides
test('structured credit rejects the retired behavior_overrides channel', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  fixture.instrument.instrument.spec.behavior_overrides = { recovery_rate: 0.7 };
  assert.throws(
    () =>
      valuations.instruments.priceInstrument(
        JSON.stringify(fixture.instrument),
        JSON.stringify(fixture.market),
        fixture.as_of,
        'discounting',
        []
      ),
    /behavior_overrides/
  );
});

test('convertible clean exercise pays accrued interest exactly once', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_convertible.json',
        import.meta.url
      )
    )
  );
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'tree',
    []
  );
  assert.ok(Math.abs(result.value.amount - referenceValues.convertible.exercise_pv) < 1e-8);
});

test('convertible cross gamma follows scalar and override volatility', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_convertible.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  spec.call_put = null;
  spec.cashflow_spec.fixed.rate = '0';
  spec.conversion.ratio = 10;
  fixture.market.prices.AAPL.unitless = 90;
  const crossGamma = (vol) => {
    fixture.market.prices['AAPL-VOL'].unitless = vol;
    return valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'tree',
      ['cross_gamma_spot_vol']
    ).measures.cross_gamma_spot_vol;
  };
  const expected = referenceValues.convertible.cross_gamma_spot_vol;
  assert.ok(Math.abs(crossGamma(0.4) - expected) < 1e-8);
  spec.instrument_pricing_overrides = { market_quotes: { implied_volatility: 0.4 } };
  assert.ok(Math.abs(crossGamma(0.1) - expected) < 1e-8);
});

test('active volatility overrides separate scalar Greeks from source-node vega', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  spec.exercise_style = 'european';
  spec.strike = 120;
  const price = () =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'black76',
      ['vega', 'vanna', 'volga', 'bucketed_vega']
    );
  // Independent one-year Black-Scholes put with 5% rates and 2% dividend
  // yield. Vega per vol point, centered vanna and volga at 1% spot and 1 vol point.
  const expected = {
    vega: 0.31417630708745364,
    vanna: 0.013534006734281512,
    volga: 0.00896835377727001,
  };
  const reference = price();
  for (const [metric, value] of Object.entries(expected)) {
    assert.ok(Math.abs(reference.measures[metric] - value) < 1e-10, metric);
  }
  spec.instrument_pricing_overrides = { market_quotes: { implied_volatility: 0.2 } };
  for (const removeSurface of [false, true]) {
    if (removeSurface) fixture.market.surfaces = [];
    const result = price();
    for (const [metric, value] of Object.entries(expected)) {
      assert.ok(Math.abs(result.measures[metric] - value) < 1e-10, metric);
    }
    assert.equal(result.measures.bucketed_vega, 0);
    assert.ok(Math.abs(result.measures.bucketed_vega_residual - expected.vega) < 1e-10);
    assert.equal(result.measures.bucketed_vega_residual, result.measures.vega);
  }
});

test('Hull-White exercise retains partial coupons and floating spread', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_hw.json',
        import.meta.url
      )
    )
  );
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'hull_white_1f',
    []
  );
  assert.ok(Math.abs(Number(result.value.amount) - referenceValues.hull_white.pv) < 0.01);
});

test('FX pinned fixing precedes the global quote in both orientations and routes', () => {
  const fx = new core.FxMatrix('USD');
  fx.setQuotes([['USD', 'EUR', 0.8]]);
  fx.setQuoteOn('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate(), 1.3);
  assert.equal(
    fx.rate('EUR', 'USD', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    1.3
  );
  assert.equal(
    fx.rate('USD', 'EUR', '2025-01-02', core.FxConversionPolicy.cashflowDate()).rate,
    0.7692307692307692
  );
  fx.setQuotes([['USD', 'GBP', 0.8]]);
  const cross = fx.rate('EUR', 'GBP', '2025-01-02', core.FxConversionPolicy.cashflowDate());
  assert.ok(Math.abs(cross.rate - 1.04) < 1e-12);
  assert.equal(cross.triangulated, true);
});

test('zero-rate bond DV01 permits negative-rate stress', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_icma.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  spec.issue_date = '2025-01-02';
  spec.maturity = '2026-01-02';
  spec.cashflow_spec.fixed.rate = '0';
  spec.cashflow_spec.fixed.day_count = 'act_365f';
  spec.cashflow_spec.fixed.end_of_month = false;
  fixture.market.curves[0].base = spec.issue_date;
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    spec.issue_date,
    'discounting',
    ['dv01']
  );
  assert.ok(Math.abs(result.measures.dv01 - referenceValues.bond.dv01) < 1e-9);
});

test('ICMA mid-coupon duration and convexity retain reference periods', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_icma.json',
        import.meta.url
      )
    )
  );
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    '2024-05-31',
    'discounting',
    ['ytm', 'duration_mac', 'convexity', 'z_spread']
  );
  for (const [metric, tolerance] of [
    ['ytm', 1e-10],
    ['duration_mac', 1e-9],
    ['convexity', 1e-10],
  ]) {
    assert.ok(Math.abs(result.measures[metric] - referenceValues.bond[metric]) < tolerance, metric);
  }
  assert.ok(result.measures.z_spread > 0);
});
const fixtures = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/valuation_binding_regressions.json',
      import.meta.url
    )
  )
);
const price = (instrument, market, model, metrics = []) =>
  valuations.instruments.priceInstrument(
    JSON.stringify(instrument),
    JSON.stringify(market),
    '2025-01-02',
    model,
    metrics
  );

for (const model of ['black76', 'static_replication']) {
  for (const missing of ['curves', 'surfaces']) {
    test(`${model}: missing ${missing} preserves not_found`, () => {
      const market = structuredClone(fixtures.market);
      market[missing] = [];
      assert.throws(
        () => price(fixtures.cms, market, model),
        (error) => {
          assert.equal(error.kind, 'not_found');
          assert.match(error.message, /USD-/);
          return true;
        }
      );
    });
  }
  test(`${model}: invalid CMS contract preserves validation`, () => {
    const instrument = structuredClone(fixtures.cms);
    instrument.instrument.spec.accrual_fractions = [];
    assert.throws(
      () => price(instrument, fixtures.market, model),
      (error) => {
        assert.equal(error.kind, 'validation');
        return true;
      }
    );
  });
}

test('metric fixing requirement preserves validation', () => {
  const instrument = structuredClone(fixtures.cms);
  Object.assign(instrument.instrument.spec, {
    fixing_dates: ['2025-01-03'],
    payment_dates: ['2025-04-03'],
    metric_pricing_overrides: { theta_period: { count: 2, unit: 'days' } },
  });
  assert.throws(
    () => price(instrument, fixtures.market, 'static_replication', ['theta']),
    (error) => {
      assert.equal(error.kind, 'validation');
      assert.match(error.message, /fixing/i);
      return true;
    }
  );
});

test('commodity MC diagnostics survive serialization and position scaling', () => {
  const instrument = structuredClone(fixtures.commodity);
  const run = () => price(instrument, fixtures.market, 'monte_carlo_schwartz_smith');
  const base = run();
  const replay = run();
  assert.deepEqual(base.value, replay.value);
  assert.deepEqual(base.details, replay.details);
  assert.equal(base.details.type, 'monte_carlo');
  const details = base.details.data;
  assert.ok(details.standard_error > 0);
  assert.equal(Number(details.estimator_paths), 2000);
  assert.equal(Number(details.simulated_paths), 2000);
  assert.equal(details.seed, '42');
  assert.equal(details.time_grid.length, 253);
  assert.equal(details.time_grid[0], 0);
  assert.equal(details.sampling.type, 'independent');
  // Independent NumPy terminal log-price convolution using Random123
  // Philox4x32-10 path streams, Box-Muller and exact OU covariance.
  // Terminal log variance 0.04656111877908, DF 0.986402162279486.
  assert.ok(Math.abs(Number(base.value.amount) - 9106.132254747929) < 1e-8);
  assert.ok(Math.abs(details.standard_error - 285.85765772283474) < 1e-9);
  instrument.instrument.spec.quantity = 10_000;
  const scaled = run();
  assert.ok(Math.abs(Number(scaled.value.amount) - 91_061.3225474793) < 1e-7);
  assert.ok(Math.abs(scaled.details.data.standard_error - 2858.576577228348) < 1e-8);
});

test('metric missing volatility preserves not_found', () => {
  assert.throws(
    () => price(fixtures.commodity, fixtures.market, 'black76', ['vega']),
    (error) => {
      assert.equal(error.kind, 'not_found');
      assert.match(error.message, /WTI-VOL/);
      return true;
    }
  );
});

test('commodity MC rejects Black surface volatility risk', () => {
  assert.throws(
    () => price(fixtures.commodity, fixtures.market, 'monte_carlo_schwartz_smith', ['vega']),
    (error) => {
      assert.equal(error.kind, 'validation');
      assert.match(error.message, /Black surface vega, vanna and volga are not supported/);
      return true;
    }
  );
});

// Independent 48-digit Decimal CMS worksheet. QuantLib US Settlement dates,
// T+2 effective 2026-01-06, semiannual vs quarterly ACT/360 legs, T+2 payment.
// Log-linear projection and Hagan-West discount give par 0.030114772982579636
// and 0.9627518135916463 discount to the 2026-04-02 option payment.
for (const [strike, expected] of [
  ['0.00001', 72458.56196685834],
  ['0.02', 24345.040082615822],
  ['0.03', 276.24474282466645],
  ['0.04', 0],
]) {
  test(`CMS zero-vol replication matches discounted intrinsic at strike ${strike}`, () => {
    const instrument = structuredClone(fixtures.cms);
    instrument.instrument.spec.strike = strike;
    const market = structuredClone(fixtures.market);
    market.surfaces[0].vols_row_major.fill(0);
    const analytic = price(instrument, market, 'black76');
    const replicated = price(instrument, market, 'static_replication');
    assert.ok(Math.abs(Number(analytic.value.amount) - expected) < 1e-7);
    assert.ok(Math.abs(Number(replicated.value.amount) - expected) < 1e-7);
  });
}

test('equity LR prices and implied volatility match independent QuantLib cases', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  );
  const oracle = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/models/tests/fixtures/production_lr_quantlib.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  // Infer volatility from the independent QuantLib premium with an unrelated
  // starting surface. Each forward pricing call sees only the quoted volatility.
  fixture.market.surfaces[0].vols_row_major.fill(0.31);
  const market = JSON.stringify(fixture.market);
  for (const row of oracle.cases.filter((row) => row.style !== 'european')) {
    spec.option_type = row.side;
    spec.exercise_style = row.style;
    spec.exercise_dates = ['2025-04-02', '2025-07-02', '2025-10-01', '2026-01-01'];
    spec.instrument_pricing_overrides = {
      market_quotes: { implied_volatility: row.volatility },
      model_config: { tree_steps: row.steps },
    };
    const result = valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      market,
      fixture.as_of,
      'black76',
      []
    );
    assert.ok(
      Math.abs(Number(result.value.amount) - row.pv) < 1e-9,
      `${row.style}/${row.side}/${row.steps}`
    );
    spec.instrument_pricing_overrides.market_quotes = { quoted_premium: row.pv };
    const inversion = valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      market,
      fixture.as_of,
      'black76',
      ['implied_vol']
    );
    assert.ok(Math.abs(inversion.measures.implied_vol - row.volatility) < 1e-7);
  }
});

test('Bermudan exercise on the day after ex-dividend uses the ex-dividend spot', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  Object.assign(spec, {
    option_type: 'call',
    strike: 99,
    exercise_style: 'bermudan',
    exercise_dates: ['2025-07-02'],
    discrete_dividends: [['2025-07-01', 3]],
    instrument_pricing_overrides: { model_config: { tree_steps: 201 } },
  });
  fixture.market.curves[0].knot_points = [
    [0, 1],
    [1, 1],
  ];
  fixture.market.prices.DIV.unitless = 0;
  const price = () =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'black76',
      []
    );
  assert.ok(Math.abs(Number(price().value.amount) - 6.846724486800689) < 1e-9);
  spec.instrument_pricing_overrides.model_config.tree_node_budget = 67160;
  assert.throws(price, /distinct contractual dates collapse/);
  spec.instrument_pricing_overrides.model_config.tree_node_budget = 20502;
  assert.throws(price, /node evaluations/);
});

test('a one-day rough Heston premium must resolve the frequency tail', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_equity.json',
        import.meta.url
      )
    )
  );
  const spec = f.instrument.instrument.spec;
  Object.assign(spec, {
    exercise_style: 'european',
    option_type: 'call',
    expiry: '2025-01-02',
    instrument_pricing_overrides: {
      model_config: {
        rough_heston_fourier: {
          price_abs_tol: 1e-4,
          price_rel_tol: 1e-3,
        },
      },
    },
  });
  f.market.curves[0].knot_points = [
    [0, 1],
    [1, 1],
  ];
  f.market.prices.DIV.unitless = 0;
  for (const [key, unitless] of Object.entries({
    V0: 0.01,
    KAPPA: 2,
    THETA: 0.01,
    SIGMA_V: 1e-8,
    RHO: 0,
    HURST: 0.1,
  }))
    f.market.prices[`ROUGH_HESTON_${key}`] = { unitless };
  // Black-Scholes limit at 10% volatility with the configured absolute tail budget.
  const premium = Number(
    valuations.instruments.priceInstrument(
      JSON.stringify(f.instrument),
      JSON.stringify(f.market),
      f.as_of,
      'rough_heston_fourier',
      []
    ).value.amount
  );
  assert.ok(Math.abs(premium - 0.2088157) < 1e-4, `one-day ATM call ${premium}`);
});

test('zero normal volatility preserves price and rejects live cash Greeks', () => {
  const base = '../../../finstack-quant/valuations/tests/instruments/';
  const market = readFileSync(new URL(`${base}pricing-market.json`, import.meta.url), 'utf8');
  for (const [kind, model] of [
    ['swaption', 'normal'],
    ['cap_floor', 'black76'],
  ]) {
    const trade = JSON.parse(
      readFileSync(new URL(`${base}json_examples/${kind}.json`, import.meta.url))
    );
    const spec = trade.instrument.spec;
    spec[kind === 'swaption' ? 'vol_model' : 'vol_type'] = 'normal';
    spec.instrument_pricing_overrides = { market_quotes: { implied_volatility: 0 } };
    const price = (metrics) =>
      valuations.instruments.priceInstrument(
        JSON.stringify(trade),
        market,
        '2023-12-28',
        model,
        metrics
      );
    assert.ok(Number(price([]).value.amount) > 0);
    for (const metric of ['delta', 'gamma', 'vega']) {
      assert.throws(() => price([metric]), /quote Greeks are unavailable at zero volatility/);
    }
  }
});

test('callable Hull–White pricing requires independent policy training groups', () => {
  const base = '../../../finstack-quant/valuations/tests/instruments/';
  const trade = JSON.parse(
    readFileSync(new URL(`${base}json_examples/callable_range_accrual.json`, import.meta.url))
  );
  const market = readFileSync(new URL(`${base}pricing-market.json`, import.meta.url), 'utf8');
  const controls = {
    mc_paths: 32,
    mc_seed_scenario: 'registry-pr020',
    hw1f_mean_reversion: 0.03,
    hw1f_sigma: 0.01,
    hw1f_training_groups: 1,
  };
  trade.instrument.spec.instrument_pricing_overrides = { model_config: controls };
  const price = () =>
    valuations.instruments.priceInstrument(
      JSON.stringify(trade),
      market,
      '2023-12-28',
      'monte_carlo_hull_white_1f',
      []
    );
  assert.throws(price, /training.*(two|2)/i);
  controls.hw1f_training_groups = 2;
  assert.throws(price, /training groups|decision basis/i);
  controls.hw1f_training_groups = 64;
  assert.ok(Number.isFinite(Number(price().value.amount)));
});

test('Hull–White discounts unit redemption across a seven-day curve turn', () => {
  const base = '../../../finstack-quant/valuations/tests/instruments/';
  const trade = JSON.parse(
    readFileSync(new URL(`${base}json_examples/callable_range_accrual.json`, import.meta.url))
  );
  const market = JSON.parse(readFileSync(new URL(`${base}pricing-market.json`, import.meta.url)));
  const asOf = '2023-12-28';
  const turn = referenceValues.curve_turn;
  const maturity = turn.dates.at(-1);
  const curve = market.curves.find(({ id }) => id === 'USD-OIS');
  curve.knot_points = turn.knots;
  const spec = trade.instrument.spec;
  Object.assign(spec.range_accrual, {
    start_date: asOf,
    observation_dates: turn.dates,
    payment_date: maturity,
    coupon_rate: 0,
    notional: { amount: '100', currency: 'USD' },
  });
  spec.call_provision = { call_dates: [maturity], lockout_end: asOf, price_pct_of_par: 100 };
  spec.instrument_pricing_overrides = {
    model_config: {
      mc_paths: 64,
      mc_seed_scenario: 'curve-turn',
      hw1f_mean_reversion: 0.1,
      hw1f_sigma: 1e-6,
      hw1f_training_groups: 8,
    },
  };
  const value = valuations.instruments.priceInstrument(
    JSON.stringify(trade),
    JSON.stringify(market),
    asOf,
    'monte_carlo_hull_white_1f',
    []
  );
  assert.ok(Math.abs(Number(value.value.amount) - turn.pv) < 0.0001);
});

test('inflation fixed leg compounds annual 1/1 and requires historical CPI', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_inflation.json',
        import.meta.url
      )
    )
  );
  const price = () =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'discounting',
      []
    );
  const expected = referenceValues.inflation.pv;
  assert.ok(Math.abs(Number(price().value.amount) - expected) < 1e-7);
  assert.equal(core.DayCount.oneOne().toString(), 'one_one');
  delete fixture.instrument.instrument.spec.base_cpi;
  assert.throws(price, /US-CPI/);
});

test('mortgage settlement, seasoned IO and financing preserve economic units', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_mortgage.json',
        import.meta.url
      )
    )
  );
  const price = (name, metrics = []) =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture[name]),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'discounting',
      metrics
    );
  assert.ok(Math.abs(Number(price('tba').value.amount) - referenceValues.mortgage.tba_pv) < 1e-9);
  assert.ok(Math.abs(Number(price('cmo').value.amount) - referenceValues.mortgage.cmo_pv) < 1e-9);
  const mbs = price('mbs', ['duration_mod', 'dv01']);
  assert.ok(mbs.measures.duration_mod > 0);
  assert.ok(mbs.measures.dv01 < 0);
  const roll = price('roll', ['implied_financing_rate', 'roll_specialness']);
  assert.ok(
    Math.abs(
      roll.measures.implied_financing_rate - referenceValues.mortgage.implied_financing_rate
    ) < 1e-13
  );
  assert.ok(
    Math.abs(roll.measures.roll_specialness - referenceValues.mortgage.roll_specialness) < 1e-9
  );
});

test('TBA delivery excludes prior receivables and adjusts the agency payment date', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_mortgage.json',
        import.meta.url
      )
    )
  );
  fixture.tba.instrument.spec.assumed_pool.issue_date = '2025-01-01';
  fixture.market.curves[0].knot_points = [
    [0, 1],
    [40, 0.20189651799465538],
  ];
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.tba),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'discounting',
    []
  );
  const expected = referenceValues.mortgage.tba_delivery_pv;
  assert.ok(Math.abs(Number(result.value.amount) - expected) < 1e-9);
});

test('large homogeneous credit-pool loss meets the independent LHP reference', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_credit_tranche.json',
        import.meta.url
      )
    )
  );
  const reference = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/credit/tests/fixtures/production_tranche_loss_reference.json',
        import.meta.url
      )
    )
  );
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(f.instrument),
    JSON.stringify(f.market),
    f.as_of,
    'hazard_rate',
    ['expected_loss']
  );
  // Index-sized homogeneous pools use the exact conditional binomial, so the
  // independent SciPy binomial-CDF case matching this fixture's pool is the
  // pin. Mirrors the Python twin in tests/test_production_audit.py.
  const expectedCase = reference.cases.find(
    (c) => c.n === 125 && c.pd === 0.01 && c.correlation === 0.3 && c.cap === 0.03
  );
  assert.ok(expectedCase, 'reference fixture must carry the n=125 pd=0.01 rho=0.3 cap=0.03 case');
  assert.equal(expectedCase.expected_loss, 0.004849053828078889);
  // Same SciPy reference in USD on 1 million notional.
  assert.ok(Math.abs(result.measures.expected_loss - 4849.053828078889) < 2e-4);
});

test('credit-index snapshots require complete issuer coverage', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_credit_tranche.json',
        import.meta.url
      )
    )
  );
  f.market.credit_indices[0].num_constituents = 2;
  f.market.credit_indices[0].issuer_credit_curve_ids = { A: 'HZ' };
  assert.throws(
    () =>
      valuations.instruments.priceInstrument(
        JSON.stringify(f.instrument),
        JSON.stringify(f.market),
        f.as_of,
        'hazard_rate',
        []
      ),
    /complete coverage|num_constituents/
  );
});

test('CDS bespoke frequency and stub determine premium cashflow PV', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_cds_premium.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  for (const stub of ['short_front', 'long_front']) {
    f.instrument.instrument.spec.premium_leg.stub = stub;
    const actual = valuations.instruments.priceInstrument(
      JSON.stringify(f.instrument),
      JSON.stringify(f.market),
      f.as_of,
      'hazard_rate',
      []
    ).value.amount;
    const expected = referenceValues.cds.pv_by_stub[stub];
    assert.ok(Math.abs(actual - expected) < 1e-10, `${stub}: ${actual} vs ${expected}`);
  }
});

test('CDS option exercise payment cannot precede legal expiry', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_cds_option.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  f.instrument.instrument.spec.exercise_settlement_date = '2025-12-31';
  assert.throws(
    () =>
      valuations.instruments.priceInstrument(
        JSON.stringify(f.instrument),
        JSON.stringify(f.market),
        f.as_of,
        'cds_spread_quadrature',
        []
      ),
    /exercise_settlement_date.*expiry/
  );
});

test('representative structured collateral preserves PV and rejects duplicates', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  const pool = fixture.instrument.instrument.spec.pool;
  const value = () =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'discounting',
      []
    ).value.amount;
  const expected = value();
  const asset = pool.assets.pop();
  pool.rep_lines = [
    {
      id: 'REP',
      asset_type: asset.asset_type,
      balance: asset.balance,
      rate: asset.rate,
      spread_bp: asset.spread_bp,
      forward_curve_id: asset.forward_curve_id,
      maturity: asset.maturity,
      seasoning_months: 0,
      day_count: asset.day_count,
      cpr: null,
      cdr: null,
      recovery_rate: null,
    },
  ];
  assert.ok(Math.abs(value() - expected) < 1e-6);
  pool.assets.push(asset);
  assert.throws(value, /exactly one of assets, representative lines or instruments/);
});

for (const endDate of ['2024-04-02', '2025-01-02']) {
  for (const [maxPrice, minYield] of [
    [99, 0],
    [100, 0.5],
  ]) {
    test(`ineligible reinvestment retains capital through ${endDate}: max price ${maxPrice}, minimum current yield ${minYield}`, () => {
      const fixture = JSON.parse(
        readFileSync(
          new URL(
            '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
            import.meta.url
          )
        )
      );
      const spec = fixture.instrument.instrument.spec;
      fixture.as_of = spec.closing_date = '2024-01-02';
      spec.first_payment_date = '2024-04-02';
      spec.maturity = spec.pool.assets[0].maturity = endDate;
      spec.prepayment_spec = { cpr: 0.36, curve: 'constant' };
      spec.default_spec = { cdr: 0, curve: 'constant' };
      Object.assign(spec.tranches.tranches[0], {
        seniority: 'equity',
        coupon: { fixed: { rate: 0 } },
        maturity: endDate,
      });
      spec.pool.reinvestment_period = {
        end: endDate,
        is_active: true,
        criteria: {
          max_price_pct: maxPrice,
          min_yield: minYield,
        },
      };
      fixture.market.curves[0].base = fixture.as_of;
      fixture.market.curves[0].knot_points = [
        [0, 1],
        [20, 1],
      ];
      const result = valuations.instruments.priceInstrument(
        JSON.stringify(fixture.instrument),
        JSON.stringify(fixture.market),
        fixture.as_of,
        'discounting',
        []
      );
      const expected = referenceValues.reinvestment.pv_by_maturity[endDate];
      assert.ok(Math.abs(result.value.amount - expected) < 1e-6);
    });
  }
}

test('predefaulted collateral pays its outstanding recovery once', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  Object.assign(fixture.instrument.instrument.spec.pool.assets[0], {
    defaulted: true,
    default_date: fixture.as_of,
    recovery_amount: { amount: '70000000', currency: 'USD' },
  });
  fixture.market.curves[0].knot_points = [
    [0, 1],
    [20, 1],
  ];
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'discounting',
    []
  );
  assert.ok(Math.abs(result.value.amount - 70_000_000) < 1e-6);
});

test('credit enhancement uses current debt, collateral and funded reserves', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  const spec = fixture.instrument.instrument.spec;
  spec.tranches.tranches[0].current_balance.amount = '80000000';
  spec.pool.reserve_account.amount = '20000000';
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'discounting',
    ['abs_ce_level']
  );
  assert.ok(Math.abs(result.measures.abs_ce_level - 33.333333333333336) < 1e-12);
});

test('callable loan outcomes and option-adjusted spread match the independent program', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_term_loan.json',
        import.meta.url
      )
    )
  );
  const expected = referenceValues.term_loan_outcomes.measures;
  const result = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.instrument),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'tree',
    Object.keys(expected)
  );
  for (const [metric, value] of Object.entries(expected)) {
    assert.ok(Math.abs(result.measures[metric] - value) < 1e-8, metric);
  }
});
