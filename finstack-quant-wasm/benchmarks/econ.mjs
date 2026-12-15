#!/usr/bin/env node
// Run one case per process to isolate the WASM memory high-water mark.
// Match the synthetic designs in finstack-quant/econ/benches/econ.rs.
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
  if (!replay) {
    spec.decisions = spec.decisions.filter((d) => d.id === '2025-09-30');
    spec.targets = spec.targets.filter((t) => ['fcf', 'ebitda_margin'].includes(t.name));
    spec.simulation.replications = 49;
  }
  return {
    inputBytes: Buffer.byteLength(JSON.stringify(spec)),
    operation: () => econ.forecast(spec),
    validate({ rows, schedule, decisions }) {
      assert.equal(decisions.length, replay ? 35 : 1);
      assert.equal(rows.length, schedule.length * (spec.models.length + spec.combinations.length));
      const downside = rows.find(
        (r) =>
          r.decision === 20361 &&
          r.period === 8103 &&
          r.target === 'fcf' &&
          r.scenario === 'downside' &&
          r.point.model === 'dynamic'
      );
      assert.ok(Number.isFinite(downside.point.value));
      assert.equal(downside.distribution.successful, spec.simulation.replications);
    },
    snapshot(run) {
      return {
        decisions: run.decisions.length,
        rows: run.rows.length,
        schedules: run.schedule.length,
        failed: run.rows.filter((r) => r.point.value === null).length,
        field_bytes: Object.fromEntries(
          Object.entries(run).map(([k, v]) => [k, Buffer.byteLength(JSON.stringify(v))])
        ),
        output_bytes: Buffer.byteLength(JSON.stringify(run)),
      };
    },
  };
}

const cases = {
  quarterly_review: () => quarterly(false),
  quarterly_replay: () => quarterly(true),
  balanced_fe: () => panelCase(true, false),
  unbalanced_fe: () => panelCase(false, false),
  two_way_fe: () => panelCase(true, true),
  quantile_bootstrap: () => bootstrapCase(false),
  robust_bootstrap: () => bootstrapCase(true),
  wide_pca: widePca,
};
const name = process.argv[2];
if (process.argv.length !== 3 || !Object.hasOwn(cases, name)) {
  throw new Error(`Usage: node benchmarks/econ.mjs ${Object.keys(cases).join('|')}`);
}
const binary = readFileSync(new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url));
const { memory } = await init({ module_or_path: binary });
const { inputBytes, operation, validate, snapshot } = cases[name]();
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
  ...(name.startsWith('quarterly_')
    ? { json_input_bytes: inputBytes }
    : { numeric_input_bytes: inputBytes }),
  wasm_bytes_before_preflight: before,
  wasm_bytes_growth: memory.buffer.byteLength - before,
  max_rss_kib: process.resourceUsage().maxRSS,
  ...measurement,
};
process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
