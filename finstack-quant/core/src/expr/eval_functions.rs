//! Checked scalar functions for the core expression DAG.

use super::Function;
use crate::math::elementary::{exp, log, log10, pow};
use crate::math::{clamp, round_half_away};

/// Apply `function` to one row of arguments, or describe why it failed.
///
/// Unused trailing arguments are zero. A missing (NaN) argument gives a missing
/// result before any domain check, so `pow(missing, 0)` is missing.
pub(super) fn call(function: Function, [x, y, z]: [f64; 3]) -> Result<f64, String> {
    if function == Function::IsMissing {
        return Ok(f64::from(x.is_nan()));
    }
    if x.is_nan() || y.is_nan() || z.is_nan() {
        return Ok(f64::NAN);
    }
    let value = match function {
        Function::Abs => x.abs(),
        Function::Sign => f64::from(x > 0.0) - f64::from(x < 0.0),
        Function::Floor => x.floor(),
        Function::Ceil => x.ceil(),
        Function::Ln => log(x),
        Function::Exp => exp(x),
        Function::Log10 => log10(x),
        Function::Sqrt => x.sqrt(),
        Function::Pow => pow(x, y),
        // Compilation admits only a literal integer in the `i32` range as digits.
        Function::Round => round_half_away(x, y as i32).map_err(|error| error.to_string())?,
        Function::Clamp => clamp(x, y, z).map_err(|error| error.to_string())?,
        _ => return Err(format!("unsupported scalar function {function}")),
    };
    if !value.is_finite() {
        return Err(format!(
            "{function} produced a nonfinite value from finite arguments"
        ));
    }
    Ok(value)
}
