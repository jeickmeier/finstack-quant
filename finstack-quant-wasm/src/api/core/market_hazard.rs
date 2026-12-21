//! WASM binding for `finstack_quant_core::market_data::term_structures::HazardCurve`.

use crate::utils::input::{from_js_json, js_f64, js_f64_seq, js_string, js_string_seq};
use std::sync::Arc;

use crate::api::core::currency::JsCurrency;
use crate::utils::wire::{js_date, parse_label};
use crate::utils::{date_to_iso, parse_iso_date, parse_iso_dates, to_js_err};
use finstack_quant_core::currency::Currency as RustCurrency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::HazardCurve as RustHazardCurve;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

use crate::api::core::curve_args::{TimePoint, flat_pairs, js_time_point};

/// Credit hazard-rate curve for default-probability modelling.
///
/// Built from `(time, hazard_rate)` pillars where `time` is a strictly positive
/// ending year fraction from `baseDate` and `hazard_rate` is the instantaneous
/// default intensity `λ(t)`. Survival is `S(t) = exp(-∫₀ᵗ λ(u) du)`.
///
/// @example
/// ```javascript
/// import init, { core } from "finstack-quant-wasm";
/// await init();
/// // Flat 200bp hazard rate, 40% recovery.
/// const hz = new core.HazardCurve({
///   id: "ACME-HZD",
///   baseDate: "2025-01-02",
///   knots: [1.0, 0.02, 30.0, 0.02],
///   recoveryRate: 0.4,
///   dayCount: "act_365f",
/// });
/// hz.sp(5.0);          // survival probability at 5y
/// hz.hazardRate(5.0);  // instantaneous hazard rate at 5y
/// const copy = core.HazardCurve.fromJson(hz.toJson());
/// ```
#[wasm_bindgen(js_name = HazardCurve)]
pub struct JsHazardCurve {
    pub(crate) inner: Arc<RustHazardCurve>,
}

/// Named constructor options for `HazardCurve`; unknown keys are rejected.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HazardCurveOptions {
    id: String,
    base_date: String,
    knots: Vec<f64>,
    recovery_rate: f64,
    day_count: String,
    #[serde(default)]
    calendar_id: Option<String>,
    #[serde(default)]
    issuer: Option<String>,
    #[serde(default)]
    seniority: Option<String>,
    #[serde(default)]
    currency: Option<String>,
}

impl JsHazardCurve {
    fn from_inner(curve: RustHazardCurve) -> Self {
        Self {
            inner: Arc::new(curve),
        }
    }

    fn build(options: HazardCurveOptions) -> Result<JsHazardCurve, JsValue> {
        let day_count = options.day_count.parse::<DayCount>().map_err(to_js_err)?;
        let mut builder = RustHazardCurve::builder(options.id)
            .base_date(parse_iso_date(&options.base_date)?)
            .day_count(day_count)
            .calendar_id_opt(options.calendar_id)
            .knots(flat_pairs(&options.knots, "knots")?)
            .recovery_rate(options.recovery_rate);
        if let Some(issuer) = options.issuer {
            builder = builder.issuer(issuer);
        }
        if let Some(seniority) = options.seniority.as_deref() {
            builder = builder.seniority(parse_label(seniority)?);
        }
        if let Some(currency) = options.currency.as_deref() {
            builder = builder.currency(currency.parse::<RustCurrency>().map_err(to_js_err)?);
        }
        builder.build().map(Self::from_inner).map_err(to_js_err)
    }
}

#[wasm_bindgen(js_class = HazardCurve)]
impl JsHazardCurve {
    /// Construct an annual default-intensity curve from dated segment ends.
    /// @param id - Market source identifier.
    /// @param baseDate - ISO-8601 date defining zero curve time.
    /// @param points - ISO date and quote pairs. Strictly increasing segment end dates after the base date. Each intensity applies to the interval ending at its date. Annual default intensities as finite nonnegative decimal rates.
    /// @param dayCount - Date-to-year-fraction convention such as act_365f.
    /// @param recoveryRate - Recovered fraction of par in [0, 1].
    /// @param calendarId - Holiday calendar, required for calendar-dependent day counts.
    /// @returns The validated curve on the supplied clock.
    /// @throws TypeError for mistyped fields or FinstackError for invalid curves or clock conventions.
    #[wasm_bindgen(js_name = fromDates)]
    pub fn from_dates(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, number])[] | string")]
        points: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
        #[wasm_bindgen(js_name = "calendarId", unchecked_optional_param_type = "string")]
        calendar_id: Option<JsValue>,
    ) -> Result<JsHazardCurve, JsValue> {
        let points = from_js_json::<Vec<(String, f64)>>(&points, "points")?
            .into_iter()
            .map(|(date, quote)| Ok((parse_iso_date(&date)?, quote)))
            .collect::<Result<Vec<_>, JsValue>>()?;
        let calendar_id = calendar_id
            .as_ref()
            .map(|id| js_string(id, "calendarId"))
            .transpose()?;
        RustHazardCurve::from_dates(
            js_string(&id, "id")?,
            js_date(&base_date, "baseDate")?,
            &points,
            js_string(&day_count, "dayCount")?
                .parse::<DayCount>()
                .map_err(to_js_err)?,
            js_f64(&recovery_rate, "recoveryRate")?,
            calendar_id.as_deref(),
        )
        .map(Self::from_inner)
        .map_err(to_js_err)
    }

    /// Construct a hazard curve from named options.
    ///
    /// # Arguments
    ///
    /// * `options` - HazardCurveOptions object (or its JSON text) with: `id`
    ///   (curve identifier, the `MarketContext` lookup key); `baseDate`
    ///   (ISO-8601 `"YYYY-MM-DD"`; knot times are year fractions from it under
    ///   `dayCount`); `knots` (flat `[t0, lambda0, t1, lambda1, …]` array or
    ///   typed array, strictly positive increasing ending times `t > 0` in
    ///   years, `lambda` a finite non-negative annual default intensity as a
    ///   decimal); `recoveryRate` (required recovery on default, decimal in
    ///   `[0, 1]`); `dayCount` (explicit day-count convention label, e.g.
    ///   `"act_365f"` or `"bus_252"`); and optional `calendarId` (required with
    ///   `"bus_252"`), `issuer`, `seniority` (`"senior_secured"`, `"senior"`,
    ///   `"subordinated"`, `"junior"`), and `currency` (ISO-4217 code of the
    ///   protection leg). Unknown keys are rejected.
    ///
    /// @returns The constructed `HazardCurve`.
    /// @throws `TypeError` (kind `invalid_type`) if `options` is not a JSON
    /// string or plain object, or holds a non-finite number; `FinstackError`
    /// (kind `validation`) for an unknown, missing, or mistyped key, an
    /// odd-length `knots`, non-positive/non-increasing knot times, a malformed
    /// date, an unknown label, or `recoveryRate` outside `[0, 1]`.
    /// @param options - HazardCurveOptions object (or its JSON text) with `id`, `baseDate`, `knots`, `recoveryRate`, `dayCount`, and optional `calendarId`, `issuer`, `seniority`, and `currency`. Unknown keys are rejected.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "HazardCurveOptions | string")] options: JsValue,
    ) -> Result<JsHazardCurve, JsValue> {
        Self::build(from_js_json(&options, "options")?)
    }

    /// Construct a flat (constant-intensity) hazard curve (Rust `HazardCurve::flat`).
    ///
    /// # Arguments
    ///
    /// * `id` - Curve identifier stored on the curve.
    /// * `base_date` - ISO-8601 valuation date anchoring `t = 0`.
    /// * `hazard_rate` - Constant annual default intensity as a decimal (`0.02` is 2%).
    /// * `recovery_rate` - Recovery on default as a decimal fraction in `[0, 1]`.
    /// * `day_count` - Explicit curve day-count convention label (for example `"act_365f"`).
    ///
    /// @returns Curve with `sp(t) === Math.exp(-hazardRate * t)`.
    /// @throws If `baseDate` is not an ISO date, `dayCount` is unknown or
    /// unsupported, `hazardRate` is non-finite or negative, or `recoveryRate`
    /// is outside `[0, 1]`.
    /// @param id - Curve identifier stored on the curve.
    /// @param baseDate - ISO-8601 valuation date anchoring `t = 0`.
    /// @param hazardRate - Constant annual default intensity as a decimal (`0.02` is 2%).
    /// @param recoveryRate - Recovery on default as a decimal fraction in `[0, 1]`.
    /// @param dayCount - Explicit curve day-count convention label.
    #[wasm_bindgen(js_name = flat)]
    pub fn flat(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(js_name = "hazardRate", unchecked_param_type = "number")]
        hazard_rate: JsValue,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
    ) -> Result<JsHazardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = js_date(&base_date, "baseDate")?;
        let hazard_rate = js_f64(&hazard_rate, "hazardRate")?;
        let recovery_rate = js_f64(&recovery_rate, "recoveryRate")?;
        let day_count = js_string(&day_count, "dayCount")?
            .parse::<DayCount>()
            .map_err(to_js_err)?;
        RustHazardCurve::flat(id, base_date, hazard_rate, recovery_rate, day_count)
            .map(Self::from_inner)
            .map_err(to_js_err)
    }

    /// Construct a hazard curve from survival-probability pillars (Rust
    /// `HazardCurve::from_survival_probs`).
    ///
    /// # Arguments
    ///
    /// * `id` - Curve identifier stored on the curve.
    /// * `base_date` - ISO-8601 valuation date anchoring `t = 0`.
    /// * `points` - Flat `[t0, s0, t1, s1, …]` array: times in years and
    ///   survival probabilities in `(0, 1]`, non-increasing in time; an
    ///   optional `t = 0` pillar must be `1.0`, and at least one `t > 0`
    ///   pillar is required.
    /// * `recovery_rate` - Recovery on default as a decimal fraction in `[0, 1]`.
    /// * `day_count` - Explicit curve day-count convention label.
    ///
    /// @returns Piecewise-constant hazard curve reproducing every pillar.
    /// @throws If `points` is empty or odd-length, `dayCount` is unknown or
    /// unsupported, a probability is outside `(0, 1]` or increases with time,
    /// or `recoveryRate` is outside `[0, 1]`.
    /// @param id - Curve identifier stored on the curve.
    /// @param baseDate - ISO-8601 valuation date anchoring `t = 0`.
    /// @param points - Flat `[t0, s0, t1, s1, …]` array: times in years and survival probabilities in `(0, 1]`, non-increasing in time.
    /// @param recoveryRate - Recovery on default as a decimal fraction in `[0, 1]`.
    /// @param dayCount - Explicit curve day-count convention label.
    #[wasm_bindgen(js_name = fromSurvivalProbs)]
    pub fn from_survival_probs(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(js_name = "baseDate", unchecked_param_type = "string")] base_date: JsValue,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] points: JsValue,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
        #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "string")] day_count: JsValue,
    ) -> Result<JsHazardCurve, JsValue> {
        let id = js_string(&id, "id")?;
        let base_date = js_date(&base_date, "baseDate")?;
        let points = flat_pairs(&js_f64_seq(&points, "points")?, "points")?;
        let recovery_rate = js_f64(&recovery_rate, "recoveryRate")?;
        let day_count = js_string(&day_count, "dayCount")?
            .parse::<DayCount>()
            .map_err(to_js_err)?;
        RustHazardCurve::from_survival_probs(id, base_date, &points, recovery_rate, day_count)
            .map(Self::from_inner)
            .map_err(to_js_err)
    }

    /// Survival probability `S(t)` at year fraction `t` or on an ISO-8601 date.
    ///
    /// # Arguments
    ///
    /// * `t` - Time from the curve base date in years (`number`) or an ISO-8601
    ///   target date (`"YYYY-MM-DD"`, converted with the curve day count).
    ///
    /// @returns The probability of surviving from the base date through `t`, in `[0, 1]`.
    /// @throws `TypeError` if `t` is neither a number nor a string;
    /// `FinstackError` (kind `validation`) for a malformed date or a year
    /// fraction that cannot be computed.
    /// @param t - Time from the curve base date in years (`number`) or an ISO-8601 target date (`"YYYY-MM-DD"`, converted with the curve day count).
    pub fn sp(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] t: JsValue,
    ) -> Result<f64, JsValue> {
        match js_time_point(&t, "t")? {
            TimePoint::Years(t) => self.inner.sp(t).map_err(to_js_err),
            TimePoint::Date(d) => self.inner.sp_on_date(d).map_err(to_js_err),
        }
    }

    /// Instantaneous hazard rate `lambda(t)` at year fraction `t` or on an ISO-8601 date.
    ///
    /// # Arguments
    ///
    /// * `t` - Non-negative time from the curve base date in years (`number`)
    ///   or an ISO-8601 target date (`"YYYY-MM-DD"`, converted with the curve day count).
    ///
    /// @returns The annualized default intensity at `t`, expressed as a decimal rate.
    /// @throws `TypeError` if `t` is neither a number nor a string;
    /// `FinstackError` (kind `validation`) for a malformed date, negative time,
    /// or a year fraction that cannot be computed.
    /// @param t - Time from the curve base date in years (`number`) or an ISO-8601 target date (`"YYYY-MM-DD"`, converted with the curve day count).
    #[wasm_bindgen(js_name = hazardRate)]
    pub fn hazard_rate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] t: JsValue,
    ) -> Result<f64, JsValue> {
        match js_time_point(&t, "t")? {
            TimePoint::Years(t) => self.inner.hazard_rate(t).map_err(to_js_err),
            TimePoint::Date(d) => self.inner.hazard_rate_on_date(d).map_err(to_js_err),
        }
    }

    /// Tabulate how far `moved`'s hazard rates sit from this curve's, in basis points.
    ///
    /// Each time is measured from each curve's own base date; hazard rates step at the knots.
    ///
    /// @param moved - The curve to compare against this one, for example a refit after a spread change.
    /// @param times - Strictly increasing, non-negative times in years on each curve's day count.
    /// @returns `TableEnvelope` with columns `t` and `hazard_rate_change_bp`: `moved` less this curve in basis points of annual intensity.
    /// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`) for times that are not finite, non-negative and increasing.
    #[wasm_bindgen(js_name = rateChangeTable, unchecked_return_type = "TableEnvelope")]
    pub fn rate_change_table(
        &self,
        moved: &JsHazardCurve,
        #[wasm_bindgen(unchecked_param_type = "NumericArray")] times: JsValue,
    ) -> Result<JsValue, JsValue> {
        let times = js_f64_seq(&times, "times")?;
        let table = self
            .inner
            .rate_change_table(&moved.inner, &times)
            .map_err(to_js_err)?;
        crate::utils::to_js_value(&table)
    }

    /// Survival probabilities on several dates.
    ///
    /// # Arguments
    ///
    /// * `dates` - ISO-8601 target dates; a date on or before `baseDate` yields `1`.
    ///
    /// @returns One survival probability per input date, in order.
    /// @throws If a date is not an ISO date or a year fraction cannot be computed.
    /// @param dates - ISO-8601 target dates; a date on or before `baseDate` yields `1`.
    #[wasm_bindgen(js_name = survivalAtDates)]
    pub fn survival_at_dates(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly string[]")] dates: JsValue,
    ) -> Result<Box<[f64]>, JsValue> {
        let dates = parse_iso_dates(&js_string_seq(&dates, "dates")?)?;
        self.inner
            .survival_at_dates(&dates)
            .map(Vec::into_boxed_slice)
            .map_err(to_js_err)
    }

    /// Probability, seen from the base date, of default in `[start, end]`: `sp(start) - sp(end)`.
    ///
    /// # Arguments
    ///
    /// * `start` - Interval start: years from `baseDate` (`number`) or an
    ///   ISO-8601 date (`"YYYY-MM-DD"`, converted with the curve day count).
    /// * `end` - Interval end in the same form as `start`; must not precede it.
    ///
    /// @returns Default probability in `[0, 1]`.
    /// @throws `TypeError` if the arguments are not numbers or strings, or mix
    /// the two; `FinstackError` (kind `validation`) for a reversed interval, a
    /// date before `baseDate` or a malformed date.
    /// @param start - Interval start: years from `baseDate` (`number`) or an ISO-8601 date (`"YYYY-MM-DD"`, converted with the curve day count).
    /// @param end - Interval end in the same form as `start`; must not precede it.
    #[wasm_bindgen(js_name = defaultProb)]
    pub fn default_prob(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] start: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] end: JsValue,
    ) -> Result<f64, JsValue> {
        match (js_time_point(&start, "start")?, js_time_point(&end, "end")?) {
            (TimePoint::Years(t1), TimePoint::Years(t2)) => {
                self.inner.default_prob(t1, t2).map_err(to_js_err)
            }
            (TimePoint::Date(d1), TimePoint::Date(d2)) => {
                self.inner.default_prob_on_dates(d1, d2).map_err(to_js_err)
            }
            _ => Err(mixed_interval_error()),
        }
    }

    /// Default probability conditional on survival to the start date.
    ///
    /// Integrates the annual piecewise-constant hazard directly, preserving
    /// small probabilities even when unconditional survival has underflowed.
    /// It does not determine whether an issuer has actually defaulted.
    ///
    /// # Arguments
    ///
    /// * `start` - Conditioning point: years from `baseDate` (`number`) or an
    ///   ISO-8601 date (`"YYYY-MM-DD"`) on or after `baseDate`, converted with
    ///   the curve day count.
    /// * `end` - End point in the same form as `start`, not before it. Equal
    ///   points return zero; the final hazard rate extends beyond the last knot.
    ///
    /// @returns Conditional default probability as a decimal fraction in `[0, 1]`.
    /// @throws `TypeError` if the arguments are not numbers or strings, or mix
    /// the two; `FinstackError` (kind `validation`) for malformed or reversed
    /// points, a date before `baseDate`, or a year fraction that cannot be computed.
    /// @param start - Conditioning point: years from `baseDate` (`number`) or an ISO-8601 date (`"YYYY-MM-DD"`) on or after `baseDate`, converted with the curve day count.
    /// @param end - End point in the same form as `start`, not before it. Equal points return zero; the final hazard rate extends beyond the last knot.
    #[wasm_bindgen(js_name = conditionalDefaultProb)]
    pub fn conditional_default_prob(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number | string")] start: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number | string")] end: JsValue,
    ) -> Result<f64, JsValue> {
        match (js_time_point(&start, "start")?, js_time_point(&end, "end")?) {
            (TimePoint::Years(t1), TimePoint::Years(t2)) => self
                .inner
                .conditional_default_prob(t1, t2)
                .map_err(to_js_err),
            (TimePoint::Date(d1), TimePoint::Date(d2)) => self
                .inner
                .conditional_default_prob_on_dates(d1, d2)
                .map_err(to_js_err),
            _ => Err(mixed_interval_error()),
        }
    }

    /// Copy of this curve with a different recovery rate (survival unchanged).
    ///
    /// # Arguments
    ///
    /// * `recovery_rate` - New recovery as a decimal fraction in `[0, 1]`.
    ///
    /// @returns A new `HazardCurve`.
    /// @throws If `recoveryRate` is outside `[0, 1]`.
    /// @param recoveryRate - New recovery as a decimal fraction in `[0, 1]`.
    #[wasm_bindgen(js_name = withRecoveryRate)]
    pub fn with_recovery_rate(
        &self,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
    ) -> Result<JsHazardCurve, JsValue> {
        let recovery_rate = js_f64(&recovery_rate, "recoveryRate")?;
        self.inner
            .with_recovery_rate(recovery_rate)
            .map(Self::from_inner)
            .map_err(to_js_err)
    }

    /// Curve identifier.
    #[wasm_bindgen(getter, js_name = id)]
    pub fn id(&self) -> String {
        self.inner.id().as_str().to_string()
    }

    /// Base date as ISO string.
    #[wasm_bindgen(getter, js_name = baseDate)]
    pub fn base_date(&self) -> String {
        date_to_iso(self.inner.base_date())
    }

    /// Recovery rate assumed on default.
    #[wasm_bindgen(getter, js_name = recoveryRate)]
    pub fn recovery_rate(&self) -> f64 {
        self.inner.recovery_rate()
    }

    /// Knot coordinates in years from the base date, in increasing order.
    /// @returns A Float64Array of dates expressed as years from the base date.
    #[wasm_bindgen(getter)]
    pub fn knots(&self) -> Box<[f64]> {
        self.inner.knots().into()
    }

    /// Continuous decimal hazard intensities per year, aligned with the knots.
    /// @returns A Float64Array of hazard intensities.
    #[wasm_bindgen(getter, js_name = hazardRates)]
    pub fn hazard_rates(&self) -> Box<[f64]> {
        self.inner.hazard_rates().into()
    }

    /// Day-count convention label (e.g. `"act_365f"`).
    #[wasm_bindgen(getter, js_name = dayCount)]
    pub fn day_count(&self) -> String {
        self.inner.day_count().to_string()
    }

    /// Registered holiday calendar of the curve's time axis (for example
    /// `"brbd"` on a `"bus_252"` curve), or `undefined` when none is set.
    #[wasm_bindgen(getter, js_name = calendarId)]
    pub fn calendar_id(&self) -> Option<String> {
        self.inner.calendar_id().map(str::to_owned)
    }

    /// Currency of the protection leg, or `undefined`.
    #[wasm_bindgen(getter, js_name = currency)]
    pub fn currency(&self) -> Option<JsCurrency> {
        self.inner.currency().map(|inner| JsCurrency { inner })
    }

    /// Issuer name metadata, or `undefined`.
    #[wasm_bindgen(getter, js_name = issuer)]
    pub fn issuer(&self) -> Option<String> {
        self.inner.issuer().map(str::to_owned)
    }

    /// Debt seniority label (`"senior_secured"`, `"senior"`, `"subordinated"`,
    /// `"junior"`), or `undefined`.
    #[wasm_bindgen(getter, js_name = seniority)]
    pub fn seniority(&self) -> Option<String> {
        self.inner.seniority().map(|s| s.to_string())
    }

    /// Calibration recipe stamped on this curve by the calibration engine.
    ///
    /// The same object found under `hazard_calibration` in `toJson()`: the
    /// serialized hazard-curve parameters, the calibration and spread-risk
    /// quote inputs with their pillar dates and times, and the calibration
    /// configuration used for the original solve.
    ///
    /// @returns The `HazardCalibrationRecipe` object, or `undefined` for a curve that was built directly rather than produced by a calibration step.
    /// @throws FinstackError - If the recipe cannot be converted to a JavaScript object.
    #[wasm_bindgen(getter, js_name = hazardCalibration, unchecked_return_type = "HazardCalibrationRecipe | undefined")]
    pub fn hazard_calibration(&self) -> Result<JsValue, JsValue> {
        match self.inner.hazard_calibration() {
            Some(recipe) => crate::utils::to_js_value(recipe),
            None => Ok(JsValue::UNDEFINED),
        }
    }
}

json_round_trip!(JsHazardCurve, HazardCurve, arc);

/// The error for an interval given as one year fraction and one date.
fn mixed_interval_error() -> JsValue {
    js_sys::TypeError::new("give start and end both as year fractions or both as dates").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hazard_options() -> HazardCurveOptions {
        HazardCurveOptions {
            id: "ACME-HZD".into(),
            base_date: "2025-01-02".into(),
            knots: vec![1.0, 0.02, 5.0, 0.03],
            recovery_rate: 0.4,
            day_count: "act_365f".into(),
            calendar_id: None,
            issuer: Some("ACME".into()),
            seniority: Some("senior".into()),
            currency: Some("USD".into()),
        }
    }

    #[test]
    fn hazard_curve_options_reach_the_rust_builder() {
        let curve = JsHazardCurve::build(hazard_options()).expect("hazard curve");
        assert_eq!(&*curve.knots(), &[1.0, 5.0]);
        assert_eq!(&*curve.hazard_rates(), &[0.02, 0.03]);
        assert_eq!(curve.day_count(), "act_365f");
        assert_eq!(curve.calendar_id(), None);
        assert_eq!(curve.issuer().as_deref(), Some("ACME"));
        assert_eq!(curve.seniority().as_deref(), Some("senior"));
        assert_eq!(
            curve.currency().map(|c| c.inner.to_string()).as_deref(),
            Some("USD")
        );
    }

    #[test]
    fn hazard_curve_json_round_trips() {
        let curve = JsHazardCurve::build(hazard_options()).expect("hazard curve");
        let json = curve.to_json().expect("json");
        let back: RustHazardCurve = serde_json::from_str(&json).expect("parse");
        assert_eq!(serde_json::to_string(&back).expect("json"), json);
        assert!((back.sp(3.0).expect("sp") - curve.inner.sp(3.0).expect("sp")).abs() < 1e-15);
    }
}
