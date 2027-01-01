/**
 * Valuation audit contracts shared with Python and exercised through the facade.
 *
 * `goldens/wasm/host_valuations.test.mjs` holds the audit cases with independent values.
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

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
    bump_config: { rate_bump_bp: 2, vol_bump_decimal: 0.02 },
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
  const price = (requested = ['vega', 'vanna', 'volga', 'bucketed_vega']) =>
    valuations.instruments.priceInstrument(
      JSON.stringify(fixture.instrument),
      JSON.stringify(fixture.market),
      fixture.as_of,
      'black_scholes',
      requested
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
    const result = price(['vega', 'vanna', 'volga']);
    for (const [metric, value] of Object.entries(expected)) {
      assert.ok(Math.abs(result.measures[metric] - value) < 1e-10, metric);
    }
    assert.ok(!('bucketed_vega_residual' in result.measures));
    assert.throws(
      () => price(['bucketed_vega']),
      (error) => error.kind === 'validation' && /not applicable/.test(error.message)
    );
  }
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
    replication_support: { lower: 0.000001, upper: 0.2 },
    metric_pricing_overrides: { theta_period: { count: 2, unit: 'days' } },
  });
  const market = structuredClone(fixtures.market);
  const surface = market.surfaces[0];
  surface.expiries = [0.001, ...surface.expiries];
  const ncols = surface.secondary_values.length;
  surface.vols_row_major = Array(surface.expiries.length * ncols).fill(0);
  assert.throws(
    () => price(instrument, market, 'static_replication', ['theta']),
    (error) => {
      assert.equal(error.kind, 'validation');
      assert.match(error.message, /fixing/i);
      return true;
    }
  );
});

const COMMODITY_MC_PARAMS = {
  params: { kappa: 1.0, sigma_x: 0.3, mu_y: 0.0, sigma_y: 0.15, rho_xy: 0.3, lambda_x: 0.0 },
  initial_short_deviation: 0.0,
  num_paths: 2000,
  seed: '42',
};

test('commodity MC diagnostics survive serialization and position scaling', () => {
  const instrument = structuredClone(fixtures.commodity);
  instrument.instrument.spec.position = 'long';
  instrument.instrument.spec.mc_params = COMMODITY_MC_PARAMS;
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
  assert.equal(details.time_grid.length, 2);
  assert.equal(details.time_grid[0], 0);
  assert.equal(details.sampling.type, 'independent');
  // Independent Python single-step exact joint Gaussian terminal transition
  // using Random123 Philox4x32-10 path streams, Box-Muller (ln(1-u1)) and exact
  // OU covariance (closed-form Black-76 price 9324.394832693875, terminal log
  // variance 0.04656111877908, DF 0.986402162279486).
  assert.ok(Math.abs(Number(base.value.amount) - 9535.518853626683) < 1e-8);
  assert.ok(Math.abs(details.standard_error - 291.94404709833026) < 1e-9);
  instrument.instrument.spec.quantity = 10_000;
  const scaled = run();
  assert.ok(Math.abs(Number(scaled.value.amount) - 95_355.18853626683) < 1e-7);
  assert.ok(Math.abs(scaled.details.data.standard_error - 2919.4404709833025) < 1e-8);
});

test('metric missing volatility preserves not_found', () => {
  const instrument = structuredClone(fixtures.commodity);
  instrument.instrument.spec.position = 'long';
  assert.throws(
    () => price(instrument, fixtures.market, 'black76', ['vega']),
    (error) => {
      assert.equal(error.kind, 'not_found');
      assert.match(error.message, /WTI-VOL/);
      return true;
    }
  );
});

test('commodity MC rejects Black surface volatility risk', () => {
  const instrument = structuredClone(fixtures.commodity);
  instrument.instrument.spec.position = 'long';
  instrument.instrument.spec.mc_params = COMMODITY_MC_PARAMS;
  assert.throws(
    () => price(instrument, fixtures.market, 'monte_carlo_schwartz_smith', ['vega']),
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
    instrument.instrument.spec.replication_support = { lower: 0.000001, upper: 0.2 };
    const market = structuredClone(fixtures.market);
    market.surfaces[0].secondary_values[0] = 0.000002;
    market.surfaces[0].vols_row_major.fill(0);
    const analytic = price(instrument, market, 'black76');
    const replicated = price(instrument, market, 'static_replication');
    assert.ok(Math.abs(Number(analytic.value.amount) - expected) < 1e-7);
    assert.ok(Math.abs(Number(replicated.value.amount) - expected) < 1e-7);
  });
}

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
    discrete_dividends: [
      {
        event_id: 'div-1',
        ex_date: '2025-07-01',
        pay_date: '2025-07-01',
        amount: { amount: '3', currency: 'USD' },
      },
    ],
    instrument_pricing_overrides: { model_config: { tree_steps: 201, tree_node_budget: 67161 } },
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
      'tree',
      []
    );
  assert.ok(Math.abs(Number(price().value.amount) - 6.846724486800689) < 1e-9);
  spec.instrument_pricing_overrides.model_config.tree_node_budget = 67160;
  assert.throws(price, /requires 365 steps.+exceeding 67160 node evaluations/);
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
  f.market.stochastic_vol_models = [
    {
      underlying: f.instrument.instrument.spec.underlying_ticker,
      base_date: f.as_of,
      day_count: 'act_365f',
      parameters: {
        type: 'rough_heston',
        v0: 0.01,
        kappa: 2,
        theta: 0.01,
        vol_of_vol: 1e-8,
        rho: 0,
        hurst: 0.1,
      },
    },
  ];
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
    ['cap_floor', 'normal'],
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
  trade.instrument.spec.position = 'long';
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

test('inflation swap requires historical CPI', () => {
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
  assert.equal(core.DayCount.oneOne().toString(), 'one_one');
  fixture.instrument.instrument.spec.business_day_convention = 'unadjusted';
  delete fixture.instrument.instrument.spec.base_cpi;
  assert.throws(price, /US-CPI/);
});

test('mortgage pool duration and DV01 have market signs', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_mortgage.json',
        import.meta.url
      )
    )
  );
  delete fixture.mbs.instrument.spec.stated_delay_days;
  fixture.mbs.instrument.spec.payment_rule = {
    month_offset: 1,
    payment_day: { exact_day: 25 },
    business_day_convention: 'following',
    calendar_id: 'usny',
  };
  const mbs = valuations.instruments.priceInstrument(
    JSON.stringify(fixture.mbs),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'discounting',
    ['effective_duration', 'dv01']
  );
  assert.ok(mbs.measures.effective_duration > 0);
  assert.ok(mbs.measures.dv01 < 0);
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
  f.market.credit_indices[0].composition = {
    mode: 'named',
    members: [{ issuer_id: 'A', credit_curve_id: 'HZ', recovery_rate: 0.4, weight: 0.5 }],
  };
  assert.throws(
    () =>
      valuations.instruments.priceInstrument(
        JSON.stringify(f.instrument),
        JSON.stringify(f.market),
        f.as_of,
        'hazard_rate',
        []
      ),
    /weights must sum/
  );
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
  fixture.instrument.instrument.spec.loss_recognition = 'at_liquidation';
  fixture.instrument.instrument.spec.loss_allocation = 'par_preserving';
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

test('predefaulted collateral pays its outstanding recovery once', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_structured_credit.json',
        import.meta.url
      )
    )
  );
  fixture.instrument.instrument.spec.loss_recognition = 'at_liquidation';
  fixture.instrument.instrument.spec.loss_allocation = 'par_preserving';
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
  spec.loss_recognition = 'at_liquidation';
  fixture.instrument.instrument.spec.loss_allocation = 'par_preserving';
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

test('CDS option impliedVol checks cash controls without a volatility surface', () => {
  const f = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/production_cds_option.json',
        import.meta.url
      ),
      'utf8'
    )
  );
  delete f.instrument.instrument.spec.instrument_pricing_overrides;
  const option = valuations.instruments.CdsOption.fromJson(JSON.stringify(f.instrument));
  const market = JSON.stringify(f.market);
  const usd = new core.Currency('USD');
  const premium = new core.Money(100_000, usd);
  const tolerance = new core.Money(0.01, usd);
  const iv = option.impliedVol(market, f.as_of, premium, tolerance);
  assert.ok(iv > 0 && iv < 5);
  const foreign = new core.Money(0.01, new core.Currency('EUR'));
  assert.throws(
    () => option.impliedVol(market, f.as_of, premium, foreign, 0.3),
    /notional currency/
  );
});
