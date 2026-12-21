//! Standard risk-bucket grid and the bucket/key-rate label helpers used by
//! DV01, CS01 and key-rate sensitivities.

/// Standard risk bucket grid in years used for IR DV01 and credit CS01.
pub const STANDARD_BUCKETS_YEARS: [f64; 11] =
    [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0, 20.0, 30.0];

/// Standard bucket labels corresponding to [`STANDARD_BUCKETS_YEARS`].
pub const STANDARD_BUCKET_LABELS: [&str; 11] = [
    "3m", "6m", "1y", "2y", "3y", "5y", "7y", "10y", "15y", "20y", "30y",
];

/// Format a bucket time (in years) as a human-readable label.
///
/// For standard buckets (0.25, 0.5, 1, 2, 3, 5, 7, 10, 15, 20, 30 years),
/// returns the canonical label ("3m", "6m", "1y", etc.).
/// Any other tenor is rounded to whole months and written as "{N}y" when
/// that is a whole number of years, otherwise as "{N}m".
///
/// # Arguments
///
/// * `years` - Non-negative bucket tenor in years; canonical grid tenors use
///   stable labels and other tenors are rounded to whole months, written in
///   years when the month count is a multiple of twelve.
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_core::metrics::format_bucket_label;
///
/// assert_eq!(format_bucket_label(0.25), "3m");
/// assert_eq!(format_bucket_label(1.0), "1y");
/// assert_eq!(format_bucket_label(10.0), "10y");
/// assert_eq!(format_bucket_label(0.75), "9m"); // non-standard
/// assert_eq!(format_bucket_label(2.99), "3y"); // rounds to 36 months
/// ```
///
/// Returns `Cow<'static, str>` to avoid allocation for the 11 standard
/// buckets (the common case in DV01/CS01 loops).
#[inline]
pub fn format_bucket_label(years: f64) -> std::borrow::Cow<'static, str> {
    for (i, &bucket_time) in STANDARD_BUCKETS_YEARS.iter().enumerate() {
        if (years - bucket_time).abs() < 0.01 {
            return std::borrow::Cow::Borrowed(STANDARD_BUCKET_LABELS[i]);
        }
    }

    // One rule for every other tenor: round to whole months, and name a
    // whole number of years in years, so 2.99 years reads `3y`, not `36m`.
    let months = (years * 12.0).round();
    let s = if months >= 12.0 && months % 12.0 == 0.0 {
        format!("{:.0}y", months / 12.0)
    } else {
        format!("{months:.0}m")
    };
    std::borrow::Cow::Owned(s)
}

/// Format a key-rate coordinate without rounding away its year fraction.
///
/// # Arguments
///
/// * `years` - Nonnegative finite bucket time in years. Standard coordinates
///   use their usual month/year names; other coordinates retain their exact
///   decimal year fraction.
pub fn format_key_rate_label(years: f64) -> String {
    let label = format_bucket_label(years);
    if parse_key_rate_label(&label).ok() == Some(years) {
        label.into_owned()
    } else {
        format!("{years}y")
    }
}

/// Recover the year coordinate from a key-rate sensitivity bucket label.
///
/// # Arguments
///
/// * `label` - Bucket label emitted by [`format_key_rate_label`], using years
///   (`"1.4y"`) or a standard month coordinate (`"3m"`).
///
/// # Errors
///
/// Returns a validation error for an unsupported unit, negative or non-finite
/// coordinate, or an invalid numeric value.
pub fn parse_key_rate_label(label: &str) -> finstack_quant_core::Result<f64> {
    let years = if let Some(value) = label.strip_suffix('y') {
        value.parse::<f64>().ok()
    } else if let Some(value) = label.strip_suffix('m') {
        value.parse::<f64>().ok().map(|months| months / 12.0)
    } else {
        None
    };
    years
        .filter(|years| years.is_finite() && *years >= 0.0)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "invalid sensitivity bucket label '{label}'"
            ))
        })
}

/// Validate that a key-rate bucket grid is strictly increasing.
///
/// Shared by bucketed DV01, CS01, historical key-rate replay, and the
/// sensitivities config loader: unsorted or duplicate tenors would silently
/// shock a coordinate twice and double-count bucketed sensitivities.
///
/// # Arguments
///
/// * `buckets` - Bucket coordinates (in years) to check for strict ascending order.
pub fn validate_buckets_strictly_increasing(buckets: &[f64]) -> finstack_quant_core::Result<()> {
    for win in buckets.windows(2) {
        if win[1].partial_cmp(&win[0]) != Some(std::cmp::Ordering::Greater) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "key-rate buckets must be strictly increasing, got {:?} \
                 (offending pair: {} -> {})",
                buckets, win[0], win[1]
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_buckets_strictly_increasing;

    #[test]
    fn validate_buckets_rejects_unsorted_and_duplicate_grids() {
        validate_buckets_strictly_increasing(&[0.25, 0.5, 1.0, 5.0])
            .expect("sorted grid must validate");
        validate_buckets_strictly_increasing(&[]).expect("empty grid is vacuously valid");
        validate_buckets_strictly_increasing(&[1.0]).expect("single-element grid is valid");

        let dup = validate_buckets_strictly_increasing(&[0.25, 1.0, 1.0, 5.0])
            .expect_err("duplicate tenor must error");
        assert!(
            matches!(dup, finstack_quant_core::Error::Validation(_)),
            "duplicate tenor must surface as Validation, got {dup:?}"
        );

        let unsorted = validate_buckets_strictly_increasing(&[0.25, 5.0, 1.0])
            .expect_err("unsorted grid must error");
        assert!(
            matches!(unsorted, finstack_quant_core::Error::Validation(_)),
            "unsorted grid must surface as Validation, got {unsorted:?}"
        );
    }
}
