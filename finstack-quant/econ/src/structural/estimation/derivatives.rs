//! Implicit policy derivatives, stationary moments and Gaussian score recursion.
//!
//! The score uses the realized measurement mask. Identification instead
//! tests independent directions in the stationary means and autocovariances,
//! with one normalized derivative column per free coefficient.
use super::{
    density::{Problem, invalid},
    measurements::{Mat, mat},
    types::*,
};
use crate::structural::dynamics::flat;
use crate::{
    LinearStateFit, LinearStateSpec, SteadyStateFit, check_finite, steady_state,
    structural::model::CompiledModel,
};
use finstack_quant_core::Result;
use nalgebra::DVector;

fn delta(a: &[f64], b: &[f64], h: f64) -> Vec<f64> {
    a.iter().zip(b).map(|(x, y)| (x - y) / (2. * h)).collect()
}

struct EquationDerivative {
    levels: DVector<f64>,
    lag: Mat,
    current: Mat,
    lead: Mat,
    innovation: Mat,
}

// Implicit function theorem at the selected root. Only explicit equation
// evaluations are differenced, never eigenvectors or re-selected roots.
fn equations(
    ss: &SteadyStateFit,
    plus: &CompiledModel,
    minus: &CompiledModel,
    h: f64,
) -> Result<EquationDerivative> {
    let n = ss.levels.len();
    let k = ss.shocks.len();
    let x = &ss.levels;
    let zero = vec![0.; k];
    let fixed = delta(
        &plus.evaluate(x, x, x, &zero)?,
        &minus.evaluate(x, x, x, &zero)?,
        h,
    );
    let levels = mat(n, n, &ss.jacobian)
        .lu()
        .solve(&-DVector::from_vec(fixed))
        .ok_or_else(|| invalid("singular equilibrium derivative"))?;
    let at = DVector::from_column_slice(x);
    let up = &at + &levels * h;
    let down = &at - &levels * h;
    let u = up.as_slice();
    let d = down.as_slice();
    let a = plus.jacobian(u, u, u, &zero)?;
    let b = minus.jacobian(d, d, d, &zero)?;
    Ok(EquationDerivative {
        levels,
        lag: mat(n, n, &delta(&a.lag, &b.lag, h)),
        current: mat(n, n, &delta(&a.current, &b.current, h)),
        lead: mat(n, n, &delta(&a.lead, &b.lead, h)),
        innovation: mat(n, k, &delta(&a.innovation, &b.innovation, h)),
    })
}

// Differentiate (C + F P) P + L = 0 and (C + F P) B + S = 0.
fn implicit(
    ss: &SteadyStateFit,
    derivative: &EquationDerivative,
    p: &Mat,
    b: &Mat,
) -> Result<(Mat, Mat)> {
    let n = b.nrows();
    let f = mat(n, n, &ss.lead);
    let lhs = mat(n, n, &ss.current) + &f * p;
    let lu = lhs.clone().lu();
    let solve = |x: &Mat| {
        lu.solve(x)
            .ok_or_else(|| invalid("singular implicit policy system"))
    };
    let fixed = &derivative.current + &derivative.lead * p;
    let g = -(&derivative.lag + &fixed * p);
    let mut dp = solve(&g)?;
    let mut u = solve(&(-&f))?;
    let mut power = p.clone();
    for _ in 0..64 {
        let error = &lhs * &dp + &f * &dp * p - &g;
        if error.amax() <= 1e-12 * g.amax() {
            let db = solve(&-(&derivative.innovation + (&fixed + &f * &dp) * b))?;
            check_finite(dp.iter().chain(db.iter()))?;
            return Ok((dp, db));
        }
        dp += &u * &dp * &power;
        u = &u * &u;
        power = &power * &power;
        check_finite(dp.iter().chain(u.iter()).chain(power.iter()))?;
    }
    Err(invalid("unresolved implicit policy derivative"))
}

struct Tangent {
    a: Mat,
    h: Mat,
    offset: DVector<f64>,
    q: Mat,
    initial: Mat,
}
impl Tangent {
    fn zero(d: usize, m: usize) -> Self {
        Self {
            a: Mat::zeros(d, d),
            h: Mat::zeros(m, d),
            offset: DVector::zeros(m),
            q: Mat::zeros(d, d),
            initial: Mat::zeros(d, d),
        }
    }
}

// Differentiate stationary P = A P A' + Q. Signed forcing terms need
// a Lyapunov solve that does not assume positive semidefiniteness.
fn lyapunov(a: &Mat, forcing: Mat) -> Result<Mat> {
    let mut power = a.clone();
    let mut result = forcing.clone();
    for _ in 0..64 {
        let residual = &result - a * &result * a.transpose() - &forcing;
        if residual.amax() <= 1e-12 * forcing.amax() {
            return Ok(result);
        }
        result += &power * &result * power.transpose();
        power = &power * &power;
        check_finite(result.iter().chain(power.iter()))?;
    }
    Err(invalid("unresolved covariance sensitivity"))
}

struct Linearization<'a> {
    problem: &'a Problem<'a>,
    system: &'a LinearStateSpec,
    fit: &'a LinearStateFit,
    a: Mat,
    h: Mat,
    cov: Mat,
    policy: &'a crate::structural::dynamics::Linear,
}

impl Linearization<'_> {
    fn tangent(
        &self,
        x: &[f64],
        j: usize,
        ss: &SteadyStateFit,
    ) -> Result<(Tangent, PolicySensitivity)> {
        let problem = self.problem;
        let sample = &problem.sample;
        let (m, d) = self.h.shape();
        let n = ss.levels.len();
        let k = ss.shocks.len();
        let step = problem.axes[j].delta(x[j], 1e-5)?;
        let shift = |h: f64| -> Result<CompiledModel> {
            let mut theta = x.to_vec();
            theta[j] += h;
            CompiledModel::new(&problem.model(&theta)?)
        };
        let derivative = equations(ss, &shift(step)?, &shift(-step)?, step)?;
        let p = &self.policy.a;
        let b = &self.policy.b;
        let (dp, db) = implicit(ss, &derivative, p, b)?;
        let build = |t: f64| {
            let levels = DVector::from_column_slice(&ss.levels) + &derivative.levels * t;
            sample.system(&(p + &dp * t), &(b + &db * t), levels.as_slice())
        };
        let up = build(step)?.0.system;
        let down = build(-step)?.0.system;
        let da = mat(d, d, &delta(&up.transition, &down.transition, step));
        let dq = mat(
            d,
            d,
            &delta(&up.process_covariance, &down.process_covariance, step),
        );
        let half = &da * &self.cov * self.a.transpose();
        let initial = lyapunov(&self.a, &half + half.transpose() + &dq)?;
        let tangent = Tangent {
            a: da,
            h: mat(m, d, &delta(&up.observation, &down.observation, step)),
            offset: DVector::from_vec(delta(
                &up.observation_offset,
                &down.observation_offset,
                step,
            )),
            q: dq,
            initial,
        };
        let sensitivity = PolicySensitivity {
            levels: derivative.levels.as_slice().to_vec(),
            transition: flat(&dp),
            impact: flat(&Mat::from_fn(n, k, |i, j| db[(i, j)] * sample.scales[j])),
        };
        Ok((tangent, sensitivity))
    }

    // The transfer function derivative has realization order at most 2d.
    // By Cayley-Hamilton its first 2d autocovariances span all later ones.
    fn moments(&self, t: &Tangent) -> Result<DVector<f64>> {
        let mut out = t.offset.as_slice().to_vec();
        let mut cross = &self.cov * self.h.transpose();
        let mut grad = &t.initial * self.h.transpose() + &self.cov * t.h.transpose();
        for _ in 0..2 * self.a.nrows() {
            out.extend((&t.h * &cross + &self.h * &grad).iter().copied());
            grad = &t.a * &cross + &self.a * grad;
            cross = &self.a * cross;
        }
        check_finite(&out)?;
        Ok(DVector::from_vec(out))
    }

    fn score(&self, t: &Tangent) -> Result<(f64, Vec<Option<f64>>, f64)> {
        let (m, d) = self.h.shape();
        let data = self.system;
        let path = &self.fit.states;
        let mut dx = DVector::zeros(d);
        let mut dp = t.initial.clone();
        let mut score = 0.;
        let mut ss = 0.;
        let mut errors = vec![None; data.y.len()];
        for date in 0..path.periods {
            let x0 = date * d;
            let p0 = x0 * d;
            let y0 = date * m;
            let observed = (0..m).filter(|j| data.observed[y0 + j]).collect::<Vec<_>>();
            let l = observed.len();
            if l > 0 {
                let p = mat(d, d, &path.predicted_covariance[p0..p0 + d * d]);
                let x = DVector::from_column_slice(&path.predicted_mean[x0..x0 + d]);
                let h = self.h.select_rows(&observed);
                let dh = t.h.select_rows(&observed);
                let y = DVector::from_iterator(
                    l,
                    observed
                        .iter()
                        .map(|&i| data.y[y0 + i] - data.system.observation_offset[i]),
                );
                let v = y - &h * &x;
                let dv = -(&dh * &x + &h * &dx + t.offset.select_rows(&observed));
                let mut f = &h * &p * h.transpose();
                for (j, &i) in observed.iter().enumerate() {
                    f[(j, j)] += data.system.measurement_covariance[m * i + i];
                    errors[y0 + i] = Some(v[j] / f[(j, j)].sqrt());
                }
                let inv = f
                    .clone()
                    .cholesky()
                    .ok_or_else(|| invalid("singular prediction variance"))?
                    .inverse();
                let u = &inv * &v;
                ss += v.dot(&u);
                let cross = &dh * &p * h.transpose();
                let df = &cross + cross.transpose() + &h * &dp * h.transpose();
                score += 0.5 * (u.dot(&(&df * &u)) - (&inv * &df).trace()) - dv.dot(&u);
                let gain = mat(d, l, &self.fit.gain[date]);
                let dg = (&dp * h.transpose() + &p * dh.transpose() - &gain * &df) * inv;
                dx += &dg * v + &gain * dv;
                let part = &dg * &f * gain.transpose();
                dp -= &part + part.transpose() + &gain * &df * gain.transpose();
            }
            let x = DVector::from_column_slice(&path.filtered_mean[x0..x0 + d]);
            let p = mat(d, d, &path.filtered_covariance[p0..p0 + d * d]);
            dx = &self.a * dx + &t.a * x;
            let part = &t.a * p * self.a.transpose();
            dp = &self.a * dp * self.a.transpose() + &part + part.transpose() + &t.q;
        }
        check_finite(&[score, ss])?;
        check_finite(errors.iter().flatten())?;
        Ok((score, errors, ss))
    }
}

pub(super) struct Diagnostics {
    pub score: Vec<f64>,
    pub innovations: Vec<Option<f64>>,
    pub innovation_ss: f64,
    pub sensitivity: Vec<PolicySensitivity>,
    pub singular_values: Vec<f64>,
}
pub(super) fn diagnose(
    problem: &Problem<'_>,
    x: &[f64],
    system: &LinearStateSpec,
    fit: &LinearStateFit,
    policy: &crate::structural::dynamics::Linear,
) -> Result<Diagnostics> {
    let (d, m) = (fit.states.states, fit.states.series);
    let context = Linearization {
        policy,
        problem,
        system,
        fit,
        a: mat(d, d, &system.system.transition),
        h: mat(m, d, &system.system.observation),
        cov: mat(d, d, &fit.initial_covariance),
    };
    let mut score = vec![];
    let mut sensitivity = vec![];
    let mut columns = vec![];
    let mut innovations = vec![];
    let mut innovation_ss = 0.;
    if x.is_empty() {
        (_, innovations, innovation_ss) = context.score(&Tangent::zero(d, m))?;
    } else {
        let ss = steady_state(&problem.model(x)?)?;
        for j in 0..x.len() {
            let (tangent, derivative) = context.tangent(x, j, &ss)?;
            let (value, errors, ss) = context.score(&tangent)?;
            innovations = errors;
            innovation_ss = ss;
            score.push(value);
            sensitivity.push(derivative);
            let column = context.moments(&tangent)?;
            let norm = column.norm();
            if !norm.is_finite() || norm <= 1e-12 {
                return Err(invalid(
                    "identification rank deficient: no local measurement response",
                ));
            }
            columns.push(column / norm);
        }
    }
    let singular_values = if columns.is_empty() {
        vec![]
    } else {
        Mat::from_columns(&columns)
            .svd(false, false)
            .singular_values
            .as_slice()
            .to_vec()
    };
    if singular_values.len() != x.len()
        || singular_values
            .iter()
            .any(|&s| s <= 1e-7 * singular_values[0])
    {
        return Err(invalid(
            "identification rank deficient: dependent parameter directions",
        ));
    }
    Ok(Diagnostics {
        score,
        innovations,
        innovation_ss,
        sensitivity,
        singular_values,
    })
}
