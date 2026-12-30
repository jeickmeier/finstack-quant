//! Recursion state shared by fixed likelihoods, estimation and forecasts.
//!
//! Each state holds variance before the current shock. A missing residual
//! in a forecast state stands for integration over the shock distribution.
//! Pre-sample lags reuse the initial variance and the law's symmetric moments.

use super::{ConditionalVarianceSpec, VarianceLaw, VarianceModel as Model, density::Density};
use crate::{check_finite, check_work, ensure_finite_computation};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log, pow},
        summation::neumaier_sum,
    },
};

#[derive(Clone)]
pub(super) struct Parameters {
    pub(super) model: Model,
    pub(super) distribution: VarianceLaw,
    pub(super) omega: f64,
    pub(super) mean: f64,
}

impl Parameters {
    pub(super) fn from_spec(spec: &ConditionalVarianceSpec) -> Self {
        Self {
            model: spec.model.clone(),
            distribution: spec.distribution,
            omega: spec.omega,
            mean: spec.mean,
        }
    }
}

impl Model {
    pub(crate) fn memory(&self) -> usize {
        match self {
            Self::Arch { alpha } => alpha.len(),
            Self::Garch { alpha, beta } => alpha.len().max(beta.len()),
            Self::Gjr { alpha, beta, gamma }
            | Self::Egarch { alpha, beta, gamma }
            | Self::Aparch {
                alpha, beta, gamma, ..
            } => alpha.len().max(beta.len()).max(gamma.len()),
            Self::Igarch { .. } | Self::Component { .. } => 1,
            Self::Figarch { truncation, .. } | Self::Fiegarch { truncation, .. } => *truncation,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct State {
    pub(super) variance: f64,
    pub(super) component: f64,
    // Missing shocks mean that a conditional expectation is required.
    pub(super) residual: Option<f64>,
}
impl State {
    fn square(self) -> f64 {
        self.residual.map_or(self.variance, |r| r * r)
    }
    fn effect(self, alpha: f64, gamma: f64, center: f64) -> f64 {
        self.residual.map_or(0., |r| {
            let z = r / self.variance.sqrt();
            alpha * (z.abs() - center) + gamma * z
        })
    }
}

pub(super) struct Trace {
    pub(super) states: Vec<State>,
    pub(super) terms: Vec<f64>,
}

pub(super) struct Engine<'a> {
    pub(super) params: &'a Parameters,
    pub(super) density: Density,
    pub(super) persistence: f64,
    pub(super) weights: Vec<f64>,
    pub(super) initial: State,
}

fn invalid() -> Error {
    Error::Validation("invalid conditional variance lags, slopes, power or persistence".into())
}
fn slopes(alpha: &[f64]) -> bool {
    !alpha.is_empty() && alpha.iter().all(|x| x.is_finite() && *x >= 0.)
}
fn stable_log_ar(beta: &[f64]) -> Result<()> {
    if beta.is_empty() {
        return Err(invalid());
    }
    check_work(
        beta.len().saturating_pow(2),
        "EGARCH reflection coefficients",
    )?;
    let mut ar = beta.to_vec();
    while let Some(last) = ar.pop() {
        if !last.is_finite() || last.abs() >= 1. {
            return Err(invalid());
        }
        let old = ar.clone();
        for (v, other) in ar.iter_mut().zip(old.iter().rev()) {
            *v = (*v + last * other) / (1. - last * last);
        }
    }
    Ok(())
}

fn setup(model: &Model, law: &Density) -> Result<(f64, Vec<f64>)> {
    let mut weights = vec![];
    let persistence = match model {
        Model::Arch { alpha } if slopes(alpha) => neumaier_sum(alpha.iter().copied())?,
        Model::Garch { alpha, beta } if slopes(alpha) && slopes(beta) => {
            neumaier_sum(alpha.iter().chain(beta).copied())?
        }
        Model::Gjr { alpha, beta, gamma }
            if slopes(alpha)
                && slopes(beta)
                && alpha.len() == gamma.len()
                && alpha.iter().zip(gamma).all(|(a, g)| a + g >= 0.) =>
        {
            neumaier_sum(
                alpha
                    .iter()
                    .zip(gamma)
                    .map(|(a, g)| a + 0.5 * g)
                    .chain(beta.iter().copied()),
            )?
        }
        Model::Egarch { alpha, beta, gamma } if !alpha.is_empty() && alpha.len() == gamma.len() => {
            check_finite(alpha.iter().chain(gamma))?;
            stable_log_ar(beta)?;
            neumaier_sum(beta.iter().copied())?
        }
        Model::Aparch {
            alpha,
            beta,
            gamma,
            delta,
        } if slopes(alpha)
            && slopes(beta)
            && alpha.len() == gamma.len()
            && gamma.iter().all(|g| g.abs() < 1.)
            && *delta > 0.
            && delta.is_finite() =>
        {
            let moment = law.power_moment(*delta)?;
            weights = gamma
                .iter()
                .map(|g| 0.5 * moment * (pow(1. - g, *delta) + pow(1. + g, *delta)))
                .collect();
            neumaier_sum(
                alpha
                    .iter()
                    .zip(&weights)
                    .map(|(a, w)| a * w)
                    .chain(beta.iter().copied()),
            )?
        }
        Model::Igarch { alpha } if *alpha > 0. && *alpha <= 1. => return Ok((1., weights)),
        Model::Component {
            alpha,
            beta,
            rho,
            phi,
            initial_component,
        } if *alpha >= 0.
            && *beta >= 0.
            && *phi >= 0.
            && phi <= beta
            && *rho > alpha + beta
            && *rho < 1.
            && *initial_component > 0.
            && initial_component.is_finite() =>
        {
            *rho
        }
        Model::Figarch {
            phi,
            beta,
            d,
            truncation,
        } if *truncation > 0
            && *d > 0.
            && *d < 1.
            && *phi >= 0.
            && *phi <= 0.5 * (1. - d)
            && *beta >= 0.
            && *beta < 1.
            && *beta <= d + phi =>
        {
            // Truncated ARCH(infinity) weights of 1 − (1−phi L)(1−L)^d / (1−beta L).
            let mut previous = *d;
            let mut lambda = d + phi - beta;
            weights.push(lambda);
            for j in 2..=*truncation {
                let delta = previous * (j as f64 - 1. - d) / j as f64;
                lambda = beta * lambda + delta - phi * previous;
                if lambda < 0. {
                    return Err(invalid());
                }
                weights.push(lambda);
                previous = delta;
            }
            *d
        }
        Model::Fiegarch {
            alpha,
            gamma,
            beta,
            d,
            truncation,
        } if *truncation > 0
            && *d > 0.
            && *d < 0.5
            && beta.abs() < 1.
            && alpha.is_finite()
            && gamma.is_finite() =>
        {
            let mut weight = 1.;
            for j in 0..*truncation {
                weights.push(weight);
                weight *= (j as f64 + d) / (j as f64 + 1.);
            }
            *d
        }
        _ => return Err(invalid()),
    };
    if !persistence.is_finite() || persistence >= 1. {
        return Err(invalid());
    }
    Ok((persistence, weights))
}

impl<'a> Engine<'a> {
    pub(super) fn new(params: &'a Parameters, initial_variance: f64) -> Result<Self> {
        let omega = params.omega;
        if !params.mean.is_finite()
            || !omega.is_finite()
            || match params.model {
                Model::Egarch { .. } | Model::Fiegarch { .. } => false,
                Model::Igarch { .. } => omega < 0.,
                _ => omega <= 0.,
            }
        {
            return Err(invalid());
        }
        let density = Density::new(params.distribution)?;
        let (persistence, weights) = setup(&params.model, &density)?;
        let component = if let Model::Component {
            initial_component, ..
        } = params.model
        {
            initial_component
        } else {
            0.
        };
        Ok(Self {
            params,
            density,
            persistence,
            weights,
            initial: State {
                variance: initial_variance,
                component,
                residual: None,
            },
        })
    }

    pub(super) fn next(&self, history: &[State]) -> Result<State> {
        let lag = |j: usize| {
            history
                .len()
                .checked_sub(j + 1)
                .map_or(self.initial, |i| history[i])
        };
        let prev = lag(0);
        let shock = |a: &[f64]| {
            a.iter()
                .enumerate()
                .map(|(j, a)| a * lag(j).square())
                .sum::<f64>()
        };
        let level = |b: &[f64]| {
            b.iter()
                .enumerate()
                .map(|(j, b)| b * lag(j).variance)
                .sum::<f64>()
        };
        let w = self.params.omega;
        let mut component = 0.;
        let variance = match &self.params.model {
            Model::Arch { alpha } => w + shock(alpha),
            Model::Garch { alpha, beta } => w + shock(alpha) + level(beta),
            Model::Gjr { alpha, beta, gamma } => {
                let shocks = alpha
                    .iter()
                    .zip(gamma)
                    .enumerate()
                    .map(|(j, (a, g))| {
                        let state = lag(j);
                        let negative = state.residual.map_or(0.5, |r| f64::from(r < 0.));
                        (a + g * negative) * state.square()
                    })
                    .sum::<f64>();
                w + shocks + level(beta)
            }
            Model::Igarch { alpha } => w + alpha * prev.square() + (1. - alpha) * prev.variance,
            Model::Egarch { alpha, gamma, beta } => {
                let shocks = alpha
                    .iter()
                    .zip(gamma)
                    .enumerate()
                    .map(|(j, (&a, &g))| lag(j).effect(a, g, self.density.abs_mean))
                    .sum::<f64>();
                let lagged = beta
                    .iter()
                    .enumerate()
                    .map(|(j, b)| b * log(lag(j).variance))
                    .sum::<f64>();
                exp(w + shocks + lagged)
            }
            Model::Aparch {
                alpha,
                beta,
                gamma,
                delta,
            } => {
                let shocks = alpha
                    .iter()
                    .zip(gamma)
                    .enumerate()
                    .map(|(j, (a, g))| {
                        let state = lag(j);
                        a * match state.residual {
                            Some(r) => pow(r.abs() - g * r, *delta),
                            None => self.weights[j] * pow(state.variance, 0.5 * delta),
                        }
                    })
                    .sum::<f64>();
                let lagged = beta
                    .iter()
                    .enumerate()
                    .map(|(j, b)| b * pow(lag(j).variance, 0.5 * delta))
                    .sum::<f64>();
                pow(w + shocks + lagged, 2. / delta)
            }
            Model::Component {
                alpha,
                beta,
                rho,
                phi,
                ..
            } => {
                component = w + rho * prev.component + phi * (prev.square() - prev.variance);
                if !component.is_finite() || component <= 0. {
                    return Err(Error::Validation("nonpositive permanent variance".into()));
                }
                component
                    + alpha * (prev.square() - prev.component)
                    + beta * (prev.variance - prev.component)
            }
            Model::Figarch { beta, .. } => w / (1. - beta) + shock(&self.weights),
            Model::Fiegarch {
                alpha, gamma, beta, ..
            } => {
                let effects = self
                    .weights
                    .iter()
                    .enumerate()
                    .map(|(j, d)| d * lag(j).effect(*alpha, *gamma, self.density.abs_mean))
                    .sum::<f64>();
                exp(w + beta * (log(prev.variance) - w) + effects)
            }
        };
        if !variance.is_finite() || variance <= 0. {
            return Err(Error::Computation(
                "conditional variance is nonpositive or unresolved".into(),
            ));
        }
        Ok(State {
            variance,
            component,
            residual: None,
        })
    }

    pub(super) fn filter(&self, y: &[f64]) -> Result<Trace> {
        let mut states = Vec::with_capacity(y.len());
        let mut terms = Vec::with_capacity(y.len());
        for &v in y {
            let mut state = if states.is_empty() {
                self.initial
            } else {
                self.next(&states)?
            };
            let e = v - self.params.mean;
            let z = ensure_finite_computation(
                e / state.variance.sqrt(),
                "nonfinite volatility residual",
            )?;
            terms.push(self.density.log_pdf(z)? - 0.5 * log(state.variance));
            state.residual = Some(e);
            states.push(state);
        }
        Ok(Trace { states, terms })
    }
}
