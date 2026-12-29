//! Curve admission and normalization for dated valuation-adjustment grids.
//!
//! Curve currency compatibility is enforced strictly whenever structured
//! currency metadata is carried on the curve (`DiscountCurve::rate_calibration()`,
//! `HazardCurve::currency()`, and `HazardCurve::hazard_calibration()`).
//! Identifier-prefix guessing is intentionally omitted in line with accepted
//! core-market ADRs (`core-market/discount-evaluation.md`, `rate-shocks.md`,
//! `hazard-quotes-and-risk.md`).

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};

fn validate_dated_grid(origin: Date, dates: &[Date]) -> finstack_quant_core::Result<()> {
    if dates.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "XVA curve sampling requires a non-empty date grid".into(),
        ));
    }
    if let Some(&before) = dates.iter().find(|&&d| d < origin) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA observation date {before} precedes the valuation cut {origin}"
        )));
    }
    Ok(())
}

pub(super) fn discount_factors(
    origin: Date,
    currency: Currency,
    dates: &[Date],
    curve: &DiscountCurve,
) -> finstack_quant_core::Result<Vec<f64>> {
    validate_dated_grid(origin, dates)?;
    if curve.base_date() > origin {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA discount curve '{}' base date ({}) begins after the valuation cut ({origin})",
            curve.id(),
            curve.base_date()
        )));
    }
    if let Some(recipe) = curve.rate_calibration()
        && recipe.currency != currency
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA discount curve '{}' currency ({}) does not match profile currency ({currency})",
            curve.id(),
            recipe.currency
        )));
    }
    let anchor = curve.df_on_date(origin)?;
    if !anchor.is_finite() || anchor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "XVA discount factor at the valuation cut must be finite and positive".into(),
        ));
    }
    dates
        .iter()
        .map(|&date| {
            let factor = curve.df_on_date(date)? / anchor;
            if !factor.is_finite() || factor <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "XVA discount factor on {date} is outside the positive finite domain"
                )));
            }
            Ok(factor)
        })
        .collect()
}

fn hazard_curve_currency(curve: &HazardCurve) -> Option<Currency> {
    curve.currency().or_else(|| {
        curve
            .hazard_calibration()
            .and_then(|recipe| recipe.hazard_params().get("currency"))
            .and_then(serde_json::Value::as_str)
            .and_then(|code| code.parse::<Currency>().ok())
    })
}

pub(super) fn survival_factors(
    origin: Date,
    currency: Currency,
    dates: &[Date],
    curve: Option<&HazardCurve>,
) -> finstack_quant_core::Result<Vec<f64>> {
    validate_dated_grid(origin, dates)?;
    let Some(curve) = curve else {
        return Ok(vec![1.0; dates.len()]);
    };
    if curve.base_date() > origin {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA survival curve '{}' base date ({}) begins after the valuation cut ({origin})",
            curve.id(),
            curve.base_date()
        )));
    }
    if let Some(curve_currency) = hazard_curve_currency(curve)
        && curve_currency != currency
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA survival curve '{}' currency ({curve_currency}) does not match profile currency ({currency})",
            curve.id()
        )));
    }
    let anchor = curve.sp_on_date(origin)?;
    if !anchor.is_finite() || anchor <= 0.0 || anchor > 1.0 {
        return Err(finstack_quant_core::Error::Validation(
            "XVA survival at the valuation cut must be in (0, 1]".into(),
        ));
    }
    let mut previous = 1.0;
    dates
        .iter()
        .map(|&date| {
            let factor = curve.sp_on_date(date)? / anchor;
            if !(0.0..=previous).contains(&factor) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "XVA survival on {date} must be finite, in [0, 1] and nonincreasing"
                )));
            }
            previous = factor;
            Ok(factor)
        })
        .collect()
}
