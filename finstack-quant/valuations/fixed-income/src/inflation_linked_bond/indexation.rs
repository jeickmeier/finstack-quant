//! Bond reference CPI resolved from explicit fixing snapshots and release facts.

use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationLag, SeriesInterpolation};
use finstack_quant_core::{Error, Result};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

use super::types::{IndexationMethod, InflationLinkedBond};

/// Truncate `value` to `trunc_dp` decimal places (toward zero) and then round
/// half-up (away from zero for positive values) to `round_dp` decimal places.
fn truncate_then_round_half_up(value: f64, trunc_dp: u32, round_dp: u32) -> Result<f64> {
    let dec = Decimal::try_from(value).map_err(|_| {
        Error::Validation(format!(
            "cannot represent inflation value {value} as Decimal for rounding"
        ))
    })?;
    let truncated = dec.round_dp_with_strategy(trunc_dp, RoundingStrategy::ToZero);
    let rounded =
        truncated.round_dp_with_strategy(round_dp, RoundingStrategy::MidpointAwayFromZero);
    rounded.to_f64().ok_or_else(|| {
        Error::Validation(format!("rounded inflation value {rounded} overflows f64"))
    })
}

/// Round `value` half-up (away from zero for positive values) to `round_dp` decimals.
fn round_half_up(value: f64, round_dp: u32) -> Result<f64> {
    let dec = Decimal::try_from(value).map_err(|_| {
        Error::Validation(format!(
            "cannot represent inflation value {value} as Decimal for rounding"
        ))
    })?;
    let rounded = dec.round_dp_with_strategy(round_dp, RoundingStrategy::MidpointAwayFromZero);
    rounded.to_f64().ok_or_else(|| {
        Error::Validation(format!("rounded inflation value {rounded} overflows f64"))
    })
}

/// Apply issue-specific legal reference-CPI rounding (Rec 04 §2).
///
/// - `Tips` / `French`: truncate to 6 dp, then round half-up to 5 dp (Appendix B / OATi decree).
/// - `Canadian`: round half-up to 5 dp (6 dp carry).
/// - `Uk` 3-month lag: round half-up to 5 dp; 8-month lag: unrounded step print.
/// - `Japanese` (JGBi): round half-up to 3 dp.
///
/// # Arguments
///
/// * `method` - Issue indexation convention.
/// * `lag` - Contractual observation lag.
/// * `reference_cpi` - Unrounded reference index level (finite, positive).
pub fn round_reference_for_issue(
    method: IndexationMethod,
    lag: InflationLag,
    reference_cpi: f64,
) -> Result<f64> {
    if !reference_cpi.is_finite() || reference_cpi <= 0.0 {
        return Err(Error::Validation(format!(
            "reference CPI must be finite and positive, got {reference_cpi}"
        )));
    }
    match method {
        IndexationMethod::Tips | IndexationMethod::French => {
            truncate_then_round_half_up(reference_cpi, 6, 5)
        }
        IndexationMethod::Canadian => round_half_up(reference_cpi, 5),
        IndexationMethod::Uk => match lag {
            InflationLag::Months(m) if m.get() == 3 => round_half_up(reference_cpi, 5),
            _ => Ok(reference_cpi),
        },
        IndexationMethod::Japanese => round_half_up(reference_cpi, 3),
    }
}

/// Apply issue-specific legal index-ratio rounding (Rec 04 §2).
///
/// - `Tips` / `French`: truncate to 6 dp, then round half-up to 5 dp.
/// - `Canadian`: round half-up to 5 dp.
/// - `Uk` 3-month lag: round half-up to 5 dp; 8-month lag: unrounded (cash rounded per 100).
/// - `Japanese` (JGBi post-March 2016): round half-up to 5 dp.
///
/// # Arguments
///
/// * `method` - Issue indexation convention.
/// * `lag` - Contractual observation lag.
/// * `ratio` - Unrounded dimensionless index ratio (finite, positive).
pub fn round_index_ratio_for_issue(
    method: IndexationMethod,
    lag: InflationLag,
    ratio: f64,
) -> Result<f64> {
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(Error::Validation(format!(
            "index ratio must be finite and positive, got {ratio}"
        )));
    }
    match method {
        IndexationMethod::Tips | IndexationMethod::French => {
            truncate_then_round_half_up(ratio, 6, 5)
        }
        IndexationMethod::Canadian | IndexationMethod::Japanese => round_half_up(ratio, 5),
        IndexationMethod::Uk => match lag {
            InflationLag::Months(m) if m.get() == 3 => round_half_up(ratio, 5),
            _ => Ok(ratio),
        },
    }
}

/// Tenth-day cell boundaries and interpolation weight for Japanese JGBi (Rec 04 §2).
///
/// The 10th of month `M` uses CPI for `M - 3`. Dates before the 10th sit in
/// `[10th of M-1, 10th of M]`; dates on or after the 10th sit in
/// `[10th of M, 10th of M+1]`. Returns `(left_month_first, Option<(right_month_first, weight)>)`.
fn jgbi_tenth_cell(date: Date) -> Result<(Date, Option<(Date, f64)>)> {
    let first_of_month = date
        .replace_day(1)
        .map_err(|e| Error::Validation(e.to_string()))?;
    let tenth_of_month = date
        .replace_day(10)
        .map_err(|e| Error::Validation(e.to_string()))?;
    if date == tenth_of_month {
        return Ok((first_of_month, None));
    }
    let (left_month, right_month, left_tenth, right_tenth) = if date < tenth_of_month {
        let prev_first = first_of_month.add_months(-1)?;
        let prev_tenth = prev_first
            .replace_day(10)
            .map_err(|e| Error::Validation(e.to_string()))?;
        (prev_first, first_of_month, prev_tenth, tenth_of_month)
    } else {
        let next_first = first_of_month.add_months(1)?;
        let next_tenth = next_first
            .replace_day(10)
            .map_err(|e| Error::Validation(e.to_string()))?;
        (first_of_month, next_first, tenth_of_month, next_tenth)
    };
    let elapsed = (date - left_tenth).whole_days() as f64;
    let total = (right_tenth - left_tenth).whole_days() as f64;
    if total <= 0.0 || elapsed < 0.0 || elapsed > total {
        return Err(Error::Validation(format!(
            "invalid JGBi 10th-day interpolation cell for {date}"
        )));
    }
    Ok((left_month, Some((right_month, elapsed / total))))
}

impl InflationLinkedBond {
    fn reference_interpolation(&self) -> Result<SeriesInterpolation> {
        match self.indexation_method {
            IndexationMethod::Uk => match self.lag {
                InflationLag::Months(months) if months.get() == 3 => {
                    Ok(SeriesInterpolation::Linear)
                }
                InflationLag::Months(months) if months.get() == 8 => Ok(SeriesInterpolation::Step),
                _ => Err(Error::Validation(
                    "UK gilt indexation requires an explicit three- or eight-month lag".into(),
                )),
            },
            IndexationMethod::Tips
            | IndexationMethod::Canadian
            | IndexationMethod::French
            | IndexationMethod::Japanese => Ok(SeriesInterpolation::Linear),
        }
    }

    fn checked_index_ratio(&self, reference: f64) -> Result<f64> {
        let ratio = reference / self.base_cpi;
        if !self.base_cpi.is_finite() || self.base_cpi <= 0.0 || !ratio.is_finite() || ratio <= 0.0
        {
            return Err(Error::Validation(
                "contractual base CPI and resulting index ratio must be finite and positive".into(),
            ));
        }
        Ok(ratio)
    }

    /// Resolve the unfloored ratio from eligible observed or projected monthly anchors.
    ///
    /// # Arguments
    ///
    /// * `date` - Contractual indexation date; the bond applies its lag once.
    /// * `market` - Matching index snapshot and projection source. Missing anchors
    ///   require explicit expected releases strictly after the snapshot cutoff;
    ///   the index's own knowledge date is the snapshot cutoff.
    ///
    /// # Errors
    ///
    /// Errors for unsupported conventions, unavailable reference inputs, or an
    /// invalid/unrepresentable contractual ratio.
    pub fn index_ratio_from_market(&self, date: Date, market: &MarketContext) -> Result<f64> {
        self.checked_index_ratio(self.reference_inflation(date, market)?.value)
    }

    /// Resolve the contractual index ratio rounded under the issue's legal rule (Rec 04 §2).
    ///
    /// Applies [`round_reference_for_issue`] to the reference CPI and
    /// [`round_index_ratio_for_issue`] to `rounded_ref / base_cpi`.
    ///
    /// # Arguments
    ///
    /// * `date` - Contractual indexation date.
    /// * `market` - Market context holding the matching inflation index and curve.
    pub fn rounded_index_ratio_from_market(
        &self,
        date: Date,
        market: &MarketContext,
    ) -> Result<f64> {
        let raw_ref = self.reference_inflation(date, market)?.value;
        let rounded_ref = round_reference_for_issue(self.indexation_method, self.lag, raw_ref)?;
        let raw_ratio = self.checked_index_ratio(rounded_ref)?;
        round_index_ratio_for_issue(self.indexation_method, self.lag, raw_ratio)
    }

    pub(super) fn reference_inflation(
        &self,
        date: Date,
        market: &MarketContext,
    ) -> Result<
        finstack_quant_valuations_core::instruments::pricing::inflation::InflationReferenceValue,
    > {
        let interpolation = if self.indexation_method == IndexationMethod::Japanese {
            None
        } else {
            Some(self.reference_interpolation()?)
        };
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        if index.currency() != self.notional.currency() {
            return Err(Error::Validation(
                "inflation index currency does not match bond currency".into(),
            ));
        }
        let Some(interpolation) = interpolation else {
            let (left_month, right_opt) = jgbi_tenth_cell(date)?;
            let left = finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
                market,
                self.inflation_index_id.as_str(),
                &self.inflation_series,
                left_month,
                index.knowledge_date(),
                self.lag,
                SeriesInterpolation::Step,
            )?;
            let Some((right_month, weight)) = right_opt else {
                return Ok(left);
            };
            let right = finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
                market,
                self.inflation_index_id.as_str(),
                &self.inflation_series,
                right_month,
                index.knowledge_date(),
                self.lag,
                SeriesInterpolation::Step,
            )?;
            let value = if left.value <= right.value {
                weight.mul_add(right.value - left.value, left.value)
            } else {
                (1.0 - weight).mul_add(left.value - right.value, right.value)
            };
            let publication_date = left.publication_date.max(right.publication_date);
            return Ok(
                finstack_quant_valuations_core::instruments::pricing::inflation::InflationReferenceValue {
                    series: left.series,
                    knowledge_date: left.knowledge_date,
                    first: left.first,
                    second: Some((right.first, weight)),
                    value,
                    is_known: publication_date.is_none(),
                    publication_date,
                },
            );
        };
        finstack_quant_valuations_core::instruments::pricing::inflation::resolve_reference_inflation(
            market,
            self.inflation_index_id.as_str(),
            &self.inflation_series,
            date,
            index.knowledge_date(),
            self.lag,
            interpolation,
        )
    }

    /// Expected indexed payment multiplier under its payment-date measure.
    ///
    /// For mixed observed/projected references, shifts the deflation floor
    /// strike to account for the already-fixed anchor contribution (Rec 04 §6):
    /// `max(k + X, 1) = k + X + max((1 - k) - X, 0)`. When `k >= 1`, the floor
    /// increment is identically zero and requires no volatility lookup.
    pub(super) fn payment_index_ratio(
        &self,
        date: Date,
        market: &MarketContext,
        as_of: Date,
        protected: bool,
    ) -> Result<f64> {
        use finstack_quant_valuations_core::instruments::pricing::inflation::InflationAnchor;

        let reference = self.reference_inflation(date, market)?;
        let forward = self.checked_index_ratio(reference.value)?;
        if !protected {
            return Ok(forward);
        }
        if reference.is_known {
            return Ok(forward.max(1.0));
        }

        // Compute the known (observed) contribution in ratio units for shifted mixed-anchor floors.
        let known_part = match (reference.first, reference.second) {
            (InflationAnchor::Observed(obs), Some((InflationAnchor::Projected(_), weight))) => {
                (1.0 - weight) * obs.value / self.base_cpi
            }
            (InflationAnchor::Projected(_), Some((InflationAnchor::Observed(obs), weight))) => {
                weight * obs.value / self.base_cpi
            }
            _ => 0.0,
        };
        if known_part >= 1.0 {
            return Ok(forward);
        }
        let uncertain_mean = forward - known_part;
        let effective_strike = 1.0 - known_part;

        let id = self.floor_vol_surface_id.as_ref().ok_or_else(|| Error::Validation(
            format!("InflationLinkedBond '{}' requires floor_vol_surface_id for unpublished protected CPI on {date}", self.id)))?;
        let fixing_date = reference.publication_date.ok_or_else(|| {
            Error::Validation("unpublished protected CPI requires an expected release date".into())
        })?;
        let expiry = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
            as_of,
            fixing_date,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        if !expiry.is_finite() || expiry <= 0.0 {
            return Err(Error::Validation(
                "unpublished protected CPI requires a positive live publication expiry".into(),
            ));
        }
        let surface = market.get_surface(id.as_str())?;
        surface.require_quote_type(
            finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
        )?;
        surface.require_secondary_axis(
            finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
        )?;
        let sigma = finstack_quant_models::volatility::get_surface_vol(&surface, expiry, 1.0)?;
        let floor = finstack_quant_models::closed_form::black76_price(
            uncertain_mean,
            effective_strike,
            sigma,
            expiry,
            finstack_quant_models::types::OptionType::Put,
        )?;
        Ok(forward + floor)
    }
}

#[cfg(test)]
mod rec04_tests {
    use super::*;
    use time::macros::date;

    /// Independent references from Rec 04 §2 (Japan JGBi 10th-day interpolation
    /// and US Treasury Appendix B 6→5 truncation/rounding).
    #[test]
    fn jgbi_tenth_cell_and_rounding_match_rec04_references() {
        // May 9 -> cell [Apr 10, May 10] (30 days), weight 29/30 -> 101.933
        let (l9, r9) = jgbi_tenth_cell(date!(2025 - 05 - 09)).expect("May 9 cell");
        assert_eq!(l9, date!(2025 - 04 - 01));
        let (rm9, w9) = r9.expect("interpolated");
        assert_eq!(rm9, date!(2025 - 05 - 01));
        let v9 = 100.0 + w9 * (102.0 - 100.0);
        assert_eq!(
            round_reference_for_issue(IndexationMethod::Japanese, InflationLag::months(3), v9)
                .expect("round"),
            101.933
        );

        // May 10 -> exact 10th -> 102.000
        let (l10, r10) = jgbi_tenth_cell(date!(2025 - 05 - 10)).expect("May 10 cell");
        assert_eq!(l10, date!(2025 - 05 - 01));
        assert!(r10.is_none());

        // May 11 -> cell [May 10, Jun 10] (31 days), weight 1/31 -> 102.129
        let (l11, r11) = jgbi_tenth_cell(date!(2025 - 05 - 11)).expect("May 11 cell");
        assert_eq!(l11, date!(2025 - 05 - 01));
        let (rm11, w11) = r11.expect("interpolated");
        assert_eq!(rm11, date!(2025 - 06 - 01));
        let v11 = 102.0 + w11 * (106.0 - 102.0);
        assert_eq!(
            round_reference_for_issue(IndexationMethod::Japanese, InflationLag::months(3), v11)
                .expect("round"),
            102.129
        );

        // US TIPS Appendix B: 154.633333... -> 154.63333; ratio 1.0001078... -> 1.00011
        let tips_lag = InflationLag::months(3);
        let ref_base = round_reference_for_issue(IndexationMethod::Tips, tips_lag, 154.633_333_3)
            .expect("tips base");
        assert_eq!(ref_base, 154.633_33);
        let ratio =
            round_index_ratio_for_issue(IndexationMethod::Tips, tips_lag, 154.65 / ref_base)
                .expect("tips ratio");
        assert_eq!(ratio, 1.000_11);
    }
}
