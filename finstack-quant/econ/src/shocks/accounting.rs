//! Finite-horizon frequency integrals and historical propagation.
//!
//! Integrate the same finite impulse sequence used for forecast variance.
//! History instead advances through every supplied date, so event paths
//! are independent of the requested forecast horizon.

use super::{
    model::*,
    paths::{consecutive, invalid},
};
use crate::{VarSpec, check_finite, check_work, check_workspace, series::var};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{cos, hypot, sin},
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::DMatrix;
use std::{collections::BTreeSet, f64::consts::PI};

// Integrating cos(lag * frequency) exactly avoids choosing a Fourier grid.
// Pair positive and negative lags and use the midpoint identity for narrow bands.
fn kernel([lo, hi]: [f64; 2], h: usize) -> Vec<f64> {
    let width = hi - lo;
    let mut weights = vec![0.; h];
    weights[0] = width / PI;
    if width < PI {
        for (lag, weight) in weights.iter_mut().enumerate().skip(1) {
            let lag = lag as f64;
            *weight = 4. * cos(lag * (lo + 0.5 * width)) * sin(lag * width * 0.5) / (PI * lag);
        }
    }
    weights
}

fn power(values: &[f64], weights: &[f64]) -> Result<f64> {
    // Group equal lags before summing the Fourier polynomial.
    let terms = weights
        .iter()
        .enumerate()
        .map(|(lag, &weight)| {
            scaled_dot(&values[lag..], &values[..values.len() - lag]).map(|v| v * weight)
        })
        .collect::<Result<Vec<_>>>()?;
    let value = neumaier_sum(terms.iter().copied())?;
    let bound = 64. * f64::EPSILON * neumaier_sum(terms.iter().map(|v| v.abs()))?;
    if value < -bound {
        return Err(Error::Computation(
            "negative spectral contribution outside roundoff".into(),
        ));
    }
    Ok(value.max(0.))
}

fn normalize(row: &[f64]) -> Result<Vec<f64>> {
    let total = neumaier_sum(row.iter().copied())?;
    if total <= 0. {
        return Err(Error::Computation(
            "frequency band has unresolved variance".into(),
        ));
    }
    Ok(row.iter().map(|v| v / total).collect())
}

pub(super) fn frequency(
    band: [f64; 2],
    raw: &[f64],
    generalized: &[f64],
    full_sums: &[f64],
    k: usize,
) -> Result<ShockFrequency> {
    let h = raw.len() / (k * k) - 1;
    let weights = kernel(band, h);
    let mut structural = Vec::with_capacity(k * k);
    let mut generalized_band = Vec::with_capacity(k * k);
    let mut within = Vec::with_capacity(k * k);
    let mut normalized = Vec::with_capacity(k * k);
    let mut within_generalized = Vec::with_capacity(k * k);
    for (i, &sum) in full_sums.iter().enumerate() {
        let norm = raw
            .chunks_exact(k * k)
            .take(h)
            .flat_map(|row| row[i * k..(i + 1) * k].iter().copied())
            .fold(0., hypot);
        for j in 0..k {
            let energy = |path: &[f64]| {
                let values = (0..h)
                    .map(|t| path[(t * k + i) * k + j] / norm)
                    .collect::<Vec<_>>();
                power(&values, &weights)
            };
            structural.push(energy(raw)?);
            let part = energy(generalized)?;
            generalized_band.push(part);
            normalized.push(part / sum);
        }
        within.extend(normalize(&structural[i * k..])?);
        within_generalized.extend(normalize(&generalized_band[i * k..])?);
    }
    check_finite(&normalized)?;
    Ok(ShockFrequency {
        band,
        structural,
        within,
        generalized: generalized_band,
        normalized,
        within_generalized,
    })
}

/// Recover dated innovations and check each observation against the propagated components.
///
/// # Arguments
///
/// * `spec` - Ordered level VAR and deterministic convention. Forecast horizon is unused.
/// * `beta` - Equation-major coefficients, optional intercept first, then lag by series.
/// * `impact` - Square row-major structural factor at one standard deviation.
/// * `data` - Lag window, dated reduced innovations and any additive deterministic terms.
/// * `observed` - Date-major observations after conditioning, or implied levels if absent.
/// * `event_dates` - Distinct innovation dates for separate shock attribution.
pub(crate) fn reconstruct(
    spec: &VarSpec,
    beta: &[f64],
    impact: &[f64],
    data: &ShockHistory,
    observed: Option<&[f64]>,
    event_dates: &[i32],
) -> Result<ShockAccounting> {
    let n = data.periods.len();
    let k = spec.names.len();
    let width = spec.lags.saturating_mul(k);
    let paths = event_dates.len().saturating_add(3);
    check_workspace(
        n.saturating_mul(k)
            .saturating_mul(k.saturating_mul(paths).saturating_add(14))
            .saturating_add(width.saturating_mul(k)),
    )?;
    check_work(
        n.saturating_mul(k)
            .saturating_mul(k)
            .saturating_mul(paths)
            .saturating_mul(width),
        "historical shock accounting",
    )?;
    if width == 0
        || beta.len() != k * (width + usize::from(spec.intercept))
        || impact.len() != k * k
        || observed.is_some_and(|v| v.len() != k * n)
    {
        return Err(invalid(
            "level VAR coefficients, impact and observation dimensions must agree",
        ));
    }
    check_finite(
        beta.iter()
            .chain(impact)
            .chain(observed.into_iter().flatten()),
    )?;

    if n == 0
        || !consecutive(&data.periods)
        || data.initial.len() != width
        || data.innovations.len() != k * n
        || data
            .deterministic
            .as_ref()
            .is_some_and(|v| v.len() != n * k)
    {
        return Err(invalid(
            "shock history requires a full lag window and consecutive aligned innovation and deterministic rows",
        ));
    }
    check_finite(
        data.initial
            .iter()
            .chain(&data.innovations)
            .chain(data.deterministic.iter().flatten()),
    )?;
    let mut seen = BTreeSet::new();
    if event_dates
        .iter()
        .any(|date| !seen.insert(date) || data.periods.binary_search(date).is_err())
    {
        return Err(invalid(
            "requested shock events must be unique observed innovation dates",
        ));
    }
    let impact = DMatrix::from_row_slice(k, k, impact);
    let innovations = DMatrix::from_column_slice(k, n, &data.innovations);
    let recovered = impact
        .clone()
        .full_piv_lu()
        .solve(&innovations)
        .ok_or_else(|| invalid("singular structural impact for shock recovery"))?;
    let shocks: Vec<f64> = recovered.data.into();
    check_finite(&shocks)?;
    let initial = var::forecast_path(&data.initial, beta, spec, n, false, &[])?;
    let extras = data.deterministic.as_deref().unwrap_or_default();
    let deterministic =
        var::forecast_path(&vec![0.; data.initial.len()], beta, spec, n, true, extras)?;
    let contributions = var::historical_shocks(beta, &impact, &shocks, spec)?;
    let observations = match observed {
        Some(values) => values.to_vec(),
        None => {
            let increments = data
                .innovations
                .iter()
                .enumerate()
                .map(|(i, v)| v + extras.get(i).copied().unwrap_or(0.))
                .collect::<Vec<_>>();
            var::forecast_path(&data.initial, beta, spec, n, true, &increments)?
        }
    };
    let mut reconstructed = Vec::with_capacity(observations.len());
    let mut scales = vec![0_f64; k];
    for (i, &x) in data.initial.iter().enumerate() {
        scales[i % k] = scales[i % k].max(x.abs());
    }
    for (i, &target) in observations.iter().enumerate() {
        let terms = [initial[i], deterministic[i]]
            .into_iter()
            .chain(contributions[i * k..(i + 1) * k].iter().copied());
        let value = neumaier_sum(terms.clone())?;
        let scale = neumaier_sum(terms.map(f64::abs))?
            .max(target.abs())
            .max(scales[i % k]);
        scales[i % k] = scale;
        let tolerance =
            512. * f64::EPSILON * (i / k + 1) as f64 * data.initial.len() as f64 * scale;
        if (value - target).abs() > tolerance {
            return Err(Error::Computation(format!(
                "history does not reconstruct series {} at date {}",
                i % k,
                data.periods[i / k]
            )));
        }
        reconstructed.push(value);
    }
    let mut events = Vec::with_capacity(event_dates.len());
    for &period in event_dates {
        let index = data
            .periods
            .binary_search(&period)
            .map_err(|_| invalid("unknown event date"))?;
        let mut isolated = vec![0.; shocks.len()];
        isolated[index * k..(index + 1) * k].copy_from_slice(&shocks[index * k..(index + 1) * k]);
        events.push(ShockEvent {
            period,
            contributions: var::historical_shocks(beta, &impact, &isolated, spec)?,
        });
    }
    Ok(ShockAccounting {
        periods: data.periods.clone(),
        observations,
        shocks,
        initial,
        deterministic,
        contributions,
        reconstructed,
        events,
    })
}
