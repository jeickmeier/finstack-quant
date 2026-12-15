import { econ } from '../index.js';

const checked = (actual, expected, tolerance, label) => {
  if (
    !Number.isFinite(actual) ||
    Math.abs(actual - expected) > tolerance * (1 + Math.abs(expected))
  ) {
    throw new Error(`${label}: expected ${expected}, got ${actual}`);
  }
};

function kalmanVintage(history, currentSurvey, spec) {
  const observations = history.flatMap((row) => [row[0], row[1]]);
  observations.push(null, currentSurvey);
  const fit = econ.kalman(observations, spec);
  const stateIndex = fit.periods - 1;
  return {
    mean: fit.filtered_mean[stateIndex],
    variance: fit.filtered_covariance[stateIndex],
  };
}

// Keep the first AR and VAR forecasts frozen. Each release is the cutoff
// for the following day's decision about the same December target.
function score(data, nowcasts, initialModels) {
  const days = data.releases.map((date) => Date.parse(date) / 86400000);
  const series = { issuer: 'Synthetic economy', target: 'output_growth', period: 36 };
  const schedule = ['early', 'middle', 'late'].map((slot, i) => ({
    ...series,
    id: data.releases[i],
    unit: 'monthly percent',
    origin: series.period,
    origin_end: Date.parse('2025-12-31') / 86400000,
    period_end: Date.parse('2025-12-31') / 86400000,
    cutoff: days[i],
    decision: days[i] + 1,
    slot,
    scenario: 'base',
    cohort: 'macro',
  }));
  const report = econ.evaluateForecasts({
    as_of: days[3],
    frequency: 'monthly',
    policy: 'first',
    models: initialModels.map(({ model }) => model),
    schedule,
    forecasts: schedule.flatMap(({ id, cutoff }, i) =>
      initialModels.map(({ model, forecast }) => ({
        schedule_id: id,
        model,
        issued: model === 'kalman' ? cutoff : days[0],
        value: model === 'kalman' ? nowcasts[i].mean : forecast,
      }))
    ),
    actuals: [{ ...series, id: data.releases[3], available: days[3], value: data.actual }],
  });
  return schedule.map(({ slot }) => {
    const summary = report.summaries.find((row) => row.slot === slot);
    if (summary?.horizon !== 0 || summary.matched !== 1) {
      throw new Error(`Missing current-month score for ${slot}`);
    }
    return summary.scores;
  });
}

/** Score three monthly updates against one held-out release. */
export function runVintageForecast(data) {
  if (data.history.length !== 35 || data.months.length !== 36) {
    throw new Error('The vintage fixture must contain 35 observed and 36 calendar months');
  }
  if (data.releases.length !== 4 || data.history.some((row) => row.length !== 2)) {
    throw new Error('The vintage fixture has malformed release or panel dimensions');
  }

  const initialHistory = data.history.map((row) => [...row]);
  const revisedHistory = data.history.map((row) => [...row]);
  revisedHistory[34][0] = data.revised_output;

  const initial = kalmanVintage(initialHistory, null, data.kalman);
  const revised = kalmanVintage(revisedHistory, null, data.kalman);
  const survey = kalmanVintage(revisedHistory, data.survey, data.kalman);
  const nowcasts = [initial, revised, survey];

  const lagSelection = econ.selectLags(initialHistory, data.system);
  const varSpec = { ...data.system, lags: lagSelection.bic };
  const varFit = econ.var(initialHistory, varSpec);
  const arFit = econ.arima(
    initialHistory.map((row) => row[0]),
    data.ar
  );

  // The final month's actual is consulted only after every forecast is frozen.
  const initialVintageModels = [
    { model: 'kalman', forecast: initial.mean },
    { model: `var(${varSpec.lags})`, forecast: varFit.forecasts[0] },
    { model: `ar(${arFit.p})`, forecast: arFit.forecasts[0] },
  ];
  const scores = score(data, nowcasts, initialVintageModels);
  const holdout = {
    month: data.months[35],
    actual: data.actual,
    forecast_errors: scores.map(({ kalman }) => kalman.bias),
  };
  return {
    releases: [...data.releases],
    nowcasts,
    initial_vintage_models: initialVintageModels.map((m) => ({
      ...m,
      error: scores[0][m.model].bias,
    })),
    lag_selection: lagSelection,
    var_forecast: [...varFit.forecasts],
    irf: [...varFit.irf],
    ar_forecast: [...arFit.forecasts],
    holdout,
  };
}

export function checkVintageForecast(result, expected, tolerance = 1e-11) {
  const close = (actual, target, label) => checked(actual, target, tolerance, label);
  result.nowcasts.forEach((vintage, i) => {
    close(vintage.mean, expected.nowcasts[i], `nowcast ${i}`);
    close(vintage.variance, expected.variances[i], `variance ${i}`);
  });
  if (result.lag_selection.bic !== expected.bic_lags) {
    throw new Error(
      `BIC lag order: expected ${expected.bic_lags}, got ${result.lag_selection.bic}`
    );
  }
  result.var_forecast.forEach((value, i) =>
    close(value, expected.var_forecast[i], `VAR forecast ${i}`)
  );
  close(result.ar_forecast[0], expected.ar_forecast, 'AR forecast');
  result.irf.forEach((value, i) => close(value, expected.irf[i], `IRF ${i}`));
  return result;
}
