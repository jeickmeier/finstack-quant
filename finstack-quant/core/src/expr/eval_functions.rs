//! Checked, row-wise scalar function evaluation for the core expression DAG.

use super::{CompiledExpr, Function, eval::Operand};
use crate::math::elementary::{exp, log, log10, pow};

#[inline]
fn eval_err(node: u64, row: usize, message: String) -> crate::Error {
    crate::Error::ExpressionEvaluation { node, row, message }
}

#[inline]
fn nonfinite_fn_err(node: u64, func: Function, row: usize) -> crate::Error {
    eval_err(
        node,
        row,
        format!("{func} produced a nonfinite value from finite arguments"),
    )
}

impl CompiledExpr {
    /// Evaluate a unary elementwise function into `out`.
    ///
    /// Returns `Ok(true)` if `out` may contain `NaN`, or `Ok(false)` when guaranteed NaN-free.
    pub(super) fn eval_unary_fn_into(
        node: u64,
        func: Function,
        arg: Operand<'_>,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        let Operand::Slice { data, has_nan } = arg else {
            let Operand::Scalar(x) = arg else {
                return Err(eval_err(node, 0, format!("unsupported operand for {func}")));
            };
            if func == Function::IsMissing {
                out.fill(0.0);
                return Ok(false);
            }
            let value = match func {
                Function::Abs => x.abs(),
                Function::Sign => f64::from(x > 0.0) - f64::from(x < 0.0),
                Function::Floor => x.floor(),
                Function::Ceil => x.ceil(),
                Function::Ln => log(x),
                Function::Exp => exp(x),
                Function::Log10 => log10(x),
                Function::Sqrt => x.sqrt(),
                _ => {
                    return Err(eval_err(
                        node,
                        0,
                        format!("unsupported scalar function {func}"),
                    ));
                }
            };
            if !value.is_finite() {
                return Err(nonfinite_fn_err(node, func, 0));
            }
            out.fill(value);
            return Ok(false);
        };

        match func {
            Function::IsMissing => {
                if !has_nan {
                    out.fill(0.0);
                } else {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = f64::from(x.is_nan());
                    }
                }
                Ok(false)
            }
            Function::Abs => {
                if !has_nan {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = x.abs();
                    }
                } else {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = if x.is_nan() { f64::NAN } else { x.abs() };
                    }
                }
                Ok(has_nan)
            }
            Function::Sign => {
                if !has_nan {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = f64::from(x > 0.0) - f64::from(x < 0.0);
                    }
                } else {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = if x.is_nan() {
                            f64::NAN
                        } else {
                            f64::from(x > 0.0) - f64::from(x < 0.0)
                        };
                    }
                }
                Ok(has_nan)
            }
            Function::Floor => {
                if !has_nan {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = x.floor();
                    }
                } else {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = if x.is_nan() { f64::NAN } else { x.floor() };
                    }
                }
                Ok(has_nan)
            }
            Function::Ceil => {
                if !has_nan {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = x.ceil();
                    }
                } else {
                    for (o, &x) in out.iter_mut().zip(data) {
                        *o = if x.is_nan() { f64::NAN } else { x.ceil() };
                    }
                }
                Ok(has_nan)
            }
            Function::Sqrt => {
                if !has_nan {
                    let mut any_bad = false;
                    for (o, &x) in out.iter_mut().zip(data) {
                        let v = x.sqrt();
                        any_bad |= !v.is_finite();
                        *o = v;
                    }
                    if any_bad && let Some(row) = out.iter().position(|v| !v.is_finite()) {
                        return Err(nonfinite_fn_err(node, func, row));
                    }
                    Ok(false)
                } else {
                    let mut any_neg = false;
                    for (o, &x) in out.iter_mut().zip(data) {
                        any_neg |= x < 0.0;
                        let v = x.sqrt();
                        *o = if x.is_nan() { f64::NAN } else { v };
                    }
                    if any_neg && let Some(row) = data.iter().position(|&x| x < 0.0) {
                        return Err(nonfinite_fn_err(node, func, row));
                    }
                    Ok(true)
                }
            }
            Function::Ln => Self::eval_checked_unary(node, func, data, has_nan, out, log),
            Function::Exp => Self::eval_checked_unary(node, func, data, has_nan, out, exp),
            Function::Log10 => Self::eval_checked_unary(node, func, data, has_nan, out, log10),
            _ => Err(eval_err(
                node,
                0,
                format!("unsupported scalar function {func}"),
            )),
        }
    }

    #[inline]
    fn eval_checked_unary(
        node: u64,
        func: Function,
        data: &[f64],
        has_nan: bool,
        out: &mut [f64],
        f: impl Fn(f64) -> f64,
    ) -> crate::Result<bool> {
        if !has_nan {
            for (row, (o, &x)) in out.iter_mut().zip(data).enumerate() {
                let value = f(x);
                if !value.is_finite() {
                    return Err(nonfinite_fn_err(node, func, row));
                }
                *o = value;
            }
            Ok(false)
        } else {
            for (row, (o, &x)) in out.iter_mut().zip(data).enumerate() {
                if x.is_nan() {
                    *o = f64::NAN;
                    continue;
                }
                let value = f(x);
                if !value.is_finite() {
                    return Err(nonfinite_fn_err(node, func, row));
                }
                *o = value;
            }
            Ok(true)
        }
    }

    /// Evaluate `pow(base, exp)` into `out`, checking NaN before `powf` so `pow(NaN, 0.0) == NaN`.
    pub(super) fn eval_pow_into(
        node: u64,
        base: Operand<'_>,
        exp: Operand<'_>,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match (base, exp) {
            (Operand::Scalar(b), Operand::Scalar(e)) => {
                let value = pow(b, e);
                if !value.is_finite() {
                    return Err(nonfinite_fn_err(node, Function::Pow, 0));
                }
                out.fill(value);
                Ok(false)
            }
            (Operand::Slice { data: b, has_nan }, Operand::Scalar(e)) => {
                Self::eval_checked_unary(node, Function::Pow, b, has_nan, out, |x| pow(x, e))
            }
            (Operand::Scalar(b), Operand::Slice { data: e, has_nan }) => {
                Self::eval_checked_unary(node, Function::Pow, e, has_nan, out, |x| pow(b, x))
            }
            (
                Operand::Slice {
                    data: b,
                    has_nan: b_nan,
                },
                Operand::Slice {
                    data: e,
                    has_nan: e_nan,
                },
            ) => {
                let has_nan = b_nan || e_nan;
                if !has_nan {
                    for (row, ((o, &bv), &ev)) in out.iter_mut().zip(b).zip(e).enumerate() {
                        let value = pow(bv, ev);
                        if !value.is_finite() {
                            return Err(nonfinite_fn_err(node, Function::Pow, row));
                        }
                        *o = value;
                    }
                    Ok(false)
                } else {
                    for (row, ((o, &bv), &ev)) in out.iter_mut().zip(b).zip(e).enumerate() {
                        if bv.is_nan() || ev.is_nan() {
                            *o = f64::NAN;
                            continue;
                        }
                        let value = pow(bv, ev);
                        if !value.is_finite() {
                            return Err(nonfinite_fn_err(node, Function::Pow, row));
                        }
                        *o = value;
                    }
                    Ok(true)
                }
            }
        }
    }

    /// Evaluate `round(arg, digits)` into `out` using exact [`crate::math::round_half_away`].
    pub(super) fn eval_round_into(
        node: u64,
        arg: Operand<'_>,
        digits: i32,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match arg {
            Operand::Scalar(x) => {
                let value = crate::math::round_half_away(x, digits)
                    .map_err(|e| eval_err(node, 0, e.to_string()))?;
                if !value.is_finite() {
                    return Err(nonfinite_fn_err(node, Function::Round, 0));
                }
                out.fill(value);
                Ok(false)
            }
            Operand::Slice { data, has_nan } => {
                if !has_nan {
                    for (row, (o, &x)) in out.iter_mut().zip(data).enumerate() {
                        let value = crate::math::round_half_away(x, digits)
                            .map_err(|e| eval_err(node, row, e.to_string()))?;
                        if !value.is_finite() {
                            return Err(nonfinite_fn_err(node, Function::Round, row));
                        }
                        *o = value;
                    }
                    Ok(false)
                } else {
                    for (row, (o, &x)) in out.iter_mut().zip(data).enumerate() {
                        if x.is_nan() {
                            *o = f64::NAN;
                            continue;
                        }
                        let value = crate::math::round_half_away(x, digits)
                            .map_err(|e| eval_err(node, row, e.to_string()))?;
                        if !value.is_finite() {
                            return Err(nonfinite_fn_err(node, Function::Round, row));
                        }
                        *o = value;
                    }
                    Ok(true)
                }
            }
        }
    }

    /// Evaluate `clamp(arg, lo, hi)` into `out`, preserving `-0.0` and exact error strings.
    pub(super) fn eval_clamp_into(
        node: u64,
        arg: Operand<'_>,
        lo: Operand<'_>,
        hi: Operand<'_>,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match (arg, lo, hi) {
            (Operand::Slice { data, has_nan }, Operand::Scalar(l), Operand::Scalar(h)) => {
                if l <= h {
                    if !has_nan {
                        for (o, &x) in out.iter_mut().zip(data) {
                            *o = if x < l {
                                l
                            } else if x > h {
                                h
                            } else {
                                x
                            };
                        }
                        Ok(false)
                    } else {
                        for (o, &x) in out.iter_mut().zip(data) {
                            *o = if x.is_nan() {
                                f64::NAN
                            } else if x < l {
                                l
                            } else if x > h {
                                h
                            } else {
                                x
                            };
                        }
                        Ok(true)
                    }
                } else if !has_nan {
                    let _ = crate::math::clamp(data[0], l, h)
                        .map_err(|e| eval_err(node, 0, e.to_string()))?;
                    Ok(false)
                } else if let Some(row) = data.iter().position(|x| !x.is_nan()) {
                    let _ = crate::math::clamp(data[row], l, h)
                        .map_err(|e| eval_err(node, row, e.to_string()))?;
                    Ok(true)
                } else {
                    out.fill(f64::NAN);
                    Ok(true)
                }
            }
            (Operand::Scalar(x), Operand::Scalar(l), Operand::Scalar(h)) => {
                let value =
                    crate::math::clamp(x, l, h).map_err(|e| eval_err(node, 0, e.to_string()))?;
                if !value.is_finite() {
                    return Err(nonfinite_fn_err(node, Function::Clamp, 0));
                }
                out.fill(value);
                Ok(false)
            }
            _ => {
                let has_nan = arg.has_nan() || lo.has_nan() || hi.has_nan();
                if !has_nan {
                    for (row, o) in out.iter_mut().enumerate() {
                        let x = arg.get(row);
                        let l = lo.get(row);
                        let h = hi.get(row);
                        if l > h {
                            let _ = crate::math::clamp(x, l, h)
                                .map_err(|e| eval_err(node, row, e.to_string()))?;
                        }
                        *o = if x < l {
                            l
                        } else if x > h {
                            h
                        } else {
                            x
                        };
                    }
                    Ok(false)
                } else {
                    for (row, o) in out.iter_mut().enumerate() {
                        let x = arg.get(row);
                        let l = lo.get(row);
                        let h = hi.get(row);
                        if x.is_nan() || l.is_nan() || h.is_nan() {
                            *o = f64::NAN;
                            continue;
                        }
                        if l > h {
                            let _ = crate::math::clamp(x, l, h)
                                .map_err(|e| eval_err(node, row, e.to_string()))?;
                        }
                        *o = if x < l {
                            l
                        } else if x > h {
                            h
                        } else {
                            x
                        };
                    }
                    Ok(true)
                }
            }
        }
    }
}
