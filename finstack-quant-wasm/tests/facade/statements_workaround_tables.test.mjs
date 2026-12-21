import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { facade } from './statements_parity_support.mjs';

const { portfolio, statements, statements_analytics: sa } = facade;

function values(table, name) {
  return table.columns.find((column) => column.name === name).data.values;
}

function example(name) {
  const path = new URL(
    `../../../finstack-quant/statements-analytics/schemas/statements_analytics/1/${name}.schema.json`,
    import.meta.url
  );
  return JSON.parse(readFileSync(path, 'utf8')).examples[0];
}

test('mwrXirrFromPeriod solves the period a Modified Dietz return takes', () => {
  // 100 grows to 110 over 365 days with no flows: 10% a year.
  const rate = portfolio.mwrXirrFromPeriod({
    start: '2023-01-01',
    end: '2024-01-01',
    beginning_market_value: 100,
    ending_market_value: 110,
  });
  assert.ok(Math.abs(rate - 0.1) < 1e-10);
});

test('creditDownsideTable lists the three paths with their tests', () => {
  const scenario = (runId, ebitda) => ({
    run_id: runId,
    pd: 0.02,
    estate: 60,
    periods: [
      {
        date: '2026-03-31',
        debt: 400,
        ebitda,
        cash_available: 35,
        cash_due: 10,
        principal_due: 30,
        refinancing: 5,
      },
    ],
  });
  const downside = sa.creditDownside({
    obligor_id: 'A',
    as_of: '2025-12-31',
    currency: 'USD',
    leverage_limit: 5,
    facilities: [
      { facility_id: 'RCF', tranche_id: 'R1', rank: 0, drawn: 80, undrawn: 20, ccf: 0.5, lgd: 0.4 },
    ],
    base: scenario('base', 100),
    downside: scenario('down', 85),
    severe: scenario('severe', 60),
  });
  const table = sa.creditDownsideTable(downside);
  assert.deepEqual(values(table, 'path'), ['base', 'downside', 'severe']);
  // 400 / 60 is above the 5x limit; 400 / 85 is not.
  assert.deepEqual(values(table, 'breach'), [false, false, true]);
  // The boundary is 400 / 5 = 80 on every path.
  assert.deepEqual(values(table, 'ebitda_boundary'), [80, 80, 80]);
});

test('financialReviewTable and financialReviewVarianceTable tabulate quarters and plan gaps', () => {
  const review = sa.financialReview({
    issuer: 'Acme',
    currency: 'USD',
    as_of: '2025-05-01',
    observations: [
      {
        period: '2025Q1',
        period_end: '2025-03-31',
        available: '2025-04-30',
        source: '10Q-p5',
        revenue: 1000,
        ebitda: 200,
        free_cash_flow: 120,
      },
    ],
    plans: [
      {
        period: '2025Q1',
        available: '2025-01-10',
        source: 'FY25 budget',
        kind: 'budget',
        revenue: 900,
        free_cash_flow: 100,
      },
    ],
  });
  const quarters = sa.financialReviewTable(review);
  assert.deepEqual(values(quarters, 'free_cash_flow'), [120]);
  // Free cash flow 120 over EBITDA 200.
  assert.deepEqual(values(quarters, 'cash_conversion'), [0.6]);
  const gaps = sa.financialReviewVarianceTable(review);
  assert.deepEqual(values(gaps, 'comparison'), ['budget']);
  assert.deepEqual(values(gaps, 'revenue_change'), [100]);
  assert.deepEqual(values(gaps, 'free_cash_flow_change'), [20]);
  // One filed quarter cannot make a four-quarter trailing window.
  assert.deepEqual(values(quarters, 'ttm_revenue'), [null]);
  const flags = sa.financialReviewFlagsTable(review);
  assert.ok(values(flags, 'flag').includes('missing:total_assets'));
});

test('weightedImpairedEclResultTable lists every recovery scenario', () => {
  const exposure = {
    exposure_id: 'loan',
    carrying_amount_source: 'ledger',
    carrying_amount: { amount: '100', currency: 'USD' },
    reporting_date: '2025-01-01',
    effective_interest_rate: '0',
    recovery_day_count: 'act_365f',
  };
  const recovery = {
    source_id: 'workout',
    amount: { amount: '80', currency: 'USD' },
    date: '2025-01-01',
  };
  const result = sa.computeImpairedEclWeighted(exposure, [
    { id: 'base', weight: '0.7', recovery },
    { id: 'stress', weight: '0.3' },
  ]);
  const table = sa.weightedImpairedEclResultTable(result);
  assert.deepEqual(values(table, 'scenario'), ['base', 'stress']);
  assert.deepEqual(values(table, 'status'), ['measured', 'unavailable']);
  assert.deepEqual(values(table, 'weight'), [0.7, 0.3]);
});

test('dcfScenarioResultsTable gives one row per scenario of the schema example', () => {
  const table = sa.dcfScenarioResultsTable(example('dcf_scenario_results'));
  assert.deepEqual(values(table, 'scenario'), ['base', 'upside']);
  assert.deepEqual(values(table, 'currency'), ['USD', 'USD']);
});

test('suggestionsTable tabulates taxonomy suggestions', () => {
  const source = statements.sourceTableFromRows(
    'income',
    ['FY2024'],
    [
      ['Revenues, net', [1200]],
      ['Goodwill', [50]],
    ]
  );
  const rows = statements.taxonomySuggest(statements.taxonomyLoad('corporate'), source);
  const table = statements.suggestionsTable(rows);
  assert.deepEqual(values(table, 'status'), ['exact', 'none']);
  assert.deepEqual(values(table, 'to'), ['revenue', null]);
});
