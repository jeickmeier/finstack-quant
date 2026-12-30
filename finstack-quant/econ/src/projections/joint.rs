//! Frisch–Waugh–Lovell reduction by horizon followed by a stacked fit.
//!
//! Partial out the horizon-specific nuisance regressors before coupling
//! the response coefficients across horizons. Keep the origin indices
//! for covariance calculations on the original calendar.

use super::{
    common::{align, covariance, finite, invalid},
    study::{Frame, ProjectionMethod, ProjectionStudyFit, ProjectionStudySpec, limits},
};
use finstack_quant_core::{
    Result,
    math::{
        linalg::{cholesky_decomposition, solve_lower_triangular, whitened_derivative_solve},
        special_functions::chi_squared_survival,
        stats::{DesignOptions, LeastSquares, PreparedDesign},
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};

struct Equation {
    index: usize,
    x: Vec<f64>,
    y: Vec<f64>,
    instruments: Vec<Vec<f64>>,
}

fn residualize(frame: Frame) -> Result<Equation> {
    let sample = frame.sample;
    let controls = if frame.width == 0 && !frame.intercept {
        None
    } else {
        Some(PreparedDesign::new(
            &sample.controls,
            sample.y.len(),
            frame.width,
            None,
            DesignOptions::core_ols(frame.intercept),
        )?)
    };
    let clean = |values: &[f64]| -> Result<Vec<f64>> {
        match &controls {
            Some(design) => Ok(design.project_residuals(values)?.residuals),
            None => Ok(values.to_vec()),
        }
    };
    let x = clean(&sample.shock)?;
    if crate::regression::linear::negligible_residual(&x, &sample.shock, frame.intercept) {
        return Err(invalid("no conditional shock variation at this horizon"));
    }
    let y = clean(&sample.y)?;
    let instruments = frame
        .excluded
        .iter()
        .map(|z| clean(z))
        .collect::<Result<_>>()?;
    Ok(Equation {
        index: frame.index,
        x,
        y,
        instruments,
    })
}

pub(super) fn estimate(
    spec: &ProjectionStudySpec,
    frames: Vec<Frame>,
    output: &mut ProjectionStudyFit,
) -> Result<Vec<Vec<f64>>> {
    let mut equations = Vec::new();
    for frame in frames {
        let i = frame.index;
        match residualize(frame) {
            Ok(eq) => equations.push(eq),
            Err(e) => output.responses[i].unavailable = Some(e.to_string()),
        }
    }
    if equations.is_empty() {
        return Ok(vec![]);
    }
    match &spec.method {
        ProjectionMethod::Smooth { knots, penalty } => {
            smooth(spec, &equations, output, knots, *penalty)
        }
        ProjectionMethod::JointGmm { .. } => gmm(spec, &equations, output),
        _ => Err(invalid("unsupported joint projection method")),
    }
}

fn smooth(
    spec: &ProjectionStudySpec,
    eqs: &[Equation],
    output: &mut ProjectionStudyFit,
    knots: &[f64],
    penalty: f64,
) -> Result<Vec<Vec<f64>>> {
    if eqs.len() < 2 {
        output.responses[eqs[0].index].unavailable =
            Some("smoothing requires two supported horizons".into());
        return Ok(vec![]);
    }
    let (lo, hi) = limits(spec);
    let mut clamped = vec![lo; 4];
    clamped.extend_from_slice(knots);
    clamped.extend([hi; 4]);
    let width = knots.len() + 4;
    let n = eqs.iter().map(|eq| eq.x.len()).sum::<usize>() + width - 2;
    let mut design = Vec::with_capacity(n * width);
    let mut targets = Vec::with_capacity(n);
    let mut basis = Vec::with_capacity(eqs.len());
    let mut rows = Vec::with_capacity(n);
    for eq in eqs {
        let estimate = &output.responses[eq.index];
        let b = crate::smooth::basis_at(f64::from(estimate.horizon), &clamped, 3)?;
        for &x in &eq.x {
            design.extend(b.iter().map(|v| v * x));
        }
        targets.extend_from_slice(&eq.y);
        rows.extend_from_slice(&estimate.rows);
        basis.push(b);
    }
    let scale = penalty.sqrt();
    for j in 0..width - 2 {
        let start = design.len();
        design.resize(start + width, 0.);
        design[start + j..start + j + 3].copy_from_slice(&[scale, -2. * scale, scale]);
        targets.push(0.);
    }
    let fit = LeastSquares::fit(&design, width, &targets, false, None)?;
    let map = fit.coefficient_weights()?;
    let mut scores = Vec::with_capacity(eqs.len());
    for (eq, b) in eqs.iter().zip(basis) {
        let est = &mut output.responses[eq.index];
        est.effects.push(scaled_dot(&b, fit.coefficients())?);
        est.covariance_offset = Some(scores.len());
        // Each origin can contribute to every horizon. Sum its scores
        // before applying HC0 or any serial/dependence correction.
        let mut values = vec![0.; spec.rows.len()];
        for (i, &row) in rows.iter().enumerate() {
            let derivative = neumaier_sum(b.iter().enumerate().map(|(j, v)| v * map[j * n + i]))?;
            values[row] = finite(derivative.mul_add(fit.residuals()[i], values[row]))?;
        }
        scores.push(values);
    }
    Ok(scores)
}

// The moment sums and their covariance both use full, unnormalized
// sums. Structural missingness contributes zero at unsupported origins.
fn gmm(
    spec: &ProjectionStudySpec,
    eqs: &[Equation],
    output: &mut ProjectionStudyFit,
) -> Result<Vec<Vec<f64>>> {
    let h = eqs.len();
    let q = eqs[0].instruments.len();
    let m = q * h;
    let n = spec.rows.len();
    if m >= n {
        return Err(invalid("joint projection needs fewer moments than origins"));
    }
    crate::check_work(m.saturating_pow(3), "projection moment whitening")?;
    let mut jacobian = DMatrix::zeros(m, h);
    let mut target = DVector::zeros(m);
    let mut initial = Vec::with_capacity(m);
    for (index, eq) in eqs.iter().enumerate() {
        let est = &mut output.responses[eq.index];
        let z = crate::panel::row_major(&eq.instruments);
        est.instruments = z.chunks_exact(q).map(<[f64]>::to_vec).collect();
        let first = LeastSquares::fit(&z, q, &eq.x, false, None)?;
        let fitted: Vec<_> =
            eq.x.iter()
                .zip(first.residuals())
                .map(|(x, r)| x - r)
                .collect();
        if crate::regression::linear::negligible_residual(&fitted, &eq.x, false) {
            return Err(invalid("unidentified joint projection first stage"));
        }
        let pilot = finite(scaled_dot(&fitted, &eq.y)? / scaled_dot(&fitted, &eq.x)?)?;
        for (j, column) in eq.instruments.iter().enumerate() {
            let row = index * q + j;
            jacobian[(row, index)] = scaled_dot(column, &eq.x)?;
            target[row] = scaled_dot(column, &eq.y)?;
            let moments: Vec<_> = (0..column.len())
                .map(|i| column[i] * (-pilot).mul_add(eq.x[i], eq.y[i]))
                .collect();
            initial.push(align(&est.rows, &moments, n));
        }
    }
    let omega: Vec<_> = covariance(spec, &initial)?.into_iter().flatten().collect();
    let lower = cholesky_decomposition(&omega, m)
        .map_err(|_| invalid("singular joint projection moment covariance"))?;
    let mut white = DMatrix::zeros(m, m);
    let mut unit = vec![0.; m];
    for j in 0..m {
        unit[j] = 1.;
        solve_lower_triangular(&lower, &unit, white.column_mut(j).as_mut_slice())?;
        unit[j] = 0.;
    }
    let map = whitened_derivative_solve(&white * &jacobian, &white, 16., n, 0.)?;
    let beta = &map * &target;
    crate::check_finite(beta.iter())?;
    if m > h {
        let residual = &white * (target - jacobian * &beta);
        let statistic = scaled_dot(residual.as_slice(), residual.as_slice())?;
        output.hansen_j = Some(statistic);
        output.hansen_df = Some(m - h);
        output.hansen_p_value = Some(chi_squared_survival(statistic, m - h)?);
    }
    let mut scores = vec![vec![0.; n]; h];
    for (index, eq) in eqs.iter().enumerate() {
        let est = &mut output.responses[eq.index];
        est.effects.push(beta[index]);
        est.covariance_offset = Some(index);
        for (i, &row) in est.rows.iter().enumerate() {
            let error = (-beta[index]).mul_add(eq.x[i], eq.y[i]);
            for (j, z) in eq.instruments.iter().enumerate() {
                for (a, column) in scores.iter_mut().enumerate() {
                    column[row] =
                        finite(map[(a, index * q + j)].mul_add(z[i] * error, column[row]))?;
                }
            }
        }
    }
    Ok(scores)
}
