//! Conditional expected variance, including nonlinear moment checks.
//!
//! For log models the recursion alone predicts log variance. Accumulate
//! exponential moment corrections before reporting mean variance, and retain
//! only the finite prefix if the shock law rules out a later expectation.

use super::{
    ConditionalVarianceSpec, VarianceModel as Model,
    density::Moment,
    dynamics::{Engine, State},
};
use crate::check_work;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        random::{Pcg64Rng, path_stream},
        summation::NeumaierAccumulator,
    },
};

// Coefficients of each future standardized innovation in log variance.
// Their exponential moments multiply under the specified iid shock law.
fn exposure(engine: &Engine<'_>, prior: &[(f64, f64)]) -> Option<(f64, f64)> {
    let j = prior.len();
    match &engine.params.model {
        Model::Egarch { alpha, gamma, beta } => {
            let mut a = alpha.get(j).copied().unwrap_or_default();
            let mut g = gamma.get(j).copied().unwrap_or_default();
            for (b, (x, y)) in beta.iter().zip(prior.iter().rev()) {
                a += b * x;
                g += b * y;
            }
            Some((a, g))
        }
        Model::Fiegarch {
            alpha, gamma, beta, ..
        } => {
            let d = engine.weights.get(j).copied().unwrap_or_default();
            let (a, g) = prior.last().copied().unwrap_or_default();
            Some((alpha * d + beta * a, gamma * d + beta * g))
        }
        _ => None,
    }
}

fn simulate(
    engine: &Engine<'_>,
    history: &[State],
    spec: &ConditionalVarianceSpec,
    steps: usize,
) -> Result<Vec<Option<f64>>> {
    let width = engine.params.model.memory();
    let work = steps.saturating_mul(width).saturating_mul(spec.paths);
    check_work(work, "conditional variance simulations")?;
    let mut sums = vec![NeumaierAccumulator::new(); steps];
    let mut states = Vec::with_capacity(history.len() + steps);
    for path in 0..spec.paths {
        let mut rng = Pcg64Rng::new(u64::from(spec.seed), path_stream(path as u64));
        states.clear();
        states.extend_from_slice(history);
        for (j, sum) in sums.iter_mut().enumerate() {
            let mut next = engine.next(&states)?;
            sum.add(next.variance)?;
            if j + 1 < steps {
                let shock = engine.density.draw(&mut rng)?;
                next.residual = Some(shock * next.variance.sqrt());
                states.push(next);
            }
        }
    }
    sums.iter()
        .map(|s| Ok(Some(s.get_total()? / spec.paths as f64)))
        .collect()
}

pub(super) fn predict(
    engine: &Engine<'_>,
    history: &[State],
    spec: &ConditionalVarianceSpec,
    warnings: &mut Vec<String>,
) -> Result<(Vec<Option<f64>>, usize)> {
    let model = &engine.params.model;
    let past = &history[history.len().saturating_sub(model.memory())..];
    let mut simulation = matches!(model,Model::Aparch{delta,..} if delta.to_bits()!=2_f64.to_bits())
        && spec.horizon > 1;
    let mut adjustments = vec![0.];
    let mut impulse = Vec::new();
    let mut log_adjustment = 0.;
    for _ in 1..spec.horizon {
        if let Some((a, g)) = exposure(engine, &impulse) {
            impulse.push((a, g));
            match engine.density.exponential_moment(a, g)? {
                Moment::Analytic(value) => log_adjustment += value,
                Moment::Simulate => simulation = true,
                Moment::Divergent => {
                    warnings.push(format!(
                        "Infinite expected variance from horizon {} under the specified shock law",
                        adjustments.len() + 1
                    ));
                    break;
                }
            }
        }
        adjustments.push(log_adjustment);
    }
    let (mut values, paths) = if simulation {
        (simulate(engine, past, spec, adjustments.len())?, spec.paths)
    } else {
        let mut states = past.to_vec();
        let mut values = Vec::with_capacity(spec.horizon);
        for correction in adjustments {
            let next = engine.next(&states)?;
            let variance = if correction.abs() > 0. {
                exp(log(next.variance) + correction)
            } else {
                next.variance
            };
            if !variance.is_finite() || variance <= 0. {
                return Err(Error::Computation(
                    "conditional variance forecast exceeds numerical range".into(),
                ));
            }
            values.push(Some(variance));
            // For log models this is the path of E[log h], not log E[h].
            states.push(next);
        }
        (values, 0)
    };
    values.resize(spec.horizon, None);
    Ok((values, paths))
}
