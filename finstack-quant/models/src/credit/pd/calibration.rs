//! PiT/TtC conversion and central tendency calibration.
//!
//! The Merton-Vasicek single-factor model provides the standard framework
//! for converting between Point-in-Time (PiT) and Through-the-Cycle (TtC)
//! PD estimates for a common one-year event and measure.
//!
//! # References
//!
//! - Vasicek, O. A. (2002). "The Distribution of Loan Portfolio Value."
//!   *Risk*, 15(12), 160-162. `docs/REFERENCES.md#vasicek-2002-loan-portfolio`
//! - BCBS (2006). "International Convergence of Capital Measurement and
//!   Capital Standards: A Revised Framework (Basel II)." Section 272. `docs/REFERENCES.md#basel-ii-2006`

use serde::{Deserialize, Serialize};

use finstack_quant_core::math::special_functions::{norm_cdf, standard_normal_inv_cdf};
use finstack_quant_core::{Error, Result};

/// Parameters for the Merton-Vasicek single-factor PiT/TtC conversion.
///
/// Uses the asymptotic single risk factor (ASRF) model:
///
///   PD_PiT = Phi( (Phi^{-1}(PD_TtC) - sqrt(rho) * z) / sqrt(1 - rho) )
///   PD_TtC = Phi( Phi^{-1}(PD_PiT) * sqrt(1 - rho) + sqrt(rho) * z )
///
/// where Phi is the standard normal CDF, rho is the asset correlation,
/// and z is the systematic factor (cycle index).
///
/// # References
///
/// - Vasicek, O. A. (2002). "The Distribution of Loan Portfolio Value."
///   *Risk*, 15(12), 160-162. `docs/REFERENCES.md#vasicek-2002-loan-portfolio`
/// - BCBS (2006). "International Convergence of Capital Measurement and
///   Capital Standards: A Revised Framework (Basel II)." Section 272. `docs/REFERENCES.md#basel-ii-2006`
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PdCycleParams {
    /// Fraction of latent variance attributed to the systematic factor, in [0, 1).
    pub asset_correlation: f64,
    /// Finite standardized systematic factor. Zero gives the median conditional
    /// probability. Increasing the factor lowers PIT for positive correlation.
    pub cycle_index: f64,
}

/// Convert a Through-the-Cycle PD to a Point-in-Time PD.
///
/// PD_PiT = Phi( (Phi^{-1}(PD_TtC) - sqrt(rho) * z) / sqrt(1 - rho) )
///
/// # Arguments
///
/// * `pd_ttc` - Through-the-cycle one-year probability of default as a decimal
///   fraction in the closed unit interval.
/// * `params` - Asset-correlation and systematic-cycle inputs for the
///   Merton-Vasicek single-factor transformation.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `pd_ttc` or `params.asset_correlation` is
/// outside its domain, or the factor is non-finite. Returns [`Error::Computation`]
/// if an interior result cannot be represented.
pub fn ttc_to_pit(pd_ttc: f64, params: &PdCycleParams) -> Result<f64> {
    transform(pd_ttc, params, false)
}

/// Convert a Point-in-Time PD to a Through-the-Cycle PD.
///
/// PD_TtC = Phi( Phi^{-1}(PD_PiT) * sqrt(1 - rho) + sqrt(rho) * z )
///
/// # Arguments
///
/// * `pd_pit` - Point-in-time one-year probability of default as a decimal
///   fraction in the closed unit interval.
/// * `params` - Asset-correlation and systematic-cycle inputs for the
///   Merton-Vasicek single-factor transformation.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `pd_pit` or `params.asset_correlation` is
/// outside its domain, or the factor is non-finite. Returns [`Error::Computation`]
/// if an interior result cannot be represented.
pub fn pit_to_ttc(pd_pit: f64, params: &PdCycleParams) -> Result<f64> {
    transform(pd_pit, params, true)
}

fn transform(pd: f64, params: &PdCycleParams, inverse: bool) -> Result<f64> {
    let rho = params.asset_correlation;
    let z = params.cycle_index;
    if !(0.0..=1.0).contains(&pd) {
        return Err(Error::Validation(format!(
            "PD value {pd} is outside [0, 1]"
        )));
    }
    if !(0.0..1.0).contains(&rho) {
        return Err(Error::Validation(format!(
            "asset correlation {rho} is outside [0, 1)"
        )));
    }
    if !z.is_finite() {
        return Err(Error::Validation(format!("non-finite cycle index: {z}")));
    }
    if rho == 0.0 || pd == 0.0 || pd.to_bits() == 1.0f64.to_bits() {
        return Ok(pd);
    }
    let failure = || {
        Error::Computation(format!(
            "Gaussian PD transform cannot resolve an interior probability for PD {pd}, rho {rho}, z {z}"
        ))
    };
    let q = standard_normal_inv_cdf(pd).map_err(|_| failure())?;
    let common = rho.sqrt();
    let residual = (1.0 - rho).sqrt();
    let variate = if inverse {
        common.mul_add(z, q * residual)
    } else {
        (-common).mul_add(z, q) / residual
    };
    let result = norm_cdf(variate).map_err(|_| failure())?;
    if result > 0.0 && result < 1.0 {
        Ok(result)
    } else {
        Err(failure())
    }
}

/// Calibrate the central tendency (long-run average PD) from observed
/// default rates over multiple years.
///
/// Computes the arithmetic mean of annual one-year default rates, which is
/// the standard regulatory approach for TtC PD estimation: Basel IRB and
/// EBA GL/2017/16 define the long-run average default rate as the
/// (arithmetic) average of observed one-year default rates.
/// Zero-default years are valid observations and are included in the average.
///
/// # Arguments
///
/// * `annual_default_rates` - Observed default rates per year (each in [0, 1]).
///   Must contain at least one element.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `annual_default_rates` is empty or any
/// rate is outside `[0, 1]`.
pub fn central_tendency(annual_default_rates: &[f64]) -> Result<f64> {
    if annual_default_rates.is_empty() {
        return Err(Error::Validation(
            "empty input: at least one value is required".into(),
        ));
    }

    for &rate in annual_default_rates {
        if !(0.0..=1.0).contains(&rate) {
            return Err(Error::Validation(format!("value {rate} is outside [0, 1]")));
        }
    }

    let mean = finstack_quant_core::math::stats::mean(annual_default_rates)?
        .ok_or_else(|| Error::Validation("empty input: expected annual rates".into()))?;
    if (mean == 0.0 || mean.to_bits() == 1.0f64.to_bits())
        && annual_default_rates
            .iter()
            .any(|&rate| rate.partial_cmp(&mean) != Some(std::cmp::Ordering::Equal))
    {
        return Err(Error::Computation(
            "interior equal-year PD rounded to an endpoint".into(),
        ));
    }
    Ok(mean)
}
