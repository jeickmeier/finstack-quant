// Run with node finstack-quant-wasm/examples/quarterly-borrower.mjs [--full].
// The browser worker imports the same study. All amounts are unscaled USD.
import init, { econ } from '../index.js';

const issuer = 'Juniper Packaging';
const q4 = 8103; // 4 * 2025 + 3
const september = 20361; // Whole days since 1970-01-01
const october = 20364;
const models = ['management', 'seasonal', 'supplied'];

function check(condition, message) {
  if (!condition) throw new Error(message);
}

function close(value, expected) {
  check(Number.isFinite(value) && Math.abs(value - expected) < 1e-6, `${value} vs ${expected}`);
}

// Keep the complete release history. Shorten the decision schedule and reduce
// the simulation size for an interactive demonstration.
function shortReplay(spec) {
  return {
    ...spec,
    decisions: spec.decisions.filter((d) => d.id >= '2023-01-01'),
    targets: spec.targets.filter((t) => ['fcf', 'ebitda_margin'].includes(t.name)),
    simulation: { ...spec.simulation, replications: 49 },
  };
}

function score(api, run, policy) {
  const schedule = run.schedule.filter(
    (s) =>
      s.issuer === issuer &&
      s.target === 'fcf' &&
      s.period === q4 &&
      s.decision === september &&
      s.scenario === 'base'
  );
  check(schedule.length === 1, 'Expected the September Q4 review');
  const forecasts = run.rows
    .map(({ point }) => point)
    .filter((f) => f.schedule_id === schedule[0].id && models.includes(f.model));
  const result = api.evaluateForecasts({
    as_of: 20518, // 6 March 2026, when both releases are available
    policy,
    models,
    schedule,
    forecasts,
    actuals: run.actuals,
  });
  check(result.matched === 1, 'All three forecasts must be scored on the same outcome');
  return Object.fromEntries(models.map((m) => [m, result.summaries[0].scores[m].bias]));
}

function rollingScores(api, run) {
  const names = ['management', 'seasonal', 'dynamic'];
  const schedule = run.schedule.filter(
    (s) =>
      s.issuer === issuer &&
      s.target === 'fcf' &&
      s.scenario === 'base' &&
      s.decision >= 19358 &&
      s.slot === 'close' &&
      s.period === s.origin + 1
  );
  const ids = new Set(schedule.map((s) => s.id));
  const result = api.evaluateForecasts({
    as_of: 20908, // 31 March 2027
    policy: 'first',
    models: names,
    schedule,
    forecasts: run.rows
      .map(({ point }) => point)
      .filter((p) => ids.has(p.schedule_id) && names.includes(p.model)),
    actuals: run.actuals,
  });
  return result.summaries.map(
    ({ matched, excluded, scores, tested_depth, inference_unavailable }) => ({
      matched,
      excluded,
      scores,
      tested_depth,
      inference_unavailable,
    })
  );
}

function explain(api, rows, actuals, review, releases) {
  function value(decision, model) {
    const row = rows.find(
      (r) => r.decision === decision && r.point.model === model && r.scenario === 'base'
    );
    check(Number.isFinite(row?.point.value), `Missing ${model} forecast at ${decision}`);
    return row.point.value;
  }
  const [first, latest] = actuals
    .filter((a) => a.issuer === issuer && a.target === 'fcf' && a.period === q4)
    .sort((a, b) => a.available - b.available);
  const frozen = { target: 'Juniper Packaging FCF (USD)', period: q4, decision: september };
  const actual = {
    first: first.value,
    first_day: first.available,
    latest: latest.value,
    latest_day: latest.available,
  };
  const management = value(september, 'management');
  const revised = value(october, 'management');
  const update = api.explainForecast({
    ...frozen,
    components: [{ model: 'management', weight: 1, forecast: management }],
    update: {
      decision: october,
      components: [{ model: 'management', weight: 1, forecast: revised, assumptions: revised }],
    },
  });
  close(update.assumptions, -2_000_000);

  // Prescribed weights illustrating attribution. The learned combination
  // appears independently in the forecast rows with its historical support.
  const miss = api.explainForecast({
    ...frozen,
    components: [
      { model: 'management', weight: 0.8, forecast: management },
      { model: 'supplied', weight: 0.2, forecast: value(september, 'supplied') },
    ],
    actual,
  });
  close(miss.forecast, 9_200_000);
  close(miss.first_error, 5_200_000);
  close(miss.latest_error, 6_200_000);
  // Rerun the frozen equation with the first published macro values. The
  // borrower data stay frozen on 29 September, including the Q2 cash flow.
  const fit = review.fits.find(
    (f) => f.model === 'ardl' && f.issuer === issuer && f.target === 'fcf'
  ).evidence.equation;
  const initial = rows.find(
    (r) => r.point.model === 'dynamic' && r.scenario === 'base' && r.decision === september
  ).projection;
  const prints = releases
    .filter((r) => r.entity === 'macro')
    .sort((a, b) => a.available - b.available);
  const realized = [];
  for (let t = initial.last_period + 1; t <= q4; t++) {
    realized.push(
      fit.spec.names.map((name) => prints.find((r) => r.period === t && r.name === name).value)
    );
  }
  const dynamic = api.explainForecast({
    ...frozen,
    actual,
    components: [
      {
        model: 'dynamic',
        weight: 1,
        forecast: value(september, 'dynamic'),
        projection: { fit, initial, realized },
      },
    ],
  });
  close(dynamic.driver_error + dynamic.borrower_error + dynamic.revision, dynamic.latest_error);
  return { guidance_change: update.change, prescribed_weights: miss, dynamic_miss: dynamic };
}

export function runQuarterlyBorrower(spec, full = false, api = econ) {
  const run = api.forecast(full ? spec : shortReplay(spec));
  const rows = run.rows.filter((r) => r.issuer === issuer && r.target === 'fcf' && r.period === q4);
  const first = score(api, run, 'first');
  const latest = score(api, run, 'latest');
  for (const [i, model] of models.entries()) {
    close(first[model], [6e6, 8e6, 2e6][i]);
    close(latest[model], first[model] + 1e6);
  }
  const review = run.decisions.find((d) => d.id === '2025-09-30');
  const units = new Map(spec.targets.map((t) => [t.name, t.unit]));
  const outlook = run.rows
    .filter((r) => r.issuer === issuer && r.decision === september && r.target === 'fcf')
    .map((r) => ({
      horizon: r.horizon,
      scenario: r.scenario,
      model: r.point.model,
      forecast: r.point.value,
      gap_to_guidance: r.guidance_gap,
      change_from_base: r.base_delta,
      p10: r.point.p10,
      p50: r.point.p50,
      p90: r.point.p90,
      negative_frequency: r.distribution?.negative_frequency,
      weights: r.combination?.weights,
      reason: r.point.reason,
    }));
  const peers = run.rows.find(
    (r) =>
      r.issuer === issuer &&
      r.decision === september &&
      r.target === 'ebitda_margin' &&
      r.period === q4 &&
      r.point.model === 'pooled' &&
      r.scenario === 'base'
  )?.comparison;
  return {
    issuer,
    decisions: run.decisions.length,
    fundamentals: run.rows
      .filter(
        (r) =>
          r.issuer === issuer &&
          r.decision === september &&
          r.point.model === 'dynamic' &&
          r.target !== 'fcf'
      )
      .map((r) => ({
        horizon: r.horizon,
        scenario: r.scenario,
        target: r.target,
        value: r.point.value,
        unit: units.get(r.target),
        revenue_usd: r.level,
        reason: r.point.reason,
      })),
    paths: review.paths.map(({ name, names, first, mean }) => ({ name, names, first, mean })),
    ebitda_margin_peers: peers,
    fcf_outlook_usd: outlook,
    q4_fcf_updates: rows
      .filter(
        (r) => r.point.model === 'dynamic' && r.scenario === 'base' && r.decision >= september
      )
      .map(({ decision, point }) => ({ decision, value: point.value, reason: point.reason })),
    first_errors_usd: first,
    revised_errors_usd: latest,
    one_quarter_results: rollingScores(api, run),
    ...explain(api, rows, run.actuals, review, spec.releases),
  };
}

if (import.meta.main) {
  const { readFileSync } = await import('node:fs');
  const binary = new URL('../pkg/finstack_quant_wasm_bg.wasm', import.meta.url);
  const { memory } = await init({ module_or_path: readFileSync(binary) });
  const url = new URL(
    '../../finstack-quant/econ/examples/quarterly_borrower.json',
    import.meta.url
  );
  const spec = JSON.parse(readFileSync(url, 'utf8'));
  const start = performance.now();
  const report = runQuarterlyBorrower(spec, process.argv.includes('--full'));
  const text = JSON.stringify(
    {
      elapsed_ms: performance.now() - start,
      wasm_linear_memory_bytes: memory.buffer.byteLength,
      ...report,
    },
    null,
    2
  );
  process.stdout.write(`${text}\n`);
}
