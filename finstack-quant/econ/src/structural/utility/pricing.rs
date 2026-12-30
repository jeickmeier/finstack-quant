//! Discount factors, synthetic equity and maturity recursion.
//!
//! Real and nominal prices use common quadrature outcomes. The nominal kernel also
//! discounts for the change in the price level.

use super::{
    contract::{UtilityCurve, UtilityKernel, UtilityMoments, UtilitySpec},
    grid::{Grid, log_mean, positive_exp},
};
use crate::ensure_finite_computation;
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log},
        summation::neumaier_sum,
    },
};

// The normalized real SDF is beta * exp(-g/psi) *
// (exp(g) * v_next / ce)^(1/psi - gamma).
fn log_sdf(s: &UtilitySpec, growth: f64, next: f64, ce: f64) -> f64 {
    log(s.discount) - growth / s.elasticity
        + (s.elasticity.recip() - s.risk_aversion) * (growth + next - ce)
}

pub(super) fn kernel(
    s: &UtilitySpec,
    grid: &Grid,
    values: &[f64],
    ce: &[f64],
) -> Result<Vec<UtilityKernel>> {
    let i = grid.states.len() / 2;
    let state = &grid.states[i];
    let mut result = Vec::with_capacity(state.edges.len() * grid.nodes.len() * grid.nodes.len());
    for edge in &state.edges {
        let next = edge.interpolate(values);
        for &(growth, p) in &grid.nodes {
            let m = log_sdf(s, state.growth + state.scale * growth, next, ce[i]);
            let real = positive_exp(m)?;
            let base = state.inflation + s.inflation_growth * growth + s.inflation_news * edge.news;
            for &(inflation, q) in &grid.nodes {
                result.push(UtilityKernel {
                    news: edge.news,
                    volatility: edge.volatility,
                    growth,
                    inflation,
                    weight: edge.weight * p * q,
                    real,
                    nominal: positive_exp(m - base - s.inflation_volatility * inflation)?,
                });
            }
        }
    }
    Ok(result)
}

pub(super) fn moments(s: &UtilitySpec, nodes: &[UtilityKernel]) -> Result<UtilityMoments> {
    let payoff = |k: &UtilityKernel| s.leverage * (s.mean_growth + s.growth_volatility * k.growth);
    let first = nodes[0].real;
    let sdf_mean = if nodes
        .iter()
        .all(|node| node.real.to_bits() == first.to_bits())
    {
        first
    } else {
        neumaier_sum(nodes.iter().map(|k| k.weight * k.real))?
    };
    let sdf_std = neumaier_sum(nodes.iter().map(|k| {
        let d = k.real - sdf_mean;
        k.weight * d * d
    }))?
    .sqrt();
    let price = log_mean(
        nodes.iter().map(|k| (k.weight, log(k.real) + payoff(k))),
        1.0,
    )?;
    let equity_price = positive_exp(price)?;
    let risk_free = sdf_mean.recip() - 1.0;
    let (equity_return, equity_std) = if s.leverage == 0.0 || s.growth_volatility == 0.0 {
        (risk_free, 0.0)
    } else {
        let gross = |k: &UtilityKernel| exp(payoff(k) - price);
        let mean = neumaier_sum(nodes.iter().map(|k| k.weight * gross(k)))?;
        let variance = neumaier_sum(nodes.iter().map(|k| {
            let d = gross(k) - mean;
            k.weight * d * d
        }))?;
        (mean - 1.0, variance.sqrt())
    };
    let equity_premium = equity_return - risk_free;
    let sharpe_ratio = if equity_std > 0.0 {
        Some(ensure_finite_computation(
            equity_premium / equity_std,
            "Nonfinite equity Sharpe ratio",
        )?)
    } else {
        None
    };
    Ok(UtilityMoments {
        sdf_mean,
        sdf_std,
        hansen_jagannathan_bound: ensure_finite_computation(
            sdf_std / sdf_mean,
            "Nonfinite discount factor variation",
        )?,
        risk_free: ensure_finite_computation(risk_free, "Nonfinite risk-free rate")?,
        equity_price,
        equity_return,
        equity_premium,
        equity_std,
        sharpe_ratio,
    })
}

pub(super) fn curves(
    s: &UtilitySpec,
    grid: &Grid,
    values: &[f64],
    ce: &[f64],
) -> Result<(UtilityCurve, UtilityCurve, f64)> {
    // Integrate the i.i.d. shocks separately. These affect current
    // consumption and inflation but never the next price state.
    let shock = |loading: f64| log_mean(grid.nodes.iter().map(|&(z, w)| (w, loading * z)), 1.0);
    let independent = shock(-s.inflation_volatility)?;
    let mut real = Vec::with_capacity(grid.states.len());
    let mut nominal = Vec::with_capacity(grid.states.len());
    for (i, state) in grid.states.iter().enumerate() {
        let real_shift = shock(-s.risk_aversion * state.scale)?;
        let nominal_shift =
            independent + shock(-s.risk_aversion * state.scale - s.inflation_growth)?;
        let mut re = Vec::with_capacity(state.edges.len());
        let mut no = Vec::with_capacity(state.edges.len());
        for e in &state.edges {
            let m = log_sdf(s, state.growth, e.interpolate(values), ce[i]);
            re.push(m + real_shift);
            no.push(m + nominal_shift - state.inflation - s.inflation_news * e.news);
        }
        real.push(re);
        nominal.push(no);
    }
    let (r, er) = curve(s, grid, &real)?;
    let (n, en) = curve(s, grid, &nominal)?;
    Ok((r, n, er.max(en)))
}

fn curve(s: &UtilitySpec, grid: &Grid, kernels: &[Vec<f64>]) -> Result<(UtilityCurve, f64)> {
    let n = grid.states.len();
    let mut result = UtilityCurve {
        prices: Vec::with_capacity(s.periods),
        yields: Vec::with_capacity(s.periods),
        expected_rates: Vec::with_capacity(s.periods),
        term_premia: Vec::with_capacity(s.periods),
    };
    let mut prices = vec![0.0; n];
    let mut next_prices = vec![0.0; n];
    let mut rates = vec![0.0; n];
    let mut next_rates = vec![0.0; n];
    let mut spot = vec![0.0; n];
    let mut residual = 0.0_f64;
    for maturity in 1..=s.periods {
        for (i, state) in grid.states.iter().enumerate() {
            let terms = state
                .edges
                .iter()
                .zip(&kernels[i])
                .map(|(e, m)| (e.weight, m + e.interpolate(&prices)));
            let price = log_mean(terms.clone(), 1.0)?;
            next_prices[i] = price;
            // Re-evaluate in levels relative to the candidate price.
            let repriced = neumaier_sum(terms.map(|(w, v)| w * exp(v - price)))?;
            residual = residual.max((repriced - 1.0).abs());
            if maturity == 1 {
                spot[i] = -price;
            }
            next_rates[i] = spot[i]
                + neumaier_sum(state.edges.iter().map(|e| e.weight * e.interpolate(&rates)))?;
        }
        std::mem::swap(&mut prices, &mut next_prices);
        std::mem::swap(&mut rates, &mut next_rates);
        let scale = s.annualization as f64 / maturity as f64;
        result.prices.push(positive_exp(prices[n / 2])?);
        let yield_rate = ensure_finite_computation(-prices[n / 2] * scale, "Nonfinite bond yield")?;
        let expected = ensure_finite_computation(rates[n / 2] * scale, "Nonfinite expected rate")?;
        result.yields.push(yield_rate);
        result.expected_rates.push(expected);
        result.term_premia.push(ensure_finite_computation(
            yield_rate - expected,
            "Nonfinite term premium",
        )?);
    }
    Ok((result, residual))
}
