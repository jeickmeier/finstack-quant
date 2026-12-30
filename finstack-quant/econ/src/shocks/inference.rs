//! Pointwise bootstrap inference, retaining complete vectors and nested rotations.
//!
//! A refit is the outer sampling unit. Keep the same number of rotation
//! paths for each accepted refit so pooled quantiles weight refits equally.
//! Report estimation and identification failures separately.

use super::{
    model::*,
    paths::{invalid, transform},
    theory,
};
use crate::{
    IdentificationMethod, IdentificationSpec, check_level, check_work, check_workspace, identify,
    reduced::{center_residuals, kilian_adjust, kilian_bias, resample_var},
    series::var,
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, stats::quantile_bounds_sorted},
};
use nalgebra::DMatrix;

pub(super) fn intervals(
    request: &ShockSpec,
    model: &IdentificationSpec,
    config: &ShockInference,
    impact: &[f64],
    responses: &[f64],
    fevd: &[f64],
) -> Result<ShockIntervals> {
    let ShockSource::Estimated { values, .. } = &request.source else {
        return Err(invalid("confidence bands require observed rows"));
    };
    match config {
        ShockInference::Theoretical { level } => {
            let critical = crate::normal_critical(*level)?;
            let (rs, fs) = theory::standard_errors(request, model, values, impact)?;
            let bound = |path: &[f64], se: &[f64], z: f64| -> Result<Vec<f64>> {
                path.iter()
                    .zip(se)
                    .map(|(x, s)| {
                        crate::ensure_finite_computation(x + z * s, "nonfinite Gaussian bound")
                    })
                    .collect()
            };
            Ok(ShockIntervals {
                level: *level,
                attempts: 0,
                rejected_fits: 0,
                rejected_identifications: 0,
                refits: 0,
                paths: 0,
                response_lower: bound(responses, &rs, -critical)?,
                response_upper: bound(responses, &rs, critical)?,
                fevd_lower: bound(fevd, &fs, -critical)?,
                fevd_upper: bound(fevd, &fs, critical)?,
            })
        }
        ShockInference::Bootstrap {
            level,
            draws,
            seed,
            resampling,
            kilian,
        } => {
            check_level(*level)?;
            let setup = Bootstrap {
                level: *level,
                draws: *draws,
                seed: *seed,
                resampling,
                kilian: *kilian,
            };
            setup.run(request, model, values)
        }
    }
}

struct Bootstrap<'a> {
    level: f64,
    draws: usize,
    seed: u32,
    resampling: &'a ShockResampling,
    kilian: Option<usize>,
}

fn quantiles(paths: &[Vec<f64>], level: f64) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut lower = Vec::with_capacity(paths[0].len());
    let mut upper = Vec::with_capacity(paths[0].len());
    let mut values = Vec::with_capacity(paths.len());
    let tail = (1. - level) * 0.5;
    for j in 0..paths[0].len() {
        values.clear();
        values.extend(paths.iter().map(|path| path[j]));
        values.sort_unstable_by(f64::total_cmp);
        let (lo, hi) = quantile_bounds_sorted(&values, tail, 1. - tail)?
            .ok_or_else(|| invalid("empty shock bootstrap"))?;
        lower.push(lo);
        upper.push(hi);
    }
    Ok((lower, upper))
}

// The point estimator guards each identification separately. Charge repeated
// work to the bootstrap too, including searches that use the full proposal budget.
fn identification_work(model: &IdentificationSpec, n: usize) -> usize {
    let k = model.spec.names.len();
    let p = model.spec.lags;
    match &model.method {
        IdentificationMethod::FrequencyShare { intervals, .. } => intervals
            .saturating_add(1)
            .saturating_mul(k * k)
            .saturating_mul(k + p),
        IdentificationMethod::System { a, b } => {
            let free = a
                .iter()
                .chain(b)
                .flatten()
                .filter(|entry| entry.is_none())
                .count();
            (k * (k + 1) / 2)
                .saturating_mul(free.saturating_pow(2))
                .saturating_mul(100)
        }
        IdentificationMethod::Rotations {
            restrictions,
            budget,
            ..
        } => {
            let dated = if restrictions
                .iter()
                .any(|r| matches!(r, crate::ShockRestriction::Contribution { .. }))
            {
                n.saturating_mul(k * k).saturating_mul(k * p)
            } else {
                n.saturating_mul(k * k)
            };
            budget.saturating_mul(
                k.saturating_pow(4)
                    .saturating_add(8)
                    .saturating_add(dated)
                    .saturating_add(restrictions.len().saturating_mul(k)),
            )
        }
        _ => 0,
    }
}

impl Bootstrap<'_> {
    fn run(
        &self,
        request: &ShockSpec,
        model: &IdentificationSpec,
        values: &[f64],
    ) -> Result<ShockIntervals> {
        let spec = &request.spec;
        let k = spec.names.len();
        let width = k * spec.lags;
        let innovations = model
            .innovations
            .as_deref()
            .ok_or_else(|| invalid("bootstrap needs fitted innovations"))?;
        let n = innovations.len() / k;
        let (block, wild) = match *self.resampling {
            ShockResampling::Iid => (1, false),
            ShockResampling::Wild => (1, true),
            ShockResampling::Block { length } if (2..n).contains(&length) => (length, false),
            ShockResampling::Block { .. } => {
                return Err(invalid(
                    "moving block length must be at least two and shorter than the innovation sample",
                ));
            }
        };
        let rotations = match &request.method {
            IdentificationMethod::Rotations { draws, .. } => *draws,
            IdentificationMethod::Supplied { .. } => {
                return Err(invalid(
                    "a supplied impact cannot identify bootstrap refits",
                ));
            }
            _ => 1,
        };
        if self.draws < 2 {
            return Err(invalid("shock bootstrap requires at least two attempts"));
        }
        let size = (spec.horizon + 1) * k * k;
        let count = self.draws.saturating_mul(rotations);
        check_workspace(count.saturating_mul(size.saturating_mul(2).saturating_add(8)))?;
        let per_refit = width
            .saturating_pow(2)
            .saturating_mul(n)
            .saturating_add(
                width
                    .saturating_pow(3)
                    .saturating_mul(if self.kilian.is_some() { 102 } else { 1 }),
            )
            .saturating_add(size.saturating_mul(width).saturating_mul(rotations))
            .saturating_add(identification_work(model, n));
        check_work(self.draws.saturating_mul(per_refit), "shock bootstrap")?;
        let pool = center_residuals(innovations, k)?;
        let proxy = match &request.method {
            IdentificationMethod::Proxy { instrument, .. } => {
                Some(center_residuals(instrument, 1)?)
            }
            _ => None,
        };
        let bias = self
            .kilian
            .map(|pilot| kilian_bias(values, &crate::var(values, spec)?, pilot, self.seed))
            .transpose()?;
        let generator = match &bias {
            Some(b) => kilian_adjust(&model.coefficients, &model.covariance, spec, b)?,
            None => model.coefficients.clone(),
        };
        let mut rng = Pcg64Rng::new(self.seed.into(), 1);
        let mut response_draws = Vec::with_capacity(count);
        let mut variance_draws = Vec::with_capacity(count);
        let mut rejected_fits = 0;
        let mut rejected_identifications = 0;
        for draw in 0..self.draws {
            let (sampled, indices, signs) = resample_var(&pool, k, n, block, wild, &mut rng)?;
            let mut path = values[..width].to_vec();
            path.extend(var::forecast_path(
                &values[..width],
                &generator,
                spec,
                n,
                true,
                &sampled,
            )?);
            let (fit, _) = match var::reduced_form(&path, spec, false) {
                Ok(fit) => fit,
                Err(Error::Validation(_)) => {
                    rejected_fits += 1;
                    continue;
                }
                Err(err) => return Err(err),
            };
            let coefficients = match &bias {
                Some(b) => kilian_adjust(&fit.coefficients, &fit.covariance, spec, b)?,
                None => fit.coefficients,
            };
            let mut method = request.method.clone();
            match (&mut method, &proxy) {
                (IdentificationMethod::Proxy { instrument, .. }, Some(z)) => {
                    *instrument = indices.iter().zip(signs).map(|(&i, s)| z[i] * s).collect();
                }
                (IdentificationMethod::Rotations { seed, .. }, _) => {
                    *seed = seed.wrapping_add(draw as u32).wrapping_add(1);
                }
                _ => {}
            }
            let draw_model = IdentificationSpec {
                spec: spec.clone(),
                coefficients,
                covariance: fit.covariance,
                innovations: Some(fit.innovations),
                periods: model.periods.clone(),
                method,
            };
            let retained = match identify(&draw_model) {
                Ok(result) => result.impacts,
                Err(Error::Validation(_)) => {
                    rejected_identifications += 1;
                    continue;
                }
                Err(err) => return Err(err),
            };
            if retained.len() != rotations {
                return Err(Error::Computation(
                    "unbalanced number of bootstrap rotations".into(),
                ));
            }
            for impact in retained {
                let mut responses = var::responses(
                    &draw_model.coefficients,
                    &DMatrix::from_row_slice(k, k, &impact),
                    spec,
                )?;
                variance_draws.push(var::shares(&responses, spec)?);
                transform(request, &mut responses)?;
                response_draws.push(responses);
            }
        }
        let refits = self.draws - rejected_fits - rejected_identifications;
        if refits < 2 {
            return Err(Error::Computation(format!(
                "insufficient identified bootstrap refits: {rejected_fits} singular, {rejected_identifications} unidentified"
            )));
        }
        let (response_lower, response_upper) = quantiles(&response_draws, self.level)?;
        let (fevd_lower, fevd_upper) = quantiles(&variance_draws, self.level)?;
        Ok(ShockIntervals {
            level: self.level,
            attempts: self.draws,
            rejected_fits,
            rejected_identifications,
            refits,
            paths: response_draws.len(),
            response_lower,
            response_upper,
            fevd_lower,
            fevd_upper,
        })
    }
}
