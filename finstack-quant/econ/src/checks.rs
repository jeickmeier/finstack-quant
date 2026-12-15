//! Shared limits, column-name validation and confidence-level checks.

use finstack_quant_core::{
    Error, Result,
    math::{MAX_WORKSPACE_BYTES, special_functions::standard_normal_inv_cdf},
};
use std::collections::BTreeSet;

pub(crate) fn check_workspace(elements: usize) -> Result<()> {
    if elements > MAX_WORKSPACE_BYTES / size_of::<f64>() {
        return Err(Error::Validation(format!(
            "econometric workspace exceeds {MAX_WORKSPACE_BYTES} bytes"
        )));
    }
    Ok(())
}

pub(crate) fn check_level(level: f64) -> Result<()> {
    if !(level > 0.0 && level < 1.0 && (1.0 - level) * 0.5 < 0.5) {
        return Err(Error::Validation(
            "confidence level must be strictly between zero and one and distinguishable from zero"
                .into(),
        ));
    }
    Ok(())
}

pub(crate) fn normal_critical(level: f64) -> Result<f64> {
    check_level(level)?;
    Ok(-standard_normal_inv_cdf((1.0 - level) * 0.5)?)
}

pub(crate) fn check_names(names: &[String], intercept: bool) -> Result<()> {
    let mut unique = BTreeSet::new();
    if intercept {
        unique.insert("intercept");
    }
    for name in names {
        if name.trim().is_empty() || !unique.insert(name.as_str()) {
            return Err(Error::Validation(format!(
                "coefficient names must be nonempty and unique, including any intercept (got {name:?})"
            )));
        }
    }
    Ok(())
}
