//! Restricted reduced-rank regression conditional on the full short-run design.
//! Estimate rank before applying either restriction basis. Forecasts use
//! the converted level coefficients and continue the sample trend clock.

use super::{rank::*, types::*};
use crate::{
    VarSpec,
    correction::{transitory_radius, vecm_covariance},
    series::var::{ROOT_LIMIT, forecast_path},
};
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::f_survival, summation::neumaier_sum},
};

struct Sample {
    changes: Matrix,
    lagged: Matrix,
    nuisance: Matrix,
    d: Matrix,
    l: Matrix,
}

impl Sample {
    fn new(spec: &VecmSystemSpec) -> Result<Self> {
        let k = spec.names.len();
        let p = spec.lags;
        let extra = usize::from(matches!(
            spec.case,
            JohansenCase::RestrictedConstant | JohansenCase::RestrictedTrend
        ));
        let terms = match spec.case {
            JohansenCase::None | JohansenCase::RestrictedConstant => 0,
            JohansenCase::Constant | JohansenCase::RestrictedTrend => 1,
            JohansenCase::Trend => 2,
        };
        if !(2..=12 - extra).contains(&k) || p == 0 || spec.levels.iter().any(|row| row.len() != k)
        {
            return Err(Error::Validation("Johansen requires a positive levels order, aligned data and 2–12 series (at most eleven in cases II and IV)".into()));
        }
        crate::check_names(&spec.names, false)?;
        crate::check_finite(spec.levels.iter().flatten())?;
        let n = spec.levels.len().saturating_sub(p);
        let width = (p - 1).saturating_mul(k).saturating_add(terms);
        let total = width.saturating_add(2 * k + extra);
        if n < total {
            return Err(Error::Validation(
                "Too few dates for full-rank Johansen blocks".into(),
            ));
        }
        let horizon = spec
            .horizon
            .saturating_add(1)
            .saturating_mul(k)
            .saturating_mul(k);
        crate::check_work(
            n.saturating_mul(total)
                .saturating_mul(total)
                .saturating_mul(2 * k + 3)
                .saturating_add(horizon.saturating_mul(k * p)),
            "Johansen system and diagnostics",
        )?;
        crate::check_workspace(
            n.saturating_mul(total)
                .saturating_mul(20)
                .saturating_add(horizon.saturating_mul(4)),
        )?;
        let diff = |t: usize, j: usize| spec.levels[t][j] - spec.levels[t - 1][j];
        let changes = Matrix::from_fn(n, k, |i, j| diff(p + i, j));
        let lagged = Matrix::from_fn(n, k + extra, |i, j| {
            if j < k {
                spec.levels[p + i - 1][j]
            } else if spec.case == JohansenCase::RestrictedTrend {
                (p + i + 1) as f64
            } else {
                1.
            }
        });
        let nuisance = Matrix::from_fn(n, width, |i, j| {
            if j < k * (p - 1) {
                diff(p + i - 1 - j / k, j % k)
            } else if j == k * (p - 1) {
                1.
            } else {
                (p + i + 1) as f64
            }
        });
        let q = orthogonal(&nuisance)?;
        let d = residualize(&changes, &q);
        let l = residualize(&lagged, &q);
        for (resid, orig) in [(&d, &changes), (&l, &lagged)] {
            if resid
                .column_iter()
                .zip(orig.column_iter())
                .any(|(r, c)| r.norm() <= 8. * f64::EPSILON * n as f64 * c.norm())
            {
                return Err(Error::Validation(
                    "Johansen block absorbed by short-run regressors".into(),
                ));
            }
        }
        Ok(Self {
            changes,
            lagged,
            nuisance,
            d,
            l,
        })
    }

    // Conditional Gaussian factorization. Equations in A-perp have zero
    // adjustment, so their innovations are nuisance regressors for both
    // remaining blocks. This accounts for cross-equation error correlation.
    fn conditional(&self, a: &Matrix, h: &Matrix) -> Result<(Matrix, Matrix)> {
        let controls = orthogonal(&(&self.d * complement(a)?))?;
        Ok((
            residualize(&(&self.d * a), &controls),
            residualize(&(&self.l * h), &controls),
        ))
    }

    fn weak_exogeneity(&self, full: &Canonical, rank: usize) -> Result<Vec<VecmRestrictionTest>> {
        let (n, k) = self.d.shape();
        if rank == 0 || rank == k {
            return Ok(vec![]);
        }
        let h = Matrix::identity(self.l.ncols(), self.l.ncols());
        (0..k)
            .map(|j| {
                let a = Matrix::identity(k, k).remove_column(j);
                let (d, l) = self.conditional(&a, &h)?;
                let model = Canonical::fit(&d, &l)?;
                full.lr(&model, n, rank, rank)
            })
            .collect()
    }

    fn granger(&self, beta: &Matrix, lag_cols: usize) -> Result<Vec<VecmGrangerTest>> {
        let (n, k) = self.changes.shape();
        let rank = beta.ncols();
        let equilibrium = &self.lagged * beta;
        let rss = |spread: &Matrix, controls: &Matrix| -> Result<Vec<f64>> {
            let mut design = Matrix::zeros(n, spread.ncols() + controls.ncols());
            design.columns_mut(0, spread.ncols()).copy_from(spread);
            design
                .columns_mut(spread.ncols(), controls.ncols())
                .copy_from(controls);
            let coefficients = solve(&design, &self.changes)?;
            let residual = &self.changes - design * coefficients;
            residual
                .column_iter()
                .map(|col| neumaier_sum(col.iter().map(|v| v * v)))
                .collect()
        };
        let baseline = rss(&equilibrium, &self.nuisance)?;
        let df_den = n - self.nuisance.ncols() - rank;
        let mut tests = vec![];
        for cause in 0..k {
            let included: Vec<_> = (0..self.nuisance.ncols())
                .filter(|&j| j >= lag_cols || j % k != cause)
                .collect();
            let controls = self.nuisance.select_columns(&included);
            for long_run in [false, true] {
                let df_num = lag_cols / k + usize::from(long_run);
                if df_num == 0
                    || (long_run
                        && (rank == 0
                            || beta.row(cause).norm() <= 128. * f64::EPSILON * beta.norm()))
                {
                    continue;
                }
                let restricted = if long_run {
                    let space = complement(&beta.rows(cause, 1).transpose())?;
                    rss(&(&equilibrium * space), &controls)?
                } else {
                    rss(&equilibrium, &controls)?
                };
                for response in 0..k {
                    if cause == response {
                        continue;
                    }
                    let ratio = restricted[response] / baseline[response];
                    if !ratio.is_finite() || ratio < 1. - 256. * f64::EPSILON * n as f64 {
                        return Err(Error::Computation(
                            "Conditional Granger comparison is unresolved".into(),
                        ));
                    }
                    let statistic = (ratio - 1.).max(0.) * df_den as f64 / df_num as f64;
                    tests.push(VecmGrangerTest {
                        cause,
                        response,
                        long_run,
                        statistic,
                        df_num,
                        df_den,
                        p_value: f_survival(statistic, df_num, df_den)?,
                    });
                }
            }
        }
        Ok(tests)
    }
}

fn normalize(spec: &VecmSystemSpec, beta: Matrix) -> Result<(Matrix, Vec<String>)> {
    let rank = beta.ncols();
    let k = spec.names.len();
    let stochastic = beta.rows(0, k).into_owned();
    let indexes = if spec.normalization.is_empty() {
        anchors(&stochastic, rank)?.1
    } else {
        if spec.normalization.len() != rank {
            return Err(Error::Validation(
                "Supply one normalization label per selected relation".into(),
            ));
        }
        crate::check_names(&spec.normalization, false)?;
        spec.normalization
            .iter()
            .map(|name| {
                spec.names
                    .iter()
                    .position(|s| s == name)
                    .ok_or_else(|| Error::Validation("Unknown normalization label".into()))
            })
            .collect::<Result<Vec<_>>>()?
    };
    if rank == 0 {
        return Ok((beta, vec![]));
    }
    let pivots = stochastic.select_rows(&indexes);
    if pivots
        .row_iter()
        .any(|row| row.norm() <= 128. * f64::EPSILON * stochastic.norm())
    {
        return Err(Error::Validation("Singular normalization row".into()));
    }
    let normalized = solve(&pivots.transpose(), &beta.transpose())?.transpose();
    let labels = indexes.iter().map(|&j| spec.names[j].clone()).collect();
    Ok((normalized, labels))
}

fn level_coefficients(pi: &Matrix, gamma: &Matrix, p: usize) -> Matrix {
    let k = pi.nrows();
    let mut levels = Matrix::zeros(k, k * p);
    levels
        .columns_mut(0, k)
        .copy_from(&(Matrix::identity(k, k) + pi));
    for j in 0..gamma.ncols() {
        for i in 0..k {
            levels[(i, j)] += gamma[(i, j)];
            levels[(i, j + k)] -= gamma[(i, j)];
        }
    }
    levels
}

impl VecmSystemSpec {
    pub(super) fn level_var(&self) -> VarSpec {
        VarSpec {
            names: self.names.clone(),
            lags: self.lags,
            // Both deterministic terms enter as per-period increments.
            intercept: false,
            horizon: self.horizon,
        }
    }
}

pub(super) fn deterministic(
    start: usize,
    count: usize,
    intercept: &[f64],
    trend: &[f64],
) -> Vec<f64> {
    let mut increments = Vec::with_capacity(count * intercept.len());
    for t in start..start + count {
        for (&constant, &slope) in intercept.iter().zip(trend) {
            increments.push(slope.mul_add((t + 1) as f64, constant));
        }
    }
    increments
}

fn forecast(
    spec: &VecmSystemSpec,
    levels: &Matrix,
    intercept: &[f64],
    trend: &[f64],
) -> Result<Vec<Vec<f64>>> {
    let k = spec.names.len();
    let n = spec.levels.len();
    let path = forecast_path(
        &spec.levels[n - spec.lags..].concat(),
        levels.transpose().as_slice(),
        &spec.level_var(),
        spec.horizon,
        true,
        &deterministic(n, spec.horizon, intercept, trend),
    )?;
    Ok(path.chunks_exact(k).map(<[f64]>::to_vec).collect())
}

/// Estimate a restricted Gaussian error-correction model and convert to levels.
///
/// The Johansen Gaussian likelihood
/// uses unrestricted sequential rank tests. At the chosen rank impose
/// homogeneous column-space restrictions jointly, preserving the unrestricted
/// innovation covariance structure. Weak exogeneity tests compare each
/// excluded adjustment row to the unrestricted rank-r model. Conditional
/// Granger tests fix beta, release adjustment constraints and exclude lagged
/// changes alone or jointly with the lagged level. A fixed rank overrides
/// sequential choices for forecasting. Unstable transitory roots still
/// withhold forecasts.
///
/// # Arguments
///
/// * `spec` - [`crate::VecmSystemSpec`] defines the sample and the rank decision.
///   Supply finite levels in chronological rows at equal intervals, with
///   one distinct name per column. Use 2–12 series, at most 11 for a
///   restricted intercept or trend. Set `lags` to the positive levels
///   order, including the first lag. Choose the deterministic case before
///   selecting a fixed rank or a sequential five-percent test. At positive
///   rank, optional bases constrain adjustment and relations separately.
///   Name one pivot series per relation or leave normalization empty for
///   automatic selection. A zero forecast horizon fits the system only.
///
/// # Returns
///
/// A [`VecmSystemFit`] with unrestricted rank evidence, estimates at the
/// selected rank, conditional tests and converted level coefficients. A
/// successful fit can have `forecasts = None`. Inspect `unavailable` for
/// the stability diagnostic before requesting [`crate::svec()`].
///
/// # References
///
/// * Johansen (1991), [Estimation and Hypothesis Testing of Cointegration
///   Vectors in Gaussian Vector Autoregressive Models](https://doi.org/10.2307/2938278),
///   for the reduced-rank likelihood.
/// * MacKinnon, Haug and Michelis (1999), [Numerical Distribution Functions of
///   Likelihood Ratio Tests for Cointegration](https://doi.org/10.1002/%28SICI%291099-1255%28199909/10%2914%3A5%3C563%3A%3AAID-JAE530%3E3.0.CO%3B2-R),
///   for five-percent critical values in cases I, III and V.
/// * Osterwald-Lenum (1992), [A Note with Quantiles of the Asymptotic
///   Distribution of the Maximum Likelihood Cointegration Rank Test
///   Statistics](https://doi.org/10.1111/j.1468-0084.1992.tb00013.x),
///   for cases II and IV through eleven series.
///
/// # Errors
///
/// Rejects malformed levels, rank-deficient system blocks or restrictions,
/// normalization singularities, ties at the rank boundary and excessive work.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     JohansenCase, SvecMethod, SvecSpec, VecmRank, VecmSystemSpec, svec, vecm_system,
/// };
///
/// let system = VecmSystemSpec {
///     levels: vec![
///         vec![1., 3.], vec![3., 2.], vec![2., 4.], vec![2., 2.],
///         vec![5., 3.], vec![7., 6.], vec![6., 7.], vec![8., 7.],
///         vec![6., 6.], vec![5., 4.], vec![7., 5.], vec![9., 8.],
///     ],
///     names: vec!["y".into(), "x".into()],
///     lags: 2,
///     case: JohansenCase::Constant,
///     rank: VecmRank::Fixed { rank: 1 },
///     normalization: vec!["y".into()],
///     alpha_basis: None,
///     beta_basis: None,
///     horizon: 2,
/// };
/// let fit = vecm_system(&system)?;
/// assert_eq!(fit.n_obs, 10);
/// assert_eq!(fit.rank, 1);
/// assert!(fit.forecasts.is_some());
/// let identified = svec(&SvecSpec { system, method: SvecMethod::Kpsw })?;
/// assert_eq!(identified.permanent, 1);
/// assert_eq!(identified.responses.len(), 3);
/// assert_eq!(identified.fevd.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn vecm_system(spec: &VecmSystemSpec) -> Result<VecmSystemFit> {
    let sample = Sample::new(spec)?;
    let (n, k) = sample.changes.shape();
    let q = sample.l.ncols();
    let full = Canonical::fit(&sample.d, &sample.l)?;
    let tests = full.evidence(spec.case, n)?;
    let trace_rank = tests
        .iter()
        .take_while(|t| t.trace > t.trace_critical)
        .count();
    let max_eigen_rank = tests
        .iter()
        .take_while(|t| t.max_eigen > t.max_eigen_critical)
        .count();
    let rank = match spec.rank {
        VecmRank::Fixed { rank } => rank,
        VecmRank::Trace => trace_rank,
        VecmRank::MaxEigen => max_eigen_rank,
    };
    if rank > k {
        return Err(Error::Validation(
            "Cointegration rank exceeds series count".into(),
        ));
    }
    let a = basis(spec.alpha_basis.as_deref(), k, rank)?;
    let h = basis(spec.beta_basis.as_deref(), q, rank)?;
    let df = rank * (k + q - a.ncols() - h.ncols());
    let (beta, normalization, alpha, restrictions) = if df == 0 {
        let (beta, labels) = normalize(spec, full.leading(rank, n)?)?;
        let alpha = solve(&(&sample.l * &beta), &sample.d)?.transpose();
        (beta, labels, alpha, None)
    } else {
        let (d, l) = sample.conditional(&a, &h)?;
        let restricted = Canonical::fit(&d, &l)?;
        let (beta, labels) = normalize(spec, &h * restricted.leading(rank, n)?)?;
        let alpha = &a * solve(&(l * h.tr_mul(&beta)), &d)?.transpose();
        let test = full.lr(&restricted, n, rank, df)?;
        (beta, labels, alpha, Some(test))
    };
    let adjustment = &sample.lagged * &beta * alpha.transpose();
    let rest = &sample.changes - adjustment;
    let coefficients = solve(&sample.nuisance, &rest)?;
    let residuals = rest - &sample.nuisance * &coefficients;
    let (covariance, scales) = vecm_covariance(residuals.transpose().as_slice(), k)?;
    let width = (spec.lags - 1) * k;
    let gamma = coefficients.rows(0, width).transpose();
    let mut intercept = vec![0.; k];
    let mut trend = vec![0.; k];
    let product = &alpha * beta.transpose();
    for j in 0..k {
        if coefficients.nrows() > width {
            intercept[j] = coefficients[(width, j)];
        }
        match spec.case {
            JohansenCase::RestrictedConstant => intercept[j] = product[(j, k)],
            JohansenCase::RestrictedTrend => trend[j] = product[(j, k)],
            JohansenCase::Trend => trend[j] = coefficients[(width + 1, j)],
            _ => {}
        }
    }
    let pi = product.columns(0, k).into_owned();
    let levels = level_coefficients(&pi, &gamma, spec.lags);
    let equations: Vec<Vec<_>> = (0..k)
        .map(|i| {
            alpha
                .row(i)
                .iter()
                .chain(gamma.row(i).iter())
                .copied()
                .collect()
        })
        .collect();
    let radius = if rank + width == 0 {
        0.
    } else {
        transitory_radius(&rows(&beta.rows(0, k).transpose()), &equations, &scales)?
    };
    let unavailable = (radius >= ROOT_LIMIT).then(|| "Unstable transitory dynamics".to_owned());
    let forecasts = unavailable
        .is_none()
        .then(|| forecast(spec, &levels, &intercept, &trend))
        .transpose()?;
    let basis = orthogonal(&beta)?;
    let projection = &basis * basis.transpose();
    crate::check_finite(
        levels
            .iter()
            .chain(&intercept)
            .chain(&trend)
            .chain(alpha.iter())
            .chain(beta.iter()),
    )?;
    Ok(VecmSystemFit {
        n_obs: n,
        rank,
        eigenvalues: full.eigenvalues.clone(),
        tests,
        trace_rank,
        max_eigen_rank,
        normalization,
        alpha: rows(&alpha),
        beta: rows(&beta),
        projection: rows(&projection),
        pi: rows(&pi),
        short_run: rows(&gamma),
        level_coefficients: rows(&levels),
        intercept,
        trend,
        residuals: rows(&residuals),
        covariance: rows(&Matrix::from_row_slice(k, k, &covariance)),
        restrictions,
        weak_exogeneity: sample.weak_exogeneity(&full, rank)?,
        granger: sample.granger(&beta, width)?,
        transitory_radius: radius,
        forecasts,
        unavailable,
    })
}
