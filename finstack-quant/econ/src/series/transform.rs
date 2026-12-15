//! McCracken–Ng stationarity transformations for a single numeric series.

use finstack_quant_core::{Error, Result};

// A power-of-two rescaling bounds lag products without introducing
// artificial variation into constant changes. Callers check finiteness.
pub(crate) fn scaled_levels(y: &[f64]) -> Result<(Vec<f64>, f64)> {
    let largest = y.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let exponent = (largest.log2() as i32).clamp(f64::MIN_EXP - 1, f64::MAX_EXP - 1);
    let scale = 2.0_f64.powi(exponent);
    let scaled: Vec<_> = y.iter().map(|v| v / scale).collect();
    if scaled.iter().zip(y).any(|(v, raw)| v * scale != *raw) {
        return Err(Error::Internal(
            "Scaling lost information in the level series".into(),
        ));
    }
    Ok((scaled, scale))
}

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
            .map(|triple| triple[2] - 2.0 * triple[1] + triple[0])
            .collect(),
        4 => values.iter().map(|value| value.ln()).collect(),
        5 => values
            .windows(2)
            .map(|pair| pair[1].ln() - pair[0].ln())
            .collect(),
        6 => values
            .windows(3)
            .map(|triple| triple[2].ln() - 2.0 * triple[1].ln() + triple[0].ln())
            .collect(),
        7 => values
            .windows(3)
            .map(|triple| (triple[2] / triple[1] - 1.0) - (triple[1] / triple[0] - 1.0))
            .collect(),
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
            values.iter().map(|value| value.exp()).collect(),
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
            let mut previous_log = anchors[0].ln();
            for &log_difference in values {
                let next_log = previous_log + log_difference;
                levels.push(next_log.exp());
                previous_log = next_log;
            }
        }
        6 => {
            let mut previous_log = anchors[1].ln();
            let mut previous_difference = anchors[1].ln() - anchors[0].ln();
            for &second_difference in values {
                let difference = previous_difference + second_difference;
                let next_log = previous_log + difference;
                levels.push(next_log.exp());
                previous_log = next_log;
                previous_difference = difference;
            }
        }
        7 => {
            let mut previous_level = anchors[1];
            let mut previous_growth = anchors[1] / anchors[0] - 1.0;
            for &growth_difference in values {
                let growth = previous_growth + growth_difference;
                let next = previous_level * (1.0 + growth);
                levels.push(next);
                previous_level = next;
                previous_growth = growth;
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
