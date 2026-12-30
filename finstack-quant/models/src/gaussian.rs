//! Normal evaluation for scalar model kernels whose specified failure value is NaN.
//! Fallible pricing and calibration paths use the checked core functions directly.

use finstack_quant_core::math::special_functions;

#[inline]
pub(crate) fn norm_cdf_or_nan(x: f64) -> f64 {
    special_functions::norm_cdf(x).unwrap_or(f64::NAN)
}

#[inline]
pub(crate) fn norm_pdf_or_nan(x: f64) -> f64 {
    special_functions::norm_pdf(x).unwrap_or(f64::NAN)
}

#[inline]
pub(crate) fn log_norm_cdf_or_nan(x: f64) -> f64 {
    special_functions::log_norm_cdf(x).unwrap_or(f64::NAN)
}
