//! Market-anchored credit-volatility conversions.
//!
//! Match a supplied annual decimal spread's local fractional volatility
//! to the diffusion coefficient of a square-root spread process. The caller
//! owns the reference spread, its source curve and any approximate credit
//! triangle conversion. This operation supplies no quote calibration.

//! # References
//!
//! - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit
//!   Derivatives*. Wiley Finance, §5.4 (credit triangle) and ch. 6. `docs/REFERENCES.md#o-kane-2008`
//! - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models — Theory and
//!   Practice*, 2nd ed. Springer, ch. 22 (CIR intensity dynamics). `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`

use finstack_quant_core::{Error, Result};

/// CIR square-root diffusion coefficient for a spread process anchored at
/// `reference_spread`: `σ_CIR = σ_fractional · √s_ref`.
///
/// The CIR diffusion term is `σ_CIR·√s·dW`, so matching the local lognormal
/// volatility `σ_fractional·s` at `s = s_ref` requires
/// `σ_CIR·√s_ref = σ_fractional·s_ref`.
///
/// # Arguments
///
/// * `fractional_vol` - relative spread volatility, e.g. `0.35`
/// * `reference_spread` - par spread level `s_ref` the process is anchored at
///
/// # Errors
///
/// Returns [`Error::Validation`] for a non-finite or negative volatility or
/// reference spread, or a computation error for an unrepresentable coefficient.
pub fn cir_diffusion_coefficient(fractional_vol: f64, reference_spread: f64) -> Result<f64> {
    validate_volatility(fractional_vol)?;
    validate_level("reference spread", reference_spread)?;
    let coefficient = fractional_vol * reference_spread.sqrt();
    if !coefficient.is_finite()
        || (coefficient == 0.0 && fractional_vol > 0.0 && reference_spread > 0.0)
    {
        return Err(Error::Internal(
            "CIR diffusion coefficient outside binary64 range".into(),
        ));
    }
    Ok(coefficient)
}

fn validate_volatility(vol: f64) -> Result<()> {
    if !vol.is_finite() || vol < 0.0 {
        return Err(Error::Validation(format!(
            "fractional spread volatility must be finite and non-negative, got {vol}"
        )));
    }
    Ok(())
}

fn validate_level(label: &str, level: f64) -> Result<()> {
    if !level.is_finite() || level < 0.0 {
        return Err(Error::Validation(format!(
            "{label} must be finite and non-negative, got {level}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cir_diffusion_matches_local_lognormal_vol_at_anchor() {
        let fractional = 0.35_f64;
        let ref_spread = 0.018;
        let cir = cir_diffusion_coefficient(fractional, ref_spread).expect("cir");
        assert!((cir - 0.046_957_427_527_495_585).abs() < 1e-15);
    }

    #[test]
    fn invalid_inputs_fail_explicitly() {
        assert!(cir_diffusion_coefficient(f64::MAX, 4.0).is_err());
        assert!(cir_diffusion_coefficient(f64::from_bits(1), 0.01).is_err());
        assert_eq!(cir_diffusion_coefficient(0.35, 0.0).unwrap(), 0.0);
        assert!(
            cir_diffusion_coefficient(-0.1, 0.03).is_err(),
            "negative volatility"
        );
        assert!(
            cir_diffusion_coefficient(0.35, -0.01).is_err(),
            "negative reference spread"
        );
        assert!(
            cir_diffusion_coefficient(0.35, f64::NAN).is_err(),
            "non-finite reference spread"
        );
    }
}
