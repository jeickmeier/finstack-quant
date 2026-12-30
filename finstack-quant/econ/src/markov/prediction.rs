//! Conditional paths draw the full terminal lag history before any future regime.
//!
//! Propagate state probabilities exactly, separately from simulated outcomes.
//! The predictor scenario and parameter estimates are fixed across paths.
//! Retained draws preserve path order for cross-horizon comparisons.

use super::{filter::Data, model::*};
use finstack_quant_core::math::summation::scaled_dot;
use finstack_quant_core::{
    Result,
    math::{
        elementary::exp,
        random::Pcg64Rng,
        stats::{mean, quantile_sorted, std_dev},
    },
};

fn categorical(row: &[f64], rng: &mut Pcg64Rng) -> usize {
    let mut u = rng.uniform();
    let mut last = 0;
    for (i, &p) in row.iter().enumerate() {
        if p > 0. {
            last = i;
        }
        if u < p {
            return i;
        }
        u -= p;
    }
    last
}

pub(super) fn simulate(
    data: &Data<'_>,
    model: &SwitchingParameters,
    terminal: &[f64],
    period: i32,
    request: &SwitchingForecast,
) -> Result<SwitchingPrediction> {
    let k = model.coefficients.len();
    let h = request.horizon;
    let simulation = request.simulation;
    let b = simulation.replications;
    let p = data.p;
    let d = data.width;
    let weights = terminal.iter().copied().map(exp).collect::<Vec<_>>();
    let mut prob = vec![0.; k];
    for (i, &w) in weights.iter().enumerate() {
        prob[i % k] += w;
    }
    let mut probabilities = Vec::with_capacity(h);
    for _ in 0..h {
        prob = model.advance(&prob);
        probabilities.push(prob.clone());
    }
    let mut values = vec![0.; h * b];
    let mut past = vec![0.; p];
    for draw in 0..b {
        // Stream assignment is independent of retention, batching or worker order.
        let mut rng = Pcg64Rng::new(u64::from(simulation.seed), draw as u64);
        let mut code = categorical(&weights, &mut rng);
        let mut state = code % k;
        for (lag, v) in past.iter_mut().enumerate() {
            let t = data.y.len() - lag - 1;
            *v = data.y[t] - model.mean_at(code % k, &data.x[t * d..(t + 1) * d]);
            code /= k;
        }
        for step in 0..h {
            state = categorical(&model.transition[state], &mut rng);
            let base = model.mean_at(state, &request.x[step * d..(step + 1) * d]);
            let deviation = scaled_dot(model.slopes(state), &past)?
                + rng.normal(0., model.variance(state).sqrt())?;
            let value = base + deviation;
            if !value.is_finite() {
                return Err(failed("nonfinite switching forecast path"));
            }
            values[draw * h + step] = value;
            if p != 0 {
                past.rotate_right(1);
                past[0] = deviation;
            }
        }
    }
    let tail = (1. - request.level) * 0.5;
    let empty = || failed("missing switching prediction sample");
    let mut out = SwitchingPrediction {
        periods: (1..=h).map(|s| period + s as i32).collect(),
        level: request.level,
        simulation,
        probabilities,
        mean: Vec::with_capacity(h),
        standard_deviation: Vec::with_capacity(h),
        lower: Vec::with_capacity(h),
        median: Vec::with_capacity(h),
        upper: Vec::with_capacity(h),
        draws: simulation
            .retain_draws
            .then(|| values.chunks_exact(h).map(<[f64]>::to_vec).collect()),
    };
    let mut column = Vec::with_capacity(b);
    for step in 0..h {
        column.clear();
        column.extend(values[step..].iter().step_by(h).copied());
        out.mean.push(mean(&column)?.ok_or_else(empty)?);
        out.standard_deviation
            .push(std_dev(&column)?.ok_or_else(empty)?);
        column.sort_unstable_by(f64::total_cmp);
        out.lower
            .push(quantile_sorted(&column, tail)?.ok_or_else(empty)?);
        out.median
            .push(quantile_sorted(&column, 0.5)?.ok_or_else(empty)?);
        out.upper
            .push(quantile_sorted(&column, 1. - tail)?.ok_or_else(empty)?);
    }
    Ok(out)
}
