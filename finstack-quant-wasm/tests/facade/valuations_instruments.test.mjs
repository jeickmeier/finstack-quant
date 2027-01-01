/**
 * Typed Bond / TermLoan / RevolvingCredit facade smoke tests for `valuations.instruments`.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PKG_DIR = join(__dirname, '..', '..', 'pkg');
const WASM_BG = join(PKG_DIR, 'finstack_quant_wasm_bg.wasm');

if (!existsSync(WASM_BG)) {
  throw new Error(
    `finstack-quant-wasm web build not found at ${WASM_BG}. Generate it with: npm run build`
  );
}

const facade = await import('../../index.js');
const init = facade.default;
const { core, models, valuations } = facade;

await init({ module_or_path: readFileSync(WASM_BG) });

test('instruments namespace exposes typed Bond, TermLoan and RevolvingCredit classes', () => {
  assert.equal(typeof valuations.instruments.Bond, 'function');
  assert.equal(typeof valuations.instruments.TermLoan, 'function');
  assert.equal(typeof valuations.instruments.RevolvingCredit, 'function');
});

test('AssetBackedFacility.example round-trips and reports its borrowing base', () => {
  assert.equal(typeof valuations.instruments.AssetBackedFacility, 'function');
  const facility = valuations.instruments.AssetBackedFacility.example();
  assert.equal(facility.id, 'ABF-EXAMPLE');
  const envelope = JSON.parse(facility.toJson());
  assert.equal(envelope.instrument.type, 'asset_backed_facility');
  const again = valuations.instruments.AssetBackedFacility.fromJson(facility.toJson());
  assert.equal(again.toJson(), facility.toJson());
  const report = facility.borrowingBase();
  assert.equal(report.borrowing_base.currency, 'USD');
  assert.ok(Number(report.borrowing_base.amount) >= 70_000_000);
  assert.throws(() => valuations.instruments.AssetBackedFacility.fromJson('{}'));
});

test('RevolvingCredit.example round-trips through the canonical envelope', () => {
  const facility = valuations.instruments.RevolvingCredit.example();
  assert.equal(facility.id, 'RCF-USD-3Y');
  const json = facility.toJson();
  assert.equal(JSON.parse(json).instrument.type, 'revolving_credit');
  assert.equal(valuations.instruments.RevolvingCredit.fromJson(json).toJson(), json);
  assert.throws(() => valuations.instruments.RevolvingCredit.fromJson('{not json'));
});

test('Bond.builder constructs, round-trips through the canonical envelope', () => {
  const usd = new core.Currency('USD');
  const bond = valuations.instruments.Bond.builder()
    .id('BOND-1')
    .notional(new core.Money(1_000_000, usd))
    .issueDate('2024-01-01')
    .maturity('2034-01-01')
    .cashflowSpec({
      fixed: {
        coupon_type: 'cash',
        rate: '0.05',
        schedule: {
          frequency: { count: 6, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'modified_following',
          calendar_id: 'usny',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('USD-OIS')
    .settlementConvention({ settlement_days: 1, ex_coupon_days: 0 })
    .build();
  assert.equal(bond.id, 'BOND-1');
  const json = bond.toJson();
  const payload = JSON.parse(json);
  assert.equal(payload.schema, 'finstack_quant.instrument/1');
  assert.equal(payload.instrument.type, 'bond');
  assert.equal(payload.instrument.spec.id, 'BOND-1');
  assert.equal(payload.instrument.spec.cashflow_spec.fixed.schedule.stub, 'none');
  const roundTripped = valuations.instruments.Bond.fromJson(json);
  assert.equal(roundTripped.toJson(), json);
  assert.throws(() => valuations.instruments.Bond.fromJson(JSON.stringify(payload.instrument)));
  assert.throws(() =>
    valuations.instruments.Bond.builder()
      .id('BAD-STUB')
      .notional(new core.Money(1_000_000, usd))
      .issueDate('2024-01-01')
      .maturity('2034-01-01')
      .cashflowSpec({
        fixed: {
          coupon_type: 'cash',
          rate: '0.05',
          schedule: {
            frequency: { count: 6, unit: 'months' },
            day_count: '30_360',
            business_day_convention: 'modified_following',
            calendar_id: 'usny',
            stub: 'not_a_stub',
            grid: 'natural',
            payment_lag_days: 0,
            adjust_accrual_dates: false,
          },
        },
      })
  );
});

test('Bond.fromJson rejects malformed JSON', () => {
  assert.throws(() => valuations.instruments.Bond.fromJson('{not valid json'));
});

test('Bond.withStub overrides the schedule stub without mutating receiver', () => {
  const gbp = new core.Currency('GBP');
  const gilt = valuations.instruments.Bond.builder()
    .id('GILT-1')
    .notional(new core.Money(1_000_000, gbp))
    .issueDate('2024-01-15')
    .maturity('2034-03-07')
    .cashflowSpec({
      fixed: {
        coupon_type: 'cash',
        rate: '0.04',
        schedule: {
          frequency: { count: 6, unit: 'months' },
          day_count: 'act_act_isma',
          business_day_convention: 'modified_following',
          calendar_id: 'gblo',
          stub: 'short_front',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('GBP-SONIA')
    .settlementConvention({ settlement_days: 1, ex_coupon_days: 7 })
    .build();
  const presetSpec = JSON.parse(gilt.toJson()).instrument.spec;
  const longBack = gilt.withStub('long_back');
  const spec = JSON.parse(longBack.toJson()).instrument.spec;
  assert.equal(spec.cashflow_spec.fixed.schedule.stub, 'long_back');
  // Only the stub changes; the receiver keeps its original stub.
  assert.equal(
    JSON.parse(gilt.toJson()).instrument.spec.cashflow_spec.fixed.schedule.stub,
    presetSpec.cashflow_spec.fixed.schedule.stub
  );
  delete spec.cashflow_spec.fixed.schedule.stub;
  delete presetSpec.cashflow_spec.fixed.schedule.stub;
  assert.deepEqual(spec, presetSpec);
  assert.throws(
    () => gilt.withStub('not_a_stub'),
    (error) => error.kind === 'validation'
  );
});

test('TermLoan.example round-trips through the canonical envelope', () => {
  const loan = valuations.instruments.TermLoan.example();
  assert.equal(loan.id, 'TERM-LOAN-USD-5Y');
  const json = loan.toJson();
  const payload = JSON.parse(json);
  assert.equal(payload.schema, 'finstack_quant.instrument/1');
  assert.equal(payload.instrument.type, 'term_loan');
  assert.equal(valuations.instruments.TermLoan.fromJson(json).toJson(), json);
});

test('listedProductCatalog exposes exact venue-filtered valuation routes', () => {
  const montreal = valuations.market.listedProductCatalog('montreal');
  assert.ok(montreal.length > 0);
  assert.ok(montreal.every((row) => row.exchange === 'montreal'));
  assert.ok(montreal.some((row) => row.symbols.includes('CRA')));
  assert.ok(montreal.some((row) => row.instrument_type === 'interest_rate_future'));
  assert.ok(
    valuations.market
      .listedProductCatalog('sgx')
      .some((row) => row.instrument_type === 'commodity_future')
  );
  const optionRoutes = new Set(
    valuations.market
      .listedProductCatalog()
      .filter((row) => row.product_kind === 'option_on_future')
      .map((row) => row.instrument_type)
  );
  assert.deepEqual(
    optionRoutes,
    new Set([
      'commodity_future_option',
      'equity_future_option',
      'fx_future_option',
      'interest_rate_future_option',
      'volatility_index_future_option',
    ])
  );
});

// Flat 3% USD-OIS discounting. `MarketContextState` denies unknown fields and
// requires every key except `fx`, so the payload is spelled out in full.
const FLAT_MARKET = JSON.stringify({
  schema_version: 1,
  curves: [
    {
      type: 'discount',
      id: 'USD-OIS',
      base: '2024-01-15',
      day_count: 'act_365f',
      knot_points: [
        [0.0, 1.0],
        [1.0, 0.9704455335485082],
      ],
      interp_style: 'log_linear',
      extrapolation: 'extend',
      rate_calibration: null,
      fx_policy: null,
    },
  ],
  fx: null,
  surfaces: [],
  prices: {},
  series: [],
  inflation_indices: [],
  dividends: [],
  credit_indices: [],
  fx_delta_vol_surfaces: [],
  vol_cubes: [],
  hierarchy: null,
});

test('RevolvingCredit.price retains complete stochastic economics through shared capture', () => {
  const envelope = JSON.parse(valuations.instruments.RevolvingCredit.example().toJson());
  const spec = envelope.instrument.spec;
  spec.rate = { fixed: { rate: '0.06' } };
  const fixed = valuations.instruments.RevolvingCredit.fromJson(JSON.stringify(envelope));
  spec.draw_repay_spec = {
    stochastic: {
      utilization_process: { mean_reverting: { theta: 0.6, kappa: 1.0, sigma: 0.25 } },
      mc_config: { credit_spread_process: { constant: 0.025 } },
    },
  };
  spec.instrument_pricing_overrides = {
    model_config: { mc_paths: 8, mc_antithetic: false, mc_seed_scenario: 'base' },
  };
  const facility = valuations.instruments.RevolvingCredit.fromJson(JSON.stringify(envelope));
  const base = facility.price(FLAT_MARKET, '2024-01-15');
  const result = facility.price(FLAT_MARKET, '2024-01-15', null, [], {
    capture: { paths: { mode: 'all' } },
  });
  assert.deepEqual(result.value, base.value);
  assert.deepEqual(result.details, base.details);
  assert.equal(result.details.type, 'revolving_credit');
  const { pv, draw_spread_attribution: cost } = result.details.data;
  assert.equal(result.capture.error, null);
  const paths = result.capture.paths;
  assert.equal(paths.paths.length, 8);
  assert.equal(pv.num_simulated_paths, 8);
  const inconsistent = structuredClone(result);
  inconsistent.capture.paths = null;
  inconsistent.capture.streamed_paths = 1;
  assert.throws(() => valuations.valuationResultToJson(inconsistent));
  // Offline Random123 Philox4x32-10 (seed 15116833557685656328), Box-Muller,
  // bounded OU utilization on 160 weekly steps through maturity, then one
  // settlement step. Revolver decision 11 §8 holds funded dollars piecewise-
  // constant between weekly-refined dated nodes with right-endpoint draws,
  // ACT/360 accrual, 3% ACT/365F discounting, and 250 bp hazard through USNY
  // settlement on Jan 4 (open-window recovery on pending principal).
  assert.equal(paths.run.seed, '15116833557685656328');
  assert.equal(paths.run.num_steps, 161);
  assert.ok(Math.abs(Number(pv.mean.amount) - 10687289.236573013) < 1e-7);
  assert.ok(Math.abs(pv.stderr - 19112.262281875635) < 1e-8);
  const referencePvs = [
    10728085.581248052, 10722437.362081807, 10701149.64317298, 10741687.343542986,
    10647686.543925608, 10600586.768458007, 10729127.849327952, 10627552.800826713,
  ];
  for (const [id, path] of paths.paths.entries()) {
    assert.equal(path.path_id, id);
    assert.ok(Math.abs(path.pv - referencePvs[id]) < 1e-7);
    assert.deepEqual(path.dates.slice(-2), ['2027-01-01', '2027-01-04']);
    const redemption = path.schedule.flows.at(-1);
    assert.equal(redemption.kind, 'notional');
    assert.equal(redemption.principal_date, '2027-01-01');
    assert.equal(redemption.date, '2027-01-04');
  }
  const first = paths.paths[0];
  assert.deepEqual(first.dates.slice(0, 3), ['2024-01-01', '2024-01-15', '2024-01-22']);
  assert.deepEqual(first.times.slice(0, 3), [0, 0.038356164383561646, 0.057534246575342465]);
  assert.deepEqual(first.states.slice(0, 3), [0.2, 0.06, 0.025]);
  const simulation = paths.simulationTable();
  assert.deepEqual(models.capture.pathSimulationTable(JSON.stringify(paths)), simulation);
  assert.equal(paths.as_of, '2024-01-15');
  assert.equal(simulation.metadata.as_of, paths.as_of);
  assert.equal(paths.pointsTable().metadata.as_of, paths.as_of);
  assert.deepEqual(paths.simulation_factors, paths.factors);
  assert.equal(first.simulation_times.length, 162);
  assert.equal(first.simulation_times[0], 0);
  assert.equal(first.times.length, 163);
  assert.deepEqual(
    simulation.columns.find((col) => col.name === 'time').data.values,
    paths.paths.flatMap((row) => row.simulation_times)
  );
  assert.deepEqual(
    simulation.columns.find((col) => col.name === 'utilization').data.values,
    paths.paths.flatMap((row) => row.simulation_states.filter((_, i) => i % 3 === 0))
  );
  const q1Idx = first.dates.indexOf('2024-04-01');
  assert.equal(q1Idx, 12);
  assert.ok(Math.abs(first.states[q1Idx * 3] - 0.28945267501246924) < 1e-14);
  assert.equal(first.schedule.flows.length, 208);
  assert.equal(first.schedule.opening.balance.amount, '10000000');
  const q1Coupon = first.schedule.flows.find((f) => f.date === '2024-04-01' && f.kind === 'fixed');
  assert.equal(q1Coupon.accrual.day_count, 'act_360');
  assert.equal(q1Coupon.accrual.end, '2024-04-01');
  // Independent 60-digit Decimal sum over the 12 piecewise-constant weekly
  // sub-intervals in [2024-01-01, 2024-04-01) (14d + 11*7d = 91d ACT/360 at 6%
  // on USD 50M commitment) gives 219073.44760716303 USD.
  assert.ok(Math.abs(Number(q1Coupon.amount.amount) - 219073.44760716302) < 1e-10);
  assert.equal(q1Coupon.amount.currency, 'USD');
  for (const estimate of [pv, cost]) {
    assert.equal(estimate.sampling.type, 'independent');
    assert.ok(Number.isFinite(estimate.stderr));
    assert.equal(estimate.ci_95.length, 2);
  }
  assert.equal(cost.mean.currency, 'USD');
  assert.ok(paths.paths.every((path) => Number.isFinite(path.draw_spread_attribution)));
  assert.ok(paths.paths.every((path) => path.schedule && path.dates.length > 0));
  assert.ok(paths.cashflowsTable().columns[0].data.values.length > 0);
  assert.deepEqual(
    paths.outcomesTable().columns.find((col) => col.name === 'draw_spread_attribution').data.values,
    paths.paths.map((path) => path.draw_spread_attribution)
  );
  assert.deepEqual(JSON.parse(valuations.valuationResultToJson(result)), result);
  assert.equal('priceWithPaths' in facility, false);
  const deterministic = fixed.price(FLAT_MARKET, '2024-01-15', null, [], {
    capture: { paths: { mode: 'all' } },
  });
  assert.equal(deterministic.capture.paths, null);
  assert.match(deterministic.capture.error, /paths/);
});

test('metricMetadata separates cash, per-face quotes and futures marks', () => {
  const [cash, quote, vega, futures, chargeOff] = valuations.instruments.metricMetadata([
    'dirty_price',
    'dirty_price_pct',
    'embedded_option_vega',
    'futures_price',
    'abs_charge_off',
  ]);
  assert.equal(cash.unit, 'currency');
  assert.equal(quote.unit, 'percent');
  assert.equal(quote.normalization, 'per_hundred');
  assert.equal(quote.by_instrument.structured_credit_tranche.denominator, 'current_face');
  assert.equal(quote.by_instrument.bond.denominator, 'initial_face');
  assert.equal(vega.denominator, 'short_rate_sigma');
  assert.equal(chargeOff.unit, 'percent');
  assert.equal(futures.unit, 'unknown');
  assert.equal(Object.keys(futures.by_instrument).length, 6);
  assert.equal(futures.by_instrument.interest_rate_future.unit, 'index_points');
  assert.equal(futures.by_instrument.bond_future.denominator, 'contract_face');
  assert.equal(futures.by_instrument.fx_future.unit, 'fx_rate');
});

test('metricMetadata returns ordered native interpretation for canonical keys', () => {
  const keys = ['ytm', 'bucketed_dv01::A_x3a_x3aB::5y', 'custom_metric', 'pv01::USD-OIS', 'ytm'];
  assert.deepEqual(valuations.instruments.metricMetadata(keys), [
    {
      key: 'ytm',
      metric: 'ytm',
      components: [],
      coordinates: [],
      unit: 'decimal',
      group: 'Pricing',
      bucketed: false,
    },
    {
      key: 'bucketed_dv01::A_x3a_x3aB::5y',
      metric: 'bucketed_dv01',
      components: ['A::B', '5y'],
      coordinates: [
        { group: 'A::B', value: null },
        { group: '', value: 5 },
      ],
      unit: 'currency',
      group: 'Sensitivity',
      bucketed: true,
    },
    {
      key: 'custom_metric',
      metric: 'custom_metric',
      components: [],
      coordinates: [],
      unit: 'unknown',
      group: null,
      bucketed: false,
    },
    {
      key: 'pv01::USD-OIS',
      metric: 'pv01',
      components: ['USD-OIS'],
      coordinates: [{ group: 'USD-OIS', value: null }],
      unit: 'currency',
      group: 'Sensitivity',
      bucketed: false,
    },
    {
      key: 'ytm',
      metric: 'ytm',
      components: [],
      coordinates: [],
      unit: 'decimal',
      group: 'Pricing',
      bucketed: false,
    },
  ]);
  assert.deepEqual(valuations.instruments.metricMetadata([]), []);
  // The Bermudan exercise statistic is a standard years metric, not a
  // mislabelled custom "exercise_probability".
  const [exercise] = valuations.instruments.metricMetadata(['expected_exercise_time']);
  assert.equal(exercise.unit, 'years');
  assert.equal(exercise.group, 'Rates');
  assert.ok(valuations.instruments.listStandardMetrics().includes('expected_exercise_time'));
  assert.ok(!valuations.instruments.listStandardMetrics().includes('exercise_probability'));
  assert.throws(
    () => valuations.instruments.metricMetadata(['pv01::USD_x2dOIS']),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});

test('validateInstrumentJson merges metric-pricing overrides before validation', () => {
  const bondUrl = new URL(
    '../../../finstack-quant/valuations/tests/instruments/json_examples/bond.json',
    import.meta.url
  );
  const document = JSON.parse(readFileSync(bondUrl, 'utf8'));
  document.instrument.spec.metric_pricing_overrides = { theta_period: 'invalid' };
  const json = JSON.stringify(document);
  assert.throws(
    () => valuations.instruments.validateInstrumentJson(json),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
  const prepared = valuations.instruments.validateInstrumentJson(json, {
    theta_period: { count: 1, unit: 'weeks' },
  });
  assert.deepEqual(JSON.parse(prepared).instrument.spec.metric_pricing_overrides.theta_period, {
    count: 1,
    unit: 'weeks',
  });
  assert.equal(valuations.instruments.validateInstrumentJson(prepared), prepared);
  for (const patch of ['{"theta_period":{"count":1,"unit":"weeks"}}', '{', [], 1]) {
    assert.throws(
      () => valuations.instruments.validateInstrumentJson(json, patch),
      (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
    );
  }
});

// Python-binding audit PR 14: VaR, spec envelopes and the typed CdsOption.

function flatBond(id, amount) {
  return valuations.instruments.Bond.builder()
    .id(id)
    .notional(new core.Money(amount, new core.Currency('USD')))
    .issueDate('2024-01-15')
    .maturity('2029-01-15')
    .cashflowSpec({
      fixed: {
        coupon_type: 'cash',
        rate: '0.05',
        schedule: {
          frequency: { count: 6, unit: 'months' },
          day_count: '30_360',
          business_day_convention: 'modified_following',
          calendar_id: 'usny',
          stub: 'none',
          grid: 'natural',
          payment_lag_days: 0,
          adjust_accrual_dates: false,
        },
      },
    })
    .quoteCompounding({ periodic: 2 })
    .discountCurveId('USD-OIS')
    .settlementConvention({ settlement_days: 1, ex_coupon_days: 0 })
    .build()
    .toJson();
}

const RATE_HISTORY = {
  base_date: '2024-01-15',
  scenarios: [
    ['2024-01-12', 0.001],
    ['2024-01-11', -0.0005],
    ['2024-01-10', 0.002],
  ].map(([date, shift]) => ({
    date,
    shifts: [
      {
        factor: {
          type: 'discount_rate',
          curve_id: 'USD-OIS',
          tenor_years: 5.0,
          grid_years: [3, 5, 7],
        },
        shift,
      },
    ],
  })),
};

test('typed and JSON pricing enforce the market hierarchy depth limit', () => {
  // schema-rejection-test: exceed the canonical JSON depth limit in a market snapshot.
  let node = {};
  for (let level = 0; level < 50; level += 1) {
    node = { children: [{ name: `Level${level}`, node }] };
  }
  const market = JSON.stringify({
    ...JSON.parse(FLAT_MARKET),
    hierarchy: { roots: [{ name: 'Rates', node }] },
  });
  const json = flatBond('DEPTH', 1_000_000);
  const bond = valuations.instruments.Bond.fromJson(json);
  try {
    const limit = { code: 'limit_exceeded', message: /JSON depth.*96/ };
    assert.throws(() => bond.price(market, '2024-01-15'), limit);
    assert.throws(() => valuations.instruments.priceInstrument(json, market, '2024-01-15'), limit);
  } finally {
    bond.free();
  }
});

test('historical replay rejects a separate sample window', () => {
  const varConfig = { confidence_level: 0.95, method: 'full_revaluation' };
  // schema-rejection-test: the supplied scenarios are the entire sample.
  assert.throws(
    () =>
      valuations.calculateVar(
        [],
        FLAT_MARKET,
        { ...RATE_HISTORY, window_days: 3 },
        '2024-01-15',
        varConfig
      ),
    /window_days/
  );
});

test('prepared pricing admits override and market history texts directly', () => {
  const json = flatBond('PREPARED-TEXT', 1_000_000);
  const patch = {
    theta_period: { count: 1, unit: 'weeks' },
    var_config: { confidence_level: 0.95, method: 'full_revaluation' },
  };
  const market = core.MarketContext.fromJson(FLAT_MARKET);
  const prepared = new valuations.instruments.ParsedInstrument(json, JSON.stringify(patch));
  const withoutOverrides = new valuations.instruments.ParsedInstrument(json, 'null', 'null');
  try {
    const history = JSON.stringify(RATE_HISTORY);
    const asOf = '2024-01-15';
    const metrics = ['hvar', 'theta'];
    const direct = valuations.instruments.priceInstrument(json, FLAT_MARKET, asOf, null, metrics, {
      market_history: RATE_HISTORY,
      metric_pricing_overrides: patch,
    });
    // QuantLib US settlement dates, flat 3% ACT/365F, 7 days' carry and the
    // 95% lower-tail result for the three 5Y key-rate shocks below.
    const result = prepared.price(market, asOf, null, metrics, history);
    assert.ok(Math.abs(Number(result.value.amount) - 1090893.3325905418) < 1e-8);
    assert.ok(Math.abs(result.measures.theta - 627.8178476625718) < 1e-9);
    assert.ok(Math.abs(result.measures.hvar - -8580.998052693772) < 1e-9);
    assert.deepEqual(result, direct);
    assert.deepEqual(
      prepared.metricValues(market, asOf, metrics, null, history),
      metrics.map((metric) => ({ metric, value: { ok: true, value: direct.measures[metric] } }))
    );
    assert.deepEqual(
      withoutOverrides.price(market, asOf, null, [], 'null'),
      valuations.instruments.priceInstrument(json, FLAT_MARKET, asOf)
    );
  } finally {
    withoutOverrides.free();
    prepared.free();
    market.free();
  }
});

test('calculateVar matches the hvar metric and aggregates positions', () => {
  const long = JSON.parse(flatBond('LONG', 1_000_000));
  const cfg95 = { confidence_level: 0.95, method: 'full_revaluation' };
  const cfg99 = { confidence_level: 0.99, method: 'full_revaluation' };
  const result = valuations.calculateVar([long], FLAT_MARKET, RATE_HISTORY, '2024-01-15', cfg95);
  const fromText = valuations.calculateVar(
    JSON.stringify([long]),
    FLAT_MARKET,
    RATE_HISTORY,
    '2024-01-15',
    cfg95
  );
  assert.deepEqual(fromText, result);
  const metric = valuations.instruments.priceInstrument(
    long,
    FLAT_MARKET,
    '2024-01-15',
    'default',
    ['hvar'],
    { market_history: RATE_HISTORY, metric_pricing_overrides: { var_config: cfg95 } }
  );
  assert.equal(result.num_scenarios, 3);
  assert.equal(result.confidence_level, 0.95);
  // QuantLib government-bond dates, flat 3% ACT/365F and triangular
  // 3Y/5Y/7Y shocks. Lower-tail quantiles are linearly interpolated.
  assert.ok(Math.abs(result.var - -8580.998052693772) < 1e-9);
  assert.ok(Math.abs(metric.measures.hvar - -8580.998052693772) < 1e-9);

  const doubled = valuations.calculateVar(
    [long, JSON.parse(flatBond('LONG-2', 1_000_000))],
    FLAT_MARKET,
    JSON.stringify(RATE_HISTORY),
    '2024-01-15',
    cfg99,
    'discounting'
  );
  const single99 = valuations.calculateVar(
    [long],
    FLAT_MARKET,
    RATE_HISTORY,
    '2024-01-15',
    cfg99,
    'discounting'
  );
  assert.equal(doubled.confidence_level, 0.99);
  assert.ok(Math.abs(single99.var - -8941.368869015263) < 1e-6);
  assert.ok(Math.abs(doubled.var - -17882.737738030526) < 1e-6);
  assert.throws(
    () =>
      valuations.calculateVar([long], FLAT_MARKET, RATE_HISTORY, '2024-01-15', {
        confidence_level: 0.5,
        method: 'full_revaluation',
      }),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
  assert.throws(
    () =>
      valuations.calculateVar([long], FLAT_MARKET, RATE_HISTORY, '2024-01-15', {
        confidence_level: 1.5,
        method: 'full_revaluation',
      }),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});

test('calculateVar two-shock bond replay uses empirical ES and signed gains', () => {
  const asOf = '2024-01-02';
  const cfg95 = { confidence_level: 0.95, method: 'full_revaluation' };
  const cfg95Usd = {
    confidence_level: 0.95,
    method: 'full_revaluation',
    reporting_currency: 'USD',
  };
  const flatMarket = {
    ...JSON.parse(FLAT_MARKET),
    curves: [
      {
        type: 'discount',
        id: 'USD-OIS',
        base: asOf,
        day_count: 'act_365f',
        knot_points: [
          [0.0, 1.0],
          [5.0, Math.exp(-0.04 * 5.0)],
          [10.0, Math.exp(-0.04 * 10.0)],
        ],
        interp_style: 'monotone_convex',
        extrapolation: 'flat',
        rate_calibration: null,
        fx_policy: null,
      },
    ],
  };
  const usd = new core.Currency('USD');
  const bond = JSON.parse(
    valuations.instruments.Bond.builder()
      .id('A')
      .notional(new core.Money(1_000_000, usd))
      .issueDate(asOf)
      .maturity('2029-01-02')
      .cashflowSpec({
        fixed: {
          coupon_type: 'cash',
          rate: '0.05',
          schedule: {
            frequency: { count: 6, unit: 'months' },
            day_count: '30_360',
            business_day_convention: 'modified_following',
            calendar_id: 'usny',
            stub: 'none',
            grid: 'natural',
            payment_lag_days: 0,
            adjust_accrual_dates: false,
          },
        },
      })
      .quoteCompounding({ periodic: 2 })
      .discountCurveId('USD-OIS')
      .settlementConvention({ settlement_days: 1, ex_coupon_days: 0 })
      .build()
      .toJson()
  );
  const shift = (s) => [
    {
      factor: {
        type: 'discount_rate',
        curve_id: 'USD-OIS',
        tenor_years: 5.0,
        grid_years: [3.0, 5.0, 7.0],
      },
      shift: s,
    },
  ];
  const twoShock = {
    base_date: asOf,
    scenarios: [
      { date: '2023-12-29', shifts: shift(0.001) },
      { date: '2023-12-28', shifts: shift(-0.0005) },
    ],
  };
  const res = valuations.calculateVar([bond], flatMarket, twoShock, asOf, cfg95);
  assert.ok(Math.abs(res.pnl_distribution[0] - -4310.4) < 1.0);
  assert.ok(Math.abs(res.pnl_distribution[1] - 2163.16) < 1.0);
  assert.equal(res.expected_shortfall, res.pnl_distribution[0]);
  assert.ok(res.expected_shortfall <= res.var);
  assert.ok(Math.abs(res.tail_mass - 0.1) < 1e-12);

  const gains = {
    base_date: asOf,
    scenarios: [
      { date: '2023-12-29', shifts: shift(-0.0005) },
      { date: '2023-12-28', shifts: shift(-0.001) },
    ],
  };
  const gainRes = valuations.calculateVar([bond], flatMarket, gains, asOf, cfg95);
  assert.ok(Math.abs(gainRes.pnl_distribution[0] - 2163.16) < 1.0);
  assert.ok(Math.abs(gainRes.pnl_distribution[1] - 4331.65) < 1.0);
  assert.equal(gainRes.expected_shortfall, gainRes.pnl_distribution[0]);
  assert.ok(gainRes.var > 0);

  const emptyDist = valuations.calculateVar(
    [],
    flatMarket,
    { base_date: asOf, scenarios: [] },
    asOf,
    cfg95Usd
  );
  assert.equal(emptyDist.var, null);
  assert.equal(emptyDist.expected_shortfall, null);
  assert.equal(emptyDist.tail_mass, 0);

  const emptyBook = valuations.calculateVar([], flatMarket, twoShock, asOf, cfg95Usd);
  assert.equal(emptyBook.var, 0);
  assert.equal(emptyBook.expected_shortfall, 0);
  assert.equal(emptyBook.num_scenarios, 2);

  assert.throws(
    () =>
      valuations.calculateVar([bond], flatMarket, { base_date: asOf, scenarios: [] }, asOf, cfg95),
    (error) => error.kind === 'validation'
  );
});

test('VaR inventory rejects JSON strings nested inside the envelope array', () => {
  assert.throws(
    () =>
      valuations.calculateVar(
        [flatBond('STRING', 1_000_000)],
        FLAT_MARKET,
        RATE_HISTORY,
        '2024-01-15',
        { confidence_level: 0.95, method: 'full_revaluation' }
      ),
    (error) => error.kind === 'validation'
  );
});

test('instrumentEnvelopeFromSpec wraps a bare spec and rejects tagged payloads', () => {
  const spec = {
    id: 'EURUSD-SPOT',
    base_currency: 'EUR',
    quote_currency: 'USD',
    settlement_date: '2025-01-17',
    contract_rate: 1.2,
    quoted_spot: 1.2,
    notional: { amount: '1000000', currency: 'EUR' },
    attributes: {},
  };
  const envelope = valuations.instruments.instrumentEnvelopeFromSpec('fx_spot', spec);
  // FUP-003: the envelope is a plain object, not JSON text.
  assert.equal(typeof envelope, 'object');
  assert.equal(Object.getPrototypeOf(envelope), Object.prototype);
  assert.equal(envelope.schema, 'finstack_quant.instrument/1');
  assert.equal(envelope.instrument.type, 'fx_spot');
  assert.deepEqual(JSON.parse(JSON.stringify(envelope)), envelope);
  assert.deepEqual(JSON.parse(valuations.instruments.validateInstrumentJson(envelope)), envelope);
  assert.deepEqual(
    valuations.instruments.instrumentEnvelopeFromSpec('fx_spot', JSON.stringify(spec)),
    envelope
  );
  assert.throws(
    () => valuations.instruments.instrumentEnvelopeFromSpec('fx_spot', { type: 'fx_spot', spec }),
    (error) => error.name === 'FinstackError' && error.kind === 'validation'
  );
});

test('CdsOption is a typed class matching the Python wrapper', () => {
  const { CdsOption } = valuations.instruments;
  const option = CdsOption.example();
  assert.deepEqual(option.strike, { spread: '0.01' });
  assert.equal(option.optionType, 'call');
  assert.equal(option.expiry, '2025-06-20');
  assert.equal(option.couponBp, null);
  assert.equal(option.spreadModel, 'dated');
  assert.equal(CdsOption.fromJson(option.toJson()).toJson(), option.toJson());

  const built = CdsOption.builder()
    .id('CDXO-1')
    .strike({ clean_price_pct: '107.0' })
    .optionType('put')
    .expiry('2025-06-20')
    .underlyingMaturity('2030-06-20')
    .notional(new core.Money(25_000_000, new core.Currency('USD')))
    .settlement('physical')
    .recoveryRate(0.3)
    .discountCurveId('USD-OIS')
    .creditCurveId('CDX-HY-HAZARD')
    .volSurfaceId('CDX-HY-VOL')
    .underlyingIsIndex(true)
    .indexFactor(0.98)
    .strikeIndexFactor(1.0)
    .couponBp('500')
    .protectionStartConvention('forward')
    .build();
  assert.equal(built.couponBp, '500');
  assert.equal(built.protectionStartConvention, 'forward');
  assert.equal(built.spreadModel, 'cdx_market');
  const spread = built.toBuilder().strike({ spread: '0.01' }).build();
  assert.equal(spread.toBuilder().knockout(true).build().spreadModel, 'dated');
  const dated = spread.toBuilder().spreadModel('dated').build();
  assert.equal(CdsOption.fromJson(dated.toJson()).spreadModel, 'dated');
  const market = dated.toBuilder().spreadModel('cdx_market').build();
  assert.equal(JSON.parse(market.toJson()).instrument.spec.spread_model, 'cdx_market');
  assert.throws(
    () => CdsOption.builder().couponBp(500),
    (error) => error.name === 'TypeError' && error.kind === 'invalid_type'
  );
  assert.throws(
    () => CdsOption.builder().spreadModel('unknown'),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => CdsOption.builder().id('X').build(),
    (error) => error.kind === 'validation' && /missing required field/.test(error.message)
  );
});

test('a builder names every missing required field', () => {
  const { InterestRateSwap } = valuations.instruments;
  assert.throws(
    () =>
      InterestRateSwap.builder()
        .notional(new core.Money(1_000_000, new core.Currency('USD')))
        .build(),
    (error) =>
      error.kind === 'validation' &&
      error.message.endsWith(
        "InterestRateSwapBuilder: missing required field 'id' (also missing: 'side', 'fixed_leg', 'float_leg')"
      )
  );
});

test('VaR inventory applies the whole-input byte limit', () => {
  assert.throws(
    () =>
      valuations.calculateVar(
        `[]${' '.repeat(64 * 1024 * 1024)}`,
        FLAT_MARKET,
        RATE_HISTORY,
        '2024-01-15',
        { confidence_level: 0.95, method: 'full_revaluation', reporting_currency: 'USD' }
      ),
    (error) => error.kind === 'validation'
  );
});

test('IRS accrual flags use typed independent fields', () => {
  const original = valuations.instruments.InterestRateSwap.example();
  assert.equal(original.adjustFixedAccrualDates, false);
  assert.equal(original.adjustFloatAccrualDates, false);
  const wire = JSON.parse(original.toJson());
  wire.instrument.spec.adjust_fixed_accrual_dates = true;
  wire.instrument.spec.adjust_float_accrual_dates = false;
  const restored = valuations.instruments.InterestRateSwap.fromJson(JSON.stringify(wire));
  assert.equal(restored.adjustFixedAccrualDates, true);
  assert.equal(restored.adjustFloatAccrualDates, false);
  const built = valuations.instruments.InterestRateSwap.builder()
    .id('IRS-FLAGS')
    .notional(original.notional)
    .side(original.side)
    .fixedLeg(original.fixedLeg)
    .floatLeg(original.floatLeg)
    .adjustFixedAccrualDates(false)
    .adjustFloatAccrualDates(true)
    .build();
  assert.equal(built.adjustFixedAccrualDates, false);
  assert.equal(built.adjustFloatAccrualDates, true);
});

test('Deposit builds and reprices with an exact contractual rate', () => {
  const { Deposit, priceInstrument } = valuations.instruments;
  const usd = new core.Currency('USD');
  const market = new core.MarketContext();
  market.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-15', 0.05, 'act_365f'));
  const deposit = Deposit.builder()
    .id('DEP')
    .notional(new core.Money(1_000_000, usd))
    .startDate('2025-01-15')
    .maturity('2025-04-15')
    .dayCount('act_360')
    .businessDayConvention('modified_following')
    .fixedRate('0.050500123456789123')
    .discountCurveId('USD-OIS')
    .build();
  assert.equal(deposit.fixedRate, '0.050500123456789123');
  const serialized = deposit.toJson();
  assert.equal(Deposit.fromJson(serialized).fixedRate, deposit.fixedRate);
  const holder = deposit.price(market.toJson(), '2025-01-15');
  // 60-digit Decimal reference for 90 ACT/360 days of interest with
  // continuous ACT/365F discounting and the same-day exchange excluded.
  assert.ok(Math.abs(Number(holder.value.amount) - 1_000_217.2561213186) < 1e-8);
  assert.deepEqual(holder, priceInstrument(serialized, market.toJson(), '2025-01-15'));
  const moved = deposit.toBuilder().maturity('2025-07-15').build();
  assert.equal(moved.maturity, '2025-07-15');
  assert.equal(deposit.maturity, '2025-04-15');
});

test('typed FRA retains fixing and exact strike rate through a builder copy', () => {
  const contract = valuations.instruments.ForwardRateAgreement.example();
  const builder = contract.toBuilder();
  const fra = builder.id('FRA').fixedRate('0.047505').build();
  assert.equal(fra.fixedRate, '0.047505');
  assert.equal(fra.fixingDate, contract.fixingDate);
  assert.equal(fra.forwardCurveId, 'USD-SOFR-3M');
  assert.equal(fra.toBuilder().build().toJson(), fra.toJson());
  fra.free();
  contract.free();
});

test('a standalone share-price breakeven retains its quote unit on the result wire', () => {
  const equity = valuations.instruments.Equity.example();
  const market = new core.MarketContext();
  market.insert(core.DiscountCurve.flat('USD-OIS', '2024-01-15', 0.04, 'act_365f'));
  market.insertPrice('AAPL-SPOT', 100, 'USD');
  try {
    const envelope = JSON.parse(equity.toJson());
    envelope.instrument.spec.quoted_spot = null;
    envelope.instrument.spec.spot_id = 'AAPL-SPOT';
    envelope.instrument.spec.discount_curve_id = 'USD-OIS';
    const result = valuations.instruments.priceInstrument(
      JSON.stringify(envelope),
      market.toJson(),
      '2024-01-15',
      null,
      ['breakeven'],
      { metric_pricing_overrides: { breakeven_config: { target: 'price', mode: 'linear' } } }
    );
    assert.ok(result.measures.breakeven === 0);
    assert.equal(valuations.valuationResultMetricUnits(result).breakeven, 'price_points');
  } finally {
    market.free();
    equity.free();
  }
});

test('bond breakeven ladder retains horizon order and its signed spread units', () => {
  const instruments = valuations.instruments;
  const bond = instruments.Bond.example();
  const spec = JSON.parse(bond.toJson()).instrument.spec;
  const market = new core.MarketContext();
  const curve = new core.DiscountCurve({
    id: spec.discount_curve_id,
    baseDate: spec.issue_date,
    knots: [0.0, 1.0, 10.0, 0.7],
    interp: 'log_linear',
    extrapolation: 'extend',
    dayCount: 'act_365f',
  });
  try {
    market.insert(curve);
    const options = { target: 'z_spread', mode: 'linear' };
    const ladder = instruments.bondBreakevenLadder(
      bond,
      market,
      spec.issue_date,
      ['6M', '3M'],
      options
    );
    assert.deepEqual(
      ladder.rows.map(({ horizon }) => horizon.count),
      [6, 3]
    );
    // QuantLib US Government Bond dates, 4.25% semiannual coupons, T+1,
    // log-linear 10Y DF 0.70. Under Rec 13, linear breakeven uses the
    // horizon-end sensitivity m_H from a centered ±1bp parallel spread bump
    // on the bond's Periodic(2) quote_compounding basis.
    for (const [index, carry, sensitivity, breakeven] of [
      [0, 18911.069633757375, -823.3767219258007, 22.967700118514426],
      [1, 9413.49368789796, -842.1229913622374, 11.17828842633834],
    ]) {
      const row = ladder.rows[index];
      assert.ok(Math.abs(row.carry - carry) < 1e-8);
      assert.ok(Math.abs(row.sensitivity - sensitivity) < 1e-8);
      assert.ok(Math.abs(row.breakeven_bp - breakeven) < 1e-10);
    }
    const table = instruments.bondBreakevenLadderTable(ladder);
    assert.equal(table.row_count, 2);
    assert.equal(table.columns[0].name, 'horizon');
  } finally {
    curve.free();
    market.free();
    bond.free();
  }
});

test('typed rates and inflation builders preserve the canonical trade when changing its id', () => {
  const names = [
    'BasisSwap',
    'BermudanSwaption',
    'CmsOption',
    'CmsSpreadOption',
    'CmsSwap',
    'InflationCapFloor',
    'InflationSwap',
    'XccySwap',
    'YoYInflationSwap',
  ];
  for (const name of names) {
    const trade = valuations.instruments[name].example();
    const newId = '{"literal":"trade id"}';
    const copy = trade.toBuilder().id(newId).build();
    const expected = JSON.parse(trade.toJson());
    expected.instrument.spec.id = newId;
    assert.equal(copy.id, newId, name);
    assert.deepEqual(JSON.parse(copy.toJson()), expected, name);
    assert.notEqual(trade.id, newId, name);
  }
});

test('autocallable decimal knock-in includes 70 on a 100 reference', () => {
  const due = '2024-12-31';
  const { Autocallable } = valuations.instruments;
  const market = new core.MarketContext();
  for (const [level, expected] of [
    [69.99999999999999, 699.9999999999999],
    [70, 700],
    [70.00000000000001, 1000],
  ]) {
    const note = Autocallable.example()
      .toBuilder()
      .observations([{ date: due, payment_date: null, call: null, coupon: null }])
      .initialLevel(100)
      .notional(new core.Money(1000, new core.Currency('USD')))
      .finalPayoffType({ knock_in_put: { final_barrier: 0.7, strike_ratio: 1 } })
      .pastFixings([[due, level]])
      .principalStatus('pending')
      .build();
    const result = note.price(market.toJson(), due);
    assert.ok(Math.abs(Number(result.value.amount) - expected) < 1e-12);
  }
});

test('payoff payment evidence and explicit strike setting survive typed builds', () => {
  const { Autocallable, CliquetOption, RangeAccrual } = valuations.instruments;
  const cliquet = CliquetOption.example()
    .toBuilder()
    .initialLevel(null)
    .strikeSettingDate('2024-01-01')
    .paymentStatus('pending')
    .build();
  assert.equal(cliquet.strikeSettingDate, '2024-01-01');
  assert.equal(cliquet.initialLevel, null);
  assert.equal(cliquet.paymentStatus, 'pending');
  const rows = [
    {
      date: '2024-06-28',
      payment_date: '2024-06-28',
      call: null,
      coupon: [0.7, 0.02],
      coupon_status: 'discharged',
    },
    { date: '2024-12-31', payment_date: '2024-12-31', call: 1.0, coupon: null },
  ];
  const note = Autocallable.example()
    .toBuilder()
    .observations(rows)
    .principalStatus('pending')
    .build();
  assert.deepEqual(note.observations, rows);
  assert.equal(note.principalStatus, 'pending');
  const coupon = RangeAccrual.example().toBuilder().paymentStatus('discharged').build();
  assert.equal(coupon.paymentStatus, 'discharged');
  assert.equal(coupon.toBuilder().paymentStatus(null).build().paymentStatus, null);
});

test('typed WASM setters accept JS numbers, integers, booleans, dates, nulls, currencies, and bracket/brace IDs', () => {
  const {
    AgencyTba,
    AsianOption,
    Autocallable,
    BarrierOption,
    CommodityForward,
    CommodityFutureOption,
    CommoditySwap,
    EquityFuture,
    EquityFutureOption,
    EquityOption,
    FxFutureOption,
    InterestRateFutureOption,
    LookbackOption,
    QuantoOption,
    VarianceSwap,
    VolatilityIndexFuture,
    VolatilityIndexFutureOption,
  } = valuations.instruments;

  const asian = AsianOption.example().toBuilder().strike(105.5).currency('EUR').build();
  assert.equal(asian.strike, 105.5);
  assert.equal(asian.currency, 'EUR');

  const quanto = QuantoOption.example()
    .toBuilder()
    .correlation(0.25)
    .quantity(4000)
    .payoffFxRate(1 / 140)
    .build();
  assert.equal(quanto.correlation, 0.25);
  assert.equal(quanto.quantity, 4000);
  assert.equal(quanto.payoffFxRate, 1 / 140);

  const swap = CommoditySwap.example().toBuilder().indexLagDays(2).build();
  assert.equal(swap.indexLagDays, 2);

  const fwd = CommodityForward.example().toBuilder().settlementDays(2).build();
  assert.equal(fwd.settlementDays, 2);
  assert.throws(
    () => CommodityForward.example().toBuilder().settlementDays(-1),
    (e) => e instanceof TypeError
  );

  const tba = AgencyTba.example().toBuilder().settlementYear(2026).settlementMonth(6).build();
  assert.equal(tba.settlementYear, 2026);
  assert.equal(tba.settlementMonth, 6);

  const autocall = Autocallable.example().toBuilder().memoryCoupons(true).build();
  assert.equal(autocall.memoryCoupons, true);

  const barrier = BarrierOption.example()
    .toBuilder()
    .observedBarrierBreached(null)
    .rebate(null)
    .rebateTiming(null)
    .build();
  assert.equal(barrier.observedBarrierBreached, null);
  assert.equal(barrier.rebate, null);
  assert.equal(barrier.rebateTiming, null);

  const lookback = LookbackOption.example()
    .toBuilder()
    .lookbackType('floating_strike')
    .strike(null)
    .build();
  assert.equal(lookback.strike, null);

  const vs = VarianceSwap.example().toBuilder().settlementDate('2026-06-30').build();
  assert.equal(vs.settlementDate, '2026-06-30');
  assert.throws(() => vs.toBuilder().settlementDate(null));

  const ef = EquityFuture.example()
    .toBuilder()
    .underlyingTicker('[TICKER-1]')
    .discountCurveId('{USD-OIS}')
    .spotId('[SPX-SPOT]')
    .underlyingCurrency('USD')
    .divYieldId(null)
    .quanto(null)
    .build();
  assert.equal(ef.underlyingTicker, '[TICKER-1]');
  assert.equal(ef.discountCurveId, '{USD-OIS}');
  assert.equal(ef.spotId, '[SPX-SPOT]');
  assert.equal(ef.underlyingCurrency, 'USD');
  assert.equal(ef.divYieldId, null);
  assert.equal(ef.quanto, null);

  const vif = VolatilityIndexFuture.example();
  assert.equal(typeof vif.volIndexCurveId, 'string');
  assert.ok(vif.volIndexCurveId.length > 0);

  const eqOptEdited = EquityOption.example().toBuilder().strike(4600).build();
  assert.equal(eqOptEdited.strike, 4600);

  for (const Cls of [
    CommodityFutureOption,
    EquityFutureOption,
    FxFutureOption,
    InterestRateFutureOption,
    VolatilityIndexFutureOption,
  ]) {
    const edited = Cls.example().toBuilder().id('FO-EDIT').build();
    assert.equal(edited.id, 'FO-EDIT');
  }
});

test('quarterly term-loan resets settle together on the semiannual date', () => {
  const fixture = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/fixed-income/tests/term_loan/quarterly_resets.json',
        import.meta.url
      )
    )
  );
  const loan = valuations.instruments.TermLoan.fromJson(JSON.stringify(fixture.instrument));
  assert.deepEqual(loan.resetFrequency, { count: 3, unit: 'months' });
  assert.equal(
    loan.toBuilder().resetFrequency({ count: 3, unit: 'months' }).build().toJson(),
    loan.toJson()
  );
  const result = valuations.instruments.instrumentCashflows(
    loan.toJson(),
    JSON.stringify(fixture.market),
    fixture.as_of,
    'discounting'
  );
  const coupons = result.flows.filter((row) => row.kind === 'floating');
  assert.ok(coupons.every((row) => row.date === '2025-07-02'));
  // Separate 30/360 quarters on USD 100m at 2% and 6%.
  assert.equal(coupons.length, 2);
  assert.ok(Math.abs(coupons[0].amount - 500_000) < 0.01);
  assert.ok(Math.abs(coupons[1].amount - 1_500_000) < 0.01);
  loan.free();
});

test('typed series and variance builders preserve publication, value date and payment terms', () => {
  const { VarianceSwap, FxVarianceSwap } = valuations.instruments;
  const authority = { source: 'admin', version: 'v2', basis: 'raw' };
  const series = new core.ScalarTimeSeries(
    'CLOSE',
    [['2025-01-06', 1.1]],
    'step',
    'error',
    undefined,
    authority
  );
  const restored = core.ScalarTimeSeries.fromJson(series.toJson());
  assert.deepEqual(restored.authority, authority);
  restored.free();
  series.free();
  const publication = { ...authority, as_of: '2025-01-06', phase: 'before_close' };
  const payment = { status: 'discharged', date: '2026-01-08' };
  for (const kind of [VarianceSwap, FxVarianceSwap]) {
    const original = kind.example();
    const contract = original
      .toBuilder()
      .settlementDate('2026-01-08')
      .publication(publication)
      .payment(payment)
      .build();
    const reloaded = kind.fromJson(contract.toJson());
    assert.deepEqual(reloaded.publication, publication);
    assert.deepEqual(reloaded.payment, payment);
    reloaded.free();
    contract.free();
    original.free();
  }
  const original = FxVarianceSwap.example();
  const spot = original.toBuilder().fixingValueLagDays(2).build();
  assert.equal(spot.fixingValueLagDays, 2);
  spot.free();
  original.free();
});

for (const [tag, kind] of [
  ['variance_swap', valuations.instruments.VarianceSwap],
  ['fx_variance_swap', valuations.instruments.FxVarianceSwap],
]) {
  const root = new URL('../../../finstack-quant/valuations/tests/', import.meta.url);
  const inputs = JSON.parse(
    readFileSync(new URL('fixtures/variance_observations_inputs.json', root))
  );
  const contract = JSON.parse(readFileSync(new URL(`instruments/json_examples/${tag}.json`, root)));
  const spec = { ...contract.instrument.spec, ...inputs.terms };
  for (const [label, fields] of Object.entries(inputs.invalid_terms)) {
    test(`${tag} restore rejects ${label}`, () => {
      const payload = { ...contract, instrument: { type: tag, spec: { ...spec, ...fields } } };
      assert.throws(
        () => kind.fromJson(payload),
        (error) => error.kind === 'validation'
      );
    });
  }
}

test('FX fixing value lag defaults to cash and rejects non-integer or negative lags', () => {
  const { FxVarianceSwap } = valuations.instruments;
  const root = new URL('../../../finstack-quant/valuations/tests/', import.meta.url);
  const contract = JSON.parse(
    readFileSync(new URL('instruments/json_examples/fx_variance_swap.json', root))
  );
  delete contract.instrument.spec.fixing_value_lag_days;
  const cash = FxVarianceSwap.fromJson(contract);
  assert.equal(cash.fixingValueLagDays, 0);
  cash.free();
  for (const lag of [null, -1, 1.5, 'two', 4_294_967_295]) {
    contract.instrument.spec.fixing_value_lag_days = lag;
    assert.throws(
      () => FxVarianceSwap.fromJson(contract),
      (error) => error.kind === 'validation'
    );
  }
});

test('series restoration validates provenance and preserves absent authority', () => {
  const root = new URL('../../../finstack-quant/valuations/tests/', import.meta.url);
  const [series] = JSON.parse(
    readFileSync(new URL('fixtures/variance_observations_inputs.json', root))
  ).market.series;
  series.authority = null;
  const plain = core.ScalarTimeSeries.fromJson(series);
  assert.equal(plain.authority, null);
  plain.free();
  for (const field of ['source', 'version', 'basis']) {
    series.authority = { source: 'admin', version: 'v1', basis: 'raw', [field]: ' ' };
    assert.throws(() => core.ScalarTimeSeries.fromJson(series), /authority/);
  }
});
