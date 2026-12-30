//! Exact conditional fits use the shared quantile solver. Smooth fits minimize
//! the analytic convolution of check loss by damped Newton steps.
use super::{
    common::*,
    model::{FactorQuantileSolver, FactorSmoothingKernel},
};
use crate::{QuantileSpec, quantile, regression::quantile::check_loss};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log1p},
        special_functions::{logistic, norm_cdf, norm_pdf},
        stats::LeastSquares,
        summation::neumaier_sum,
    },
};

#[derive(Clone, Copy)]
pub(super) struct Regression {
    pub probability: f64,
    pub solver: FactorQuantileSolver,
    pub bandwidth: f64,
    pub iterations: usize,
    pub tolerance: f64,
}

impl Regression {
    // Returns loss, slope with respect to the residual, and density.
    pub(super) fn kernel(self, e: f64) -> Result<(f64, f64, f64)> {
        let q = self.probability;
        let h = self.bandwidth;
        let z = finite(e / h)?;
        let kernel = match self.solver {
            FactorQuantileSolver::Smooth { kernel } => kernel,
            FactorQuantileSolver::Exact => FactorSmoothingKernel::Gaussian,
        };
        let (loss, cdf, pdf) = match kernel {
            FactorSmoothingKernel::Gaussian => {
                let p = norm_cdf(z)?;
                let d = norm_pdf(z)?;
                ((q - 1. + p) * e + h * d, p, d)
            }
            FactorSmoothingKernel::Logistic => {
                let p = logistic(z)?;
                let linear = if e >= 0. { q * e } else { (q - 1.) * e };
                (linear + h * log1p(exp(-z.abs())), p, p * (1. - p))
            }
            FactorSmoothingKernel::Epanechnikov => {
                let v = z.clamp(-1., 1.);
                let p = 0.5 + 0.25 * v * (3. - v * v);
                let a = 1. - v * v;
                ((q - 1. + p) * e + 0.1875 * h * a * a, p, 0.75 * a)
            }
        };
        Ok((finite(loss)?, q - 1. + cdf, finite(pdf / h)?))
    }

    fn loss(self, errors: &[f64]) -> Result<f64> {
        if self.solver == FactorQuantileSolver::Exact {
            return check_loss(errors, self.probability);
        }
        let values = errors
            .iter()
            .map(|&e| self.kernel(e).map(|v| v.0))
            .collect::<Result<Vec<_>>>()?;
        neumaier_sum(values)
    }

    pub(super) fn fit(self, x: &Mat, y: &Vector) -> Result<Vector> {
        let k = x.ncols();
        let rows = row_major(x);
        if self.solver == FactorQuantileSolver::Exact {
            let fit = quantile(
                &rows,
                y.as_slice(),
                &QuantileSpec {
                    names: columns(k),
                    intercept: false,
                    quantiles: vec![self.probability],
                    bootstrap: None,
                },
            )?;
            return Ok(Vector::from_column_slice(&fit.coefficients[0]));
        }
        let ols = LeastSquares::fit(&rows, k, y.as_slice(), false, None)?;
        let mut beta = Vector::from_column_slice(ols.coefficients());
        let scale = x.norm().max(f64::MIN_POSITIVE);
        for _ in 0..100 {
            let residual = y - x * &beta;
            let previous = self.loss(residual.as_slice())?;
            let mut gradient = Vector::zeros(k);
            let mut hessian = Mat::zeros(k, k);
            for (i, &e) in residual.iter().enumerate() {
                let (_, s, d) = self.kernel(e)?;
                let row = x.row(i);
                gradient += row.transpose() * s;
                hessian += row.transpose() * row * d;
            }
            if gradient.norm() <= 1e-10 * scale {
                return Ok(beta);
            }
            // Damping regularizes the direction only, never the objective.
            let damping = (scale * scale / self.bandwidth) * 1e-9;
            hessian += Mat::identity(k, k) * damping;
            let delta = hessian.cholesky().ok_or_else(failed)?.solve(&gradient);
            let gain = finite(gradient.dot(&delta))?;
            let mut step = 1.;
            loop {
                let proposal = &beta + step * &delta;
                let objective = self.loss((y - x * &proposal).as_slice())?;
                if objective <= previous - 1e-4 * step * gain + 32. * f64::EPSILON * previous.abs()
                {
                    if step * delta.norm() <= 1e-11 * (1. + beta.norm()) {
                        return Ok(proposal);
                    }
                    beta = proposal;
                    break;
                }
                step *= 0.5;
                if step < 1e-16 {
                    return Err(failed());
                }
            }
        }
        Err(invalid("smooth conditional quantile failed to converge"))
    }

    fn regress(self, design: &Mat, targets: &Mat) -> Result<Mat> {
        let mut coefficients = Mat::zeros(targets.ncols(), design.ncols());
        for (j, y) in targets.column_iter().enumerate() {
            let beta = self.fit(design, &y.into_owned())?;
            coefficients.row_mut(j).copy_from(&beta.transpose());
        }
        Ok(coefficients)
    }
}

pub(super) struct Measurement {
    pub f: Mat,
    pub l: Mat,
    pub effects: Mat,
    pub slopes: Vector,
    pub fitted: Mat,
    pub trace: Vec<f64>,
    pub converged: bool,
}

// Separate the part explained by observables from a latent signal. Reparameterizing
// the remaining product leaves all fitted values unchanged.
pub(super) fn partial(x: &Mat, z: &Mat) -> Result<(Mat, Mat)> {
    if z.ncols() == 0 {
        return Ok((x.clone(), Mat::zeros(x.ncols(), 0)));
    }
    let design = finstack_quant_core::math::stats::PreparedDesign::new(
        &row_major(z),
        z.nrows(),
        z.ncols(),
        None,
        finstack_quant_core::math::stats::DesignOptions::core_ols(false),
    )?;
    let mut beta = Mat::zeros(x.ncols(), z.ncols());
    let mut errors = Mat::zeros(x.nrows(), x.ncols());
    for (j, column) in x.column_iter().enumerate() {
        let fit = design.solve(column.as_slice())?;
        beta.row_mut(j).copy_from_slice(fit.coefficients());
        errors.column_mut(j).copy_from_slice(fit.residuals());
    }
    Ok((errors, beta))
}

pub(super) fn combined(a: &Mat, b: &Mat) -> Mat {
    let mut result = Mat::zeros(a.nrows(), a.ncols() + b.ncols());
    result.columns_mut(0, a.ncols()).copy_from(a);
    result.columns_mut(a.ncols(), b.ncols()).copy_from(b);
    result
}

pub(super) fn alternating(
    x: &Mat,
    start: &Mat,
    z: &Mat,
    shared: &Mat,
    options: Regression,
) -> Result<Measurement> {
    let r = start.ncols();
    let mut factors = start.clone();
    let mut trace = Vec::new();
    let mut slopes = Vector::zeros(shared.ncols());
    let mut adjusted = x.clone();
    let mut effects = Mat::zeros(x.ncols(), z.ncols());
    let mut converged = false;
    let mut signal = Mat::zeros(x.nrows(), x.ncols());
    for _ in 0..options.iterations {
        let coef = options.regress(&combined(&factors, z), &adjusted)?;
        let loadings = coef.columns(0, r).into_owned();
        effects.copy_from(&coef.columns(r, z.ncols()));
        let observed = z * effects.transpose();
        factors = options.regress(&loadings, &(&adjusted - &observed).transpose())?;
        signal = &factors * loadings.transpose() + observed;
        if shared.ncols() > 0 {
            slopes = options.fit(shared, &Vector::from_column_slice((x - &signal).as_slice()))?;
            let fixed = shared * &slopes;
            adjusted = x - Mat::from_column_slice(x.nrows(), x.ncols(), fixed.as_slice());
        }
        let value = finite(options.loss((&adjusted - &signal).as_slice())? / x.len() as f64)?;
        if let Some(&past) = trace.last() {
            let difference: f64 = past - value;
            converged = difference.abs() <= options.tolerance * (1. + value.abs());
        }
        trace.push(value);
        if converged {
            break;
        }
    }
    let (latent, effects) = partial(&signal, z)?;
    let (f, l) = normalized(&latent, r)?;
    let fitted = &signal + (x - adjusted);
    crate::check_finite(fitted.iter())?;
    Ok(Measurement {
        f,
        l,
        effects,
        slopes,
        fitted,
        trace,
        converged,
    })
}
