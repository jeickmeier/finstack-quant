//! Matching, timing and anticipation live here so every study uses the same rows.
//!
//! Convert calendar labels to horizons relative to the first forecast period.
//! A column’s implementation date selects its news tenor. Keep the caller’s
//! date order when stacking all outcomes back into the response matrix.
use super::{kernel::*, types::*};
use crate::{check_finite, check_names, check_work};
use finstack_quant_core::{Result, math::elementary::powi};

pub(super) fn slot(s: &CounterfactualSpec, i: usize) -> usize {
    (s.dates[i] - s.decision - 1) as usize
}
pub(super) fn news(s: &CounterfactualSpec, j: usize) -> usize {
    s.implementation
        .as_ref()
        .map_or(0, |d| (d[j] - s.decision - 1) as usize)
}

fn named(axis: &[String], name: &str) -> Result<usize> {
    axis.iter()
        .position(|x| x == name)
        .ok_or_else(|| invalid("response label not in fitted model"))
}

fn policy(s: &CounterfactualSpec, fit: &crate::PolicyFit, shocks: &[String]) -> Result<Mat> {
    let n = fit.variables.len();
    let q = fit.shocks.len();
    let k = s.instruments.len();
    let h = s.dates.len();
    guard(n.max(q).max(h), 1)?;
    check_work(
        n.saturating_pow(2)
            .saturating_mul(k)
            .saturating_mul(h)
            .saturating_mul(2),
        "policy news",
    )?;
    check_names(&fit.variables, false)?;
    check_names(&fit.shocks, false)?;
    if !fit.exists || !fit.unique || shocks.len() != k {
        return Err(invalid(
            "a unique policy and a shock per column are required",
        ));
    }
    let read = |data: &Option<Vec<f64>>, m: usize| -> Result<Mat> {
        let flat = data
            .as_deref()
            .ok_or_else(|| invalid("missing policy operator"))?;
        if flat.len() != n * m {
            return Err(invalid("invalid policy dimensions"));
        }
        check_finite(flat)?;
        Ok(Mat::from_row_slice(n, m, flat))
    };
    let p = read(&fit.transition, n)?;
    let b = read(&fit.impact, q)?;
    let c = if (0..k).any(|j| news(s, j) > 0) {
        Some(read(&fit.anticipation, n)?)
    } else {
        None
    };
    let ids = s
        .outcomes
        .iter()
        .map(|name| named(&fit.variables, name))
        .collect::<Result<Vec<_>>>()?;
    let mut r = Mat::zeros(s.baseline.len(), k);
    for (j, shock) in shocks.iter().enumerate() {
        let horizon = news(s, j);
        let mut effects = Mat::zeros(n, h);
        effects.set_column(horizon, &b.column(named(&fit.shocks, shock)?));
        if let Some(c) = &c {
            for t in (0..horizon).rev() {
                let lead = c * effects.column(t + 1);
                effects.set_column(t, &lead);
            }
        }
        for t in 1..h {
            let state = &p * effects.column(t - 1) + effects.column(t);
            effects.set_column(t, &state);
        }
        for date in 0..h {
            for (i, &idx) in ids.iter().enumerate() {
                r[(date * ids.len() + i, j)] = effects[(idx, slot(s, date))];
            }
        }
    }
    Ok(r)
}

pub(super) fn reference(s: &CounterfactualSpec) -> Result<Mat> {
    let (h, o, k) = (s.dates.len(), s.outcomes.len(), s.instruments.len());
    let Some(source) = &s.source else {
        return matrix(&s.responses, h * o, k);
    };
    if !s.responses.is_empty() {
        return Err(invalid("choose a response matrix or an adapter"));
    }
    let mut r = Mat::zeros(h * o, k);
    match source {
        PolicySource::Policy { fit, shocks } => return policy(s, fit, shocks),
        PolicySource::Household { fit, inputs } => {
            if inputs.len() != k {
                return Err(invalid("missing household inputs"));
            }
            for (j, input) in inputs.iter().enumerate() {
                let mut choices = fit.jacobians.iter().filter(|x| x.input == *input);
                let jac = choices
                    .next()
                    .ok_or_else(|| invalid("missing household Jacobian"))?;
                if choices.next().is_some() {
                    return Err(invalid("ambiguous household Jacobian"));
                }
                for (i, name) in s.outcomes.iter().enumerate() {
                    let x = match name.as_str() {
                        "consumption" => &jac.consumption,
                        "assets" => &jac.assets,
                        _ => {
                            return Err(invalid("household outcome must be consumption or assets"));
                        }
                    };
                    if x.len() < h || x.iter().take(h).any(|row| row.len() < h) {
                        return Err(invalid("unsupported household horizon"));
                    }
                    for t in 0..h {
                        r[(t * o + i, j)] = x[slot(s, t)][news(s, j)];
                    }
                }
            }
        }
        PolicySource::Identified { fit, columns } => {
            let names = &fit.spec.names;
            let n = names.len();
            check_names(names, false)?;
            if columns.len() != k
                || columns.iter().any(|c| *c >= n)
                || fit.responses.len()
                    != fit
                        .spec
                        .horizon
                        .saturating_add(1)
                        .saturating_mul(n)
                        .saturating_mul(n)
            {
                return Err(invalid("invalid identified shock axis"));
            }
            for (i, name) in s.outcomes.iter().enumerate() {
                let y = named(names, name)?;
                for (j, &c) in columns.iter().enumerate() {
                    for t in 0..h {
                        if let Some(lag) = slot(s, t).checked_sub(news(s, j)) {
                            if lag > fit.spec.horizon {
                                return Err(invalid("unsupported impulse horizon"));
                            }
                            r[(t * o + i, j)] = fit.responses[(lag * n + y) * n + c];
                        }
                    }
                }
            }
        }
        PolicySource::Local { fits, state } => {
            if fits.len() != o * k {
                return Err(invalid(
                    "one local projection per outcome and direction required",
                ));
            }
            for (pair, fit) in fits.iter().enumerate() {
                if fit
                    .spec
                    .identification
                    .as_ref()
                    .is_none_or(|text| text.trim().is_empty())
                {
                    return Err(invalid(
                        "a local projection requires an explicit causal identification",
                    ));
                }
                let (i, j) = (pair / k, pair % k);
                let mut effect = vec![None; h];
                for x in &fit.responses {
                    let lag = x.horizon as usize;
                    if x.state == *state && lag < h {
                        if effect[lag].is_some() {
                            return Err(invalid("duplicate projection horizon"));
                        }
                        effect[lag] = x.effect;
                    }
                }
                for t in 0..h {
                    if let Some(lag) = slot(s, t).checked_sub(news(s, j)) {
                        r[(t * o + i, j)] = effect[lag]
                            .ok_or_else(|| invalid("unavailable local projection effect"))?;
                    }
                }
            }
        }
    }
    Ok(r)
}

// Discount only newly revealed information along each diagonal, then mix cohorts.
pub(super) fn transform(s: &CounterfactualSpec, r: Mat) -> Result<Mat> {
    check_finite(r.iter())?;
    let Some(info) = &s.information else {
        return Ok(r);
    };
    let (h, o, k) = (s.dates.len(), s.outcomes.len(), s.instruments.len());
    if !(0.0..=1.).contains(&info.cognition) || !(0.0..=1.).contains(&info.sticky) || k != h {
        return Err(invalid(
            "anticipation requires a square date menu and probabilities in [0,1]",
        ));
    }
    let mut ix = vec![0; h];
    let mut col = vec![None; h];
    for i in 0..h {
        ix[slot(s, i)] = i;
        if col[news(s, i)].replace(i).is_some() || s.units[i] != s.units[0] {
            return Err(invalid(
                "one common-unit instrument per implementation date required",
            ));
        }
    }
    let mut discounted = r.clone();
    let mut result = r.clone();
    for j in 1..h {
        let cur = col[j].ok_or_else(failed)?;
        let prev = col[j - 1].ok_or_else(failed)?;
        let factor = powi(info.cognition, j as i32);
        for t in 0..h {
            for i in 0..o {
                let row = ix[t] * o + i;
                let (old, lag, sticky) = if t == 0 {
                    (0., 0., 0.)
                } else {
                    let a = (ix[t - 1] * o + i, prev);
                    (r[a], discounted[a], result[a])
                };
                discounted[(row, cur)] = lag + factor * (r[(row, cur)] - old);
                result[(row, cur)] =
                    info.sticky * sticky + (1. - info.sticky) * discounted[(row, cur)];
            }
        }
    }
    check_finite(result.iter())?;
    Ok(result)
}
