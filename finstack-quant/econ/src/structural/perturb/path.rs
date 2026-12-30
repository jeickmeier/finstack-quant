//! Pruned updates shared by paired simulations and particle inference.
//!
//! Propagate each Taylor degree separately. Feeding the entire simulated level back
//! through higher powers would introduce terms beyond the requested order.

use super::{
    algebra::{Budget, Matrix, finite, inverse},
    derivatives::{self, Coefficients},
};
use crate::{
    PolicySpec, check_finite,
    structural::{
        dynamics::{Linear, policy_covariance},
        model::{CompiledModel, PathDomain},
    },
};
use finstack_quant_core::{Error, Result};
use nalgebra::DVector;

pub(crate) struct PrunedPolicy {
    pub variables: Vec<String>,
    pub levels: Vec<f64>,
    pub shocks: Vec<String>,
    pub order: usize,
    pub(super) p: Matrix,
    pub(super) b: Matrix,
    pub(super) terms: Coefficients,
    pub(super) budget: Budget,
    pub(crate) domain: PathDomain,
    stationary: bool,
    scale: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct PrunedState {
    pub(super) first: DVector<f64>,
    pub(super) second: DVector<f64>,
    pub(super) third: DVector<f64>,
    history: Vec<f64>,
}

impl PrunedPolicy {
    pub(crate) fn new(policy: &PolicySpec, order: usize, scale: f64) -> Result<Self> {
        if !(scale * scale).is_finite() || scale < 0. {
            return Err(Error::Validation(
                "Innovation scale must have finite variance and be nonnegative".into(),
            ));
        }
        let mut budget = Budget::start(
            policy.model.variables.len(),
            policy.model.shocks.len(),
            order,
        )?;
        let Linear { fit, a: p, b } = Linear::solve(policy)?;
        let mut terms = derivatives::solve(&policy.model, &fit.levels, &p, &b, order, &mut budget)?;
        terms.risk *= scale * scale;
        terms.slope *= scale * scale;
        finite(&terms.risk)?;
        finite(&terms.slope)?;
        let domain = CompiledModel::new(&policy.model)?.path_domain();
        Ok(Self {
            domain,
            variables: fit.variables,
            shocks: fit.shocks,
            levels: fit.levels,
            order,
            p,
            b,
            terms,
            stationary: fit.stationary,
            scale,
            budget,
        })
    }

    pub(crate) fn initial(&self, deviations: &[f64]) -> Result<PrunedState> {
        let n = self.levels.len();
        if deviations.len() != n {
            return Err(Error::Validation(
                "One initial deviation per variable is required".into(),
            ));
        }
        check_finite(deviations)?;
        let levels: Vec<_> = self
            .levels
            .iter()
            .zip(deviations)
            .map(|(level, x)| level + x)
            .collect();
        self.domain.levels(&levels)?;
        Ok(PrunedState {
            first: DVector::from_column_slice(deviations),
            second: DVector::zeros(n),
            third: DVector::zeros(n),
            history: Vec::new(),
        })
    }

    pub(crate) fn advance(&self, state: &mut PrunedState, innovations: &[f64]) -> Result<Vec<f64>> {
        let n = self.levels.len();
        let k = self.shocks.len();
        if innovations.len() != k || state.first.len() != n {
            return Err(Error::Validation(
                "Pruned state or innovation dimensions disagree".into(),
            ));
        }
        check_finite(innovations)?;
        let levels_at = |s: &PrunedState| -> Vec<f64> {
            (0..n)
                .map(|i| self.levels[i] + (s.first[i] + s.second[i] + s.third[i]))
                .collect()
        };
        let lag = if self.domain.needs_inputs() {
            levels_at(state)
        } else {
            Vec::new()
        };
        let z = DVector::from_iterator(
            n + k,
            state
                .first
                .iter()
                .copied()
                .chain(innovations.iter().map(|e| self.scale * e)),
        );
        // Each product uses only components whose degrees sum to the
        // desired order. Read the old lower-order states before mutation.
        if self.order == 3 {
            let cubic = DVector::from_iterator(
                self.terms.triples.len(),
                self.terms
                    .triples
                    .iter()
                    .map(|a| z[a[0]] * z[a[1]] * z[a[2]]),
            );
            let old = |i: usize| if i < n { state.second[i] } else { 0. };
            let mixed = DVector::from_iterator(
                self.terms.pairs.len(),
                self.terms
                    .pairs
                    .iter()
                    .map(|a| z[a[0]] * old(a[1]) + old(a[0]) * z[a[1]]),
            );
            state.third = &self.p * &state.third
                + &self.terms.slope * &z
                + &self.terms.cubic * cubic
                + &self.terms.quadratic * mixed;
        }
        if self.order >= 2 {
            let quadratic = DVector::from_iterator(
                self.terms.pairs.len(),
                self.terms.pairs.iter().map(|a| z[a[0]] * z[a[1]]),
            );
            state.second = &self.p * &state.second
                + &self.terms.quadratic * quadratic
                + self.terms.risk.column(0);
        }
        state.first = &self.p * &state.first + &self.b * z.rows(n, k);
        let levels = levels_at(state);
        self.domain
            .advance(&mut state.history, &lag, &levels, &z.as_slice()[n..])?;
        Ok(levels)
    }

    pub(super) fn moments(&self) -> Result<Option<(Vec<f64>, Matrix)>> {
        if !self.stationary {
            return Ok(None);
        }
        let n = self.levels.len();
        let var = self.scale * self.scale;
        let v = Matrix::from_row_slice(n, n, &policy_covariance(&self.p, &self.b, var)?);
        let mut drift = self.terms.risk.clone();
        for (j, a) in self.terms.pairs.iter().enumerate() {
            let (i, r) = (a[0], a[1]);
            let moment = if r < n {
                v[(i, r)]
            } else if i == r {
                var
            } else {
                0.
            };
            drift += self.terms.quadratic.column(j) * moment;
        }
        let shift = inverse(&(Matrix::identity(n, n) - &self.p))? * drift;
        let mean: Vec<_> = self
            .levels
            .iter()
            .zip(shift.iter())
            .map(|(x, u)| x + u)
            .collect();
        self.domain.levels(&mean)?;
        Ok(Some((mean, v)))
    }
}
