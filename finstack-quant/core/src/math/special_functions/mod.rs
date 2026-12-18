//! Special mathematical functions for financial computation.
//!
//! Checked evaluations of the error function, its inverses, positive-real
//! log-Gamma, normal probabilities and densities, Student-t distributions,
//! and upper tails for F and chi-squared tests.
//! Error-function, Gaussian CDF, and log-Gamma evaluations delegate to `libm`;
//! inverse error and normal quantiles use an owned Acklam rational seed with
//! Halley / log-asymptotic refinement; Student-t tails and inverse
//! probabilities use bounded incomplete-beta calculations and large-`df`
//! asymptotic expansions.
//!
//! # Use Cases
//!
//! - **Option pricing**: Black-Scholes formula requires Φ(d₁) and Φ(d₂)
//! - **Implied volatility**: Inverse CDF needed for smile calibration
//! - **Risk metrics**: VaR calculation uses Φ⁻¹(confidence level)
//! - **Copula models**: Credit correlation and CDO tranching
//!
//! # Examples
//!
//! ## Basic usage
//!
//! ```
//! use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf, standard_normal_inv_cdf};
//!
//! // Standard normal CDF at zero should be 0.5
//! assert!((norm_cdf(0.0).expect("valid variate") - 0.5).abs() < 1e-6);
//!
//! // PDF at zero is 1/√(2π)
//! let expected = 1.0 / (2.0 * std::f64::consts::PI).sqrt();
//! assert!((norm_pdf(0.0).expect("valid variate") - expected).abs() < 1e-6);
//!
//! // Round-trip test for inverse CDF
//! let x = standard_normal_inv_cdf(0.84).expect("valid probability");
//! let p_back = norm_cdf(x).expect("valid variate");
//! assert!((p_back - 0.84).abs() < 1e-3);
//! ```
//!
//! ## Black-Scholes option pricing
//!
//! ```
//! use finstack_quant_core::math::special_functions::norm_cdf;
//!
//! // Simplified Black-Scholes call price
//! fn black_scholes_call(s: f64, k: f64, r: f64, vol: f64, t: f64) -> f64 {
//!     let d1 = ((s / k).ln() + (r + 0.5 * vol * vol) * t) / (vol * t.sqrt());
//!     let d2 = d1 - vol * t.sqrt();
//!
//!     s * norm_cdf(d1).expect("valid variate") - k * (-r * t).exp() * norm_cdf(d2).expect("valid variate")
//! }
//!
//! let call_price = black_scholes_call(100.0, 100.0, 0.05, 0.2, 1.0);
//! assert!(call_price > 0.0);
//! ```
//!
//! # References
//!
//! - **Error Function and Log-Gamma**:
//!   - `libm` (IEEE-754 / fdlibm `erf`, `erfc`, `lgamma`).
//!   - Abramowitz, M., & Stegun, I. A. (1964). *Handbook of Mathematical Functions*.
//!     National Bureau of Standards.
//!
//! - **Normal Distribution**:
//!   - Johnson, N. L., Kotz, S., & Balakrishnan, N. (1995). *Continuous Univariate
//!     Distributions, Volume 1* (2nd ed.). Wiley. Chapter 13. `docs/REFERENCES.md#press-numerical-recipes`
//!
//! - **Inverse Error Function & Inverse Normal CDF**:
//!   - Acklam, P. J. (2000). *An algorithm for computing the inverse normal
//!     cumulative distribution function*, refined by one Halley iteration against
//!     `libm::erf` / `libm::erfc` (and asymptotic log-`erfcx` refinement below
//!     `1e-290`), achieving `<= 2 ULP` across the full `f64` domain.

mod beta;
mod logistic;
mod normal;
mod student_t;
mod survival;

pub use beta::beta_quantile;
pub use logistic::{log_logistic, logistic, logistic_derivative, logistic_tails, softplus};
pub use normal::{
    erf, erf_inv, erfc_inv, ln_gamma, log_norm_cdf, norm_cdf, norm_cdf_with_params, norm_pdf,
    norm_pdf_with_params, standard_normal_inv_cdf,
};
#[doc(hidden)]
pub use normal::{norm_cdf_unchecked, norm_pdf_unchecked};
pub use student_t::{
    student_t_cdf, student_t_inv_cdf, student_t_log_normalizer, student_t_log_pdf,
    student_t_unit_variance_abs_moment, student_t_unit_variance_log_normalizer,
    student_t_unit_variance_log_pdf,
};
pub use survival::{chi_squared_survival, f_survival};

#[cfg(test)]
mod tests;
