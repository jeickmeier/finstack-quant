//! CES unit costs and sparse inner clearing with safeguarded outer Broyden steps.
//! An inner solve holds wages fixed. Only a candidate with a completed
//! price and quantity solution can enter the wage iteration history.

use super::{
    equilibrium::{Calibration, NetworkFit, NetworkIteration, NetworkSolver, NetworkSpec},
    sparse_io::{SparseIoEdge, sparse_solve},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1, log, log1p},
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};

fn failed() -> Error {
    Error::Computation(
        "CES clearing failed: check technology, attainable factor demand and iteration limits"
            .into(),
    )
}
fn positive(v: f64) -> Result<f64> {
    if v.is_finite() && v > 0. {
        Ok(v)
    } else {
        Err(failed())
    }
}

// Return log price and expenditure shares. The centered expm1 formula
// retains continuity near unit substitution. Away from one, shift by
// the extreme supported log price so the exponent cannot overflow.
fn index(weights: &[f64], prices: &[f64], sigma: f64) -> Result<(f64, Vec<f64>)> {
    let power = 1. - sigma;
    let total = positive(neumaier_sum(weights.iter().copied())?)?;
    let mean = scaled_dot(weights, prices)? / total;
    if power == 0. {
        return Ok((mean, weights.iter().map(|w| w / total).collect()));
    }
    let mut shift = mean;
    for (&w, &p) in weights.iter().zip(prices) {
        if w > 0. && power * (p - shift) > 0. {
            shift = p
        }
    }
    let close = prices.iter().all(|x| (power * (x - mean)).abs() < 0.25);
    if close {
        shift = mean;
    }
    let mut shares = Vec::with_capacity(prices.len());
    let mut correction = 0.;
    for (&w, &p) in weights.iter().zip(prices) {
        let arg = power * (p - shift);
        if close {
            correction += w * expm1(arg)
        }
        shares.push(if w > 0. { w * exp(arg) } else { 0. });
    }
    let sum = positive(neumaier_sum(shares.iter().copied())?)?;
    let adjustment = if close {
        log1p(correction / total)
    } else {
        log(sum / total)
    };
    let price = shift + adjustment / power;
    if !price.is_finite() {
        return Err(failed());
    }
    for s in &mut shares {
        *s /= sum
    }
    Ok((price, shares))
}

fn cost(cal: &Calibration, j: usize, logs: &[f64]) -> Result<(f64, Vec<f64>)> {
    let n = cal.sectors.len();
    let w = &cal.weights[j];
    let outer = cal.elasticity[j];
    let Some(inner) = &cal.inside else {
        return index(w, logs, outer);
    };
    let mass = neumaier_sum(w[..n].iter().copied())?;
    if mass <= 0. {
        return index(w, logs, outer);
    }
    let (bundle, mut shares) = index(&w[..n], &logs[..n], inner[j])?;
    let mut groups = vec![mass];
    groups.extend_from_slice(&w[n..]);
    let mut prices = vec![bundle];
    prices.extend_from_slice(&logs[n..]);
    let (result, split) = index(&groups, &prices, outer)?;
    for s in &mut shares {
        *s *= split[0]
    }
    shares.extend_from_slice(&split[1..]);
    Ok((result, shares))
}

pub(super) fn edges(shares: &[Vec<f64>], markup: Option<&[f64]>) -> Vec<SparseIoEdge> {
    let mut result = Vec::new();
    for (j, row) in shares.iter().enumerate() {
        for (i, &weight) in row[..shares.len()].iter().enumerate() {
            if weight > 0. {
                result.push(SparseIoEdge {
                    supplier: i,
                    purchaser: j,
                    value: weight / markup.map_or(1., |m| m[j]),
                });
            }
        }
    }
    result
}

struct Economy<'a> {
    cal: &'a Calibration,
    spec: &'a NetworkSpec,
    intercept: Vec<f64>,
    markups: Vec<f64>,
    endowments: Vec<f64>,
}
struct PriceSolution {
    logs: Vec<f64>,
    shares: Vec<Vec<f64>>,
    error: f64,
    iterations: usize,
}
struct State {
    supply_error: DVector<f64>,
    prices: PriceSolution,
    index: f64,
    final_shares: Vec<f64>,
    sales: Vec<f64>,
    payments: Vec<f64>,
    goods_error: f64,
}

impl Economy<'_> {
    fn prices(&self, wages: &DVector<f64>) -> Result<PriceSolution> {
        let n = self.cal.sectors.len();
        let mut logs = vec![0.; n];
        logs.extend_from_slice(wages.as_slice());
        for iterations in 0..=self.spec.max_iterations {
            // Account for the support, weighted means, powers and normalized
            // shares on every attempt, including rejected wage line searches.
            self.cal
                .charge(n.saturating_mul(logs.len()).saturating_mul(10))?;
            let mut shares = Vec::with_capacity(n);
            let mut rhs = Vec::with_capacity(n);
            for j in 0..n {
                let (unit, row) = cost(self.cal, j, &logs)?;
                rhs.push(unit + self.intercept[j] - logs[j]);
                shares.push(row);
            }
            let error = rhs.iter().map(|x| x.abs()).fold(0., f64::max);
            if error <= self.spec.tolerance {
                // An exact zero residual need not identify a price. A productive
                // cost system must also admit a positive response to a strictly
                // positive unit cost shock, even with fixed-point iteration.
                let response = sparse_solve(
                    n,
                    &edges(&shares, None),
                    &vec![1.; n],
                    true,
                    &self.cal.work,
                    self.cal.reserved(self.spec),
                )?;
                if response.iter().any(|v| *v <= 0.) {
                    return Err(failed());
                }
                logs.truncate(n);
                return Ok(PriceSolution {
                    logs,
                    shares,
                    error,
                    iterations,
                });
            }
            if iterations == self.spec.max_iterations {
                break;
            }
            let step = match self.spec.solver {
                NetworkSolver::Newton => sparse_solve(
                    n,
                    &edges(&shares, None),
                    &rhs,
                    true,
                    &self.cal.work,
                    self.cal.reserved(self.spec),
                )?,
                NetworkSolver::FixedPoint => rhs.into_iter().map(|r| 0.8 * r).collect(),
            };
            for (p, d) in logs.iter_mut().zip(step) {
                *p += d
            }
        }
        Err(failed())
    }

    fn evaluate(&self, wages: &DVector<f64>) -> Result<State> {
        let prices = self.prices(wages)?;
        let n = prices.logs.len();
        self.cal
            .charge(n.saturating_mul(n + wages.len()).saturating_mul(4))?;
        let (deflator, final_shares) = index(&self.cal.household, &prices.logs, self.cal.theta)?;
        let demand: Vec<_> = final_shares.iter().map(|s| s * self.cal.gdp).collect();
        let links = edges(&prices.shares, Some(&self.markups));
        let sales = sparse_solve(
            n,
            &links,
            &demand,
            false,
            &self.cal.work,
            self.cal.reserved(self.spec),
        )?;
        let mut purchases = demand;
        for e in links {
            purchases[e.supplier] += e.value * sales[e.purchaser]
        }
        let mut goods_error = 0_f64;
        let mut payments = vec![0.; wages.len()];
        for (j, &sale) in sales.iter().enumerate() {
            let costs = positive(sale)? / self.markups[j];
            goods_error = goods_error.max((purchases[j] / sale - 1.).abs());
            for (value, share) in payments.iter_mut().zip(&prices.shares[j][n..]) {
                *value += costs * share
            }
        }
        if goods_error > self.spec.tolerance {
            return Err(failed());
        }
        let mut supply_error = wages.clone();
        for i in 0..wages.len() {
            supply_error[i] += log(self.endowments[i]) - log(positive(payments[i])?);
        }
        Ok(State {
            supply_error,
            prices,
            index: positive(exp(deflator))?,
            final_shares,
            sales,
            payments,
            goods_error,
        })
    }

    fn clear(&self) -> Result<(State, DVector<f64>, Vec<NetworkIteration>)> {
        let k = self.endowments.len();
        self.cal.charge(k.saturating_pow(2))?;
        let mut wages = DVector::zeros(k);
        let mut jacobian = DMatrix::<f64>::identity(k, k);
        let mut state = self.evaluate(&wages)?;
        let mut history = Vec::new();
        let mut step = 0.;
        for iteration in 0..=self.spec.max_iterations {
            let error = state.supply_error.amax();
            history.push(NetworkIteration {
                price_iterations: state.prices.iterations,
                price_error: state.prices.error,
                factor_error: error,
                goods_error: state.goods_error,
                step,
            });
            if error <= self.spec.tolerance {
                return Ok((state, wages, history));
            }
            if iteration == self.spec.max_iterations {
                break;
            }
            // Dense LU plus two triangular substitutions and Jacobian copy.
            // Charge before the factorization rather than after it completes.
            self.cal.charge(
                k.saturating_pow(3)
                    .saturating_add(k.saturating_pow(2).saturating_mul(5)),
            )?;
            let direction = jacobian
                .clone()
                .lu()
                .solve(&(-&state.supply_error))
                .ok_or_else(failed)?;
            step = 1.;
            let mut accepted = None;
            for _ in 0..24 {
                self.cal.charge(k.saturating_mul(4))?;
                let change = &direction * step;
                let next = &wages + &change;
                let trial = self.evaluate(&next);
                // Propagate work exhaustion even when a trial is infeasible.
                self.cal.charge(0)?;
                if let Ok(candidate) = trial
                    && candidate.supply_error.amax() < error
                {
                    accepted = Some((candidate, next, change));
                    break;
                }
                step *= 0.5;
            }
            let (candidate, next, change) = accepted.ok_or_else(failed)?;
            self.cal.charge(k.saturating_pow(2).saturating_mul(6))?;
            let mismatch = &candidate.supply_error - &state.supply_error - &jacobian * &change;
            jacobian += mismatch * change.transpose() / positive(change.norm_squared())?;
            state = candidate;
            wages = next;
        }
        Err(failed())
    }
}

pub(super) fn solve(
    cal: &Calibration,
    spec: &NetworkSpec,
    intercept: Vec<f64>,
    markups: Vec<f64>,
    endowments: Vec<f64>,
) -> Result<NetworkFit> {
    let economy = Economy {
        cal,
        spec,
        intercept,
        markups,
        endowments,
    };
    let (state, wages, history) = economy.clear()?;
    let prices = state
        .prices
        .logs
        .iter()
        .map(|p| positive(exp(*p)))
        .collect::<Result<Vec<_>>>()?;
    let quantities = state
        .sales
        .iter()
        .zip(&prices)
        .map(|(x, p)| positive(x / p))
        .collect::<Result<Vec<_>>>()?;
    let profits = state
        .sales
        .iter()
        .zip(&economy.markups)
        .map(|(x, m)| x - x / m)
        .collect::<Vec<_>>();
    crate::check_finite(&profits)?;
    cal.charge(cal.fit_labels.saturating_mul(size_of::<f64>()))?;
    Ok(NetworkFit {
        sectors: cal.sectors.clone(),
        factors: cal.factors.clone(),
        prices,
        quantities,
        sales: state.sales,
        profits,
        markups: economy.markups,
        wages: wages
            .iter()
            .map(|w| positive(exp(*w)))
            .collect::<Result<_>>()?,
        cost_shares: state.prices.shares,
        household_shares: state.final_shares,
        factor_payments: state.payments,
        endowments: economy.endowments,
        nominal_gdp: cal.gdp,
        real_gdp: positive(cal.gdp / state.index)?,
        price_index: state.index,
        residuals: state.supply_error.as_slice().to_vec(),
        history,
        adjustments: cal.adjustments.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::InputError;

    #[test]
    fn unit_elasticity_preserves_the_net_log_price() -> Result<()> {
        // The binary64 log prices are 3602879701896397 / 2^55 and
        // -5404319552844595 / 2^54. Their exact 3:1 average is 2^-57.
        let (price, shares) = index(&[0.75, 0.25], &[0.1, -0.3], 1.)?;
        assert_eq!(price.to_bits(), 6.938893903907228e-18_f64.to_bits());
        assert_eq!(shares, [0.75, 0.25]);
        Ok(())
    }

    #[test]
    fn unit_elasticity_rejects_a_missing_log_price() {
        assert!(matches!(
            index(&[0.75, 0.25], &[0.1], 1.),
            Err(Error::Input(InputError::DimensionMismatch))
        ));
    }
}
