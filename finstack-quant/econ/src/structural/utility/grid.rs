//! Quadrature-closed tensor grid and log-linear interpolation of conditional values.
//!
//! Keep state nodes separate from quadrature innovations. The former index
//! continuation values and the latter carry probability weights for conditional
//! expectations.

use super::contract::UtilitySpec;
use crate::{check_finite, check_work, check_workspace, ensure_finite_computation};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1, log, log1p, tanh},
        integration::GaussHermiteQuadrature,
        summation::neumaier_sum,
    },
};

pub(super) fn positive_exp(x: f64) -> Result<f64> {
    let value = exp(x);
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(Error::Computation(
            "Recursive utility level or price is outside the positive numeric range".into(),
        ))
    }
}

// Log of a power mean given log observations. Center at the most heavily
// tilted value to prevent overflow. expm1/log1p preserve the geometric limit.
pub(super) fn log_mean<I>(items: I, power: f64) -> Result<f64>
where
    I: Iterator<Item = (f64, f64)> + Clone,
{
    if power == 0.0 {
        return neumaier_sum(items.map(|(w, v)| w * v));
    }
    let anchor = if power > 0.0 {
        items
            .clone()
            .map(|(_, v)| v)
            .fold(f64::NEG_INFINITY, f64::max)
    } else {
        items.clone().map(|(_, v)| v).fold(f64::INFINITY, f64::min)
    };
    let relative = neumaier_sum(items.clone().map(|(w, v)| w * expm1(power * (v - anchor))))?;
    let change = if relative > -0.5 {
        log1p(relative)
    } else {
        log(neumaier_sum(
            items.map(|(w, v)| w * exp(power * (v - anchor))),
        )?)
    };
    ensure_finite_computation(anchor + change / power, "Nonfinite recursive power mean")
}

pub(super) struct Edge {
    pub(super) news: f64,
    pub(super) volatility: f64,
    pub(super) weight: f64,
    offsets: [usize; 4],
    fractions: [f64; 4],
}

impl Edge {
    pub(super) fn interpolate(&self, values: &[f64]) -> f64 {
        let [a, b, c, d] = self.offsets;
        let [wa, wb, wc, wd] = self.fractions;
        wa * values[a] + wb * values[b] + wc * values[c] + wd * values[d]
    }
}

pub(super) struct State {
    pub(super) growth: f64,
    pub(super) scale: f64,
    pub(super) inflation: f64,
    pub(super) transitory: f64,
    pub(super) edges: Vec<Edge>,
}

pub(super) struct Grid {
    pub(super) x: Vec<f64>,
    pub(super) h: Vec<f64>,
    pub(super) nodes: Vec<(f64, f64)>,
    pub(super) states: Vec<State>,
}

fn validate(s: &UtilitySpec) -> Result<GaussHermiteQuadrature> {
    check_finite(&[
        s.discount,
        s.risk_aversion,
        s.elasticity,
        s.mean_growth,
        s.growth_volatility,
        s.persistence,
        s.news_volatility,
        s.inflation,
        s.inflation_loading,
        s.inflation_growth,
        s.inflation_news,
        s.inflation_volatility,
        s.leverage,
        s.tolerance,
    ])?;
    if s.discount <= 0.0
        || s.discount >= 1.0
        || s.risk_aversion <= 0.0
        || s.elasticity <= 0.0
        || !s.elasticity.recip().is_finite()
        || s.persistence.abs() >= 1.0
        || s.growth_volatility < 0.0
        || s.news_volatility < 0.0
        || s.inflation_volatility < 0.0
        || s.periods == 0
        || s.annualization == 0
        || s.max_iterations == 0
        || s.tolerance <= 0.0
    {
        return Err(Error::Validation("Invalid Epstein-Zin preferences, volatility, persistence, horizon or iteration controls".into()));
    }
    if s.growth_points.is_multiple_of(2) || (s.news_volatility == 0.0) != (s.growth_points == 1) {
        return Err(Error::Validation(
            "Expected growth needs an odd grid with at least three nodes, or one node without news"
                .into(),
        ));
    }
    if let Some(v) = s.volatility {
        check_finite(&[v.innovation, v.persistence])?;
        if v.innovation <= 0.0
            || v.persistence.abs() >= 1.0
            || v.points < 3
            || v.points.is_multiple_of(2)
        {
            return Err(Error::Validation(
                "Invalid persistent log volatility process or grid".into(),
            ));
        }
    }
    let rule = GaussHermiteQuadrature::new(s.quadrature)?;
    let n = s
        .growth_points
        .saturating_mul(s.volatility.map_or(1, |v| v.points));
    let branches = s.quadrature
        * if s.volatility.is_some() {
            s.quadrature
        } else {
            1
        };
    let edges = n.saturating_mul(branches);
    let scenarios = branches * s.quadrature * s.quadrature;
    // Charge interpolation data, log pricing kernels, iteration vectors and
    // three copies of curves and joint outcomes for wire conversion.
    check_workspace(
        edges
            .saturating_mul(16)
            .saturating_add(n.saturating_mul(48))
            .saturating_add(scenarios.saturating_mul(24))
            .saturating_add(s.periods.saturating_mul(24)),
    )?;
    check_work(
        edges
            .saturating_mul(
                s.max_iterations
                    .saturating_add(s.periods.saturating_mul(4))
                    .saturating_add(8),
            )
            .saturating_add(scenarios),
        "Recursive utility",
    )?;
    Ok(rule)
}

fn axis(radius: f64, size: usize) -> Result<Vec<f64>> {
    if size == 1 {
        return Ok(vec![0.0]);
    }
    let step = radius / (size / 2) as f64;
    if !radius.is_finite() || step <= 0.0 {
        return Err(Error::Computation(
            "Invalid recursive utility state grid scale".into(),
        ));
    }
    Ok((0..size)
        .map(|i| (i as f64 - (size / 2) as f64) * step)
        .collect())
}

fn bracket(grid: &[f64], value: f64) -> Result<(usize, usize, f64)> {
    if grid.len() == 1 {
        return Ok((0, 0, 0.0));
    }
    let end = grid.len() - 1;
    let position = (value / grid[end] + 1.0) * (end / 2) as f64;
    let tol = 32.0 * f64::EPSILON * end as f64;
    if !position.is_finite() || position < -tol || position > end as f64 + tol {
        return Err(Error::Computation(
            "Recursive utility transition left the interpolation grid".into(),
        ));
    }
    let position = position.clamp(0.0, end as f64);
    let i = (position as usize).min(end - 1);
    Ok((i, i + 1, position - i as f64))
}

impl Grid {
    pub(super) fn new(s: &UtilitySpec) -> Result<Self> {
        let rule = validate(s)?;
        let mass = neumaier_sum(rule.get_weights().iter().copied())?;
        let nodes: Vec<_> = rule
            .get_points()
            .iter()
            .zip(rule.get_weights())
            .map(|(node, weight)| (node * std::f64::consts::SQRT_2, weight / mass))
            .collect();
        let largest = nodes[0].0.abs();
        let (rho, sigma, count) = s
            .volatility
            .map_or((0.0, 0.0, 1), |v| (v.persistence, v.innovation, v.points));
        let h_max = largest * sigma / (1.0 - rho.abs());
        let h = axis(h_max, count)?;
        let x = axis(
            largest * s.news_volatility * exp(tanh(h_max)) / (1.0 - s.persistence.abs()),
            s.growth_points,
        )?;
        let vol_nodes = if s.volatility.is_some() {
            &nodes[..]
        } else {
            &[(0.0, 1.0)][..]
        };
        let mut states = Vec::with_capacity(x.len() * h.len());
        for &level in &h {
            // The bounded log scale avoids the divergent exponential moments
            // of a lognormal mixture of Gaussian growth variances.
            let scale = exp(tanh(level));
            let transitory = log_mean(
                nodes
                    .iter()
                    .map(|&(z, w)| (w, scale * s.growth_volatility * z)),
                1.0 - s.risk_aversion,
            )?;
            for &drift in &x {
                let mut edges = Vec::with_capacity(vol_nodes.len() * nodes.len());
                for &(news, p) in &nodes {
                    let (i, j, a) =
                        bracket(&x, s.persistence * drift + scale * s.news_volatility * news)?;
                    for &(volatility, q) in vol_nodes {
                        let (lo, hi, b) = bracket(&h, rho * level + sigma * volatility)?;
                        let l = lo * x.len();
                        let r = hi * x.len();
                        edges.push(Edge {
                            news,
                            volatility,
                            weight: p * q,
                            offsets: [l + i, l + j, r + i, r + j],
                            fractions: [(1.0 - a) * (1.0 - b), a * (1.0 - b), (1.0 - a) * b, a * b],
                        });
                    }
                }
                states.push(State {
                    growth: s.mean_growth + drift,
                    scale: scale * s.growth_volatility,
                    inflation: s.inflation + s.inflation_loading * drift,
                    transitory,
                    edges,
                });
            }
        }
        Ok(Self {
            x,
            h,
            nodes,
            states,
        })
    }
}
