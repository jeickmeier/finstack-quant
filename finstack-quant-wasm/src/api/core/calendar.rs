//! WASM bindings for holiday calendars and the
//! `DateExt` helpers from [`finstack_quant_core::dates`].
//!
//! Dates are **epoch days** (`i32`, days since 1970-01-01), the convention of
//! every `core` date utility; `daysSinceEpoch` converts an ISO string.

use crate::api::core::periods::JsFiscalConfig;
use crate::utils::input::{js_epoch_days, js_int, js_string};
use crate::utils::wire::js_date;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::dates::{
    DateExt, HolidayCalendar, calendar_by_id_strict, days_since_epoch as rust_days_since_epoch,
};
use wasm_bindgen::prelude::*;

/// Holiday calendar resolved from the built-in registry.
///
/// A calendar classifies dates as holidays or business days. `+`-joined
/// codes such as `"nyse+gblo"` resolve to the union calendar, on which a day
/// is a business day only when every member market is open.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const calendar = new core.HolidayCalendar("nyse");
/// calendar.isHoliday(core.createDate(2025, 1, 1)); // true
/// calendar.isBusinessDay(core.createDate(2025, 1, 6)); // true
/// calendar.toString(); // "nyse"
/// ```
#[wasm_bindgen(js_name = HolidayCalendar)]
#[derive(Clone)]
pub struct JsHolidayCalendar {
    /// Resolved registry calendar (built-in or interned union).
    calendar: &'static dyn HolidayCalendar,
    /// Canonical id (Rust `HolidayCalendar::calendar_id`).
    code: String,
}

#[wasm_bindgen(js_class = HolidayCalendar)]
impl JsHolidayCalendar {
    /// Resolve a calendar by its registry id.
    ///
    /// # Arguments
    ///
    /// * `code` - Built-in calendar id in any case (for example `"target2"`
    ///   or `"nyse"`; see `availableCalendars()`), or `+`-joined ids for a
    ///   union calendar (`"nyse+gblo"`).
    ///
    /// @returns The resolved `HolidayCalendar`.
    /// @throws `TypeError` (kind `invalid_type`) if `code` is not a string;
    /// `FinstackError` (kind `not_found`) naming close matches if `code` or a
    /// `+` member is not a registered calendar.
    /// @param code - Built-in calendar id in any case (for example `"target2"` or `"nyse"`; see `availableCalendars()`), or `+`-joined ids for a union calendar (`"nyse+gblo"`).
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "string")] code: JsValue,
    ) -> Result<JsHolidayCalendar, JsValue> {
        let code = js_string(&code, "code")?;
        let calendar = calendar_by_id_strict(&code).map_err(to_js_err)?;
        let code = calendar.calendar_id().ok_or_else(|| {
            to_js_err(finstack_quant_core::Error::Internal(
                "registered calendar missing identifier".into(),
            ))
        })?;
        Ok(Self { calendar, code })
    }

    /// Whether a date is a holiday on this calendar.
    ///
    /// # Arguments
    ///
    /// * `date` - Date as days since 1970-01-01.
    ///
    /// @returns `true` for a holiday; weekends follow the calendar's weekend rule.
    /// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
    /// `validation`) if it is outside the supported date range.
    /// @param date - Date as days since 1970-01-01.
    #[wasm_bindgen(js_name = isHoliday)]
    pub fn is_holiday(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    ) -> Result<bool, JsValue> {
        self.calendar
            .is_holiday(js_epoch_days(&date, "date")?)
            .map_err(to_js_err)
    }

    /// Whether the market is open on the date, including exceptional sessions.
    ///
    /// # Arguments
    ///
    /// * `date` - Date as days since 1970-01-01.
    ///
    /// @returns `true` when the market is open on `date`.
    /// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
    /// `validation`) if it is outside the supported date range.
    /// @param date - Date as days since 1970-01-01.
    #[wasm_bindgen(js_name = isBusinessDay)]
    pub fn is_business_day(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    ) -> Result<bool, JsValue> {
        self.calendar
            .is_business_day(js_epoch_days(&date, "date")?)
            .map_err(to_js_err)
    }

    /// Count business days in the half-open interval `[start, end)`.
    ///
    /// # Arguments
    ///
    /// * `start` - First date counted, as days since 1970-01-01.
    /// * `end` - Exclusive end date, as days since 1970-01-01.
    ///
    /// @returns Number of business days; `0` for an empty supported interval.
    /// @throws `TypeError` if a date is not an integer; `FinstackError` (kind
    /// `validation`) for reversed intervals or an uncovered counted date.
    /// @param start - First date counted, as days since 1970-01-01.
    /// @param end - Exclusive end date, as days since 1970-01-01.
    #[wasm_bindgen(js_name = countBusinessDays)]
    pub fn count_business_days(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] start: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] end: JsValue,
    ) -> Result<i32, JsValue> {
        self.calendar
            .count_business_days(js_epoch_days(&start, "start")?, js_epoch_days(&end, "end")?)
            .map_err(to_js_err)
    }

    /// Inclusive coverage intervals, intersected across the members of a joint calendar.
    ///
    /// @returns Sorted pairs of ISO dates. A null lower or upper endpoint extends
    /// to the date domain limit. Dates in gaps between pairs are unsupported.
    /// @throws Throws if the coverage pairs cannot be represented as a JavaScript array.
    #[wasm_bindgen(getter, js_name = supportedPeriods, unchecked_return_type = "Array<[string | null, string | null]>")]
    pub fn supported_periods(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.calendar.supported_periods())
    }

    /// Calendar metadata, or `undefined` for union calendars.
    ///
    /// @returns A plain object with the market ID, name, weekend-label setting
    /// and exact inclusive ISO `supported_periods`, or `undefined` for a joint calendar.
    /// @throws Throws if the metadata cannot be represented as a JavaScript object.
    #[wasm_bindgen(getter, js_name = metadata, unchecked_return_type = "CalendarMetadata | undefined")]
    pub fn metadata(&self) -> Result<JsValue, JsValue> {
        match self.calendar.metadata() {
            Some(metadata) => to_js_value(&metadata),
            None => Ok(JsValue::UNDEFINED),
        }
    }

    /// Canonical calendar id: the registry id, or the sorted `a+b` union form.
    ///
    /// @returns The id accepted by `new HolidayCalendar(code)`.
    #[wasm_bindgen(js_name = toString)]
    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        self.code.clone()
    }
}

/// Resolve a calendar code argument.
pub(crate) fn calendar_arg(
    value: &JsValue,
    label: &str,
) -> Result<&'static dyn HolidayCalendar, JsValue> {
    let code = js_string(value, label)?;
    calendar_by_id_strict(&code).map_err(to_js_err)
}

/// Convert an ISO-8601 date to epoch days (Rust `days_since_epoch`).
///
/// This is the bridge from the ISO strings used by curves and series to the
/// epoch-day numbers used by the `core` date utilities.
///
/// # Arguments
///
/// * `date` - Calendar date as strict ISO-8601 text (`"YYYY-MM-DD"`).
///
/// @returns Days since 1970-01-01 (negative before the epoch).
/// @throws `TypeError` (kind `invalid_type`) if `date` is not a string;
/// `FinstackError` (kind `validation`) if it is not a valid ISO date.
/// @param date - Calendar date as strict ISO-8601 text (`"YYYY-MM-DD"`).
#[wasm_bindgen(js_name = daysSinceEpoch)]
pub fn days_since_epoch(
    #[wasm_bindgen(unchecked_param_type = "string")] date: JsValue,
) -> Result<i32, JsValue> {
    Ok(rust_days_since_epoch(js_date(&date, "date")?))
}

/// Add business days on a holiday calendar (Rust `DateExt::add_business_days`).
///
/// # Arguments
///
/// * `date` - Start date as days since 1970-01-01.
/// * `n` - Signed number of business days to move; negative moves backward
///   and `0` returns `date` unchanged, even on a holiday.
/// * `calendar` - Registered holiday-calendar id (for example `"nyse"`, or a
///   `+`-joined union).
///
/// @returns The shifted date as epoch days.
/// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
/// `not_found`) for an unknown calendar, or kind `validation` if no business
/// day exists before the end of the supported date range.
/// @param date - Start date as days since 1970-01-01.
/// @param n - Signed number of business days to move; negative moves backward and `0` returns `date` unchanged, even on a holiday.
/// @param calendar - Registered holiday-calendar id (for example `"nyse"`, or a `+`-joined union).
#[wasm_bindgen(js_name = addBusinessDays)]
pub fn add_business_days(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] calendar: JsValue,
) -> Result<i32, JsValue> {
    let start = js_epoch_days(&date, "date")?;
    let n: i32 = js_int(&n, "n")?;
    let calendar = calendar_arg(&calendar, "calendar")?;
    start
        .add_business_days(n, calendar)
        .map(rust_days_since_epoch)
        .map_err(to_js_err)
}

/// Add weekdays, skipping Saturdays and Sundays only (Rust `DateExt::add_weekdays`).
///
/// # Arguments
///
/// * `date` - Start date as days since 1970-01-01.
/// * `n` - Signed number of weekdays to move; holidays are not considered.
///
/// @returns The shifted date as epoch days.
/// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
/// `validation`) if `date` is outside the supported range.
/// @param date - Start date as days since 1970-01-01.
/// @param n - Signed number of weekdays to move; holidays are not considered.
#[wasm_bindgen(js_name = addWeekdays)]
pub fn add_weekdays(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
) -> Result<i32, JsValue> {
    let start = js_epoch_days(&date, "date")?;
    let n: i32 = js_int(&n, "n")?;
    start
        .add_weekdays(n)
        .map(rust_days_since_epoch)
        .map_err(to_js_err)
}

/// Add calendar months, clamping to the last day of the target month (Rust
/// `DateExt::add_months`).
///
/// # Arguments
///
/// * `date` - Start date as days since 1970-01-01.
/// * `months` - Signed number of months to move (`Jan 31 + 1` gives the last
///   day of February).
///
/// @returns The shifted date as epoch days.
/// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
/// `validation`) if `date` is outside the supported range.
/// @param date - Start date as days since 1970-01-01.
/// @param months - Signed number of months to move (`Jan 31 + 1` gives the last day of February).
#[wasm_bindgen(js_name = addMonths)]
pub fn add_months(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] months: JsValue,
) -> Result<i32, JsValue> {
    let start = js_epoch_days(&date, "date")?;
    let months: i32 = js_int(&months, "months")?;
    start
        .add_months(months)
        .map(rust_days_since_epoch)
        .map_err(to_js_err)
}

/// Last calendar day of the date's month (Rust `DateExt::end_of_month`).
///
/// # Arguments
///
/// * `date` - Any date in the month, as days since 1970-01-01.
///
/// @returns The month-end date as epoch days.
/// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
/// `validation`) if it is outside the supported range.
/// @param date - Any date in the month, as days since 1970-01-01.
#[wasm_bindgen(js_name = endOfMonth)]
pub fn end_of_month(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
) -> Result<i32, JsValue> {
    Ok(rust_days_since_epoch(
        js_epoch_days(&date, "date")?.end_of_month(),
    ))
}

/// Whether a date falls on a Saturday or Sunday (Rust `DateExt::is_weekend`).
///
/// # Arguments
///
/// * `date` - Date as days since 1970-01-01.
///
/// @returns `true` on Saturday or Sunday.
/// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
/// `validation`) if it is outside the supported range.
/// @param date - Date as days since 1970-01-01.
#[wasm_bindgen(js_name = isWeekend)]
pub fn is_weekend(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
) -> Result<bool, JsValue> {
    Ok(js_epoch_days(&date, "date")?.is_weekend())
}

/// Calendar quarter of a date (Rust `DateExt::quarter`).
///
/// # Arguments
///
/// * `date` - Date as days since 1970-01-01.
///
/// @returns The quarter number, `1` through `4`.
/// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
/// `validation`) if it is outside the supported range.
/// @param date - Date as days since 1970-01-01.
#[wasm_bindgen(js_name = quarter)]
pub fn quarter(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
) -> Result<u8, JsValue> {
    Ok(js_epoch_days(&date, "date")?.quarter())
}

/// Fiscal year containing a date (Rust `DateExt::fiscal_year`).
///
/// # Arguments
///
/// * `date` - Date as days since 1970-01-01.
/// * `config` - Fiscal-year start month and day that decide which fiscal
///   year the date belongs to (for example `new FiscalConfig(10, 1)` for a 1 October opening).
///
/// @returns The fiscal year the date falls in.
/// @throws `TypeError` if `date` is not an integer; `FinstackError` (kind
/// `validation`) if it is outside the supported range.
/// @param date - Date as days since 1970-01-01.
/// @param config - Fiscal-year start month and day that decide which fiscal year the date belongs to (for example `new FiscalConfig(10, 1)` for a 1 October opening).
#[wasm_bindgen(js_name = fiscalYear)]
pub fn fiscal_year(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    config: &JsFiscalConfig,
) -> Result<i32, JsValue> {
    Ok(js_epoch_days(&date, "date")?.fiscal_year(config.inner))
}

/// Whole months from `date` to `other` (Rust `DateExt::months_until`).
///
/// # Arguments
///
/// * `date` - Start date as days since 1970-01-01.
/// * `other` - End date as days since 1970-01-01.
///
/// @returns Completed months: the greatest `k >= 0` with `addMonths(date, k) <= other`,
/// each candidate taken from the original `date` with last-valid-day clamping.
/// @throws `TypeError` if a date is not an integer; `FinstackError` (kind
/// `validation`) if a date is outside the supported range or `other` precedes
/// `date`.
/// @param date - Start date as days since 1970-01-01.
/// @param other - End date as days since 1970-01-01.
#[wasm_bindgen(js_name = monthsUntil)]
pub fn months_until(
    #[wasm_bindgen(unchecked_param_type = "number")] date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] other: JsValue,
) -> Result<u32, JsValue> {
    js_epoch_days(&date, "date")?
        .months_until(js_epoch_days(&other, "other")?)
        .map_err(to_js_err)
}
