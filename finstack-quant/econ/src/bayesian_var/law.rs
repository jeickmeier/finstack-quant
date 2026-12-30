//! Gaussian regressions conditional on a joint innovation covariance.
//!
//! Conjugate coefficients share an equation covariance factor. An independent
//! Minnesota prior instead needs the joint coefficient update conditional on
//! the previous covariance. These are different posterior laws.
//! The dummies are prior observations. Evidence divides out their probability.
use super::model::{BayesianVarPrior, MinnesotaPrior};
use crate::{
    VarSpec,
    bayesian::{
        Conjugate, factor, inverse_wishart_factor, joint_data, log_abs_diag, minnesota_rows,
        normals, numerical,
    },
    check_finite, check_names, check_work, check_workspace,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        distributions::MAX_CHI_SQUARED_DF, linalg::cholesky_decomposition, random::Pcg64Rng,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;
type Matrix = DMatrix<f64>;

pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(msg.into())
}

pub(super) fn validate(x: &[f64], model: &VarSpec, independent: bool) -> Result<usize> {
    let k = model.names.len();
    if k == 0
        || model.lags == 0
        || model.horizon == 0
        || !x.len().is_multiple_of(k)
        || x.len() / k <= model.lags
    {
        return Err(invalid(
            "Bayesian VAR requires complete rows beyond positive lags and a positive horizon",
        ));
    }
    check_names(&model.names, false)?;
    check_finite(x)?;
    let n = x.len() / k - model.lags;
    let m = model.lags * k + usize::from(model.intercept);
    let width = (m + k).saturating_mul(if independent { k } else { 1 });
    let rows = (n + m + k + 1).saturating_mul(if independent { k } else { 1 });
    let cells = rows.saturating_mul(width);
    check_workspace(cells.saturating_mul(16))?;
    check_work(cells.saturating_mul(width), "Bayesian VAR parameter update")?;
    Ok(n)
}

pub(super) fn validate_prior(p: &MinnesotaPrior, k: usize) -> Result<()> {
    let positive = |a: f64| a.is_finite() && a > 0.;
    if p.own_lag.len() != k
        || p.scales.len() != k
        || p.scales.iter().any(|&s| !positive(s))
        || !positive(p.tightness)
        || !p.decay.is_finite()
        || p.decay < 0.
        || [p.cross, p.sum_of_coefficients, p.co_persistence]
            .into_iter()
            .flatten()
            .any(|v| !positive(v))
    {
        return Err(invalid(
            "Minnesota prior requires first own-lag means and positive scales by series, nonnegative decay and positive shrinkage parameters",
        ));
    }
    check_finite(&p.own_lag)
}

fn lower(x: &[f64], k: usize) -> Result<Matrix> {
    let l = cholesky_decomposition(x, k)
        .map_err(|_| invalid("expected a symmetric positive definite Bayesian VAR matrix"))?;
    Ok(Matrix::from_row_slice(k, k, &l))
}

fn minnesota_data(x: &[f64], v: &VarSpec, p: &MinnesotaPrior, extra: usize) -> Result<Matrix> {
    let k = v.names.len();
    let n = x.len() / k - v.lags;
    let offset = usize::from(v.intercept);
    let m = v.lags * k + offset;
    let sums = if p.sum_of_coefficients.is_some() {
        k
    } else {
        0
    };
    let count = sums + usize::from(p.co_persistence.is_some());
    let mut joint = joint_data(x, v, count + extra);
    if count > 0 {
        // SOC pulls each series' lag sum toward its own unit root. The
        // co-persistence row instead shrinks joint forecasts at initial levels.
        for j in 0..k {
            let level = neumaier_sum((0..v.lags).map(|i| x[i * k + j] / v.lags as f64))?;
            for (row, divisor) in [(n + j, p.sum_of_coefficients), (n + sums, p.co_persistence)] {
                if let Some(sd) = divisor {
                    for lag in 0..v.lags {
                        joint[(row, offset + lag * k + j)] = level / sd;
                    }
                    joint[(row, m + j)] = level / sd;
                }
            }
        }
        if let Some(sd) = p.co_persistence
            && v.intercept
        {
            joint[(n + sums, 0)] = 1. / sd;
        }
    }
    check_finite(joint.iter())?;
    Ok(joint)
}

fn conjugate(x: &[f64], v: &VarSpec, p: &BayesianVarPrior) -> Result<(Conjugate, Option<f64>)> {
    let k = v.names.len();
    let n = x.len() / k - v.lags;
    let m = v.lags * k + usize::from(v.intercept);
    let width = m + k;
    let (joint, df0) = match p {
        BayesianVarPrior::Diffuse => {
            if n < m + k + 2 {
                return Err(invalid(
                    "diffuse VAR needs at least series count plus two residual degrees of freedom",
                ));
            }
            let data = joint_data(x, v, 0);
            let scales: Vec<_> = data.column_iter().map(|c| c.amax()).collect();
            let law = factor(data, m, k, n - m)
                .map_err(|_| invalid("singular diffuse Bayesian VAR design"))?;
            for (&diag, scale) in law
                .rx
                .diagonal()
                .iter()
                .chain(law.ry.diagonal().iter())
                .zip(scales)
            {
                if !diag.is_finite() || diag.abs() <= 64. * f64::EPSILON * n as f64 * scale {
                    return Err(invalid(
                        "diffuse Bayesian VAR needs full rank predictors and innovations",
                    ));
                }
            }
            return Ok((law, None));
        }
        BayesianVarPrior::NormalInverseWishart {
            mean,
            term_covariance,
            scale,
            df,
        } => {
            if mean.len() != m * k
                || *df < k + 2
                || df.saturating_add(n + m) as f64 > MAX_CHI_SQUARED_DF
            {
                return Err(invalid(
                    "normal inverse Wishart prior needs equation-major means and supported degrees of freedom",
                ));
            }
            check_finite(mean)?;
            let mut joint = joint_data(x, v, width);
            let root = lower(term_covariance, m)?
                .solve_lower_triangular(&Matrix::identity(m, m))
                .ok_or_else(numerical)?;
            let rhs = &root * Matrix::from_column_slice(m, k, mean);
            joint.view_mut((n, 0), (m, m)).copy_from(&root);
            joint.view_mut((n, m), (m, k)).copy_from(&rhs);
            joint
                .view_mut((n + m, m), (k, k))
                .copy_from(&lower(scale, k)?.transpose());
            (joint, *df)
        }
        BayesianVarPrior::Minnesota(prior) => {
            validate_prior(prior, k)?;
            let mut joint = minnesota_data(x, v, prior, width)?;
            minnesota_rows(
                &mut joint,
                v,
                &prior.own_lag,
                &prior.scales,
                prior.tightness,
                prior.decay,
            )?;
            let df = k + 2 + joint.nrows() - n - width;
            (joint, df)
        }
    };
    check_finite(joint.iter())?;
    let base = factor(joint.rows(n, joint.nrows() - n).into_owned(), m, k, df0)?;
    let law = factor(joint, m, k, df0 + n)?;
    let evidence = law.log_evidence(n, log_abs_diag(&base.rx)?, log_abs_diag(&base.ry)?)?;
    Ok((law, Some(evidence)))
}

pub(super) struct Independent {
    joint: Matrix,
    // Whitened independent prior, coefficients stacked by equation.
    precision: Vec<f64>,
    target: Vec<f64>,
    scales: Vec<f64>,
}

impl Independent {
    fn new(x: &[f64], v: &VarSpec, p: &MinnesotaPrior, cross: f64) -> Result<Self> {
        let k = v.names.len();
        validate_prior(p, k)?;
        let joint = minnesota_data(x, v, p, 0)?;
        let m = joint.ncols() - k;
        let offset = usize::from(v.intercept);
        let mut rows = Matrix::zeros(m + k, m + k);
        minnesota_rows(&mut rows, v, &p.own_lag, &p.scales, p.tightness, p.decay)?;
        let mut precision = Vec::with_capacity(m * k);
        let mut target = Vec::with_capacity(m * k);
        for i in 0..k {
            for j in 0..m {
                let multiplier = if j >= offset && (j - offset) % k != i {
                    cross
                } else {
                    1.
                };
                precision.push(rows[(j, j)] / p.scales[i] / multiplier);
                target.push(rows[(j, m + i)] / p.scales[i] / multiplier);
            }
        }
        check_finite(precision.iter().chain(&target))?;
        if precision.iter().any(|&v| v <= 0.) {
            return Err(numerical());
        }
        Ok(Self {
            joint,
            precision,
            target,
            scales: p.scales.clone(),
        })
    }

    fn step(&self, current: Option<&[f64]>, rng: &mut Pcg64Rng) -> Result<(Matrix, Matrix)> {
        let k = self.scales.len();
        let n = self.joint.nrows();
        let m = self.joint.ncols() - k;
        let d = m * k;
        let l = match current {
            Some(sigma) => lower(sigma, k)?,
            None => Matrix::from_diagonal(&nalgebra::DVector::from_column_slice(&self.scales)),
        };
        let w = l
            .solve_lower_triangular(&Matrix::identity(k, k))
            .ok_or_else(numerical)?;
        let x = self.joint.columns(0, m);
        let y = self.joint.columns(m, k);
        // Stack whitened equations (L^-1 ⊗ X) with the diagonal prior precision root.
        let mut aug = Matrix::zeros(n * k + d, d + 1);
        let whitened = y * w.transpose();
        for i in 0..k {
            for j in 0..=i {
                aug.view_mut((i * n, j * m), (n, m))
                    .copy_from(&(x * w[(i, j)]));
            }
            aug.view_mut((i * n, d), (n, 1))
                .copy_from(&whitened.column(i));
        }
        for j in 0..d {
            aug[(n * k + j, j)] = self.precision[j];
            aug[(n * k + j, d)] = self.target[j];
        }
        check_finite(aug.iter())?;
        let upper = aug.qr().unpack_r();
        let draw = upper
            .view((0, 0), (d, d))
            .solve_upper_triangular(&(upper.view((0, d), (d, 1)) + normals(rng, d, 1)?))
            .ok_or_else(numerical)?;
        let beta = Matrix::from_column_slice(m, k, draw.as_slice());
        let mut residual = Matrix::zeros(n + k, k);
        residual.rows_mut(0, n).copy_from(&(y - x * &beta));
        for j in 0..k {
            residual[(n + j, j)] = self.scales[j];
        }
        check_finite(residual.iter())?;
        let f = inverse_wishart_factor(&residual.qr().unpack_r(), n + k + 2, rng)?;
        Ok((beta, f))
    }
}

pub(super) enum Law {
    Joint(Conjugate, Option<f64>),
    Separate(Independent),
}

impl Law {
    pub(super) fn fit(x: &[f64], v: &VarSpec, p: &BayesianVarPrior) -> Result<Self> {
        if let BayesianVarPrior::Minnesota(prior) = p
            && let Some(cross) = prior.cross
        {
            return Ok(Self::Separate(Independent::new(x, v, prior, cross)?));
        }
        let (law, score) = conjugate(x, v, p)?;
        Ok(Self::Joint(law, score))
    }

    pub(super) fn evidence(&self) -> Result<f64> {
        match self {
            Self::Joint(_, Some(value)) => Ok(*value),
            _ => Err(invalid("calibration requires a proper conjugate prior")),
        }
    }

    // Returns equation columns, covariance and a factor F with F'F = covariance.
    pub(super) fn step(
        &self,
        current: Option<&[f64]>,
        rng: &mut Pcg64Rng,
    ) -> Result<(Matrix, Matrix, Matrix)> {
        let (beta, f) = match self {
            Self::Joint(law, _) => {
                let (m, k) = law.beta.shape();
                if let Some(sigma) = current {
                    let beta = law.conditional_beta(&lower(sigma, k)?.transpose(), rng)?;
                    // Sigma | B ~ IW(S + (B-M)'V^-1(B-M), df + m).
                    let mut stack = Matrix::zeros(m + k, k);
                    stack.rows_mut(0, k).copy_from(&law.ry);
                    stack
                        .rows_mut(k, m)
                        .copy_from(&(&law.rx * (&beta - &law.beta)));
                    check_finite(stack.iter())?;
                    let f = inverse_wishart_factor(&stack.qr().unpack_r(), law.df + m, rng)?;
                    (beta, f)
                } else {
                    let f = inverse_wishart_factor(&law.ry, law.df, rng)?;
                    (law.conditional_beta(&f, rng)?, f)
                }
            }
            Self::Separate(law) => law.step(current, rng)?,
        };
        let sigma = f.transpose() * &f;
        check_finite(beta.iter().chain(&sigma))?;
        if sigma.diagonal().iter().any(|&v| v <= 0.) {
            return Err(numerical());
        }
        Ok((beta, sigma, f))
    }
}

/// Update VAR parameters on a completed high-frequency or factor path.
///
/// # Arguments
/// * `x` - Complete chronological training rows including all initial lags.
/// * `model` - Variable order and lag and intercept conventions.
/// * `prior` - Fixed Minnesota shrinkage settings and innovation scales.
/// * `current` - Previous row-major covariance for independent Minnesota Gibbs.
///   Omission starts at diagonal prior scales squared. Ignored for conjugate draws.
/// * `rng` - Chain stream advanced by one parameter update.
pub(crate) fn minnesota_step(
    x: &[f64],
    model: &VarSpec,
    prior: &MinnesotaPrior,
    current: Option<&[f64]>,
    rng: &mut Pcg64Rng,
) -> Result<(Vec<f64>, Vec<f64>)> {
    validate(x, model, prior.cross.is_some())?;
    validate_prior(prior, model.names.len())?;
    let law = Law::fit(x, model, &BayesianVarPrior::Minnesota(prior.clone()))?;
    let (beta, cov, _) = law.step(if prior.cross.is_some() { current } else { None }, rng)?;
    Ok((beta.data.into(), cov.data.into()))
}
