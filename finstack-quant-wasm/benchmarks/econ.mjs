#!/usr/bin/env node
// Run one case per process to isolate the WASM memory high-water mark.
// Match the synthetic designs in finstack-quant/econ/benches: econ.rs and support/panels.rs.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import init, { econ } from '../index.js';
import { ccmSettings, measureCheckedBatches } from './ccm-measure.mjs';

function panelCase(balanced, twoWay) {
  const n = balanced ? 100_000 : 90_909;
  const x = new Float64Array(n * 10);
  const y = new Float64Array(n);
  const entities = [];
  const periods = [];
  for (let i = 0; i < 5_000; i++) {
    for (let t = 0; t < 20; t++) {
      if (!balanced && (i + 3 * t) % 11 === 0) continue;
      const row = entities.length;
      const phase = i * 20 + t + 1;
      entities.push(i);
      periods.push(t);
      y[row] = (i % 9) + t + Math.cos(phase * 0.25);
      for (let j = 1; j <= 10; j++) {
        const loading = Math.sin(phase * j);
        x[10 * row + j - 1] = loading;
        if (twoWay) y[row] += loading * (Math.sin((i + 1) * j) + Math.cos((t + 1) * j));
      }
    }
  }
  assert.equal(entities.length, n);
  const spec = {
    names: Array.from({ length: 10 }, (_, j) => `x${j}`),
    covariance: twoWay ? 'cr1_two_way' : 'cr1',
    level: 0.95,
    panel: { entities, periods, time_effects: true },
  };
  return {
    inputBytes: x.byteLength + y.byteLength,
    operation: () => econ.fixedEffects(x, y, spec),
    validate({ fit, panel }) {
      assert.equal(fit.n_obs, n);
      assert.equal(fit.rank, 5_000 + 20 - 1 + 10);
      assert.equal(fit.cluster_count, 5_000);
      if (twoWay) {
        assert.equal(fit.other_cluster_count, 20);
        assert.equal(fit.intersection_count, n);
        assert.equal(fit.reference_df, 19);
        assert.ok(fit.std_errors.every((value) => Number.isFinite(value) && value > 0));
      }
      assert.equal(fit.coefficients.length, 10);
      assert.ok(fit.coefficients.every(Number.isFinite));
      assert.equal(panel.singleton_rows.length, 0);
    },
    snapshot({ fit, panel }) {
      return {
        n_obs: fit.n_obs,
        rank: fit.rank,
        cluster_count: fit.cluster_count,
        other_cluster_count: fit.other_cluster_count,
        sweeps: panel.iterations,
      };
    },
  };
}

function bootstrapCase(clustered) {
  const x = new Float64Array(144 * 2);
  const y = new Float64Array(144);
  const issuers = [];
  for (let i = 0; i < y.length; i++) {
    const row = i + 1;
    const issuer = Math.floor(i / 3);
    const a = Math.sin(row * 0.29);
    const b = Math.cos(row * 0.41);
    const shock = 0.4 * Math.sin(issuer * 0.37) + 0.24 * Math.cos(row * 0.74);
    x[2 * i] = a;
    x[2 * i + 1] = b;
    y[i] = 0.9 + 0.7 * a - 0.45 * b + shock + (i % 17 === 0 ? 2 : 0);
    issuers.push(issuer);
  }
  const bootstrap = { seed: 42, replications: 99, level: 0.95 };
  const common = { names: ['growth', 'margin'], intercept: true };
  const tail = { ...common, quantiles: [0.1], bootstrap };
  const huber = {
    ...common,
    tuning: 1.345,
    tolerance: 1e-8,
    max_iterations: 100,
    bootstrap: { ...bootstrap, clusters: issuers },
  };
  return {
    inputBytes: x.byteLength + y.byteLength,
    operation: clustered ? () => econ.robust(x, y, huber) : () => econ.quantile(x, y, tail),
    validate({ n_obs, uncertainty }) {
      assert.equal(n_obs, y.length);
      assert.equal(uncertainty.replications, bootstrap.replications);
      assert.equal(uncertainty.cluster_count, clustered ? 48 : null);
      assert.equal(uncertainty.std_errors.length, 3);
      assert.ok(uncertainty.std_errors.every((value) => Number.isFinite(value) && value > 0));
    },
    snapshot({ n_obs, uncertainty }) {
      const { failed, cluster_count, replications } = uncertainty;
      return { n_obs, replications, failed, cluster_count };
    },
  };
}

function widePca() {
  const x = new Float64Array(120 * 512);
  for (let t = 1; t <= 120; t++) {
    for (let j = 1; j <= 512; j++) {
      x[(t - 1) * 512 + j - 1] =
        Math.sin(t * 0.11) * Math.sin(j * 0.37) +
        Math.cos(t * 0.22) * Math.cos(j * 0.13) +
        0.5 * Math.sin(t * 0.05) * Math.cos(j * 0.21) +
        0.2 * Math.sin(t * j * 0.52);
    }
  }
  const spec = {
    names: Array.from({ length: 512 }, (_, j) => `series${j}`),
    standardize: true,
    components: 3,
  };
  return {
    inputBytes: x.byteLength,
    operation: () => econ.pca(x, spec),
    validate(fit) {
      assert.equal(fit.n_obs, 120);
      assert.equal(fit.loadings.length, 512);
      assert.equal(fit.components, 3);
      const share = fit.explained_variance.reduce((sum, value) => sum + value, 0);
      assert.ok(share > 0.95 && share < 0.96);
    },
    snapshot({ n_obs, components, explained_variance }) {
      return { n_obs, series: spec.names.length, components, explained_variance };
    },
  };
}

function quarterly(replay) {
  const url = new URL(
    '../../finstack-quant/econ/examples/quarterly_borrower.json',
    import.meta.url
  );
  const spec = JSON.parse(readFileSync(url, 'utf8'));
  const names = ['output', 'cost', 'rate'];
  const cutoff = 20360;
  const bridgeSpec = {
    entity: 'macro',
    targets: names,
    releases: spec.releases,
    monthly: spec.nowcast.monthly,
    rules: spec.nowcast.rules,
    calendar: spec.calendar,
    first: 8102,
    last: 8102,
    period_end: 20361,
    cutoff,
    window: null,
    min_history: spec.nowcast.min_history,
    min_errors: spec.nowcast.min_errors,
  };
  const bridge = econ.nowcast(bridgeSpec);

  const macroByPeriod = new Map();
  for (const r of spec.releases) {
    if (r.entity !== 'macro' || r.period > 8101 || r.available > cutoff) continue;
    const col = names.indexOf(r.name);
    if (col < 0) continue;
    const row = macroByPeriod.get(r.period) ?? [null, null, null];
    row[col] = r.value;
    macroByPeriod.set(r.period, row);
  }
  const macroHistory = [...macroByPeriod.entries()]
    .sort((a, b) => a[0] - b[0])
    .filter(([, row]) => row.every((v) => v !== null));
  const varSpec = {
    names,
    history: macroHistory,
    initial: { mean: bridge.means, covariance: bridge.covariance },
    current: 8102,
    end: 8106,
    max_lags: spec.max_lags,
    scenarios: spec.scenarios,
  };
  const varFit = econ.conditionalVar(varSpec);

  const fcfByPeriod = new Map();
  for (const r of spec.releases) {
    if (r.entity === 'Juniper Packaging' && r.name === 'fcf' && r.available <= cutoff) {
      fcfByPeriod.set(r.period, r.value);
    }
  }
  const periods = macroHistory.map(([p]) => p);
  const x = macroHistory.map(([, row]) => row);
  const y = periods.map((p) => fcfByPeriod.get(p) ?? null);
  const ardlSpec = {
    names,
    orders: [
      { p: 1, q: 0 },
      { p: 1, q: 1 },
    ],
    seasonal: true,
  };
  const ardlFit = econ.ardl(x, y, periods, ardlSpec);
  const simSpec = {
    fit: ardlFit,
    history: [...fcfByPeriod.entries()].sort((a, b) => a[0] - b[0]),
    drivers: macroHistory.filter(([p]) => p < varFit.paths[0].first),
    path: varFit.paths[1],
    end: 8106,
    simulation: {
      seed: spec.simulation.seed,
      replications: replay ? spec.simulation.replications : 49,
      retain_draws: false,
    },
  };
  return {
    inputBytes: Buffer.byteLength(JSON.stringify(spec)),
    operation() {
      const nowcast = econ.nowcast(bridgeSpec);
      const scenarios = econ.conditionalVar({
        ...varSpec,
        initial: { mean: nowcast.means, covariance: nowcast.covariance },
      });
      const fit = econ.ardl(x, y, periods, ardlSpec);
      const sim = econ.simulateArdl({ ...simSpec, fit, path: scenarios.paths[1] });
      return { nowcast, scenarios, fit, sim };
    },
    validate({ scenarios, sim }) {
      assert.equal(scenarios.paths.length, 2);
      assert.equal(sim.steps.length, 5);
      const q4 = sim.steps[1];
      assert.ok(Number.isFinite(q4.p50));
      assert.equal(q4.distribution.successful, simSpec.simulation.replications);
    },
    snapshot(out) {
      return {
        paths: out.scenarios.paths.length,
        steps: out.sim.steps.length,
        successful: out.sim.steps[1].distribution.successful,
        field_bytes: Object.fromEntries(
          Object.entries(out).map(([k, v]) => [k, Buffer.byteLength(JSON.stringify(v))])
        ),
        output_bytes: Buffer.byteLength(JSON.stringify(out)),
      };
    },
  };
}

// Match the Criterion workloads in benches/econ/research.rs. Build
// the panel and retrieve the schema before measuring host conversion and fit.
function research(spec, estimate, validate, snapshot) {
  return {
    inputBytes: Buffer.byteLength(JSON.stringify(spec)),
    jsonInput: true,
    operation: () => estimate(spec),
    validate,
    snapshot: (result) => ({
      ...snapshot(result),
      output_bytes: Buffer.byteLength(JSON.stringify(result)),
    }),
  };
}

function example(name) {
  return econ.schema.get(`${name}_spec.schema.json`).examples[0];
}

function replicate(rows, count, key) {
  return Array.from({ length: count }, (_, i) =>
    rows.map((row) => ({ ...row, [key]: `${row[key]}-${i}` }))
  ).flat();
}

// Inputs of the crate's own tests.
function input(name) {
  const path = new URL(`../../finstack-quant/econ/tests/data/${name}.json`, import.meta.url);
  return JSON.parse(readFileSync(path, 'utf8'));
}

// Repeatable value in [-0.5, 0.5) without a serial pattern.
function noise(index) {
  const value = Math.sin(index * 12.9898) * 43758.5453;
  return value - Math.floor(value) - 0.5;
}

const draws = (row, count) => Array.from({ length: count }, (_, j) => noise(count * row + j));

// The synthetic designs of benches/econ/empirical.rs, built outside the
// measurement. Check only that the workload produced a finite result.
function synthetic(args, estimate, field) {
  return research(
    args,
    (values) => estimate(...values),
    (fit) => assert.ok(Number.isFinite(field(fit))),
    (fit) => ({ value: field(fit) })
  );
}

function linearMoments() {
  const design = { x: [], treatment: [], instruments: [], y: [], regressors: [], moments: [] };
  const panel = { entities: [], periods: [], time_effects: true };
  for (let row = 0; row < 1000; row++) {
    const entity = Math.floor(row / 10);
    const period = row % 10;
    const [control, z, w, shock] = draws(row, 4);
    const d = 0.8 * z + 0.5 * w + 0.3 * control + 0.6 * shock;
    design.x.push(control);
    design.treatment.push(d);
    design.instruments.push(z, w);
    design.y.push(2 * d - control + 0.5 * (entity % 7) + 0.1 * period + shock);
    design.regressors.push(control, d);
    design.moments.push(control, z, w);
    panel.entities.push(entity);
    panel.periods.push(period);
  }
  return { ...design, panel };
}

// Preflight one field of a registered example against its independent control.
function empirical(args, estimate, field, target, tolerance) {
  return research(
    args,
    (input) => estimate(...input),
    (fit) => {
      assert.ok(Math.abs(field(fit) - target) <= tolerance);
    },
    (fit) => ({ value: field(fit) })
  );
}

const cases = {
  long_filter() {
    const spec = example('linear_state');
    spec.y = [4, ...Array(4095).fill(0)];
    spec.observed = [true, ...Array(4095).fill(false)];
    return empirical(
      [spec],
      econ.linearStates,
      (fit) => fit.states.filtered_covariance[4095],
      1024.5,
      1e-9
    );
  },
  wide_factors() {
    const spec = example('static_factor');
    spec.x = Array.from({ length: 128 }, (_, i) => Array(64).fill(i % 2 ? 1 : -1));
    spec.names = Array.from({ length: 64 }, (_, i) => `x${i}`);
    spec.blocks[0].columns = Array.from({ length: 64 }, (_, i) => i);
    return empirical(
      [spec],
      econ.staticFactors,
      (fit) => fit.singular_values[0],
      90.50966799187809,
      1e-9
    );
  },
  linear_states() {
    return empirical(
      [example('linear_state')],
      econ.linearStates,
      (fit) => fit.states.filtered_mean[0],
      1.0,
      1e-9
    );
  },
  sarima() {
    return empirical(
      [example('sarima')],
      econ.sarima,
      (fit) => fit.forecast_variance[1],
      2.5,
      1e-9
    );
  },
  seasonal_adjustment() {
    return empirical(
      [example('seasonal')],
      econ.seasonalAdjustment,
      (fit) => fit.forecasts[0],
      20.0,
      1e-9
    );
  },
  markov_switching() {
    return empirical(
      [example('switching')],
      econ.markovSwitching,
      (fit) => fit.next[0],
      0.725,
      1e-9
    );
  },
  conditional_variance() {
    return empirical(
      [example('conditional_variance')],
      econ.conditionalVariance,
      (fit) => fit.forecasts[1],
      2.2,
      1e-9
    );
  },
  simulation_smoother() {
    return empirical(
      [example('simulation_smoother')],
      econ.simulationSmoother,
      (fit) => fit.conditional_covariance[0],
      0.5,
      1e-9
    );
  },
  mixed_var() {
    return empirical([example('mixed_var')], econ.mixedVar, (fit) => fit.monthly[5], 8.0, 1e-9);
  },
  static_factors() {
    return empirical(
      [example('static_factor')],
      econ.staticFactors,
      (fit) => fit.singular_values[0],
      3.1622776601683795,
      1e-9
    );
  },
  vintage_bridge() {
    return empirical(
      [example('vintage_bridge')],
      econ.vintageBridge,
      (fit) => fit.value,
      11.885856079404467,
      1e-9
    );
  },
  ar_spectrum() {
    return empirical(
      [example('ar_spectrum')],
      econ.arSpectrum,
      (fit) => fit.variance,
      0.375,
      1e-12
    );
  },
  ardl_bounds() {
    return empirical(
      [example('ardl_bounds')],
      econ.ardlBounds,
      (fit) => fit.long_run[0],
      1.1209689517368582,
      1e-9
    );
  },
  var_analysis() {
    return empirical(
      [example('var_analysis')],
      econ.varAnalysis,
      (fit) => fit.corrected_covariance[0],
      0.5,
      1e-12
    );
  },
  separate() {
    return empirical([example('separation')], econ.separate, (fit) => fit.impact[0][0], 1.0, 1e-9);
  },
  panel_var() {
    return empirical(
      // Same two instrument lags as reference/panel_var.R and Criterion.
      [input('panel_var_study')],
      econ.panelVar,
      (fit) => fit.covariance[0][0],
      12.315977336987542,
      1e-8
    );
  },
  forecast_accuracy() {
    return empirical(
      [example('accuracy')],
      econ.forecastAccuracy,
      (fit) => fit.evaluation.matched,
      1,
      0
    );
  },
  bubble_scan() {
    return empirical(
      [example('bubble')],
      econ.bubbleScan,
      (fit) => fit.gsadf,
      26.90552294084268,
      1e-8
    );
  },
  svec() {
    return empirical(
      [example('svec')],
      econ.svec,
      (fit) => fit.long_run[0][0],
      0.9300241688482257,
      1e-8
    );
  },
  shocks() {
    return empirical(
      [example('shock')],
      econ.shocks,
      (fit) => fit.fevd[4],
      0.9920634920634921,
      1e-10
    );
  },
  panel_iv() {
    const { x, y, treatment, instruments, panel } = linearMoments();
    const spec = {
      controls: ['x'],
      treatment: 'd',
      instruments: ['z', 'w'],
      intercept: false,
      covariance: 'cr1',
      level: 0.95,
      panel,
    };
    return synthetic(
      [x, y, treatment, instruments, spec],
      econ.iv,
      (fit) => fit.fit.coefficients[1]
    );
  },
  two_step() {
    const { regressors, y, moments } = linearMoments();
    const spec = {
      names: ['x', 'd'],
      instruments: ['x', 'z', 'w'],
      intercept: true,
      weighting: 'two_step',
    };
    return synthetic([regressors, y, moments, spec], econ.gmm, (fit) => fit.hansen_j);
  },
  grunfeld() {
    const data = input('static_panel_grunfeld');
    return empirical(
      [{ data, method: 'random', level: 0.95 }],
      econ.staticPanel,
      (fit) => fit.fit.coefficients[0],
      -57.8344149,
      5e-8
    );
  },
  pmg() {
    const rows = [];
    for (let entity = 0; entity < 20; entity++) {
      let y = 1;
      let previous = [0, 0];
      for (let period = 0; period < 40; period++) {
        const k = 3 * (40 * entity + period);
        const x = [noise(k), noise(k + 1)];
        // Adjustment speed -0.4 and long-run effects 0.75 and -0.25.
        y =
          0.2 +
          0.6 * y +
          0.2 * x[0] -
          0.06 * x[1] +
          0.1 * previous[0] -
          0.04 * previous[1] +
          0.1 * noise(k + 2);
        rows.push({ entity, period, y, x });
        previous = x;
      }
    }
    const spec = {
      names: ['x', 'z'],
      order: { p: 2, q: 2 },
      method: 'pmg',
      trend: 'constant',
      rows,
    };
    return synthetic([spec], econ.panelArdl, (fit) => fit.long_run[0]);
  },
  joint_selection() {
    const spec = {
      method: 'joint',
      names: ['xo'],
      x: [],
      y: [],
      selection_names: ['xs'],
      selection: [],
    };
    for (let row = 0; row < 1000; row++) {
      const [outcome, screen, first, second] = draws(row, 4);
      spec.x.push([outcome]);
      spec.selection.push([screen]);
      const selected = 0.2 + 1.5 * screen + first > 0;
      spec.y.push(selected ? 1 + 2 * outcome + 0.6 * first + second : null);
    }
    return synthetic([spec], econ.heckman, (fit) => fit.selected);
  },
  three_quantiles() {
    const x = [];
    const y = [];
    for (let row = 0; row < 1000; row++) {
      const [a, b, shock] = draws(row, 3);
      x.push(a, b);
      y.push(1 + 2 * a - b + (1 + a) * shock);
    }
    const spec = { names: ['x', 'z'], intercept: true, quantiles: [0.1, 0.5, 0.9] };
    return synthetic([x, y, spec], econ.quantile, (fit) => fit.objectives[1]);
  },
  automatic_rd() {
    const spec = {
      score: [],
      y: [],
      treatment: [],
      cutoff: 0,
      level: 0.95,
      degree: 2,
      kernel: 'triangular',
    };
    for (let row = 0; row < 400; row++) {
      const [position, draw, shock] = draws(row, 3);
      const treated = Number(draw + 0.5 < (position >= 0 ? 0.9 : 0.1));
      spec.score.push(4 * position);
      spec.treatment.push(treated);
      spec.y.push(position + 2 * treated + shock);
    }
    return synthetic([spec], econ.discontinuity, (fit) => fit.fit.bias_corrected);
  },
  joint_bands() {
    const panel = { entities: [], periods: [], level: 0.95 };
    const outcomes = [];
    const treated = [];
    for (let entity = 0; entity < 120; entity++) {
      for (let period = 1; period <= 8; period++) {
        const start = 3 + (entity % 4);
        const active = entity % 4 < 3 && period >= start;
        panel.entities.push(entity);
        panel.periods.push(period);
        treated.push(active);
        const effect = active ? 1 + 0.5 * (period - start) : 0;
        outcomes.push(0.1 * (entity % 10) + 0.3 * period + effect + noise(8 * entity + period));
      }
    }
    const spec = {
      panel,
      outcomes,
      treated,
      method: 'group_time',
      horizons: [-2, 0, 1, 2],
      seed: 419,
      draws: 999,
      sensitivity: { relative: 1.5, smoothness: 0.1 },
    };
    return synthetic([spec], econ.adoption, (fit) => fit.pooled);
  },
  penalized() {
    const spec = example('penalized');
    spec.splits.rows = replicate(spec.splits.rows, 30, 'entity');
    spec.x = Array(30).fill(spec.x).flat();
    spec.y = Array(30).fill(spec.y).flat();
    return research(
      spec,
      econ.penalized,
      ({ splits, selected, model }) => {
        assert.equal(splits.refit.length, 240);
        assert.equal(selected, 1);
        assert.ok(Math.abs(model.coefficients[0] - 29 / 11) < 1e-9);
      },
      ({ selected, model }) => ({ selected, coefficients: model.coefficients })
    );
  },
  event_study() {
    const url = new URL('../../finstack-quant/econ/examples/investment.json', import.meta.url);
    const { announcements } = JSON.parse(readFileSync(url, 'utf8'));
    return research(
      announcements,
      econ.eventStudy,
      ({ matched, mean_car }) => {
        assert.equal(matched, 6);
        assert.ok(Number.isFinite(mean_car));
      },
      ({ matched, mean_car }) => ({ matched, mean_car })
    );
  },
  mixed_effects() {
    const spec = example('mixed_effects');
    spec.rows = replicate(spec.rows, 120, 'issuer');
    return research(
      spec,
      econ.mixedEffects,
      ({ random }) => {
        assert.equal(random.effects.length, 240);
        assert.ok(random.issuer_variance > 0);
      },
      ({ random }) => ({ issuers: random.effects.length, issuer_variance: random.issuer_variance })
    );
  },
  competing_risks() {
    const spec = example('competing_risks');
    spec.sample.histories = replicate(spec.sample.histories, 40, 'issuer');
    return research(
      spec,
      econ.competingRisks,
      ({ counts, log_likelihood }) => {
        assert.deepEqual(counts, [200, 80, 80]);
        assert.ok(Number.isFinite(log_likelihood));
      },
      ({ counts, log_likelihood }) => ({ counts, log_likelihood })
    );
  },
  panel_projection: () =>
    research(
      example('panel_projection'),
      econ.panelProjection,
      ({ responses }) => {
        assert.equal(responses.length, 2);
        assert.ok(responses.every((row) => Number.isFinite(row.effect)));
      },
      ({ responses }) => ({ effects: responses.map((row) => row.effect) })
    ),
  dynamic_factor: () =>
    research(
      example('dynamic_factor'),
      econ.dynamicFactor,
      ({ filtered, log_likelihood }) => {
        assert.equal(filtered.length, 18);
        assert.ok(Number.isFinite(log_likelihood));
      },
      ({ iterations, log_likelihood }) => ({ iterations, log_likelihood })
    ),
  dynamic_regression() {
    const spec = example('dynamic_regression');
    spec.x = Array(60).fill(spec.x).flat();
    spec.y = Array(60).fill(spec.y).flat();
    return research(
      spec,
      econ.dynamicRegression,
      ({ predicted, variance }) => {
        assert.equal(predicted.length, 180);
        assert.ok(variance.every((v) => Number.isFinite(v) && v > 0));
      },
      ({ predicted }) => ({ periods: predicted.length, final_mean: predicted.at(-1) })
    );
  },
  // Include transfer of every posterior path in the host measurement.
  bvar: () =>
    research(
      { ...example('bvar'), draws: 256, retain_draws: true },
      econ.bvar,
      ({ forecasts, draws }) => {
        assert.equal(draws.length, 256);
        assert.equal(forecasts.length, 4);
        assert.ok(forecasts.every(Number.isFinite));
      },
      ({ unstable_draws, forecasts }) => ({ unstable_draws, forecasts })
    ),
  quarterly_review: () => quarterly(false),
  quarterly_replay: () => quarterly(true),
  balanced_fe: () => panelCase(true, false),
  unbalanced_fe: () => panelCase(false, false),
  two_way_fe: () => panelCase(true, true),
  quantile_bootstrap: () => bootstrapCase(false),
  robust_bootstrap: () => bootstrapCase(true),
  wild_cluster: () => {
    const file = new URL('../../finstack-quant/econ/tests/data/bootstrap.json', import.meta.url);
    const sample = JSON.parse(readFileSync(file, 'utf8')).find(
      (row) => row.name === 'bootstrap_scale/groups12'
    );
    const x = new Float64Array(sample.x);
    const y = new Float64Array(sample.y);
    const spec = {
      names: ['growth', 'margin'],
      intercept: true,
      term: 'growth',
      clusters: sample.clusters,
      nulls: [0],
      level: 0.95,
      restricted: true,
      weights: 'exact',
      draws: [],
    };
    return {
      inputBytes: x.byteLength + y.byteLength,
      operation: () => econ.wildCluster(x, y, spec),
      validate({ replications, exceedances, std_error }) {
        assert.equal(replications, 4096);
        assert.deepEqual(exceedances, [2]);
        assert.ok(Math.abs(std_error - 0.0936453349667582) < 2e-12);
      },
      snapshot: ({ estimate, std_error, p_values }) => ({ estimate, std_error, p_values }),
    };
  },
  wide_pca: widePca,
};
const name = process.argv[2];
if (process.argv.length !== 3 || !Object.hasOwn(cases, name)) {
  throw new Error(`Usage: node benchmarks/econ.mjs ${Object.keys(cases).join('|')}`);
}
const binary = readFileSync(new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url));
const { memory } = await init({ module_or_path: binary });
const { inputBytes, jsonInput, operation, validate, snapshot } = cases[name]();
const before = memory.buffer.byteLength;
const settings = ccmSettings(process.env);
const measurement = measureCheckedBatches({
  operation,
  validate,
  snapshot: (result) => ({ ...snapshot(result), wasm_bytes: memory.buffer.byteLength }),
  batchSize: 1,
  samples: settings.samples,
  warmupSamples: settings.warmup_samples,
});
const report = {
  domain: 'econ',
  name,
  node_version: process.version,
  platform: process.platform,
  arch: process.arch,
  wasm_sha256: createHash('sha256').update(binary).digest('hex'),
  ...(jsonInput ? { json_input_bytes: inputBytes } : { numeric_input_bytes: inputBytes }),
  wasm_bytes_before_preflight: before,
  wasm_bytes_growth: memory.buffer.byteLength - before,
  max_rss_kib: process.resourceUsage().maxRSS,
  ...measurement,
};
process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
