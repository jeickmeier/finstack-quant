//! Exact containment of independently registered real-value enclosures.

use num_rational::BigRational;
use num_traits::Signed;

fn encloses(
    center: f64,
    radius: f64,
    epsilon_relative: Option<bool>,
    lower: &str,
    upper: &str,
) -> bool {
    let (Some(center), Some(mut radius), Ok(lower), Ok(upper)) = (
        BigRational::from_float(center),
        BigRational::from_float(radius),
        lower.parse::<BigRational>(),
        upper.parse::<BigRational>(),
    ) else {
        return false;
    };
    if radius.is_negative() || lower > upper {
        return false;
    }

    if let Some(relative) = epsilon_relative {
        // Binary64 epsilon is exactly 2^-52. Form the radius without an
        // intermediate binary64 multiplication, even at the range limits.
        radius /= BigRational::from_integer((1_u64 << 52).into());
        if relative {
            radius *= center.abs();
        }
    }
    &center - &radius <= lower && upper <= center + radius
}

/// Check that a reported absolute error bound covers both exact reference endpoints.
/// Invalid, nonfinite or reversed intervals fail the comparison.
///
/// # Arguments
///
/// * `center` - Finite production estimate in the reference's units.
/// * `radius` - Finite, nonnegative absolute error bound reported for this estimate.
/// * `lower` - Inclusive lower reference endpoint as a decimal integer or integer fraction.
/// * `upper` - Inclusive upper reference endpoint in the same format and units.
#[must_use]
pub fn contains(center: f64, radius: f64, lower: &str, upper: &str) -> bool {
    encloses(center, radius, None, lower, upper)
}

/// Check an error bound expressed in binary64 epsilon units against both exact
/// reference endpoints. Invalid, nonfinite or reversed intervals fail the comparison.
///
/// # Arguments
///
/// * `center` - Finite production estimate in the reference's units.
/// * `coefficient` - Finite, nonnegative multiple of binary64 epsilon reported for the estimate.
/// * `relative` - Scale the bound by the magnitude of `center` when true, otherwise use an absolute bound.
/// * `lower` - Inclusive lower reference endpoint as a decimal integer or integer fraction.
/// * `upper` - Inclusive upper reference endpoint in the same format and units.
#[must_use]
pub fn contains_eps(
    center: f64,
    coefficient: f64,
    relative: bool,
    lower: &str,
    upper: &str,
) -> bool {
    encloses(center, coefficient, Some(relative), lower, upper)
}
