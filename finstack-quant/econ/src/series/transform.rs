//! McCracken–Ng stationarity transformations for a single numeric series.
//! Differencing shortens the time axis. Inversion uses saved input levels
//! immediately preceding the first returned date to restore its scale.

use finstack_quant_core::math::elementary;
use finstack_quant_core::math::{
    proportional_change, scale_mul_exp, scale_mul_one_plus, stable_log_cross_ratio,
    stable_positive_log_ratio, stable_second_growth_diff, summation::NeumaierAccumulator,
};
use finstack_quant_core::{Error, Result};

fn validate_code(code: u8) -> Result<()> {
    if (1..=7).contains(&code) {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "transform code must be in 1..=7 (got {code})"
        )))
    }
}

fn validate_finite(values: &[f64], name: &str) -> Result<()> {
    if let Some((index, value)) = values
        .iter()
        .enumerate()
        .find(|(_, value)| !value.is_finite())
    {
        return Err(Error::Validation(format!(
            "{name}[{index}] must be finite (got {value})"
        )));
    }
    Ok(())
}

fn validate_positive(values: &[f64], name: &str) -> Result<()> {
    if let Some((index, value)) = values.iter().enumerate().find(|(_, value)| **value <= 0.0) {
        return Err(Error::Validation(format!(
            "{name}[{index}] must be strictly positive for transform codes 4–7 (got {value})"
        )));
    }
    Ok(())
}

fn validate_output(values: Vec<f64>, name: &str) -> Result<Vec<f64>> {
    validate_finite(&values, name)?;
    Ok(values)
}

/// Apply one of the seven McCracken–Ng FRED stationarity transformations.
///
/// Codes 1 through 3 return levels, first differences and second differences.
/// Codes 4 through 6 apply those operations to natural logarithms.
/// Code 7 returns the change in **decimal growth**,
/// `(x[t] / x[t-1] - 1) - (x[t-1] / x[t-2] - 1)`, with no factor of 100.
/// An increase from 25% to 50% growth therefore gives 0.25.
/// Codes 4–7 require strictly positive input levels.
///
/// # Arguments
///
/// * `values` - Finite original levels from oldest to newest. Codes 4–7 require
///   positive levels. Provide at least one observation for codes 1 and 4, two for 2
///   and 5, and three for 3, 6 and 7.
/// * `code` - FRED transformation applied to adjacent rows. Codes 1–3 retain levels
///   or take one or two differences, respectively. Codes 4–6 do the same on natural
///   logs. Code 7 differences consecutive decimal growth rates.
///
/// # Returns
///
/// Values in input order. Codes 1 and 4 retain all dates, codes 2 and 5
/// drop the first date and codes 3, 6 and 7 drop the first two. Save those
/// leading levels as anchors for [`crate::inverse_transform()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::transform;
///
/// let changes = transform(&[8., 10., 15.], 7)?;
/// assert_eq!(changes, [0.25]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns [`Error::Validation`] for an invalid code, non-finite input or result,
/// non-positive input for codes 4–7, or too few observations.
///
/// # References
///
/// - McCracken and Ng (2016),
///   [FRED-MD: A Monthly Database for Macroeconomic Research](https://doi.org/10.1080/07350015.2015.1086655).
///   The appendix defines the forward transformation codes.
pub fn transform(values: &[f64], code: u8) -> Result<Vec<f64>> {
    validate_code(code)?;
    crate::check_workspace(values.len())?;
    validate_finite(values, "values")?;
    if code >= 4 {
        validate_positive(values, "values")?;
    }

    let lost = match code {
        1 | 4 => 0,
        2 | 5 => 1,
        _ => 2,
    };
    if values.len() <= lost {
        return Err(Error::Validation(format!(
            "transform code {code} requires more than {lost} input observations"
        )));
    }

    let transformed = match code {
        1 => values.to_vec(),
        2 => values.windows(2).map(|pair| pair[1] - pair[0]).collect(),
        3 => values
            .windows(3)
            .map(|triple| (triple[2] - triple[1]) - (triple[1] - triple[0]))
            .collect(),
        4 => values.iter().map(|value| elementary::log(*value)).collect(),
        5 => values
            .windows(2)
            .map(|pair| stable_positive_log_ratio(pair[1], pair[0]))
            .collect::<Result<Vec<_>>>()?,
        6 => values
            .windows(3)
            .map(|triple| stable_log_cross_ratio(triple[2], triple[0], triple[1], triple[1]))
            .collect::<Result<Vec<_>>>()?,
        7 => values
            .windows(3)
            .map(|triple| stable_second_growth_diff(triple[0], triple[1], triple[2]))
            .collect::<Result<Vec<_>>>()?,
        _ => return Err(Error::Validation("invalid transform code".into())),
    };
    validate_output(transformed, "transformed values")
}

/// Recursively invert one of the seven McCracken–Ng stationarity transforms.
///
/// Code 1 returns the input unchanged. Code 4 exponentiates natural logarithms.
/// Differenced series are integrated from the supplied original levels.
///
/// For code 7 supply the two positive levels lost by [`crate::transform()`]
/// and changes in decimal growth
/// `(x[t] / x[t-1] - 1) - (x[t-1] / x[t-2] - 1)`.
/// Each value adds to the preceding decimal growth rate. No division by
/// 100 takes place. Each resulting gross growth factor must be positive.
///
/// # Arguments
///
/// * `values` - Finite transformed observations or forecasts in chronological order.
///   Use natural log units for codes 4–6 and changes in decimal growth for code 7.
///   Each row advances the reconstruction by one period.
/// * `code` - The same FRED code from 1 through 7 used by [`crate::transform()`]. It
///   determines how to integrate differences, undo logs or compound growth and how
///   many anchors to supply.
/// * `anchors` - Finite original levels immediately preceding the first
///   reconstructed date, oldest first. Pass an empty slice for codes 1 and 4, one
///   level for 2 and 5, and two for 3, 6 and 7. Anchors for codes 5–7 must be
///   positive.
///
/// # Returns
///
/// One reconstructed level per transformed observation, excluding the anchors.
/// For forecasts the anchors are the final observed levels in time order.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::inverse_transform;
///
/// let levels = inverse_transform(&[0.25], 7, &[8., 10.])?;
/// assert_eq!(levels, [15.]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns [`Error::Validation`] for an invalid code, non-finite input or result,
/// incorrect anchor count, or non-positive anchors or reconstructed levels
/// for codes 5–7. Code 4 also rejects exponentiation that underflows to zero.
///
/// # References
///
/// - McCracken and Ng (2016),
///   [FRED-MD: A Monthly Database for Macroeconomic Research](https://doi.org/10.1080/07350015.2015.1086655).
///   The appendix defines the forward transformation codes.
pub fn inverse_transform(values: &[f64], code: u8, anchors: &[f64]) -> Result<Vec<f64>> {
    validate_code(code)?;
    crate::check_workspace(values.len())?;
    validate_finite(values, "values")?;

    let required_anchors = match code {
        1 | 4 => 0,
        2 | 5 => 1,
        _ => 2,
    };
    if anchors.len() != required_anchors {
        return Err(Error::Validation(format!(
            "inverse transform code {code} requires exactly {required_anchors} anchors (got {})",
            anchors.len()
        )));
    }
    validate_finite(anchors, "anchors")?;
    if code >= 5 {
        validate_positive(anchors, "anchors")?;
    }
    if code == 1 {
        return Ok(values.to_vec());
    }
    if code == 4 {
        let levels = validate_output(
            values.iter().map(|value| elementary::exp(*value)).collect(),
            "inverse values",
        )?;
        validate_positive(&levels, "inverse values")?;
        return Ok(levels);
    }

    let mut levels = Vec::with_capacity(values.len());
    match code {
        2 => {
            let mut previous = anchors[0];
            for &difference in values {
                let next = previous + difference;
                levels.push(next);
                previous = next;
            }
        }
        3 => {
            let mut previous_level = anchors[1];
            let mut previous_difference = anchors[1] - anchors[0];
            for &second_difference in values {
                let difference = previous_difference + second_difference;
                let next = previous_level + difference;
                levels.push(next);
                previous_level = next;
                previous_difference = difference;
            }
        }
        5 => {
            let anchor = anchors[0];
            let mut log_acc = NeumaierAccumulator::new();
            for &log_difference in values {
                log_acc.add(log_difference)?;
                levels.push(scale_mul_exp(anchor, log_acc.get_total()?)?);
            }
        }
        6 => {
            let anchor = anchors[1];
            let mut diff_acc = NeumaierAccumulator::new();
            diff_acc.add(stable_positive_log_ratio(anchors[1], anchors[0])?)?;
            let mut log_acc = NeumaierAccumulator::new();
            for &second_difference in values {
                diff_acc.add(second_difference)?;
                log_acc.add(diff_acc.get_total()?)?;
                levels.push(scale_mul_exp(anchor, log_acc.get_total()?)?);
            }
        }
        7 => {
            let mut previous_level = anchors[1];
            let mut growth_acc = NeumaierAccumulator::new();
            growth_acc.add(proportional_change(anchors[0], anchors[1])?)?;
            for &growth_difference in values {
                growth_acc.add(growth_difference)?;
                let next = scale_mul_one_plus(previous_level, growth_acc.get_total()?)?;
                levels.push(next);
                previous_level = next;
            }
        }
        _ => return Err(Error::Validation("invalid inverse transform code".into())),
    }
    let levels = validate_output(levels, "inverse values")?;
    if code >= 5 {
        validate_positive(&levels, "inverse values")?;
    }
    Ok(levels)
}
