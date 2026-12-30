//! Matched shocks for power and size experiments.
//! Apply each row of shocks to both hypotheses. Split indices refer to
//! the simulated history, so a break can fall inside the discarded prefix.

use super::{
    Budget, Layout, Simulation, TimePair,
    validate::{memory, named, require},
};
use crate::{VarianceLaw, conditional_variance::standardize};
use finstack_quant_core::{Result, math::elementary::sin};
use std::f64::consts::TAU;

pub(super) fn layout(pair: TimePair, n: usize, budget: Budget) -> Result<Layout> {
    use TimePair::*;
    let split = |i| i > 0 && i < n;
    require(match pair {
        Root {
            rho,
            constant,
            trend,
            ..
        } => rho.abs() < 1. && constant.is_finite() && trend.is_finite(),
        Break {
            rho,
            at,
            level,
            trend,
        } => {
            rho.abs() < 1.
                && split(at)
                && level.is_finite()
                && trend.is_finite()
                && (level != 0. || trend != 0.)
        }
        Seasonal { period, rho } => period >= 2 && period < n && rho.abs() < 1.,
        Fourier { period, amplitude } => {
            period.is_finite() && period > 2. && amplitude.is_finite() && amplitude != 0.
        }
        Explosive { at, rho } => split(at) && rho.is_finite() && rho > 1.,
        Cointegrated { slope, rho } | Granger { slope, rho } => {
            slope.is_finite() && slope != 0. && rho.abs() < 1.
        }
        Panel {
            groups,
            rho,
            correlation,
        } => groups >= 2 && rho.abs() < 1. && (0.0..1.).contains(&correlation),
        NonGaussian { nu } => nu.is_finite() && nu > 2.,
        Heteroskedastic { at, scale } => {
            split(at) && scale.is_finite() && scale > 0. && scale.to_bits() != 1f64.to_bits()
        }
    })?;
    Ok(match pair {
        Cointegrated { .. } | Granger { .. } => named(2, &["x", "h0", "h1"]),
        Panel { groups, .. } => {
            memory(budget, n, groups.saturating_mul(3), 0)?;
            Layout {
                innovations: groups + 1,
                names: (1..=groups)
                    .flat_map(|i| [format!("h0_{i}"), format!("h1_{i}")])
                    .collect(),
            }
        }
        _ => named(1, &["h0", "h1"]),
    })
}
pub(super) fn simulate(pair: TimePair, z: &[Vec<f64>]) -> Result<Simulation> {
    use TimePair::*;
    let mut out = Simulation::default();
    let student = if let NonGaussian { nu } = pair {
        out.push("student_scale", ((nu - 2.) / nu).sqrt());
        standardize(VarianceLaw::StudentT { nu }, z)?
    } else {
        vec![]
    };
    let (mut a, mut b, mut x) = (0., 0., 0.);
    for (i, row) in z.iter().enumerate() {
        let e = row[0];
        let t = (i + 1) as f64;
        let prev = |lag: usize, j: usize| i.checked_sub(lag).map_or(0., |p| out.values[p][j]);
        let values = match pair {
            Root {
                rho,
                constant,
                trend,
                stationary_null,
            } => {
                a += e;
                b = rho * b + e;
                let mu = constant + t * trend;
                out.push("deterministic", mu);
                if stationary_null {
                    vec![b + mu, a + mu]
                } else {
                    vec![a + mu, b + mu]
                }
            }
            Break {
                rho,
                at,
                level,
                trend,
            } => {
                a = rho * a + e;
                let shift = if i >= at {
                    level + (i - at) as f64 * trend
                } else {
                    0.
                };
                out.push("shift", shift);
                vec![a, a + shift]
            }
            Seasonal { period, rho } => {
                let null = prev(period, 0);
                let alternative = rho * prev(period, 1);
                out.push("null_mean", null);
                out.push("alternative_mean", alternative);
                vec![null + e, alternative + e]
            }
            Fourier { period, amplitude } => {
                let shift = amplitude * sin(TAU * t / period);
                out.push("shift", shift);
                vec![e, e + shift]
            }
            Explosive { at, rho } => {
                a += e;
                let slope = if i >= at { rho } else { 1. };
                out.push("slope", slope);
                b = slope * b + e;
                vec![a, b]
            }
            Cointegrated { slope, rho } => {
                x += e;
                a += row[1];
                b = rho * b + row[1];
                out.push("spread", b);
                vec![x, a, slope * x + b]
            }
            Granger { slope, rho } => {
                a = rho * a + row[1];
                out.push("predictive_effect", slope * x);
                b = rho * b + slope * x + row[1];
                x = rho * x + e;
                vec![x, a, b]
            }
            Panel {
                groups,
                rho,
                correlation,
            } => {
                let common = correlation.sqrt() * e;
                let values = (0..groups)
                    .flat_map(|j| {
                        let draw = common + (1. - correlation).sqrt() * row[j + 1];
                        [prev(1, j * 2) + draw, rho * prev(1, j * 2 + 1) + draw]
                    })
                    .collect();
                out.push("common", common);
                values
            }
            NonGaussian { .. } => vec![e, student[i]],
            Heteroskedastic { at, scale } => {
                let sd = if i >= at { scale } else { 1. };
                out.push("scale", sd);
                vec![e, sd * e]
            }
        };
        out.values.push(values);
    }
    Ok(out)
}
