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

fn validate_hazard_curve_currency(
    curve: &HazardCurve,
    profile_currency: Currency,
) -> finstack_quant_core::Result<()> {
    let direct_currency = curve.currency();
    let calibration_currency = match curve
        .hazard_calibration()
        .and_then(|recipe| recipe.hazard_params().get("currency"))
    {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(code)) => {
            let parsed = code.parse::<Currency>().map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "XVA survival curve '{}' has invalid calibration currency '{code}': {err}",
                    curve.id()
                ))
            })?;
            Some(parsed)
        }
        Some(other) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "XVA survival curve '{}' calibration currency must be an ISO-4217 string, got {other}",
                curve.id()
            )));
        }
    };
    if let (Some(direct), Some(calibrated)) = (direct_currency, calibration_currency)
        && direct != calibrated
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA survival curve '{}' declares conflicting currencies: curve currency ({direct}) vs calibration currency ({calibrated})",
            curve.id()
        )));
    }
    if let Some(curve_currency) = direct_currency.or(calibration_currency)
        && curve_currency != profile_currency
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "XVA survival curve '{}' currency ({curve_currency}) does not match profile currency ({profile_currency})",
            curve.id()
        )));
    }
    Ok(())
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
    validate_hazard_curve_currency(curve, currency)?;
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
