// Replay the frozen Rust inputs for the synthetic Juniper investment study.
// After building the package run node finstack-quant-wasm/examples/investment.mjs.
// An optional argument selects a saved trace. Save it with
// cargo run -p finstack-quant-econ --example investment -- --export > target/investment-replay.json
// Without a path the script exports the Rust example in memory.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';
import { check } from './investment-check.mjs';

const root = new URL('../../', import.meta.url);
const manifest = new URL('finstack-quant/econ/tests/golden/investment_cases.json', root);
function readCalls() {
  if (process.argv[2]) return JSON.parse(readFileSync(process.argv[2], 'utf8'));
  return JSON.parse(
    execFileSync(
      'cargo',
      ['run', '--quiet', '-p', 'finstack-quant-econ', '--example', 'investment', '--', '--export'],
      { cwd: root, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }
    )
  );
}

const number = (value) => (value === null ? 'unavailable' : value.toFixed(5));
const line = (text) => process.stdout.write(`${text}\n`);

// Check coverage and dated input identities before running any estimator.
function validate(calls) {
  const error = 'Invalid investment replay';
  const design = JSON.parse(readFileSync(manifest, 'utf8'));
  assert.ok(Array.isArray(calls) && calls.length, error);
  const panel = calls[0].id?.split('/')[0];
  assert.ok(Object.hasOwn(design, panel), `${error}, unknown panel or cutoff ${panel}`);
  const pending = new Map(Object.entries(design[panel]));
  for (const { id, method, args } of calls) {
    const [prefix, ...parts] = id.split('/');
    const key = parts.join('/');
    assert.ok(
      prefix === panel && method === parts[0] && args.length === 1 && pending.has(key),
      `${error}, unexpected or duplicate case ${id}`
    );
    for (const [path, expected] of Object.entries(pending.get(key))) {
      const actual = path.split('.').reduce((value, field) => value?.[field], args[0]);
      assert.deepEqual(actual, expected, `${error}, ${id} expects ${path}`);
    }
    pending.delete(key);
  }
  assert.equal(
    pending.size,
    0,
    `${error}, missing ${pending.size} cases including ${pending.keys().next().value}`
  );
}

function report(key, result) {
  if (key === 'news/macro/output') {
    line(`Output nowcast in log growth ${number(result.current)}, news ${number(result.news)}`);
  } else if (key === 'forecast/credit/peers') {
    for (const { issuer, horizon, scenario, target, point } of result.rows) {
      if (
        issuer !== 'Juniper Packaging' ||
        horizon !== 1 ||
        scenario !== 'base' ||
        target !== 'fcf'
      )
        continue;
      const amount = point.value === null ? point.reason : `USD ${(point.value / 1e6).toFixed(2)}m`;
      line(`${issuer} next-quarter FCF (${point.model}) ${amount}`);
    }
  } else if (
    key.startsWith('facility_path/Juniper Packaging/') ||
    (key.startsWith('predict_survival/Juniper Packaging/') && key.endsWith('/borrower'))
  ) {
    const cause = key.endsWith('/borrower') ? 'default' : 'refinancing';
    const point = result.curve.find((row) => row.quarter === 4);
    const probability = point.incidence[result.causes.indexOf(cause)];
    line(`${key} 4Q ${cause} probability ${(100 * probability).toFixed(2)}%`);
  } else if (key.startsWith('model_confidence_set/')) {
    for (const group of result.groups) {
      const models = group.unavailable ?? group.retained.join(', ');
      line(`Forecast confidence set over ${group.sample.rows.length} dates — ${models}`);
    }
  } else if (key.startsWith('evaluate_signals/')) {
    for (const { study, horizon } of result.horizons) {
      const rank = study.delays[0].rank_ic;
      line(
        `${study.spec.signal} vs ${result.benchmark} over ${horizon} months, ` +
          `rank IC ${number(rank.mean)} across ${rank.n_dates} dates`
      );
    }
  } else if (key === 'event_study/filings/2025H1') {
    line(
      `Mean cumulative abnormal return across ${result.matched} filings ${number(result.mean_car)}`
    );
  }
}

function creditReport(scores) {
  for (const [key, result] of scores) {
    const [method, cohort] = key.split('/');
    const population = cohort === 'peers' ? 12 : 240;
    const grades = method === 'evaluate_migration';
    // The same verified borrower follow-up drives grades and default.
    const pending = grades
      ? scores.get(`evaluate_survival/${cohort}/borrower`).pending
      : result.pending;
    const censored = grades ? result.unavailable - pending : result.censored;
    const scored = grades ? result.scored_rows.length : result.count - censored;
    const forecast = scored + pending + censored;
    line(
      `${key} base 4Q Brier ${number(result.brier)}, eligible ${forecast}, excluded ${population - forecast}, ` +
        `forecast ${forecast}, censored ${censored}, pending ${pending}, scored ${scored}`
    );
  }
}

const calls = readCalls();
validate(calls);
const binary = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(binary)) });
const seen = new Set();
const scores = new Map();
line(
  'Synthetic Juniper research at 2025-09-29. Credit conditional on Q2 2025 survival and an open loan at the ' +
    'start of Q3 2025. Four quarters end Q2 2026. Decimal returns.'
);
for (const { id, method, args, expected } of calls) {
  const name = method.replace(/_([a-z])/g, (_, letter) => letter.toUpperCase());
  const result = econ[name](...args);
  check(result, expected, id);
  const key = id.slice(id.indexOf('/') + 1);
  if (method === 'evaluate_survival' || method === 'evaluate_migration') scores.set(key, result);
  else report(key, result);
  seen.add(method);
}
creditReport(scores);
line(`Matched ${calls.length} Rust calls across ${seen.size} Econ methods`);
