//! Margin calculators: variation margin, schedule IM and haircut IM.
//!
//! `VmCalculator`, `ScheduleImCalculator` and `HaircutImCalculator` are WASM
//! classes whose members mirror the Python classes. Their results (`VmResult`,
//! `ImResult`, `MarginCall`) are plain JSON values typed by the generated
//! TypeScript.

use super::types::parse_csa;
use crate::api::core::config::JsFinstackConfig;
use crate::utils::input::js_currency;
use crate::utils::input::{from_js_json, js_bool, js_f64, js_string};
use crate::utils::wire::{js_date, js_dated_values, js_money, js_opt_parse, js_parse};
use crate::utils::{date_to_iso, to_js_err, to_js_value};
use finstack_quant_core::money::Money;
use finstack_quant_margin as fm;
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// VmResult
// ---------------------------------------------------------------------------

/// Net desk cash outflow of a variation margin result: post minus collect.
/// @param result - `VmResult` (object or JSON).
/// @returns The net margin as a `MoneyValue` (`{amount, currency}`) in the CSA base currency; positive means the desk posts.
/// @throws FinstackError if `result` is malformed.
#[wasm_bindgen(js_name = vmResultNetMargin, unchecked_return_type = "MoneyValue")]
pub fn vm_result_net_margin(
    #[wasm_bindgen(unchecked_param_type = "VmResult | string")] result: JsValue,
) -> Result<JsValue, JsValue> {
    let result: fm::calculators::VmResult = from_js_json(&result, "result")?;
    to_js_value(&result.net_margin())
}

/// Whether a variation margin result requires a margin call.
/// @param result - `VmResult` (object or JSON).
/// @returns `true` when a post or collect amount is non-zero.
/// @throws FinstackError if `result` is malformed.
#[wasm_bindgen(js_name = vmResultRequiresCall)]
pub fn vm_result_requires_call(
    #[wasm_bindgen(unchecked_param_type = "VmResult | string")] result: JsValue,
) -> Result<bool, JsValue> {
    let result: fm::calculators::VmResult = from_js_json(&result, "result")?;
    Ok(result.requires_call())
}

// ---------------------------------------------------------------------------
// VmCalculator
// ---------------------------------------------------------------------------

/// Variation margin calculator following ISDA CSA rules.
///
/// Applies the CSA threshold, independent amount, minimum transfer amount and
/// rounding to a signed exposure, dates the settlement on the CSA calendar,
/// and can run a whole MTM series into a margin-call schedule
/// (`generateMarginCalls`) or list the contractual call dates
/// (`marginCallDates`).
///
/// @example
/// ```javascript
/// import init, { margin } from "finstack-quant-wasm";
/// await init();
/// const calc = new margin.VmCalculator(margin.csaSpecUsdRegulatory('USD-OIS'));
/// const vm = calc.calculate(1_000_000, 0, "USD", "2024-06-17");
/// // The USD regulatory agreement collects the full unsecured exposure.
/// if (!margin.vmResultRequiresCall(vm) || vm.collect_amount.amount !== "1000000" ||
///     vm.post_amount.amount !== "0") throw new Error("Unexpected VM direction or amount");
/// ```
#[wasm_bindgen(js_name = VmCalculator)]
pub struct JsVmCalculator {
    inner: fm::calculators::VmCalculator,
}

#[wasm_bindgen(js_class = VmCalculator)]
impl JsVmCalculator {
    /// Bind a variation margin calculator to one CSA specification.
    /// @param csa - `CsaSpec` (object or JSON): thresholds, transfer minimums, rounding rules, base currency and calendar applied to each margin call.
    /// @throws FinstackError if `csa` is malformed, has unknown fields, or fails CSA validation.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
    ) -> Result<JsVmCalculator, JsValue> {
        let csa = parse_csa(&csa, "csa")?;
        Ok(Self {
            inner: fm::calculators::VmCalculator::new(csa),
        })
    }

    /// CSA specification this calculator applies, as a plain `CsaSpec` object.
    /// @throws FinstackError if the specification cannot be converted to a JavaScript value.
    #[wasm_bindgen(getter, unchecked_return_type = "CsaSpec")]
    pub fn csa(&self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.get_csa())
    }

    /// Calculate variation margin for one date.
    /// @param exposure - Signed mark-to-market in `currency`: positive means the counterparty owes the desk.
    /// @param postedCollateral - Signed collateral balance in `currency`: positive held, negative posted, including pending agreed calls.
    /// @param currency - ISO-4217 code; must equal the CSA base currency.
    /// @param asOf - ISO-8601 valuation date; a date that is not a business day of the CSA calendar is rolled to the next one (Following), and the settlement date is derived from that call date.
    /// @returns The `VmResult` as a plain object: `date` (the call date, a CSA business day), `settlement_date`, and Money amounts `gross_exposure`, `threshold`, `independent_amount`, `net_exposure`, `collateral_balance`, `unrounded_call`, `mta`, `rounding_increment`, `post_amount` and `collect_amount`.
    /// @throws FinstackError if the currency is unknown or differs from the CSA base currency, an amount is non-finite, the date is not ISO 8601, or the CSA calendar is not registered.
    #[wasm_bindgen(unchecked_return_type = "VmResult")]
    pub fn calculate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] exposure: JsValue,
        #[wasm_bindgen(js_name = "postedCollateral", unchecked_param_type = "number")]
        posted_collateral: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let currency = js_currency(&currency, "currency")?;
        let exposure = js_money(&exposure, "exposure", currency)?;
        let posted = js_money(&posted_collateral, "postedCollateral", currency)?;
        let as_of = js_date(&as_of, "asOf")?;
        to_js_value(
            &self
                .inner
                .calculate(exposure, posted, as_of)
                .map_err(to_js_err)?,
        )
    }

    /// Run an exposure time series into a margin-call schedule.
    ///
    /// Enforces the CSA's `vm_params.frequency` cadence and tracks settled
    /// collateral separately from in-flight agreed transfers settling after
    /// `settlement_lag` business days (crediting pending agreed calls per ISDA
    /// 2016 VM CSA rules so multi-day lags do not double-call or oscillate).
    /// @param exposures - Array of `[date, exposure]` pairs with strictly increasing ISO-8601 valuation dates and signed exposures in the CSA base currency (positive means the counterparty owes the desk). Each date rolls Following on the CSA calendar; periodic tenors evaluate only scheduled call dates (at most once per scheduled call date).
    /// @param initialCollateral - Initial settled collateral balance before the first date, in major units of the CSA base currency.
    /// @returns One `MarginCall` plain object per call (`call_date` on a CSA business day, `settlement_date`, `call_type`, `amount`, `mtm_trigger`, `threshold`, `mta_applied`); dates without a call produce no entry.
    /// @throws FinstackError if `exposures` is not an array of `[string, number]` pairs, valuation dates are not strictly increasing, an amount is non-finite, a date is not ISO 8601, or the CSA or its calendar is invalid.
    #[wasm_bindgen(js_name = generateMarginCalls, unchecked_return_type = "MarginCall[]")]
    pub fn generate_margin_calls(
        &self,
        #[wasm_bindgen(unchecked_param_type = "readonly (readonly [string, number])[] | string")]
        exposures: JsValue,
        #[wasm_bindgen(js_name = "initialCollateral", unchecked_param_type = "number")]
        initial_collateral: JsValue,
    ) -> Result<JsValue, JsValue> {
        let currency = self.inner.get_csa().base_currency;
        let exposures = js_dated_values(&exposures, "exposures")?
            .into_iter()
            .map(|(date, amount)| Ok((date, Money::new(amount, currency).map_err(to_js_err)?)))
            .collect::<Result<Vec<_>, JsValue>>()?;
        let initial = js_money(&initial_collateral, "initialCollateral", currency)?;
        to_js_value(
            &self
                .inner
                .generate_margin_calls(&exposures, initial)
                .map_err(to_js_err)?,
        )
    }

    /// Contractual margin-call dates within the inclusive window `[start, end]`.
    ///
    /// Every returned date is a CSA business day satisfying
    /// `start <= date <= end`. Daily lists every business day, weekly and
    /// monthly roll from `start` with Following adjustment (omitting dates
    /// past `end`), and on-demand returns the first (Following) and last
    /// (Preceding) business days inside `[start, end]` (empty for
    /// weekend-only or holiday-only windows).
    /// @param start - ISO-8601 first date of the window (inclusive).
    /// @param end - ISO-8601 last date of the window (inclusive); must satisfy `start <= end`.
    /// @returns The call dates as ISO-8601 strings, in ascending order within `[start, end]`.
    /// @throws FinstackError if `start > end`, a date is not ISO 8601, or the CSA calendar is not registered.
    #[wasm_bindgen(js_name = marginCallDates)]
    pub fn margin_call_dates(
        &self,
        #[wasm_bindgen(unchecked_param_type = "string")] start: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] end: JsValue,
    ) -> Result<Vec<String>, JsValue> {
        let start = js_date(&start, "start")?;
        let end = js_date(&end, "end")?;
        Ok(self
            .inner
            .margin_call_dates(start, end)
            .map_err(to_js_err)?
            .into_iter()
            .map(date_to_iso)
            .collect())
    }
}

// ---------------------------------------------------------------------------
// ScheduleImCalculator
// ---------------------------------------------------------------------------

/// BCBS-IOSCO regulatory schedule initial margin calculator.
///
/// Applies registry-backed schedule rates to explicit notionals, or to a
/// heterogeneous netting set with trade-specific rates and the BCBS-IOSCO
/// net-to-gross ratio reduction.
///
/// @example
/// ```javascript
/// import init, { margin } from "finstack-quant-wasm";
/// await init();
/// const calc = margin.ScheduleImCalculator.fromRegistryId("bcbs_iosco");
/// // The BCBS-IOSCO schedule charges 4% at five years.
/// const im = calc.calculateForNotional(1_000_000, "USD", "interest_rate", 5.0, "2025-01-15");
/// if (calc.rate("interest_rate", 5.0) !== 0.04 || im.amount.amount !== "40000") {
///   throw new Error("Unexpected five-year interest rate IM");
/// }
/// ```
#[wasm_bindgen(js_name = ScheduleImCalculator)]
#[derive(Clone)]
pub struct JsScheduleImCalculator {
    inner: fm::calculators::im::ScheduleImCalculator,
}

#[wasm_bindgen(js_class = ScheduleImCalculator)]
impl JsScheduleImCalculator {
    /// Calculator on a schedule from the embedded margin registry.
    /// @param scheduleId - Schedule identifier in the registry, for example `"bcbs_iosco"` (`margin.constants().BCBS_IOSCO_SCHEDULE_ID`).
    /// @returns A `ScheduleImCalculator` handle.
    /// @throws FinstackError if `scheduleId` is unknown or the registry data is invalid.
    #[wasm_bindgen(js_name = fromRegistryId)]
    pub fn from_registry_id(
        #[wasm_bindgen(js_name = "scheduleId", unchecked_param_type = "string")]
        schedule_id: JsValue,
    ) -> Result<JsScheduleImCalculator, JsValue> {
        let schedule_id = js_string(&schedule_id, "scheduleId")?;
        Ok(Self {
            inner: fm::calculators::im::ScheduleImCalculator::from_registry_id(&schedule_id)
                .map_err(to_js_err)?,
        })
    }

    /// Create the BCBS-IOSCO schedule calculator from a config's margin-registry overlay.
    /// @param config - `FinstackConfig` handle whose `"margin.registry.v1"` extension (if any) overlays the embedded registry's `schedule_im` section. An empty overlay uses the embedded `bcbs_iosco` schedule.
    /// @returns A `ScheduleImCalculator` handle built from the merged `bcbs_iosco` entry.
    /// @throws FinstackError if the overlay is malformed or the merged registry has no `bcbs_iosco` schedule.
    #[wasm_bindgen(js_name = fromFinstackConfig)]
    pub fn from_finstack_config(
        config: &JsFinstackConfig,
    ) -> Result<JsScheduleImCalculator, JsValue> {
        Ok(Self {
            inner: fm::calculators::im::ScheduleImCalculator::from_finstack_config(&config.inner)
                .map_err(to_js_err)?,
        })
    }

    /// Margin period of risk in business days stamped on every result.
    #[wasm_bindgen(getter, js_name = mporDays)]
    pub fn mpor_days(&self) -> u32 {
        self.inner.mpor_days
    }

    /// Look up a schedule rate.
    /// @param assetClass - Lower-case schedule asset class label such as `"interest_rate"`.
    /// @param maturityYears - Remaining maturity in years; finite and non-negative.
    /// @returns The IM rate as a decimal fraction of notional (0.04 is 4%).
    /// @throws FinstackError if the asset class is unknown, the maturity is negative or non-finite, or the selected rate is outside `[0, 1]`.
    pub fn rate(
        &self,
        #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "string")]
        asset_class: JsValue,
        #[wasm_bindgen(js_name = "maturityYears", unchecked_param_type = "number")] maturity_years: JsValue,
    ) -> Result<f64, JsValue> {
        let asset_class = js_parse(&asset_class, "assetClass")?;
        self.inner
            .rate(asset_class, js_f64(&maturity_years, "maturityYears")?)
            .map_err(to_js_err)
    }

    /// Gross schedule IM for an explicit notional: `abs(notional) * rate`.
    /// @param notional - Regulatory notional or exposure base, in major units of `currency`; its absolute value is used.
    /// @param currency - ISO-4217 currency of the notional and of the result.
    /// @param assetClass - Lower-case schedule asset class label such as `"interest_rate"`.
    /// @param maturityYears - Remaining maturity in years used for the rate lookup.
    /// @param asOf - ISO-8601 calculation date stamped on the result.
    /// @returns The `ImResult` as a plain object, with one breakdown entry keyed by the asset class.
    /// @throws FinstackError if the currency, asset class, amount, maturity or date is invalid.
    #[wasm_bindgen(js_name = calculateForNotional, unchecked_return_type = "ImResult")]
    pub fn calculate_for_notional(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] notional: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "string")]
        asset_class: JsValue,
        #[wasm_bindgen(js_name = "maturityYears", unchecked_param_type = "number")] maturity_years: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let currency = js_currency(&currency, "currency")?;
        let notional = js_money(&notional, "notional", currency)?;
        let asset_class = js_parse(&asset_class, "assetClass")?;
        let maturity_years = js_f64(&maturity_years, "maturityYears")?;
        let as_of = js_date(&as_of, "asOf")?;
        to_js_value(
            &self
                .inner
                .calculate_for_notional(notional, asset_class, maturity_years, as_of)
                .map_err(to_js_err)?,
        )
    }

    /// Schedule IM for a netting set with the net-to-gross ratio reduction.
    ///
    /// Applies the BCBS-IOSCO reduction `0.4 + 0.6 * NGR` to the sum of
    /// trade-specific gross IM across the netting set. When gross positive MTM
    /// is zero on a nonempty netting set (all positions have zero or negative
    /// MTM), `NGR = 1.0` and 100% of gross IM is retained; when at least one
    /// trade has positive MTM and net MTM is zero or negative, `NGR = 0.0`
    /// (40% of gross IM).
    /// @param positions - Array of `[signedMtm, grossNotional, assetClass, maturityYears]` tuples in the common reporting currency: MTM signs determine NGR; each absolute notional receives its own class and maturity rate.
    /// @param currency - ISO-4217 reporting currency of every MTM, notional and of the result.
    /// @param asOf - ISO-8601 calculation date stamped on the result.
    /// @returns The NGR-adjusted `ImResult` as a plain object, or `undefined` for an empty position list or zero gross notional.
    /// @throws FinstackError if `positions` is not an array of `[number, number, string, number]` tuples, or the currency, an asset class, an amount or the date is invalid.
    #[wasm_bindgen(js_name = calculateNettingSetWithNgr, unchecked_return_type = "ImResult | undefined")]
    pub fn calculate_netting_set_with_ngr(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "readonly (readonly [number, number, string, number])[] | string"
        )]
        positions: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let currency = js_currency(&currency, "currency")?;
        let as_of = js_date(&as_of, "asOf")?;
        let positions = from_js_json::<Vec<(f64, f64, String, f64)>>(&positions, "positions")?
            .into_iter()
            .map(|(mtm, notional, asset_class, maturity)| {
                Ok(fm::calculators::im::ScheduleNettingPosition::new(
                    Money::new(mtm, currency).map_err(to_js_err)?,
                    Money::new(notional, currency).map_err(to_js_err)?,
                    asset_class.parse().map_err(to_js_err)?,
                    maturity,
                ))
            })
            .collect::<Result<Vec<_>, JsValue>>()?;
        match self
            .inner
            .calculate_netting_set_with_ngr(&positions, as_of)
            .map_err(to_js_err)?
        {
            Some(result) => to_js_value(&result),
            None => Ok(JsValue::UNDEFINED),
        }
    }
}

// ---------------------------------------------------------------------------
// HaircutImCalculator
// ---------------------------------------------------------------------------

/// Haircut-based initial margin calculator.
///
/// Applies eligible-collateral haircuts and optional FX add-ons to explicit
/// collateral values. This path is intended for repo and securities-financing
/// collateral IM rather than SIMM sensitivities.
///
/// @example
/// ```javascript
/// import init, { margin } from "finstack-quant-wasm";
/// await init();
/// const calc = margin.HaircutImCalculator.fromSchedule(margin.eligibleCollateralScheduleBcbsStandard());
/// // Cash has zero base haircut and an 8% FX mismatch add-on.
/// const im = calc.calculateForCollateral(1e7, "USD", "cash", true, "2025-01-15");
/// if (calc.haircutFor("cash") !== 0 || im.amount.amount !== "800000") {
///   throw new Error("Unexpected cash haircut");
/// }
/// ```
#[wasm_bindgen(js_name = HaircutImCalculator)]
#[derive(Clone)]
pub struct JsHaircutImCalculator {
    inner: fm::calculators::im::HaircutImCalculator,
}

#[wasm_bindgen(js_class = HaircutImCalculator)]
impl JsHaircutImCalculator {
    /// Calculator on a caller-supplied eligible-collateral schedule.
    /// @param schedule - `EligibleCollateralSchedule` (object or JSON) whose entries supply the haircuts.
    /// @returns A `HaircutImCalculator` handle.
    /// @throws FinstackError if `schedule` is malformed or has unknown fields.
    #[wasm_bindgen(js_name = fromSchedule)]
    pub fn from_schedule(
        #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule | string")]
        schedule: JsValue,
    ) -> Result<JsHaircutImCalculator, JsValue> {
        let schedule: fm::types::EligibleCollateralSchedule = from_js_json(&schedule, "schedule")?;
        Ok(Self {
            inner: fm::calculators::im::HaircutImCalculator::from_schedule(schedule),
        })
    }

    /// Copy configured to select an eligible entry by collateral maturity and rating.
    /// @param remainingYears - Residual collateral maturity in years; finite and non-negative.
    /// @param rating - Credit rating such as `"AAA"` or `"A-"`; required when the schedule imposes a minimum rating (no rating is inferred).
    /// @returns A new `HaircutImCalculator` handle using these terms for eligibility, haircut and FX add-on lookup.
    /// @throws FinstackError if the maturity is negative or non-finite, or the rating is unknown.
    #[wasm_bindgen(js_name = withCollateralTerms)]
    pub fn with_collateral_terms(
        &self,
        #[wasm_bindgen(js_name = "remainingYears", unchecked_param_type = "number")]
        remaining_years: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] rating: Option<JsValue>,
    ) -> Result<JsHaircutImCalculator, JsValue> {
        let remaining_years = js_f64(&remaining_years, "remainingYears")?;
        let rating = js_opt_parse(rating.as_ref(), "rating")?;
        Ok(Self {
            inner: self
                .inner
                .clone()
                .with_collateral_terms(remaining_years, rating)
                .map_err(to_js_err)?,
        })
    }

    /// Eligible-collateral schedule supplying the haircuts, as a plain `EligibleCollateralSchedule` object.
    /// @throws FinstackError if the schedule cannot be converted to a JavaScript value.
    #[wasm_bindgen(getter, js_name = eligibleCollateral, unchecked_return_type = "EligibleCollateralSchedule")]
    pub fn eligible_collateral(&self) -> Result<JsValue, JsValue> {
        to_js_value(self.inner.eligible_collateral())
    }

    /// Margin period of risk in business days stamped on every result (`HAIRCUT_MPOR_DAYS`).
    #[wasm_bindgen(getter, js_name = mporDays)]
    pub fn mpor_days(&self) -> u32 {
        self.inner.mpor_days()
    }

    /// Look up the haircut for a collateral asset class.
    /// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
    /// @returns The base haircut as a decimal fraction, without the FX add-on.
    /// @throws FinstackError if the label is unknown or no schedule or standard haircut exists for the asset class.
    #[wasm_bindgen(js_name = haircutFor)]
    pub fn haircut_for(
        &self,
        #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
        asset_class: JsValue,
    ) -> Result<f64, JsValue> {
        let asset_class = js_parse(&asset_class, "assetClass")?;
        self.inner.haircut_for(&asset_class).map_err(to_js_err)
    }

    /// Haircut IM for an explicit collateral value and asset class.
    /// @param collateralValue - Collateral market value in major units of `currency`; finite and non-negative.
    /// @param currency - ISO-4217 currency of the collateral value and of the result.
    /// @param assetClass - `CollateralAssetClass` wire label used for the haircut lookup and as the breakdown key.
    /// @param currencyMismatch - Whether to add the asset class's FX mismatch add-on.
    /// @param asOf - ISO-8601 calculation date stamped on the result.
    /// @returns The `ImResult` as a plain object; its MPOR is the repo haircut horizon (`HAIRCUT_MPOR_DAYS`, 2 business days).
    /// @throws FinstackError if the currency, amount or date is invalid, or the haircut or FX add-on cannot be resolved.
    #[wasm_bindgen(js_name = calculateForCollateral, unchecked_return_type = "ImResult")]
    pub fn calculate_for_collateral(
        &self,
        #[wasm_bindgen(js_name = "collateralValue", unchecked_param_type = "number")]
        collateral_value: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
        #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
        asset_class: JsValue,
        #[wasm_bindgen(js_name = "currencyMismatch", unchecked_param_type = "boolean")]
        currency_mismatch: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
    ) -> Result<JsValue, JsValue> {
        let currency = js_currency(&currency, "currency")?;
        let collateral_value = js_money(&collateral_value, "collateralValue", currency)?;
        let asset_class = js_parse(&asset_class, "assetClass")?;
        let currency_mismatch = js_bool(&currency_mismatch, "currencyMismatch")?;
        let as_of = js_date(&as_of, "asOf")?;
        to_js_value(
            &self
                .inner
                .calculate_for_collateral(collateral_value, &asset_class, currency_mismatch, as_of)
                .map_err(to_js_err)?,
        )
    }
}
