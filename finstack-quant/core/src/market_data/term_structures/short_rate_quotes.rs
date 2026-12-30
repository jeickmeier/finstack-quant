//! Dated market inputs for short-end projection and discount curve reconstruction.

use crate::currency::Currency;
use crate::dates::{Date, DayCount, DayCountContext, calendar_by_id_strict};
use crate::math::Compounding;
use crate::types::{CalendarId, CurveId};

/// Short-end quotes supplied alongside a projection curve for market quote risk.
///
/// These observations describe the inputs to a reconstruction. They do not
/// certify that an earlier calibration ran or matched the stored factors.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShortRateQuotes {
    /// Identifier of the discount curve used with this projection curve.
    pub discount_curve_id: CurveId,
    /// Common currency of the quotes and linked curves.
    pub currency: Currency,
    /// ACT/360 quotes in strictly increasing maturity order. Accruals may
    /// overlap. These are overnight swap quotes when `basis` is present,
    /// otherwise they are direct term-index cash and forward rates.
    pub periods: Vec<ShortRatePeriod>,
    /// Cash and basis quotes for term projection from the overnight curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<TermBasisQuotes>,
}

/// One market quote over an explicitly dated ACT/360 accrual period.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShortRatePeriod {
    /// Adjusted accrual start date, inclusive.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub start: Date,
    /// Adjusted accrual end date, exclusive.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub end: Date,
    /// Annual simple ACT/360 rate in decimal units, e.g. `0.04` for 4%.
    pub rate: f64,
}

/// Cash deposit and term-versus-overnight basis swap with two regular quarters.
/// The term schedule uses unadjusted accrual boundaries. Only overnight
/// payments use the supplied business-day lag and calendar.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TermBasisQuotes {
    /// Spot date shared by the deposit and basis swap.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub spot: Date,
    /// Deposit maturity and first accrual end, three months after spot.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub first_end: Date,
    /// Second accrual end and basis swap maturity, six months after spot.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub end: Date,
    /// Annual simple deposit rate in decimal units on ACT/360.
    pub cash_rate: f64,
    /// Annual spread added to the overnight leg, in decimal units on ACT/360
    /// (e.g. `0.0001` for one basis point).
    pub spread: f64,
    /// Business days from each overnight accrual end to its payment date.
    pub overnight_payment_lag: u32,
    /// Registered holiday calendar used to advance overnight payment dates.
    pub calendar_id: CalendarId,
}

impl ShortRateQuotes {
    pub(super) fn validate(&self, base: Date, projection_id: &CurveId) -> crate::Result<()> {
        if self.discount_curve_id.as_str().trim().is_empty()
            || self.discount_curve_id == *projection_id
        {
            return Err(crate::Error::Validation(
                "short_rate_quotes requires a distinct, nonempty discount curve ID".into(),
            ));
        }
        if self.periods.is_empty() {
            return Err(crate::Error::Validation(
                "short_rate_quotes requires at least one quoted period".into(),
            ));
        }
        let mut last_end = base;
        for period in &self.periods {
            if period.end <= last_end {
                return Err(crate::Error::Validation(
                    "short_rate_quotes maturities must be strictly increasing after the base date"
                        .into(),
                ));
            }
            validate_rate(base, period.start, period.end, period.rate)?;
            last_end = period.end;
        }
        if let Some(basis) = &self.basis {
            validate_rate(base, basis.spot, basis.first_end, basis.cash_rate)?;
            if basis.first_end >= basis.end || !basis.spread.is_finite() {
                return Err(crate::Error::Validation(
                    "term basis requires increasing accrual dates and a finite spread".into(),
                ));
            }
            calendar_by_id_strict(basis.calendar_id.as_str())?;
            i32::try_from(basis.overnight_payment_lag).map_err(|_| {
                crate::Error::Validation("overnight payment lag exceeds i32 business days".into())
            })?;
        }
        Ok(())
    }
}

fn validate_rate(base: Date, start: Date, end: Date, rate: f64) -> crate::Result<()> {
    if start < base || end <= start {
        return Err(crate::Error::Validation(
            "short rate accrual must start on or after the base date and end after its start"
                .into(),
        ));
    }
    let accrual = DayCount::Act360.year_fraction(start, end, DayCountContext::default())?;
    Compounding::Simple.df_from_rate(rate, accrual)?;
    Ok(())
}
