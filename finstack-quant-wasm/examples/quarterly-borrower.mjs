// Run with node finstack-quant-wasm/examples/quarterly-borrower.mjs [--full].
// The browser worker imports the same study. All amounts are unscaled USD.
import init, { econ } from '../index.js';

const issuer = 'Juniper Packaging';
const q4 = 8103; // 4 * 2025 + 3
const september = 20361; // Whole days since 1970-01-01
const october = 20364;
const asOf = 20518; // 6 March 2026, when the Q4 revision was published
const macroNames = ['output', 'cost', 'rate'];
const providers = ['management', 'supplied'];
const benchmarkModels = ['management', 'seasonal', 'supplied'];
const scoredModels = [
  'management',
  'seasonal',
  'dynamic',
  'arima',
  'quantile',
  'equal',
  'inverse_mse',
];

function check(condition, message) {
  if (!condition) throw new Error(message);
}

function close(value, expected) {
  check(Number.isFinite(value) && Math.abs(value - expected) < 1e-6, `${value} vs ${expected}`);
}

// The fixture's dated releases, read only through an information cutoff.
export function createArchive(fx, api = econ) {
  const macro = fx.releases.filter((r) => r.entity === 'macro');
  const filings = fx.releases.filter((r) => r.entity === issuer && r.name === 'fcf');
  const last = fx.calendar.at(-1).period;
  const snapshots = new Map();
  const select = (releases, entity, names, cutoff) =>
    api.releasesAsOf({ releases, entity, names, last, cutoff });
  return {
    api,
    fx,
    macro,
    filings,
    periodEnds: new Map(fx.calendar.map((c) => [c.period, c.period_end])),
    dynamics: fx.targets.find((t) => t.name === 'fcf').dynamics,
    // Quantile rows revisit earlier cutoffs, so read the archive once for each.
    at(cutoff) {
      if (!snapshots.has(cutoff)) {
        const filed = select(filings, issuer, ['fcf'], cutoff);
        const plans = select(
          fx.guidance,
          issuer,
          providers.map((p) => `fcf_${p}`),
          cutoff
        );
        snapshots.set(cutoff, {
          macro: select(macro, 'macro', macroNames, cutoff)
            .filter((r) => !r.values.includes(null))
            .map((r) => [r.period, r.values]),
          filed: new Map(filed.map((r) => [r.period, r.values[0]])),
          filingIds: new Map(filed.map((r) => [r.period, r.ids[0]])),
          plans: new Map(plans.map((r) => [r.period, r])),
        });
      }
      return snapshots.get(cutoff);
    },
  };
}

// Estimate the pending macro quarters, project the drivers and fit the borrower equation.
function review(archive, day) {
  const { api, fx } = archive;
  const { macro: history, filed } = archive.at(day.cutoff);
  const end = day.origin + Math.max(...day.horizons);
  const bridge = api.nowcast({
    entity: 'macro',
    targets: macroNames,
    releases: archive.macro,
    monthly: fx.nowcast.monthly,
    rules: fx.nowcast.rules,
    calendar: fx.calendar,
    first: history.at(-1)[0] + 1,
    last: day.origin,
    period_end: archive.periodEnds.get(day.origin),
    cutoff: day.cutoff,
    previous_cutoff: day.previous_cutoff ?? null,
    min_history: fx.nowcast.min_history,
    min_errors: fx.nowcast.min_errors,
  });
  check(bridge.covariance !== null, `No joint nowcast uncertainty: ${bridge.reason}`);
  const outlook = api.conditionalVar({
    names: macroNames,
    history,
    initial: { mean: bridge.means, covariance: bridge.covariance },
    current: day.origin,
    end,
    max_lags: fx.max_lags,
    scenarios: fx.scenarios,
  });
  const fit = api.ardl(
    history.map(([, row]) => row),
    history.map(([p]) => filed.get(p) ?? null),
    history.map(([p]) => p),
    archive.dynamics
  );
  return { history, filed: [...filed], outlook, fit, end };
}

// Project one driver path to a point forecast and simulated percentiles.
function project(api, { fit, filed, history, end }, path, simulation) {
  const drivers = api.spliceDrivers({ names: macroNames, drivers: history, path, end });
  const point = api.predictArdl(fit, { history: filed, drivers, end });
  const { steps } = api.simulateArdl({
    fit,
    history: filed,
    drivers: history,
    path,
    end,
    simulation,
  });
  return {
    drivers,
    steps: new Map(point.periods.map((p, i) => [p, { mean: point.mean[i], ...steps[i] }])),
  };
}

// Regress past outcomes on what was visible at the same point of each earlier quarter.
function directQuantile(archive, day, horizon) {
  const { api, periodEnds } = archive;
  const now = archive.at(day.cutoff);
  const offset = day.cutoff - periodEnds.get(day.origin);
  const filingLag = day.origin - [...now.filed.keys()].at(-1);
  const macroLag = day.origin - now.macro.at(-1)[0];
  const predictors = (origin) => {
    const seen = archive.at(periodEnds.get(origin) + offset);
    const filed = seen.filed.get(origin - filingLag);
    const drivers = seen.macro.find(([p]) => p === origin - macroLag);
    return filed === undefined || drivers === undefined ? null : [filed, ...drivers[1]];
  };
  const x = [];
  const y = [];
  for (const origin of periodEnds.keys()) {
    const outcome = now.filed.get(origin + horizon);
    if (origin >= day.origin || outcome === undefined) continue;
    const row = predictors(origin);
    if (row === null) continue;
    x.push(row);
    y.push(outcome);
  }
  const names = ['last_fcf', ...macroNames];
  const fit = api.quantile(x, y, { names, intercept: true, quantiles: [0.1, 0.5, 0.9] });
  const result = api.predictQuantile(fit, [predictors(day.origin)], names);
  const [p10, p50, p90] = result.predictions.map(([value]) => value);
  return result.crossings > 0 ? { value: p50, p50, crossed: true } : { value: p50, p10, p50, p90 };
}

// Return the forecast fields, or the reason why there is no forecast.
function attempt(estimate) {
  try {
    return estimate();
  } catch (error) {
    return { value: null, reason: error.message };
  }
}

function planned(plan, provider) {
  const column = providers.indexOf(provider);
  const value = plan?.values[column] ?? null;
  return value === null
    ? { value, reason: 'No guidance published by the cutoff' }
    : { value, issued: plan.available[column] };
}

// Weight the components on earlier decisions whose outcomes are visible now.
function combine(archive, day, item, combination, schedule, issued) {
  const values = (id) => combination.models.map((m) => issued.get(`${id}/${m}`).value);
  const current = values(item.id);
  const missing = combination.models.filter((_, i) => current[i] === null);
  if (missing.length > 0) {
    return { value: null, reason: `No forecast from ${missing.join(', ')}` };
  }
  const { filed } = archive.at(day.cutoff);
  const result = archive.api.combineForecasts({
    combination,
    history: schedule
      .filter(
        (s) =>
          s.decision < day.decision &&
          s.slot === item.slot &&
          s.period - s.origin === item.period - item.origin
      )
      .map((s) => ({
        decision: s.decision,
        actual: filed.get(s.period) ?? null,
        forecasts: values(s.id),
      })),
    current,
  });
  return result.point === null
    ? { value: null, reason: result.fit.reason }
    : { value: result.point };
}

// Issue every forecast at each decision, using only releases visible at its cutoff.
// `earlier` holds the decisions that supply the combination weights. An attempt
// without a forecast keeps a null value and its reason.
export function replay(archive, decisions, simulation, earlier = { schedule: [], forecasts: [] }) {
  const { api, fx } = archive;
  const schedule = [...earlier.schedule];
  const forecasts = [...earlier.forecasts];
  const issued = new Map(forecasts.map((f) => [`${f.schedule_id}/${f.model}`, f]));
  const record = (id, model, fields, day) => {
    const row = { schedule_id: id, model, issued: day.cutoff, ...fields };
    issued.set(`${id}/${model}`, row);
    forecasts.push(row);
  };
  for (const day of decisions) {
    const seen = archive.at(day.cutoff);
    const last = [...seen.filed.keys()].at(-1);
    const dynamic = attempt(() => {
      const study = review(archive, day);
      const { steps } = project(api, study, study.outlook.paths[0], simulation);
      return new Map(
        [...steps].map(([p, { mean, p10, p50, p90 }]) => [p, { value: mean, p10, p50, p90 }])
      );
    });
    const univariate = attempt(() => {
      const { forecasts: values } = api.arima([...seen.filed.values()], {
        p: 4,
        d: 0,
        q: 0,
        intercept: true,
        select_p: true,
        horizon: day.origin + Math.max(...day.horizons) - last,
      });
      return new Map(values.map((value, i) => [last + 1 + i, { value }]));
    });
    const at = (path, period) => (path instanceof Map ? path.get(period) : path);
    for (const horizon of day.horizons) {
      const period = day.origin + horizon;
      const item = {
        id: `${day.id}-h${horizon}`,
        issuer,
        cohort: issuer,
        target: 'fcf',
        unit: 'USD',
        slot: day.slot,
        scenario: 'base',
        origin: day.origin,
        origin_end: archive.periodEnds.get(day.origin),
        period,
        period_end: archive.periodEnds.get(period),
        decision: day.decision,
        cutoff: day.cutoff,
      };
      const base = (p) => ({
        base_period: p,
        base_id: seen.filingIds.get(p),
        steps: period - p,
      });
      const attempts = {
        ...Object.fromEntries(providers.map((p) => [p, planned(seen.plans.get(period), p)])),
        seasonal: seen.filed.has(period - 4)
          ? { value: seen.filed.get(period - 4), ...base(period - 4) }
          : { value: null, reason: 'No year-ago filing published by the cutoff' },
        dynamic: { ...at(dynamic, period), ...base(last) },
        arima: { ...at(univariate, period), ...base(last) },
        quantile: { ...attempt(() => directQuantile(archive, day, horizon)), ...base(last) },
      };
      for (const model of fx.models) record(item.id, model, attempts[model], day);
      for (const { name, spec } of fx.combinations) {
        record(item.id, name, combine(archive, day, item, spec, schedule, issued), day);
      }
      schedule.push(item);
    }
  }
  return { schedule, forecasts };
}

// Score the named models on their common sample of published outcomes.
export function score(archive, { schedule, forecasts }, models = scoredModels, policy = 'latest') {
  return archive.api.evaluateForecasts({
    as_of: asOf,
    policy,
    models,
    schedule,
    forecasts: forecasts.filter((f) => models.includes(f.model)),
    actuals: archive.filings.map(({ id, period, available, value }) => ({
      id,
      issuer,
      target: 'fcf',
      period,
      available,
      value,
    })),
  });
}

export function runQuarterlyBorrower(spec, full = false, api = econ) {
  const archive = createArchive(spec, api);
  const decisions = full ? spec.decisions : spec.decisions.filter((d) => d.id >= '2023-01-01');
  const simulation = full ? spec.simulation : { ...spec.simulation, replications: 49 };
  const book = replay(archive, decisions, simulation);
  const at = (id) =>
    Object.fromEntries(book.forecasts.filter((f) => f.schedule_id === id).map((f) => [f.model, f]));
  const issued = at('2025-09-30-h1');

  const benchmarks = (policy) => {
    const result = score(
      archive,
      {
        schedule: book.schedule.filter((s) => s.id === '2025-09-30-h1'),
        forecasts: Object.values(issued),
      },
      benchmarkModels,
      policy
    );
    check(result.matched === 1, 'All three benchmarks must be scored on the same outcome');
    const { scores } = result.summaries[0];
    return Object.fromEntries(benchmarkModels.map((m) => [m, scores[m].bias]));
  };
  const firstErrors = benchmarks('first');
  const latestErrors = benchmarks('latest');
  for (const [i, model] of benchmarkModels.entries()) {
    close(firstErrors[model], [6e6, 8e6, 2e6][i]);
    close(latestErrors[model], [7e6, 9e6, 3e6][i]);
  }

  // Compare the base and downside paths at the 30 September review.
  const study = review(
    archive,
    spec.decisions.find((d) => d.decision === september)
  );
  const retained = { ...simulation, retain_draws: true };
  const cases = study.outlook.paths.map((path) => ({
    path,
    ...project(api, study, path, retained),
  }));
  const [base, downside] = cases.map(({ steps }) => steps.get(q4));
  const combination = api.combineForecasts({
    combination: { models: ['base', 'downside'], method: 'equal', window: 2 },
    current: [base.mean, downside.mean],
    draws: [base.distribution.draws, downside.distribution.draws],
    probabilities: [0.1, 0.5, 0.9],
  });
  const outlook = (scenario, step) => ({
    horizon: 1,
    scenario,
    model: 'dynamic',
    forecast: step.mean,
    p10: step.p10,
    p50: step.p50,
    p90: step.p90,
    negative_frequency: step.distribution.negative_frequency,
  });

  const frozen = { target: 'Juniper Packaging FCF (USD)', period: q4, decision: september };
  const revised = at('2025-10-03-h0').management.value;
  const update = api.explainForecast({
    ...frozen,
    components: [{ model: 'management', weight: 1, forecast: issued.management.value }],
    update: {
      decision: october,
      components: [{ model: 'management', weight: 1, forecast: revised, assumptions: revised }],
    },
  });
  close(update.update.assumptions, -2_000_000);

  const [first, latest] = archive.filings
    .filter((r) => r.period === q4)
    .sort((a, b) => a.available - b.available);
  const actual = {
    first: first.value,
    first_day: first.available,
    latest: latest.value,
    latest_day: latest.available,
  };
  const miss = api.explainForecast({
    ...frozen,
    components: [
      { model: 'management', weight: 0.8, forecast: issued.management.value },
      { model: 'supplied', weight: 0.2, forecast: issued.supplied.value },
    ],
    actual,
  });
  close(miss.forecast, 9_200_000);
  close(miss.error.first_error, 5_200_000);
  close(miss.error.latest_error, 6_200_000);

  const lastFiled = study.filed.at(-1)[0];
  const dynamicMiss = api.explainForecast({
    ...frozen,
    actual,
    components: [
      {
        model: 'dynamic',
        weight: 1,
        forecast: issued.dynamic.value,
        projection: {
          fit: study.fit,
          initial: {
            last_period: lastFiled,
            history: study.filed.map(([, v]) => v),
            drivers: cases[0].drivers.filter(([p]) => p <= q4).map(([, row]) => row),
          },
          realized: archive
            .at(asOf)
            .macro.filter(([p]) => p > lastFiled && p <= q4)
            .map(([, row]) => row),
        },
      },
    ],
  });
  close(
    dynamicMiss.error.driver_error + dynamicMiss.error.residual_error + dynamicMiss.error.revision,
    dynamicMiss.error.latest_error
  );

  const targets = new Map(book.schedule.map((s) => [s.id, s]));
  return {
    issuer,
    decisions: decisions.length,
    ...book,
    scores: score(archive, book),
    paths: study.outlook.paths.map(({ name, names, first: start, mean }) => ({
      name,
      names,
      first: start,
      mean,
    })),
    fcf_outlook_usd: [outlook('base', base), outlook('downside', downside)],
    q4_fcf_updates: book.forecasts
      .filter((f) => {
        const { period, decision } = targets.get(f.schedule_id);
        return f.model === 'dynamic' && period === q4 && decision >= september;
      })
      .map((f) => ({ decision: targets.get(f.schedule_id).decision, value: f.value })),
    first_errors_usd: firstErrors,
    revised_errors_usd: latestErrors,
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
