//! Joint event-time inference on unit-level influence vectors.
//!
//! Keep point support separate from inference support. The covariance and
//! pretrend tests use the latter. The pooled point estimate also includes
//! post-entry contrasts whose uncertainty cannot be estimated.

use super::estimation::*;
use finstack_quant_core::math::summation::scaled_dot;
use finstack_quant_core::math::{
    random::Pcg64Rng,
    solver::BrentSolver,
    special_functions::{chi_squared_survival, norm_cdf},
};

fn band(value: f64, half: f64) -> Result<ProjectionBand> {
    Ok(ProjectionBand {
        lower: finite(value - half)?,
        upper: finite(value + half)?,
    })
}

fn multiplier(
    s: &AdoptionSpec,
    path: &[&Estimate],
    se: &[f64],
    units: usize,
) -> Result<Option<f64>> {
    let Some(seed) = s.seed else {
        return Ok(None);
    };
    let draws = s.draws.unwrap_or(999);
    if draws < 2 || s.panel.level > draws as f64 / (draws as f64 + 1.) {
        return Err(invalid("too few multiplier draws for requested coverage"));
    }
    if !se.iter().any(|&x| x > 0.) {
        return Ok(None);
    }
    check_workspace(draws)?;
    check_work(
        draws.saturating_mul(units).saturating_mul(path.len()),
        "adoption multiplier bands",
    )?;
    let mut rng = Pcg64Rng::new(u64::from(seed), 0);
    let mut signs = vec![0.; units];
    let mut maxima = vec![0_f64; draws];
    for m in &mut maxima {
        for z in &mut signs {
            *z = if rng.uniform() < 0.5 { -1. } else { 1. };
        }
        for (e, &sd) in path.iter().zip(se) {
            if sd > 0. {
                let draw = scaled_dot(&e.score, &signs)?;
                *m = m.max(finite(draw.abs() / sd)?);
            }
        }
    }
    Ok(Some(crate::series::metric::critical_value(
        &mut maxima,
        s.panel.level,
    )))
}

// Exact fixed-length half-width for a Gaussian error with absolute bias
// at most B. Solve in standard deviations above B to retain tail precision.
fn folded_width(sd: f64, bias: f64, alpha: f64) -> Result<f64> {
    if sd == 0. {
        return finite(bias);
    }
    let shift = 2. * bias / sd;
    let z = BrentSolver::new(1e-12, 100)?.solve_in_bracket(
        |z| Ok(norm_cdf(-z)? + norm_cdf(-z - shift)? - alpha),
        -12.,
        12.,
    )?;
    finite(bias + sd * z)
}

// Union bound on adjacent pre-period changes and post-period levels. For
// bounded curvature extrapolate the final pre-period slope, accounting for
// its covariance with each post estimate and the worst-case drift.
fn sensitivity(
    s: &AdoptionSpec,
    events: &mut [AdoptionEvent],
    path: &[&Estimate],
    cov: &[Vec<f64>],
    pre: usize,
) -> Result<()> {
    let Some(bounds) = &s.sensitivity else {
        return Ok(());
    };
    let m = path.len();
    if [bounds.smoothness, bounds.relative]
        .iter()
        .any(|&x| !x.is_finite() || x < 0.)
        || m != events.len()
        || pre == 0
        || pre == m
        || events
            .iter()
            .enumerate()
            .any(|(i, e)| e.horizon != i as i32 - pre as i32 - i32::from(i < pre))
    {
        return Err(invalid(
            "sensitivity requires nonnegative limits and complete supported leads and lags around -1",
        ));
    }
    let z = normal_critical(1. - (1. - s.panel.level) / m as f64)?;
    let mut largest = 0_f64;
    for i in 0..pre {
        let (next, var) = if i + 1 < pre {
            (
                path[i + 1].value,
                cov[i][i] + cov[i + 1][i + 1] - 2. * cov[i][i + 1],
            )
        } else {
            (0., cov[i][i])
        };
        largest = largest.max(finite(
            (next - path[i].value).abs() + z * finite(var)?.max(0.).sqrt(),
        )?);
    }
    let a = pre - 1;
    for j in pre..m {
        let d = (j - a) as f64;
        let se = cov[j][j].sqrt();
        events[j].relative = Some(band(path[j].value, z * se + d * bounds.relative * largest)?);
        let center = path[j].value + d * path[a].value;
        let variance = finite(cov[j][j] + d * d * cov[a][a] + 2. * d * cov[j][a])?;
        let bias = finite(bounds.smoothness * d * (d + 1.) / 2.)?;
        let alpha = (1. - s.panel.level) / (m - pre) as f64;
        events[j].smooth = Some(band(
            center,
            folded_width(variance.max(0.).sqrt(), bias, alpha)?,
        )?);
    }
    Ok(())
}

pub(super) fn summarize(
    s: &AdoptionSpec,
    cells: Vec<AdoptionCell>,
    path: Vec<Option<Estimate>>,
    units: usize,
) -> Result<AdoptionFit> {
    let mut supported = vec![];
    let mut estimable = vec![];
    for (&h, e) in s.horizons.iter().zip(&path) {
        if let Some(e) = e
            && e.inference
        {
            supported.push(h);
            estimable.push(e);
        }
    }
    let mut warnings = vec![];
    if path.iter().any(Option::is_none) || cells.iter().any(|c| c.unavailable.is_some()) {
        warnings.push("Some origin-horizon comparisons lack support. Only retained comparisons enter the path.".into());
    }
    if path.iter().flatten().any(|e| !e.inference) {
        warnings.push(
            "Insufficient independent support for one or more cluster standard errors.".into(),
        );
    }
    let m = estimable.len();
    let mut covariance = vec![vec![0.; m]; m];
    let mut se = vec![];
    for (i, e) in estimable.iter().enumerate() {
        for (j, f) in estimable[..=i].iter().enumerate() {
            let cov = scaled_dot(&e.score, &f.score)?;
            covariance[i][j] = cov;
            covariance[j][i] = cov;
        }
        se.push(covariance[i][i].sqrt());
    }
    let critical_value = multiplier(s, &estimable, &se, units)?;
    let z = normal_critical(s.panel.level)?;
    let mut events = vec![];
    let mut index = 0;
    for (&horizon, item) in s.horizons.iter().zip(&path) {
        let e = item.as_ref();
        let mut row = AdoptionEvent {
            horizon,
            switches: e.map_or(0, |x| x.switches),
            clusters: e.map_or(0, |x| x.clusters),
            effect: e.map(|x| x.value),
            std_error: None,
            pointwise: None,
            simultaneous: None,
            relative: None,
            smooth: None,
            unavailable: None,
        };
        match e {
            None => row.unavailable = Some("no retained contrast".into()),
            Some(e) if !e.inference => {
                row.unavailable = Some("insufficient independent clusters".into())
            }
            Some(e) => {
                let sd = se[index];
                index += 1;
                row.std_error = Some(sd);
                row.pointwise = Some(band(e.value, z * sd)?);
                if let Some(c) = critical_value
                    && sd > 0.
                {
                    row.simultaneous = Some(band(e.value, c * sd)?);
                }
            }
        }
        events.push(row);
    }
    if s.seed.is_some() && se.contains(&0.) {
        warnings
            .push("Zero standard errors cannot be studentized and have no multiplier band.".into());
    }
    let pretrend_df = supported.partition_point(|&h| h < 0);
    let pretrend = if pretrend_df > 0 {
        let delta: Vec<_> = estimable[..pretrend_df].iter().map(|e| e.value).collect();
        let cov: Vec<_> = covariance[..pretrend_df]
            .iter()
            .map(|v| v[..pretrend_df].to_vec())
            .collect();
        crate::regression::inference::quadratic(&delta, &cov)?
    } else {
        None
    };
    if pretrend_df > 0 && pretrend.is_none() {
        warnings.push("Singular pretrend covariance.".into());
    }
    let pretrend_p_value = pretrend
        .map(|w| chi_squared_survival(w, pretrend_df))
        .transpose()?;
    sensitivity(s, &mut events, &estimable, &covariance, pretrend_df)?;
    let post: Vec<_> = s
        .horizons
        .iter()
        .zip(&path)
        .filter(|(h, _)| **h >= 0)
        .filter_map(|(_, e)| e.as_ref())
        .collect();
    let pooled = if post.is_empty() {
        None
    } else {
        Some(neumaier_sum(
            post.iter().map(|e| e.value / post.len() as f64),
        )?)
    };
    let pooled_std_error = if post.is_empty() || post.len() != m - pretrend_df {
        None
    } else {
        let sum = neumaier_sum(
            covariance[pretrend_df..]
                .iter()
                .flat_map(|r| r[pretrend_df..].iter().copied()),
        )?;
        Some(sum.max(0.).sqrt() / post.len() as f64)
    };
    Ok(AdoptionFit {
        method: s.method,
        cells,
        events,
        supported,
        covariance,
        pooled,
        pooled_std_error,
        pretrend,
        pretrend_df,
        pretrend_p_value,
        critical_value,
        warnings,
    })
}
