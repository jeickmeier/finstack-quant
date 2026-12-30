//! Gaussian regression EM starts followed by exact stationary-initialized likelihood.
//! State means and the predictors are standardized on the training prefix only.
//!
//! The final likelihood uses all state histories required by the centered
//! autoregression. Resolve label ambiguity on the training sample before
//! publishing equations in observation units.

use super::{
    filter::{Data, Smooth},
    model::*,
};
use crate::{
    MAX_WORK, check_finite,
    optimize::minimize,
    scale::Standardized,
    seasonal_arima::pacf,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log},
        stats::LeastSquares,
        summation::neumaier_sum,
    },
};
use std::cell::Cell;

const EM_STEPS: usize = 6;
const MIN_VARIANCE: f64 = 1e-10;
const MIN_TRANSITION: f64 = 1e-8;

// Drop exactly zero posterior weights, since Core requires positive weights.
// All supported rows enter the WLS solve without thresholding.
fn weighted(data: &Data<'_>, posterior: &[Vec<f64>], state: usize) -> Result<(Vec<f64>, f64, f64)> {
    let mut x = Vec::with_capacity(data.x.len());
    let mut y = Vec::with_capacity(data.y.len());
    let mut w = Vec::with_capacity(data.y.len());
    for (t, row) in posterior.iter().enumerate() {
        if row[state] > 0. {
            y.push(data.y[t + data.p]);
            x.extend_from_slice(&data.x[(t + data.p) * data.width..(t + data.p + 1) * data.width]);
            w.push(row[state]);
        }
    }
    let mass = neumaier_sum(w.iter().copied())?;
    if mass <= (data.width + 1) as f64 {
        return Err(failed(
            "insufficient effective observations in a switching state",
        ));
    }
    let fit = LeastSquares::fit(&x, data.width, &y, true, Some(&w))?;
    let ss = neumaier_sum(w.iter().zip(fit.residuals()).map(|(v, e)| v * e * e))?;
    Ok((fit.coefficients().to_vec(), ss, mass))
}

fn start(spec: &SwitchingSpec, pooled: &LeastSquares, mode: usize) -> SwitchingParameters {
    let k = spec.regimes;
    let mut coefficients = vec![pooled.coefficients().to_vec(); k];
    let mut transition = vec![vec![0.2 / (k - 1) as f64; k]; k];
    let variance =
        pooled.residuals().iter().map(|v| v * v).sum::<f64>() / pooled.residuals().len() as f64;
    let mut variances = vec![variance; spec.var_count()];
    for (i, row) in coefficients.iter_mut().enumerate() {
        let pos = 2. * i as f64 / (k - 1) as f64 - 1.;
        transition[i][i] = 0.8;
        if mode == 1 && spec.switching_variance {
            variances[i] *= exp(1.4 * pos);
        }
        if mode == 2 {
            for b in &mut row[1..] {
                *b += 0.6 * variance.sqrt() * pos / (spec.names.len() as f64).sqrt();
            }
        } else {
            row[0] += if mode == 1 { 0.15 } else { 0.85 } * variance.sqrt() * pos;
        }
    }
    SwitchingParameters {
        transition,
        coefficients,
        variances,
        ar: vec![],
    }
}

fn update(data: &Data<'_>, model: &mut SwitchingParameters, smooth: Smooth) -> Result<()> {
    let mut pooled = 0.;
    for (i, row) in smooth.counts.iter().enumerate() {
        let total = neumaier_sum(row.iter().copied())?;
        if total <= 0. {
            return Err(failed("empty EM transition row"));
        }
        for (p, v) in model.transition[i].iter_mut().zip(row) {
            *p = v / total;
        }
        let (coefficients, ss, mass) = weighted(data, &smooth.states, i)?;
        model.coefficients[i] = coefficients;
        pooled += ss;
        if model.variances.len() > 1 {
            model.variances[i] = ss / mass;
        }
    }
    if model.variances.len() == 1 {
        model.variances[0] = pooled / data.y.len() as f64;
    }
    if model.variances.iter().any(|v| *v <= MIN_VARIANCE) {
        return Err(failed("collapsed EM variance"));
    }
    Ok(())
}

fn initialize(
    data: &Data<'_>,
    mut model: SwitchingParameters,
    spec: &SwitchingSpec,
) -> Result<Vec<f64>> {
    // The warm-up is ordinary regression EM with a freely estimated initial
    // distribution. The final likelihood includes the stationary initial mass.
    let mut initial = vec![1. / spec.regimes as f64; spec.regimes];
    for _ in 0..EM_STEPS {
        let smooth = data.forward(&model, &initial, true)?.smooth()?;
        initial.clone_from(&smooth.states[0]);
        update(data, &mut model, smooth)?;
    }
    let mut params = model.coefficients.into_iter().flatten().collect::<Vec<_>>();
    params.extend(model.variances.into_iter().map(log));
    for row in model.transition {
        let base = log(row[spec.regimes - 1]);
        params.extend(row[..spec.regimes - 1].iter().map(|v| log(*v) - base));
    }
    params.resize(params.len() + spec.ar_count() * spec.lags, 0.);
    check_finite(&params)?;
    Ok(params)
}

fn parameters(spec: &SwitchingSpec, z: &[f64]) -> SwitchingParameters {
    let k = spec.regimes;
    let width = spec.names.len() + 1;
    let first = k * width;
    let second = first + spec.var_count();
    let third = second + k * (k - 1);
    let coefficients = z[..first]
        .chunks_exact(width)
        .map(<[f64]>::to_vec)
        .collect();
    let variances = z[first..second].iter().copied().map(exp).collect();
    let transition = z[second..third]
        .chunks_exact(k - 1)
        .map(|row| {
            let scale = row.iter().copied().fold(0., f64::max);
            let mut p = row.iter().map(|v| exp(v - scale)).collect::<Vec<_>>();
            p.push(exp(-scale));
            let total = p.iter().sum::<f64>();
            for v in &mut p {
                *v /= total;
            }
            p
        })
        .collect();
    let ar = z[third..]
        .chunks_exact(spec.lags.max(1))
        .map(pacf)
        .collect();
    SwitchingParameters {
        coefficients,
        variances,
        transition,
        ar,
    }
}

fn score_norm(z: &[f64], objective: &impl Fn(&[f64]) -> f64) -> Result<f64> {
    // Independent symmetric derivative with Richardson correction, larger than
    // the optimizer's search probes, applied to the per-observation objective.
    let mut point = z.to_vec();
    let mut norm = 0_f64;
    for (i, &v) in z.iter().enumerate() {
        let mut derivative = |h: f64| {
            point[i] = v + h;
            let high = objective(&point);
            point[i] = v - h;
            let low = objective(&point);
            point[i] = v;
            (high - low) / (2. * h)
        };
        let h = 1e-4 * v.abs().max(1.);
        let g = (4. * derivative(h / 2.) - derivative(h)) / 3.;
        if !g.is_finite() {
            return Err(failed("invalid derivative at switching optimum"));
        }
        norm = norm.max(g.abs());
    }
    Ok(norm)
}

fn supported(data: &Data<'_>, m: &SwitchingParameters) -> Result<()> {
    if m.variances.iter().any(|v| *v <= MIN_VARIANCE)
        || m.transition.iter().flatten().any(|p| *p <= MIN_TRANSITION)
    {
        return Err(failed(
            "switching optimum lies on a variance or transition boundary",
        ));
    }
    for row in &m.ar {
        if ar_radius(row)? >= ROOT_LIMIT {
            return Err(failed(
                "switching AR optimum lies on a stationarity boundary",
            ));
        }
    }
    let smooth = data.forward(m, &m.stationary()?, true)?.smooth()?;
    for i in 0..m.coefficients.len() {
        let (_, _, mass) = weighted(data, &smooth.states, i)?;
        if mass <= (data.width + 1 + if m.ar.len() > 1 { data.p } else { 0 }) as f64 {
            return Err(failed("unsupported state-specific AR slopes"));
        }
        for j in 0..i {
            if (m.variance(i) - m.variance(j)).abs() < 1e-6
                && m.coefficients[i]
                    .iter()
                    .chain(m.slopes(i))
                    .zip(m.coefficients[j].iter().chain(m.slopes(j)))
                    .all(|(a, b)| (a - b).abs() < 1e-6)
            {
                return Err(failed("indistinguishable switching equations"));
            }
        }
    }
    Ok(())
}

fn restore(
    m: SwitchingParameters,
    y: &Standardized,
    x: &[Standardized],
) -> Result<SwitchingParameters> {
    let mut states = (0..m.coefficients.len()).collect::<Vec<_>>();
    states.sort_by(|&a, &b| {
        m.coefficients[a][0]
            .total_cmp(&m.coefficients[b][0])
            .then_with(|| m.variance(a).total_cmp(&m.variance(b)))
    });
    let mut coefficients = Vec::with_capacity(states.len());
    let mut transition = Vec::with_capacity(states.len());
    for &i in &states {
        let mut b = vec![y.inverse(m.coefficients[i][0])?];
        for (&slope, col) in m.coefficients[i][1..].iter().zip(x) {
            let value = slope * y.scale / col.scale;
            b[0] -= value * col.location;
            b.push(value);
        }
        coefficients.push(b);
        transition.push(states.iter().map(|&j| m.transition[i][j]).collect());
    }
    let variances = states
        .iter()
        .take(m.variances.len())
        .map(|&i| m.variance(i) * y.scale * y.scale)
        .collect::<Vec<_>>();
    if variances.iter().any(|v| *v <= 0.) {
        return Err(failed("state variance below representable range"));
    }
    check_finite(coefficients.iter().flatten().chain(&variances))?;
    let ar = states
        .iter()
        .take(m.ar.len())
        .map(|&i| m.slopes(i).to_vec())
        .collect();
    Ok(SwitchingParameters {
        coefficients,
        transition,
        variances,
        ar,
    })
}

pub(super) fn fit(
    spec: &SwitchingSpec,
    h: usize,
) -> Result<(SwitchingParameters, usize, usize, Option<f64>)> {
    let n = spec.training();
    let k = spec.regimes;
    let p = spec.lags;
    let d = spec.names.len();
    let y = Standardized::new(&spec.y[..n])?;
    let mut x = spec.x[..n * d].to_vec();
    let mut scales = Vec::with_capacity(d);
    for j in 0..d {
        let column = x.chunks_exact(d).map(|row| row[j]).collect::<Vec<_>>();
        let scale = Standardized::new(&column)?;
        for (row, &v) in x.chunks_exact_mut(d).zip(&scale.values) {
            row[j] = v;
        }
        scales.push(scale);
    }
    let regression = Data {
        y: &y.values,
        x: &x,
        width: d,
        histories: k,
        p: 0,
    };
    let data = Data {
        histories: h,
        p,
        ..regression
    };
    let pooled = LeastSquares::fit(&x, d, &y.values, true, None)?;
    let work = Cell::new(0_usize);
    let per_call = h * (n - p) * (k + p + d + 2);
    let objective = |z: &[f64]| {
        work.set(work.get().saturating_add(per_call));
        if work.get() > MAX_WORK || z.iter().any(|v| !v.is_finite()) {
            return f64::INFINITY;
        }
        let m = parameters(spec, z);
        if m.variances.iter().any(|v| !v.is_finite() || *v <= 0.) {
            return f64::INFINITY;
        }
        m.stationary()
            .and_then(|pi| data.forward(&m, &pi, false))
            .map_or(f64::INFINITY, |f| -f.log_likelihood / (n - p) as f64)
    };
    let mut best = None;
    let mut min = f64::INFINITY;
    for mode in 0..3 {
        if (mode == 1 && !spec.switching_variance) || (mode == 2 && d == 0) {
            continue;
        }
        let Ok(z) = initialize(&regression, start(spec, &pooled, mode), spec) else {
            continue;
        };
        let Ok(opt) = minimize(&z, objective) else {
            continue;
        };
        if opt.value >= min {
            continue;
        }
        let m = parameters(spec, &opt.point);
        let score = score_norm(&opt.point, &objective)?;
        if score > 1e-5 || supported(&data, &m).is_err() {
            continue;
        }
        min = opt.value;
        best = Some((m, opt.iterations, score));
    }
    crate::check_work(work.get(), "switching likelihood evaluations")?;
    let (m, iterations, score) = best.ok_or_else(|| {
        failed("no converged interior switching model with distinct supported states")
    })?;
    Ok((restore(m, &y, &scales)?, EM_STEPS, iterations, Some(score)))
}
