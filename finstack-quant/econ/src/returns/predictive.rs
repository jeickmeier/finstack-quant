//! Persistence-robust tests and genuine direct out-of-sample forecasts.
//!
//! Kostakis, Magdalinos and Stamatogiannis (2015, 2023), [long-horizon
//! IVX equations 15 and 23](https://doi.org/10.1016/j.jeconom.2022.10.009).
//! Independent comparison against R ivx 2.0.0 in tests/reference/returns.R.

use crate::{
    check_names, check_workspace,
    checks::map_core_numeric,
    regression::{inference::quadratic, linear::negligible_residual},
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{BoundedSvd, SvdOptions, rows_of},
        special_functions::chi_squared_survival,
        stats::{LeastSquares, mean},
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Aligned, point-in-time predictor levels and additive one-period returns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictiveSpec {
    /// At least one nonblank predictor label in column order. Labels must be unique after
    /// trimming and cannot use the reserved name `intercept`.
    pub names: Vec<String>,
    /// Consecutive period ordinals including the initial observation and final return date.
    pub periods: Vec<i32>,
    /// One finite row per period, with one column per name. Freeze each observation at the
    /// period close. Row `i` is available before return `i`, and the last row completes the
    /// predictor history.
    pub x: Vec<Vec<f64>>,
    /// N one-period decimal returns, observed at periods 1 through N. Use log returns for additive multi-period growth.
    pub returns: Vec<f64>,
    /// Positive number of periods to sum, including the first return after each origin.
    pub horizon: usize,
    /// Zero-based row index of the first forecast origin. For `N` returns, horizon `h` and `p`
    /// predictors choose from `h + p + 1` through `N − h` to leave training data and a complete
    /// target.
    pub first_forecast: usize,
}

/// One expanding-window direct regression forecast, in additive return units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictiveOrigin {
    /// Calendar period of the last known return and current predictor snapshot.
    pub origin: i32,
    /// Last period of the forward return window.
    pub target: i32,
    /// Number of overlapping training outcomes fully observed by the origin.
    pub training: usize,
    /// Direct OLS prediction using only origin levels and earlier information.
    pub forecast: f64,
    /// Expanding historical mean of the same training outcomes.
    pub benchmark: f64,
    /// Subsequently realized sum over the requested horizon.
    pub actual: f64,
}

/// Joint IVX test and a separate walk-forward direct OLS exercise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PredictiveFit {
    /// Predictor order for IVX slopes, covariance and direct OLS slopes.
    pub names: Vec<String>,
    /// Number of periods in each additive outcome.
    pub horizon: usize,
    /// Number of complete, possibly overlapping windows in the full-sample test.
    pub n_obs: usize,
    /// Persistence of the IVX instrument, 1 − N^(-0.95).
    pub rho: f64,
    /// Bartlett lag limit for the innovation correction, floor of the cube root of N.
    pub bandwidth: usize,
    /// Full-sample IVX estimates on horizon sums of the lagged predictors. For inference only.
    pub coefficients: Vec<f64>,
    /// Corrected IVX covariance in slope order, absent for unsupported inference.
    pub covariance: Option<Vec<Vec<f64>>>,
    /// IVX coefficient standard errors, absent with the covariance.
    pub std_errors: Option<Vec<f64>>,
    /// Joint Wald statistic for zero IVX slopes, absent when uncertainty cannot be estimated.
    /// Each predictor contributes one degree of freedom.
    pub wald: Option<f64>,
    /// Asymptotic upper-tail chi-squared probability for the joint IVX test, absent when the
    /// Wald statistic is unavailable.
    pub p_value: Option<f64>,
    /// Reason for withholding IVX uncertainty, if any.
    pub unavailable: Option<String>,
    /// Full-sample direct fit of forward sums on origin levels, intercept first.
    pub ordinary: Vec<f64>,
    /// Walk-forward OLS forecasts and historical-mean comparisons.
    pub forecasts: Vec<PredictiveOrigin>,
    /// One minus the ratio of OLS to historical-mean squared errors, absent for a perfect or numerically unresolved benchmark.
    pub out_of_sample_r2: Option<f64>,
    /// Reason relative out-of-sample R² is unavailable, independent of the IVX test status.
    /// Absent when the benchmark resolves.
    pub comparison_unavailable: Option<String>,
    /// Fraction of forecast signs matching the realized sign. Exact zeros match only exact zeros.
    pub directional_accuracy: f64,
}

fn validate(spec: &PredictiveSpec) -> Result<()> {
    let n = spec.returns.len();
    let p = spec.names.len();
    let h = spec.horizon;
    if p == 0
        || h == 0
        || h > n
        || spec.first_forecast < h.saturating_add(p).saturating_add(1)
        || spec.first_forecast > n - h
        || spec.periods.len() != n + 1
        || spec.x.len() != n + 1
        || spec
            .periods
            .windows(2)
            .any(|pair| pair[0].checked_add(1) != Some(pair[1]))
        || spec
            .x
            .iter()
            .any(|row| row.len() != p || row.iter().any(|x| !x.is_finite()))
        || spec.returns.iter().any(|x| !x.is_finite())
    {
        return Err(Error::Validation("Predictive regression needs consecutive periods, N+1 complete predictor snapshots, N additive returns and identified expanding windows".into()));
    }
    check_names(&spec.names, true)?;
    check_workspace(n.saturating_mul(p.saturating_mul(32).saturating_add(32)))?;
    let visits = n.saturating_mul(p).saturating_mul(p).saturating_mul(
        (n - spec.first_forecast)
            .saturating_add(h)
            .saturating_add(elementary::cbrt(n as f64) as usize),
    );
    crate::checks::check_work(visits, "Predictive regression")?;
    Ok(())
}

// Apply the same scale to both losses before squaring. Each benchmark residual
// carries its forward-sum error, the average training-sum error and rounding
// of the shifted mean. A residual error d changes e² by at most d(2|e|+d).
fn relative_r2(rows: &[PredictiveOrigin], bounds: &[f64]) -> Result<Option<f64>> {
    let scale = rows.iter().zip(bounds).fold(0.0_f64, |scale, (row, &d)| {
        scale
            .max(d)
            .max((row.actual - row.benchmark).abs())
            .max((row.actual - row.forecast).abs())
    });
    if scale == 0. || !scale.is_finite() {
        return Ok(None);
    }
    let residual = |row: &PredictiveOrigin| (row.actual - row.benchmark) / scale;
    let baseline = neumaier_sum(rows.iter().map(|r| elementary::powi(residual(r), 2)))?;
    let uncertainty = neumaier_sum(rows.iter().zip(bounds).map(|(row, &bound)| {
        let d = bound / scale;
        d * (2. * residual(row).abs() + d)
    }))?;
    if baseline <= uncertainty {
        return Ok(None);
    }
    let error = neumaier_sum(
        rows.iter()
            .map(|r| elementary::powi((r.actual - r.forecast) / scale, 2)),
    )?;
    let r2 = 1. - error / baseline;
    Ok(r2.is_finite().then_some(r2))
}

// omega(v,v) includes both lag directions. Only current and past return
// innovations can covary with the current predictor innovation in KMS (7).
fn correction(x: &DMatrix<f64>, errors: &[f64], bandwidth: usize) -> Result<Option<f64>> {
    let n = errors.len();
    let p = x.ncols();
    let mut v = DMatrix::zeros(n, p);
    for j in 0..p {
        let column = x.column(j);
        let lag = column.rows(0, n);
        let next = column.rows(1, n);
        let ar = lag.dot(&next) / lag.norm_squared();
        v.column_mut(j).copy_from(&(next - lag * ar));
    }
    let u = DVector::from_column_slice(errors);
    let mut vv = v.tr_mul(&v);
    let mut vu = v.tr_mul(&u);
    for lag in 1..=bandwidth {
        let weight = 1. - lag as f64 / (bandwidth + 1) as f64;
        let future = v.rows(lag, n - lag);
        let product = future.tr_mul(&v.rows(0, n - lag));
        vv += (&product + product.transpose()) * weight;
        vu += future.tr_mul(&u.rows(0, n - lag)) * weight;
    }
    // quadratic standardizes and checks the covariance rank before solving.
    Ok(quadratic(vu.as_slice(), &rows_of(&vv))?.map(|q| q / n as f64))
}

// K-period rolling sums. Keep the single-lag instrument for identification
// and the overlapping instrument sums for the covariance calculation.
fn aggregate(x: &DMatrix<f64>, count: usize, h: usize) -> Result<DMatrix<f64>> {
    let map_sum = |err| map_core_numeric("IVX aggregated predictor sum overflowed", err);
    let cols = x.ncols();
    let mut accumulators = vec![NeumaierAccumulator::new(); count * cols];
    for lag in 0..h {
        let block = x.rows(lag, count);
        for (acc, &value) in accumulators.iter_mut().zip(block.iter()) {
            acc.add(value).map_err(map_sum)?;
        }
    }
    let values = accumulators
        .into_iter()
        .map(|acc| acc.get_total().map_err(map_sum))
        .collect::<Result<Vec<_>>>()?;
    Ok(DMatrix::from_vec(count, cols, values))
}

fn ivx(
    spec: &PredictiveSpec,
    design: &[f64],
    sums: &[f64],
    result: &mut PredictiveFit,
) -> Result<()> {
    let n = spec.returns.len();
    let p = spec.names.len();
    let m = sums.len();
    let mut x = DMatrix::from_fn(n + 1, p, |i, j| spec.x[i][j]);
    let one = LeastSquares::fit(design, p, &spec.returns, true, None)?;
    // A common multiplicative rescaling of each predictor and its instrument
    // preserves the through-origin AR(1) correction and original-unit slopes.
    let mut scales = Vec::with_capacity(p);
    let mut z = DMatrix::<f64>::zeros(n, p);
    for j in 0..p {
        let scale = x.column(j).amax();
        scales.push(scale);
        x.column_mut(j).unscale_mut(scale);
        for i in 1..n {
            z[(i, j)] = result.rho * z[(i - 1, j)] + (x[(i, j)] - x[(i - 1, j)]);
        }
    }
    let mut xb = aggregate(&x, m, spec.horizon)?;
    for mut col in xb.column_iter_mut() {
        let center = mean(col.as_slice())
            .map_err(|err| map_core_numeric("IVX predictor mean overflowed", err))?
            .ok_or_else(|| Error::Validation("Empty IVX predictor sample".into()))?;
        col.add_scalar_mut(-center);
    }
    let center = mean(sums)
        .map_err(|err| map_core_numeric("IVX return mean overflowed", err))?
        .ok_or_else(|| Error::Validation("Empty IVX return sample".into()))?;
    let y = DVector::from_iterator(m, sums.iter().map(|r| r - center));
    let lag = z.rows(0, m);
    let cross = lag.tr_mul(&xb);
    let cutoff = 8. * f64::EPSILON * (m as f64) * lag.norm() * xb.norm();
    let svd = BoundedSvd::compute(cross, SvdOptions::thin())?;
    if svd.singular_values().iter().any(|v| *v <= cutoff) {
        return Err(Error::Validation(
            "IVX instruments do not identify all predictors".into(),
        ));
    }
    let mut map = svd.solve(&DMatrix::identity(p, p), cutoff)?;
    for (j, scale) in scales.iter().enumerate() {
        map.row_mut(j).unscale_mut(*scale);
    }
    let beta = &map * lag.tr_mul(&y);
    if beta.iter().any(|v| !v.is_finite()) {
        return Err(Error::Computation("Nonfinite IVX coefficients".into()));
    }
    result.coefficients = beta.as_slice().to_vec();
    if negligible_residual(one.residuals(), &spec.returns, true) {
        result.unavailable = Some("No resolved one-period residual variation".into());
        return Ok(());
    }
    let Some(adjustment) = correction(&x, one.residuals(), result.bandwidth)? else {
        result.unavailable = Some("Singular long-run predictor innovation covariance".into());
        return Ok(());
    };
    let variance = neumaier_sum(one.residuals().iter().map(|u| u * u))? / n as f64;
    let mut zk = aggregate(&z, m, spec.horizon)?;
    let mut means = DVector::zeros(p);
    for (j, mut col) in zk.column_iter_mut().enumerate() {
        means[j] = mean(col.as_slice())
            .map_err(|err| map_core_numeric("IVX instrument mean overflowed", err))?
            .ok_or_else(|| Error::Validation("Empty IVX instrument sample".into()))?;
        col.add_scalar_mut(-means[j]);
    }
    // Center before taking cross products to avoid subtracting two large
    // raw moments when the fully modified variance is near the OLS variance.
    let meat = zk.tr_mul(&zk) * variance + (&means * means.transpose()) * (m as f64 * adjustment);
    // Each pair has one covariance. Evaluating both parenthesizations
    // independently can leave different final bits across the diagonal.
    let projected = &map * meat;
    let mut covariance = vec![vec![0.; p]; p];
    for i in 0..p {
        for j in 0..=i {
            let value = projected.row(i).dot(&map.row(j));
            covariance[i][j] = value;
            covariance[j][i] = value;
        }
    }
    let Some(wald) = quadratic(beta.as_slice(), &covariance)? else {
        result.unavailable = Some("Singular IVX slope covariance".into());
        return Ok(());
    };
    result.std_errors = Some((0..p).map(|j| covariance[j][j].sqrt()).collect());
    result.covariance = Some(covariance);
    result.wald = Some(wald);
    result.p_value = Some(chi_squared_survival(wald, p)?);
    Ok(())
}

/// Test persistent return predictors with IVX and evaluate direct OLS forecasts.
///
/// IVX instruments the sum of lagged predictor levels with one lagged
/// instrument, using the overlapping sum of instruments for uncertainty.
/// At long horizons these predictor sums contain future information, so
/// only the direct OLS fit on origin levels enters walk-forward predictions.
/// If the historical mean tracks outcomes to their original arithmetic
/// precision, the forecasts remain available without a relative R².
/// The asymptotic joint test assumes homoskedastic return innovations. Size
/// distortions can persist in short samples with strongly endogenous predictors.
///
/// # Arguments
///
/// * `spec` - [`crate::PredictiveSpec`] aligns `N` additive one-period decimal returns with
///   `N + 1` consecutive predictor rows. Freeze each row at its period close. The initial
///   row precedes the first return. Choose a positive horizon in periods and a zero-based
///   first origin that leaves enough matured training outcomes and one complete future
///   window. Use log returns when the sum should measure multi-period growth.
///
/// # Returns
///
/// Full-sample IVX slopes and a separate direct fit, followed by one expanding-window
/// forecast per origin from `first_forecast` through the last mature window. Check
/// `unavailable` for IVX inference and `comparison_unavailable` for benchmark precision.
///
/// # Errors
///
/// Rejects misaligned or nonfinite data, unsupported horizons, rank loss,
/// unidentified IVX instruments, excessive work or unrepresentable results.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{PredictiveSpec, predictive};
///
/// let fit = predictive(&PredictiveSpec {
///     names: vec!["yield".into()], periods: (0..=12).collect(),
///     x: [3., 3.4, 3.5, 3.1, 2.9, 3.2, 3.7, 3.8, 3.6, 3.4, 3.9, 4., 3.8]
///         .into_iter().map(|v| vec![v]).collect(),
///     returns: vec![0.01, -0.02, 0.03, 0.01, -0.04, 0.02, 0.03, 0., -0.01, 0.04, 0.02, 0.01],
///     horizon: 2, first_forecast: 8,
/// })?;
/// assert_eq!(fit.forecasts[0].origin, 8);
/// assert_eq!(fit.forecasts[0].target, 10);
/// assert_eq!(fit.forecasts.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Kostakis, Magdalinos and Stamatogiannis (2023). [Taking Stock of Long-Horizon
///   Predictability Tests: Are Factor Returns
///   Predictable?](https://doi.org/10.1016/j.jeconom.2022.10.009). Equations 15 and 23 motivate
///   the IVX test. The direct forecast exercise uses a separate regression.
pub fn predictive(spec: &PredictiveSpec) -> Result<PredictiveFit> {
    validate(spec)?;
    let n = spec.returns.len();
    let p = spec.names.len();
    let h = spec.horizon;
    let sums = spec
        .returns
        .windows(h)
        .map(|row| neumaier_sum(row.iter().copied()))
        .collect::<Result<Vec<_>>>()?;
    let m = sums.len();
    let x: Vec<_> = spec.x[..n].iter().flatten().copied().collect();
    let ordinary = LeastSquares::fit(&x[..m * p], p, &sums, true, None)?;
    let mut forecasts = Vec::with_capacity(m - spec.first_forecast);
    let mut bounds = Vec::with_capacity(forecasts.capacity());
    let operands = spec
        .returns
        .windows(h)
        .map(|w| neumaier_sum(w.iter().map(|v| v.abs())))
        .collect::<Result<Vec<_>>>()?;
    let mut hits = 0;
    for t in spec.first_forecast..m {
        let training = t + 1 - h;
        let completed = &sums[..training];
        let fit = LeastSquares::fit(&x[..training * p], p, completed, true, None)?;
        let forecast = neumaier_sum(
            std::iter::once(fit.coefficients()[0]).chain(
                spec.x[t]
                    .iter()
                    .zip(&fit.coefficients()[1..])
                    .map(|(level, slope)| level * slope),
            ),
        )?;
        let actual = sums[t];
        let anchor = completed[0];
        let benchmark =
            anchor + neumaier_sum(completed.iter().map(|y| y - anchor))? / training as f64;
        let avg_operand = mean(&operands[..training])
            .map_err(|err| map_core_numeric("Predictive operand mean overflowed", err))?
            .ok_or_else(|| Error::Validation("Empty predictive training sample".into()))?;
        bounds.push(8. * f64::EPSILON * (operands[t] + avg_operand + anchor.abs()));
        hits += usize::from(actual.partial_cmp(&0.) == forecast.partial_cmp(&0.));
        forecasts.push(PredictiveOrigin {
            origin: spec.periods[t],
            target: spec.periods[t + h],
            training,
            forecast,
            benchmark,
            actual,
        });
    }
    let r2 = relative_r2(&forecasts, &bounds)?;
    let mut result = PredictiveFit {
        names: spec.names.clone(),
        horizon: h,
        n_obs: m,
        rho: 1. - elementary::pow(n as f64, -0.95),
        bandwidth: elementary::cbrt(n as f64).floor() as usize,
        coefficients: vec![],
        covariance: None,
        std_errors: None,
        wald: None,
        p_value: None,
        unavailable: None,
        ordinary: ordinary.coefficients().to_vec(),
        directional_accuracy: hits as f64 / forecasts.len() as f64,
        forecasts,
        out_of_sample_r2: r2,
        comparison_unavailable: r2.is_none().then(|| {
            "Historical-mean squared error is zero or unresolved at input precision".into()
        }),
    };
    ivx(spec, &x, &sums, &mut result)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::finance::predictive_example;
    #[test]
    fn matches_r_ivx_and_expanding_ols() -> Result<()> {
        let mut spec = predictive_example();
        for (h, beta, se, wald, r2) in [
            (
                1,
                [0.0004403226684974356, -0.0029801254541197524],
                [0.005511173554820449, 0.004016745013131285],
                0.5624477283438496,
                -0.1421870231444344,
            ),
            (
                3,
                [-0.005205068151366517, 0.0001928867776018303],
                [0.009161461904726937, 0.006409879603409676],
                0.3470362506111317,
                -0.02480769074043088,
            ),
            (
                6,
                [-0.011977489624414613, -0.003319787929949148],
                [0.014918610935724299, 0.008070794549013315],
                0.8060810123588418,
                0.05913930156734204,
            ),
        ] {
            spec.horizon = h;
            let fit = predictive(&spec)?;
            for (j, b) in beta.iter().enumerate() {
                assert!((fit.coefficients[j] - b).abs() < 1e-12);
                assert!(
                    (fit.std_errors.as_ref().unwrap()[j] - se[j]).abs() < 1e-12,
                    "{:?}",
                    fit.std_errors
                );
            }
            assert!((fit.wald.unwrap() - wald).abs() < 1e-10);
            assert!((fit.out_of_sample_r2.unwrap() - r2).abs() < 1e-12);
        }
        Ok(())
    }
    #[test]
    fn persistent_endogenous_predictor_matches_r_ivx() -> Result<()> {
        let mut x = vec![vec![1.]];
        let mut returns = vec![];
        for t in 1..120 {
            let innovation = ((t * 419) % 37 - 18) as f64 / 100.;
            let prior = x.last().unwrap()[0];
            returns.push(0.02 * prior - 0.5 * innovation + ((t * 257) % 31 - 15) as f64 / 200.);
            x.push(vec![0.98 * prior + innovation]);
        }
        let fit = predictive(&PredictiveSpec {
            names: vec!["spread".into()],
            x,
            returns,
            periods: (0..120).collect(),
            horizon: 12,
            first_forecast: 72,
        })?;
        assert!((fit.coefficients[0] - 0.02901206184116519).abs() < 1e-12);
        assert!((fit.std_errors.unwrap()[0] - 0.02895184437716589).abs() < 1e-12);
        assert!((fit.wald.unwrap() - 1.004164162179754).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn no_spurious_certainty_for_constant_returns() -> Result<()> {
        let mut spec = predictive_example();
        for level in [0., 0.01] {
            spec.returns.fill(level);
            let fit = predictive(&spec)?;
            assert_eq!(fit.forecasts.len(), 22);
            assert!(fit.forecasts.iter().all(|r| r.benchmark == r.actual));
            assert!(fit.wald.is_none() && fit.unavailable.is_some());
            assert!(fit.out_of_sample_r2.is_none() && fit.comparison_unavailable.is_some());
            assert_eq!(fit.directional_accuracy, 1.);
        }
        // A few input ULPs can produce a nonzero, unresolved denominator.
        spec.returns[35] += 1e-17;
        let fit = predictive(&spec)?;
        assert!(fit.forecasts.iter().any(|r| r.benchmark != r.actual));
        assert!(fit.out_of_sample_r2.is_none() && fit.comparison_unavailable.is_some());
        spec.returns[35] += 1e-7;
        assert!(predictive(&spec)?.out_of_sample_r2.is_some());
        spec.first_forecast = spec.horizon;
        assert!(predictive(&spec).is_err());
        Ok(())
    }

    #[test]
    fn forecasts_only_use_matured_labels_and_origin_information() -> Result<()> {
        let mut spec = predictive_example();
        let original = predictive(&spec)?;
        let t = spec.first_forecast;
        spec.returns[t] += 0.5;
        spec.x[t + 1][0] += 5.;
        let revised = predictive(&spec)?;
        assert_eq!(original.forecasts[0].training, 22);
        assert_eq!(
            original.forecasts[0].forecast,
            revised.forecasts[0].forecast
        );
        assert_eq!(
            original.forecasts[0].benchmark,
            revised.forecasts[0].benchmark
        );
        spec.periods[10] += 1;
        assert!(predictive(&spec).is_err());
        Ok(())
    }

    #[test]
    fn aggregate_compensates_catastrophic_cancellation() -> Result<()> {
        let x = DMatrix::from_column_slice(3, 1, &[1.0e16, 1.0, -1.0e16]);
        let summed = aggregate(&x, 1, 3)?;
        assert_eq!(summed[(0, 0)], 1.0);
        Ok(())
    }
}
