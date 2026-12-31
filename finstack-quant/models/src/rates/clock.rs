//! Date-aware ACT/365F model time and rebased discounting.
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use std::sync::{Arc, OnceLock};

/// Convert a date to signed ACT/365F model years.
///
/// # Arguments
///
/// * `as_of` - Valuation date defining time zero.
/// * `date` - Contractual event date; earlier dates yield negative times.
#[must_use]
pub fn model_time(as_of: Date, date: Date) -> f64 {
    (date - as_of).whole_days() as f64 / 365.0
}

/// Map ACT/365F model years to a curve's own date origin and day count.
/// Fractional days interpolate the destination clock between adjacent dates.
///
/// # Arguments
///
/// * `as_of` - Valuation date defining model time zero.
/// * `time` - Finite non-negative ACT/365F years from `as_of`.
/// * `curve_base_date` - Date defining time zero on the destination curve.
/// * `day_count` - Destination curve day count, independent of coupon accrual.
///
/// # Errors
///
/// Returns a validation error for invalid model times or unsupported day counts.
pub fn model_time_on_curve(
    as_of: Date,
    time: f64,
    curve_base_date: Date,
    day_count: DayCount,
) -> Result<f64> {
    let (mapped, _) = map_model_time(as_of, time, |d| {
        day_count.signed_year_fraction(curve_base_date, d, DayCountContext::default())
    })?;
    Ok(mapped)
}

/// Return the date interval containing the request; an exact date selects the
/// preceding interval for positive times and the following one at the origin.
fn map_model_time(
    as_of: Date,
    time: f64,
    curve_time: impl Fn(Date) -> Result<f64>,
) -> Result<(f64, f64)> {
    let max_days = (Date::MAX - as_of).whole_days();
    if !time.is_finite() || time < 0.0 || time > max_days as f64 / 365.0 {
        return Err(Error::Validation(
            "model time must be nonnegative and within the date range".into(),
        ));
    }
    let approx = (time * 365.0).round() as i64;
    let nearest = approx as f64 / 365.0;
    let left_days = if time == 0.0 {
        0
    } else if nearest >= time {
        approx - 1
    } else {
        approx
    };
    let left = as_of + time::Duration::days(left_days);
    let right = left
        .next_day()
        .ok_or_else(|| Error::Validation("model time has no adjacent date bracket".into()))?;
    let left_time = left_days as f64 / 365.0;
    let right_time = (left_days + 1) as f64 / 365.0;
    let c_left = curve_time(left)?;
    let c_right = curve_time(right)?;
    if c_right < c_left {
        return Err(Error::Validation(
            "discount curve clock decreases over a model day".into(),
        ));
    }
    let width = right_time - left_time;
    let slope = (c_right - c_left) / width;
    let mapped = if time.to_bits() == right_time.to_bits() {
        c_right
    } else if time.to_bits() == left_time.to_bits() {
        c_left
    } else {
        c_left + (time - left_time) * slope
    };
    Ok((mapped, slope))
}

/// Borrowed discount curve on ACT/365F model time, normalized at valuation date.
///
/// Discount factors and instantaneous forwards preserve the native curve lookup errors.
pub struct ModelDiscountCurve<'a> {
    curve: &'a dyn Discounting,
    as_of: Date,
    df_as_of: f64,
    source_offset: f64,
    snapshot: OnceLock<Arc<[u8]>>,
}

impl<'a> ModelDiscountCurve<'a> {
    /// Normalize a curve to valuation date and expose it on the model clock.
    ///
    /// # Arguments
    ///
    /// * `curve` - Source curve, with its own base date and day count.
    /// * `as_of` - Valuation date; the returned curve has discount factor one here.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid date mapping or discount factor.
    pub fn new(curve: &'a dyn Discounting, as_of: Date) -> Result<Self> {
        let source_offset = curve.day_count().signed_year_fraction(
            curve.source_base_date(),
            curve.base_date(),
            curve.day_count_context(),
        )?;
        let df_as_of = curve.df_on_date(as_of)?;
        if !df_as_of.is_finite() || df_as_of <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid model discount factor at valuation date {as_of}: {df_as_of}"
            )));
        }
        Ok(Self {
            curve,
            as_of,
            df_as_of,
            source_offset,
            snapshot: OnceLock::new(),
        })
    }

    /// Get the discount factor from valuation date to a model time.
    ///
    /// # Arguments
    ///
    /// * `time` - Finite non-negative ACT/365F years since valuation date.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid mapping or non-positive, non-finite factor.
    pub fn get_df(&self, time: f64) -> Result<f64> {
        let df = self.absolute(time)? / self.df_as_of;
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Internal(
                "model discount ratio outside numerical range".into(),
            ));
        }
        Ok(df)
    }

    pub(crate) fn log_ratio(&self, num: f64, den: f64) -> Result<f64> {
        finstack_quant_core::math::stable_positive_log_ratio(
            self.absolute(num)?,
            self.absolute(den)?,
        )
    }

    fn absolute(&self, time: f64) -> Result<f64> {
        let days = (time * 365.0).round();
        let exact_date = time.is_finite()
            && time >= 0.0
            && days <= (Date::MAX - self.as_of).whole_days() as f64
            && (days / 365.0).to_bits() == time.to_bits();
        let df = if exact_date {
            self.curve
                .df_on_date(self.as_of + time::Duration::days(days as i64))?
        } else {
            self.curve.df(self.map(time)?.0 - self.source_offset)?
        };
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Validation(format!(
                "invalid model discount factor at t={time}: {df}"
            )));
        }
        Ok(df)
    }
    fn map(&self, time: f64) -> Result<(f64, f64)> {
        map_model_time(self.as_of, time, |d| {
            self.curve.day_count().signed_year_fraction(
                self.curve.source_base_date(),
                d,
                self.curve.day_count_context(),
            )
        })
    }
}

impl Discounting for ModelDiscountCurve<'_> {
    fn source_snapshot(&self) -> Result<Arc<[u8]>> {
        if let Some(snapshot) = self.snapshot.get() {
            return Ok(Arc::clone(snapshot));
        }
        let native = self.curve.source_snapshot()?;
        let mut bytes = b"ACT/365F".to_vec();
        bytes.extend_from_slice(&self.as_of.to_julian_day().to_le_bytes());
        bytes.extend_from_slice(&native);
        Ok(Arc::clone(self.snapshot.get_or_init(|| bytes.into())))
    }

    fn id(&self) -> &CurveId {
        self.curve.id()
    }
    fn base_date(&self) -> Date {
        self.as_of
    }
    fn df(&self, t: f64) -> Result<f64> {
        self.get_df(t)
    }
    fn instantaneous_forward(&self, t: f64) -> Result<f64> {
        let (mapped, slope) = self.map(t)?;
        if slope == 0.0 {
            self.get_df(t)?;
            return Ok(0.0);
        }
        // The native evaluator takes the left derivative at positive interior knots.
        let absolute = if t == 0.0 && mapped > 0.0 {
            mapped.next_up()
        } else {
            mapped
        };
        Ok(self
            .curve
            .instantaneous_forward(absolute - self.source_offset)?
            * slope)
    }
}
