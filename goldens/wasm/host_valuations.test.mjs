/** Goldens for prices, metrics and cashflows of single instruments, by contract feature. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { valuations } from '../../finstack-quant-wasm/index.js';
import { load, wasmModule } from './goldens.mjs';

await init({ module_or_path: wasmModule() });

const { instruments } = valuations;
const REFERENCE = load('valuations/host_valuation_references.json');
const ENGINE = new URL('../../finstack-quant/valuations/tests/', import.meta.url);

const read = (relative) => JSON.parse(readFileSync(new URL(relative, ENGINE), 'utf8'));
const inputs = (name) => read(`fixtures/production_${name}.json`);
const example = (kind) => read(`instruments/json_examples/${kind}.json`);

const price = ({ instrument, market, as_of }, model, metrics = []) =>
  instruments.priceInstrument(instrument, market, as_of, model, metrics);
const amount = (...args) => Number(price(...args).value.amount);

function near(actual, expected, tolerance, label = 'value') {
  const difference = Math.abs(actual - expected);
  assert.ok(difference <= tolerance, `${label}: ${actual} vs ${expected}`);
}

function nearAll(actual, expected, tolerance, label) {
  assert.equal(actual.length, expected.length, label);
  expected.forEach((value, i) => near(actual[i], value, tolerance, `${label} ${i}`));
}

/** Example contract with a zero-rate dollar market from 2 January 2024. */
function datedExample(kind) {
  const { market } = inputs('convertible');
  market.curves[0].base = '2024-01-02';
  market.prices['SPX-SPOT'] = { unitless: 100 };
  market.surfaces = inputs('equity').market.surfaces;
  market.surfaces[0].id = 'SPX-VOL';
  return { instrument: example(kind), market };
}

test('Hull-White unit redemption discounts through a seven-day curve turn', () => {
  const turn = REFERENCE.curve_turn;
  const maturity = turn.dates.at(-1);
  const instrument = example('callable_range_accrual');
  const market = read('instruments/pricing-market.json');
  market.curves.find(({ id }) => id === 'USD-OIS').knot_points = turn.knots;
  const { spec } = instrument.instrument;
  Object.assign(spec.range_accrual, {
    start_date: '2023-12-28',
    observation_dates: turn.dates,
    payment_date: maturity,
    coupon_rate: 0,
    notional: { amount: '100', currency: 'USD' },
  });
  spec.call_provision = {
    call_dates: [maturity],
    lockout_end: '2023-12-28',
    price_pct_of_par: 100,
  };
  spec.instrument_pricing_overrides = {
    model_config: {
      mc_paths: 64,
      mc_seed_scenario: 'curve-turn',
      hw1f_mean_reversion: 0.1,
      hw1f_sigma: 1e-6,
      hw1f_training_groups: 8,
    },
  };
  const value = amount({ instrument, market, as_of: '2023-12-28' }, 'monte_carlo_hull_white_1f');
  near(value, turn.pv, 1e-4);
});

for (const endDate of ['2024-04-02', '2025-01-02']) {
  for (const [maxPrice, minYield] of [
    [99, 0],
    [100, 0.5],
  ]) {
    test(`ineligible reinvestment conserves cash to ${endDate}: max price ${maxPrice}, min yield ${minYield}`, () => {
      const f = inputs('structured_credit');
      const { spec } = f.instrument.instrument;
      f.as_of = spec.closing_date = '2024-01-02';
      spec.first_payment_date = '2024-04-02';
      spec.loss_recognition = 'at_default';
      spec.loss_allocation = 'par_preserving';
      spec.maturity = spec.pool.assets[0].maturity = endDate;
      spec.prepayment_spec = { cpr: 0.36, curve: 'constant' };
      spec.default_spec = { cdr: 0, curve: 'constant' };
      Object.assign(spec.tranches.tranches[0], {
        seniority: 'equity',
        coupon: { fixed: { rate: '0' } },
        maturity: endDate,
      });
      spec.pool.reinvestment_period = {
        end: endDate,
        is_active: true,
        ...(maxPrice >= 100
          ? {
              assumptions: {
                spread_bp: 500,
                price_pct: 100,
                maturity_months: 60,
                forward_curve_id: null,
                all_in_floor_bp: null,
              },
            }
          : {}),
        criteria: { max_price_pct: maxPrice, min_yield: minYield },
      };
      // Without discounting, the price is the sum of the cash.
      f.market.curves[0].base = f.as_of;
      f.market.curves[0].knot_points = [
        [0, 1],
        [20, 1],
      ];
      near(amount(f, 'discounting'), REFERENCE.reinvestment.pv_by_maturity[endDate], 1e-6);
    });
  }
}

test('zero-rate bond DV01 crosses into negative rates', () => {
  const f = inputs('icma');
  const { spec } = f.instrument.instrument;
  spec.issue_date = f.market.curves[0].base = '2025-01-02';
  spec.maturity = '2026-01-02';
  spec.cashflow_spec.fixed.rate = '0';
  Object.assign(spec.cashflow_spec.fixed.schedule, {
    day_count: 'act_365f',
    grid: 'natural',
  });
  const { measures } = price({ ...f, as_of: spec.issue_date }, 'discounting', ['dv01']);
  near(measures.dv01, REFERENCE.bond.dv01, 1e-9);
});

test('ICMA mid-coupon duration and convexity', () => {
  const f = { ...inputs('icma'), as_of: '2024-05-31' };
  const { measures } = price(f, 'discounting', ['ytm', 'duration_mac', 'convexity', 'z_spread']);
  near(measures.ytm, REFERENCE.bond.ytm, 1e-10, 'ytm');
  near(measures.duration_mac, REFERENCE.bond.duration_mac, 1e-9, 'duration');
  near(measures.convexity, REFERENCE.bond.convexity, 1e-10, 'convexity');
  assert.ok(measures.z_spread > 0);
});

test('Hull-White exercise inside a coupon period', () => {
  near(amount(inputs('hw'), 'hull_white_1f'), REFERENCE.hull_white.pv, 0.01);
});

test('inflation swap reference month and annual compounding', () => {
  near(amount(inputs('inflation'), 'discounting'), REFERENCE.inflation.pv, 1e-7);
});

test('convertible clean call pays accrued interest once', () => {
  near(amount(inputs('convertible'), 'tree'), REFERENCE.convertible.exercise_pv, 1e-8);
});

test('convertible cross gamma uses the effective volatility quote', () => {
  const f = inputs('convertible');
  const { spec } = f.instrument.instrument;
  spec.call_put = null;
  spec.cashflow_spec.fixed.rate = '0';
  spec.conversion.ratio = 10;
  f.market.prices.AAPL.unitless = 90;
  const expected = REFERENCE.convertible.cross_gamma_spot_vol;
  for (const [surfaceVol, impliedVol] of [
    [0.4, null],
    [0.1, 0.4],
  ]) {
    f.market.prices['AAPL-VOL'].unitless = surfaceVol;
    if (impliedVol) {
      spec.instrument_pricing_overrides = { market_quotes: { implied_volatility: impliedVol } };
    }
    const { measures } = price(f, 'tree', ['cross_gamma_spot_vol']);
    near(measures.cross_gamma_spot_vol, expected, 1e-8);
  }
});

test('mortgage settlement, seasoned IO and roll financing', () => {
  const f = inputs('mortgage');
  const expected = REFERENCE.mortgage;
  near(amount({ ...f, instrument: f.tba }, 'discounting'), expected.tba_pv, 1e-9, 'TBA');
  near(amount({ ...f, instrument: f.cmo }, 'discounting'), expected.cmo_pv, 1e-9, 'CMO');
  const { measures } = price({ ...f, instrument: f.roll }, 'discounting', [
    'implied_financing_rate',
    'roll_specialness',
  ]);
  near(measures.implied_financing_rate, expected.implied_financing_rate, 1e-13, 'financing');
  near(measures.roll_specialness, expected.roll_specialness, 1e-9, 'specialness');
});

test('TBA delivery excludes the prior receivable and adjusts the payment date', () => {
  const f = inputs('mortgage');
  f.tba.instrument.spec.assumed_pool.issue_date = '2025-01-01';
  f.market.curves[0].knot_points = [
    [0, 1],
    [40, 0.20189651799465538],
  ];
  // March coupon pays April 27 (April 25 is Saturday). February's payment is the seller's.
  const value = amount({ ...f, instrument: f.tba }, 'discounting');
  near(value, REFERENCE.mortgage.tba_delivery_pv, 1e-9);
});

for (const [stub, expected] of Object.entries(REFERENCE.cds.pv_by_stub)) {
  test(`bespoke CDS premium with a ${stub} stub`, () => {
    const f = inputs('cds_premium');
    f.instrument.instrument.spec.premium_leg.stub = stub;
    near(amount(f, 'hazard_rate'), expected, 1e-10);
  });
}

test('callable loan outcomes and option-adjusted spread', () => {
  const expected = REFERENCE.term_loan_outcomes.measures;
  const { measures } = price(inputs('term_loan'), 'tree', Object.keys(expected));
  for (const [metric, value] of Object.entries(expected)) {
    near(measures[metric], value, 1e-8, metric);
  }
});

test('quanto range uses asset financing and the quoted volatility', () => {
  const f = inputs('quanto_range');
  near(amount(f, 'static_replication'), REFERENCE.quanto_range.pv_20, 0.02);
  f.instrument.instrument.spec.instrument_pricing_overrides = {
    market_quotes: { implied_volatility: 0.4 },
  };
  near(amount(f, 'static_replication'), REFERENCE.quanto_range.pv_40, 0.02);
});

test('fixed NDF settlement cash', () => {
  const { instrument, market } = datedExample('ndf');
  instrument.instrument.spec.observed_fixing = 7.3;
  const { flows } = instruments.instrumentCashflows(
    instrument,
    market,
    '2025-03-14',
    'discounting'
  );
  assert.equal(flows.length, 1);
  near(flows[0].amount, REFERENCE.settlements.ndf, 1e-8);
});

test('variance settlement includes the first overnight gap', () => {
  const { instrument, market } = datedExample('variance_swap');
  const official = { source: 'official', version: 'final', basis: 'raw' };
  Object.assign(instrument.instrument.spec, {
    start_date: '2025-01-06',
    maturity: '2025-01-08',
    settlement_date: '2025-01-08',
    payment: { status: 'unpaid' },
    publication: { as_of: '2025-01-08', phase: 'released', ...official },
    previous_close_date: '2025-01-03',
    realized_var_method: 'yang_zhang',
    open_series_id: 'bars',
    high_series_id: 'bars',
    low_series_id: 'bars',
    close_series_id: 'bars',
  });
  market.series = [
    {
      id: 'bars',
      authority: official,
      interpolation: 'step',
      extrapolation: 'error',
      observations: [
        ['2025-01-03', 100],
        ['2025-01-06', 110],
        ['2025-01-07', 110],
        ['2025-01-08', 110],
      ],
    },
  ];
  const value = amount({ instrument, market, as_of: '2025-01-08' }, 'discounting');
  near(value, REFERENCE.settlements.variance_swap, 1e-7);
});

test('CLO collateral, coverage and waterfall', () => {
  const f = inputs('clo');
  const expected = REFERENCE.clo;
  const result = price(f, 'discounting', ['wal']);
  near(Number(result.value.amount), expected.npv, 1e-6, 'price');
  near(result.measures.wal, expected.wal, 1e-13, 'WAL');

  const deal = instruments.StructuredCredit.fromJson(f.instrument);
  try {
    const { diagnostics, tranches } = deal.runSimulation(f.market, f.as_of);
    const periods = diagnostics.periods;
    nearAll(
      periods.map((period) => period.pool_factor),
      expected.pool_factor,
      1e-14,
      'pool factor'
    );
    nearAll(
      periods.map((period) => period.coverage_tests[0].cushion),
      expected.oc_cushion,
      1e-14,
      'OC cushion'
    );
    const { columns } = instruments.trancheCashflowsTable(tranches.A);
    const column = (name) => [...columns.find((entry) => entry.name === name).data.values];
    nearAll(column('interest'), expected.senior_interest_by_period, 1e-6, 'senior interest');
    nearAll(column('principal'), expected.senior_principal_by_period, 1e-6, 'senior principal');
    near(Number(tranches.A.total_interest.amount), expected.senior_interest, 1e-6, 'interest');
    const equity = deal.equityMetrics('E', f.market, f.as_of, 100.0);
    near(equity.moic, expected.equity_moic, 1e-14, 'equity MOIC');
    nearAll(
      equity.cash_on_cash.map(([, value]) => value),
      expected.equity_cash_on_cash,
      1e-14,
      'cash on cash'
    );
  } finally {
    deal.free();
  }
});
