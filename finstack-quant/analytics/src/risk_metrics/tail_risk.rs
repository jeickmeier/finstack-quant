//! Signed empirical and additive model tail estimates on investment returns.
//!
//! Historical estimates use R-7 VaR and exact fractional empirical ES. Gaussian
//! and classical plug-in Cornish–Fisher quantiles approximate additive sums;
//! their finite outputs may lie below the investment-return lower bound -1.

use crate::returns::validate_history;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64 as rational_output};
use finstack_quant_core::math::stats::{
    expected_shortfall as core_expected_shortfall, quantile_and_tail_mean_sorted, quantile_copy,
    quantile_ratio,
};
use finstack_quant_core::validation::validate_tail_confidence;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use num_traits::Zero;

const MAX_HORIZON: u64 = (1_u64 << 53) - 1;

fn calculation(message: &str) -> Error {
    Error::Internal(format!("Tail calculation failed: {message}"))
}

fn validate_horizon(horizon_periods: Option<u64>) -> Result<f64> {
    let count = horizon_periods.unwrap_or(1);
    if count == 0 || count > MAX_HORIZON {
        return Err(Error::Validation(
            "horizon_periods must be an integer in 1..=2^53-1".into(),
        ));
    }
    Ok(count as f64)
}

fn historical_sample(returns: &[f64], confidence: f64) -> Result<Vec<f64>> {
    validate_tail_confidence(confidence, "confidence")?;
    validate_history(returns)?;
    let mut data = returns.to_vec();
    data.sort_unstable_by(f64::total_cmp);
    Ok(data)
}

/// Signed native-period R-7 historical lower quantile on a validated history.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal,
///   already checked by `validate_history`.
/// * `confidence` - Finite tail confidence strictly between 0.5 and 1, already validated.
///
/// # Returns
/// Undefined for empty history; otherwise the signed interpolated observation.
/// Unrepresentable requested estimates return an error.
pub(crate) fn value_at_risk_validated(returns: &[f64], confidence: f64) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    quantile_copy(returns, 1.0 - confidence)?
        .ok_or_else(|| calculation("empty sample after emptiness check"))
}

/// Signed mean of exactly the worst empirical tail mass on a validated history.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal,
///   already checked by `validate_history`.
/// * `confidence` - Finite tail confidence strictly between 0.5 and 1, already validated.
///
/// # Returns
/// Undefined for empty history; numerical failures return an error.
pub(crate) fn expected_shortfall_validated(returns: &[f64], confidence: f64) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    core_expected_shortfall(returns, confidence)
}

#[cfg(test)]
fn value_at_risk_and_es(returns: &[f64], confidence: f64) -> Result<(f64, f64)> {
    let data = historical_sample(returns, confidence)?;
    if data.is_empty() {
        return Ok((f64::NAN, f64::NAN));
    }
    quantile_and_tail_mean_sorted(&data, 1.0 - confidence)
}

/// Unannualized magnitude ratio of upper and lower R-7 quantiles.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
///
/// # Returns
/// Undefined for empty history or two zero quantiles; positive infinity for a
/// genuinely zero lower quantile and nonzero upper quantile. Numerical failures error.
pub(crate) fn tail_ratio(returns: &[f64], confidence: f64) -> Result<f64> {
    let data = historical_sample(returns, confidence)?;
    if data.is_empty() {
        return Ok(f64::NAN);
    }
    quantile_ratio(&data, confidence, 1.0 - confidence)
}

/// Evaluate VaR, expected shortfall, and tail ratio on one sorted active sample.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
///
/// # Returns
/// `(var, es, tail_ratio)`; empty histories yield three NaNs.
pub(crate) fn historical_tail_summary(returns: &[f64], confidence: f64) -> Result<(f64, f64, f64)> {
    let data = historical_sample(returns, confidence)?;
    if data.is_empty() {
        return Ok((f64::NAN, f64::NAN, f64::NAN));
    }
    let (var, es) = quantile_and_tail_mean_sorted(&data, 1.0 - confidence)?;
    let ratio = quantile_ratio(&data, confidence, 1.0 - confidence)?;
    Ok((var, es, ratio))
}

struct Moments {
    exponent: i32,
    mean: BigRational,
    sd: f64,
    skew: Option<BigRational>,
    kurt: Option<BigRational>,
}

/// Dimensional quantities remain normalized until a requested final estimate is formed.
fn moments(returns: &[f64], shape_order: u8) -> Result<Moments> {
    let m = finstack_quant_core::math::stats::exact::exact_central_moments(returns, shape_order)?;
    if m.max_deviation.is_zero() {
        return Ok(Moments {
            exponent: m.exponent,
            mean: m.mean,
            sd: 0.0,
            skew: None,
            kurt: None,
        });
    }
    let one = BigRational::from_integer(1.into());
    let two = BigRational::from_integer(2.into());
    let three = BigRational::from_integer(3.into());
    let max_deviation = rational_output(&m.max_deviation)?;
    let variance = rational_output(&(&m.second / (&m.count - &one)))?;
    let sd = max_deviation * variance.sqrt();
    if !sd.is_finite() || sd <= 0.0 {
        return Err(calculation("sample dispersion could not be resolved"));
    }
    let skew = if shape_order >= 3 {
        let second_sqrt = rational_output(&m.second)?.sqrt();
        let n = returns.len() as f64;
        let adjustment = n * (n - 1.0).sqrt() / (n - 2.0);
        Some(m.third * rational(adjustment)? / (&m.second * rational(second_sqrt)?))
    } else {
        None
    };
    let kurt = if shape_order >= 4 {
        let ratio = &m.count * m.fourth / (&m.second * &m.second);
        Some(
            (&m.count - &one)
                * ((&m.count + &one) * (ratio - &three) + BigRational::from_integer(6.into()))
                / ((&m.count - &two) * (&m.count - &three)),
        )
    } else {
        None
    };
    Ok(Moments {
        exponent: m.exponent,
        mean: m.mean,
        sd,
        skew,
        kurt,
    })
}

/// Fisher-adjusted Type 2 sample skewness.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
///
/// # Returns
/// Dimensionless shape, undefined below three observations or for constant history.
/// Invalid inputs and numerical failures return an error.
pub(crate) fn skewness(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    Ok(finstack_quant_core::math::stats::exact::skewness(returns)?.unwrap_or(f64::NAN))
}

/// Fisher-adjusted Type 2 excess kurtosis, with zero as the normal reference.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
///
/// # Returns
/// Dimensionless excess shape, undefined below four observations or for constant history.
/// Invalid inputs and numerical failures return an error.
pub(crate) fn kurtosis(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    Ok(finstack_quant_core::math::stats::exact::excess_kurtosis(returns)?.unwrap_or(f64::NAN))
}

fn horizon_quantile(moment: &Moments, z: &BigRational, horizon: f64) -> Result<f64> {
    let mean = &moment.mean * rational(horizon)?;
    let volatility = rational(moment.sd)? * rational(horizon.sqrt())? * z;
    let scale = BigRational::from_integer(2.into()).pow(moment.exponent);
    rational_output(&((mean + volatility) * scale))
}

/// Gaussian signed quantile for an additive whole-observation-period horizon.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
/// * `horizon_periods` - Whole periods in 1..=2^53-1; omitted means one, independent of dates/frequency.
///
/// # Returns
/// Undefined below two observations; constant history produces its additive point mass.
/// Finite estimates may be below -1. Invalid requests and unrepresentable outputs error.
pub(crate) fn parametric_var(
    returns: &[f64],
    confidence: f64,
    horizon_periods: Option<u64>,
) -> Result<f64> {
    validate_tail_confidence(confidence, "confidence")?;
    let horizon = validate_horizon(horizon_periods)?;
    validate_history(returns)?;
    if returns.len() < 2 {
        return Ok(f64::NAN);
    }
    let moment = moments(returns, 2)?;
    let z =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - confidence)?;
    horizon_quantile(&moment, &rational(z)?, horizon)
}

/// Exact CF polynomial at `z`, or `None` when the curve is not globally nondecreasing.
fn ordered_cf_polynomial(
    z: f64,
    skew: &BigRational,
    kurt: &BigRational,
    horizon: f64,
) -> Result<Option<BigRational>> {
    // Use the exact supplied binary coefficients and exact whole-period h.
    // Keeping the sqrt(h) operand rational also preserves consequential
    // scaling residues; no coefficient is rounded away before the gate.
    let skew = skew / rational(horizon.sqrt())?;
    let kurt = kurt / rational(horizon)?;
    let square = &skew * &skew;
    // Integer-scaled derivative: 72*g'(z) = A*z² + B*z + D.
    let a = &kurt * BigRational::from_integer(9.into())
        - &square * BigRational::from_integer(12.into());
    let b = &skew * BigRational::from_integer(24.into());
    let d = BigRational::from_integer(72.into()) - &kurt * BigRational::from_integer(9.into())
        + square * BigRational::from_integer(10.into());
    let discriminant = &a * &d * BigRational::from_integer(4.into()) - &b * &b;
    let zero = BigRational::zero();
    let identity = skew.is_zero() && kurt.is_zero();
    if !identity && (a <= zero || discriminant < zero) {
        return Ok(None);
    }
    let z = rational(z)?;
    // Exact Horner evaluation retains isolated flat points, including z³/3
    // for S=0,K=8, and leaves final representability to the requested Q.
    let cubic = a / BigRational::from_integer(3.into());
    let quadratic = &skew * BigRational::from_integer(12.into());
    let constant = -skew * BigRational::from_integer(12.into());
    Ok(Some(
        (((cubic * &z + quadratic) * &z + d) * z + constant) / BigRational::from_integer(72.into()),
    ))
}

/// Classical plug-in CF quantile with an analytic global ordering gate.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
/// * `horizon_periods` - Whole periods in 1..=2^53-1; omitted means one.
///
/// # Returns
/// `None` when the fitted CF polynomial at the requested horizon is not
/// globally nondecreasing (no estimator is substituted); NaN below four
/// observations or for constant history. Valid finite outputs use additive
/// return units and may be below -1. Invalid requests and numerical failures
/// error explicitly.
pub(crate) fn cornish_fisher_quantile(
    returns: &[f64],
    confidence: f64,
    horizon_periods: Option<u64>,
) -> Result<Option<f64>> {
    validate_tail_confidence(confidence, "confidence")?;
    let horizon = validate_horizon(horizon_periods)?;
    validate_history(returns)?;
    if returns.len() < 4 {
        return Ok(Some(f64::NAN));
    }
    let moment = moments(returns, 4)?;
    if moment.sd == 0.0 {
        return Ok(Some(f64::NAN));
    }
    let (Some(skew), Some(kurt)) = (&moment.skew, &moment.kurt) else {
        return Err(calculation(
            "required CF moments are unavailable after admission",
        ));
    };
    let z =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - confidence)?;
    match ordered_cf_polynomial(z, skew, kurt, horizon)? {
        Some(polynomial) => horizon_quantile(&moment, &polynomial, horizon).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cf_value(z: f64, skew: f64, kurt: f64) -> Result<f64> {
        let polynomial = ordered_cf_polynomial(z, &rational(skew)?, &rational(kurt)?, 1.0)?
            .ok_or_else(|| Error::Validation("unordered CF curve".into()))?;
        rational_output(&polynomial)
    }

    #[test]
    fn historical_pair_uses_distinct_accepted_estimators() {
        let mut sample = vec![0.0; 30];
        sample[0] = -0.2;
        sample[1] = -0.1;
        let (var, es) = value_at_risk_and_es(&sample, 0.95).expect("valid sample");
        assert!((var + 0.055).abs() < 1e-14);
        assert!((es + 0.16666666666666666).abs() < 1e-14);
        assert!(es <= var);
        assert_eq!(
            value_at_risk_validated(&[0.01], 0.95).expect("singleton"),
            0.01
        );
    }

    #[test]
    fn requests_are_validated_before_availability() {
        for confidence in [f64::NAN, 0.5, 0.1, 1.0] {
            assert!(parametric_var(&[], confidence, None).is_err());
            assert!(cornish_fisher_quantile(&[], confidence, None).is_err());
        }
        for horizon in [0, 1_u64 << 53, u64::MAX] {
            assert!(parametric_var(&[], 0.95, Some(horizon)).is_err());
            assert!(cornish_fisher_quantile(&[], 0.95, Some(horizon)).is_err());
        }
    }

    #[test]
    fn unavailable_shape_is_distinct_from_genuine_zero_shape() {
        assert!(skewness(&[1.0, 2.0]).expect("short").is_nan());
        assert!(kurtosis(&[1.0; 4]).expect("constant").is_nan());
        assert!(
            cornish_fisher_quantile(&[1.0; 4], 0.95, None)
                .expect("constant")
                .is_some_and(f64::is_nan)
        );
        for exponent in [-600, 0, 600] {
            let scale = 2_f64.powi(exponent);
            let sample = [0.0, scale, 2.0 * scale, 3.0 * scale];
            assert_eq!(skewness(&sample).expect("symmetric"), 0.0);
            assert!((kurtosis(&sample).expect("scaled") + 1.2).abs() < 1e-13);
        }
    }

    #[test]
    fn gaussian_constant_and_model_support_are_preserved() {
        assert_eq!(
            parametric_var(&[-0.75, -0.75], 0.95, Some(2)).expect("point mass"),
            -1.5
        );
        assert!(parametric_var(&[0.01], 0.95, None).expect("short").is_nan());
    }

    #[test]
    fn cf_gate_is_global_and_allows_isolated_flat_points() {
        assert!(cf_value(-1.644853626951, 0.0, 10.0).is_err());
        let z = -1e-10;
        let expected = -3.3333333333333338e-31;
        let actual = cf_value(z, 0.0, 8.0).expect("valid flat point");
        assert!((actual / expected - 1.0).abs() < 1e-15);
        assert_eq!(cf_value(-2.0, 0.0, 0.0).expect("Gaussian identity"), -2.0);
        let mut sample = vec![-0.01; 80];
        sample.extend(vec![0.05; 20]);
        assert!(
            cornish_fisher_quantile(&sample, 0.95, None)
                .expect("valid request")
                .is_none()
        );
    }

    #[test]
    fn subnormal_joint_ratio_avoids_component_rounding() {
        let u = f64::from_bits(1);
        assert!(value_at_risk_validated(&[0.0, u], 0.75).is_err());
        assert_eq!(
            expected_shortfall_validated(&[0.0, u], 0.75).expect("zero ES"),
            0.0
        );
        assert_eq!(tail_ratio(&[0.0, u], 0.75).expect("joint ratio"), 3.0);
        assert_eq!(
            expected_shortfall_validated(&[u; 5], 0.6).expect("constant subnormal"),
            u
        );
    }

    #[test]
    fn joint_ratio_preserves_a_consequential_subnormal_midpoint_residual() {
        let tiny = f64::from_bits(1);
        let sample = [-0.3333333333333333, -tiny, 0.0, -1.0];
        assert_eq!(tail_ratio(&sample, 0.875).expect("exact joint ratio"), tiny);
    }

    #[test]
    fn skewness_preserves_small_centering_residuals() {
        let tiny = 1e-20;
        let actual = skewness(&[1.0, tiny, -1.0]).expect("terminal valid sample");
        assert!((actual + 3e-20).abs() < 3e-34);
    }

    #[test]
    fn moments_resolve_half_ulp_centers_at_a_large_offset() {
        let epsilon = f64::EPSILON;
        let sample = [1.0, 1.0 + epsilon, 1.0 + 2.0 * epsilon, 1.0 + 3.0 * epsilon];
        assert_eq!(skewness(&sample).expect("symmetric adjacent values"), 0.0);
        assert!((kurtosis(&sample).expect("adjacent values") + 1.2).abs() < 1e-13);
    }

    #[test]
    fn valid_cf_matches_the_selected_polynomial() {
        let sample = [-0.2, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        // R qnorm(.05), sample SD 0.09428090415820634, zero skew
        // and 4.5 unbiased excess kurtosis in the CF expansion.
        let expected = -0.14651632151044916;
        let actual = cornish_fisher_quantile(&sample, 0.95, None)
            .expect("valid request")
            .expect("valid global CF curve");
        assert!((actual - expected).abs() < 1e-14);
    }

    #[test]
    fn terminal_history_is_checked_before_tail_sorting() {
        assert!(validate_history(&[-1.0, 0.01]).is_err());
        assert!(validate_history(&[0.01, -1.0]).is_ok());
        assert!(value_at_risk_validated(&[0.01, -1.0], 0.95).is_ok());
        assert!(skewness(&[f64::INFINITY; 4]).is_err());
    }

    #[test]
    fn validated_tail_risk_matches_joint_estimator_across_lengths() {
        // NumPy linear loss quantiles and decimal fractional lower-tail means.
        // 1e-14 permits binary64 tail-probability rounding.
        for (len, confidence, expected_var, expected_es) in [
            (30, 0.9, -0.1182, -0.1395),
            (30, 0.95, -0.134775, -0.1465),
            (30, 0.99, -0.146955, -0.15),
            (600, 0.9, -0.12014999999999999, -0.13575),
            (600, 0.95, -0.135075, -0.14325),
            (600, 0.99, -0.14701499999999998, -0.14925),
            (1000, 0.9, -0.12014999999999999, -0.13575),
            (1000, 0.95, -0.135075, -0.14325),
            (1000, 0.99, -0.14701499999999998, -0.14925),
        ] {
            let sample: Vec<f64> = (0..len)
                .map(|i| ((i * 37 % 200) as f64 - 100.0) * 0.0015)
                .collect();
            let (joint_var, joint_es) = value_at_risk_and_es(&sample, confidence).unwrap();
            assert!((joint_var - expected_var).abs() < 1e-14);
            assert!((joint_es - expected_es).abs() < 1e-14);
            let actual_var = value_at_risk_validated(&sample, confidence).expect("validated VaR");
            let actual_es =
                expected_shortfall_validated(&sample, confidence).expect("validated ES");
            assert!(
                (actual_var - expected_var).abs() < 1e-14,
                "VaR mismatch at len={len}, conf={confidence}: {actual_var} vs {expected_var}"
            );
            assert!(
                (actual_es - expected_es).abs() < 1e-14,
                "ES mismatch at len={len}, conf={confidence}: {actual_es} vs {expected_es}"
            );
        }
    }

    #[test]
    fn historical_summary_covers_gains_neighbors_terminal_and_cancellation() {
        // Gain-only history retains positive signed VaR/ES.
        let gains = [0.01, 0.02, 0.03, 0.04, 0.05];
        let (v, e, r) = historical_tail_summary(&gains, 0.80).unwrap();
        assert_eq!((v, e), (0.018, 0.01));
        assert_eq!(r, 0.042 / 0.018);

        // Confidence neighbors around 0.95 stay distinct when mass crosses a boundary.
        let mut forty = vec![0.05; 38];
        forty.extend([-0.03, -0.02]);
        let (v40, e40, _) = historical_tail_summary(&forty, 0.95).unwrap();
        assert!((v40 - 0.0465).abs() < 1e-14, "v40={v40}");
        assert!((e40 - (-0.025)).abs() < 1e-14, "e40={e40}");

        let sample20: Vec<f64> = (0..20).map(|i| i as f64 * 0.01 - 0.1).collect();
        let (_, e_dn, _) = historical_tail_summary(&sample20, 0.95_f64.next_down()).unwrap();
        let (_, e_up, _) = historical_tail_summary(&sample20, 0.95_f64.next_up()).unwrap();
        assert_eq!(e_up, -0.1);
        assert!(e_up < e_dn);

        // Terminal -1.0 and extreme cancellation.
        let (vt, et, _) = historical_tail_summary(&[0.02, 0.04, -1.0], 0.90).unwrap();
        assert_eq!(et, -1.0);
        assert!(et <= vt);
        let cancel = [-0.5, 1.0e200, 1.0e200, 1.0e200];
        let (vc, ec, rc) = historical_tail_summary(&cancel, 0.75).unwrap();
        assert_eq!(vc, value_at_risk_validated(&cancel, 0.75).unwrap());
        assert_eq!(ec, expected_shortfall_validated(&cancel, 0.75).unwrap());
        assert_eq!(rc, tail_ratio(&cancel, 0.75).unwrap());
        let es_cancel = expected_shortfall_validated(
            &[-1.0e16, 1.0, 1.0e16, 2.0e16, 2.0e16, 2.0e16, 2.0e16, 2.0e16],
            0.625,
        )
        .unwrap();
        assert!(
            (es_cancel - 1.0 / 3.0).abs() < 1e-14,
            "es_cancel={es_cancel}"
        );
    }
}
