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

/// Round `value` half-up to `carry_dp` decimal places and then half-up to `round_dp`
/// decimal places (Canada RRB 6-dp carry -> 5-dp half-up rule per Rec 04 §2).
fn carry_then_round_half_up(value: f64, carry_dp: u32, round_dp: u32) -> Result<f64> {
    let dec = Decimal::try_from(value).map_err(|_| {
        Error::Validation(format!(
            "cannot represent inflation value {value} as Decimal for rounding"
        ))
    })?;
    let carried = dec.round_dp_with_strategy(carry_dp, RoundingStrategy::MidpointAwayFromZero);
    let rounded = carried.round_dp_with_strategy(round_dp, RoundingStrategy::MidpointAwayFromZero);
    rounded.to_f64().ok_or_else(|| {
        Error::Validation(format!("rounded inflation value {rounded} overflows f64"))
    })
}

/// Truncate `value` toward zero to `trunc_dp` decimal places (UK DMO 8-month per-100 rule).
fn truncate_dp(value: f64, trunc_dp: u32) -> Result<f64> {
    let dec = Decimal::try_from(value).map_err(|_| {
        Error::Validation(format!(
            "cannot represent inflation value {value} as Decimal for truncation"
        ))
    })?;
    let truncated = dec.round_dp_with_strategy(trunc_dp, RoundingStrategy::ToZero);
    truncated.to_f64().ok_or_else(|| {
        Error::Validation(format!(
            "truncated inflation value {truncated} overflows f64"
        ))
    })
}

/// Apply issue-specific legal reference-CPI rounding (Rec 04 §2).
///
/// - `Tips` / `French`: truncate to 6 dp, then round half-up to 5 dp (Appendix B / OATi decree).
/// - `Canadian`: carry to 6 dp (half-up), then round half-up to 5 dp.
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
        IndexationMethod::Canadian => carry_then_round_half_up(reference_cpi, 6, 5),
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
/// - `Canadian`: carry to 6 dp (half-up), then round half-up to 5 dp.
/// - `Uk` 3-month lag: round half-up to 5 dp; 8-month lag: unrounded (cash rounded per 100).
/// - `Japanese` (JGBi post-March 2016): round half-up to 5 dp. For pre-April-2016
///   JGBi issues (3-dp coefficient), call [`round_index_ratio_for_issue_dated`].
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
        IndexationMethod::Canadian => carry_then_round_half_up(ratio, 6, 5),
        IndexationMethod::Japanese => round_half_up(ratio, 5),
        IndexationMethod::Uk => match lag {
            InflationLag::Months(m) if m.get() == 3 => round_half_up(ratio, 5),
            _ => Ok(ratio),
        },
    }
}

/// Apply issue-specific legal index-ratio rounding taking issue date into account (Rec 04 §2).
///
/// Matches [`round_index_ratio_for_issue`] for all jurisdictions except Japanese JGBi
/// issued through 2016-03-31, whose indexation coefficient rounds half-up to 3 decimals
/// instead of 5.
///
/// # Arguments
///
/// * `method` - Issue indexation convention.
/// * `lag` - Contractual observation lag.
/// * `issue_date` - Original issue date of the bond.
/// * `ratio` - Unrounded dimensionless index ratio (finite, positive).
pub fn round_index_ratio_for_issue_dated(
    method: IndexationMethod,
    lag: InflationLag,
    issue_date: Date,
    ratio: f64,
) -> Result<f64> {
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(Error::Validation(format!(
            "index ratio must be finite and positive, got {ratio}"
        )));
    }
    if method == IndexationMethod::Japanese
        && issue_date
            <= Date::from_calendar_date(2016, time::Month::March, 31)
                .map_err(|e| Error::Validation(e.to_string()))?
    {
        return round_half_up(ratio, 3);
    }
    round_index_ratio_for_issue(method, lag, ratio)
}

/// Apply issue-specific per-100 legal cash rounding for known payments (Rec 04 §2).
///
/// - `Uk` 3-month lag: DMO standard 6-decimal half-up per 100 face.
/// - `Uk` 8-month lag: DMO directed truncation toward zero to 4 decimals per 100 face.
/// - All other issue profiles: returns `cash_per_100` unchanged.
///
/// # Arguments
///
/// * `method` - Issue indexation convention.
/// * `lag` - Contractual observation lag.
/// * `cash_per_100` - Unrounded nominal cash per 100 real face (finite, non-negative).
pub fn round_cash_per_100_for_issue(
    method: IndexationMethod,
    lag: InflationLag,
    cash_per_100: f64,
) -> Result<f64> {
    if !cash_per_100.is_finite() || cash_per_100 < 0.0 {
        return Err(Error::Validation(format!(
            "cash_per_100 must be finite and non-negative, got {cash_per_100}"
        )));
    }
    match method {
        IndexationMethod::Uk => match lag {
            InflationLag::Months(m) if m.get() == 3 => round_half_up(cash_per_100, 6),
            InflationLag::Months(m) if m.get() == 8 => truncate_dp(cash_per_100, 4),
            _ => Ok(cash_per_100),
        },
        _ => Ok(cash_per_100),
    }
}

/// Single-pass prepared payment-ratio decomposition (Rec 04 §8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreparedPaymentRatio {
    /// Unfloored contractual (rounded when known) or forward (when projected) ratio.
    pub unfloored_ratio: f64,
    /// Multiplier applied to real cash (`max(R, 1)` when known & protected, `F + BlackPut` when projected & protected).
    pub applied_multiplier: f64,
    /// Deflation-protection increment (`applied_multiplier - unfloored_ratio`).
    pub protection_increment: f64,
    /// True when every required monthly CPI anchor was published by the knowledge cutoff.
    pub is_known: bool,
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
    /// # Arguments
    ///
    /// * `date` - Contractual indexation date.
    /// * `market` - Market context holding the matching inflation index and curve.
    ///
    /// # Errors
    ///
    /// Errors for unsupported conventions, unavailable reference inputs, or an
    /// invalid/unrepresentable contractual ratio.
    pub fn index_ratio_from_market(&self, date: Date, market: &MarketContext) -> Result<f64> {
        if self.indexation_method != IndexationMethod::Japanese {
            self.reference_interpolation()?;
        }
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = market
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        self.checked_index_ratio(
            self.reference_inflation(date, market, knowledge_date)?
                .value,
        )
    }

    /// Resolve the contractual index ratio rounded under the issue's legal rule (Rec 04 §2).
    ///
    /// Applies [`round_reference_for_issue`] to the reference CPI and
    /// [`round_index_ratio_for_issue_dated`] to `rounded_ref / base_cpi`.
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
        if self.indexation_method != IndexationMethod::Japanese {
            self.reference_interpolation()?;
        }
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = market
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        let raw_ref = self
            .reference_inflation(date, market, knowledge_date)?
            .value;
        let rounded_ref = round_reference_for_issue(self.indexation_method, self.lag, raw_ref)?;
        let raw_ratio = self.checked_index_ratio(rounded_ref)?;
        round_index_ratio_for_issue_dated(
            self.indexation_method,
            self.lag,
            self.issue_date,
            raw_ratio,
        )
    }

    /// Index ratio for metric reporting (Rec 05 §5): applies issue legal precision
    /// when every anchor is observed, and returns the unrounded projection ratio
    /// when any anchor is projected.
    pub(super) fn index_ratio_for_metric(&self, date: Date, market: &MarketContext) -> Result<f64> {
        if self.indexation_method != IndexationMethod::Japanese {
            self.reference_interpolation()?;
        }
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = market
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        let reference = self.reference_inflation(date, market, knowledge_date)?;
        if reference.is_known {
            let rounded_ref =
                round_reference_for_issue(self.indexation_method, self.lag, reference.value)?;
            let raw_ratio = self.checked_index_ratio(rounded_ref)?;
            round_index_ratio_for_issue_dated(
                self.indexation_method,
                self.lag,
                self.issue_date,
                raw_ratio,
            )
        } else {
            self.checked_index_ratio(reference.value)
        }
    }

    /// Returns `true` if the redemption-determining reference index at `maturity`
    /// is already published under the active snapshot cutoff (Rec 05 §2).
    pub(super) fn is_redemption_index_known(&self, market: &MarketContext) -> Result<bool> {
        if self.indexation_method != IndexationMethod::Japanese {
            self.reference_interpolation()?;
        }
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = market
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        Ok(self
            .reference_inflation(self.maturity, market, knowledge_date)?
            .is_known)
    }

    pub(super) fn reference_inflation(
        &self,
        date: Date,
        market: &MarketContext,
        knowledge_date: Date,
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
                knowledge_date,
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
                knowledge_date,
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
            knowledge_date,
            self.lag,
            interpolation,
        )
    }

    /// Expected indexed payment multiplier decomposition under its payment-date measure.
    ///
    /// - For wholly known payments, applies legal reference and index-ratio rounding
    ///   (Rec 04 §5) before applying any authorized par floor `max(R, 1)`.
    /// - For projected payments, uses unrounded `F` (or `F + BlackPut(F, 1, σ, T)` when
    ///   protected and `known_part < 1.0`). When `known_part >= 1.0`, the floor
    ///   increment is identically zero and requires no volatility lookup (Rec 04 §6).
    pub(super) fn payment_index_ratio_detail(
        &self,
        date: Date,
        market: &MarketContext,
        as_of: Date,
        protected: bool,
    ) -> Result<PreparedPaymentRatio> {
        use finstack_quant_valuations_core::instruments::pricing::inflation::InflationAnchor;

        if self.indexation_method != IndexationMethod::Japanese {
            self.reference_interpolation()?;
        }
        let index = market.get_inflation_index(self.inflation_index_id.as_str())?;
        let knowledge_date = market
            .get_fixings_known_through()
            .unwrap_or_else(|| index.knowledge_date());
        let reference = self.reference_inflation(date, market, knowledge_date)?;
        if reference.is_known {
            let rounded_ref =
                round_reference_for_issue(self.indexation_method, self.lag, reference.value)?;
            let raw_ratio = self.checked_index_ratio(rounded_ref)?;
            let unfloored_ratio = round_index_ratio_for_issue_dated(
                self.indexation_method,
                self.lag,
                self.issue_date,
                raw_ratio,
            )?;
            let applied_multiplier = if protected {
                unfloored_ratio.max(1.0)
            } else {
                unfloored_ratio
            };
            return Ok(PreparedPaymentRatio {
                unfloored_ratio,
                applied_multiplier,
                protection_increment: applied_multiplier - unfloored_ratio,
                is_known: true,
            });
        }

        let forward = self.checked_index_ratio(reference.value)?;
        if !protected {
            return Ok(PreparedPaymentRatio {
                unfloored_ratio: forward,
                applied_multiplier: forward,
                protection_increment: 0.0,
                is_known: false,
            });
        }

        // Per Rec 04 §6: when the already-observed anchor contribution guarantees
        // protection cannot pay (known_part >= 1.0), the floor increment is zero
        // with no volatility lookup. Otherwise use the aggregate Black-76 ratio
        // approximation F + BlackPut(F, 1.0, sigma, expiry) — never mix an
        // aggregate K=1.0 vol with a shifted single-anchor strike.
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
            return Ok(PreparedPaymentRatio {
                unfloored_ratio: forward,
                applied_multiplier: forward,
                protection_increment: 0.0,
                is_known: false,
            });
        }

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
            forward,
            1.0,
            sigma,
            expiry,
            finstack_quant_models::types::OptionType::Put,
        )?;
        Ok(PreparedPaymentRatio {
            unfloored_ratio: forward,
            applied_multiplier: forward + floor,
            protection_increment: floor,
            is_known: false,
        })
    }

    /// Expected indexed payment multiplier under its payment-date measure.
    #[cfg(test)]
    pub(super) fn payment_index_ratio(
        &self,
        date: Date,
        market: &MarketContext,
        as_of: Date,
        protected: bool,
    ) -> Result<f64> {
        Ok(self
            .payment_index_ratio_detail(date, market, as_of, protected)?
            .applied_multiplier)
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

    #[test]
    fn jgbi_end_to_end_and_known_part_ge_one_skips_vol_lookup() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::{
            InflationExpectedRelease, InflationIndex, InflationObservation, InflationSeries,
        };
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        use finstack_quant_core::money::Money;
        use rust_decimal::Decimal;

        let series = InflationSeries::new("JP-CPI", "base=2020", false, Currency::JPY, "first");
        let obs = |m: time::Month, val: f64| InflationObservation {
            reference_month: Date::from_calendar_date(2025, m, 1).expect("date"),
            value: val,
            available_on: Date::from_calendar_date(2025, m, 20).expect("pub"),
        };
        let index = InflationIndex::new(
            "JP-CPI",
            vec![
                obs(time::Month::January, 100.0),
                obs(time::Month::February, 102.0),
                obs(time::Month::March, 106.0),
            ],
            series.clone(),
            date!(2025 - 04 - 01),
        )
        .expect("index");
        let market = MarketContext::new().insert_inflation_index(index);
        let bond = InflationLinkedBond::builder()
            .id("JGBI-TEST".into())
            .notional(Money::from((100_000_i64, Currency::JPY)))
            .real_coupon(Decimal::new(1, 3))
            .frequency(finstack_quant_core::dates::Tenor::semi_annual())
            .day_count(DayCount::Act365F)
            .issue_date(date!(2024 - 03 - 10))
            .maturity(date!(2034 - 03 - 10))
            .base_cpi(100.0)
            .base_date(date!(2024 - 03 - 10))
            .indexation_method(IndexationMethod::Japanese)
            .lag(InflationLag::months(3))
            .deflation_protection(super::super::types::DeflationProtection::MaturityOnly)
            .business_day_convention(finstack_quant_core::dates::BusinessDayConvention::Unadjusted)
            .stub(finstack_quant_core::dates::StubKind::None)
            .discount_curve_id("JPY-OIS".into())
            .inflation_index_id("JP-CPI".into())
            .inflation_series(series)
            .build()
            .expect("bond");

        assert_eq!(
            bond.rounded_index_ratio_from_market(date!(2025 - 05 - 09), &market)
                .expect("May 9"),
            1.019_33
        );
        assert_eq!(
            bond.rounded_index_ratio_from_market(date!(2025 - 05 - 10), &market)
                .expect("May 10"),
            1.02
        );
        assert_eq!(
            bond.rounded_index_ratio_from_market(date!(2025 - 05 - 11), &market)
                .expect("May 11"),
            1.021_29
        );

        // Mixed anchor where known_part >= 1.0 skips vol lookup (floor_vol_surface_id is None).
        let us_series = InflationSeries::new("US-CPI", "base=100", false, Currency::USD, "first");
        let us_index = InflationIndex::new(
            "US-CPI",
            vec![InflationObservation {
                reference_month: date!(2025 - 01 - 01),
                value: 200.0,
                available_on: date!(2025 - 02 - 15),
            }],
            us_series.clone(),
            date!(2025 - 02 - 20),
        )
        .expect("us_index")
        .with_expected_releases(vec![InflationExpectedRelease {
            reference_month: date!(2025 - 02 - 01),
            expected_release: date!(2025 - 03 - 15),
            known_on: date!(2025 - 02 - 01),
        }])
        .expect("rel");
        let infl_curve =
            finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI")
                .series(us_series.clone())
                .base_date(date!(2025 - 01 - 01))
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 200.0), (1.0, 204.0)])
                .build()
                .expect("infl_curve");
        let us_market = MarketContext::new()
            .insert_inflation_index(us_index)
            .insert(infl_curve)
            .expect("curve");
        let mut tips = InflationLinkedBond::example().expect("tips");
        tips.floor_vol_surface_id = None;
        tips.base_cpi = 100.0;
        tips.inflation_series = us_series;
        // On 2025-04-16: weight = 15/30 = 0.5; known_part = 0.5 * 200 / 100 = 1.0 >= 1.0.
        let ratio = tips
            .payment_index_ratio(
                date!(2025 - 04 - 16),
                &us_market,
                date!(2025 - 02 - 20),
                true,
            )
            .expect("known_part >= 1.0 must skip vol lookup");
        assert!(ratio > 1.0, "ratio={ratio}");
    }
}
