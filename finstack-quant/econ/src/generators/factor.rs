//! Common factors, conditional covariance and structural observation equations.
//! Primitive shocks are kept in simulation order. Quarterly factor outputs
//! aggregate the unmasked monthly series, including any burn-in history.

use super::{Budget, FactorDesign, GeneratorDesign, Layout, Simulation, invalid};
use crate::{check_finite, structural::perturb::PrunedPolicy};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::exp,
        special_functions::{norm_cdf, standard_normal_inv_cdf, student_t_inv_cdf},
        summation::scaled_dot,
    },
};

fn matrix(data: &[Vec<f64>], rows: usize, columns: usize) -> Result<()> {
    if data.len() != rows || data.iter().any(|row| row.len() != columns) {
        return Err(invalid(
            "multivariate loading or transition dimensions disagree",
        ));
    }
    check_finite(data.iter().flatten())
}

pub(super) fn layout(s: &GeneratorDesign, rows: usize, budget: Budget) -> Result<Layout> {
    use GeneratorDesign::*;
    let (innovations, columns, prefix) = match s {
        Factors(f) => {
            let (n, r) = (f.loadings.len(), f.transition.len());
            if n == 0
                || r == 0
                || !f.persistence.is_finite()
                || f.persistence.abs() >= 1.
                || !f.std.is_finite()
                || f.std < 0.
                || f.quarterly > n
                || f.quantile.is_some_and(|q| !(q > 0. && q < 1.))
            {
                return Err(invalid(
                    "invalid factor dimensions, idiosyncratic law, frequency or quantile",
                ));
            }
            matrix(&f.transition, r, r)?;
            matrix(&f.loadings, n, r)?;
            let shocks = if let Some(impact) = &f.impact {
                let k = impact.first().map_or(0, Vec::len);
                if k == 0 {
                    return Err(invalid("empty factor shock axis"));
                }
                matrix(impact, r, k)?;
                k
            } else {
                r
            };
            if let Some(df) = f.degrees {
                if !df.is_finite() || df <= 2. {
                    return Err(invalid("factor Student degrees must exceed two"));
                }
                budget.work(
                    rows.saturating_mul(n).saturating_mul(2048),
                    "factor quantiles",
                )?;
            }
            for block in [&f.lagged, &f.log_scale].into_iter().flatten() {
                matrix(block, n, r)?;
            }
            budget.work(
                rows.saturating_mul(r)
                    .saturating_mul(r.saturating_add(3 * n).saturating_add(shocks)),
                "factor paths",
            )?;
            (n + shocks, n, "series")
        }
        MultivariateGarch {
            impact,
            omega,
            alpha,
            beta,
        } => {
            let n = omega.len();
            matrix(impact, n, n)?;
            check_finite(omega.iter().chain([alpha, beta]))?;
            if n < 2
                || omega.iter().any(|v| *v <= 0.)
                || *alpha < 0.
                || *beta < 0.
                || alpha + beta >= 1.
            {
                return Err(invalid(
                    "invalid constant-correlation GARCH variance parameters",
                ));
            }
            for (i, row) in impact.iter().enumerate() {
                if row[i] <= 0.
                    || row[i + 1..].iter().any(|x| *x != 0.)
                    || (scaled_dot(row, row)? - 1.).abs() > 1e-12
                {
                    return Err(invalid(
                        "need a lower correlation factor with positive diagonal and unit row norms",
                    ));
                }
            }
            budget.work(
                rows.saturating_mul(n.saturating_pow(2)),
                "multivariate GARCH",
            )?;
            (n, n, "return")
        }
        Structural {
            policy,
            order,
            scale,
            initial,
            observables,
            trends,
            measurement_std,
        } => {
            let n = policy.model.variables.len();
            let k = policy.model.shocks.len();
            let m = observables.len();
            check_finite(
                initial
                    .iter()
                    .chain(trends)
                    .chain(measurement_std)
                    .chain([scale]),
            )?;
            if !(1..=3).contains(order)
                || *scale < 0.
                || initial.len() != n
                || m == 0
                || trends.len() != m
                || measurement_std.len() != m
                || measurement_std.iter().any(|x| *x < 0.)
            {
                return Err(invalid(
                    "invalid pruned policy scale, order, initial or measurement axes",
                ));
            }
            budget.workspace(m.saturating_mul(16))?;
            return Ok(Layout {
                innovations: k + m,
                names: observables.clone(),
            });
        }
        PolicyEffects {
            effects,
            std,
            correlation,
        } => {
            check_finite(effects.iter().chain([std, correlation]))?;
            if effects.is_empty() || *std < 0. || correlation.abs() > 1. {
                return Err(invalid("invalid policy draw scales or empty path"));
            }
            (effects.len(), effects.len(), "effect")
        }
        _ => return Err(invalid("expected a multivariate measurement design")),
    };
    budget.workspace(columns.saturating_mul(16))?;
    Ok(Layout {
        innovations,
        names: (1..=columns).map(|j| format!("{prefix}{j}")).collect(),
    })
}

fn factors(f: &FactorDesign, z: &[Vec<f64>]) -> Result<Simulation> {
    let n = f.loadings.len();
    let r = f.transition.len();
    let mut lag = vec![0.; r];
    let mut errors = vec![0.; n];
    let shocks = f.impact.as_ref().map_or(r, |b| b[0].len());
    let quantile = |p| match f.degrees {
        Some(df) => Ok(student_t_inv_cdf(p, df)? * ((df - 2.) / df).sqrt()),
        None => standard_normal_inv_cdf(p),
    };
    let critical = f.quantile.map(quantile).transpose()?;
    let mut out = Simulation::default();
    let mut monthly = Vec::with_capacity(n * z.len());
    for (t, row) in z.iter().enumerate() {
        let factors = f
            .transition
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let shock = if let Some(b) = &f.impact {
                    scaled_dot(&b[i], &row[..shocks])?
                } else {
                    row[i]
                };
                Ok(scaled_dot(a, &lag)? + shock)
            })
            .collect::<Result<Vec<f64>>>()?;
        let mut values = Vec::with_capacity(n);
        for (j, load) in f.loadings.iter().enumerate() {
            let mut common = scaled_dot(load, &factors)?;
            if let Some(b) = &f.lagged {
                common += scaled_dot(&b[j], &lag)?;
            }
            let sigma = if let Some(b) = &f.log_scale {
                f.std * exp(scaled_dot(&b[j], &factors)?)
            } else {
                f.std
            };
            let predictable = f.persistence * errors[j];
            if let Some(q) = critical {
                out.push("quantile", common + predictable + sigma * q);
            }
            let normal = row[shocks + j];
            let innovation = if f.degrees.is_some() {
                -normal.signum() * quantile(norm_cdf(-normal.abs())?)?
            } else {
                normal
            };
            errors[j] = predictable + sigma * innovation;
            let value = common + errors[j];
            out.push("common", common);
            out.push("idiosyncratic", errors[j]);
            monthly.push(value);
            if j >= n - f.quarterly && t >= 4 && (t + 1).is_multiple_of(3) {
                let aggregate = |path: &[f64]| {
                    [1., 2., 3., 2., 1.]
                        .iter()
                        .enumerate()
                        .map(|(i, w)| w * path[(t - i) * n + j])
                        .sum::<f64>()
                };
                let total = aggregate(&monthly);
                out.push("quarterly_common", aggregate(&out.truth["common"]));
                out.push("quarterly", total);
                values.push(total);
            } else {
                values.push(value);
            }
        }
        out.values.push(values);
        for &v in &factors {
            out.push("factors", v);
        }
        lag = factors;
    }
    out.truth.insert("monthly".into(), monthly);
    Ok(out)
}

// Solve the shared policy once before allocating draws or scheduling workers.
pub(super) fn policy(
    s: &GeneratorDesign,
    rows: usize,
    budget: Budget,
) -> Result<Option<PrunedPolicy>> {
    let GeneratorDesign::Structural {
        policy,
        order,
        scale,
        ..
    } = s
    else {
        return Ok(None);
    };
    let law = PrunedPolicy::new(policy, *order, *scale)?;
    let k = law.shocks.len();
    let n = law.variables.len();
    let size = (k + n).saturating_pow(*order as u32).saturating_mul(n);
    budget.work(
        rows.saturating_mul(size.saturating_add(law.domain.work)),
        "structural simulation",
    )?;
    budget.workspace(
        rows.saturating_mul(n)
            .saturating_mul(4)
            .saturating_add(law.domain.workspace),
    )?;
    Ok(Some(law))
}

pub(super) fn simulate(
    s: &GeneratorDesign,
    z: &[Vec<f64>],
    law: Option<&PrunedPolicy>,
) -> Result<Simulation> {
    use GeneratorDesign::*;
    let mut out = Simulation::default();
    match s {
        Factors(f) => return factors(f, z),
        MultivariateGarch {
            impact,
            omega,
            alpha,
            beta,
        } => {
            let mut variance = omega
                .iter()
                .map(|w| w / (1. - alpha - beta))
                .collect::<Vec<_>>();
            for row in z {
                let mut values = vec![];
                for (i, b) in impact.iter().enumerate() {
                    let y = scaled_dot(b, row)? * variance[i].sqrt();
                    out.push("variance", variance[i]);
                    values.push(y);
                    variance[i] = omega[i] + alpha * y * y + beta * variance[i];
                }
                out.values.push(values);
            }
        }
        PolicyEffects {
            effects,
            std,
            correlation,
        } => {
            let scale = (1. - correlation * correlation).sqrt();
            for row in z {
                let mut shock = row[0];
                let mut values = vec![effects[0] + std * shock];
                for i in 1..row.len() {
                    shock = correlation * shock + scale * row[i];
                    values.push(effects[i] + std * shock);
                }
                out.values.push(values);
            }
            out.truth.insert("effects".into(), effects.clone());
        }
        Structural {
            initial,
            observables,
            trends,
            measurement_std,
            ..
        } => {
            let law = law.ok_or_else(|| invalid("missing structural policy"))?;
            let k = law.shocks.len();
            let indices = observables
                .iter()
                .map(|name| {
                    law.variables
                        .iter()
                        .position(|v| v == name)
                        .ok_or_else(|| invalid("unknown structural observable"))
                })
                .collect::<Result<Vec<_>>>()?;
            let mut state = law.initial(initial)?;
            for (t, row) in z.iter().enumerate() {
                // A valid initial state can leave the model's open domain on a
                // particular innovation path. Only this path has failed.
                let levels = law.advance(&mut state, &row[..k]).map_err(|e| {
                    Error::Computation(format!("structural simulation step {t}: {e}"))
                })?;
                for &x in &levels {
                    out.push("states", x);
                }
                let mut values = vec![];
                for (j, &i) in indices.iter().enumerate() {
                    let signal = levels[i] + trends[j] * t as f64;
                    out.push("signal", signal);
                    values.push(signal + measurement_std[j] * row[k + j]);
                }
                out.values.push(values);
            }
        }
        _ => return Err(invalid("expected a multivariate measurement design")),
    }
    Ok(out)
}
