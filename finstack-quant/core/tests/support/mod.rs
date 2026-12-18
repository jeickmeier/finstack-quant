//! Input fixtures for guards on caller-implemented public traits.
//!
//! `FxProvider` and `HolidayCalendar` are open traits, so a caller's own
//! implementation can hand the library a value no production builder
//! admits. Each fixture here only returns that input. All lookup,
//! validation and search behaviour under test stays in production code.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, HolidayCalendar};
use finstack_quant_core::money::fx::{FxConversionPolicy, FxProvider};

/// A quote source that returns `opening` on `opening_date` and `closing`
/// on every other date, for any pair, without checking either value.
pub struct TwoDateFx {
    pub opening_date: Date,
    pub opening: f64,
    pub closing: f64,
}

impl FxProvider for TwoDateFx {
    fn rate(
        &self,
        _from: Currency,
        _to: Currency,
        on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        Ok(if on == self.opening_date {
            self.opening
        } else {
            self.closing
        })
    }
}

/// A calendar with no business day at all.
pub struct AllClosedCalendar;

impl HolidayCalendar for AllClosedCalendar {
    fn is_holiday(&self, _date: Date) -> finstack_quant_core::Result<bool> {
        Ok(true)
    }
    fn is_business_day(&self, _date: Date) -> finstack_quant_core::Result<bool> {
        Ok(false)
    }
}
