//! Polymorphic term-structure trait implementations.

use super::DiscountCurve;
use crate::dates::{Date, DayCount, DayCountContext};
use crate::market_data::traits::Discounting;
use crate::types::CurveId;

impl Discounting for DiscountCurve {
    fn source_snapshot(&self) -> crate::Result<std::sync::Arc<[u8]>> {
        serde_json::to_vec(&("DiscountCurve", self))
            .map(Into::into)
            .map_err(|e| crate::Error::Validation(e.to_string()))
    }

    #[inline]
    fn id(&self) -> &CurveId {
        &self.id
    }

    #[inline]
    fn base_date(&self) -> Date {
        self.core.base
    }

    fn knot_times(&self) -> &[f64] {
        self.knots()
    }

    #[inline]
    fn df(&self, t: f64) -> crate::Result<f64> {
        DiscountCurve::df(self, t)
    }

    #[inline]
    fn source_base_date(&self) -> Date {
        DiscountCurve::source_base_date(self)
    }

    fn day_count(&self) -> DayCount {
        self.core.day_count
    }

    #[inline]
    fn day_count_context(&self) -> DayCountContext<'_> {
        DiscountCurve::day_count_context(self)
    }

    #[inline]
    fn df_on_date(&self, date: Date) -> crate::Result<f64> {
        DiscountCurve::df_on_date(self, date)
    }

    #[inline]
    fn df_between_dates(&self, from: Date, to: Date) -> crate::Result<f64> {
        if from == self.core.base {
            return if to == from {
                Ok(1.0)
            } else {
                self.df_on_date(to)
            };
        }
        let df_from = self.df_on_date(from)?;
        let df_to = self.df_on_date(to)?;
        if from == to {
            return Ok(1.0);
        }
        let relative_df = df_to / df_from;
        if !relative_df.is_finite() || relative_df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "Invalid relative discount factor from {from} to {to}: {relative_df}"
            )));
        }
        Ok(relative_df)
    }

    #[inline]
    fn instantaneous_forward(&self, t: f64) -> crate::Result<f64> {
        DiscountCurve::instantaneous_forward(self, t)
    }
}
