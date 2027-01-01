/** Independent linked-attribution and fixed-leg controls through the public WASM facade. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import init, { core, portfolio, valuations } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const sector = (name, wp, wb, rp, rb) => ({
  sector: name,
  portfolio_weight: wp,
  benchmark_weight: wb,
  portfolio_return: rp,
  benchmark_return: rb,
});

const period = (start, end, ...sectors) => ({
  config: {
    start,
    end,
    currency: 'USD',
    basis: {
      portfolio_series_id: 'PORT',
      benchmark_series_id: 'BENCH',
      return_policy: 'total_return',
      valuation: 'eod',
      fx: 'USD',
      fees: 'gross',
    },
  },
  sectors,
});

test('brinsonLinked attributes one fully invested sector to selection', () => {
  // Exact dyadic gross returns 45/32 and 17/16 leave 11/32 in selection.
  const report = portfolio.brinsonLinked([
    period('2025-01-01', '2025-02-01', sector('A', '1', '1', 0.125, 0.0625)),
    period('2025-02-01', '2025-03-01', sector('A', '1', '1', 0.25, 0)),
  ]);
  assert.equal(report.portfolio_return_compounded, 0.40625);
  assert.equal(report.benchmark_return_compounded, 0.0625);
  assert.equal(report.active_return_compounded, 0.34375);
  assert.ok(Math.abs(report.linked_selection - 0.34375) < 1e-14);
  assert.equal(report.linked_interaction, 0);
  assert.equal(report.linked_allocation, 0);
});

test('brinsonLinked preserves offsetting effects at equal growth', () => {
  // Cariño (1999), portfolio/src/brinson.rs. The horizon coefficient is one.
  // Period coefficients are ln(2) and 2 ln(2), with effects 1 and -1/2.
  const report = portfolio.brinsonLinked([
    period(
      '2025-01-01',
      '2025-02-01',
      sector('A', '1', '0', 1, null),
      sector('B', '0', '1', null, 0)
    ),
    period(
      '2025-02-01',
      '2025-03-01',
      sector('A', '0', '0', null, null),
      sector('B', '1', '1', -0.5, 0)
    ),
  ]);
  assert.equal(report.active_return_compounded, 0);
  assert.ok(Math.abs(report.linked_interaction - 0.6931471805599453) < 1e-14);
  assert.ok(Math.abs(report.linked_selection - -0.6931471805599453) < 1e-14);
  assert.ok(Math.abs(report.linked_allocation) < 1e-15);
});

test('brinsonLinked retains the active return after both sides round to a total loss', () => {
  // Exact dyadic growth factors 2^-106 and 2^-105 leave exactly -2^-106 active.
  const report = portfolio.brinsonLinked([
    period(
      '2025-01-01',
      '2025-02-01',
      sector('A', '1', '1', -0.9999999999999999, -0.9999999999999998)
    ),
    period(
      '2025-02-01',
      '2025-03-01',
      sector('A', '1', '1', -0.9999999999999999, -0.9999999999999999)
    ),
  ]);
  assert.equal(report.portfolio_return_compounded, -1);
  assert.equal(report.benchmark_return_compounded, -1);
  assert.equal(report.active_return_compounded, -1.232595164407831e-32);
  assert.ok(Math.abs(report.linked_selection - -1.232595164407831e-32) < 1.75e-46);
  assert.equal(report.linked_allocation, 0);
  assert.equal(report.linked_interaction, 0);
});

for (const [rp, rb] of [
  [-1, 0],
  [0, -1.5],
]) {
  test(`brinsonLinked rejects nonpositive growth for returns ${rp} and ${rb}`, () => {
    assert.throws(
      () =>
        portfolio.brinsonLinked([
          period('2025-01-01', '2025-02-01', sector('A', '1', '1', rp, rb)),
        ]),
      (error) => error.kind === 'validation' && /strictly positive growth/.test(error.message)
    );
  });
}

const swap = (quote) =>
  valuations.instruments.InflationSwap.builder()
    .id('INFL-SWAP')
    .notional(new core.Money(1_000_000_000_000_000, new core.Currency('USD')))
    .startDate('2025-01-01')
    .maturity('2026-01-01')
    .fixedRate(quote)
    .inflationIndexId('US-CPI')
    .inflationSeries({
      series_id: 'US-CPI-U',
      reference_base: 'fixture=100',
      seasonally_adjusted: false,
      currency: 'USD',
      selection: 'first',
    })
    .discountCurveId('USD-OIS')
    .dayCount(core.DayCount.act365f())
    .businessDayConvention('unadjusted')
    .side('pay')
    .lag('none')
    .interpolation('step')
    .baseCpi(100)
    .attributes({})
    .build();

// rates/src/inflation_swap/tests.rs. One ACT/365F year, unit DF and
// USD 10^15 notional give exactly one signed cent at the tiny quotes.
for (const [quote, expected] of [
  ['0.02', 20_000_000_000_000],
  ['0.00000000000000001', 0.01],
  ['-0.00000000000000001', -0.01],
]) {
  test(`InflationSwap preserves the fixed leg for quote ${quote}`, () => {
    const market = new core.MarketContext();
    market.insert(core.DiscountCurve.flat('USD-OIS', '2025-01-01', 0, 'act_365f'));
    market.insert(
      new core.InflationCurve({
        series: {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        id: 'US-CPI',
        baseDate: '2025-01-01',
        knots: [0, 100, 1, 100, 2, 100],
        dayCount: 'act_365f',
        interp: 'linear',
        extrapolation: 'flat',
      })
    );
    market.insertInflationIndex(
      new core.InflationIndex(
        'US-CPI',
        [],
        {
          series_id: 'US-CPI-U',
          reference_base: 'fixture=100',
          seasonally_adjusted: false,
          currency: 'USD',
          selection: 'first',
        },
        '2025-01-01'
      ).withExpectedReleases([
        { reference_month: '2026-01-01', expected_release: '2026-02-12', known_on: '2025-01-01' },
      ])
    );
    const result = swap(quote).price(market.toJson(), '2025-01-01', null, ['pv_fixed']);
    assert.ok(Math.abs(result.measures.pv_fixed - expected) < 1e-17);
  });
}

test('InflationSwap rejects nonpositive fixed growth', () => {
  assert.throws(
    () => swap('-1'),
    (error) =>
      error.kind === 'validation' && /fixed_rate .*must be greater than -1/.test(error.message)
  );
});
