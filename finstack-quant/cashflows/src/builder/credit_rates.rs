//! Credit rate conversions.
//!
//! Utilities for converting between monthly and annual rate conventions.
//! These conversions apply to both prepayment rates (CPR/SMM) and
//! default rates (CDR/MDR), as they use identical mathematical formulas.

/// Convert an annual conditional prepayment or default rate to its monthly rate.
///
/// Uses `monthly = 1 - (1 - annual)^(1/12)` for both CPR/SMM and CDR/MDR.
///
/// # Arguments
///
/// * `annual` - Finite annual conditional mortality as a decimal in `[0, 1]`;
///   `0.06` represents 6% CPR or CDR. No calendar day-count adjustment is applied.
///
/// # Returns
///
/// Monthly conditional mortality as a decimal. Zero and one map to themselves.
///
/// # Errors
///
/// Returns `Error::Validation` if `annual` is non-finite or outside `[0, 1]`
/// and `Error::Computation` if a positive rate would underflow to zero.
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::builder::annual_to_monthly;
/// assert!((annual_to_monthly(0.06)? - 0.0051430128).abs() < 1e-10);
/// assert_eq!(annual_to_monthly(1.0)?, 1.0);
/// assert!(annual_to_monthly(-0.05).is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn annual_to_monthly(annual: f64) -> finstack_quant_core::Result<f64> {
    check_unit_interval("annual", annual)?;
    if annual == 0.0 {
        return Ok(0.0);
    }
    if annual >= 1.0 {
        return Ok(1.0);
    }
    from_log_survival(finstack_quant_core::math::elementary::log1p(-annual) / 12.0)
}

fn from_log_survival(log_survival: f64) -> finstack_quant_core::Result<f64> {
    let value = -finstack_quant_core::math::elementary::expm1(log_survival);
    if !log_survival.is_finite() || !(value > 0.0 && value <= 1.0) {
        return Err(finstack_quant_core::Error::Computation(
            "positive mortality cannot be resolved at the requested frequency".into(),
        ));
    }
    Ok(value)
}

/// Length of the PSA benchmark seasoning ramp, in months.
pub const PSA_RAMP_MONTHS: u32 = 30;

/// Terminal annual CPR of the 100% PSA benchmark (6%).
pub const PSA_TERMINAL_CPR: f64 = 0.06;

/// Peak annual CDR of the 100% SDA benchmark (0.60%), reached at month 30.
///
/// [`DefaultModelSpec`](crate::builder::DefaultModelSpec) scales
/// this curve by its `speed_multiplier`.
pub const SDA_PEAK_CDR: f64 = 0.006;

/// Convert a validated benchmark speed times an exact rational annual
/// rate to monthly mortality. PSA and SDA supply positive denominators.
pub(super) fn benchmark_monthly(
    speed_multiplier: f64,
    numerator: u32,
    denominator: u32,
) -> finstack_quant_core::Result<f64> {
    if speed_multiplier == 0.0 || numerator == 0 {
        return Ok(0.0);
    }
    let numerator = f64::from(numerator);
    let denominator = f64::from(denominator);
    if speed_multiplier >= denominator {
        return Ok(1.0);
    }
    // A single rounding preserves the exact sign of the cap comparison.
    // Cancellation near an integer denominator leaves a dyadic difference
    // representable far above the smallest binary64 subnormal.
    let remaining = (-speed_multiplier).mul_add(numerator, denominator);
    if remaining <= 0.0 {
        return Ok(1.0);
    }
    let log_survival = if remaining < 0.5 * denominator {
        finstack_quant_core::math::elementary::log(remaining / denominator)
    } else {
        finstack_quant_core::math::elementary::log1p(-speed_multiplier * numerator / denominator)
    };
    from_log_survival(log_survival / 12.0)
}

/// Convert a monthly conditional prepayment or default rate to its annual rate.
///
/// Uses `annual = 1 - (1 - monthly)^12` for both SMM/CPR and MDR/CDR.
///
/// # Arguments
///
/// * `monthly` - Finite monthly conditional mortality as a decimal in `[0, 1]`;
///   `0.01` represents 1% SMM or MDR. Annualization uses twelve monthly periods.
///
/// # Returns
///
/// Annual decimal probability. An interior monthly rate may round to one.
///
/// # Errors
///
/// Returns `Error::Validation` if `monthly` is non-finite or outside `[0, 1]`.
///
/// # Examples
///
/// ```
/// use finstack_quant_cashflows::builder::{annual_to_monthly, monthly_to_annual};
/// let monthly = annual_to_monthly(0.06)?;
/// assert!((monthly - 0.005143012831822946).abs() < 1e-15);
/// assert!((monthly_to_annual(monthly)? - 0.06).abs() < 1e-14);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn monthly_to_annual(monthly: f64) -> finstack_quant_core::Result<f64> {
    check_unit_interval("monthly", monthly)?;
    if monthly == 0.0 {
        return Ok(0.0);
    }
    if monthly >= 1.0 {
        return Ok(1.0);
    }
    from_log_survival(12.0 * finstack_quant_core::math::elementary::log1p(-monthly))
}

/// Reject non-finite or out-of-range mortality rates with a self-describing
/// message (`<name> must be a decimal in [0,1]; got <value>`).
pub(super) fn check_unit_interval(name: &str, value: f64) -> finstack_quant_core::Result<()> {
    if !(0.0..=1.0).contains(&value) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{name} must be a decimal in [0,1]; got {value}"
        )));
    }
    Ok(())
}

/// Check a speed multiple of the named benchmark curve (`PSA` or `SDA`).
pub(super) fn check_speed(curve: &str, multiplier: f64) -> finstack_quant_core::Result<()> {
    if !multiplier.is_finite() || multiplier < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{curve} speed_multiplier ({multiplier}) must be finite and non-negative"
        )));
    }
    Ok(())
}

/// Convert an ABS speed to the single-month mortality for a seasoning month.
///
/// The ABS loan-count benchmark uses `speed / (1 − speed · (month − 1))`.
/// From the first month with `speed · month >= 1` the model returns one.
/// This terminal extension need not coincide with financial balance depletion.
///
/// # Arguments
///
/// * `speed` - Monthly decimal fraction of the original loan count in [0, 1].
/// * `month` - Seasoning month of the prepayment, counted from origination (`>= 1`).
///
/// # Returns
///
/// Single-month mortality as a decimal in `[0, 1]`.
///
/// # Errors
///
/// Returns `Error::Validation` if `speed` is non-finite or outside `[0, 1]`, or
/// if `month == 0`.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_cashflows::builder::abs_to_smm;
///
/// assert!((abs_to_smm(0.015, 1)? - 0.015).abs() < 1e-15);
/// // Month 36: 0.015 / (1 − 0.015 × 35) = 3.158%
/// assert!((abs_to_smm(0.015, 36)? - 0.031578947368421054).abs() < 1e-15);
/// assert!(abs_to_smm(0.015, 0).is_err());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Fabozzi, F. J. (ed.), *The Handbook of Fixed Income Securities*,
///   auto-loan ABS prepayment conventions.
pub fn abs_to_smm(speed: f64, month: u32) -> finstack_quant_core::Result<f64> {
    check_unit_interval("abs speed", speed)?;
    if month == 0 {
        return Err(finstack_quant_core::Error::Validation(
            "month must be >= 1".to_string(),
        ));
    }
    if speed == 0.0 {
        return Ok(0.0);
    }
    // The fused residual retains the sign even when month*speed
    // would first round to one, including at the u32 month limit.
    if (-speed).mul_add(f64::from(month), 1.0) <= 0.0 {
        return Ok(1.0);
    }
    let remaining = (-speed).mul_add(f64::from(month - 1), 1.0);
    let smm = speed / remaining;
    if !(smm > 0.0 && smm <= 1.0) {
        return Err(finstack_quant_core::Error::Computation(
            "unresolved ABS mortality".into(),
        ));
    }
    Ok(smm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::PrepaymentModelSpec;

    #[test]
    fn psa_monthly_ramp_and_cap() -> finstack_quant_core::Result<()> {
        let model = PrepaymentModelSpec::psa(1.0)?;
        // Independent 100-digit Decimal twelfth roots of annual survival.
        for (month, expected) in [
            (1, 0.00016681963994563066),
            (2, 0.00033394601074220005),
            (3, 0.0005013802940021463),
            (4, 0.0006691236782786633),
            (5, 0.0008371773591205595),
            (6, 0.001005542539127662),
            (7, 0.0011742204280067716),
            (8, 0.001343212242628178),
            (9, 0.0015125192070827396),
            (10, 0.0016821425527395345),
            (11, 0.0018520835183040915),
            (12, 0.0020223433498772077),
            (13, 0.0021929233010143582),
            (14, 0.0023638246327857054),
            (15, 0.002535048613836719),
            (16, 0.0027065965204494074),
            (17, 0.002878469636604174),
            (18, 0.003050669254042304),
            (19, 0.0032231966723290867),
            (20, 0.0033960531989175873),
            (21, 0.00356924014921307),
            (22, 0.003742758846638082),
            (23, 0.003916610622698211),
            (24, 0.00409079681704852),
            (25, 0.004265318777560666),
            (26, 0.004440177860390717),
            (27, 0.004615375430047675),
            (28, 0.004790912859462706),
            (29, 0.004966791530059098),
            (30, 0.005143012831822946),
            (31, 0.005143012831822946),
        ] {
            assert!((model.smm(month)? - expected).abs() < 1e-16);
        }
        // At month 11 annual survival is 1/35184372088832000 despite
        // the corresponding binary64 CPR rounding to one.
        let below = PrepaymentModelSpec::psa(45.45454545454545)?;
        assert!((below.smm(11)? - 0.9582037309389736).abs() <= 2e-15);
        assert_eq!(PrepaymentModelSpec::psa(45.45454545454546)?.smm(11)?, 1.0);
        assert_eq!(PrepaymentModelSpec::psa(f64::MAX)?.smm(1)?, 1.0);
        assert!(PrepaymentModelSpec::psa(f64::from_bits(1))?.smm(1).is_err());
        Ok(())
    }

    #[test]
    fn abs_depletion_uses_the_represented_speed() -> finstack_quant_core::Result<()> {
        // Exact fractions from CASHFLOWS-010. At the maximum month,
        // t*p = 1-2^-64 even though the floating product rounds to one.
        assert_eq!(abs_to_smm(0.49999999976716936, 2)?, 0.9999999990686774);
        assert_eq!(
            abs_to_smm(2.3283064370807974e-10, u32::MAX)?,
            0.9999999997671694
        );
        assert_eq!(abs_to_smm(0.5, 2)?, 1.0);
        assert_eq!(abs_to_smm(0.5, u32::MAX)?, 1.0);
        assert_eq!(monthly_to_annual(0.96875)?, 1.0);
        assert_eq!(monthly_to_annual(f64::from_bits(1))?, f64::from_bits(12));
        Ok(())
    }

    #[test]
    fn rate_errors_name_the_rate_the_caller_passed() {
        for (result, name) in [
            (annual_to_monthly(1.2), "annual"),
            (monthly_to_annual(-0.1), "monthly"),
            (annual_to_monthly(f64::INFINITY), "annual"),
            (monthly_to_annual(f64::NAN), "monthly"),
        ] {
            let message = result.expect_err("out-of-range rate").to_string();
            assert!(
                message.contains(&format!("{name} must be a decimal in [0,1]")),
                "{name}: {message}"
            );
        }
    }

    #[test]
    fn annual_to_monthly_uses_stable_kernel() {
        // Independent 400-digit Decimal twelfth roots of annual survival.
        // Keep four epsilons of relative headroom for log/exp rounding.
        for (annual, expected_monthly) in [
            (0.9999999999999999, 0.9531779038476037),
            (5.551115123125783e-17, 4.625929269271485e-18),
            (5e-11, 4.166666666762153e-12),
            (1e-15, 8.333333333333338e-17),
            (1e-20, 8.333333333333333e-22),
            (1e-300, 8.333333333333334e-302),
        ] {
            let monthly = annual_to_monthly(annual).unwrap();
            assert!((monthly / expected_monthly - 1.0).abs() < 4.0 * f64::EPSILON);
            let restored = monthly_to_annual(monthly).unwrap();
            assert!((restored / annual - 1.0).abs() < 4.0 * f64::EPSILON);
        }
        assert!(annual_to_monthly(f64::from_bits(1)).is_err());
    }

    #[test]
    fn conversion_boundaries_and_invalid_inputs() {
        let conversions = [
            (
                "annual to monthly",
                annual_to_monthly as fn(f64) -> finstack_quant_core::Result<f64>,
            ),
            (
                "monthly to annual",
                monthly_to_annual as fn(f64) -> finstack_quant_core::Result<f64>,
            ),
        ];

        for (name, convert) in conversions {
            for (input, expected) in [(-0.0, 0.0_f64), (0.0, 0.0), (1.0, 1.0)] {
                assert_eq!(
                    convert(input)
                        .expect("boundary rate should succeed")
                        .to_bits(),
                    expected.to_bits(),
                    "{name} returned the wrong boundary value"
                );
            }

            for invalid in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(
                    convert(invalid).is_err(),
                    "{name} accepted invalid rate {invalid}"
                );
            }
        }
    }
}
