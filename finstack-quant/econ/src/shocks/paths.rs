//! Impulses, normalization and forecast-error variance.
//!
//! Compute shares, band integrals and historical paths before applying
//! reporting scales and cumulative sums. This preserves unit innovations
//! for variance and accounting calculations.

use super::{accounting, inference, model::*};
use crate::{
    IdentificationSpec, check_finite, check_names, check_work, check_workspace, identify,
    series::var,
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, summation::neumaier_sum},
};
use nalgebra::DMatrix;
use std::collections::BTreeSet;

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}

fn prepare(request: &ShockSpec) -> Result<(IdentificationSpec, Option<ShockHistory>)> {
    let spec = &request.spec;
    let (k, p, h) = (spec.names.len(), spec.lags, spec.horizon);
    if k == 0 || p == 0 || h == 0 {
        return Err(invalid(
            "shock accounting requires variables, lags and a positive horizon",
        ));
    }
    check_names(&spec.names, false)?;
    let n = match &request.source {
        ShockSource::Fixed { history, .. } => history.as_ref().map_or(0, |data| data.periods.len()),
        ShockSource::Estimated { values, .. } => (values.len() / k).saturating_sub(p),
    };
    let width = p.saturating_mul(k);
    let path = k.saturating_pow(2).saturating_mul(h.saturating_add(1));
    let historical = n
        .saturating_mul(k.saturating_pow(2))
        .saturating_mul(request.events.len().saturating_add(3));
    let frequency = request.bands.len().saturating_mul(k.saturating_pow(2));
    check_workspace(
        path.saturating_mul(12)
            .saturating_add(width.saturating_pow(2).saturating_mul(4))
            .saturating_add(historical)
            .saturating_add(frequency.saturating_mul(6)),
    )?;
    check_work(
        path.saturating_add(historical)
            .saturating_mul(width)
            .saturating_add(frequency.saturating_mul(h.saturating_pow(2)))
            .saturating_add(n.saturating_mul(width.saturating_pow(2))),
        "structural shock paths",
    )?;
    let mut scaled = BTreeSet::new();
    if request.scales.iter().any(|s| {
        s.shock >= k
            || s.response >= k
            || !s.target.is_finite()
            || s.target == 0.
            || !scaled.insert(s.shock)
    }) {
        return Err(invalid(
            "each normalization requires a distinct shock and finite nonzero target",
        ));
    }
    if request
        .bands
        .iter()
        .any(|&[lo, hi]| !(0. <= lo && lo < hi && hi <= std::f64::consts::PI))
    {
        return Err(invalid("frequency bands must increase within [0, pi]"));
    }
    let (coefficients, covariance, history) = match &request.source {
        ShockSource::Fixed {
            coefficients,
            covariance,
            history,
        } => {
            if request.inference.is_some() {
                return Err(invalid(
                    "sampling inference requires estimated VAR equations",
                ));
            }
            (coefficients.clone(), covariance.clone(), history.clone())
        }
        ShockSource::Estimated { values, periods } => {
            let (fit, _) = var::reduced_form(values, spec, false)?;
            let dates = if let Some(dates) = periods {
                if dates.len() != p + n || !consecutive(dates) {
                    return Err(invalid(
                        "estimated VAR requires consecutive ordinals for every row",
                    ));
                }
                dates[p..].to_vec()
            } else {
                (p..p + n).map(|t| t as i32).collect()
            };
            let history = ShockHistory {
                initial: values[..width].to_vec(),
                periods: dates,
                innovations: fit.innovations,
                deterministic: None,
            };
            (fit.coefficients, fit.covariance, Some(history))
        }
    };
    if history.is_none() && !request.events.is_empty() {
        return Err(invalid("dated shocks require historical innovations"));
    }
    Ok((
        IdentificationSpec {
            spec: spec.clone(),
            coefficients,
            covariance,
            method: request.method.clone(),
            innovations: history.as_ref().map(|data| data.innovations.clone()),
            periods: history.as_ref().map(|data| data.periods.clone()),
        },
        history,
    ))
}

pub(super) fn consecutive(dates: &[i32]) -> bool {
    dates
        .windows(2)
        .all(|pair| pair[0].checked_add(1) == Some(pair[1]))
}

fn accumulate(response: &mut [f64], width: usize) -> Result<()> {
    for i in width..response.len() {
        response[i] = crate::ensure_finite_computation(
            response[i] + response[i - width],
            "cumulative impulse overflow",
        )?;
    }
    Ok(())
}

pub(super) fn transform(request: &ShockSpec, raw: &mut [f64]) -> Result<Vec<f64>> {
    let k = request.spec.names.len();
    let mut multipliers = vec![1.; k];
    for scale in &request.scales {
        let row = &raw[scale.response * k..][..k];
        let initial = row[scale.shock];
        if initial.abs() <= 64. * f64::EPSILON * crate::max_abs(row) {
            return Err(invalid(
                "cannot normalize a shock at zero or unresolved impact",
            ));
        }
        let multiplier = scale.target / initial;
        if !multiplier.is_finite() || multiplier == 0. {
            return Err(invalid(
                "shock normalization is outside the numerical range",
            ));
        }
        multipliers[scale.shock] = multiplier;
    }
    for row in raw.chunks_exact_mut(k) {
        for (value, &m) in row.iter_mut().zip(&multipliers) {
            *value = crate::ensure_finite_computation(*value * m, "normalized impulse overflow")?;
        }
    }
    if request.cumulative {
        accumulate(raw, k * k)?;
    }
    Ok(multipliers)
}

fn generalized_shares(raw: &[f64], generalized: &[f64], k: usize) -> Result<Vec<f64>> {
    let mut norms = vec![0.; k];
    let mut g_norms = vec![0.; k * k];
    let mut shares = Vec::with_capacity(raw.len() - k * k);
    for (s, g) in raw[..raw.len() - k * k]
        .chunks_exact(k * k)
        .zip(generalized.chunks_exact(k * k))
    {
        for (i, row) in s.chunks_exact(k).enumerate() {
            norms[i] = row.iter().copied().fold(norms[i], elementary::hypot);
        }
        for (i, (&value, norm)) in g.iter().zip(&mut g_norms).enumerate() {
            *norm = elementary::hypot(*norm, value);
            shares.push(elementary::powi(*norm / norms[i / k], 2));
        }
    }
    check_finite(&shares)?;
    Ok(shares)
}

/// Propagate an identified VAR and account for shocks in levels and forecast errors.
///
/// # Arguments
///
/// * `spec` - [`crate::ShockSpec`] sets a positive lag order and horizon in
///   observation periods, a reduced form and an identification strategy.
///   Supply either complete chronological levels including the initial lag
///   window, or fixed equations with covariance and optional [`crate::ShockHistory`].
///   Flatten historical rows with series varying fastest. An event must
///   match an innovation date. Index responses and shocks from zero, set
///   any impact targets in the affected series' units and provide frequency
///   bands in radians per period. Leave `scales` empty for unit standard
///   deviation shocks. Only estimated systems accept inference requests.
///
/// # Returns
///
/// [`crate::ShockFit`] gives H + 1 square impulse blocks starting at
/// impact and H variance-share blocks starting at one step. The selected
/// factor drives historical accounting when innovations are available.
/// Sampling bounds and event or band breakdowns follow the request.
///
/// # References
///
/// - Pesaran and Shin (1998), [Generalized impulse response analysis in linear multivariate models](https://doi.org/10.1016/S0165-1765%2897%2900214-0),
///   for conditional responses to one-standard-deviation innovations.
/// - Baruník and Křehlík (2017 revision), [Measuring the frequency dynamics of financial connectedness and systemic risk](https://arxiv.org/abs/1507.01729),
///   for frequency decomposition. This implementation integrates a finite
///   H-term response polynomial over the requested bands.
///
/// # Examples
///
/// Identify output before the rate and isolate the first historical
/// innovation. Here the initial lag window precedes period 10.
///
/// ```
/// use finstack_quant_econ::{
///     IdentificationMethod, ShockHistory, ShockSource, ShockSpec, VarSpec, shocks,
/// };
///
/// let fit = shocks(&ShockSpec {
///     spec: VarSpec {
///         names: vec!["output".into(), "rate".into()], lags: 1, intercept: false, horizon: 2,
///     },
///     source: ShockSource::Fixed {
///         coefficients: vec![0.4, 0.2, 0., 0.5],
///         covariance: vec![4., 2., 2., 2.],
///         history: Some(ShockHistory {
///             initial: vec![1., 2.], periods: vec![10, 11],
///             innovations: vec![2., 1., 0., 1.], deterministic: None,
///         }),
///     },
///     method: IdentificationMethod::Cholesky, scales: vec![], events: vec![10],
///     cumulative: false, bands: vec![], inference: None,
/// })?;
/// assert_eq!(fit.responses.len(), 12);
/// assert_eq!(fit.fevd.len(), 8);
/// assert_eq!(fit.history.as_ref().map(|h| h.events.len()), Some(1));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects unsupported identification, unresolved normalization, malformed dates
/// or dimensions, failed reconstruction, invalid inference or excessive work.
pub fn shocks(spec: &ShockSpec) -> Result<ShockFit> {
    let (model, data) = prepare(spec)?;
    let k = model.spec.names.len();
    let identified = identify(&model)?;
    let impact = identified.impact;
    let mut responses = identified.responses;
    let fevd = var::shares(&responses, &model.spec)?;
    // A reduced-form shock is a conditional innovation, not an orthogonal
    // column of the structural impact. Its denominator is still total MSE.
    let g = DMatrix::from_fn(k, k, |i, j| {
        model.covariance[i * k + j] / model.covariance[j * k + j].sqrt()
    });
    let mut generalized_responses = var::responses(&model.coefficients, &g, &model.spec)?;
    let generalized = generalized_shares(&responses, &generalized_responses, k)?;
    let normalized = var::shares(&generalized_responses, &model.spec)?;
    let last = &generalized[generalized.len() - k * k..];
    let sums = last
        .chunks_exact(k)
        .map(|row| neumaier_sum(row.iter().copied()))
        .collect::<Result<Vec<_>>>()?;
    let frequency = spec
        .bands
        .iter()
        .map(|&band| accounting::frequency(band, &responses, &generalized_responses, &sums, k))
        .collect::<Result<_>>()?;
    let observed = match &spec.source {
        ShockSource::Estimated { values, .. } => Some(&values[k * model.spec.lags..]),
        ShockSource::Fixed { .. } => None,
    };
    let history = data
        .as_ref()
        .map(|data| {
            super::reconstruct(
                &model.spec,
                &model.coefficients,
                &impact,
                data,
                observed,
                &spec.events,
            )
        })
        .transpose()?;
    let multipliers = transform(spec, &mut responses)?;
    if spec.cumulative {
        accumulate(&mut generalized_responses, k * k)?;
    }
    let intervals = spec
        .inference
        .as_ref()
        .map(|config| inference::intervals(spec, &model, config, &impact, &responses, &fevd))
        .transpose()?;
    Ok(ShockFit {
        proxy: identified.proxy,
        spec: spec.spec.clone(),
        impact,
        multipliers,
        cumulative: spec.cumulative,
        responses,
        fevd,
        generalized_responses,
        generalized,
        normalized,
        frequency,
        history,
        intervals,
    })
}
