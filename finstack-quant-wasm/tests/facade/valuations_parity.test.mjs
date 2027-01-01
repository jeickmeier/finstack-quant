/**
 * Facade tests for the valuations surface bound by parity slice P7: the typed
 * instrument classes and their builders, the instrument data-type
 * constructors, `ConventionRegistry`, the schema accessors and the
 * `ValuationResult` functions.
 *
 * Both hosts check `valuations_parity.json`. The independent recovery ledger
 * in CASHFLOWS-011 documents the structured-credit Money amounts.
 *
 * Requires the wasm-pack web build: npm run build (mise run wasm-build).
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const pathPins = JSON.parse(
  readFileSync(
    new URL(
      '../../../finstack-quant/valuations/tests/fixtures/random_path_pins.json',
      import.meta.url
    ),
    'utf8'
  )
);

const parity = JSON.parse(
  readFileSync(new URL('./valuations_parity.json', import.meta.url), 'utf8')
);
const { instruments, composite, market: conventions, schema } = valuations;

const trancheSchedule = {
  type: 'quarterly',
  first_accrual_day: '2024-06-20',
  calendar_id: 'weekends_only',
};
const trancheTerms = {
  first_covered_day: '2024-06-20',
  settlement: {
    protection: { type: 'civil_day' },
    include_today: true,
    quote: { type: 'dirty' },
    claims: { type: 'scheduled' },
    limits: {
      normalized_tolerance: 1e-8,
      max_depth: 20,
      max_factor_evaluations: 100_000_000,
      max_state_visits: 20_000_000_000,
      grid_step: 0.001,
    },
  },
};

const CLASSES = {
  Bond: instruments.Bond,
  TermLoan: instruments.TermLoan,
  RevolvingCredit: instruments.RevolvingCredit,
  AssetBackedFacility: instruments.AssetBackedFacility,
  FxForward: instruments.FxForward,
  FxOption: instruments.FxOption,
  InterestRateSwap: instruments.InterestRateSwap,
  Swaption: instruments.Swaption,
  CapFloor: instruments.CapFloor,
  CreditDefaultSwap: instruments.CreditDefaultSwap,
  CdsIndex: instruments.CdsIndex,
  CdsTranche: instruments.CdsTranche,
  ConvertibleBond: instruments.ConvertibleBond,
  EquityOption: instruments.EquityOption,
  StructuredCredit: instruments.StructuredCredit,
};

// wasm32 and native transcendental functions can differ in the last bits
// (INVARIANTS.md §2.1); Monte Carlo and solver outputs amplify that.
const TIGHT = 1e-9;
const LOOSE = 1e-6;

/** One metric of a typed instrument, read off its `price` result. */
const metricOf = (instrument, market, asOf, id) =>
  instrument.price(market, asOf, null, [id]).measures[id];

function close(actual, expected, tol, label) {
  const scale = Math.max(1, Math.abs(expected));
  assert.ok(Math.abs(actual - expected) <= tol * scale, `${label}: ${actual} vs ${expected}`);
}

const DECIMAL = /^-?\d+(\.\d+)?([eE][-+]?\d+)?$/;

/** Deep equality with a relative tolerance on numbers and decimal strings. */
function same(actual, expected, label, tol = TIGHT) {
  if (typeof expected === 'number' && typeof actual === 'number') {
    close(actual, expected, tol, label);
  } else if (typeof expected === 'string' && typeof actual === 'string' && DECIMAL.test(expected)) {
    // Exact-decimal wire strings (Money amounts, rates) carry the same f64 rounding.
    close(Number(actual), Number(expected), tol, label);
  } else if (Array.isArray(expected)) {
    assert.ok(Array.isArray(actual), `${label}: expected an array`);
    assert.equal(actual.length, expected.length, `${label}: length`);
    expected.forEach((item, index) => same(actual[index], item, `${label}[${index}]`, tol));
  } else if (expected && typeof expected === 'object') {
    assert.ok(actual && typeof actual === 'object', `${label}: expected an object`);
    assert.deepEqual(Object.keys(actual).sort(), Object.keys(expected).sort(), `${label}: keys`);
    for (const key of Object.keys(expected))
      same(actual[key], expected[key], `${label}.${key}`, tol);
  } else {
    assert.equal(actual, expected, label);
  }
}

/** JSON round trip, so `undefined` properties and typed arrays compare as JSON does. */
const plain = (value) => JSON.parse(JSON.stringify(value));
const snake = (name) => name.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
const getterNames = (cls) =>
  Object.entries(Object.getOwnPropertyDescriptors(cls.prototype))
    .filter(([, descriptor]) => descriptor.get)
    .map(([name]) => name);
const methodNames = (cls) =>
  Object.entries(Object.getOwnPropertyDescriptors(cls.prototype))
    .filter(
      ([name, descriptor]) => !descriptor.get && !name.startsWith('__') && name !== 'constructor'
    )
    .map(([name]) => name);

/** Compare one getter value with the matching field of the instrument spec. */
function sameAsSpec(value, expected, label) {
  if (value instanceof core.Money) {
    close(value.amount, Number(expected.amount), TIGHT, label);
    assert.equal(value.currency.toString(), expected.currency, label);
  } else if (value instanceof core.Tenor) {
    const designator = { days: 'D', weeks: 'W', months: 'M', years: 'Y' }[expected.unit];
    assert.equal(`${value.count}${value.unit}`, `${expected.count}${designator}`, label);
  } else if (value instanceof core.DayCount) {
    assert.equal(value.toString(), core.DayCount.fromName(expected).toString(), label);
  } else if (value instanceof core.Currency) {
    assert.equal(value.toString(), expected, label);
  } else if (typeof value === 'number' && typeof expected === 'string') {
    // Decimal fields are numbers on the handle and exact strings on the wire.
    close(value, Number(expected), TIGHT, label);
  } else if (Array.isArray(value) && value[1] instanceof core.Money) {
    assert.equal(value[0], expected[0], label);
    sameAsSpec(value[1], expected[1], label);
  } else {
    same(plain(value), plain(expected), label);
  }
}

test('typed instrument examples are byte-identical to the Python envelopes', () => {
  for (const [name, cls] of Object.entries(CLASSES)) {
    const instrument = cls.example();
    assert.equal(instrument.toJson(), parity.examples[name], `${name}.toJson`);
    assert.equal(cls.fromJson(parity.examples[name]).toJson(), parity.examples[name]);
    same(plain(instrument.toDict()), parity.to_dict[name], `${name}.toDict`);
    same(plain(instrument.marketDependencies()), parity.market_dependencies[name], `${name}.deps`);
    assert.equal(instrument.defaultModel, parity.default_model[name], `${name}.defaultModel`);
    if (name in parity.expiry) {
      assert.equal(instrument.expiry, parity.expiry[name], `${name}.expiry`);
    }
    instrument.free();
  }
});

test('every field getter agrees with the instrument spec', () => {
  let checked = 0;
  for (const [name, cls] of Object.entries(CLASSES)) {
    const instrument = cls.example();
    const spec = instrument.toDict();
    for (const getter of getterNames(cls)) {
      const key = snake(getter);
      if (!(key in spec)) continue;
      // A `null` getter is an unset optional; the spec then carries the serde default.
      if (instrument[getter] === null) continue;
      sameAsSpec(instrument[getter], spec[key], `${name}.${getter}`);
      checked += 1;
    }
    instrument.free();
  }
  assert.ok(checked > 150, `only ${checked} getters were compared`);
});

/** Arguments of the multi-argument setters, derived from the example's getters. */
const SPECIAL_SETTERS = {
  premium: (builder, value) => builder.premium(value[0], value[1]),
  upfront: (builder, value) => builder.upfront(value[0], value[1]),
  exercise: (builder, value) =>
    builder.exercise(value.date, value.spot, value.settlement_date, value.exercised),
};

/** Build a copy of `example` through its builder, feeding each setter the matching getter. */
function rebuild(name, cls, example) {
  let builder = cls.builder();
  for (const setter of methodNames(builder.constructor)) {
    if (setter === 'build' || setter === 'free') continue;
    const value = example[setter];
    if (value === null || value === undefined) continue;
    builder = SPECIAL_SETTERS[setter]
      ? SPECIAL_SETTERS[setter](builder, value)
      : builder[setter](value);
  }
  const built = builder.build();
  const expected = plain(example.toDict());
  const actual = plain(built.toDict());
  same(actual, expected, `${name}Builder`);
  assert.throws(
    () => builder.build(),
    (error) => error.kind === 'validation',
    `${name}: a built builder is consumed`
  );
  built.free();
}

test('each builder rebuilds its example from the example getters', () => {
  for (const [name, cls] of Object.entries(CLASSES)) {
    const example = cls.example();
    rebuild(name, cls, example);
    example.free();
  }
  const deal = instruments.StructuredCredit.fromJson(parity.structured.deal);
  rebuild('StructuredCredit', instruments.StructuredCredit, deal);
});

test('typed builders set and read the three pricing-override bags', () => {
  for (const [name, cls] of Object.entries(CLASSES)) {
    assert.throws(
      () => cls.builder().instrumentPricingOverrides({ model_cfg: {} }),
      (error) => error.kind === 'validation',
      name
    );
  }
  const quote = { market_quotes: { quoted_clean_price_pct: 99 } };
  const shock = { scenario_price_shock_decimal: -0.02 };
  const bond = instruments.Bond.example();
  assert.deepEqual(plain(bond.instrumentPricingOverrides), {});
  const envelope = JSON.parse(bond.toJson());
  envelope.instrument.spec.instrument_pricing_overrides = quote;
  envelope.instrument.spec.scenario_pricing_overrides = shock;
  const quoted = instruments.Bond.fromJson(JSON.stringify(envelope));
  assert.deepEqual(plain(quoted.instrumentPricingOverrides), quote);
  assert.deepEqual(plain(quoted.scenarioPricingOverrides), shock);
  // The builder carries the bags through its setters.
  rebuild('Bond', instruments.Bond, quoted);
  bond.free();
  quoted.free();
});

test('creditModel requires deterministic keys and refuses a key the model does not have', () => {
  for (const cls of [instruments.StructuredCredit, instruments.AssetBackedFacility]) {
    const builder = cls.builder();
    assert.throws(
      () => builder.creditModel({}),
      (error) =>
        error.kind === 'validation' && /missing field `prepayment_spec`/.test(error.message)
    );
    assert.throws(
      () => builder.creditModel({ recovery_spec: { curve: 'constant', rate: 0.5, lag_months: 6 } }),
      (error) =>
        error.kind === 'validation' && /missing field `prepayment_spec`/.test(error.message)
    );
    builder.creditModel({
      prepayment_spec: { curve: 'constant', cpr: 0.1 },
      default_spec: { curve: 'constant', cdr: 0.02 },
      recovery_spec: { curve: 'constant', rate: 0.5, lag_months: 6 },
    });
    assert.throws(
      () => builder.creditModel({ prepayment_spce: { curve: 'constant', cpr: 0.05 } }),
      (error) =>
        error.kind === 'validation' && /unknown field `prepayment_spce`/.test(error.message)
    );
  }
});

test('creditModel rejects invalid copula probabilities on input', () => {
  const builder = instruments.StructuredCredit.builder();
  const copula = { model: 'copula', copula_spec: { type: 'gaussian' } };
  for (const [base_cdr, correlation] of [
    [-0.1, 0.3],
    [0.02, 1.1],
  ]) {
    assert.throws(
      () =>
        builder.creditModel({
          prepayment_spec: { curve: 'constant', cpr: 0.1 },
          default_spec: { curve: 'constant', cdr: 0.02 },
          recovery_spec: { curve: 'constant', rate: 0.4, lag_months: 12 },
          stochastic_default_spec: { ...copula, base_cdr, correlation },
        }),
      (error) => error.kind === 'validation' && error.message.includes('finite number in [0, 1]')
    );
  }
});

test('builder setters check their argument types and report missing fields', () => {
  const builder = instruments.InterestRateSwap.builder();
  assert.throws(
    () => builder.id(42),
    (error) => error.kind === 'invalid_type'
  );
  assert.throws(
    () => builder.side('sideways'),
    (error) => error.kind === 'validation'
  );
  // A statement-style call mutates the same staged builder as a chained one.
  builder.id('IRS-STAGED');
  assert.throws(
    () => builder.build(),
    (error) => error.kind === 'validation'
  );
});

test('interest-rate swap pricing and ValuationResult functions match Python', () => {
  const rates = parity.rates;
  const swap = instruments.InterestRateSwap.fromJson(rates.swap);
  const result = swap.price(rates.market, '2024-01-15', null, ['dv01']);
  close(Number(result.value.amount), rates.price, TIGHT, 'price');
  close(metricOf(swap, rates.market, '2024-01-15', 'dv01'), rates.dv01, TIGHT, 'dv01');
  const canonical = rates.result_json;
  close(valuations.valuationResultGetMetric(canonical, 'dv01'), rates.get_metric, TIGHT, 'metric');
  assert.equal(valuations.valuationResultGetMetric(canonical, 'not_a_metric'), undefined);
  assert.deepEqual(valuations.valuationResultMetricUnits(canonical), rates.metric_units);

  const conventional = instruments.InterestRateSwap.fromConventions({
    id: 'IRS-CONV',
    notional: { amount: '10000000', currency: 'USD' },
    side: 'pay',
    fixed_rate: 0.035,
    start_date: '2025-01-15',
    maturity: '2030-01-15',
    index_id: 'USD-SOFR',
    discount_curve_id: 'USD-OIS',
    forward_curve_id: 'USD-SOFR',
  });
  assert.equal(conventional.toJson(), rates.from_conventions);

  const swaption = instruments.Swaption.example();
  close(
    swaption.forwardSwapRate(rates.market, '2024-01-15'),
    rates.swaption_forward_swap_rate,
    TIGHT,
    'forward swap rate'
  );
  close(swaption.getStrike(), rates.swaption_strike, TIGHT, 'strike');
  assert.equal(swaption.getUnderlyingStartDate(), rates.swaption_underlying_start);
  assert.equal(swaption.getUnderlyingMaturity(), rates.swaption_underlying_maturity);
});

test('swaption Black quotes require an explicit displaced family', () => {
  const document = JSON.parse(parity.examples.Swaption);
  const spec = document.instrument.spec;
  spec.sabr_params = { alpha: 0.2, beta: 1, nu: 0, rho: 0, shift: 0.03 };
  const trade = () => instruments.Swaption.fromJson(JSON.stringify(document));
  const price = () => trade().price(parity.rates.market, '2024-01-15', 'black76', []);
  assert.throws(price, /displacement/);
  spec.vol_model = 'shifted_black';
  assert.equal(trade().volModel, 'shifted_black');
  assert.ok(Number(price().value.amount) > 0);
  spec.sabr_params.shift = null;
  assert.throws(price, /displacement/);
});

test('credit instruments match Python', () => {
  const credit = parity.credit;
  const asOf = '2024-06-20';
  const cds = instruments.CreditDefaultSwap.example();
  assert.equal(cds.protectionLeg.settlement_delay, 0);
  const result = instruments.priceInstrument(cds.toJson(), credit.market, asOf, 'hazard_rate', [
    'par_spread',
  ]);
  close(Number(result.value.amount), credit.cds_price, LOOSE, 'cds price');
  close(result.measures.par_spread, credit.cds_par_spread, LOOSE, 'par spread');

  const cdsTradeParams = {
    include_valuation_date_cashflows: false,
    id: 'CDS-EU-5Y',
    notional: { amount: '10000000', currency: 'EUR' },
    side: 'receive',
    start: '2024-03-20',
    end: '2029-06-20',
    recovery_rate: 0.4,
    discount_curve_id: 'EUR-OIS',
    credit_curve_id: 'CORP-HAZARD',
  };
  assert.throws(
    () => instruments.CreditDefaultSwap.fromConvention('isda_eu', 100, cdsTradeParams),
    { name: 'TypeError', kind: 'invalid_type' }
  );
  for (const amount of ['0', '-1']) {
    assert.throws(
      () =>
        instruments.CreditDefaultSwap.fromConvention('isda_eu', '100', {
          ...cdsTradeParams,
          notional: { amount, currency: 'EUR' },
        }),
      /notional must be finite and positive/
    );
  }
  const conventionCds = instruments.CreditDefaultSwap.fromConvention(
    'isda_eu',
    '100',
    cdsTradeParams
  );
  assert.equal(conventionCds.toJson(), credit.cds_from_convention);
  assert.equal(conventionCds.protectionLeg.settlement_delay, 0);

  const index = instruments.CdsIndex.fromPreset(instruments.cdsIndexParamsCdxNaIg(42, 1, 100), {
    include_valuation_date_cashflows: false,
    id: 'CDX-IG-42',
    notional: { amount: '10000000', currency: 'USD' },
    side: 'pay',
    start: '2024-03-20',
    end: '2029-06-20',
    recovery_rate: 0.4,
    discount_curve_id: 'USD-OIS',
    credit_curve_id: 'CDX.NA.IG.HAZARD',
  })
    .toBuilder()
    .settlement({ as_of: asOf, events: [], earned: [] })
    .build();
  assert.equal(index.toJson(), credit.index);
  const { measures } = instruments.priceInstrument(index.toJson(), credit.market, asOf, null, [
    'par_spread',
    'risky_pv01',
    'cs01',
  ]);
  close(measures.par_spread, credit.index_par_spread, LOOSE, 'index par');
  close(measures.risky_pv01, credit.index_risky_pv01, LOOSE, 'rpv01');
  close(measures.cs01, credit.index_cs01, 1e-4, 'cs01');

  const params = instruments.cdsTrancheParamsGaussianMezzanineTranche(
    'CDX.NA.IG',
    42,
    { amount: '10000000', currency: 'USD' },
    '2029-12-20',
    100
  );
  const paramFields = plain(params);
  paramFields.notional.amount = Number(paramFields.notional.amount);
  same(paramFields, parity.data.cds_tranche_params, 'CdsTrancheParams', LOOSE);
  const tranche = instruments.CdsTranche.new(
    'CDX-42-3X7',
    params,
    trancheSchedule,
    trancheTerms,
    'USD-OIS',
    'CDX.NA.IG.HAZARD',
    'pay'
  );
  assert.equal(tranche.toJson(), credit.tranche);
  assert.deepEqual(plain(tranche.schedule), trancheSchedule);
  assert.deepEqual(plain(tranche.settlement), trancheTerms.settlement);
  assert.equal(tranche.firstCoveredDay, trancheTerms.first_covered_day);
  same(plain(instruments.cdsIndexParamsCdxNaHy(42, 1, 500)), parity.data.cds_index_params, 'hy');
  const equityParams = instruments.cdsTrancheParamsGaussianEquityTranche(
    'CDX.NA.IG',
    42,
    { amount: '10000000', currency: 'USD' },
    '2029-12-20',
    500
  );
  assert.deepEqual(
    [equityParams.attach_pct, equityParams.detach_pct],
    parity.data.equity_tranche_attachment
  );
  assert.equal(
    instruments.cdsIndexParamsItraxxEurope(40, 1, 100).index_name,
    parity.data.itraxx_index_name
  );
  // Without the credit index data both loss metrics are lookup misses, as in Python.
  const example = instruments.CdsTranche.example();
  assert.throws(
    () => metricOf(example, parity.equity.market, '2024-06-20', 'expected_loss'),
    (e) => e.kind === 'not_found'
  );
  assert.throws(
    () => metricOf(example, parity.equity.market, '2024-06-20', 'jump_to_default'),
    (e) => e.kind === 'not_found'
  );
});

test('authored tranche coupon covers maturity and retains later payment', () => {
  const params = instruments.cdsTrancheParamsGaussianEquityTranche(
    'CDX.NA.IG',
    42,
    { amount: '10000000', currency: 'USD' },
    '2024-09-20',
    100
  );
  const coupon = {
    start: '2024-06-19',
    end: '2024-09-21',
    payment: '2024-09-23',
    day_count: 'act_360',
    context: {},
  };
  const tranche = instruments.CdsTranche.new(
    'CDX-DATED',
    params,
    { type: 'bespoke', slices: [coupon] },
    trancheTerms,
    'USD-OIS',
    'CDX',
    'pay'
  );
  assert.equal(tranche.firstCoveredDay, '2024-06-20');
  assert.equal(tranche.schedule.slices[0].payment, '2024-09-23');
  assert.throws(
    () =>
      instruments.CdsTranche.new(
        'CDX-DATED',
        params,
        { type: 'bespoke', slices: [{ ...coupon, end: '2024-09-20' }] },
        trancheTerms,
        'USD-OIS',
        'CDX',
        'pay'
      ),
    (error) => error.kind === 'validation' && /maturity day/.test(error.message)
  );
});

test('CDS tranche parameter presets reject invalid terms', () => {
  for (const preset of [
    instruments.cdsTrancheParamsGaussianEquityTranche,
    instruments.cdsTrancheParamsGaussianMezzanineTranche,
  ]) {
    assert.throws(
      () => preset('CDX.NA.IG', 42, { amount: '-1', currency: 'USD' }, '2029-12-20', 100),
      (error) => error.kind === 'validation' && /notional/i.test(error.message)
    );
    assert.throws(
      () => preset('CDX.NA.IG', 42, { amount: '1', currency: 'USD' }, '2029-12-20', NaN),
      (error) => error.kind === 'validation' && /coupon_bp/.test(error.message)
    );
  }
});

test('CDS tranche parameter constructor validates its wire fields', () => {
  const fields = {
    index_name: 'CDX.NA.IG',
    series: 42,
    attach_pct: 3,
    detach_pct: 7,
    notional: { amount: '10000000', currency: 'USD' },
    maturity: '2029-12-20',
    coupon_bp: 100,
    index_version: 1,
    copula: { type: 'explicit', spec: { type: 'gaussian' } },
    credit_events: [],
  };
  assert.deepEqual(instruments.cdsTrancheParams(fields).credit_events, []);
  for (const detach_pct of [0.5, 1, 1e-10]) {
    const params = instruments.cdsTrancheParams({ ...fields, attach_pct: 0, detach_pct });
    const tranche = instruments.CdsTranche.new(
      'CDX-THIN',
      params,
      trancheSchedule,
      trancheTerms,
      'USD-OIS',
      'CDX.NA.IG.HAZARD',
      'pay'
    );
    assert.equal(JSON.parse(tranche.toJson()).instrument.spec.detach_pct, detach_pct);
  }
  assert.throws(
    () => instruments.cdsTrancheParams({ ...fields, attach_pct: 7 }),
    (error) => error.kind === 'validation' && /attachment/.test(error.message)
  );
});

test('equity option and convertible analytics match Python', () => {
  const equity = parity.equity;
  const option = instruments.EquityOption.example();
  const price = Number(option.price(equity.market, '2024-01-15').value.amount);
  // QuantLib 1.43 BlackCalculator, 158 ACT/365F days, 4% discount and 1% yield.
  // Higher-order risks use offline BSM repricing at +/-1% spot and +/-1 vol point.
  const premium = 32_309.871346251657;
  const greeks = {
    delta: 62.71508985333137,
    gamma: 0.06211485343139118,
    vega: 1137.9032722197342,
    theta: -92.1898452549984,
    rho: 11.089415789779046,
    vanna: -0.3752528382231147,
    volga: 3.7804723859590013,
  };
  close(price, premium, TIGHT, 'price');
  same(
    plain(instruments.standardOptionGreeks(option.toJson(), equity.market, '2024-01-15')),
    greeks,
    'greeks',
    LOOSE
  );
  close(metricOf(option, equity.market, '2024-01-15', 'delta'), greeks.delta, LOOSE, 'delta');
  const inversionMarket = JSON.parse(equity.market);
  inversionMarket.surfaces[0].vols_row_major.fill(0.31);
  close(
    option.impliedVol(JSON.stringify(inversionMarket), '2024-01-15', premium, {
      max_vol: 5.0,
      vol_tol: 1e-12,
      price_abs_tol: 1e-8,
      price_rel_tol: 1e-10,
      max_iterations: 100,
    }),
    0.2,
    LOOSE,
    'iv'
  );
  const european = instruments.EquityOption.european({
    id: 'SPX-CALL',
    ticker: 'SPX',
    strike: 4500,
    expiry: '2024-06-21',
    quantity: 100,
    currency: 'USD',
    option_type: 'call',
    discount_curve_id: 'USD-OIS',
  });
  assert.equal(european.toJson(), equity.european);

  const convertible = instruments.ConvertibleBond.example();
  const data = parity.convertible;
  close(convertible.parity(data.market), data.parity, TIGHT, 'parity');
  close(
    convertible.conversionPremium(data.market, 1_100_000),
    data.conversion_premium,
    TIGHT,
    'premium'
  );
  close(convertible.conversionRatio, data.conversion_ratio, TIGHT, 'ratio');
  same(plain(convertible.greeks(data.market, '2024-06-20')), data.greeks, 'greeks', 1e-4);
});

test('structured-credit period detail says who was paid', () => {
  const sc = parity.structured;
  const deal = instruments.StructuredCredit.fromJson(sc.deal);
  const { periods } = deal.runSimulation(sc.market, sc.as_of).diagnostics;
  const coupon = periods[0].waterfall.payment_records.find(
    (record) => record.recipient.tranche === 'A' && !record.is_principal
  );
  assert.ok(Number(coupon.paid_amount.amount) > 0);
  // The deal is called in 2028: the redemption is outside the waterfall.
  const redemption = periods.at(-1).non_waterfall_payments.filter((p) => p.source === 'redemption');
  assert.deepEqual(
    redemption.map((p) => p.tranche_id),
    ['A', 'B', 'E']
  );
  same(periods, sc.diagnostics.periods, 'periods', LOOSE);
});

test('structured-credit first breaches and credit enhancement come from runSimulation', () => {
  const sc = parity.structured;
  const { diagnostics } = instruments.StructuredCredit.fromJson(sc.deal).runSimulation(
    sc.market,
    sc.as_of
  );
  assert.deepEqual(
    diagnostics.first_breaches.map((entry) => entry.test_id),
    ['OC_A']
  );
  same(diagnostics.first_breaches, sc.diagnostics.first_breaches, 'first breaches');
  assert.deepEqual(
    diagnostics.periods[0].credit_enhancement.map((entry) => entry.tranche_id),
    ['A', 'B', 'E']
  );
  same(
    diagnostics.periods[0].credit_enhancement,
    sc.diagnostics.periods[0].credit_enhancement,
    'credit enhancement',
    LOOSE
  );
});

test('structured-credit deal analytics match Python', () => {
  const sc = parity.structured;
  const deal = instruments.StructuredCredit.fromJson(sc.deal);
  assert.equal(deal.toJson(), sc.deal);
  same(plain(deal.toDict()), sc.to_dict, 'toDict');
  const equity = plain(deal.equityMetrics('E', sc.market, sc.as_of, 100.0));
  same(equity, sc.equity_metrics, 'equity', LOOSE);
  const simulation = deal.runSimulation(sc.market, sc.as_of);
  same(plain(simulation.tranches.A), sc.tranche_cashflows, 'simulation flows', LOOSE);
  const table = plain(instruments.trancheCashflowsTable(simulation.tranches.A));
  const columns = Object.fromEntries(
    table.columns.map((column) => [column.name, column.data.values])
  );
  same(columns, sc.tranche_cashflows_table, 'tranche cashflow table', LOOSE);
  same(plain(simulation.diagnostics), sc.diagnostics, 'diag', LOOSE);
  const waterfall = deal.createWaterfall();
  same(plain(waterfall), sc.create_waterfall, 'waterfall');
  same(plain(instruments.waterfallCoverageTests(waterfall)), sc.coverage_tests, 'coverage tests');
  assert.equal(deal.withStandardFees().toJson(), sc.with_standard_fees);
  const stochastic = deal
    .toBuilder()
    .instrumentPricingOverrides({
      model_config: { structured_credit_pool_granularity: 'per_name' },
    })
    .creditModel({
      ...deal.creditModel,
      factor_mean_reversion: 0.0,
    })
    .stochasticSeed('16461712379803975443')
    .stochasticPrepaySpec({
      model: 'factor_correlated',
      base_spec: { curve: 'constant', cpr: 0.2 },
      log_loading: 0.0375,
    })
    .stochasticDefaultSpec({
      model: 'copula',
      copula_spec: { type: 'gaussian' },
      base_cdr: 0.02,
      correlation: 0.2,
    })
    .build();
  assert.equal(stochastic.toJson(), sc.stochastic_deal);
  const priced = stochastic.priceStochastic(sc.market, sc.as_of, 8, true);
  assert.equal(priced.num_paths, sc.stochastic_paths);
  assert.deepEqual(
    priced.tranche_results.map((tranche) => tranche.tranche_id),
    ['A', 'B', 'E']
  );
  const observed = stochastic.priceStochastic(sc.market, sc.as_of, 8, true, {
    paths: { mode: 'all', states: false, events: false, cashflows: false },
  });
  assert.equal(observed.capture.error, null);
  assert.equal(observed.capture.paths.paths.length, 16);
  assert.equal('draw_spread_attribution_paths' in observed, false);
  // No revolving collateral means no matched counterfactual. Distinguish the
  // absent per-path spread attribution from a measured zero collateral draw.
  const outcomes = observed.capture.paths.paths;
  assert.ok(outcomes.every((path) => path.draw_spread_attribution == null));
  assert.ok(outcomes.every((path) => path.outcomes.collateral_draws === 0));
  assert.equal(observed.draw_spread_attribution ?? null, null);
  const expected = pathPins.clo_per_name;
  const distribution = observed.capture.paths.distribution;
  assert.equal(distribution.count, 16);
  assert.ok(Math.abs(distribution.min - expected.minimum) <= 1e-5);
  assert.ok(Math.abs(distribution.max - expected.maximum) <= 1e-5);
  for (const [i, path] of outcomes.entries()) {
    assert.equal(path.path_id, i);
    assert.ok(Math.abs(path.pv - expected.path_pvs[i]) <= 1e-5, `CLO path ${i}`);
  }
  assert.ok(Math.abs(Number(observed.npv.amount) - expected.npv) <= 1e-5);
  assert.ok(Math.abs(Number(priced.npv.amount) - expected.npv) <= 1e-5);
  close(Number(priced.npv.amount), sc.stochastic_npv, TIGHT, 'Python and WASM stochastic NPV');
  assert.equal(Object.hasOwn(simulation.tranches, 'Z'), false);

  const result = deal.price(sc.market, sc.as_of, null, ['wal']);
  close(Number(result.value.amount), sc.price, LOOSE, 'price');
  const wal = metricOf(deal, sc.market, sc.as_of, 'wal');
  close(wal, sc.wal, LOOSE, 'wal');
  assert.equal(deal.effectiveLossAllocation, sc.effective.loss_allocation);
  assert.equal(deal.effectiveLossRecognition, sc.effective.loss_recognition);
  assert.equal(
    deal.effectivePrincipalCoversSeniorInterest,
    sc.effective.principal_covers_senior_interest
  );
  assert.deepEqual([deal.isStochastic, stochastic.isStochastic], sc.effective.is_stochastic);
  assert.equal(stochastic.disableStochastic().toJson(), sc.disable_stochastic);

  const pool = JSON.parse(sc.pool);
  const analytics = sc.pool_analytics;
  const sameMoney = (actual, expected, label) => {
    close(Number(actual.amount), expected.amount, TIGHT, label);
    assert.equal(actual.currency, expected.currency, label);
  };
  same(
    plain(instruments.standardDealFamilies()),
    sc.standard_deal_families,
    'standard deal families'
  );
  sameMoney(instruments.assetPoolTotalBalance(pool), analytics.total_balance, 'total balance');
  sameMoney(
    instruments.assetPoolPerformingBalance(pool),
    analytics.performing_balance,
    'performing balance'
  );
  close(instruments.assetPoolWac(pool), analytics.wac, TIGHT, 'wac');
  // The example pool is all fixed-rate: Rust's None, undefined here and null in the fixture.
  assert.equal(analytics.weighted_avg_spread_bp, null);
  assert.equal(instruments.assetPoolWeightedAvgSpreadBp(pool), undefined);
  close(
    instruments.assetPoolWeightedAvgMaturity(pool, sc.as_of),
    analytics.weighted_avg_maturity,
    TIGHT,
    'wam'
  );
  assert.equal(analytics.diversity_score, null);
  assert.equal(instruments.assetPoolDiversityScore(pool), undefined);
  same(
    plain(instruments.assetPoolAssetsByObligor(pool, 'NOBODY')),
    analytics.assets_by_obligor,
    'by obligor'
  );
  same(
    plain(instruments.assetPoolAssetsByIndustry(pool, 'NOBODY')),
    analytics.assets_by_industry,
    'by industry'
  );
  same(plain(instruments.calculatePoolStats(pool, sc.as_of)), analytics.pool_stats, 'pool stats');
  const report = instruments.poolReport(sc.pool_report.pool, sc.as_of);
  same(report, sc.pool_report.report, 'pool report');
  const ratingFactorTable = JSON.parse(
    readFileSync(
      new URL('../../../finstack-quant/models/tests/data/rating_factors.json', import.meta.url),
      'utf8'
    )
  );
  const rows = JSON.parse(sc.pool_report.pool);
  const rated = { ...rows, assets: rows.assets.slice(0, 2) };
  const selected = { ...rated, rating_factor_table: ratingFactorTable };
  // Equal par at the selected synthetic BB and B factors.
  assert.equal(instruments.poolReport(selected, sc.as_of).warf, 2035);
  // JSON serialization would turn nonfinite results into null.
  assert.equal(instruments.poolReport(rated, sc.as_of).warf, null, 'no selected snapshot');
  assert.equal(
    instruments.poolReport({ ...rows, rating_factor_table: ratingFactorTable }, sc.as_of).warf,
    null,
    'incomplete ratings'
  );

  assert.deepEqual(
    report.by_obligor.map((row) => [row.key, row.balance_pct, row.asset_count]),
    [
      ['X', 40, 2],
      ['Y', 30, 1],
      ['Z', 20, 1],
      [null, 10, 1],
    ]
  );
});

test('structured-credit wire loading rejects invalid tranche terms', () => {
  const deal = JSON.parse(parity.structured.deal);
  const tranche = deal.instrument.spec.tranches.tranches[0];
  const original = tranche.original_balance;
  for (const amount of ['0', '-100']) {
    tranche.original_balance = { ...original, amount };
    assert.throws(
      () => instruments.StructuredCredit.fromJson(JSON.stringify(deal)),
      /original_balance must be positive/
    );
  }
  tranche.original_balance = original;
  delete tranche.detach_pct;
  assert.throws(
    () => instruments.StructuredCredit.fromJson(JSON.stringify(deal)),
    /must be set together/
  );
});

test('Merton bond pricing matches independent PCG64 paths and PIK cashflows', () => {
  const merton = parity.merton;
  const config = new instruments.MertonMcConfig(merton.model, 0.4, 12)
    .pikSchedule({ uniform: 'pik' })
    .barrierCrossing('discrete')
    .effectiveSpreadBracket(-0.1, 1.0);
  same(JSON.parse(config.toJson()), merton.config, 'config');
  assert.equal(instruments.MertonMcConfig.fromJson(config.toJson()).toJson(), config.toJson());
  const calibrated = config
    .calibration({
      target: { z_spread: 0.03 },
      parameter: 'asset_vol',
      low_paths: 500,
      max_iterations: 40,
      tolerance_pv: 1e-4,
    })
    .calibrationValidationTolerancePv(0.5)
    .cashflowDfs([
      [0.0, 1.0],
      [1.0, 0.96],
      [5.0, 0.8],
    ]);
  same(JSON.parse(calibrated.toJson()), merton.calibrated_config, 'calibrated config');
  assert.throws(
    () => config.calibration({ target: { z_spread: 0.03 }, parameter: 'leverage' }),
    (error) => error.kind === 'validation'
  );
  const result = instruments.Bond.fromJson(merton.bond).priceMertonMc(config, 0.04, '2024-01-15');
  assert.equal(result.num_paths, 64);
  assert.equal(result.num_simulated_paths, 128);
  const withPaths = instruments.Bond.fromJson(merton.bond).priceMertonMc(
    config,
    0.04,
    '2024-01-15',
    {
      mode: 'sample',
      count: 3,
      seed: '42',
    }
  );
  assert.equal(withPaths.clean_price_pct, result.clean_price_pct);
  assert.equal(withPaths.expected_loss, result.expected_loss);
  assert.equal(withPaths.capture.error, null);
  assert.equal(withPaths.capture.paths.paths.length, 3);
  assert.equal(result.num_simulated_paths, withPaths.capture.paths.num_paths_total);
  assert.equal(withPaths.num_simulated_paths, result.num_simulated_paths);
  assert.equal(withPaths.capture.paths.factors.length, 3);
  const paths = withPaths.capture.paths;
  const points = paths.pointsTable();
  assert.equal(points.metadata.as_of, '2024-01-15');
  const dates = points.columns.find((c) => c.name === 'date').data.values;
  assert.deepEqual(
    dates,
    paths.paths.flatMap((p) => p.dates)
  );
  assert.ok(dates.some((d) => d === null));
  const factors = paths.cashflowsTable().columns.find((c) => c.name === 'discount_factor')
    .data.values;
  assert.ok(factors.every(Number.isFinite));
  assert.deepEqual(
    factors,
    paths.paths.flatMap((p) => p.cashflows.map((flow) => flow.discount_factor))
  );
  // The seeded sample selects three surviving PIK paths. Check the contractual
  // redemption, discount factor and path PV independently in their native units.
  const pik = pathPins.merton;
  for (const path of paths.paths) {
    assert.equal(path.dates[0], '2024-01-15');
    assert.equal(path.cashflows.length, 1);
    const [flow] = path.cashflows;
    assert.equal(flow.component, 'redemption');
    assert.equal(flow.payment_date, '2029-01-16');
    assert.equal(flow.amount.currency, 'USD');
    close(Number(flow.amount.amount), pik.redemption, TIGHT, 'PIK redemption');
    close(flow.discount_factor, pik.discount_factor, TIGHT, 'redemption discount factor');
    close(path.pv, pik.survival_pv, TIGHT, 'Merton path PV');
  }
  // Pure-PIK schedules have no periodic cash coupon accrued convention (clean_price_pct omitted).
  // No accrued interest at issue: dirty_price_pct matches the issue-date independent reference.
  assert.equal(result.clean_price_pct, undefined);
  assert.ok(Math.abs(result.dirty_price_pct - pik.clean_price_pct) < 1e-11);
  assert.ok(Math.abs(result.standard_error - pik.standard_error) < 1e-11);
  assert.ok(Math.abs(result.effective_spread_bp - pik.effective_spread_bp) < 1e-9);
  assert.ok(Math.abs(result.expected_loss - pik.expected_loss) < 1e-14);
  assert.ok(Math.abs(result.expected_shortfall_95 - pik.expected_shortfall_95) < 1e-14);
  assert.ok(Math.abs(result.path_pv_dispersion_fraction - pik.path_pv_dispersion_fraction) < 1e-14);
  assert.equal(result.path_statistics.default_rate, pik.default_rate);
  const toggleMode = { toggle: { cash_rate: 0.08, pik_rate: 0.1 } };
  const toggle = config.pikSchedule({ uniform: toggleMode }).toggleModel({
    threshold: { state_variable: 'leverage', threshold: 0.8, direction: 'above' },
  });
  const bond = instruments.Bond.fromJson(merton.bond);
  const withoutBenchmark = bond.priceMertonMc(toggle, 0.04, '2024-01-15');
  assert.equal(withoutBenchmark.expected_loss, null);
  assert.equal(withoutBenchmark.expected_shortfall_95, null);
  assert.equal(withoutBenchmark.effective_spread_bp, null);
  assert.throws(
    () => toggle.benchmarkPikSchedule({ uniform: toggleMode }),
    (error) => error.kind === 'validation'
  );
  const malformed = {
    ...JSON.parse(toggle.toJson()),
    benchmark_pik_schedule: { uniform: toggleMode },
  };
  assert.throws(
    () => instruments.MertonMcConfig.fromJson(malformed),
    (error) => error.kind === 'validation'
  );
  const benchmark = toggle.benchmarkPikSchedule('{"uniform":"cash"}');
  const elected = bond.priceMertonMc(benchmark, 0.04, '2024-01-15');
  assert.equal(elected.dirty_price_pct, withoutBenchmark.dirty_price_pct);
  assert.ok(Number.isFinite(elected.expected_shortfall_95));
  assert.throws(
    () => new instruments.MertonMcConfig(merton.model, 1.5, 12),
    (error) => error.kind === 'validation'
  );
});

test('PIK terms reject malformed alternatives and unordered steps before pricing', () => {
  const invalid = (error) => error.kind === 'validation';
  assert.throws(() => instruments.pikModeToggle(NaN, 0.1), invalid);
  assert.throws(() => instruments.pikModeSplit('1.2'), invalid);
  const unordered = [
    [1, 'pik'],
    [0.5, 'cash'],
  ];
  assert.throws(() => instruments.pikScheduleStepped(unordered), invalid);
  for (const schedule of [
    { stepped: unordered },
    { uniform: { split: { cash_fraction: '1.2' } } },
    { uniform: { toggle: { cash_rate: -0.1, pik_rate: 0.1 } } },
  ]) {
    assert.throws(() => instruments.pikScheduleModeAt(schedule, 0.75), invalid);
    assert.throws(() => instruments.pikScheduleModeAt(JSON.stringify(schedule), 0.75), invalid);
  }
  assert.throws(() => instruments.pikScheduleModeAt({ uniform: 'cash' }, NaN), invalid);
});

test('instrument data-type constructors match Python', () => {
  const data = parity.data;
  const usd = (amount) => ({ amount: String(amount), currency: 'USD' });
  same(['discrete', 'brownian_bridge'], data.barrier_crossing, 'BarrierCrossing');
  same(
    plain(['cash', 'pik', instruments.pikModeSplit('0.6'), instruments.pikModeToggle(0.08, 0.1)]),
    data.pik_mode,
    'PikMode'
  );
  same(plain({ uniform: 'pik' }), data.pik_schedule_uniform, 'uniform');
  const stepped = instruments.pikScheduleStepped([
    [0.0, 'pik'],
    [2.0, 'cash'],
  ]);
  same(plain(stepped), data.pik_schedule_stepped, 'stepped');
  same(
    plain([
      instruments.pikScheduleModeAt(stepped, 1.0),
      instruments.pikScheduleModeAt(stepped, 3.0),
    ]),
    data.pik_schedule_mode_at,
    'modeAt'
  );

  const tranche = (id, seniority, balance, coupon) =>
    instruments
      .trancheBuilder()
      .id(id)
      .seniority(seniority)
      .balance(new core.Money(balance, new core.Currency('USD')))
      .coupon({ fixed: { rate: coupon } })
      .maturity('2031-01-15')
      .build();
  const tranches = [
    tranche('A', 'senior', 72_000_000, '0.05'),
    tranche('E', 'equity', 8_000_000, '0'),
  ];
  same(plain(tranches), data.tranches, 'tranches');
  same(
    plain(instruments.trancheStructureFromBalances(tranches)),
    data.tranche_structure,
    'structure'
  );
  assert.throws(
    () => instruments.trancheBuilder().id('A').attachPct(10).build(),
    (error) => error.kind === 'validation'
  );

  const assets = [
    instruments.poolAssetFixedRateBond('B1', usd(1_000_000), 0.07, '2030-01-15', '30_360'),
    instruments.poolAssetFloatingRateLoan(
      'L1',
      usd(2_000_000),
      'USD-SOFR-3M',
      350,
      '2030-01-15',
      'act_360',
      2
    ),
  ];
  same(plain(assets), data.pool_assets, 'pool assets');
  same(plain({ ...data.pool, assets }), data.pool_with_assets, 'assets');
  same(
    plain({ ...data.pool, rep_lines: data.pool_with_rep_lines.rep_lines }),
    data.pool_with_rep_lines,
    'rep lines'
  );
  same(
    plain(
      instruments.assetPoolWithInstruments(data.pool, data.pool_with_instruments.instruments.bonds)
    ),
    data.pool_with_instruments,
    'instruments'
  );
  const withShorthandPolicies = instruments.assetPoolWithInstruments(
    data.pool,
    data.pool_with_instruments.instruments.bonds,
    null,
    null,
    'first_call',
    'first_put'
  );
  same(withShorthandPolicies.instruments.call_exercise, { policy: 'first_call' }, 'call shorthand');
  same(withShorthandPolicies.instruments.put_exercise, { policy: 'first_put' }, 'put shorthand');
  const withDefaultPolicies = instruments.assetPoolWithInstruments(data.pool, []);
  same(withDefaultPolicies.instruments.call_exercise, { policy: 'contractual' }, 'call default');
  same(withDefaultPolicies.instruments.put_exercise, { policy: 'never' }, 'put default');
  const withStructuredPolicy = instruments.assetPoolWithInstruments(
    data.pool,
    [],
    null,
    null,
    '{"policy":"refinancing_incentive","threshold_bp":50}'
  );
  same(
    withStructuredPolicy.instruments.call_exercise,
    { policy: 'refinancing_incentive', threshold_bp: 50 },
    'call structured json string'
  );
  assert.throws(() => instruments.assetPoolWithInstruments(data.pool, [], null, null, 'bogus'));
  same(
    plain({ ...data.pool, reinvestment_period: data.reinvestment_period }),
    data.pool_with_reinvestment_period,
    'reinvestment period'
  );
  same(plain(data.scenario_table.cells), data.scenario_table_cells, 'scenario cells');
  same(
    plain(instruments.assetPoolWithReserve(data.pool, usd(500_000), 0.02, usd(750_000))),
    data.pool_with_reserve,
    'reserve'
  );
  const withAccounts = instruments.assetPoolWithAccounts(data.pool, {
    collection_account: usd(125_000),
    original_balance: usd(3_000_000),
  });
  same(plain(withAccounts), data.pool_with_accounts, 'accounts');
  const partialMerged = instruments.assetPoolWithAccounts(withAccounts, {
    collection_account: null,
    excess_spread_account: usd(25_000),
  });
  same(
    partialMerged.collection_account,
    usd(125_000),
    'accounts null preserves collection_account'
  );
  same(
    partialMerged.original_balance,
    usd(3_000_000),
    'accounts omitted preserves original_balance'
  );
  same(partialMerged.excess_spread_account, usd(25_000), 'accounts updates excess_spread_account');
  same(
    plain([
      instruments.prepaymentPenaltyLockout('2026-01-15'),
      instruments.prepaymentPenaltyFixed(3.0),
      instruments.prepaymentPenaltyStepDown([
        ['2026-01-15', 3.0],
        ['2027-01-15', 1.0],
      ]),
      instruments.prepaymentPenaltyYieldMaintenance('act_365f', 0.03, null, 1.0),
    ]),
    data.prepayment_penalty,
    'PrepaymentPenalty'
  );
  const rules = instruments.coverageRulesCloStandard();
  same(plain(rules), data.coverage_rules, 'CoverageRules');
  assert.equal(instruments.coverageRulesValidate(rules), undefined);
  same(
    plain([
      instruments.amortizationEventDate('2026-01-15'),
      instruments.amortizationEventCumulativeLoss(0.05),
      instruments.amortizationEventExcessSpread(0.01),
    ]),
    data.amortization_event,
    'AmortizationEvent'
  );
  assert.throws(
    () => instruments.amortizationEventCumulativeLoss(2.0),
    (error) => error.kind === 'validation'
  );
});

test('weightingMethodMetricWeighted requires neutralize (no binding default)', () => {
  assert.throws(
    // neutralize is required, as in Rust `WeightingMethod::MetricWeighted`.
    () => composite.weightingMethodMetricWeighted('dv01', 'LEG-A', 1.0),
    (error) => error instanceof TypeError && error.kind === 'invalid_type'
  );
});

test('composite weighting and rebalance constructors match Python', () => {
  const usd = { amount: '1000000', currency: 'USD' };
  same(
    plain([
      { kind: 'fixed_quantity' },
      { kind: 'notional_weighted', gross_notional: usd },
      composite.weightingMethodMetricWeighted('dv01', 'LEG-A', 1.0, true),
      composite.weightingMethodDv01Neutral('LEG-A', 1.0),
      composite.weightingMethodDeltaNeutral('LEG-A', 2.0),
      composite.weightingMethodDurationWeighted('LEG-A', 3.0),
      composite.weightingMethodVolatilityWeighted('LEG-A', 1.0, 60, 20, 252.0),
    ]),
    parity.composite.weighting,
    'WeightingMethod'
  );
  same(
    plain([
      { kind: 'manual' },
      composite.rebalanceRuleDates(['2024-03-29', '2024-06-28']),
      composite.rebalanceRuleCalendar(
        '2024-01-31',
        { count: 1, unit: 'months' },
        'nyse',
        'modified_following',
        '2025-01-31'
      ),
    ]),
    parity.composite.rebalance,
    'RebalanceRule'
  );
  same(
    plain(composite.compositeLegSpecInstrumentDict(parity.composite.leg)),
    parity.composite.leg_instrument_dict,
    'leg instrument'
  );
  assert.throws(
    () => composite.rebalanceRuleDates(['2024-06-28', '2024-03-29']),
    (error) => error.kind === 'validation'
  );
  assert.throws(
    () => composite.compositeHistoryResultRowJson([], 0),
    (error) => error.kind === 'validation'
  );
});

test('convention registry lookups match Python', () => {
  const registry = new conventions.ConventionRegistry();
  const expected = parity.conventions;
  same(plain(registry.requireRateIndex('USD-SOFR-OIS')), expected.rate_index, 'rate index');
  same(plain(registry.resolveCds('USD', 'isda_na')), expected.cds, 'cds');
  same(plain(registry.requireSwaption('USD')), expected.swaption, 'swaption');
  same(plain(registry.requireInflationSwap('USD-CPI')), expected.inflation_swap, 'inflation swap');
  same(plain(registry.requireIrFuture('CME:SR3')), expected.ir_future, 'ir future');
  same(plain(registry.requireXccy('EUR/USD-XCCY')), expected.xccy, 'xccy');
  assert.throws(
    () => registry.requireRateIndex('NOT-AN-INDEX'),
    (error) => error.kind === 'not_found'
  );
  assert.throws(
    () => registry.resolveCds('USD', 'nope'),
    (error) => error.kind === 'validation'
  );
  registry.free();
});

test('schema accessors return the Python schema documents', () => {
  const summary = (document) => ({
    id: document.$id ?? null,
    title: document.title ?? null,
    keys: Object.keys(document).sort(),
    definitions: Object.keys(document.$defs ?? {}).sort(),
  });
  const expected = parity.schema;
  assert.deepEqual(schema.instrumentTypes(), expected.instrument_types);
  assert.deepEqual(summary(schema.get('instrument.schema.json')), expected.instrument_envelope);
  assert.deepEqual(summary(schema.get('bond.schema.json')), expected.bond);
  assert.deepEqual(summary(schema.get('valuation_result.schema.json')), expected.valuation_result);
  assert.throws(
    () => schema.get('not_a_type.schema.json'),
    (error) => error.kind === 'not_found'
  );
});

test('instrument JSON helpers validate the envelope type', () => {
  const envelope = parity.examples.Bond;
  assert.equal(instruments.validateInstrumentJson(envelope, undefined, 'bond'), envelope);
  assert.throws(
    () => instruments.validateInstrumentJson(envelope, undefined, 'term_loan'),
    (error) => error.kind === 'validation'
  );
});

test('resolved convertible delivery survives typed builder and snapshot replay', () => {
  const original = instruments.ConvertibleBond.example();
  const claim = {
    exercise_date: '2025-01-15',
    delivery_date: '2025-01-20',
    shares: 20,
    cash: { amount: '25', currency: 'USD' },
    recovery_basis: { amount: '0', currency: 'USD' },
  };
  const bond = instruments.ConvertibleBond.builder()
    .id('RESOLVED-CONVERTIBLE')
    .notional(original.notional)
    .issueDate(original.issueDate)
    .maturity(original.maturity)
    .quoteCompounding(original.quoteCompounding)
    .discountCurveId(original.discountCurveId)
    .conversion(original.conversion)
    .cashflowSpec(original.cashflowSpec)
    .spotId(original.spotId)
    .volSurfaceId(original.volSurfaceId)
    .resolvedSettlement(claim)
    .build();
  assert.deepEqual(plain(bond.resolvedSettlement), claim);
  assert.deepEqual(
    plain(instruments.ConvertibleBond.fromJson(bond.toJson()).resolvedSettlement),
    claim
  );
  assert.equal(original.resolvedSettlement, null);
  assert.throws(() => instruments.ConvertibleBond.builder().resolvedSettlement({ shares: 20 }));
});

test('commodity spot cash claim survives JSON replay without an optionality market', () => {
  const envelope = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/instruments/json_examples/commodity_spot_option.json',
        import.meta.url
      )
    )
  );
  Object.assign(envelope.instrument.spec, {
    position: 'long',
    exercise_style: 'american',
    spot_id: 'WTI-SPOT',
    exercise: { date: '2024-01-15', spot: 85, settlement_date: '2024-01-20', exercised: true },
  });
  const market = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/instruments/pricing-market.json',
        import.meta.url
      )
    )
  );
  const curve = market.curves.find((c) => c.id === 'USD-OIS');
  Object.assign(curve, {
    base: '2024-01-15',
    knot_points: [
      [0, 1],
      [1, 1],
    ],
  });
  market.curves = [curve];
  market.surfaces = [];
  market.prices = {};
  const encoded = instruments.validateInstrumentJson(JSON.stringify(envelope));
  const price = (date) =>
    instruments.priceInstrument(encoded, JSON.stringify(market), date, 'black76');
  assert.ok(Math.abs(Number(price('2024-01-15').value.amount) - 10000) < 1e-8);
  assert.equal(Number(price('2024-01-21').value.amount), 0);
});

test('structured credit recovery-only specifications are reported and fully disabled', () => {
  for (const recovery of [
    { type: 'constant', rate: 0.4 },
    {
      type: 'logistic_normal',
      center: 0.4,
      logit_scale: 0.25,
      systematic_loading: 0.4,
    },
  ]) {
    const document = JSON.parse(instruments.StructuredCredit.example().toJson());
    document.instrument.spec.stochastic_recovery_spec = recovery;
    const deal = instruments.StructuredCredit.fromJson(JSON.stringify(document));
    assert.equal(deal.isStochastic, true);
    assert.deepEqual(deal.stochasticRecoverySpec, recovery);
    let disabled = deal.disableStochastic();
    for (let i = 0; i < 2; i++) {
      assert.equal(disabled.isStochastic, false);
      assert.equal(disabled.stochasticRecoverySpec, null);
      assert.equal(disabled.stochasticPrepaySpec, null);
      assert.equal(disabled.stochasticDefaultSpec, null);
      assert.equal(disabled.correlationStructure, null);
      assert.deepEqual(disabled.recoverySpec, deal.recoverySpec);
      disabled = disabled.disableStochastic();
    }
    assert.equal(deal.isStochastic, true);
    assert.deepEqual(deal.stochasticRecoverySpec, recovery);
  }
});

test('commodity spot money currency is checked at expiry and in Monte Carlo', () => {
  const fixtures = JSON.parse(
    readFileSync(
      new URL(
        '../../../finstack-quant/valuations/tests/fixtures/valuation_binding_regressions.json',
        import.meta.url
      )
    )
  );
  // Expiry intrinsic on 1000 barrels and the independent 2000-path Python
  // single-step Schwartz-Smith reference documented in valuations_audit_regressions.
  for (const [model, asOf, expected] of [
    ['black76', '2025-06-15', 5000],
    ['monte_carlo_schwartz_smith', '2025-01-02', 9535.518853626683],
  ]) {
    const instrument = structuredClone(fixtures.commodity);
    instrument.instrument.spec.position = 'long';
    instrument.instrument.spec.mc_params = {
      params: { kappa: 1.0, sigma_x: 0.3, mu_y: 0.0, sigma_y: 0.15, rho_xy: 0.3, lambda_x: 0.0 },
      initial_short_deviation: 0.0,
      num_paths: 2000,
      seed: '42',
    };
    const market = structuredClone(fixtures.market);
    const price = () =>
      instruments.priceInstrument(JSON.stringify(instrument), JSON.stringify(market), asOf, model);
    const numeric = price().value;
    assert.ok(Math.abs(Number(numeric.amount) - expected) < 1e-8);
    market.prices['WTI-SPOT'] = { price: { amount: '80', currency: 'USD' } };
    assert.deepEqual(price().value, numeric);
    market.prices['WTI-SPOT'].price.currency = 'EUR';
    assert.throws(
      price,
      (error) =>
        error.kind === 'validation' &&
        /Currency mismatch: expected USD, got EUR/.test(error.message)
    );
  }
});

test('bondFutureBasis and ustConversionFactor match Python', () => {
  const {
    cases,
    bond: bondJson,
    delivery_month: month,
    conversion_factors: factors,
  } = parity.bond_future_basis;
  for (const { future: futureJson, market, as_of: asOf, basis } of cases) {
    const future = instruments.BondFuture.fromJson(futureJson);
    try {
      same(plain(instruments.bondFutureBasis(future, market, asOf)), basis, 'bond future basis');
    } finally {
      future.free();
    }
  }
  assert.ok(cases[0].basis.rows.every((row) => row.implied_repo !== null));
  assert.ok(cases[1].basis.rows.every((row) => row.implied_repo === null));
  const bond = instruments.Bond.fromJson(bondJson);
  try {
    for (const [code, factor] of Object.entries(factors)) {
      assert.equal(instruments.ustConversionFactor(code, bond, month), factor, code);
    }
    assert.throws(() => instruments.ustConversionFactor('TY', bond, month), { kind: 'validation' });
  } finally {
    bond.free();
  }
});

test('bondWorkoutLadder matches Python, a null yield included', () => {
  const { market, as_of: asOf, cases } = parity.bond_workout_ladder;
  for (const { bond: bondJson, ladder } of cases) {
    const bond = instruments.Bond.fromJson(bondJson);
    try {
      same(plain(instruments.bondWorkoutLadder(bond, market, asOf)), ladder, 'workout ladder');
    } finally {
      bond.free();
    }
  }
  const [premium, quoteDateCall] = cases.map((entry) => entry.ladder.rows);
  assert.deepEqual(
    premium.map((row) => [row.date, row.kind, row.is_worst]),
    [
      ['2027-01-15', 'call', true],
      ['2029-01-15', 'call', false],
      ['2031-01-15', 'call', false],
      ['2034-01-16', 'maturity', false],
    ]
  );
  assert.deepEqual(
    [quoteDateCall[0].date, quoteDateCall[0].yield_rate, quoteDateCall[0].is_worst],
    ['2025-01-17', null, true]
  );
});

test('g_spread by metric id matches Python and errors with no government curve named', () => {
  const {
    market,
    as_of: asOf,
    bond,
    own_curve_bond: ownCurve,
    plain_bond: plainBond,
    ...expected
  } = parity.g_spread;
  const metric = (json, id) => {
    const instrument = instruments.Bond.fromJson(json);
    try {
      return metricOf(instrument, market, asOf, id);
    } finally {
      instrument.free();
    }
  };
  close(metric(bond, 'g_spread'), expected.g_spread, TIGHT, 'g_spread');
  close(metric(ownCurve, 'g_spread'), expected.g_spread_over_own_curve, TIGHT, 'over own curve');
  close(metric(ownCurve, 'i_spread'), expected.i_spread, TIGHT, 'i_spread');
  assert.ok(Math.abs(metric(ownCurve, 'g_spread') - metric(ownCurve, 'i_spread')) < 1e-4);
  assert.throws(
    () => metric(plainBond, 'g_spread'),
    (e) => e.kind === 'validation' && e.message.includes('government_curve_id')
  );
  const [metadata] = instruments.metricMetadata(['g_spread']);
  assert.equal(metadata.unit, 'decimal');
});

test('recovery01 and jump_to_default match Python and error off a hazard curve', () => {
  const { market, as_of: asOf, cases, not_hazard_priced: plainBond } = parity.default_risk;
  for (const [name, expected] of Object.entries(cases)) {
    const instrument = instruments[name].fromJson(expected.json);
    try {
      for (const id of ['recovery01', 'jump_to_default']) {
        close(metricOf(instrument, market, asOf, id), expected[id], TIGHT, `${name} ${id}`);
      }
    } finally {
      instrument.free();
    }
  }
  const bond = instruments.Bond.fromJson(plainBond);
  try {
    for (const id of ['recovery01', 'jump_to_default']) {
      assert.throws(
        () => metricOf(bond, market, asOf, id),
        (e) => e.kind === 'validation' && e.message.includes('requires hazard pricing')
      );
    }
  } finally {
    bond.free();
  }
  const ids = ['recovery01', 'jump_to_default', 'default_payout'];
  const units = instruments.metricMetadata(ids).map((m) => m.unit);
  assert.deepEqual(units, ['currency', 'currency', 'currency']);
});

test('a CDS index keys its default metrics by constituent', () => {
  // Same trade and hand calculation as test_defaults_are_keyed_by_constituent
  // in Python: with no rates and no hazard, a default pays (1 - R) of its slice
  // and saves 217 days of 100 bp premium.
  const asOf = '2025-08-15';
  const hazard = (id, recovery) => ({
    type: 'hazard',
    id,
    base: asOf,
    knot_points: [
      [1.0, 0.0],
      [10.0, 0.0],
    ],
    recovery_rate: recovery,
    issuer: null,
    seniority: null,
    currency: null,
    day_count: 'act_365f',
  });
  const market = JSON.stringify({
    schema_version: 1,
    curves: [
      {
        type: 'discount',
        id: 'USD-OIS',
        base: asOf,
        day_count: 'act_365f',
        knot_points: [
          [0.0, 1.0],
          [10.0, 1.0],
        ],
        interp_style: 'log_linear',
        extrapolation: 'extend',
      },
      hazard('ACME-HZD', 0.4),
      hazard('BETA-HZD', 0.7),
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
  const spec = JSON.parse(instruments.CdsIndex.example().toJson());
  const terms = spec.instrument.spec;
  Object.assign(terms.premium_leg, { start: '2025-03-20', end: '2026-03-20', coupon_bp: '100' });
  terms.pricing = 'constituents';
  terms.constituents = [
    ['ACME', 0.4, 0.25],
    ['BETA', 0.7, 0.75],
  ].map(([name, recovery, weight]) => ({
    credit: { reference_entity: name, recovery_rate: recovery, credit_curve_id: `${name}-HZD` },
    weight,
  }));
  const missing = instruments.CdsIndex.fromJson(JSON.stringify(spec));
  try {
    assert.throws(() => missing.price(market, asOf), /requires dated settlement state/);
  } finally {
    missing.free();
  }
  terms.settlement = { as_of: asOf, events: [], earned: [] };
  const index = instruments.CdsIndex.fromJson(JSON.stringify(spec));
  try {
    const { measures } = index.price(market, asOf, null, ['default_payout', 'jump_to_default']);
    for (const [key, expected] of Object.entries({
      'default_payout::ACME': 1_500_000,
      'default_payout::BETA': 2_250_000,
      default_payout: 1_875_000,
      'jump_to_default::ACME': 1_515_069.4444444445,
      'jump_to_default::BETA': 2_295_208.3333333335,
      jump_to_default: 1_905_138.888888889,
    })) {
      close(measures[key], expected, 1e-12, key);
    }
  } finally {
    index.free();
  }
});

test('CdsOption preserves a confirmed exercise outcome', () => {
  const state = { status: 'expired' };
  const trade = instruments.CdsOption.example().toBuilder().outcome(state).build();
  try {
    same(plain(trade.outcome), state, 'confirmed exercise outcome');
    same(JSON.parse(trade.toJson()).instrument.spec.outcome, state, 'outcome wire');
  } finally {
    trade.free();
  }
});

test('CdsIndex preserves confirmed cash state at the valuation close', () => {
  const state = { as_of: '2025-08-15', events: [], earned: [] };
  const trade = instruments.CdsIndex.example()
    .toBuilder()
    .indexFactor(0.8)
    .settlement(state)
    .build();
  try {
    same(plain(trade.settlement), state, 'confirmed settlement');
    same(JSON.parse(trade.toJson()).instrument.spec.settlement, state, 'settlement wire');
  } finally {
    trade.free();
  }
});

test('computeQuotes matches Python, a null field included, and rejects a kind the bond lacks', () => {
  const { market, as_of: asOf, cases, rejected } = parity.compute_quotes;
  for (const { bond: bondJson, quote_input: quoteInput, quotes } of cases) {
    const bond = instruments.Bond.fromJson(bondJson);
    try {
      same(plain(instruments.computeQuotes(bond, market, asOf, quoteInput)), quotes, 'quote set');
      // The same quote as JSON text.
      same(
        plain(instruments.computeQuotes(bond, market, asOf, JSON.stringify(quoteInput))),
        quotes,
        'quote set from text'
      );
    } finally {
      bond.free();
    }
  }
  const [bullet, , , , frn] = cases.map((entry) => entry.quotes);
  assert.equal(bullet.discount_margin, null);
  assert.equal(bullet.clean_price_pct, 98.5);
  assert.equal(frn.asw_market, null);
  assert.equal(frn.japanese_simple_yield, null);

  const bond = instruments.Bond.fromJson(rejected.bond);
  try {
    assert.throws(
      () => instruments.computeQuotes(bond, market, asOf, rejected.quote_input),
      (error) =>
        error.name === 'FinstackError' &&
        error.kind === 'validation' &&
        error.message.includes('requires a floating-rate bond')
    );
    for (const strict of [{ yield: 0.05 }, { ytm: 0.05, ytw: 0.05 }]) {
      assert.throws(
        () => instruments.computeQuotes(bond, market, asOf, strict),
        (error) => error.kind === 'validation'
      );
    }
  } finally {
    bond.free();
  }
});

test('convertibleSpotLadder matches Python with explicit spots', () => {
  const { market, as_of: asOf, bond: bondJson, spots, supplied } = parity.convertible_spot_ladder;
  const bond = instruments.ConvertibleBond.fromJson(bondJson);
  try {
    const ladder = instruments.convertibleSpotLadder(bond, market, asOf, spots);
    same(plain(ladder), supplied, 'supplied spots');
    assert.throws(
      () => instruments.convertibleSpotLadder(bond, market, asOf, []),
      (error) => error.kind === 'validation'
    );
    assert.deepEqual(instruments.convertibleSpotLadder(bond, market, asOf, spots, 'tree'), ladder);
    const model = 'tsiveriotis_fernandes';
    const [tf] = instruments.convertibleSpotLadder(
      bond,
      market,
      asOf,
      [ladder.market_spot],
      model
    ).rows;
    const result = bond.price(market, asOf, model, ['delta', 'bond_floor']);
    assert.notEqual(tf.price, ladder.rows.find((row) => row.is_market_spot).price);
    close(tf.price, Number(result.value.amount), TIGHT, 'TF price');
    close(tf.delta, result.measures.delta, TIGHT, 'TF delta');
    close(tf.bond_floor, result.measures.bond_floor, TIGHT, 'TF floor');
    assert.throws(
      () => instruments.convertibleSpotLadder(bond, market, asOf, spots, 'hull_white_1f'),
      (error) => error.kind === 'validation' && error.message.includes(model)
    );
    assert.throws(
      () => instruments.convertibleSpotLadder(bond, market, asOf, [0]),
      (error) => error.kind === 'validation'
    );
  } finally {
    bond.free();
  }
  assert.deepEqual(
    supplied.rows.map((row) => [row.spot, row.parity, row.regime]),
    [
      [50, 0.5, 'busted'],
      [100, 1, 'balanced'],
      [300, 3, 'equity_sensitive'],
    ]
  );
});

test('500 bp asset swap matches the independent quote under both projection clocks', () => {
  // QuantLib US Settlement Following, 2024-01-16 settlement, flat 4% ACT/365F.
  // Offline Decimal per 100 face: 34.67735615286060 coupon PV, 0.01167582417582418
  // accrued, 41.61058065291316 PV of the 500 bp ACT/360 quarterly leg.
  const clean = 93.60491589586475;
  const fixture = parity.compute_quotes;
  const bondJson = JSON.parse(fixture.cases[0].bond);
  const spec = bondJson.instrument.spec;
  spec.instrument_pricing_overrides ??= {};
  spec.instrument_pricing_overrides.model_config ??= {};
  Object.assign(spec.instrument_pricing_overrides.model_config, {
    asw_forward_curve_id: 'PROJECTION',
    asw_index_id: 'USD-SOFR-3M',
  });
  const bond = instruments.Bond.fromJson(JSON.stringify(bondJson));
  try {
    for (const clock of ['act_360', 'act_365f']) {
      const market = JSON.parse(fixture.market);
      const forward = structuredClone(market.curves.find((curve) => curve.type === 'forward'));
      Object.assign(forward, {
        id: 'PROJECTION',
        day_count: clock,
        knot_points: [
          [0, 1],
          [1, 1],
        ],
      });
      market.curves.push(forward);
      const snapshot = JSON.stringify(market);
      const px = instruments.computeQuotes(bond, snapshot, fixture.as_of, {
        asw_market: 0.05,
      }).clean_price_pct;
      const spread = instruments.computeQuotes(bond, snapshot, fixture.as_of, {
        clean_price_pct: clean,
      }).asw_market;
      assert.ok(Math.abs(px - clean) < 1e-10);
      assert.ok(Math.abs(spread - 0.05) < 1e-10);
    }
  } finally {
    bond.free();
  }
});
