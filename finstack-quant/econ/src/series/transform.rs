//! McCracken–Ng stationarity transformations for a single numeric series.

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
/// Code 1 returns levels; 2 first differences; 3 second differences; 4 natural
/// logarithms; 5 first log differences; 6 second log differences; and 7 first
/// differences of percent changes. Codes 2 and 5 drop one leading value;
/// codes 3, 6, and 7 drop two. Codes 4–7 require strictly positive input
/// levels. Results preserve input chronology.
///
/// # Arguments
///
/// * `values` - Finite input levels in chronological order; codes 4–7 require
///   strictly positive values.
/// * `code` - FRED stationarity transformation code from 1 through 7.
///
/// # Returns
///
/// The transformed series after dropping the leading values required by the code.
///
/// # Errors
///
/// Returns [`Error::Validation`] for an invalid code, non-finite input or result,
/// non-positive logarithmic input, or too few observations.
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
/// Codes 1 and 4 need no anchors; code 4 exponentiates the log values. Codes
/// 2 and 5 need one original level anchor. Codes 3, 6, and 7 need two
/// chronological original levels to initialize the second-order recursion.
/// Codes 5–7 require positive anchors.
///
/// # Arguments
///
/// * `values` - Finite transformed observations in chronological order.
/// * `code` - FRED stationarity transformation code from 1 through 7.
/// * `anchors` - Exact number of original pre-sample levels required by the
///   code: zero for 1 and 4, one for 2 and 5, two for 3, 6, and 7.
///
/// # Returns
///
/// Reconstructed levels corresponding to the transformed observations.
///
/// # Errors
///
/// Returns [`Error::Validation`] for an invalid code, non-finite input or result,
/// incorrect anchor count, or non-positive anchors or reconstructed levels
/// for codes 5–7. Code 4 also rejects exponentiation that underflows to zero.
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
