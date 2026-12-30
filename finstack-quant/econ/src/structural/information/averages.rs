//! Backward elimination for cohort equations and conditional projections for private signals.
//!
//! Responses start on impact. A small equilibrium residual qualifies the finite system
//! while a separate tail diagnostic measures the remaining boundary effect.

use super::{
    InformationCohort, InformationFit, InformationMovingAverage, KalmanSpec, LIMIT, Mat, Rows, TOL,
    check_work, check_workspace, covariance, discrepancy, failed, flat, invalid, matrix, rows,
    stable, symmetric,
};
use finstack_quant_core::{
    Result,
    math::elementary::{cos, log, sin},
};
use nalgebra::{Complex, DMatrix, DVector};
use std::f64::consts::TAU;

fn guard(n: usize, h: usize) -> Result<()> {
    if n == 0 || h == 0 {
        return Err(invalid(
            "positive state dimension and moving-average horizon required",
        ));
    }
    let k = n.saturating_mul(h);
    check_workspace(k.saturating_pow(2).saturating_mul(24))?;
    check_work(
        k.saturating_pow(2).saturating_mul(n).saturating_mul(8),
        "information autocovariances",
    )
}

// Demeaning removes the zero frequency. Sum the real-sample Gaussian
// likelihood over both signs, including the Nyquist ordinate exactly once.
fn whittle(data: &[Vec<f64>], coefficients: &[Mat], q: &Mat) -> Result<f64> {
    let n = data.len();
    let m = coefficients[0].nrows();
    let d = q.nrows();
    if n < 2 {
        return Err(invalid("Whittle likelihood needs two or more dates"));
    }
    let work = n.saturating_mul(m).saturating_mul(
        n.saturating_add(d.saturating_mul(coefficients.len().saturating_add(3 * d))),
    );
    check_work(work.saturating_mul(8), "Whittle transforms")?;
    let mut series = matrix(data, n, m)?;
    for mut column in series.column_iter_mut() {
        let mean = column.mean();
        column.add_scalar_mut(-mean);
    }
    let q = q.map(|x| Complex::new(x, 0.));
    let mut likelihood = 0.;
    for j in 1..n {
        let frequency = -TAU * j as f64 / n as f64;
        let phase = |lag: usize| {
            let angle = frequency * lag as f64;
            Complex::new(cos(angle), sin(angle))
        };
        let mut transfer = DMatrix::<Complex<f64>>::zeros(m, d);
        for (k, coefficient) in coefficients.iter().enumerate() {
            let factor = phase(k);
            for (entry, &value) in transfer.iter_mut().zip(coefficient.iter()) {
                *entry += factor * value;
            }
        }
        let mut amplitude = DVector::<Complex<f64>>::zeros(m);
        for (t, row) in series.row_iter().enumerate() {
            let factor = phase(t);
            for (entry, &value) in amplitude.iter_mut().zip(row.iter()) {
                *entry += factor * value;
            }
        }
        let spectrum = &transfer * &q * transfer.adjoint();
        let factor = spectrum
            .cholesky()
            .ok_or_else(|| failed("singular Whittle spectrum"))?;
        let logdet = 2. * factor.l().diagonal().iter().map(|v| log(v.re)).sum::<f64>();
        let quadratic = amplitude.dotc(&factor.solve(&amplitude)).re / n as f64;
        likelihood -= 0.5 * (m as f64 * log(TAU) + logdet + quadratic);
    }
    if !likelihood.is_finite() {
        return Err(failed("nonfinite Whittle likelihood"));
    }
    Ok(likelihood)
}

fn finish(
    coefficients: Vec<Mat>,
    q: &Mat,
    weights: Rows,
    iterations: usize,
    residual: f64,
    truncation: f64,
    observations: Option<&[Vec<f64>]>,
) -> Result<Box<InformationMovingAverage>> {
    let h = coefficients.len();
    let n = coefficients[0].nrows();
    let d = q.nrows();
    let k = h * d;
    let mut prior = Mat::zeros(k, k);
    let mut process = Mat::zeros(k, k);
    let mut transition = Mat::zeros(k, k);
    let mut observation = Mat::zeros(n, k);
    process.view_mut((0, 0), (d, d)).copy_from(q);
    let mut gamma = vec![Mat::zeros(n, n); h];
    for (lag, coefficient) in coefficients.iter().enumerate() {
        prior.view_mut((lag * d, lag * d), (d, d)).copy_from(q);
        observation
            .view_mut((0, lag * d), (n, d))
            .copy_from(coefficient);
        if lag > 0 {
            transition
                .view_mut((lag * d, (lag - 1) * d), (d, d))
                .fill_diagonal(1.);
        }
        let weighted = coefficient * q;
        for j in 0..=lag {
            gamma[j] += &weighted * coefficients[lag - j].transpose();
        }
    }
    if !truncation.is_finite() || !gamma.iter().flat_map(|m| m.iter()).all(|v| v.is_finite()) {
        return Err(failed("nonfinite moving average"));
    }
    let whittle = observations
        .map(|data| whittle(data, &coefficients, q))
        .transpose()?;
    Ok(Box::new(InformationMovingAverage {
        coefficients: coefficients.iter().map(rows).collect(),
        autocovariance: gamma.iter().map(rows).collect(),
        weights,
        system: KalmanSpec {
            initial_mean: vec![0.; k],
            initial_covariance: flat(&prior),
            transition: flat(&transition),
            state_offset: vec![0.; k],
            process_covariance: flat(&process),
            observation: flat(&observation),
            observation_offset: vec![0.; n],
            measurement_covariance: vec![0.; n * n],
            horizon: 0,
        },
        whittle,
        iterations,
        residual,
        truncation,
        truncated: truncation > 1e-8,
    }))
}

fn solve(matrix: &Mat, rhs: &Mat) -> Result<Mat> {
    let answer = matrix
        .clone()
        .lu()
        .solve(rhs)
        .ok_or_else(|| failed("singular cohort equation"))?;
    if discrepancy(&(matrix * &answer), rhs)? > 1e-9 {
        return Err(failed("unresolved cohort equation"));
    }
    Ok(answer)
}

pub(super) fn sticky(
    lag: &[Vec<f64>],
    lead: &[Vec<f64>],
    shock: &[Vec<f64>],
    cohorts: &[InformationCohort],
    h: usize,
    observations: Option<&[Vec<f64>]>,
) -> Result<InformationFit> {
    let n = lag.len();
    guard(n, h)?;
    let count = cohorts.len();
    check_work(
        n.saturating_pow(2)
            .saturating_mul(h)
            .saturating_mul(count.saturating_add(8 * n)),
        "cohort recursion",
    )?;
    check_workspace(count.saturating_mul(n * n + h).saturating_mul(8))?;
    if count == 0 || cohorts.iter().any(|c| !(0. ..=1.).contains(&c.probability)) {
        return Err(invalid("cohort probabilities must lie in [0,1]"));
    }
    let lag = matrix(lag, n, n)?;
    let lead = matrix(lead, n, n)?;
    let q = covariance(shock, n)?;
    let identity = Mat::identity(n, n);
    let mut tail = identity.clone();
    let mut current = vec![identity.clone(); h];
    let mut weights = Vec::with_capacity(count);
    let mut truncation = 0_f64;
    for cohort in cohorts {
        let loading = matrix(&cohort.loading, n, n)?;
        if cohort.probability > 0. {
            tail -= &loading;
        }
        let mut stale = 1.;
        let mut shares = Vec::with_capacity(h);
        for coefficient in &mut current {
            stale *= 1. - cohort.probability;
            shares.push(1. - stale);
            *coefficient -= &loading * (1. - stale);
        }
        if cohort.probability > 0. && loading.amax() > 0. {
            truncation = truncation.max(stale);
        }
        weights.push(shares);
    }
    // F is the stable tail map. Eliminate lead terms backwards, then
    // propagate the unit impact forwards through the resulting lag maps.
    let mut f = Mat::zeros(n, n);
    for iterations in 1..=LIMIT {
        check_work(
            n.saturating_pow(3).saturating_mul(iterations * 8),
            "cohort tail",
        )?;
        let next = solve(&(&tail - &lead * &f), &lag)?;
        let mut residual = discrepancy(&next, &f)?;
        f = next;
        if residual >= TOL {
            continue;
        }
        stable(&f, &identity)?;
        // The selected lag root must be stable and forward deviations
        // must die under backward substitution (no bounded bubbles).
        let forward = solve(&(&tail - &lead * &f), &lead)?;
        stable(&forward, &identity)?;
        let mut maps = vec![Mat::zeros(n, n); h];
        for k in (0..h).rev() {
            let next = maps.get(k + 1).unwrap_or(&f);
            maps[k] = solve(
                &(&current[k] - &lead * next),
                if k == 0 { &identity } else { &lag },
            )?;
        }
        for k in 1..h {
            maps[k] = &maps[k] * &maps[k - 1];
        }
        let omitted = &f * &maps[h - 1];
        let scale = maps.iter().map(Mat::amax).fold(1., f64::max);
        truncation = truncation.max(omitted.amax() / scale);
        for k in 0..h {
            let lhs = &current[k] * &maps[k] - &lead * maps.get(k + 1).unwrap_or(&omitted);
            let rhs = if k == 0 {
                identity.clone()
            } else {
                &lag * &maps[k - 1]
            };
            residual = residual.max(discrepancy(&lhs, &rhs)?);
        }
        if residual > 1e-9 {
            return Err(failed("persistent sticky equilibrium residual"));
        }
        return finish(
            maps,
            &q,
            weights,
            iterations,
            residual,
            truncation,
            observations,
        )
        .map(InformationFit::Sticky);
    }
    Err(failed("sticky tail did not converge"))
}

pub(super) fn dispersed(
    transition: &[Vec<f64>],
    shock: &[Vec<f64>],
    common: &[Vec<f64>],
    private: &[Vec<f64>],
    feedback: &[Vec<f64>],
    h: usize,
    observations: Option<&[Vec<f64>]>,
) -> Result<InformationFit> {
    let n = transition.len();
    guard(n.saturating_mul(2), h)?;
    let k = n * h;
    check_work(
        k.saturating_pow(3).saturating_mul(24),
        "signal history projection",
    )?;
    let a = matrix(transition, n, n)?;
    let q = covariance(shock, n)?;
    let public = covariance(common, n)?;
    let noise = covariance(private, n)?;
    let coupling = matrix(feedback, n, n)?;
    let stationary = stable(&a, &q)?;
    // Signal histories put the most recent observation first. Private
    // noise affects the agent's denominator but vanishes in the population.
    let mut joint = Mat::zeros(k, k);
    let mut fundamental = Mat::zeros(n, k);
    let mut lag = stationary;
    for d in 0..h {
        fundamental.view_mut((0, d * n), (n, n)).copy_from(&lag);
        for j in 0..h - d {
            joint.view_mut((j * n, (j + d) * n), (n, n)).copy_from(&lag);
            joint
                .view_mut(((j + d) * n, j * n), (n, n))
                .copy_from(&lag.transpose());
        }
        lag = &a * lag;
    }
    let mut signals = joint.clone();
    for j in 0..h {
        let index = (j * n, j * n);
        let shared = joint.view(index, (n, n)) + &public;
        joint.view_mut(index, (n, n)).copy_from(&shared);
        signals
            .view_mut(index, (n, n))
            .copy_from(&(shared + &noise));
    }
    let factor = symmetric(&signals)
        .cholesky()
        .ok_or_else(|| failed("singular signal history"))?;
    let common_projection = factor.solve(&joint).transpose();
    // Reject a nonunique equilibrium even if a zero direct target would
    // leave the initial iterate unchanged. The eigenvalues of J S⁻¹ are
    // those of L⁻¹ J L⁻ᵀ where L is the signal Cholesky factor.
    let l = factor.l();
    let whitened = l
        .solve_lower_triangular(&joint)
        .and_then(|m| l.solve_lower_triangular(&m.transpose()))
        .ok_or_else(|| failed("singular common signal projection"))?;
    let modes = nalgebra::SymmetricEigen::try_new(symmetric(&whitened), f64::EPSILON, 2000)
        .ok_or_else(|| failed("unresolved common signal spectrum"))?;
    stable(
        &(&coupling * modes.eigenvalues.amax()),
        &Mat::identity(n, n),
    )?;
    let base = (Mat::identity(n, n) - &coupling) * fundamental;
    let direct = factor.solve(&base.transpose()).transpose();
    let mut average = Mat::zeros(n, k);
    for iterations in 1..=LIMIT {
        check_work(
            k.saturating_pow(2)
                .saturating_mul(n)
                .saturating_mul(2 * iterations),
            "dispersed projection",
        )?;
        let next = &direct + &coupling * &average * &common_projection;
        let residual = discrepancy(&next, &average)?;
        average = next;
        if residual >= TOL {
            continue;
        }
        let residual = residual.max(discrepancy(
            &(&average * &signals),
            &(&base + &coupling * &average * &joint),
        )?);
        if residual > 1e-9 {
            return Err(failed("persistent dispersed equilibrium residual"));
        }
        let mut maps = Vec::with_capacity(h);
        let mut response = Mat::zeros(n, n);
        for j in 0..h {
            let weight = average.view((0, j * n), (n, n));
            response = &response * &a + weight;
            let mut block = Mat::zeros(n, 2 * n);
            block.view_mut((0, 0), (n, n)).copy_from(&response);
            block.view_mut((0, n), (n, n)).copy_from(&weight);
            maps.push(block);
        }
        let scale = maps.iter().map(Mat::amax).fold(1., f64::max);
        let truncation = (&response * &a)
            .amax()
            .max((average.view((0, k - n), (n, n)) * &a).amax())
            / scale;
        let mut innovations = Mat::zeros(2 * n, 2 * n);
        innovations.view_mut((0, 0), (n, n)).copy_from(&q);
        innovations.view_mut((n, n), (n, n)).copy_from(&public);
        return finish(
            maps,
            &innovations,
            Vec::new(),
            iterations,
            residual,
            truncation,
            observations,
        )
        .map(InformationFit::Dispersed);
    }
    Err(failed(
        "dispersed moving-average fixed point did not converge",
    ))
}
