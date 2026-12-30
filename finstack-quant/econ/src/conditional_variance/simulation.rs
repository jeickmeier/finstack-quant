//! Forward simulation under fixed primitive Gaussian coordinates.
//!
//! Couple scenarios through common normal quantiles before applying the
//! variance recursion. This lets a change of innovation law reuse the same
//! underlying random coordinates.

use super::{
    VarianceLaw, VarianceModel,
    density::Density,
    dynamics::{Engine, Parameters},
};
use crate::ensure_finite_computation;
use finstack_quant_core::{
    Result,
    math::{
        distributions::chi_squared_quantile,
        elementary::pow,
        special_functions::{log_norm_cdf, norm_cdf, student_t_inv_cdf},
    },
};

/// Quantile couple a symmetric unit-variance law to a Gaussian driver.
///
/// # Arguments
///
/// * `distribution` - Standardized conditional shock law.
/// * `z` - Validated rows, first column a standard Gaussian input.
pub(crate) fn standardize(distribution: VarianceLaw, z: &[Vec<f64>]) -> Result<Vec<f64>> {
    let density = Density::new(distribution)?;
    z.iter()
        .map(|row| {
            let x = row[0];
            let value = match distribution {
                VarianceLaw::Normal => x,
                _ if x == 0. => 0.,
                VarianceLaw::StudentT { nu } => {
                    -x.signum() * density.scale * student_t_inv_cdf(norm_cdf(-x.abs())?, nu)?
                }
                VarianceLaw::GeneralizedError { shape } if shape.to_bits() == 1f64.to_bits() => {
                    -x.signum() * (std::f64::consts::LN_2 + log_norm_cdf(-x.abs())?)
                        / std::f64::consts::SQRT_2
                }
                VarianceLaw::GeneralizedError { shape } if shape.to_bits() == 2f64.to_bits() => x,
                VarianceLaw::GeneralizedError { shape } => {
                    let p = 1. - 2. * norm_cdf(-x.abs())?;
                    x.signum()
                        * density.scale
                        * pow(0.5 * chi_squared_quantile(p, 2. / shape)?, 1. / shape)
                }
            };
            ensure_finite_computation(value, "unresolved standardized quantile")
        })
        .collect()
}

/// Apply the same conditional variance recursion used in fixed-parameter filtering.
///
/// # Arguments
///
/// * `model` - Dynamics with sizes checked by the caller.
/// * `distribution` - Unit-variance innovation law used for moments.
/// * `omega` - Intercept in model coordinates.
/// * `initial` - Positive initial variance.
/// * `shocks` - Standardized innovations in chronological order. Empty for validation.
pub(crate) fn variance_path(
    model: &VarianceModel,
    distribution: VarianceLaw,
    omega: f64,
    initial: f64,
    shocks: &[f64],
) -> Result<Vec<f64>> {
    let parameters = Parameters {
        model: model.clone(),
        distribution,
        omega,
        mean: 0.,
    };
    let engine = Engine::new(&parameters, initial)?;
    let mut history = Vec::with_capacity(shocks.len());
    for z in shocks {
        let mut state = if history.is_empty() {
            engine.initial
        } else {
            engine.next(&history)?
        };
        state.residual = Some(ensure_finite_computation(
            state.variance.sqrt() * z,
            "nonfinite simulated return",
        )?);
        history.push(state);
    }
    Ok(history.into_iter().map(|s| s.variance).collect())
}
