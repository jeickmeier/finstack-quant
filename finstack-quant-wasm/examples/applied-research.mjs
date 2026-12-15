// Three synthetic studies, shared with the Rust and Python examples. Their
// small samples illustrate alignment and estimation, with no claim of
// forecast superiority on a real portfolio.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';

const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
const fixture = new URL(
  '../../finstack-quant/econ/examples/applied_research.json',
  import.meta.url
);
const study = JSON.parse(readFileSync(fixture, 'utf8'));

function close(actual, expected) {
  assert.ok(
    Number.isFinite(actual) && Math.abs(actual - expected) < 1e-6,
    `${actual} vs ${expected}`
  );
}

// Synthetic quarter-end decisions use inputs from the prior day. Each
// realized outcome is immediately observable at the next quarter end.
function compare(target, unit, scenario, paths, outcomes) {
  const ends = study.quarter_ends;
  assert.equal(ends.length, outcomes.length + 1);
  const schedule = [];
  const forecasts = [];
  const issuer = 'Synthetic holdout';
  const actuals = outcomes.map((value, i) => {
    const decision = ends[i];
    const origin = i + 1;
    const period = i + 2;
    const id = `${target}-${origin}`;
    schedule.push({
      id,
      issuer,
      target,
      unit,
      origin,
      origin_end: decision,
      period,
      period_end: ends[i + 1],
      decision,
      cutoff: decision - 1,
      slot: 'close',
      scenario,
      cohort: 'holdout',
    });
    for (const [model, path] of Object.entries(paths)) {
      assert.equal(path.length, outcomes.length);
      forecasts.push({
        schedule_id: id,
        model,
        issued: decision - 1,
        value: path[i],
        base_period: origin - 1,
        base_id: `${target}-release-${origin - 1}`,
        steps: 2,
      });
    }
    return {
      id: `${target}-release-${period}`,
      issuer,
      target,
      period,
      available: ends[i + 1],
      value,
    };
  });
  // Two pre-holdout releases establish timing and never enter the scored outcomes.
  const bases = [ends[0] - 90, ends[0]].map((available, period) => ({
    id: `${target}-release-${period}`,
    issuer,
    target,
    period,
    available,
    value: 0,
  }));
  const result = econ.evaluateForecasts({
    as_of: ends.at(-1),
    frequency: 'quarterly',
    policy: 'first',
    models: Object.keys(paths),
    schedule,
    forecasts,
    actuals: [...bases, ...actuals],
  });
  assert.equal(result.matched, outcomes.length);
  assert.equal(result.summaries[0].tested_depth, 2);
  return result.summaries[0];
}

function credit(c) {
  const fit = econ.logit(c.signals, c.downgrades, c.logit);
  const probabilities = econ.predictLogit(fit, c.new_signals, c.logit.names);
  const base = econ.evaluateEvents(c.incumbent).overall;
  assert.equal(probabilities.length, c.incumbent.rows.length);
  const rows = c.incumbent.rows.map((row, i) => ({ ...row, probability: probabilities[i] }));
  const logit = econ.evaluateEvents({ ...c.incumbent, rows }).overall;
  // The fourth issuer's downgrade arrived after the March cutoff.
  assert.deepEqual([base.count, logit.count], [3, 3]);
  close(base.brier, 0.25);
  close(logit.brier, 0.0625);

  // Absorb issuer intercepts and cluster by issuer and quarter.
  const within = econ.fixedEffects(c.leverage, c.spread_bp, c.within);
  const cd = econ.panelDependence(within);
  const slope = within.fit.coefficients[0];
  close(slope, 30);
  close(within.fit.covariance[0][0], 223 / 14);
  assert.equal(cd.valid_pairs, 3);
  process.stdout.write(
    `Downgrade Brier ${logit.brier.toFixed(4)} vs ${base.brier.toFixed(4)}, ` +
      `spread ${slope.toFixed(1)} bp per leverage turn, two-way SE ${within.fit.std_errors[0].toFixed(2)}, CD ${cd.cd.toFixed(2)}\n`
  );
}

function cash(c) {
  // Resample each of the eleven firms with both of its observations.
  // This example uses 99 draws to keep the run short.
  const quantiles = econ.quantile(c.growth, c.cash_flow_m, c.quantile);
  const names = c.quantile.names;
  const forecast = econ.predictQuantile(quantiles, c.new_growth, names);
  const [downside, median] = forecast.predictions;
  assert.equal(forecast.crossings, 0);
  close(downside[0], 6);
  close(median[0], 10);
  assert.equal(quantiles.uncertainty.cluster_count, 11);
  assert.equal(quantiles.uncertainty.std_errors.length, 4);
  // Bootstrap entries follow quantile order, then coefficient order.
  process.stdout.write(
    `At −1% sales growth, cash flow ($m) P10 ${downside[0].toFixed(2)}, median ${median[0].toFixed(2)}. ` +
      `P10 slope SE ${quantiles.uncertainty.std_errors[1].toFixed(2)} per percentage point\n`
  );

  // A one-off $40m receipt influences the ordinary fit.
  const huber = econ.robust(c.growth, c.cash_flow_m, c.robust);
  assert.ok(huber.weights[10] < 0.25);
  const ordinary = econ.linear(c.growth, c.cash_flow_m, c.ols);
  const paths = {
    median,
    management: c.management_m,
    huber: econ.predictRobust(huber, c.new_growth, names),
    ols: econ.predict(ordinary, c.new_growth, names).mean,
  };
  const { scores, comparisons } = compare(
    'cash_flow',
    'USD millions',
    'supplied_growth',
    paths,
    c.actual_m
  );
  assert.equal(comparisons.length, 6);
  close(scores.median.mae, 10 / 6);
  close(comparisons[0].mean_difference, -2);
  // For the two-step forecasts, the Bartlett variance is 23/3. R gives 2*pt(-sqrt(40/23), 5).
  close(comparisons[0].p_value, 0.244419000965796);
  close(scores.management.calibration.slope, 17 / 12);
  const errors = Object.keys(paths).map((model) => `${model} ${scores[model].mae.toFixed(2)}`);
  process.stdout.write(
    `Cash flow MAE ($m) under supplied growth · ${errors.join(', ')}. Management calibration p ${scores.management.calibration.p_value.toExponential(3)}, ` +
      `median vs management DM p ${comparisons[0].p_value.toFixed(3)}\n`
  );
  const flat = econ.predictQuantile(
    quantiles,
    c.new_growth.map(() => [0]),
    names
  );
  const flatPaths = { median: flat.predictions[1], management: c.management_m };
  const sensitivity = compare('cash_flow', 'USD millions', 'flat_growth', flatPaths, c.actual_m);
  close(sensitivity.scores.median.mae, 4);
  close(sensitivity.scores.management.mae, scores.management.mae);
  process.stdout.write(
    `With flat growth the median MAE is $${sensitivity.scores.median.mae.toFixed(2)}m. Both estimates condition on assumed growth.\n`
  );
}

function portfolio(p) {
  // Fit the spread factor on training rows alone. Use consecutive pairs as
  // clusters when estimating the exposure of next period's excess return.
  const factors = econ.pca(p.changes_bp, p.pca);
  const exposure = econ.linear(factors.scores, p.next_return_bp, p.exposure);
  const projected = econ.projectPca(factors, p.new_changes_bp, p.pca.names);
  const common = econ.reconstructPca(factors, projected);
  close(common[1][0], -6);
  const forecast = econ.predict(exposure, projected, p.exposure.names);
  const paths = { pc1: forecast.mean, flat: new Float64Array(projected.length) };
  const { scores } = compare('excess_return', 'bp', 'base', paths, p.actual_bp);
  close(scores.pc1.mae, 7 / 6);
  close(scores.flat.mae, 17 / 6);
  process.stdout.write(
    `PC1 explains ${(100 * factors.explained_variance[0]).toFixed(1)}% of training variance. ` +
      `Exposure ${exposure.coefficients[1].toFixed(3)}, clustered SE ${exposure.std_errors[1].toFixed(3)}. ` +
      `Holdout MAE ${scores.pc1.mae.toFixed(2)} vs ${scores.flat.mae.toFixed(2)} bp\n`
  );
}

credit(study.credit);
cash(study.cash);
portfolio(study.portfolio);
