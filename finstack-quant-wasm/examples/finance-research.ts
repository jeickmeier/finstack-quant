// Run with Node 24+ via run-finance-research.mjs. Columns and dates match
// the synthetic studies in the Rust example and the finance_research notebook.
import { analytics, econ, features, models } from '../index.js';

interface ResearchData {
  sleeves: number[][];
  credit: number[][];
  signals: number[][];
  returns: number[][];
  portfolio: number[];
}

function managers(sleeves: number[][]) {
  const names = Array.from({ length: 100 }, (_, i) => `blend${String(i).padStart(2, '0')}`);
  // Benchmark followed by two groups of ten sleeves. Rebalance each
  // core/satellite pair to 50/50 every month. Assume zero cash return.
  const data = sleeves.map(([market, ...assets]) => [
    market,
    ...assets.slice(0, 10).flatMap((a) => assets.slice(10).map((b) => (a + b) / 2)),
  ]);
  const market = data.map(([r]) => [r]);
  const estimates = names.map((name, i) => {
    const returns = data.map((row) => row[i + 1]);
    const {
      coefficients: [alpha, beta],
    } = econ.linear(market, returns, {
      names: ['market'],
      intercept: true,
      level: 0.95,
      covariance: { hac: { kernel: 'bartlett', bandwidth: 2 } },
    });
    return { name, alpha, beta, sharpe: analytics.sharpe(returns, 0, 12) };
  });
  // Estimate the probability of beating the benchmark. Resample every
  // strategy in lockstep and adjust for the entire declared family.
  const tests = econ.jointMetricTest(
    data,
    (rows) => {
      const rates: Record<string, number> = {};
      for (const [i, name] of names.entries()) {
        let wins = 0;
        for (const row of rows) wins += Number(row[i + 1] > row[0]);
        rates[name] = wins / rows.length;
      }
      return rates;
    },
    {
      names: ['market', ...names],
      seed: 42,
      block_length: 3,
      replications: 9999,
      level: 0.95,
      null_values: Object.fromEntries(names.map((name) => [name, 0.5])),
      alternative: 'greater',
      adjustment: 'romano_wolf',
    }
  );
  const best = estimates.reduce((a, b) => (a.sharpe > b.sharpe ? a : b));
  const hit = tests.metrics.find((m) => m.name === best.name);
  if (
    !hit ||
    best.name !== 'blend16' ||
    Math.abs(hit.estimate - 46 / 60) > 1e-12 ||
    hit.adjusted_p_value < hit.p_value
  )
    throw new Error('Check blend construction and family');
  return { ...best, hitRate: hit.estimate, rawP: hit.p_value, adjustedP: hit.adjusted_p_value };
}

function credit(levels: number[][]) {
  const names = ['issuer', 'index'];
  // Lag-zero covariance of training spread moves, in squared basis points.
  const changes = (i: number) => levels.slice(1, 72).map((r, t) => r[i] - levels[t][i]);
  const { long_run_covariance } = econ.correlogram(changes(0), {
    other: changes(1),
    max_lag: 1,
    fit_df: 0,
    bandwidth: 0,
    kernel: 'bartlett',
    demean: true,
  });
  const factors = models.factor.factorCovarianceMatrix(names, long_run_covariance);
  const moveCorrelation = models.factor.factorCorrelation(factors, 'issuer', 'index');
  if (moveCorrelation === undefined)
    throw new Error('Training changes must each have positive variance for correlation');
  const study = econ.spreadStudy(levels, {
    names,
    periods: levels.map((_, t) => t),
    train_end: 71,
    report: {
      regression: 'constant',
      lags: 1,
      bandwidth: 2,
      max_lag: 5,
      horizons: [2, 4],
      interval: { seed: 42, level: 0.95, replications: 999 },
    },
  });
  if (
    !study.engle_granger ||
    study.holdout_spread.length !== 48 ||
    Math.abs(study.engle_granger.hedge_ratio - 1.35430402124) > 1e-9
  )
    throw new Error('Check training split');
  return {
    moveCorrelation,
    hedgeRatio: study.engle_granger.hedge_ratio,
    cointegrationP: study.engle_granger.p_value,
    holdoutEvidence: study.holdout.evidence,
    breakDetected: study.holdout.break_detected,
    halfLife: study.holdout.reversion?.half_life,
    lower: study.holdout.half_life_interval?.lower,
    upper: study.holdout.half_life_interval?.upper,
    unbounded: study.holdout.half_life_interval?.unbounded,
    frozenZ: study.holdout_z_scores.at(-1),
  };
}

function signals(scores: number[][], outcomes: number[][]) {
  // Eight names are released together. The return after decision t=0
  // ends at period 1. Keep a two-period holding window at each delay.
  const signals = scores.flatMap((values, period) => {
    const z = features.transformCrossSectional(
      values,
      values.map(() => String(period)),
      'zscore'
    );
    return z.map((value, i) => ({
      entity: `asset${i}`,
      period,
      available: period,
      member: true,
      values: [value],
    }));
  });
  const returns = outcomes.flatMap((row, t) =>
    row.map((value, i) => ({
      entity: `asset${i}`,
      period: t + 1,
      available: t + 1,
      value,
    }))
  );
  const panel = econ.forwardReturns({
    names: ['value'],
    horizon: 2,
    delays: [0, 1, 2],
    as_of: outcomes.length,
    signals,
    returns,
  });
  const study = econ.signalStudy(panel, {
    signal: 'value',
    quantiles: 4,
    bandwidth: 2,
    level: 0.95,
  });
  const prices = econ.famaMacbeth(panel, { bandwidth: 2, level: 0.95 });
  if (study.delays.length !== 3 || Math.abs((study.delays[0].ic.mean ?? 0) - 0.26052748768) > 1e-9)
    throw new Error('Check holding periods');
  return study.delays.map((d, h) => {
    const premium = prices.delays[h].coefficients[1];
    return {
      delay: h,
      ic: d.ic.mean,
      rankIC: d.rank_ic.mean,
      spread: d.spread.mean,
      premium: premium.mean,
      hacP: premium.p_value,
    };
  });
}

function risk(returns: number[]) {
  // One-day signed return quantiles. Refit using only earlier observations.
  const settings = {
    periods: returns.map((_, t) => t),
    confidence: 0.9,
    bandwidth: 0,
    window: 240,
    expanding: true,
  };
  const replays = {
    historical: econ.riskReplay(returns, { ...settings, model: 'historical' }),
    garch: econ.riskReplay(returns, {
      ...settings,
      model: { garch: { model: 'garch', distribution: 'normal', mean: 'zero' } },
    }),
  };
  return Object.entries(replays).map(([model, replay]) => {
    if (replay.forecasts.length !== 60) throw new Error('Check replay timeline');
    const test = replay.backtest;
    if (!test || (model === 'historical' && test.breaches !== 7))
      throw new Error('Check risk forecasts');
    return {
      model,
      failed: replay.failed,
      scored: test.n_obs,
      breaches: test.breaches,
      coverageP: test.kupiec.p_value,
      independenceP: test.independence.p_value,
      jointVarEsP: test.joint_calibration.p_value,
    };
  });
}

/** Evaluate four independent, synthetic studies using the shared fixture. */
export function financeResearch(data: ResearchData) {
  return {
    managers: managers(data.sleeves),
    credit: credit(data.credit),
    signals: signals(data.signals, data.returns),
    risk: risk(data.portfolio),
  };
}
