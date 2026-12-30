//! Dimension, parameter and work checks before drawing innovations.
//! The row count includes burn-in. Charge workspace for the full
//! latent history even when a mask suppresses most reported values.

use super::{Budget, Layout, TimeCycle, TimeDesign, TimeTransition, TimeWeights, invalid, pairs};
use crate::{
    check_finite,
    conditional_variance::{standardize, variance_path},
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::Result;

pub(super) fn require(valid: bool) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(invalid("invalid time-series parameters or dimensions"))
    }
}
pub(super) fn memory(budget: Budget, rows: usize, width: usize, extra: usize) -> Result<()> {
    budget.workspace(
        rows.saturating_mul(80usize.saturating_add(width.saturating_mul(24)))
            .saturating_add(width.saturating_mul(64))
            .saturating_add(extra.saturating_mul(16)),
    )
}
fn work(budget: Budget, rows: usize, order: usize, setup: usize) -> Result<()> {
    budget.work(
        rows.saturating_mul(order.saturating_add(12))
            .saturating_add(setup),
        "time-series simulation",
    )
}
fn quantile_cost(distribution: crate::VarianceLaw) -> usize {
    match distribution {
        crate::VarianceLaw::Normal => 0,
        crate::VarianceLaw::GeneralizedError { shape }
            if shape.to_bits() == 1f64.to_bits() || shape.to_bits() == 2f64.to_bits() =>
        {
            0
        }
        _ => 2048,
    }
}
fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.
}
fn cycle_ok(c: &TimeCycle) -> bool {
    c.period.is_finite()
        && c.period > 2.
        && c.modulus > 0.
        && c.modulus < ROOT_LIMIT
        && positive(c.sigma)
}
fn matrix(a: &[Vec<f64>], rows: usize, cols: usize) -> Result<()> {
    require(a.len() == rows && a.iter().all(|r| r.len() == cols))?;
    check_finite(a.iter().flatten())
}
pub(super) fn named(count: usize, names: &[&str]) -> Layout {
    Layout {
        innovations: count,
        names: names.iter().map(|s| (*s).to_string()).collect(),
    }
}

pub(in crate::generators) fn layout(
    design: &TimeDesign,
    rows: usize,
    budget: Budget,
) -> Result<Layout> {
    use TimeDesign::*;
    memory(budget, rows, 2, 0)?;
    let single = |n| named(n, &["y"]);
    Ok(match design {
        Arima {
            ar,
            ma,
            d,
            seasonal_ar,
            seasonal_ma,
            period,
            intercept,
            sigma,
        } => {
            require(
                *d <= 2
                    && positive(*sigma)
                    && intercept.is_finite()
                    && (*period > 1
                        || (*period == 1 && seasonal_ar.is_empty() && seasonal_ma.is_empty())),
            )?;
            let p = ar
                .len()
                .saturating_add(period.saturating_mul(seasonal_ar.len()));
            let q = ma
                .len()
                .saturating_add(period.saturating_mul(seasonal_ma.len()));
            let order = p.saturating_add(q);
            memory(budget, rows, 3, order.saturating_add(p.saturating_pow(2)))?;
            work(
                budget,
                rows,
                order.saturating_mul(4),
                p.saturating_pow(3)
                    .saturating_mul(8)
                    .saturating_add(order.saturating_mul(257))
                    .saturating_add(ma.len().saturating_mul(seasonal_ma.len())),
            )?;
            check_finite(ar.iter().chain(ma).chain(seasonal_ar).chain(seasonal_ma))?;
            single(1)
        }
        Ar2Peak { cycle } => {
            require(cycle_ok(cycle))?;
            single(1)
        }
        TrendCycle {
            drift,
            trend_sigma,
            cycle,
            noise_sigma,
        } => {
            check_finite([drift, trend_sigma, noise_sigma])?;
            require(cycle_ok(cycle) && *trend_sigma >= 0. && *noise_sigma >= 0.)?;
            single(3)
        }
        LaggedPair { lag, gain, sigma } => {
            check_finite([gain, sigma])?;
            require(*lag < rows && *sigma >= 0.)?;
            named(2, &["x", "y"])
        }
        StateSpace {
            initial,
            transition,
            process,
            measurement,
            noise,
            drift,
            offset,
        } => {
            let (k, m) = (initial.len(), offset.len());
            let q = process.first().map_or(0, Vec::len);
            let r = noise.first().map_or(0, Vec::len);
            let width = k.saturating_add(m).saturating_add(q).saturating_add(r);
            let elements = k
                .saturating_mul(k.saturating_add(q))
                .saturating_add(m.saturating_mul(k.saturating_add(r)));
            memory(budget, rows, width, elements)?;
            work(budget, rows, elements, 0)?;
            require(k > 0 && m > 0 && q + r > 0 && drift.len() == k)?;
            check_finite(initial.iter().chain(offset).chain(drift))?;
            matrix(transition, k, k)?;
            matrix(process, k, q)?;
            matrix(measurement, m, k)?;
            matrix(noise, m, r)?;
            Layout {
                innovations: q + r,
                names: (1..=m).map(|i| format!("y{i}")).collect(),
            }
        }
        UnitRootPair { pair } => {
            if let super::TimePair::NonGaussian { nu } = pair {
                work(
                    budget,
                    rows,
                    quantile_cost(crate::VarianceLaw::StudentT { nu: *nu }),
                    0,
                )?;
            }
            pairs::layout(*pair, rows, budget)?
        }
        Ardl {
            ar,
            weights,
            negative,
            rho,
            intercept,
            sigma,
        } => {
            let width = ar
                .len()
                .saturating_add(weights.len())
                .saturating_add(negative.as_ref().map_or(0, Vec::len));
            memory(
                budget,
                rows,
                4,
                width.saturating_add(ar.len().saturating_pow(2)),
            )?;
            work(
                budget,
                rows,
                width,
                ar.len().saturating_pow(3).saturating_mul(8),
            )?;
            check_finite(ar.iter().chain(weights).chain(negative.iter().flatten()))?;
            require(
                !weights.is_empty()
                    && negative.as_ref().is_none_or(|v| !v.is_empty())
                    && *rho > -1.
                    && *rho <= 1.
                    && intercept.is_finite()
                    && positive(*sigma)
                    && ar_radius(ar)? < ROOT_LIMIT,
            )?;
            named(2, &["x", "y"])
        }
        Pmg {
            slope,
            adjustment,
            impact,
            sigma,
        } => {
            let k = adjustment.len();
            memory(budget, rows, k.saturating_mul(4), 0)?;
            require(
                k >= 2
                    && impact.len() == k
                    && sigma.len() == k
                    && slope.is_finite()
                    && adjustment.iter().all(|a| *a > -2. && *a < 0.)
                    && sigma.iter().all(|s| positive(*s)),
            )?;
            check_finite(impact)?;
            Layout {
                innovations: 2 * k,
                names: (1..=k)
                    .flat_map(|i| [format!("x{i}"), format!("y{i}")])
                    .collect(),
            }
        }
        Garch {
            mean,
            initial_variance,
            omega,
            model,
            distribution,
        } => {
            let lag = model.memory();
            memory(budget, rows, 4, lag)?;
            let setup = if matches!(model, crate::VarianceModel::Egarch { .. }) {
                lag.saturating_pow(2).saturating_mul(2)
            } else {
                0
            };
            work(
                budget,
                rows,
                lag.saturating_mul(4)
                    .saturating_add(quantile_cost(*distribution)),
                setup,
            )?;
            require(positive(*initial_variance) && mean.is_finite())?;
            variance_path(model, *distribution, *omega, *initial_variance, &[])?;
            single(1)
        }
        Sv {
            mean,
            rho,
            sigma,
            leverage,
            distribution,
        } => {
            require(
                mean.is_finite() && rho.abs() < 1. && positive(*sigma) && leverage.abs() <= 1.,
            )?;
            work(budget, rows, quantile_cost(*distribution), 0)?;
            standardize(*distribution, &[])?;
            single(2)
        }
        Switching {
            intercept,
            ar,
            sigma,
            transition,
        } => {
            check_finite(intercept)?;
            require(ar.iter().all(|a| a.abs() < 1.) && sigma.iter().all(|s| positive(*s)))?;
            require(match transition {
                TimeTransition::Markov { stay, .. } => stay.iter().all(|p| (0.0..=1.).contains(p)),
                TimeTransition::Threshold { threshold } => threshold.is_finite(),
                TimeTransition::Smooth { center, speed, .. } => {
                    center.is_finite() && positive(*speed)
                }
            })?;
            single(1 + usize::from(matches!(transition, TimeTransition::Markov { .. })))
        }
        Midas {
            ratio,
            rho,
            weights,
            slope,
            sigma,
        } => {
            require(
                *ratio >= 2
                    && rho.abs() < 1.
                    && slope.is_finite()
                    && sigma.is_finite()
                    && *sigma >= 0.,
            )?;
            let (k, degree) = match weights {
                TimeWeights::Sum | TimeWeights::Average => (*ratio, 0),
                TimeWeights::Fixed { values } => {
                    check_finite(values)?;
                    (values.len(), 0)
                }
                TimeWeights::ExpAlmon {
                    length,
                    coefficients,
                } => {
                    require(!coefficients.is_empty())?;
                    check_finite(coefficients)?;
                    (*length, coefficients.len())
                }
            };
            require(k > 0)?;
            memory(
                budget,
                rows,
                ratio.saturating_mul(2),
                k.saturating_add(degree),
            )?;
            work(
                budget,
                rows,
                k.saturating_add(*ratio),
                k.saturating_mul(degree),
            )?;
            Layout {
                innovations: ratio + 1,
                names: (1..=*ratio)
                    .map(|i| format!("x{i}"))
                    .chain(["y".into()])
                    .collect(),
            }
        }
    })
}
