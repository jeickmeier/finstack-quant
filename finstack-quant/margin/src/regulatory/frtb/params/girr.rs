//! GIRR (General Interest Rate Risk) prescribed parameters.
//!
//! # Provenance
//!
//! | Item | Value |
//! |------|-------|
//! | Source document | Basel Committee on Banking Supervision, *Minimum capital requirements for market risk* (BCBS **d457**) |
//! | Publication date | 14 January 2019; corrected version published 25 February 2019 |
//! | Consolidated as | Basel Framework chapter **MAR21**, "Standardised approach: sensitivities-based method" |
//! | MAR21 version | Effective 1 January 2023 (implementation date revised 27 March 2020); text incorporates the FAQs published 5 July 2024 and 23 March 2026 |
//! | Paragraphs used | MAR21.42 (Table 1), MAR21.43, MAR21.45, MAR21.46 (Table 2), MAR21.47, MAR21.48, MAR21.49, MAR21.50, MAR21.92 (Table 13) |
//! | Primary sources verified | <https://www.bis.org/bcbs/publ/d457.pdf> and the BIS consolidated-framework PDF export <https://www.bis.org/baselframework/BaselFramework.pdf> |
//! | Last reviewed | 2026-08-20 |
//! | Review procedure | See `data/margin/README.md`, "FRTB parameter review" |
//!
//! Every numeric parameter in this module was checked line by line against
//! both primary sources on the review date and found identical in the two.
//! Cross-curve basis correlation (`99.90%`, MAR21.45/MAR21.47) is applied
//! directly in `delta.rs` across distinct `CurveId` curves within a currency.
//!
//! # Known deviations from MAR21
//!
//! These are recorded so the gap is visible in review; none has been silently
//! "fixed", because each one moves published capital numbers.
//!
//! - **Specified-currency relief not implemented** (MAR21.44). MAR21.44 lets
//!   the delta risk weights in [`GIRR_DELTA_RISK_WEIGHTS`] be divided by
//!   `sqrt(2)` for EUR, USD, GBP, AUD, JPY, SEK, CAD and the bank's own
//!   domestic reporting currency. This module exposes only the unrelieved
//!   weights, which is conservative (overstates capital for those currencies).
//! - **Curvature risk weight** (MAR21.99). GIRR curvature uses a parallel
//!   shift sized by the **highest prescribed delta risk weight in the bucket**
//!   (for GIRR, the 0.25-year weight, applied to every tenor at once). This
//!   module deliberately exposes no curvature risk-weight constant: the
//!   engine consumes caller-supplied, already-shocked `CVR+`/`CVR-` values.
//!   See the `regulatory::frtb` module docs for the input convention.

/// Prescribed Basel MAR21.42 Table 1 GIRR delta tenor vertex labels,
/// in ascending maturity order.
///
/// Every ordinary GIRR yield-curve delta vertex must match one of these
/// ten case-sensitive labels (`0.25Y` through `30Y`).
pub const GIRR_DELTA_TENORS: &[&str] = &[
    "0.25Y", "0.5Y", "1Y", "2Y", "3Y", "5Y", "10Y", "15Y", "20Y", "30Y",
];

/// Prescribed Basel MAR21.8(4) / MAR21.9–14 FRTB vega option-maturity and
/// underlying-tenor vertex labels, in ascending maturity order.
pub(crate) const FRTB_VEGA_TENORS: &[&str] = &["0.5Y", "1Y", "3Y", "5Y", "10Y"];

/// GIRR delta risk weights by tenor bucket (MAR21.42, Table 1).
///
/// Values are expressed in **percent of notional** (e.g. `1.7` means
/// `1.7%` = `170 bp`). They multiply a delta stated as P&L per 1
/// percentage-point yield shift — see
/// [`FrtbSensitivities::girr_delta`](crate::regulatory::frtb::FrtbSensitivities::girr_delta)
/// for the input-unit convention.
///
/// Tenor labels: 0.25Y, 0.5Y, 1Y, 2Y, 3Y, 5Y, 10Y, 15Y, 20Y, 30Y.
pub(crate) const GIRR_DELTA_RISK_WEIGHTS: &[(&str, f64)] = &[
    ("0.25Y", 1.7),
    ("0.5Y", 1.7),
    ("1Y", 1.6),
    ("2Y", 1.3),
    ("3Y", 1.2),
    ("5Y", 1.1),
    ("10Y", 1.1),
    ("15Y", 1.1),
    ("20Y", 1.1),
    ("30Y", 1.1),
];

/// GIRR inflation delta risk weight, percent of notional (MAR21.43).
pub(crate) const GIRR_INFLATION_RISK_WEIGHT: f64 = 1.6;

/// GIRR cross-currency basis risk weight, percent of notional (MAR21.43).
pub(crate) const GIRR_XCCY_BASIS_RISK_WEIGHT: f64 = 1.6;

/// GIRR vega risk weight after liquidity-horizon scaling (MAR21.92).
///
/// MAR21.92 footnote 24 sets
/// `RW_k = min(RW_sigma * sqrt(LH_risk class) / sqrt(10), 100%)` with
/// `RW_sigma = 55%`. MAR21.92 Table 13 gives GIRR a liquidity horizon of
/// **60 days**, so `0.55 * sqrt(60/10) = 0.55 * sqrt(6) = 1.3466`, which
/// binds at the 100% cap. Table 13 publishes the resulting **100%**
/// directly, so this constant is the published value and not a placeholder.
pub(crate) const GIRR_VEGA_RISK_WEIGHT: f64 = 1.00;

/// Decay parameter `theta` in the GIRR intra-bucket tenor correlation
/// (MAR21.46, Table 2 footnote 13).
pub(crate) const GIRR_TENOR_CORRELATION_THETA: f64 = 0.03;

/// Floor on the GIRR intra-bucket tenor correlation (MAR21.46, Table 2).
pub(crate) const GIRR_TENOR_CORRELATION_FLOOR: f64 = 0.40;

/// Inter-bucket (cross-currency) delta correlation for GIRR (MAR21.50).
pub(crate) const GIRR_INTER_BUCKET_CORRELATION: f64 = 0.50;

/// Correlation between a GIRR yield-curve tenor and inflation within the
/// same currency (MAR21.48).
pub(crate) const GIRR_INFLATION_CORRELATION: f64 = 0.40;

/// Correlation between a GIRR cross-currency basis factor and any other
/// GIRR factor (MAR21.49): 0% against yield-curve tenors, against the
/// inflation curve, and against another cross-currency basis curve.
pub(crate) const GIRR_XCCY_BASIS_CORRELATION: f64 = 0.0;

/// Compute the GIRR intra-bucket tenor correlation (MAR21.46, Table 2).
///
/// Table 2 is generated by the parametric formula in MAR21.46 footnote 13:
///
/// ```text
/// rho(T_k, T_l) = max( exp(-theta * |T_k - T_l| / min(T_k, T_l)), 40% )
/// ```
///
/// with `theta = 3%` ([`GIRR_TENOR_CORRELATION_THETA`]) and a 40% floor
/// ([`GIRR_TENOR_CORRELATION_FLOOR`]).
///
/// The denominator is verified against the worked example published in
/// footnote 13: 1Y against 5Y gives
/// `max(exp(-0.03 * 4 / 1), 0.40) = 0.886920...` = **88.69%**, which is the
/// value the footnote quotes. (A `max(T_k, T_l)` denominator would give
/// 97.63% and contradict the published example.) The example is pinned by
/// `girr_tenor_correlation_matches_mar21_46_footnote_13` in
/// `super::tests`.
///
/// # Arguments
///
/// * `tenor_k_years` - First GIRR risk-factor tenor, expressed as a positive
///   number of years.
/// * `tenor_l_years` - Second GIRR risk-factor tenor, expressed as a positive
///   number of years; equal tenors return correlation 1.0.
#[must_use]
pub(crate) fn girr_tenor_correlation(tenor_k_years: f64, tenor_l_years: f64) -> f64 {
    if !tenor_k_years.is_finite() || !tenor_l_years.is_finite() {
        return f64::NAN;
    }
    if (tenor_k_years - tenor_l_years).abs() < 1e-12 {
        return 1.0;
    }
    let min_tenor = crate::aggregation::min_or_nan(tenor_k_years, tenor_l_years);
    if min_tenor <= 0.0 {
        return GIRR_TENOR_CORRELATION_FLOOR;
    }
    let diff = (tenor_k_years - tenor_l_years).abs();
    let rho = (-GIRR_TENOR_CORRELATION_THETA * diff / min_tenor).exp();
    crate::aggregation::max_or_nan(rho, GIRR_TENOR_CORRELATION_FLOOR)
}

/// Convert a standard tenor label to years.
///
/// # Arguments
///
/// * `tenor` - Exact BCBS standard tenor label, such as `"0.25Y"` or `"10Y"`;
///   unsupported labels return `None`.
#[must_use]
pub(crate) fn tenor_to_years(tenor: &str) -> Option<f64> {
    match tenor {
        "0.25Y" => Some(0.25),
        "0.5Y" => Some(0.5),
        "1Y" => Some(1.0),
        "2Y" => Some(2.0),
        "3Y" => Some(3.0),
        "5Y" => Some(5.0),
        "10Y" => Some(10.0),
        "15Y" => Some(15.0),
        "20Y" => Some(20.0),
        "30Y" => Some(30.0),
        _ => None,
    }
}
