/** Comparison of the monthly forecast vintages with base R. */

const checked = (actual, expected, tolerance, label) => {
  if (
    !Number.isFinite(actual) ||
    Math.abs(actual - expected) > tolerance * (1 + Math.abs(expected))
  ) {
    throw new Error(`${label}: expected ${expected}, got ${actual}`);
  }
};

/**
 * Return `result` after comparing it with the R reference, or throw.
 *
 * @param result - Output of `runVintageForecast`.
 * @param expected - `expected` block of `econ/vintages.json`.
 * @param tolerance - Largest difference, relative to one plus the reference size.
 */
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
