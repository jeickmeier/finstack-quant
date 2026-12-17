// Run with node finstack-quant-wasm/examples/quarterly-borrower.mjs [--full].
// The browser worker imports the same study. All amounts are unscaled USD.
import init, { econ } from '../index.js';

const issuer = 'Juniper Packaging';
const q4 = 8103; // 4 * 2025 + 3
const september = 20361; // Whole days since 1970-01-01
const october = 20364;
const macroNames = ['output', 'cost', 'rate'];
const benchmarkModels = ['management', 'seasonal', 'supplied'];

function check(condition, message) {
  if (!condition) throw new Error(message);
}

function close(value, expected) {
  check(Number.isFinite(value) && Math.abs(value - expected) < 1e-6, `${value} vs ${expected}`);
}

function visibleMacroRows(releases, maxPeriod, cutoff) {
  const latest = new Map();
  for (const r of releases) {
    if (r.entity !== 'macro' || r.period > maxPeriod || r.available > cutoff) continue;
    const col = macroNames.indexOf(r.name);
    if (col < 0) continue;
    const key = `${r.period}:${col}`;
    const prev = latest.get(key);
    if (
      !prev ||
      r.available > prev.available ||
      (r.available === prev.available && r.id > prev.id)
    ) {
      latest.set(key, r);
    }
  }
  const byPeriod = new Map();
  for (const r of latest.values()) {
    const col = macroNames.indexOf(r.name);
    const row = byPeriod.get(r.period) ?? [null, null, null];
    row[col] = r.value;
    byPeriod.set(r.period, row);
  }
  return [...byPeriod.entries()]
    .sort((a, b) => a[0] - b[0])
    .filter(([, row]) => row.every((v) => v !== null));
}

function visibleEntitySeries(releases, entity, name, maxPeriod, cutoff) {
  const latest = new Map();
  for (const r of releases) {
    if (r.entity !== entity || r.name !== name || r.period > maxPeriod || r.available > cutoff) {
      continue;
    }
    const prev = latest.get(r.period);
    if (
      !prev ||
      r.available > prev.available ||
      (r.available === prev.available && r.id > prev.id)
    ) {
      latest.set(r.period, r);
    }
  }
  return new Map([...latest.entries()].sort((a, b) => a[0] - b[0]));
}

function visibleGuidance(guidance, entity, name, period, cutoff, model) {
  let latest = null;
  for (const g of guidance) {
    if (
      g.entity !== entity ||
      g.name !== name ||
      g.period !== period ||
      g.model !== model ||
      g.available > cutoff
    ) {
      continue;
    }
    if (
      !latest ||
      g.available > latest.available ||
      (g.available === latest.available && g.id > latest.id)
    ) {
      latest = g;
    }
  }
  return latest;
}

function pathDrivers(macroHistory, path, end) {
  const k = path.names.length;
  const rows = new Map(macroHistory.filter(([p]) => p < path.first).map(([p, v]) => [p, [...v]]));
  for (let step = 0; step <= end - path.first; step++) {
    rows.set(path.first + step, path.mean.slice(step * k, (step + 1) * k));
  }
  return [...rows.entries()].sort((a, b) => a[0] - b[0]);
}

function macroFit(api, fx, dec, end) {
  const macroHistory = visibleMacroRows(fx.releases, dec.origin - 1, dec.cutoff);
  const lastMacro = macroHistory.at(-1)[0];
  const pendingFirst = lastMacro + 1 <= dec.origin ? lastMacro + 1 : dec.origin;
  const pendingEnd = fx.calendar.find((c) => c.period === dec.origin)?.period_end ?? dec.period_end;
  const bridge = api.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: fx.releases,
    monthly: fx.nowcast.monthly,
    rules: fx.nowcast.rules,
    calendar: fx.calendar,
    first: pendingFirst,
    last: dec.origin,
    period_end: pendingEnd,
    cutoff: dec.cutoff,
    previous_cutoff: dec.previous_cutoff ?? null,
    min_history: fx.nowcast.min_history,
    min_errors: fx.nowcast.min_errors,
  });
  const history = macroHistory.filter(([p]) => p < pendingFirst);
  const hasInitial =
    pendingFirst <= dec.origin &&
    bridge.covariance !== null &&
    bridge.means.every((v) => v !== null);
  const initial = hasInitial
    ? { mean: bridge.means.map(Number), covariance: bridge.covariance }
    : null;
  const varFit = api.conditionalVar({
    names: macroNames,
    history,
    initial,
    current: dec.origin,
    end,
    max_lags: fx.max_lags,
    scenarios: fx.scenarios,
  });
  return { bridge, macroHistory: history, varFit };
}

function fitArdl(api, releases, macroHistory, cutoff, dynamics) {
  const lastMacro = macroHistory.at(-1)[0];
  const fcfMap = visibleEntitySeries(releases, issuer, 'fcf', lastMacro, cutoff);
  const periods = macroHistory.map(([p]) => p);
  const x = macroHistory.map(([, row]) => row);
  const y = periods.map((p) => fcfMap.get(p)?.value ?? null);
  const fit = api.ardl(x, y, periods, {
    names: dynamics.names,
    orders: dynamics.orders,
    seasonal: dynamics.seasonal,
    start: null,
  });
  const history = periods.filter((p) => fcfMap.has(p)).map((p) => [p, fcfMap.get(p).value]);
  return { fit, history };
}

function buildActuals(releases, endMap) {
  return releases
    .filter((r) => r.entity === issuer && r.name === 'fcf')
    .map((r) => ({
      id: r.id,
      issuer,
      target: 'fcf',
      period: r.period,
      available: Math.max(r.available, endMap.get(r.period) ?? r.period_end),
      value: r.value,
    }));
}

function scoreBenchmarks(api, sep, fcfSeries, guidance, actuals, policy) {
  const originEnd = sep.period_end;
  const periodEnd = actuals.find((a) => a.period === q4)?.available ? 20453 : originEnd + 92;
  const schedule = [
    {
      id: `q4-${sep.id}`,
      issuer,
      cohort: issuer,
      target: 'fcf',
      unit: 'USD',
      origin: sep.origin,
      origin_end: originEnd,
      period: q4,
      period_end: periodEnd,
      decision: september,
      cutoff: sep.cutoff,
      scenario: 'base',
      slot: sep.slot,
    },
  ];
  const baseRel = fcfSeries.get(q4 - 4);
  const mgmt = visibleGuidance(guidance, issuer, 'fcf', q4, sep.cutoff, 'management');
  const supp = visibleGuidance(guidance, issuer, 'fcf', q4, sep.cutoff, 'supplied');
  const points = [
    {
      schedule_id: schedule[0].id,
      model: 'management',
      issued: mgmt.available,
      value: mgmt.value,
    },
    {
      schedule_id: schedule[0].id,
      model: 'seasonal',
      issued: sep.cutoff,
      value: baseRel.value,
      base_id: baseRel.id,
      base_period: baseRel.period,
      steps: 4,
    },
    {
      schedule_id: schedule[0].id,
      model: 'supplied',
      issued: supp.available,
      value: supp.value,
    },
  ];
  const res = api.evaluateForecasts({
    as_of: 20518,
    policy,
    models: benchmarkModels,
    schedule,
    forecasts: points,
    actuals,
  });
  check(res.matched === 1, 'All three benchmarks must be scored on the same outcome');
  return {
    bias: Object.fromEntries(benchmarkModels.map((m) => [m, res.summaries[0].scores[m].bias])),
    points: Object.fromEntries(points.map((p) => [p.model, p.value])),
  };
}

export function runQuarterlyBorrower(spec, full = false, api = econ) {
  const decisions = full ? spec.decisions : spec.decisions.filter((d) => d.id >= '2023-01-01');
  const fcfTarget = spec.targets.find((t) => t.name === 'fcf');
  const replications = full ? spec.simulation.replications : 49;
  const endMap = new Map(spec.calendar.map((c) => [c.period, c.period_end]));
  const actuals = buildActuals(spec.releases, endMap);

  const sep = spec.decisions.find((d) => d.id === '2025-09-30');
  const sepEnd = sep.origin + Math.max(...sep.horizons);
  const { macroHistory: sepMacro, varFit: sepVar } = macroFit(api, spec, sep, sepEnd);
  const { fit: sepFit, history: sepHistory } = fitArdl(
    api,
    spec.releases,
    sepMacro,
    sep.cutoff,
    fcfTarget.dynamics
  );
  const sepFcfMap = visibleEntitySeries(spec.releases, issuer, 'fcf', sep.origin, sep.cutoff);
  const preDrivers = sepMacro.filter(([p]) => p < sepVar.paths[0].first);
  const k = macroNames.length;
  const varN = sepVar.paths[0].n_obs;
  const firstInnov = preDrivers.at(-1)[0] - varN + 1;
  const macroInnovations = Array.from({ length: varN }, (_, i) => [
    firstInnov + i,
    sepVar.paths[0].innovations.slice(i * k, (i + 1) * k),
  ]);

  const baseDrivers = pathDrivers(sepMacro, sepVar.paths[0], sepEnd);
  const downDrivers = pathDrivers(sepMacro, sepVar.paths[1], sepEnd);
  const predBase = api.predictArdl(sepFit, {
    history: sepHistory,
    drivers: baseDrivers,
    end: sepEnd,
  });
  const predDown = api.predictArdl(sepFit, {
    history: sepHistory,
    drivers: downDrivers,
    end: sepEnd,
  });
  const simBase = api.simulateArdl({
    fit: sepFit,
    history: sepHistory,
    drivers: preDrivers,
    path: sepVar.paths[0],
    end: sepEnd,
    macro_innovations: macroInnovations,
    simulation: { ...spec.simulation, replications, retain_draws: true },
  });
  const simDown = api.simulateArdl({
    fit: sepFit,
    history: sepHistory,
    drivers: preDrivers,
    path: sepVar.paths[1],
    end: sepEnd,
    macro_innovations: null,
    simulation: { ...spec.simulation, replications, retain_draws: true },
  });

  const q4Idx = predBase.periods.indexOf(q4);
  const baseDynamicQ4 = predBase.mean[q4Idx];
  const downDynamicQ4 = predDown.mean[q4Idx];
  const baseStepQ4 = simBase.steps[q4Idx];
  const downStepQ4 = simDown.steps[q4Idx];

  const firstScores = scoreBenchmarks(api, sep, sepFcfMap, spec.guidance, actuals, 'first');
  const latestScores = scoreBenchmarks(api, sep, sepFcfMap, spec.guidance, actuals, 'latest');
  for (const [i, model] of benchmarkModels.entries()) {
    close(firstScores.bias[model], [6e6, 8e6, 2e6][i]);
    close(latestScores.bias[model], firstScores.bias[model] + 1e6);
  }

  const combination = api.combineForecasts({
    combination: {
      models: ['dynamic', 'downside'],
      method: 'equal',
      window: 2,
      distribution: true,
    },
    history: [],
    current: [baseDynamicQ4, downDynamicQ4],
    draws: [baseStepQ4.distribution.draws, downStepQ4.distribution.draws],
    probabilities: [0.1, 0.5, 0.9],
  });

  const fcfOutlook = [
    {
      horizon: 1,
      scenario: 'base',
      model: 'dynamic',
      forecast: baseDynamicQ4,
      change_from_base: 0,
      p10: baseStepQ4.p10,
      p50: baseStepQ4.p50,
      p90: baseStepQ4.p90,
      negative_frequency: baseStepQ4.distribution.negative_frequency,
      weights: combination.fit.weights,
    },
    {
      horizon: 1,
      scenario: 'downside',
      model: 'dynamic',
      forecast: downDynamicQ4,
      change_from_base: downDynamicQ4 - baseDynamicQ4,
      p10: downStepQ4.p10,
      p50: downStepQ4.p50,
      p90: downStepQ4.p90,
      negative_frequency: downStepQ4.distribution.negative_frequency,
      weights: combination.fit.weights,
    },
    ...benchmarkModels.map((model) => ({
      horizon: 1,
      scenario: 'base',
      model,
      forecast: firstScores.points[model],
      change_from_base: null,
      p10: null,
      p50: null,
      p90: null,
      negative_frequency: null,
      weights: null,
    })),
  ];

  const q4Updates = [];
  for (const dec of decisions.filter((d) => d.decision >= september)) {
    if (dec.decision === september) {
      q4Updates.push({ decision: dec.decision, value: baseDynamicQ4, reason: null });
      continue;
    }
    const { macroHistory, varFit } = macroFit(api, spec, dec, q4);
    const { fit, history } = fitArdl(
      api,
      spec.releases,
      macroHistory,
      dec.cutoff,
      fcfTarget.dynamics
    );
    const drivers = pathDrivers(macroHistory, varFit.paths[0], q4);
    const pred = api.predictArdl(fit, { history, drivers, end: q4 });
    q4Updates.push({
      decision: dec.decision,
      value: pred.mean[pred.periods.indexOf(q4)],
      reason: null,
    });
  }

  const sepMgmt = firstScores.points.management;
  const oct = spec.decisions.find((d) => d.decision === october);
  const octMgmt = visibleGuidance(spec.guidance, issuer, 'fcf', q4, oct.cutoff, 'management').value;
  const update = api.explainForecast({
    target: 'Juniper Packaging FCF (USD)',
    period: q4,
    decision: september,
    components: [{ model: 'management', weight: 1, forecast: sepMgmt }],
    update: {
      decision: october,
      components: [{ model: 'management', weight: 1, forecast: octMgmt, assumptions: octMgmt }],
    },
  });
  close(update.update.assumptions, -2_000_000);

  const [firstActual, latestActual] = actuals
    .filter((a) => a.period === q4)
    .sort((a, b) => a.available - b.available);
  const actualOutcome = {
    first: firstActual.value,
    first_day: firstActual.available,
    latest: latestActual.value,
    latest_day: latestActual.available,
  };
  const miss = api.explainForecast({
    target: 'Juniper Packaging FCF (USD)',
    period: q4,
    decision: september,
    components: [
      { model: 'management', weight: 0.8, forecast: sepMgmt },
      { model: 'supplied', weight: 0.2, forecast: firstScores.points.supplied },
    ],
    actual: actualOutcome,
  });
  close(miss.forecast, 9_200_000);
  close(miss.error.first_error, 5_200_000);
  close(miss.error.latest_error, 6_200_000);

  const realizedRows = visibleMacroRows(spec.releases, q4, 20500)
    .filter(([p]) => p > sepHistory.at(-1)[0] && p <= q4)
    .map(([, row]) => row);
  const dynamicMiss = api.explainForecast({
    target: 'Juniper Packaging FCF (USD)',
    period: q4,
    decision: september,
    actual: actualOutcome,
    components: [
      {
        model: 'dynamic',
        weight: 1,
        forecast: baseDynamicQ4,
        projection: {
          fit: sepFit,
          initial: {
            last_period: sepHistory.at(-1)[0],
            history: sepHistory.map(([, v]) => v),
            drivers: baseDrivers.filter(([p]) => p <= q4).map(([, row]) => row),
          },
          realized: realizedRows,
        },
      },
    ],
  });
  close(
    dynamicMiss.error.driver_error + dynamicMiss.error.residual_error + dynamicMiss.error.revision,
    dynamicMiss.error.latest_error
  );

  return {
    issuer,
    decisions: decisions.length,
    paths: sepVar.paths.map(({ name, names, first, mean }) => ({ name, names, first, mean })),
    fcf_outlook_usd: fcfOutlook,
    q4_fcf_updates: q4Updates,
    first_errors_usd: firstScores.bias,
    revised_errors_usd: latestScores.bias,
    combined_q4_usd: combination.point,
    guidance_change: update.update.change,
    prescribed_weights: miss,
    dynamic_miss: dynamicMiss,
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
