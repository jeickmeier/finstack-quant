//! Per-month rate-vector indexing and unit-interval validation helpers.

/// Read a validated nonempty curve at a positive seasoning month, holding the last rate.
pub(super) fn vector_at(values: &[f64], seasoning_months: u32) -> f64 {
    values[(seasoning_months as usize).min(values.len()) - 1]
}

/// Check that the curve has at least one entry and all rates are in `[0, 1]`.
///
/// # Errors
///
/// Returns `Error::Validation` naming `name[index]` for the first offending entry.
pub(super) fn check_unit_vector(values: &[f64], name: &str) -> finstack_quant_core::Result<()> {
    if values.is_empty() || u32::try_from(values.len()).is_err() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{name} must hold 1..=u32::MAX values"
        )));
    }
    for (index, value) in values.iter().enumerate() {
        if !(0.0..=1.0).contains(value) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{name}[{index}] ({value}) must be a decimal in [0, 1]"
            )));
        }
    }
    Ok(())
}
