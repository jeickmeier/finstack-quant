//! Cross-sectional regressors, latent outcomes and selection.
//! Generate latent outcomes first. The engine applies selection to the outcome
//! column only, leaving regressors available unless the caller masks them.

use super::{Budget, CrossOutcome, Layout, Simulation, invalid};
use crate::check_finite;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        integration::gauss_legendre_integrate_composite,
        random::poisson_inverse_cdf,
        special_functions::{
            f_survival_fractional, log_norm_cdf, logistic_tails, norm_cdf, norm_pdf,
            standard_normal_inv_cdf,
        },
        summation::{scaled_dot, scaled_norm},
    },
};

pub(super) fn index(beta: &[f64], x: &[f64]) -> Result<f64> {
    Ok(beta[0] + scaled_dot(&beta[1..], x)?)
}

// Compare in log odds so near-deterministic assignment never depends on
// rounding an upper-tail CDF to one.
pub(super) fn logit_choice(index: f64, z: f64) -> Result<f64> {
    Ok(f64::from(log_norm_cdf(z)? - log_norm_cdf(-z)? < index))
}

pub(super) fn layout(
    beta: &[f64],
    outcome: &CrossOutcome,
    rows: usize,
    budget: Budget,
) -> Result<Layout> {
    use CrossOutcome::*;
    let p = beta.len();
    if p < 2 {
        return Err(invalid("supply an intercept and at least one slope"));
    }
    check_finite(beta)?;
    let mut extra = 0;
    let mut additional = vec![];
    match outcome {
        Cluster { size, rho } => {
            if *size == 0 || !rows.is_multiple_of(*size) || !(0.0..=1.).contains(rho) {
                return Err(invalid("invalid cluster size or correlation"));
            }
            extra = 1;
            additional.push("cluster".into());
        }
        Iv {
            first_stage,
            direct,
            rho,
        } => {
            extra = first_stage.len();
            if extra == 0 || direct.len() != extra || !(-1.0..=1.).contains(rho) {
                return Err(invalid("instrument axes or error correlation disagree"));
            }
            budget.workspace(extra.saturating_mul(16))?;
            check_finite(first_stage.iter().chain(direct))?;
            additional.extend((1..=extra).map(|j| format!("z{j}")));
        }
        Ordered { cutpoints } => {
            check_finite(cutpoints)?;
            if cutpoints.is_empty() || cutpoints.windows(2).any(|w| w[0] >= w[1]) {
                return Err(invalid("ordered cutpoints must increase"));
            }
        }
        Multinomial { additional } => {
            if additional.is_empty() || additional.iter().any(|row| row.len() != p) {
                return Err(invalid(
                    "each nonbaseline alternative requires all coefficients",
                ));
            }
            check_finite(additional.iter().flatten())?;
            extra = additional.len() + 1;
            budget.work(
                rows.saturating_mul(p).saturating_mul(extra),
                "multinomial utility",
            )?;
        }
        Poisson => budget.work(rows.saturating_mul(2048), "Poisson quantiles")?,
        NegativeBinomial { size } => {
            if !(0.5..=4.5e15).contains(size) {
                return Err(invalid(
                    "negative binomial size is outside supported beta-tail bounds",
                ));
            }
            budget.work(rows.saturating_mul(64 * 128), "negative binomial quantiles")?;
        }
        Tobit { floor } | Truncated { floor } => check_finite([floor])?,
        Heckman { selection, rho } => {
            if selection.len() != p + 1 || !(-1.0..=1.).contains(rho) {
                return Err(invalid(
                    "selection requires a matched equation plus one exclusion and valid error correlation",
                ));
            }
            check_finite(selection)?;
            extra = 2;
            additional.extend(["exclusion".into(), "selected".into()]);
        }
        Quantile { probability } if !(*probability > 0. && *probability < 1.) => {
            return Err(invalid("quantile probability must be interior"));
        }
        Discontinuity { cutoff, effect } => {
            check_finite([cutoff, effect])?;
            additional.push("treated".into());
        }
        _ => {}
    }
    budget.workspace(p.saturating_mul(16))?;
    let mut names = vec!["y".into()];
    names.extend((1..p).map(|i| format!("x{i}")));
    names.extend(additional);
    Ok(Layout {
        innovations: p + extra,
        names,
    })
}

fn uniform(z: f64) -> Result<f64> {
    let p = norm_cdf(z)?;
    if p <= 0. || p >= 1. {
        return Err(Error::Computation(
            "normal coordinate rounds to a uniform endpoint".into(),
        ));
    }
    Ok(p)
}

// P(Y <= k) = I_{r/(r+mean)}(r,k+1). Invert the equivalent F tail.
fn negative_binomial(mean: f64, size: f64, p: f64) -> Result<f64> {
    let cdf = |k: u32| {
        let n = f64::from(k) + 1.;
        f_survival_fractional(mean / n, 2. * n, 2. * size)
    };
    let (mut left, mut right) = (0u32, 1u32);
    while cdf(right)? < p {
        left = right.checked_add(1).ok_or_else(|| {
            Error::Computation("count exceeds the supported integer range".into())
        })?;
        right = right.saturating_mul(2);
    }
    while left < right {
        let mid = left + (right - left) / 2;
        if cdf(mid)? >= p {
            right = mid;
        } else {
            left = mid + 1;
        }
    }
    Ok(f64::from(left))
}
fn correlated(rho: f64, common: f64, own: f64) -> f64 {
    rho * common + (1. - rho * rho).sqrt() * own
}

// Integrate the link derivative over the population index N(beta[0], s²).
// The probit convolution is Gaussian. For logit use the narrower density as
// the integration measure, keeping the peak resolved even under poor overlap.
fn population_derivative(beta: &[f64], probit: bool) -> Result<f64> {
    let mu = beta[0];
    let s = scaled_norm(&beta[1..])?;
    if probit {
        let sigma = scaled_norm(&[s, 1.])?;
        return Ok(norm_pdf(mu / sigma)? / sigma);
    }
    let density = |x| -> Result<f64> {
        let (p, q) = logistic_tails(x)?;
        Ok(p * q)
    };
    if s <= 1. {
        gauss_legendre_integrate_composite(
            |x| Ok(norm_pdf(x)? * density(mu + s * x)?),
            -10.,
            10.,
            16,
            16,
        )
    } else {
        let integral = gauss_legendre_integrate_composite(
            |x| Ok(density(x)? * norm_pdf((x - mu) / s)?),
            -40.,
            40.,
            16,
            64,
        )?;
        Ok(integral / s)
    }
}

pub(super) fn simulate(beta: &[f64], outcome: &CrossOutcome, z: &[Vec<f64>]) -> Result<Simulation> {
    use CrossOutcome::*;
    let mut result = Simulation::default();
    let p = beta.len() - 1;
    let mut ame = 0.;
    let shift = if let Quantile { probability } = outcome {
        standard_normal_inv_cdf(*probability)?
    } else {
        0.
    };
    for (i, row) in z.iter().enumerate() {
        let mut x = row[..p].to_vec();
        let mut error = row[p];
        let tail = &row[p + 1..];
        let mut more = vec![];
        if let Iv {
            first_stage,
            direct,
            rho,
        } = outcome
        {
            let v = x[0];
            x[0] = scaled_dot(first_stage, tail)? + v;
            error = correlated(*rho, v, error) + scaled_dot(direct, tail)?;
            more.extend_from_slice(tail);
            result.push("first_stage_error", v);
        }
        let mu = index(beta, &x)?;
        result.push("index", mu);
        let y = match outcome {
            Ols | Iv { .. } => mu + error,
            Hc | Quantile { .. } => {
                let scale = 0.5 + x[0].abs();
                result.push("scale", scale);
                mu + scale * (error - shift)
            }
            Cluster { size, rho } => {
                let group = i / size;
                more.push(group as f64);
                mu + rho.sqrt() * z[group * size][p + 1] + (1. - rho).sqrt() * error
            }
            Logit => {
                let (q, complement) = logistic_tails(mu)?;
                ame += q * complement;
                result.push("probability", q);
                logit_choice(mu, error)?
            }
            Probit => {
                ame += norm_pdf(mu)?;
                result.push("probability", norm_cdf(mu)?);
                f64::from(error < mu)
            }
            Ordered { cutpoints } => {
                result.push("latent", mu + error);
                cutpoints.partition_point(|c| *c < mu + error) as f64
            }
            Multinomial { additional } => {
                let mut best = f64::NEG_INFINITY;
                let mut choice = 0;
                for (j, &draw) in row[p..].iter().enumerate() {
                    let location = match j {
                        0 => 0.,
                        1 => mu,
                        _ => index(&additional[j - 2], &x)?,
                    };
                    let utility = location - log(-log_norm_cdf(draw)?);
                    result.push("utility", utility);
                    if utility > best {
                        best = utility;
                        choice = j;
                    }
                }
                choice as f64
            }
            Poisson | NegativeBinomial { .. } => {
                let mean = exp(mu);
                if !mean.is_finite() || mean <= 0. {
                    return Err(Error::Computation("count intensity overflow".into()));
                }
                result.push("mean", mean);
                let u = uniform(error)?;
                if let NegativeBinomial { size } = outcome {
                    negative_binomial(mean, *size, u)?
                } else {
                    poisson_inverse_cdf(mean, u).map_err(|e| {
                        Error::Computation(format!("generated Poisson quantile: {e}"))
                    })? as f64
                }
            }
            Tobit { floor } | Truncated { floor } => {
                let latent = mu + error;
                result.push("latent", latent);
                if matches!(outcome, Truncated { .. }) {
                    result.push("selected", f64::from(latent >= *floor));
                    latent
                } else {
                    latent.max(*floor)
                }
            }
            Heckman { selection, rho } => {
                let latent = mu + error;
                let score = index(&selection[..p + 1], &x)?
                    + selection[p + 1] * tail[0]
                    + correlated(*rho, error, tail[1]);
                let selected = f64::from(score > 0.);
                result.push("latent", latent);
                result.push("selection_index", score);
                result.push("selected", selected);
                more.extend([tail[0], selected]);
                latent
            }
            Discontinuity { cutoff, effect } => {
                let treated = f64::from(x[0] >= *cutoff);
                more.push(treated);
                result.push("untreated", mu + error);
                mu + error + effect * treated
            }
        };
        let mut observed = vec![y];
        observed.extend(x);
        observed.extend(more);
        result.values.push(observed);
    }
    result.truth.insert("beta".into(), beta.to_vec());
    if matches!(outcome, Logit | Probit) {
        let population = population_derivative(beta, matches!(outcome, Probit))?;
        result.truth.insert(
            "population_ame".into(),
            beta.iter().map(|b| b * population).collect(),
        );
        result.truth.insert(
            "ame".into(),
            beta.iter().map(|b| (ame / z.len() as f64) * b).collect(),
        );
    }
    if let Iv { direct, .. } = outcome {
        result
            .truth
            .insert("instrument_moments".into(), direct.clone());
    }
    if let Discontinuity { effect, .. } = outcome {
        result.push("effect", *effect);
    }
    Ok(result)
}
