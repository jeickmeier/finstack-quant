//! Local policy and distribution residuals in orthonormal mass coordinates.
//!
//! Project the income-by-asset histogram onto independent directions,
//! then lift each dated response back to cell masses and check conservation.
//! The stationary density basis stays fixed for changes in the multipliers.
use super::{
    AggregateLawFit, density,
    study::{baseline, failed, invalid},
};
use crate::{
    HouseholdShock, HouseholdSpec, ModelEquation, ModelOp, ModelSpec, ModelVariable, PolicySpec,
    check_work, check_workspace,
    structural::{dynamics::Linear, household::economy::Model},
};
use finstack_quant_core::{Result, math::elementary::pow};
use nalgebra::{DMatrix, DVector, linalg::SVD};

struct Local<'a> {
    model: Model<'a>,
    rate: f64,
    capital: f64,
    steady: Vec<f64>,
    c: Vec<f64>,
}

impl Local<'_> {
    fn rate(&self, change: f64) -> Result<f64> {
        let Some(firm) = self
            .model
            .spec
            .market
            .as_ref()
            .and_then(|m| m.firm.as_ref())
        else {
            return Ok(self.rate);
        };
        let k = self.capital + change;
        if k <= 0. {
            return Err(invalid("capital perturbation leaves the admissible domain"));
        }
        Ok(firm.share * firm.productivity * pow(k, firm.share - 1.) - firm.depreciation)
    }

    fn operator(&self) -> Result<DMatrix<f64>> {
        let n = self.steady.len();
        let p = self
            .model
            .prices(self.rate, None, HouseholdShock::default())?;
        let policy = self.model.backward(&p, self.rate, &self.c)?;
        let mut matrix = DMatrix::zeros(n, n);
        for j in 0..n {
            let mut mass = vec![0.; n];
            mass[j] = 1.;
            let next = self.model.forward(&p, &policy, &mass)?;
            matrix.column_mut(j).copy_from_slice(&next);
        }
        // Right projection onto the zero-total-mass tangent space.
        for mut row in matrix.row_iter_mut() {
            let mean = row.sum() / n as f64;
            row.add_scalar_mut(-mean);
        }
        Ok(matrix)
    }

    fn response(&self, basis: &DMatrix<f64>, axis: usize, step: f64) -> Result<DVector<f64>> {
        let n = self.c.len();
        let mut c = self.c.clone();
        if axis < n {
            c[axis] += step;
            if c[axis] <= 0. {
                return Err(invalid("consumption derivative leaves the feasible set"));
            }
        }
        let current = self.rate(if axis == n { step } else { 0. })?;
        let next = self.rate(if axis == n + 1 { step } else { 0. })?;
        let shock = HouseholdShock {
            transfer: if axis == n + 2 { step } else { 0. },
            ..Default::default()
        };
        let prices = self.model.prices(current, None, shock)?;
        let policy = self.model.backward(&prices, next, &c)?;
        let mass = self.model.forward(&prices, &policy, &self.steady)?;
        let coords = basis.transpose() * DVector::from_vec(mass);
        Ok(DVector::from_iterator(
            n + basis.ncols(),
            policy.c.into_iter().chain(coords.iter().copied()),
        ))
    }

    fn equations(
        &self,
        basis: &DMatrix<f64>,
        operator: &DMatrix<f64>,
        assets: &DVector<f64>,
    ) -> Result<Linear> {
        let n = self.steady.len();
        let r = basis.ncols();
        let mut jac = DMatrix::zeros(n + r, n + 3);
        let h = self.model.step;
        for j in 0..n + 3 {
            let derivative =
                (self.response(basis, j, h)? - self.response(basis, j, -h)?) / (2. * h);
            jac.column_mut(j).copy_from(&derivative);
        }
        let exposure = basis.transpose() * assets;
        let propagation = basis.transpose() * operator * basis;
        let mut spec = ModelSpec::builder().shock("transfer");
        for i in 0..n + r {
            let name = format!("y{i}");
            spec = spec.variable(ModelVariable {
                name: name.clone(),
                ..Default::default()
            });
            let mut residual = vec![ModelOp::Current(name)];
            let mut subtract = |op, coefficient: f64| {
                if coefficient != 0. {
                    residual.extend([
                        op,
                        ModelOp::Constant(coefficient),
                        ModelOp::Mul,
                        ModelOp::Sub,
                    ]);
                }
            };
            for j in 0..n {
                subtract(ModelOp::Lead(format!("y{j}")), jac[(i, j)]);
            }
            for j in 0..r {
                let name = format!("y{}", n + j);
                let direct = if i >= n { propagation[(i - n, j)] } else { 0. };
                subtract(
                    ModelOp::Lag(name.clone()),
                    direct + jac[(i, n)] * exposure[j],
                );
                subtract(ModelOp::Current(name), jac[(i, n + 1)] * exposure[j]);
            }
            subtract(ModelOp::Shock("transfer".into()), jac[(i, n + 2)]);
            spec = spec.equation(ModelEquation {
                label: format!("residual{i}"),
                residual,
                ..Default::default()
            });
        }
        Linear::solve(&PolicySpec::new(spec))
    }
}

fn gini_gradient(a: &DVector<f64>, mass: &[f64]) -> Option<DVector<f64>> {
    let m = DVector::from_column_slice(mass);
    let mean = a.dot(&m);
    if mean <= 0. {
        return None;
    }
    let gap = DVector::from_iterator(
        m.len(),
        a.iter()
            .map(|x| a.iter().zip(mass).map(|(y, p)| p * (x - y).abs()).sum()),
    );
    let gini = gap.dot(&m) / (2. * mean);
    Some((gap - gini * a) / mean)
}

pub(super) fn solve(
    s: &HouseholdSpec,
    rank: usize,
    horizon: usize,
    transfer: f64,
    moments: Option<usize>,
) -> Result<AggregateLawFit> {
    let n = s.grid.len().saturating_mul(s.income.len());
    if rank == 0 || rank >= n || horizon == 0 || !transfer.is_finite() {
        return Err(invalid(
            "Reiter projection needs rank below cell count and positive horizon",
        ));
    }
    check_workspace(
        n.saturating_pow(2)
            .saturating_mul(256)
            .saturating_add(horizon.saturating_mul(n).saturating_mul(16))
            .saturating_add(s.income.len().saturating_mul(4096)),
    )?;
    check_work(
        n.saturating_pow(3).saturating_mul(64).saturating_add(
            n.saturating_pow(2)
                .saturating_mul(horizon)
                .saturating_mul(8),
        ),
        "projected distribution dynamics",
    )?;
    let (model, fit) = baseline(s)?;
    let local = Local {
        model,
        rate: fit.rate,
        capital: fit.capital,
        steady: fit.distribution.into_iter().flatten().collect(),
        c: fit.consumption_policy.into_iter().flatten().collect(),
    };
    let operator = local.operator()?;
    let svd = SVD::try_new(operator.clone(), true, false, f64::EPSILON, 1000)
        .ok_or_else(|| failed("distribution SVD did not converge"))?;
    if svd.singular_values[rank - 1] <= 1e-12 * svd.singular_values[0].max(1.) {
        return Err(invalid(
            "requested rank exceeds the independent distribution modes",
        ));
    }
    let basis = svd
        .u
        .ok_or_else(|| failed("missing singular vectors"))?
        .columns(0, rank)
        .into_owned();
    let levels = DVector::from_iterator(n, s.grid.iter().copied().cycle().take(n));
    let linear = local.equations(&basis, &operator, &levels)?;
    let densities = if let Some(count) = moments {
        density::conditional(&s.grid, &local.steady, count)?
    } else {
        vec![]
    };
    let gradient = gini_gradient(&levels, &local.steady);
    let sensitivity = densities
        .iter()
        .zip(local.steady.chunks_exact(s.grid.len()))
        .map(|(fit, row)| density::sensitivity(&s.grid, row, fit))
        .collect::<Result<Vec<_>>>()?;
    let mut density_changes = moments.map(|_| Vec::with_capacity(horizon));
    let mut gini = gradient.as_ref().map(|_| Vec::with_capacity(horizon));
    let mut assets = Vec::with_capacity(horizon);
    let mut distribution = Vec::with_capacity(horizon);
    let mut mass_error = 0_f64;
    let mut response = linear.b.column(0) * transfer;
    for _ in 0..horizon {
        let change = &basis * response.rows(n, rank);
        if !change.iter().all(|x| x.is_finite()) || change.sum().abs() > 1e-8 {
            return Err(failed("lifted distribution lost probability mass"));
        }
        mass_error = mass_error.max(change.sum().abs());
        assets.push(levels.dot(&change));
        if let (Some(d), Some(g)) = (&gradient, &mut gini) {
            g.push(d.dot(&change));
        }
        if let Some(changes) = &mut density_changes {
            let mut row = vec![];
            for (jac, delta) in sensitivity
                .iter()
                .zip(change.as_slice().chunks_exact(s.grid.len()))
            {
                row.extend_from_slice((jac * DVector::from_column_slice(delta)).as_slice());
            }
            crate::check_finite(&row)?;
            changes.push(row);
        }
        distribution.push(change.as_slice().to_vec());
        response = &linear.a * response;
    }
    Ok(AggregateLawFit::Reiter {
        stationary: local.steady,
        basis: basis
            .row_iter()
            .map(|r| r.iter().copied().collect())
            .collect(),
        singular_values: svd.singular_values.as_slice()[..rank].to_vec(),
        distribution,
        assets,
        gini,
        mass_error,
        densities,
        density_changes,
    })
}
