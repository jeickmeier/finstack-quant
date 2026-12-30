//! Conditional sum-of-squares ARIMA. The signs and initialization follow
//! the [R CSS convention](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/arima.html).
//! The deterministic term here is an equation intercept. See
//! `docs/REFERENCES.md#econ-arima`.

use crate::{
    check_workspace,
    checks::map_core_numeric,
    inverse_transform,
    regression::linear::residual_tolerance,
    series::var::{ROOT_LIMIT, ar_radius},
    transform,
};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        solver_multi::{LevenbergMarquardtSolver, LmTerminationReason},
        stats::LeastSquares,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot_pairs},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MAX_STEPS: usize = 200;

/// Non-seasonal model for x, the series after d ordinary differences.
/// The equation is `x[t] = c + Σ φ[j] x[t−j] + e[t] + Σ θ[j] e[t−j]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArimaSpec {
    /// AR order, or the largest candidate AR order when selecting by BIC.
    pub p: usize,
    /// Ordinary differencing order, zero, one or two.
    pub d: usize,
    /// Moving-average order. Zero uses linear least squares.
    pub q: usize,
    /// Estimate an additive constant c in the differenced equation. With
    /// one difference the long-run drift per period is c divided by 1 − Σ φ.
    pub intercept: bool,
    /// Compare orders zero through p on identical response rows, choosing the
    /// stationary AR fit with lowest BIC. Requires q equal to zero.
    pub select_p: bool,
    /// Positive number of future periods to forecast in original levels.
    pub horizon: usize,
}

/// Conditional estimates for the differenced equation and forecasts in levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArimaFit {
    /// Requested orders, deterministic term, selection policy and horizon.
    pub spec: ArimaSpec,
    /// Selected AR order. Equal to the requested order for a fixed fit.
    pub p: usize,
    /// Number of innovations scored, equal to input length minus d and requested p.
    pub n_obs: usize,
    /// Optional constant in differenced units, followed by dimensionless AR
    /// and positive-sign MA coefficients, each block in increasing lag order.
    pub coefficients: Vec<f64>,
    /// One-step residuals from zero-based input row d + requested p onward.
    pub innovations: Vec<f64>,
    /// Conditional innovation sum of squares divided by n_obs, in squared units.
    pub variance: f64,
    /// Largest inverse root modulus of the stationary AR polynomial, zero for p = 0.
    pub ar_radius: f64,
    /// Largest inverse root modulus of the invertible MA polynomial, zero for q = 0.
    pub ma_radius: f64,
    /// Conditional Gaussian AIC, counting the variance as a fitted parameter.
    pub aic: f64,
    /// Conditional Gaussian BIC on the same sample and parameter count as AIC.
    pub bic: f64,
    /// Unrestricted BIC by candidate AR order, including unstable candidates.
    /// Empty when selection is disabled. An unidentified candidate fails the search.
    pub bic_by_order: Vec<f64>,
    /// Attempted damped steps of the retained nonlinear fit, zero for linear fits.
    pub iterations: usize,
    /// Conditional means for steps one through horizon in original series units.
    pub forecasts: Vec<f64>,
    /// Forecast error variances in squared original units, conditional on fixed
    /// coefficients and past innovations. Parameter uncertainty is excluded.
    pub forecast_variance: Vec<f64>,
}

/// Fit a non-seasonal ARIMA by conditional sum of squares and forecast levels.
///
/// Condition on the first p differenced observations and set earlier shocks
/// to zero. For order selection all candidates use that same starting row.
/// For moving-average terms, try three deterministic starting points and
/// retain the best admissible local fit. Require a full-rank residual
/// Jacobian and a relative projected residual norm of at most 1e-6.
/// The conditional information criteria are comparable only on a shared
/// response sample and differencing order.
///
/// The MA sign and zero presample shocks follow the conditional sum of squares
/// convention in R. Here the constant is the
/// intercept in the differenced equation. For seasonal factors, regressors
/// or exact Gaussian likelihood use [`crate::sarima()`].
///
/// # Arguments
///
/// * `y` - Finite, equally spaced levels in chronological order, before any
///   differencing. Resolve gaps before fitting. After dropping `d + p` rows, leave
///   more observations than `p + q` plus the optional intercept.
/// * `spec` - In [`crate::ArimaSpec`], set `d` to zero, one or two and choose the AR
///   and MA lag counts. Set `select_p` only with zero MA lags to compare AR orders
///   from zero through `p` by BIC. The intercept enters after differencing. The
///   positive horizon counts future sampling periods.
///
/// # Returns
///
/// The selected [`crate::ArimaFit`] reports coefficients and innovations on
/// the differenced scale. Forecasts and forecast error variances cover steps
/// one through `horizon` in original units and squared units respectively.
/// The variance path treats fitted parameters as known.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ArimaSpec, arima};
///
/// let model = ArimaSpec {
///     p: 0, d: 1, q: 0, intercept: true, select_p: false, horizon: 3,
/// };
/// let fit = arima(&[1., 3., 4., 7., 9.], &model)?;
/// assert_eq!(fit.n_obs, 4);
/// assert_eq!(fit.forecasts.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid orders, deficient designs, zero or unresolved innovation variance,
/// unresolved or inadmissible roots, and excessive work or memory. Returns
/// a computation error for failed optimization or unrepresentable results.
///
/// # References
///
/// - Hyndman and Athanasopoulos (2021),
///   [Forecasting: Principles and Practice](https://otexts.com/fpp3/arima.html).
///   Chapter 9 covers differencing, ARIMA equations and forecasts.
/// - R Core Team,
///   [ARIMA Modelling of Time Series](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/arima.html).
///   See the conditional sum of squares initialization and MA sign convention.
pub fn arima(y: &[f64], spec: &ArimaSpec) -> Result<ArimaFit> {
    validate(y.len(), spec)?;
    let x = transform(y, spec.d as u8 + 1)?;
    // All candidates score the same responses. Large conditioning values
    // outside these dates must not set the threshold for resolved innovations.
    let tolerance = residual_tolerance(&x[spec.p..], spec.intercept);
    let first = if spec.select_p { 0 } else { spec.p };
    let mut best: Option<ArimaFit> = None;
    let mut scores = Vec::new();
    for p in first..=spec.p {
        let candidate = if spec.q == 0 {
            autoregression(&x, spec, p)?
        } else {
            moving_average(&x, spec)?
        };
        let fit = summarize(candidate, spec, p, tolerance)?;
        if spec.select_p {
            scores.push(fit.bic);
        }
        if fit.ar_radius < ROOT_LIMIT
            && fit.ma_radius < ROOT_LIMIT
            && best.as_ref().is_none_or(|previous| fit.bic < previous.bic)
        {
            best = Some(fit);
        }
    }
    let mut fit = best.ok_or_else(|| {
        Error::Validation(
            "ARIMA requires a stationary differenced equation and invertible MA terms".into(),
        )
    })?;
    fit.bic_by_order = scores;
    forecast(y, &x, &mut fit)?;
    Ok(fit)
}

fn validate(len: usize, spec: &ArimaSpec) -> Result<()> {
    let n = len.saturating_sub(spec.d).saturating_sub(spec.p);
    let terms = spec
        .p
        .saturating_add(spec.q)
        .saturating_add(usize::from(spec.intercept));
    if spec.d > 2 || spec.horizon == 0 || (spec.select_p && spec.q != 0) || n <= terms {
        return Err(Error::Validation(
            "ARIMA requires d in 0..=2, a positive horizon, q=0 for lag selection and positive residual degrees of freedom".into(),
        ));
    }
    // Dense least-squares workspaces, Jacobian, companion and paths.
    check_workspace(
        len.saturating_mul(terms.saturating_mul(12).saturating_add(24))
            .saturating_add(spec.horizon.saturating_mul(5)),
    )?;
    let passes = if spec.select_p {
        spec.p + 1
    } else if spec.q > 0 {
        3 * MAX_STEPS
    } else {
        1
    };
    let work = n as u128 * terms as u128 * terms as u128 * passes as u128
        + spec.horizon as u128 * terms as u128;
    crate::check_work(
        usize::try_from(work).unwrap_or(usize::MAX),
        "ARIMA order or horizon",
    )?;
    Ok(())
}

struct Candidate {
    coefficients: Vec<f64>,
    innovations: Vec<f64>,
    iterations: usize,
}

fn autoregression(x: &[f64], spec: &ArimaSpec, p: usize) -> Result<Candidate> {
    let target = &x[spec.p..];
    if p == 0 && !spec.intercept {
        return Ok(Candidate {
            coefficients: vec![],
            innovations: target.to_vec(),
            iterations: 0,
        });
    }
    let mut design = Vec::with_capacity(target.len() * p);
    for t in spec.p..x.len() {
        design.extend(x[t - p..t].iter().rev().copied());
    }
    let fit = LeastSquares::fit(&design, p, target, spec.intercept, None)?;
    Ok(Candidate {
        coefficients: fit.coefficients().to_vec(),
        innovations: fit.residuals().to_vec(),
        iterations: 0,
    })
}

fn summarize(fit: Candidate, spec: &ArimaSpec, p: usize, tolerance: f64) -> Result<ArimaFit> {
    let n_obs = fit.innovations.len();
    let n = n_obs as f64;
    let scale = crate::checks::max_abs(&fit.innovations);
    if scale <= tolerance {
        return Err(Error::Validation(
            "ARIMA innovation variance is zero or numerically unresolved".into(),
        ));
    }
    let mean_square = neumaier_sum(
        fit.innovations
            .iter()
            .map(|e| elementary::powi(e / scale, 2)),
    )? / n;
    let variance = (scale * mean_square) * scale;
    if !variance.is_finite() || variance <= 0.0 {
        return Err(Error::Computation(
            "ARIMA innovation variance cannot be represented".into(),
        ));
    }
    let slopes = &fit.coefficients[usize::from(spec.intercept)..];
    let inverse: Vec<_> = slopes[p..].iter().map(|v| -v).collect();
    let ma_radius = ar_radius(&inverse)?;
    let ar_radius = ar_radius(&slopes[..p])?;
    let deviance = n * (1.0 + elementary::log(std::f64::consts::TAU) + elementary::log(variance));
    let count = (fit.coefficients.len() + 1) as f64;
    Ok(ArimaFit {
        spec: *spec,
        p,
        n_obs,
        coefficients: fit.coefficients,
        innovations: fit.innovations,
        variance,
        ar_radius,
        ma_radius,
        aic: deviance + 2.0 * count,
        bic: deviance + elementary::log(n) * count,
        bic_by_order: vec![],
        iterations: fit.iterations,
        forecasts: vec![],
        forecast_variance: vec![],
    })
}

// Reflection coefficients for the polynomial 1 + theta(B). The positive
// sign reverses the usual AR recursion. Check the actual rounded roots too.
fn unpack(raw: &[f64], q: usize) -> Vec<f64> {
    let start = raw.len() - q;
    let mut beta = raw[..start].to_vec();
    for &parameter in &raw[start..] {
        let reflection = finstack_quant_core::math::elementary::tanh(parameter);
        let old = beta[start..].to_vec();
        for (coefficient, other) in beta[start..].iter_mut().zip(old.iter().rev()) {
            *coefficient += reflection * other;
        }
        beta.push(reflection);
    }
    beta
}

fn residuals(x: &[f64], spec: &ArimaSpec, beta: &[f64], errors: &mut [f64]) -> Result<()> {
    let c = usize::from(spec.intercept);
    let (ar, ma) = beta[c..].split_at(spec.p);
    for i in 0..errors.len() {
        let t = i + spec.p;
        errors[i] = neumaier_sum(
            std::iter::once(x[t])
                .chain(beta[..c].iter().map(|v| -v))
                .chain(ar.iter().zip(x[..t].iter().rev()).map(|(a, b)| -a * b))
                .chain(ma.iter().zip(errors[..i].iter().rev()).map(|(a, b)| -a * b)),
        )?;
    }
    Ok(())
}

// Check stationarity of the loss in the original coefficients, independently
// of both the optimizer's finite differences and the reflection transform.
fn score_check(x: &[f64], spec: &ArimaSpec, beta: &[f64], errors: &[f64]) -> Result<()> {
    let width = beta.len();
    let c = usize::from(spec.intercept);
    let ma = &beta[c + spec.p..];
    let mut jacobian: Vec<f64> = Vec::with_capacity(errors.len() * width);
    for i in 0..errors.len() {
        for j in 0..width {
            let predictor = if j < c {
                1.0
            } else if j < c + spec.p {
                x[i + spec.p - 1 - (j - c)]
            } else {
                let lag = j + 1 - c - spec.p;
                if lag <= i { errors[i - lag] } else { 0.0 }
            };
            let derivative = neumaier_sum(
                std::iter::once(-predictor).chain(
                    ma.iter()
                        .take(i)
                        .enumerate()
                        .map(|(lag, a)| -a * jacobian[(i - 1 - lag) * width + j]),
                ),
            )?;
            jacobian.push(derivative);
        }
    }
    let fit = LeastSquares::fit(&jacobian, width, errors, false, None)?;
    let projected = neumaier_sum(
        errors
            .iter()
            .zip(fit.residuals())
            .map(|(e, r)| elementary::powi(e - r, 2)),
    )?;
    let total = neumaier_sum(errors.iter().map(|e| e * e))?;
    if total <= 0.0 || projected > total * 1e-12 {
        return Err(Error::Computation(
            "ARIMA conditional score exceeds tolerance".into(),
        ));
    }
    Ok(())
}

fn moving_average(x: &[f64], spec: &ArimaSpec) -> Result<Candidate> {
    let (scaled, origin, scale_exp) = if spec.intercept {
        crate::scale::center_scaled(x)?
    } else {
        let (scaled, scale) = crate::scale::scaled_levels(x)?;
        (scaled, 0.0, crate::scale::pow2_exponent(scale)?)
    };
    if crate::max_abs(&scaled) == 0.0 {
        return Err(Error::Validation(
            "ARIMA cannot identify MA terms on a zero or constant series".into(),
        ));
    }
    let mut initial = autoregression(&scaled, spec, spec.p)?.coefficients;
    let first_ma = initial.len();
    initial.resize(first_ma + spec.q, 0.0);
    let n = x.len() - spec.p;
    let solver = LevenbergMarquardtSolver::new(1e-14, 1e-10, MAX_STEPS)?;
    let mut best = None;
    let mut best_norm = f64::INFINITY;
    let mut failure =
        Error::Computation("Conditional ARIMA optimization failed to converge".into());
    for start in [0.0, -0.35, 0.35] {
        initial[first_ma] = start;
        let result = solver.solve_least_squares(
            |raw, output| residuals(&scaled, spec, &unpack(raw, spec.q), output),
            &initial,
            n,
        );
        let solution = match result {
            Ok(solution) => solution,
            Err(error) => {
                failure = error;
                continue;
            }
        };
        if matches!(
            solution.stats.termination_reason,
            LmTerminationReason::MaxIterations | LmTerminationReason::DampingLimit
        ) || solution.stats.final_residual_norm >= best_norm
        {
            continue;
        }
        let mut beta = unpack(&solution.params, spec.q);
        let inverse: Vec<_> = beta[first_ma..].iter().map(|v| -v).collect();
        if ar_radius(&beta[usize::from(spec.intercept)..first_ma])? >= ROOT_LIMIT
            || ar_radius(&inverse)? >= ROOT_LIMIT
        {
            failure = Error::Validation(
                "Estimated ARIMA requires stationary AR and invertible MA polynomials".into(),
            );
            continue;
        }
        let mut errors = vec![0.0; n];
        residuals(&scaled, spec, &beta, &mut errors)?;
        if let Err(error) = score_check(&scaled, spec, &beta, &errors) {
            failure = error;
            continue;
        }
        if spec.intercept {
            let ar_sum = neumaier_sum(beta[1..first_ma].iter().copied())
                .map_err(|err| map_core_numeric("ARIMA AR coefficient sum overflowed", err))?;
            beta[0] = crate::scale::scale_pow2(beta[0], scale_exp) + origin * (1.0 - ar_sum);
            if !beta[0].is_finite() {
                return Err(Error::Computation(
                    "ARIMA intercept cannot be represented in original units".into(),
                ));
            }
        }
        for error in &mut errors {
            *error = crate::scale::scale_pow2(*error, scale_exp);
            if !error.is_finite() {
                return Err(Error::Computation(
                    "ARIMA innovation cannot be represented in original units".into(),
                ));
            }
        }
        best_norm = solution.stats.final_residual_norm;
        best = Some(Candidate {
            coefficients: beta,
            innovations: errors,
            iterations: solution.stats.iterations,
        });
    }
    best.ok_or(failure)
}

// Coefficients start at the most recent available lag. The constant (or
// direct impulse) may cancel a product too large to represent on its own.
fn forecast_value(
    direct: f64,
    ar: &[f64],
    path: &[f64],
    ma: &[f64],
    innovations: &[f64],
) -> Result<f64> {
    let levels = path[path.len() - ar.len()..].iter().rev().copied();
    let errors = innovations[innovations.len() - ma.len()..]
        .iter()
        .rev()
        .copied();
    scaled_dot_pairs(
        std::iter::once((direct, 1.0))
            .chain(ar.iter().copied().zip(levels))
            .chain(ma.iter().copied().zip(errors)),
    )
    .map_err(|err| map_core_numeric("ARIMA forecast recursion failed", err))
}

fn forecast(y: &[f64], x: &[f64], fit: &mut ArimaFit) -> Result<()> {
    let spec = &fit.spec;
    let c = usize::from(spec.intercept);
    let (ar, ma) = fit.coefficients[c..].split_at(fit.p);
    let constant = if spec.intercept {
        fit.coefficients[0]
    } else {
        0.0
    };
    let mut path = Vec::with_capacity(fit.p + spec.horizon);
    path.extend_from_slice(&x[x.len() - fit.p..]);
    let mut impulse: Vec<f64> = Vec::with_capacity(spec.horizon);
    for step in 0..spec.horizon {
        // Innovations after the last observation have zero conditional mean.
        let observed_ma = &ma[step.min(ma.len())..];
        let prediction = forecast_value(constant, ar, &path, observed_ma, &fit.innovations)?;
        path.push(prediction);
        let direct = if step == 0 {
            1.0
        } else {
            ma.get(step - 1).copied().unwrap_or_default()
        };
        let active = &ar[..step.min(ar.len())];
        impulse.push(forecast_value(direct, active, &impulse, &[], &[])?);
    }
    let code = spec.d as u8 + 1;
    fit.forecasts = inverse_transform(&path[fit.p..], code, &y[y.len() - spec.d..])?;
    // Integrating the impulse response restores forecast uncertainty in levels.
    let weights = inverse_transform(&impulse, code, &vec![0.0; spec.d])?;
    let mut variance = NeumaierAccumulator::new();
    fit.forecast_variance.reserve_exact(spec.horizon);
    for weight in weights {
        variance.add((fit.variance * weight) * weight)?;
        fit.forecast_variance.push(variance.get_total()?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ar_and_intercept_cancel_before_adding_the_last_observed_shock() -> Result<()> {
        // Both lag levels equal 0x1.8p1023. The stable AR(2) contributes
        // 0x1.2p1023, exactly opposite the intercept, although the first
        // product overflows. Only half the most recent shock remains.
        let value = forecast_value(
            -1.0112023883600527e308,
            &[1.5, -0.75],
            &[1.348269851146737e308, 1.348269851146737e308],
            &[0.5],
            &[7., 4.],
        )?;
        assert_eq!(value, 2.);
        Ok(())
    }
}
