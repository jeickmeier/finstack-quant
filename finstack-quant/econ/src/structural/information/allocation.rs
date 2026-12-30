//! Gaussian water filling and coupled information decisions.
//!
//! The budget can fix capacity in bits or the price of information per nat. Compare
//! the reported rank with the state dimension to see which problems leave directions
//! unobserved.

use super::{
    InformationAllocation, InformationBudget, InformationFit, InformationHousehold,
    InformationRegime, KalmanSpec, LIMIT, Mat, TOL, check_finite, check_work, check_workspace,
    covariance, discrepancy, failed, flat, invalid, matrix, rows, stable, symmetric,
};
use finstack_quant_core::{
    Result,
    math::elementary::{exp, expm1, log, powi},
};
use nalgebra::{DVector, SymmetricEigen};
use std::f64::consts::LN_2;

struct Allocation {
    posterior: Mat,
    shadow: Mat,
    gain: Mat,
    noise: Mat,
    bits: Option<f64>,
    price: f64,
    rank: usize,
}

fn eigensystem(matrix: &Mat) -> Result<(Mat, DVector<f64>)> {
    if !matrix.iter().all(|v| v.is_finite()) {
        return Err(failed("nonfinite Gaussian benefit"));
    }
    let e = SymmetricEigen::try_new(symmetric(matrix), f64::EPSILON, 2000)
        .ok_or_else(|| failed("unresolved symmetric eigensystem"))?;
    let cutoff = e.eigenvalues.amax() * 64. * f64::EPSILON * matrix.nrows() as f64;
    if e.eigenvalues.iter().any(|&v| !v.is_finite() || v < -cutoff) {
        return Err(failed("indefinite Gaussian iterate"));
    }
    Ok((
        e.eigenvectors,
        e.eigenvalues.map(|v| if v > cutoff { v } else { 0. }),
    ))
}

// The binding channels are the largest eigenvalues above their common
// posterior weighted variance. Solving in log space avoids product overflow.
fn threshold(d: &[f64], budget: InformationBudget) -> Result<f64> {
    if !d.iter().all(|x| x.is_finite() && *x >= 0.) {
        return Err(failed("invalid channel value"));
    }
    match budget {
        InformationBudget::Full => Ok(0.),
        InformationBudget::Price(p) if p >= 0. && p.is_finite() => Ok(p * 0.5),
        InformationBudget::Bits(b) if b >= 0. && b.is_finite() => {
            let mut levels: Vec<_> = d.iter().copied().filter(|&v| v > 0.).collect();
            levels.sort_unstable_by(|x, y| y.total_cmp(x));
            if b == 0. {
                return Ok(levels.first().copied().unwrap_or(0.));
            }
            if levels.is_empty() {
                return Err(invalid(
                    "a positive capacity needs an informative direction",
                ));
            }
            let mut level = log(levels[0]) - 2. * LN_2 * b;
            for (index, &v) in levels.iter().enumerate().skip(1) {
                let value = log(v);
                if value <= level {
                    break;
                }
                level += (value - level) / (index + 1) as f64;
            }
            let result = exp(level);
            if result <= 0. || result >= levels[0] {
                return Err(invalid("capacity exceeds numerical resolution"));
            }
            Ok(result)
        }
        _ => Err(invalid("finite nonnegative price or capacity required")),
    }
}

fn allocate(p: &Mat, w: &Mat, budget: InformationBudget) -> Result<Allocation> {
    let n = p.nrows();
    let (u, ev) = eigensystem(p)?;
    if matches!(
        budget,
        InformationBudget::Full | InformationBudget::Price(0.)
    ) {
        return Ok(Allocation {
            posterior: Mat::zeros(n, n),
            shadow: Mat::zeros(n, n),
            gain: Mat::identity(n, n),
            noise: Mat::zeros(n, n),
            bits: if ev.amax() > 0. { None } else { Some(0.) },
            price: 0.,
            rank: ev.iter().filter(|&&x| x > 0.).count(),
        });
    }
    let root = u * Mat::from_diagonal(&ev.map(f64::sqrt));
    let (v, d) = eigensystem(&(root.tr_mul(w) * &root))?;
    let z = root * v;
    let water = threshold(d.as_slice(), budget)?;
    let mut bits = 0.;
    let mut rank = 0;
    let mut gain = Mat::zeros(n, n);
    let mut shadow = w.clone();
    let mut posterior = Mat::zeros(n, n);
    let mut noise = Mat::zeros(n, n);
    for (col, &benefit) in z.column_iter().zip(d.iter()) {
        let variance = col * col.transpose();
        if benefit > water {
            let s = water / benefit;
            if !(s > 0. && s < 1.) {
                return Err(failed("unresolved posterior shrinkage"));
            }
            let direction = (w * col) / benefit;
            let weight = 1. - s;
            bits -= 0.5 * log(s) / LN_2;
            rank += 1;
            gain += (col * direction.transpose()) * weight;
            shadow -= (&direction * direction.transpose()) * (benefit * weight);
            noise += &variance * (s * weight);
            posterior += variance * s;
        } else {
            posterior += variance;
        }
    }
    if let InformationBudget::Bits(requested) = budget
        && (bits - requested).abs() > TOL * (1. + requested)
    {
        return Err(failed("unresolved bit allocation"));
    }
    if ![bits, 2. * water]
        .iter()
        .chain(gain.iter())
        .chain(shadow.iter())
        .chain(noise.iter())
        .chain(posterior.iter())
        .all(|v| v.is_finite())
    {
        return Err(failed("unresolved signal matrices"));
    }
    Ok(Allocation {
        posterior,
        shadow: symmetric(&shadow),
        gain,
        noise,
        bits: Some(bits),
        price: 2. * water,
        rank,
    })
}

impl Allocation {
    fn report(&self, prior: &Mat, iterations: usize, residual: f64) -> InformationAllocation {
        InformationAllocation {
            prior: rows(prior),
            posterior: rows(&self.posterior),
            gain: rows(&self.gain),
            innovation: rows(&(prior - &self.posterior)),
            private_noise: rows(&self.noise),
            shadow: rows(&self.shadow),
            bits: self.bits,
            price: self.price,
            rank: self.rank,
            slope: None,
            system: None,
            iterations,
            residual,
        }
    }
}

fn steady(
    a: &Mat,
    q: &Mat,
    w: &Mat,
    beta: f64,
    budget: InformationBudget,
    target: Option<&[f64]>,
) -> Result<InformationAllocation> {
    let n = a.nrows();
    if !(0. ..1.).contains(&beta) {
        return Err(invalid("discount must be in [0,1)"));
    }
    let mut v = DVector::zeros(n);
    if let Some(target) = target {
        if target.len() != n {
            return Err(invalid("forecast target has wrong width"));
        }
        check_finite(target)?;
        v.copy_from_slice(target);
    } else {
        v[0] = 1.;
    }
    let mut prior = stable(a, q)?;
    let mut effective = w.clone();
    for iterations in 1..=LIMIT {
        check_work(
            n.saturating_pow(3).saturating_mul(32 * iterations),
            "Gaussian information",
        )?;
        let allocation = allocate(&prior, &effective, budget)?;
        let next_prior = symmetric(&(a * &allocation.posterior * a.transpose() + q));
        let next_effective = symmetric(&(w + a.tr_mul(&allocation.shadow) * a * beta));
        let error =
            discrepancy(&next_prior, &prior)?.max(discrepancy(&next_effective, &effective)?);
        if error < TOL {
            let mut report = allocation.report(&prior, iterations, error);
            let g = &allocation.gain;
            let missed = Mat::identity(n, n) - g;
            let consensus = stable(&(a * &missed), q)?;
            let revision = g.transpose() * &v;
            let variation = &consensus * &revision;
            let variance = revision.dot(&variation);
            if !variance.is_finite() {
                return Err(failed("unresolved revision variance"));
            }
            if variance > 0. {
                let slope = v.dot(&(&missed * variation)) / variance;
                if !slope.is_finite() {
                    return Err(failed("unresolved consensus regression"));
                }
                report.slope = Some(slope);
            }
            let mut t = Mat::zeros(2 * n, 2 * n);
            t.view_mut((0, 0), (n, n)).copy_from(a);
            t.view_mut((n, 0), (n, n)).copy_from(&(g * a));
            t.view_mut((n, n), (n, n)).copy_from(&(&missed * a));
            let mut loading = Mat::identity(2 * n, n);
            loading.view_mut((n, 0), (n, n)).copy_from(g);
            let mut innovation = &loading * q * loading.transpose();
            let lower = innovation.view((n, n), (n, n)) + allocation.noise;
            innovation.view_mut((n, n), (n, n)).copy_from(&lower);
            let innovation = symmetric(&innovation);
            let mut observation = Mat::zeros(n, 2 * n);
            observation.view_mut((0, n), (n, n)).fill_diagonal(1.);
            report.system = Some(KalmanSpec {
                initial_mean: vec![0.; 2 * n],
                initial_covariance: flat(&stable(&t, &innovation)?),
                transition: flat(&t),
                state_offset: vec![0.; 2 * n],
                process_covariance: flat(&innovation),
                observation: flat(&observation),
                observation_offset: vec![0.; n],
                measurement_covariance: vec![0.; n * n],
                horizon: 0,
            });
            return Ok(report);
        }
        prior = next_prior;
        effective = next_effective;
    }
    Err(failed("stationary water filling did not converge"))
}

pub(super) fn gaussian(
    prior: &[Vec<f64>],
    loss: &[Vec<f64>],
    budget: InformationBudget,
    transition: Option<&[Vec<f64>]>,
    beta: f64,
    target: Option<&[f64]>,
) -> Result<InformationFit> {
    let n = prior.len();
    let q = covariance(prior, n)?;
    let w = covariance(loss, n)?;
    let a = transition
        .map(|t| matrix(t, n, n))
        .transpose()?
        .unwrap_or_else(|| Mat::zeros(n, n));
    steady(&a, &q, &w, beta, budget, target).map(|v| InformationFit::Gaussian(Box::new(v)))
}

pub(super) fn dynamic(
    initial: &[Vec<f64>],
    transition: &[Vec<f64>],
    loss: &[Vec<f64>],
    beta: f64,
    regimes: &[InformationRegime],
) -> Result<InformationFit> {
    let n = initial.len();
    let len = regimes.len();
    let last = regimes.last().ok_or_else(|| invalid("empty regime path"))?;
    check_workspace(n.saturating_pow(2).saturating_mul(len).saturating_mul(144))?;
    let cost = n.saturating_pow(3).saturating_mul(len).saturating_mul(64);
    check_work(cost, "attention path")?;
    let first = covariance(initial, n)?;
    let a = matrix(transition, n, n)?;
    let w = covariance(loss, n)?;
    let shocks = regimes
        .iter()
        .map(|s| covariance(&s.covariance, n))
        .collect::<Result<Vec<_>>>()?;
    let terminal = steady(&a, &shocks[len - 1], &w, beta, last.budget, None)?;
    let tail = matrix(&terminal.shadow, n, n)?;
    let mut shadows = vec![tail.clone(); len + 1];
    for iterations in 1..=LIMIT {
        check_work(cost.saturating_mul(iterations), "attention path")?;
        let mut prior = first.clone();
        let mut path = Vec::with_capacity(len);
        for (t, regime) in regimes.iter().enumerate() {
            let value = &w + a.tr_mul(&shadows[t + 1]) * &a * beta;
            let step = allocate(&prior, &value, regime.budget)?;
            path.push(step.report(&prior, iterations, 0.));
            if t + 1 < len {
                prior = symmetric(&(&a * step.posterior * a.transpose() + &shocks[t + 1]));
            }
        }
        let mut error = 0_f64;
        let mut next = tail.clone();
        for t in (0..len).rev() {
            let value = &w + a.tr_mul(&next) * &a * beta;
            let step = allocate(&matrix(&path[t].prior, n, n)?, &value, regimes[t].budget)?;
            next = step.shadow;
            error = error.max(discrepancy(&shadows[t], &next)?);
            shadows[t] = (&shadows[t] + &next) * 0.5;
        }
        if error < TOL {
            for step in &mut path {
                step.residual = error;
            }
            return Ok(InformationFit::Dynamic {
                path,
                terminal: Box::new(terminal),
            });
        }
    }
    Err(failed("forward-backward shadow values did not converge"))
}

pub(super) fn strategic(
    prior: &[Vec<f64>],
    exposures: &[Vec<f64>],
    coupling: &[Vec<f64>],
    weights: &[f64],
    budget: InformationBudget,
) -> Result<InformationFit> {
    let (n, k) = (prior.len(), weights.len());
    let cost = n
        .saturating_mul(k)
        .saturating_mul(n.saturating_add(k))
        .saturating_mul(4);
    check_work(cost, "strategic information")?;
    let p = covariance(prior, n)?;
    let x = matrix(exposures, k, n)?;
    let c = matrix(coupling, k, k)?;
    if weights.iter().any(|&w| !w.is_finite() || w <= 0.) {
        return Err(invalid("positive block weights required"));
    }
    let mut response = Mat::zeros(k, n);
    for iterations in 1..=LIMIT {
        check_work(cost.saturating_mul(iterations), "strategic attention")?;
        let mut target = &x + &c * &response;
        let value = target
            .row_iter()
            .zip(weights)
            .map(|(v, w)| (v * &p * v.transpose())[(0, 0)] * w)
            .collect::<Vec<_>>();
        let water = threshold(&value, budget)?;
        let mut bits = Vec::with_capacity(k);
        for (mut row, d) in target.row_iter_mut().zip(value) {
            if d > water {
                let s = water / d;
                row *= 1. - s;
                bits.push(if s == 0. {
                    None
                } else {
                    Some(-log(s) / (2. * LN_2))
                });
            } else {
                row.fill(0.);
                bits.push(Some(0.));
            }
        }
        let residual = discrepancy(&target, &response)?;
        if residual < TOL {
            if let InformationBudget::Bits(total) = budget
                && (bits.contains(&None)
                    || (bits.iter().flatten().sum::<f64>() - total).abs() > TOL * (1. + total))
            {
                return Err(failed("unresolved shared capacity"));
            }
            if !(2. * water).is_finite() {
                return Err(failed("overflow in block price"));
            }
            return Ok(InformationFit::Strategic {
                responses: rows(&target),
                bits,
                price: 2. * water,
                iterations,
                residual,
            });
        }
        response = target;
    }
    Err(failed("strategic attention fixed point did not converge"))
}

pub(super) fn household(
    persistence: f64,
    households: &[InformationHousehold],
) -> Result<InformationFit> {
    let n = households
        .first()
        .ok_or_else(|| invalid("empty household block"))?
        .jacobian
        .len();
    if n == 0
        || !(0. ..=1.).contains(&persistence)
        || (households.iter().map(|h| h.mass).sum::<f64>() - 1.).abs() > TOL
    {
        return Err(invalid(
            "invalid household weights, persistence or date grid",
        ));
    }
    check_work(
        n.saturating_pow(3).saturating_mul(households.len()),
        "household news",
    )?;
    check_workspace(
        n.saturating_pow(2)
            .saturating_mul(households.len())
            .saturating_mul(16),
    )?;
    let mut jacobian = Mat::zeros(n, n);
    let mut gains = Vec::new();
    let mut choices = Vec::new();
    for h in households {
        check_finite(&[h.mass, h.variance, h.exposure, h.curvature])?;
        if h.mass <= 0. || h.variance <= 0. || h.curvature <= 0. {
            return Err(invalid(
                "positive household mass, prior and curvature required",
            ));
        }
        let j = matrix(&h.jacobian, n, n)?;
        let value = h.curvature * h.variance * powi(h.exposure, 2);
        let water = threshold(&[value], h.budget)?;
        let g = if matches!(
            h.budget,
            InformationBudget::Full | InformationBudget::Price(0.)
        ) {
            1.
        } else if value > water {
            1. - water / value
        } else {
            0.
        };
        gains.push(g);
        choices.push(h.choices.as_ref().map(crate::attention).transpose()?);
        for s in 0..n {
            let mut previous = 0.;
            for date in 0..=s {
                let weight = if date == s {
                    1.
                } else {
                    let revealed = if g >= 1. {
                        1.
                    } else {
                        -expm1((date + 1) as f64 * log(1. - g))
                    };
                    revealed * (g + (1. - g) * powi(persistence, (s - date) as i32))
                };
                for t in date..n {
                    jacobian[(t, s)] += h.mass * (weight - previous) * j[(t - date, s - date)];
                }
                previous = weight;
            }
        }
    }
    if !jacobian.iter().all(|x| x.is_finite()) {
        return Err(failed("unresolved household response"));
    }
    Ok(InformationFit::Household {
        gains,
        jacobian: rows(&jacobian),
        choices,
    })
}
