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
    if values.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{name} must hold at least one value"
        )));
    }
    // Keep the common path vectorizable. Only locate an index for invalid input.
    let in_range = |value: &f64| (0.0..=1.0).contains(value);
    let (chunks, tail) = values.as_chunks::<4>();
    let mut valid = true;
    for [a, b, c, d] in chunks {
        valid &= in_range(a) & in_range(b) & in_range(c) & in_range(d);
    }
    for value in tail {
        valid &= in_range(value);
    }
    if !valid && let Some((index, value)) = values.iter().enumerate().find(|(_, v)| !in_range(v)) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{name}[{index}] ({value}) must be a decimal in [0, 1]"
        )));
    }
    Ok(())
}
