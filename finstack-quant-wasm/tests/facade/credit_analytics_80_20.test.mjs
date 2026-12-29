/**
 * End-to-end WASM facade tests for the 80/20 credit-analyst upgrades across
 * statements and statements_analytics.
 */

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { INPUTS } from './statements_parity_support.mjs';
import init, { core, covenants, statements, statements_analytics as sa } from '../../index.js';

await init({
  module_or_path: readFileSync(new URL('../../pkg/finstack_quant_wasm_bg.wasm', import.meta.url)),
});

const usd = (amount) => ({ amount: String(amount), currency: 'USD' });
const eur = (amount) => ({ amount: String(amount), currency: 'EUR' });

function quarter(q, year = 2025, isActual = false) {
  const startMonth = (q - 1) * 3 + 1;
  const endYear = q === 4 ? year + 1 : year;
  const endMonth = q === 4 ? 1 : startMonth + 3;
  const pad = (m) => String(m).padStart(2, '0');
  return {
    id: `${year}Q${q}`,
    start: `${year}-${pad(startMonth)}-01`,
    end: `${endYear}-${pad(endMonth)}-01`,
    is_actual: isActual,
  };
}

test('normalizationConfigAddBasketCap enforces shared percentage-of-adjusted caps', () => {
  const model = {
    id: 'norm-basket',
    schema_version: 1,
    periods: { calendar: 'gregorian', periods: [quarter(1)] },
    nodes: {
      ebitda: { node_id: 'ebitda', node_type: 'value', values: { '2025Q1': 100.0 } },
    },
  };
  const evaluator = new statements.Evaluator();
  try {
    const results = evaluator.evaluate(model);
    let config = {
      target_node: 'ebitda',
      output_node: 'adj_ebitda',
      adjustments: [
        {
          id: 'syn_a',
          name: 'Syn A',
          category: 'synergies',
          value: { type: 'fixed', amounts: { '2025Q1': 20.0 } },
        },
        {
          id: 'syn_b',
          name: 'Syn B',
          category: 'synergies',
          value: { type: 'fixed', amounts: { '2025Q1': 20.0 } },
        },
      ],
    };
    config = statements.normalizationConfigAddBasketCap(config, {
      id: 'synergy_cap',
      name: '25% Reported Basket',
      selector: { type: 'categories', categories: ['synergies'] },
      cap: { type: 'reference', base_node: 'ebitda', fraction: 0.25 },
    });
    assert.equal(config.basket_caps.length, 1);

    const normalized = statements.normalize(results, config);
    const q1 = normalized[0];
    assert.ok(Math.abs(q1.final_value - 125.0) < 1e-9);
    assert.ok(Math.abs(q1.total_raw_adjustments - 40.0) < 1e-9);
    assert.ok(Math.abs(q1.total_applied_adjustments - 25.0) < 1e-9);
    assert.ok(Math.abs(q1.total_cap_haircut - 15.0) < 1e-9);
    assert.equal(q1.baskets.length, 1);
    assert.equal(q1.baskets[0].is_capped, true);
  } finally {
    evaluator.free();
  }
});

test('monteCarloEvaluateBreach counts distressed undefined-base paths and below thresholds', () => {
  const model = {
    id: 'mc-tail',
    schema_version: 1,
    periods: { calendar: 'gregorian', periods: [quarter(1, 2025, true), quarter(2, 2025, false)] },
    nodes: {
      ebitda: {
        node_id: 'ebitda',
        node_type: 'mixed',
        values: { '2025Q1': 10.0 },
        forecast: { method: 'normal', params: { mean: 0.0, std_dev: 20.0, seed: '42' } },
      },
      debt: { node_id: 'debt', node_type: 'value', values: { '2025Q1': 50.0, '2025Q2': 50.0 } },
      leverage: {
        node_id: 'leverage',
        node_type: 'calculated',
        formula_text: 'ratio(debt, ebitda)',
      },
    },
  };
  const evaluator = new statements.Evaluator();
  try {
    const mc = evaluator.evaluateMonteCarlo(model, {
      n_paths: 80,
      seed: '42',
      metrics: ['ebitda', 'leverage'],
      percentiles: [0.05, 0.5, 0.95],
      include_path_data: true,
      undefined_base_as_tail: true,
    });
    const strict = statements.monteCarloEvaluateBreach(mc, {
      metric: 'leverage',
      direction: 'above',
      threshold: 5.0,
      count_undefined_base_as_breach: true,
    });
    const lenient = statements.monteCarloEvaluateBreach(mc, {
      metric: 'leverage',
      direction: 'above',
      threshold: 5.0,
      count_undefined_base_as_breach: false,
    });
    assert.equal(strict.n_paths, 80);
    assert.ok(strict.undefined_base_paths > 0);
    assert.ok(strict.breached_paths >= lenient.breached_paths);
    assert.ok('2025Q2' in strict.by_period);
  } finally {
    evaluator.free();
  }
});

test('recoveryWaterfall and recoveryWaterfallTable allocate EV strictly by APR', () => {
  const model = structuredClone(INPUTS.capital_structure_model);
  model.source_snapshot = 'approved';
  const evaluator = new statements.Evaluator();
  try {
    const results = evaluator.evaluateWithMarket(
      model,
      JSON.stringify(INPUTS.capital_structure_market),
      INPUTS.capital_structure_as_of,
      INPUTS.capital_structure_as_of
    );
    const report = sa.recoveryWaterfall(results, model, {
      summary_config: { period: '2025Q4', ebitda_node: 'ebitda', cash_node: 'cash' },
      cases: [
        // LTM EBITDA = 460k, Cash = 150k, 1L = 500k (SR-A 400k + SR-B 100k), 2L = 420k (SUB).
        // 1.2x * 460k * 0.95 + 150k = 674.4k => 1L 100%, 2L (SUB) impaired fulcrum!
        { name: 'downside', valuation: { kind: 'ebitda_multiple', multiple: 1.2 } },
        { name: 'base', valuation: { kind: 'enterprise_value', amount: usd(1200000) } },
      ],
      admin_cost_fraction: 0.05,
      market_prices_pct: { 'SR-A': 100.0, 'SR-B': 100.0, SUB: 50.0 },
    });
    assert.deepEqual(report.cases[0].fulcrum_tranche_ids, ['SUB']);
    const table = sa.recoveryWaterfallTable(report);
    assert.equal(table.columns[0].data.values.length, 6);

    // One entity owes the first-lien bonds, its owner the subordinated bond and holds the cash.
    const owes = (entity) => ({ obligors: [{ entity, rank: 1 }] });
    const byEntity = sa.recoveryWaterfall(results, model, {
      summary_config: { period: '2025Q4', ebitda_node: 'ebitda', cash_node: 'cash' },
      group: {
        entities: [{ id: 'HoldCo' }, { id: 'OpCo', owner: 'HoldCo' }],
        claims: { 'SR-A': owes('OpCo'), 'SR-B': owes('OpCo'), SUB: owes('HoldCo') },
        cash_entity: 'HoldCo',
      },
      cases: [
        {
          name: 'downside',
          valuation: {
            kind: 'group_values',
            entities: { HoldCo: usd(60000), OpCo: usd(250000) },
          },
        },
      ],
    });
    // 250k for 400k and 100k of first-lien claims; 60k and the 150k of cash for SUB.
    assert.deepEqual(
      byEntity.cases[0].tranches.map((row) => Number(row.recovered.amount)),
      [200000, 50000, 210000]
    );
    assert.equal(byEntity.cases[0].structure.entities.length, 2);
  } finally {
    evaluator.free();
  }
});

test('computeCovenantCushions, parameterSpec helpers, custom creditAssessment, and schedule templates', () => {
  // 1. ParameterSpec helpers & forecast_path sensitivity
  const pPath = sa.parameterSpecForecastPath('revenue', 'multiplicative_pct', [-10, 10]);
  const pCurve = sa.parameterSpecCurveParallelBp('USD-SOFR-3M', 'forward', [0, 200]);
  assert.equal(sa.parameterSpecParameterKey(pPath), 'revenue@forecast');
  assert.equal(sa.parameterSpecParameterKey(pCurve), 'curve:forward:USD-SOFR-3M');

  // 2. Working capital & leveraged cash-tax schedule templates
  const builder = new statements.ModelBuilder('wasm-templates');
  try {
    builder.periods('2025..2026', null);
    builder.value('revenue', { 2025: 365.0, 2026: 730.0 });
    builder.value('cogs', { 2025: 182.5, 2026: 365.0 });
    builder.value('dso', { 2025: 40.0, 2026: 40.0 });
    builder.value('dio', { 2025: 20.0, 2026: 20.0 });
    builder.value('dpo', { 2025: 30.0, 2026: 30.0 });
    builder.value('ebit', { 2025: 100.0, 2026: 200.0 });
    builder.value('ebitda', { 2025: 100.0, 2026: 200.0 });
    builder.value('interest_expense', { 2025: 50.0, 2026: 40.0 });
    const wcNodes = sa.addWorkingCapitalSchedule(builder);
    const taxNodes = sa.addLeveragedTaxSchedule(builder, {
      ebit_node: 'ebit',
      interest_expense_node: 'interest_expense',
      ati_node: 'ebitda',
      interest_limit_fraction: 0.3,
      nol_utilization_cap_fraction: 0.8,
      statutory_tax_rate: 0.25,
      opening_nol: 50.0,
    });
    const model = builder.build();
    const evaluator = new statements.Evaluator();
    try {
      const res = evaluator.evaluate(model);
      assert.ok(Math.abs(res.cells[wcNodes.nwc_node]['2025'].value - 35.0) < 1e-9);
      assert.ok(Math.abs(res.cells[taxNodes.cash_taxes]['2025'].value - 5.0) < 1e-9);
      assert.ok(Math.abs(res.cells[taxNodes.disallowed_interest_end]['2026'].value) < 1e-9);

      const sens = sa.runSensitivity(model, {
        mode: 'diagonal',
        parameters: [pPath],
        target_metrics: ['revenue'],
      });
      assert.equal(sens.scenarios.length, 2);
      assert.ok(Math.abs(sens.scenarios[0].results.cells.revenue['2025'].value - 328.5) < 1e-9);
    } finally {
      evaluator.free();
    }
  } finally {
    builder.free();
  }

  // 3. Configurable EUR creditAssessment & exact ISO text output
  const eurModel = {
    id: 'eur-credit',
    schema_version: 1,
    meta: { currency: 'EUR' },
    periods: {
      calendar: 'gregorian',
      periods: [quarter(1), quarter(2), quarter(3), quarter(4)],
    },
    nodes: {
      ebitda: {
        node_id: 'ebitda',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'EUR' },
        values: {
          '2025Q1': eur(25000),
          '2025Q2': eur(25000),
          '2025Q3': eur(25000),
          '2025Q4': eur(25000),
        },
      },
      total_debt: {
        node_id: 'total_debt',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'EUR' },
        values: {
          '2025Q1': eur(400000),
          '2025Q2': eur(400000),
          '2025Q3': eur(400000),
          '2025Q4': eur(400000),
        },
      },
      cash: {
        node_id: 'cash',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'EUR' },
        values: {
          '2025Q1': eur(100000),
          '2025Q2': eur(100000),
          '2025Q3': eur(100000),
          '2025Q4': eur(100000),
        },
      },
      free_cash_flow: {
        node_id: 'free_cash_flow',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'EUR' },
        values: {
          '2025Q1': eur(10000),
          '2025Q2': eur(10000),
          '2025Q3': eur(10000),
          '2025Q4': eur(10000),
        },
      },
    },
  };
  const evalEur = new statements.Evaluator();
  try {
    const eurRes = evalEur.evaluate(eurModel);
    const assessment = sa.creditAssessment(eurRes, '2025Q4');
    assert.equal(assessment.currency, 'EUR');
    assert.ok(Math.abs(assessment.net_leverage - 3.0) < 1e-9);
    const text = sa.creditAssessmentToText(assessment);
    assert.ok(text.includes('EUR'));
    assert.ok(!text.includes('$'));
  } finally {
    evalEur.free();
  }

  // 4. Covenant cushions & table
  const covModel = {
    id: 'cov-wasm',
    source_snapshot: 'approved',
    schema_version: 1,
    meta: { currency: 'USD' },
    periods: { calendar: 'gregorian', periods: [quarter(1), quarter(2)] },
    nodes: {
      debt: {
        node_id: 'debt',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'USD' },
        values: { '2025Q1': usd(400), '2025Q2': usd(600) },
      },
      ebitda: {
        node_id: 'ebitda',
        node_type: 'value',
        value_type: { type: 'monetary', currency: 'USD' },
        values: { '2025Q1': usd(100), '2025Q2': usd(100) },
      },
      leverage: { node_id: 'leverage', node_type: 'calculated', formula_text: 'debt / ebitda' },
    },
  };
  const evalCov = new statements.Evaluator();
  const market = new core.MarketContext();
  const engine = covenants.CovenantEngine.fromJson(
    JSON.stringify({
      specs: [
        {
          covenant: {
            covenant_type: { kind: 'max_debt_to_ebitda', threshold: 5.0 },
            test_frequency: { count: 3, unit: 'months' },
            consequences: [],
            is_active: true,
            scope: 'maintenance',
            label: 'max_lev',
            cure_period_days: null,
          },
          metric_id: 'leverage',
          denominator_metric_id: 'ebitda',
        },
      ],
      windows: [],
    })
  );
  try {
    const covRes = evalCov.evaluateWithMarket(
      covModel,
      market.toJson(),
      '2024-12-31',
      '2024-12-31'
    );
    const assessment = sa.assessStatementCovenants(engine, covModel, covRes, {
      scope: 'maintenance',
      covenant_ids: ['max_lev'],
      periods: ['2025Q1', '2025Q2'],
      observed_through: '2024-12-31',
      bindings: {
        leverage: { node: 'leverage', unit: { kind: 'ratio' } },
        ebitda: { node: 'ebitda', unit: { kind: 'money', currency: 'USD' } },
      },
    });
    const rows = sa.computeCovenantCushions(assessment, covRes, [
      { covenant_id: 'max_lev', numerator_node: 'debt', denominator_node: 'ebitda' },
    ]);
    assert.equal(rows.length, 2);
    assert.ok(Math.abs(rows[0].ebitda_cushion_fraction - 0.2) < 1e-9);
    assert.equal(rows[1].passed, false);
    assert.ok(Math.abs(rows[1].ebitda_cushion_fraction - -0.2) < 1e-9);
    assert.equal(rows[1].denominator_cushion_amount.amount, '-20');
    assert.equal(rows[1].equity_cure_required.amount, '20');
    assert.equal(rows[1].debt_paydown_required.amount, '100');
    const table = sa.covenantCushionsTable(rows);
    assert.equal(table.columns[0].data.values.length, 2);

    // Leverage goes from 4.0x to 6.0x on debt alone, through the 5.0x maximum.
    const binding = { covenant_id: 'max_lev', numerator_node: 'debt', denominator_node: 'ebitda' };
    const side = (period) => ({ assessment, results: covRes, period });
    const bridge = sa.covenantBridge(side('2025Q1'), side('2025Q2'), binding);
    assert.deepEqual(
      [bridge.change, bridge.numerator_effect, bridge.denominator_effect, bridge.interaction],
      [2, 2, 0, 0]
    );
    assert.deepEqual([bridge.before.headroom, bridge.after.headroom], [1, -1]);
    assert.deepEqual([bridge.before.outcome, bridge.after.outcome], ['passed', 'breached']);
    assert.equal(bridge.after.numerator.amount, '600');
    for (const [before, after, terms] of [
      [side('2025Q1'), side('2025Q3'), binding],
      [side('2025Q1'), side('2025Q2'), { covenant_id: 'max_lev' }],
      [{ ...side('2025Q1'), extra: 1 }, side('2025Q2'), binding],
    ]) {
      assert.throws(() => sa.covenantBridge(before, after, terms), { kind: 'validation' });
    }
  } finally {
    engine.free();
    market.free();
    evalCov.free();
  }
});
