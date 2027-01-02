//! WASM binding for `finstack_quant_core::market_data::term_structures::ForwardCurve`.

use crate::utils::input::{from_js_json, js_f64, js_f64_seq, js_opt_string, js_string};
use std::sync::Arc;

use super::curve_args::js_compounding;
use crate::utils::wire::{js_date, js_dated_values, js_parse};
use crate::utils::{date_to_iso, parse_iso_date, to_js_err};
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::ForwardCurve as RustForwardCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

use crate::api::core::curve_args::{TimePoint, flat_pairs, js_time_point};
use crate::api::core::market_discount::JsDiscountCurve;

/// Named constructor options for `ForwardCurve`; unknown keys are rejected.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ForwardCurveOptions {
    id: String,
    base_date: String,
    knots: Vec<f64>,
    interp: String,
    extrapolation: String,
    day_count: String,
    #[serde(default)]
    calendar_id: Option<String>,
    #[serde(default)]
    index_tenor: Option<String>,
}

/// Projection-factor curve for one floating-rate index.
///
/// Stores strictly positive projection factors `P_x(t)` at knot times in
/// years from `baseDate`, with `P_x(0) = 1`. The growth `P_x(t1) / P_x(t2)`
/// over an index period drives its projected fixing; `rateBetween` converts
/// it to a simple rate on an explicit contractual accrual fraction. All curve
/// conventions (`interp`, `extrapolation`, and `dayCount`) must be specified
/// explicitly.
///
/// @example
/// ```typescript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// const curve = new core.ForwardCurve({
///   id: "USD-SOFR-3M",
///   baseDate: "2026-01-02",
///   knots: [0, 1, 1, Math.exp(-0.04)],
///   interp: "log_linear",
///   extrapolation: "extend",
///   dayCount: "act_360",
///   indexTenor: "3M",
/// });
/// console.log(curve.rateBetween(0, 0.25, 0.25));
/// ```
#[wasm_bindgen(js_name = ForwardCurve)]
pub struct JsForwardCurve {
    pub(crate) inner: Arc<RustForwardCurve>,
}

impl JsForwardCurve {
    pub(crate) fn from_inner(curve: RustForwardCurve) -> Self {
        Self {
            inner: Arc::new(curve),
        }
    }

    fn build(options: ForwardCurveOptions) -> Result<JsForwardCurve, JsValue> {
        let base = parse_iso_date(&options.base_date)?;
        let pairs = flat_pairs(&options.knots, "knots")?;
        let interp = options.interp.parse::<InterpStyle>().map_err(to_js_err)?;
        let extrapolation = options
            .extrapolation
            .parse::<ExtrapolationPolicy>()
            .map_err(to_js_err)?;
        let day_count = options.day_count.parse::<DayCount>().map_err(to_js_err)?;
        let index_tenor = options
            .index_tenor
            .as_deref()
            .map(Tenor::parse)
            .transpose()
            .map_err(to_js_err)?;

        RustForwardCurve::builder(options.id)
            .base_date(base)
            .knots(pairs)
            .calendar_id_opt(options.calendar_id)
            .index_tenor_opt(index_tenor)
            .interp(interp)
            .extrapolation(extrapolation)
            .day_count(day_count)
            .build()
            .map(Self::from_inner)
            .map_err(to_js_err)
    }
}

wasm_getters!(JsForwardCurve, ForwardCurve |s| {
    /// Curve identifier.
    id -> String = s.inner.id().as_str().to_string();
    /// Base date as ISO string.
    base_date as baseDate -> String = date_to_iso(s.inner.base_date());
    /// Accrual tenor of the projected index (for example `"3M"`), or `undefined` when not recorded.
    index_tenor as indexTenor -> Option<String> =
        s.inner.index_tenor().map(|tenor| tenor.to_string());
    /// Knot times in years from `baseDate`, ascending and starting at `0`.
    knots -> Box<[f64]> = s.inner.knots().into();
    /// Locate zero-rate shock buckets on the complete original grid,
    /// including historical pillars omitted from a conditioned view.
    /// A zero coordinate shapes interpolation but cannot receive an exact
    /// zero-rate shock.
    ///
    /// @returns Signed source year fractions relative to the conditioning reference in strictly increasing order.
    /// @throws FinstackError - If the translated source coordinates lose strict ordering.
    bucket_times as bucketTimes -> Result<Box<[f64]>, JsValue> = s.inner.bucket_times().map(Vec::into_boxed_slice).map_err(to_js_err);
    /// Projection factors at the knots, aligned with `knots` (`1` at `t = 0`).
    factors -> Box<[f64]> = s.inner.factors().into();
    /// Day-count convention label (e.g. `"act_360"`).
    day_count as dayCount -> String = s.inner.day_count().to_string();
    /// Registered holiday calendar of the curve's time axis (for example
    /// `"brbd"` on a `"bus_252"` curve), or `undefined` when none is set.
    calendar_id as calendarId -> Option<String> = s.inner.calendar_id().map(str::to_owned);
    /// Interpolation style label (e.g. `"log_linear"`).
    interp_style as interpStyle -> String = s.inner.interp_style().to_string();
    /// Extrapolation policy label (e.g. `"extend"`).
    extrapolation -> String = s.inner.extrapolation().to_string();
    /// Historical curve construction inputs. An explicit `benchmark` origin
    /// carries transcribed observations. A `fit` records original output,
    /// dependency states and quote residuals per unit of notional. Replay
    /// requalifies this history against the source market before use.
    ///
    /// The same object found under `rate_calibration` in `toJson()`: currency,
    /// method, curve day count, OIS compounding, curve role and the complete
    /// typed quote set (rates and spreads as decimals, futures as prices).
    ///
    /// @returns The `RateCalibrationRecipe` object, or `undefined` for a curve that was built directly rather than produced by a calibration step.
    /// @throws FinstackError - If the recipe cannot be converted to a JavaScript object.
    rate_calibration as rateCalibration returns "RateCalibrationRecipe | undefined"
        -> Result<JsValue, JsValue> = match s.inner.rate_calibration() {
        Some(recipe) => crate::utils::to_js_value(recipe),
        None => Ok(JsValue::UNDEFINED),
    };
});

#[wasm_bindgen(js_class = ForwardCurve)]
impl JsForwardCurve {
    /// Construct a forward curve from named options.
    ///
    /// @returns The constructed `ForwardCurve`.
    /// @throws `TypeError` (kind `invalid_type`) if `options` is not a JSON
    /// string or plain object; `FinstackError` (kind `validation`) for an
    /// unknown, missing, or mistyped key, an odd `knots` length, a malformed
    /// date or tenor, an unknown interpolation/extrapolation/day-count name,
    /// or non-positive, unsorted or duplicated knots.
    /// @param options - ForwardCurveOptions object (or its JSON text) with `id`, `baseDate`, `knots` (flat time/projection-factor pairs), `interp`, `extrapolation`, `dayCount`, optional `calendarId`, and optional `indexTenor`. Unknown keys are rejected.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "ForwardCurveOptions | string")] options: JsValue,
    ) -> Result<JsForwardCurve, JsValue> {
        Self::build(from_js_json(&options, "options")?)
    }

    /// Construct a flat continuously-compounded projection curve (Rust
    /// `ForwardCurve::flat`).
    ///
    /// @returns A log-linear `ForwardCurve` through the unit origin and rounded one-year factor, with `"extend"` tails and no `indexTenor`.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
    /// `validation`) if `baseDate` is not an ISO date, `dayCount` is unknown or
    /// requires a calendar, or the rate is non-finite. Kind `computation`
    /// indicates an unrepresentable one-year factor.
    /// @param id - Curve identifier stored on the curve.
    /// @param baseDate - ISO-8601 valuation date anchoring `t = 0`.
    /// @param continuousRate - Continuously-compounded projection zero rate as a decimal (`0.04` is 4%).
    /// @param dayCount - Explicit curve day-count convention label (for example `"act_360"`).
    #[wasm_bindgen(js_name = flat)]
    pub fn flat(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(js_name = "continuousRate", unchecked_param_type = "number")]
        continuous_rate: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
    ) -> Result<JsForwardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = js_date(&base_date, "baseDate")?;
        let continuous_rate = js_f64(&continuous_rate, "continuousRate")?;
        let day_count = js_parse::<DayCount>(&day_count, "dayCount")?;
        RustForwardCurve::flat(id, base_date, continuous_rate, day_count)
            .map(Self::from_inner)
            .map_err(to_js_err)
    }

    /// Promote a discount curve into a projection curve without refitting
    /// (Rust `ForwardCurve::from_discount_curve`).
    ///
    /// The forward curve reuses the discount curve's factors, interpolator,
    /// day count, calendar, tail policy and any retained shock, so `df(t)`
    /// matches `discount.df(t)` everywhere.
    ///
    /// @returns A `ForwardCurve` sharing `discount`'s factor function.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
    /// `validation`) for a malformed `indexTenor`.
    /// @param id - Identifier of the resulting forward curve.
    /// @param discount - Source `DiscountCurve` whose factor state is copied; its calibration recipe is dropped.
    /// @param indexTenor - Optional accrual tenor of the projected index (for example `"3M"`); omitted leaves the curve without index-period metadata.
    #[wasm_bindgen(js_name = fromDiscountCurve)]
    pub fn from_discount_curve(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        discount: &JsDiscountCurve,
        #[wasm_bindgen(
            js_name = "indexTenor",
            unchecked_optional_param_type = "string | null"
        )]
        index_tenor: Option<JsValue>,
    ) -> Result<JsForwardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let index_tenor = js_opt_string(index_tenor.as_ref(), "indexTenor")?
            .as_deref()
            .map(Tenor::parse)
            .transpose()
            .map_err(to_js_err)?;
        Ok(Self::from_inner(RustForwardCurve::from_discount_curve(
            id,
            &discount.inner,
            index_tenor,
        )))
    }

    /// Construct a forward curve from zero rates (Rust `ForwardCurve::from_zero_rates`).
    ///
    /// @returns Forward curve whose projection factors reproduce every zero rate.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`)
    /// for empty/odd/unsorted `points`, a malformed date, an unknown label, or invalid zero rates. Kind `computation` indicates an unrepresentable factor.
    /// @param id - Curve identifier stored on the curve.
    /// @param baseDate - ISO-8601 valuation date anchoring `t = 0`.
    /// @param points - Flat `[t0, z0, t1, z1, …]` array: strictly increasing times in years and zero rates as decimals (`0.04` is 4%).
    /// @param compounding - Zero-rate compounding: a value from `compoundingPeriodic`, or one of the labels `"continuous"`, `"simple"`, `"semi_annual"`, `"quarterly"`, `"monthly"` and `"periodic(n)"` with `n` periods per year.
    /// @param dayCount - Explicit curve day-count convention label.
    /// @param interp - Explicit interpolation style label.
    /// @param extrapolation - Explicit tail extrapolation policy: `"flat"`, `"extend"` or `"error"`, which rejects queries outside the pillar range.
    #[wasm_bindgen(js_name = fromZeroRates)]
    pub fn from_zero_rates(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] points: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Compounding | string")] compounding: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] interp: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] extrapolation: JsValue,
    ) -> Result<JsForwardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = js_date(&base_date, "baseDate")?;
        let points = flat_pairs(&js_f64_seq(&points, "points")?, "points")?;
        let compounding = js_compounding(&compounding)?;
        let day_count = js_parse::<DayCount>(&day_count, "dayCount")?;
        let interp = js_parse::<InterpStyle>(&interp, "interp")?;
        let extrapolation = js_parse::<ExtrapolationPolicy>(&extrapolation, "extrapolation")?;
        RustForwardCurve::from_zero_rates(
            id,
            base_date,
            &points,
            compounding,
            day_count,
            interp,
            extrapolation,
        )
        .map(Self::from_inner)
        .map_err(to_js_err)
    }

    /// Construct a forward curve from dated projection factors (Rust `ForwardCurve::from_dates`).
    ///
    /// @returns Curve with one pillar per dated point.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`) for empty `points`, a malformed date, an unknown label, or invalid projection factors.
    /// @param id - Curve identifier stored on the curve.
    /// @param baseDate - ISO-8601 valuation date anchoring `t = 0`.
    /// @param points - Array of `[isoDate, factor]` pairs with strictly increasing dates on or after `baseDate` and strictly positive projection factors.
    /// @param dayCount - Explicit day count converting dates to curve time.
    /// @param interp - Explicit interpolation style label.
    /// @param extrapolation - Explicit tail extrapolation policy: `"flat"`, `"extend"` or `"error"`, which rejects queries outside the pillar range.
    /// @param calendarId - Optional registered holiday calendar identifier, required for calendar-dependent day counts such as `"bus_252"`.
    #[wasm_bindgen(js_name = fromDates)]
    pub fn from_dates(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, number])[] | string")]
        points: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] interp: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] extrapolation: JsValue,
        #[wasm_bindgen(js_name = "calendarId", unchecked_optional_param_type = "string")]
        calendar_id: Option<JsValue>,
    ) -> Result<JsForwardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = js_date(&base_date, "baseDate")?;
        let points = js_dated_values(&points, "points")?;
        let day_count = js_parse::<DayCount>(&day_count, "dayCount")?;
        let interp = js_parse::<InterpStyle>(&interp, "interp")?;
        let extrapolation = js_parse::<ExtrapolationPolicy>(&extrapolation, "extrapolation")?;
        let calendar_id = calendar_id
            .as_ref()
            .map(|cal| js_string(cal, "calendarId"))
            .transpose()?;
        RustForwardCurve::from_dates(
            id,
            base_date,
            &points,
            day_count,
            interp,
            extrapolation,
            calendar_id.as_deref(),
        )
        .map(Self::from_inner)
        .map_err(to_js_err)
    }

    /// Projection factor `P_x(t)` at year fraction `t` or on an ISO-8601 date.
    ///
    /// @returns Unitless, strictly positive projection factor (`1` at `t = 0`).
    /// @throws `TypeError` if `t` is neither a number nor a string;
    /// `FinstackError` (kind `validation`) for a malformed date, a non-finite
    /// time, an out-of-range `"error"` tail query, or a year fraction that
    /// cannot be computed.
    /// @param t - Time from `baseDate` in years (`number`) or an ISO-8601 target date (`"YYYY-MM-DD"`, converted with the curve day count); times before the base date follow the tail policy.
    pub fn df(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] t: JsValue,
    ) -> Result<f64, JsValue> {
        match js_time_point(&t, "t")? {
            TimePoint::Years(t) => self.inner.df(t).map_err(to_js_err),
            TimePoint::Date(d) => self.inner.df_on_date(d).map_err(to_js_err),
        }
    }

    /// Relative projection factor between two dates, `P_x(toDate) / P_x(fromDate)`
    /// (Rust `ForwardCurve::df_between_dates`).
    ///
    /// @returns Unitless relative projection factor (`1` when equal).
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`)
    /// for a malformed date or factor admission failure.
    /// @param fromDate - ISO-8601 start date of the projection interval.
    /// @param toDate - ISO-8601 end date of the projection interval.
    #[wasm_bindgen(js_name = dfBetweenDates)]
    pub fn df_between_dates(
        &self,
        #[wasm_bindgen(js_name = "fromDate", unchecked_param_type = "string")] from_date: JsValue,
        #[wasm_bindgen(js_name = "toDate", unchecked_param_type = "string")] to_date: JsValue,
    ) -> Result<f64, JsValue> {
        let from_date = js_date(&from_date, "fromDate")?;
        let to_date = js_date(&to_date, "toDate")?;
        self.inner
            .df_between_dates(from_date, to_date)
            .map_err(to_js_err)
    }

    /// Simple forward rate over `[t1, t2]` on a contractual accrual fraction.
    ///
    /// Evaluates `(P_x(t1) / P_x(t2) - 1) / accrualYearFraction`. The interval
    /// endpoints are curve times; the accrual fraction is the index's own
    /// day-count fraction for the same dated period, which may differ from
    /// `t2 - t1` when the index and curve conventions differ.
    ///
    /// @returns Simple forward rate as a decimal, annualized on `accrualYearFraction`.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
    /// `validation`) if the interval is empty, reversed or non-finite, the
    /// accrual fraction is not finite and positive, or a factor or the rate
    /// cannot be computed.
    /// @param t1 - Start year fraction from `baseDate` on the curve day count.
    /// @param t2 - End year fraction on the same basis; finite and greater than `t1`.
    /// @param accrualYearFraction - Strictly positive accrual year fraction of the index period under its contractual day count (for example `91 / 360`).
    #[wasm_bindgen(js_name = rateBetween)]
    pub fn rate_between(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t1: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] t2: JsValue,
        #[wasm_bindgen(js_name = "accrualYearFraction", unchecked_param_type = "number")]
        accrual_year_fraction: JsValue,
    ) -> Result<f64, JsValue> {
        let t1 = js_f64(&t1, "t1")?;
        let t2 = js_f64(&t2, "t2")?;
        let accrual_year_fraction = js_f64(&accrual_year_fraction, "accrualYearFraction")?;
        self.inner
            .rate_between(t1, t2, accrual_year_fraction)
            .map_err(to_js_err)
    }

    /// Simple forward rate over date interval `[start, end]` on a contractual accrual fraction
    /// (Rust `ForwardCurve::rate_between_dates`).
    ///
    /// @returns Simple forward rate as a decimal, annualized on `accrualYearFraction`.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`)
    /// if `end <= start`, mapped coordinates reverse order, `accrualYearFraction` is not finite and positive, or factors/rate fail admission.
    /// @param start - ISO-8601 period start date, before `end`.
    /// @param end - ISO-8601 exclusive period end date strictly after `start`.
    /// @param accrualYearFraction - Strictly positive accrual year fraction of the index period under its contractual day count.
    #[wasm_bindgen(js_name = rateBetweenDates)]
    pub fn rate_between_dates(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] start: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] end: JsValue,
        #[wasm_bindgen(js_name = "accrualYearFraction", unchecked_param_type = "number")]
        accrual_year_fraction: JsValue,
    ) -> Result<f64, JsValue> {
        let start = js_date(&start, "start")?;
        let end = js_date(&end, "end")?;
        let accrual_year_fraction = js_f64(&accrual_year_fraction, "accrualYearFraction")?;
        self.inner
            .rate_between_dates(start, end, accrual_year_fraction)
            .map_err(to_js_err)
    }

    /// Tabulate the simple forward rates of this curve and `moved` over the same date periods
    /// (Rust `ForwardCurve::rate_change_table`).
    ///
    /// Both curves use `rateBetweenDates` with the same accrual year fraction, so the change is the
    /// basis between the two projections over each period.
    ///
    /// @param moved - The curve to compare against this one, for example an index projection curve.
    /// @param periods - `[start, end]` ISO-8601 date pairs with `end` after `start`, in row order.
    /// @param dayCount - Contractual accrual day-count label of the index, for example `"act_360"`.
    /// @returns `TableEnvelope` with columns `start`, `end`, `rate`, `moved_rate` (simple annual decimals) and `rate_change_bp` (`moved_rate` less `rate` in basis points).
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`) for a period that does not end after it starts, an unknown day count, or a period either curve cannot project.
    #[wasm_bindgen(js_name = rateChangeTable, unchecked_return_type = "TableEnvelope")]
    pub fn rate_change_table(
        &self,
        moved: &JsForwardCurve,
        #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, string])[]")]
        periods: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
    ) -> Result<JsValue, JsValue> {
        let periods = from_js_json::<Vec<(String, String)>>(&periods, "periods")?
            .iter()
            .map(|(start, end)| Ok((parse_iso_date(start)?, parse_iso_date(end)?)))
            .collect::<Result<Vec<_>, JsValue>>()?;
        let day_count = js_parse::<DayCount>(&day_count, "dayCount")?;
        let table = self
            .inner
            .rate_change_table(&moved.inner, &periods, day_count)
            .map_err(to_js_err)?;
        crate::utils::to_js_table_numeric(&table)
    }

    /// Instantaneous projection forward `-P_x'(t) / P_x(t)` at year fraction `t`.
    ///
    /// @returns Continuously-compounded instantaneous forward rate as a decimal.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind
    /// `validation`) if `t` is non-finite, the factor at `t` cannot be
    /// evaluated, or the derivative overflows.
    /// @param t - Curve time in years from `baseDate`; at a knot a one-sided derivative of the interpolator is used.
    #[wasm_bindgen(js_name = instantaneousForward)]
    pub fn instantaneous_forward(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
    ) -> Result<f64, JsValue> {
        let t = js_f64(&t, "t")?;
        self.inner.instantaneous_forward(t).map_err(to_js_err)
    }
}

json_round_trip!(JsForwardCurve, ForwardCurve, arc);

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> ForwardCurveOptions {
        ForwardCurveOptions {
            id: "USD-3M".into(),
            base_date: "2024-01-15".into(),
            knots: vec![0.5, 0.980_198_673_306_755_3, 1.0, 0.955_997_481_833_1],
            interp: "log_linear".into(),
            extrapolation: "extend".into(),
            day_count: "act_360".into(),
            calendar_id: None,
            index_tenor: Some("3M".into()),
        }
    }

    #[test]
    fn forward_curve_new_and_accessors() {
        let curve = JsForwardCurve::build(options()).expect("forward curve");
        assert_eq!(curve.id(), "USD-3M");
        assert_eq!(curve.base_date(), "2024-01-15");
        assert_eq!(curve.index_tenor().as_deref(), Some("3M"));
        assert!((curve.inner.df(1.0).expect("df") - 0.955_997_481_833_1).abs() < 1e-15);
    }

    #[test]
    fn forward_curve_accessors_and_json() {
        let curve = JsForwardCurve::build(options()).expect("forward curve");
        assert_eq!(&*curve.knots(), &[0.0, 0.5, 1.0]);
        assert_eq!(curve.factors()[0], 1.0);
        let back: RustForwardCurve =
            serde_json::from_str(&curve.to_json().expect("json")).expect("parse");
        assert_eq!(back.knots(), curve.inner.knots());
        assert_eq!(back.factors(), curve.inner.factors());
        assert_eq!(back.index_tenor(), curve.inner.index_tenor());
    }
}
