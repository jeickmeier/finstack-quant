// First-release controls in econ/tests/reference/vintage_bridge.R and factors.R.
export function checkVintages(econ) {
  const example = (name) => econ.schema.get(`${name}_spec.schema.json`).examples[0];
  const bridge = example('vintage_bridge');
  const { update, groups, residual } = econ.groupedNews(example('grouped_news'));
  const early = econ.vintageBridge(bridge);
  const late = econ.vintageBridge({ ...bridge, cutoff: 520 });
  const common = { issuer: 'macro', target: 'output', period: 5 };
  const evaluation = {
    models: ['bridge', 'factor'],
    policy: 'first',
    loss: 'squared',
    as_of: 600,
    actuals: [
      { ...common, id: 'first', available: 550, value: 12.5 },
      { ...common, id: 'revised', available: 600, value: 13 },
    ],
    schedule: [
      ['early', 500, 501],
      ['late', 520, 521],
    ].map(([id, cutoff, decision]) => ({
      ...common,
      id,
      cutoff,
      decision,
      slot: id,
      origin: 5,
      origin_end: 539,
      period_end: 539,
      unit: 'percent',
      scenario: 'base',
      cohort: 'all',
    })),
    forecasts: [
      { model: 'bridge', schedule_id: 'early', issued: 500, value: early.value },
      { model: 'factor', schedule_id: 'early', issued: 500, value: update.prior },
      { model: 'bridge', schedule_id: 'late', issued: 520, value: late.value },
      { model: 'factor', schedule_id: 'late', issued: 520, value: update.current },
    ],
  };
  const scored = econ.forecastAccuracy({ evaluation, season: 4 }).evaluation;
  if (
    scored.matched !== 2 ||
    early.first_month !== 0 ||
    early.month !== 17 ||
    early.cutoff !== 500 ||
    late.cutoff !== 520 ||
    late.month !== 17 ||
    early.source_ids.length !== 54 ||
    late.source_ids.length !== 54 ||
    early.names.join() !== 'output,orders,survey' ||
    early.source_ids.slice(51).some((id) => id !== null) ||
    early.equations[0].carried.join() !== '17' ||
    late.source_ids[51] !== null ||
    late.source_ids[52] !== 'orders-17' ||
    late.source_ids[53] !== 'survey-17' ||
    late.equations[0].carried.length ||
    groups[0].ids.join() !== 'revised-orders,orders-17,survey-17'
  ) {
    throw new Error('Published cells, group membership or forecast alignment changed');
  }
  const [a, b] = scored.summaries;
  for (const [actual, expected] of [
    [a.scores.bridge.mae, 0.6141439205955326],
    [b.scores.bridge.mae, 0.1111308046791919],
    [a.scores.factor.mae, 0.31702759850071516],
    [b.scores.factor.mae, 0.2308439540389564],
    [residual, 0],
  ]) {
    if (!Number.isFinite(actual) || Math.abs(actual - expected) > 1e-9)
      throw new Error(`Expected ${expected}, got ${actual}`);
  }
  const draws = example('simulation_smoother');
  const summary = econ.simulationSmoother(draws);
  const retained = econ.simulationSmoother({
    ...draws,
    sampling: { ...draws.sampling, retain: true },
  });
  if (
    summary.paths != null ||
    retained.paths.length !== 16 ||
    JSON.stringify(summary.summary) !== JSON.stringify(retained.summary)
  ) {
    throw new Error('Keeping paths changed summary statistics');
  }
  return { early: early.value, late: late.value, groups, summary: summary.summary };
}
