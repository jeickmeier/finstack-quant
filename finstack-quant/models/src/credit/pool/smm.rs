//! Monthly SMM/MDR conversion and lognormal shock expectation helpers.

use finstack_quant_cashflows::builder::{annual_to_monthly, monthly_to_annual};
use finstack_quant_core::math::elementary;

/// Convert shocked annual CPR/CDR to monthly mortality after clamping to `[0, 1]`.
pub(crate) fn capped_annual_to_monthly(annual: f64) -> finstack_quant_core::Result<f64> {
    annual_to_monthly(annual.clamp(0.0, 1.0))
}

/// Mean monthly prepayment after a lognormal CPR shock and the annual-rate cap.
///
/// Integrate `P(SMM > s)` in log-SMM space. This retains precision for small
/// base CPRs and avoids the fractional-power cusp where CPR reaches one.
/// Bounds at ten normal standard deviations omit less than `2e-23` probability.
///
/// # Arguments
///
/// * `base_cpr` - Annual CPR before the shock, in decimal form.
/// * `shock_volatility` - Standard deviation of the log-CPR shock (`|loading * vol|`),
///   in `[0, 1]` under the pool models' parameter bounds; the sign is immaterial.
pub(super) fn expected_shocked_smm(
    base_cpr: f64,
    shock_volatility: f64,
) -> finstack_quant_core::Result<f64> {
    use finstack_quant_core::math::{
        integration::gauss_legendre_integrate_composite, special_functions::norm_cdf,
    };

    if !base_cpr.is_finite() || !shock_volatility.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "non-finite prepayment assumption".into(),
        ));
    }

    if base_cpr <= 0.0 {
        return Ok(0.0);
    }
    let sigma = shock_volatility.abs();
    if sigma == 0.0 {
        return capped_annual_to_monthly(base_cpr);
    }
    let lower_smm = capped_annual_to_monthly(base_cpr * elementary::exp(-10.0 * sigma))?;
    let upper_smm = capped_annual_to_monthly(base_cpr * elementary::exp(10.0 * sigma))?;
    if upper_smm == 0.0 || lower_smm >= upper_smm {
        return Ok(upper_smm);
    }
    let log_base = elementary::log(base_cpr);
    let lower_log = if lower_smm > 0.0 {
        elementary::log(lower_smm)
    } else {
        // At tiny CPR, SMM = CPR / 12 to machine precision. Keeping this
        // bound in log space avoids an underflowed integration endpoint.
        log_base - 10.0 * sigma - elementary::log(12.0)
    };
    let integral = gauss_legendre_integrate_composite(
        |log_smm| {
            let smm = elementary::exp(log_smm);
            let cpr = monthly_to_annual(smm)?;
            let survival = norm_cdf((log_base - elementary::log(cpr)) / sigma)?;
            Ok(survival * smm)
        },
        lower_log,
        elementary::log(upper_smm),
        16,
        4,
    )?;
    Ok(lower_smm + integral)
}

#[cfg(test)]
mod tests {
    use super::{capped_annual_to_monthly, expected_shocked_smm};

    #[test]
    fn shocked_rates_reject_undefined_mortality_but_keep_the_annual_cap() {
        assert!(capped_annual_to_monthly(f64::NAN).is_err());
        assert_eq!(capped_annual_to_monthly(1.5).unwrap(), 1.0);
    }

    #[test]
    fn shocked_smm_expectation_preserves_deterministic_limits() {
        for base_cpr in [0.0, 0.001, 0.20, 1.0] {
            assert!(
                (expected_shocked_smm(base_cpr, 0.0).unwrap()
                    - capped_annual_to_monthly(base_cpr).unwrap())
                .abs()
                    < 1e-14
            );
        }
        assert_eq!(expected_shocked_smm(0.0, 1.0).unwrap(), 0.0);
    }

    #[test]
    fn shocked_smm_expectation_covers_small_rates_and_the_cpr_cap() {
        for (base_cpr, sigma, mean) in [
            (0.001, 1.0, 0.000137677916434),
            (0.20, 1.0, 0.08176149769578),
            (0.80, 0.4, 0.36629112977692),
            (0.999, 0.001, 0.52684458761249),
        ] {
            assert!((expected_shocked_smm(base_cpr, sigma).unwrap() - mean).abs() < 1e-8);
            assert!((expected_shocked_smm(base_cpr, -sigma).unwrap() - mean).abs() < 1e-8);
        }
    }
}
