use super::incomplete_gamma::{ShapeCache, gamma_log_tail};
use crate::math::solver::BrentSolver;
use crate::{Error, Result};
use std::f64::consts::LN_2;

/// Largest degree of freedom supported for an interior chi-squared quantile.
/// Student-t copula models use these quantiles for their common scale factor.
pub const MAX_CHI_SQUARED_DF: f64 = 1e8;

/// Return the central chi-squared quantile using a bounded logarithmic tail inversion.
///
/// # Arguments
///
/// * `p` - Finite cumulative probability in `[0, 1]`. The endpoints return
///   zero and positive infinity, respectively.
/// * `df` - Finite, strictly positive degrees of freedom. Fractional values
///   are supported. Interior probabilities are evaluated for `df <= 1e8`.
///
/// # Errors
///
/// Returns a validation error for an invalid input or unsupported interior
/// degrees of freedom. Returns a computation error if the tail evaluation
/// fails or the returned positive finite quantile cannot meet the logarithmic
/// tail residual tolerance of `1e-8`.
pub fn chi_squared_quantile(p: f64, df: f64) -> Result<f64> {
    if !(0.0..=1.0).contains(&p) || !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(format!(
            "Chi-squared requires p in [0, 1] and finite df > 0, got p={p}, df={df}"
        )));
    }
    if p == 0.0 {
        return Ok(0.0);
    }
    if p.to_bits() == 1.0_f64.to_bits() {
        return Ok(f64::INFINITY);
    }
    if df > MAX_CHI_SQUARED_DF {
        return Err(Error::Validation(format!(
            "Chi-squared df={df} exceeds the interior evaluation limit of 1e8"
        )));
    }
    invert(p, df).map_err(|error| {
        Error::Computation(format!("Chi-squared inversion for p={p}, df={df}: {error}"))
    })
}

fn invert(p: f64, df: f64) -> Result<f64> {
    let shape = df / 2.0;
    if shape == 0.0 {
        return Err(Error::Computation(
            "degrees of freedom halve to zero".into(),
        ));
    }
    let lower = p <= 0.5;
    let log_probability = if lower { p.ln() } else { (-p).ln_1p() };
    let shape_cache = ShapeCache::new(shape)?;
    let residual = |log_x: f64| {
        let log_tail = gamma_log_tail(&shape_cache, log_x - LN_2, lower)?;
        Ok(if lower {
            log_tail - log_probability
        } else {
            log_probability - log_tail
        })
    };

    let smallest = f64::from_bits(1);
    let log_min = smallest.ln();
    let log_max = (df + 64.0 * df.sqrt() + 128.0).ln();
    // Only the analytic bracket is needed. In particular a tiny df may put
    // the root below the smallest positive representable variate.
    let f_min = residual(log_min)?;
    let quantile = if f_min >= 0.0 {
        smallest
    } else {
        let f_max = residual(log_max)?;
        BrentSolver::new(1e-13, 256)?
            .solve_with_evaluated_bracket(residual, log_min, f_min, log_max, f_max)?
            .exp()
    };
    if quantile <= 0.0 || !quantile.is_finite() || residual(quantile.ln())?.abs() > 1e-8 {
        return Err(Error::Computation(
            "returned quantile cannot resolve the requested tail".into(),
        ));
    }
    Ok(quantile)
}
