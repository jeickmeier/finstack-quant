//! Merton Monte Carlo configuration and PIK schedule helpers.

use crate::utils::input::{from_js_json, js_f64, js_uint};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::fixed_income::{MertonMcConfig, PikMode, PikSchedule};
use wasm_bindgen::prelude::*;

// ---------------------------------------------------------------------------
// Merton Monte Carlo configuration
// ---------------------------------------------------------------------------

/// Configuration of the Merton structural Monte Carlo bond engine.
///
/// Wraps the Rust `MertonMcConfig`: the constructor takes the asset-value
/// model and a recovery rate, and each fluent method returns a new
/// configuration with one field replaced. Pass it to `Bond.priceMertonMc`.
///
/// @example
/// ```typescript
/// import init, { models, valuations } from "finstack-quant-wasm";
/// await init();
/// const merton = new models.credit.MertonModel(100, 0.2, 80, 0.03, 0, 'terminal', 'geometric_brownian');
/// const config = new valuations.instruments.MertonMcConfig(merton.toJson(), 0.4, 24);
/// console.log(JSON.parse(config.toJson()).steps_per_year); // 24
/// config.free();
/// ```
#[wasm_bindgen(js_name = MertonMcConfig)]
#[derive(Clone)]
pub struct JsMertonMcConfig {
    pub(crate) inner: MertonMcConfig,
}

#[wasm_bindgen(js_class = MertonMcConfig)]
impl JsMertonMcConfig {
    /// Create a configuration with explicit structural, recovery, and time-grid controls.
    /// @param merton - `MertonModel` plain object or JSON string: asset value, asset volatility, debt barrier and risk-free rate.
    /// @param recoveryRate - Recovery on default as a decimal fraction of the accreted notional, in `[0, 1]`.
    /// @param stepsPerYear - Strictly positive simulation grid density (time steps per ACT/365F year).
    /// @returns The validated configuration (cash coupons; barrier crossing inferred from the Merton barrier type).
    /// @throws Error - Throws with kind `validation` if `merton` does not match the `MertonModel` schema, `recoveryRate` is outside `[0, 1]`, or `stepsPerYear` is zero, and kind `invalid_type` for a wrong argument type.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.MertonModel | string")] merton: JsValue,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
        #[wasm_bindgen(js_name = "stepsPerYear", unchecked_param_type = "number")]
        steps_per_year: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        MertonMcConfig::new(
            from_js_json(&merton, "merton")?,
            js_f64(&recovery_rate, "recoveryRate")?,
            js_uint(&steps_per_year, "stepsPerYear")?,
        )
        .map(|inner| Self { inner })
        .map_err(to_js_err)
    }

    /// Return a copy with a different PIK schedule.
    /// @param s - `PikSchedule` plain object or JSON string, e.g. `{ uniform: "cash" }`.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `s` does not match the `PikSchedule` schema.
    #[wasm_bindgen(js_name = pikSchedule)]
    pub fn pik_schedule(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.PikSchedule | string")]
        s: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let schedule = from_js_json(&s, "s")?;
        Ok(Self {
            inner: self.inner.clone().pik_schedule(schedule),
        })
    }

    /// Choose the deterministic no-default benchmark on toggle coupon dates.
    /// @param schedule - Cash or PIK elections as a `PikSchedule` object or JSON string. Stepped schedules start at year zero and increase strictly in model years.
    /// @returns A copy with the benchmark set. Simulated elections and fixed coupons are unchanged.
    /// @throws Error - Throws with kind `validation` if the schedule is malformed, incomplete or contains split or toggle elections.
    #[wasm_bindgen(js_name = benchmarkPikSchedule)]
    pub fn benchmark_pik_schedule(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.PikSchedule | string")]
        schedule: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        self.inner
            .clone()
            .benchmark_pik_schedule(from_js_json(&schedule, "schedule")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Return a copy with a different number of simulation steps per year.
    /// @param n - Time steps per year; more steps monitor the default barrier more finely.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `invalid_type` if `n` is not a non-negative whole number.
    #[wasm_bindgen(js_name = stepsPerYear)]
    pub fn steps_per_year(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] n: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let steps = js_uint(&n, "n")?;
        Ok(Self {
            inner: self.inner.clone().steps_per_year(steps),
        })
    }

    /// Return a copy with a different barrier-crossing treatment.
    /// @param p - `BarrierCrossing` serde string: `"discrete"` or `"brownian_bridge"`.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `p` is not a known barrier-crossing name.
    #[wasm_bindgen(js_name = barrierCrossing)]
    pub fn barrier_crossing(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.BarrierCrossing")] p: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let crossing = js_wire(&p, "p")?;
        Ok(Self {
            inner: self.inner.clone().barrier_crossing(crossing),
        })
    }

    /// Return a copy with a different recovery rate.
    /// @param r - Recovery on default as a decimal fraction of the accreted notional, in `[0, 1]`.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `r` is outside `[0, 1]`, and kind `invalid_type` if it is not a number.
    #[wasm_bindgen(js_name = recoveryRate)]
    pub fn recovery_rate(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] r: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        self.inner
            .clone()
            .recovery_rate(js_f64(&r, "r")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Return a copy with an endogenous (leverage-dependent) hazard specification.
    /// @param h - `EndogenousHazardSpec` plain object or JSON string.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `h` does not match the `EndogenousHazardSpec` schema.
    #[wasm_bindgen(js_name = endogenousHazard)]
    pub fn endogenous_hazard(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.EndogenousHazardSpec | string"
        )]
        h: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let hazard = from_js_json(&h, "h")?;
        Ok(Self {
            inner: self.inner.clone().endogenous_hazard(hazard),
        })
    }

    /// Return a copy with a dynamic (notional-dependent) recovery specification.
    /// @param r - `DynamicRecoverySpec` plain object or JSON string.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `r` does not match the `DynamicRecoverySpec` schema.
    #[wasm_bindgen(js_name = dynamicRecovery)]
    pub fn dynamic_recovery(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.DynamicRecoverySpec | string")]
        r: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let recovery = from_js_json(&r, "r")?;
        Ok(Self {
            inner: self.inner.clone().dynamic_recovery(recovery),
        })
    }

    /// Return a copy with a PIK-toggle exercise model.
    /// @param t - `ToggleExerciseModel` plain object or JSON string.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `t` does not match the `ToggleExerciseModel` schema.
    #[wasm_bindgen(js_name = toggleModel)]
    pub fn toggle_model(
        &self,
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.ToggleExerciseModel | string")]
        t: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let toggle = from_js_json(&t, "t")?;
        Ok(Self {
            inner: self.inner.clone().toggle_model(toggle),
        })
    }

    /// Return a copy with a market-calibration specification.
    ///
    /// Honoured by the `merton_mc` pricing model (`Bond.price` with model
    /// `"merton_mc"` and this configuration in the bond's
    /// `merton_mc_config`), which
    /// solves the structural parameter to the target quote before the
    /// full-path price. `Bond.priceMertonMc` prices the configuration as
    /// given and does not calibrate.
    /// @param spec - `MertonMcCalibrationSpec` plain object or JSON string: `target` (a `BondQuoteInput` such as `{ z_spread: 0.03 }`; spreads and yields are decimals), `parameter` (`"debt_barrier"` or `"asset_vol"`), `low_paths`, `max_iterations`, `tolerance_pv` (PV residual in currency units), optional `bracket` and `seed`.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `spec` does not match the `MertonMcCalibrationSpec` schema.
    pub fn calibration(
        &self,
        #[wasm_bindgen(
            unchecked_param_type = "generated.valuations.MertonMcCalibrationSpec | string"
        )]
        spec: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let spec = from_js_json(&spec, "spec")?;
        Ok(Self {
            inner: self.inner.clone().calibration(spec),
        })
    }

    /// Return a copy with the explicit absolute PV tolerance for the out-of-sample cash-validation stage after calibration.
    /// @param tolerancePv - Finite strictly positive absolute PV tolerance in native bond currency.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `tolerancePv` is non-finite or non-positive, and kind `invalid_type` if it is not a number.
    #[wasm_bindgen(js_name = calibrationValidationTolerancePv)]
    pub fn calibration_validation_tolerance_pv(
        &self,
        #[wasm_bindgen(js_name = "tolerancePv", unchecked_param_type = "number")]
        tolerance_pv: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        self.inner
            .clone()
            .calibration_validation_tolerance_pv(js_f64(&tolerance_pv, "tolerancePv")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Return a copy with the explicit decimal spread bracket `(lo, hi)` required to solve `effective_spread_bp`.
    /// @param lo - Finite lower decimal spread bound (for example `-0.10` for `-1000 bp`).
    /// @param hi - Finite upper decimal spread bound strictly greater than `lo` (for example `1.00` for `+10000 bp`).
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if either bound is non-finite or `lo >= hi`, and kind `invalid_type` for non-numbers.
    #[wasm_bindgen(js_name = effectiveSpreadBracket)]
    pub fn effective_spread_bracket(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] lo: JsValue,
        #[wasm_bindgen(unchecked_param_type = "number")] hi: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        self.inner
            .clone()
            .effective_spread_bracket(js_f64(&lo, "lo")?, js_f64(&hi, "hi")?)
            .map(|inner| Self { inner })
            .map_err(to_js_err)
    }

    /// Return a copy with term-structure discount factors for cashflow discounting.
    ///
    /// Cashflows are then discounted by log-linear interpolation of these
    /// factors. The Merton model's risk-free rate drives risk-neutral
    /// asset drift on either discount basis.
    /// @param dfs - `[yearFraction, discountFactor]` pairs sorted by time, with year fractions measured from the valuation date.
    /// @returns A new configuration; the receiver is not modified.
    /// @throws Error - Throws with kind `validation` if `dfs` is not an array of number pairs.
    #[wasm_bindgen(js_name = cashflowDfs)]
    pub fn cashflow_dfs(
        &self,
        #[wasm_bindgen(unchecked_param_type = "Array<[number, number]> | string")] dfs: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        let dfs = from_js_json(&dfs, "dfs")?;
        Ok(Self {
            inner: self.inner.clone().cashflow_dfs(dfs),
        })
    }
}

json_round_trip!(JsMertonMcConfig, MertonMcConfig, validate);

/// Split a coupon between immediate payment and capitalization.
/// @param cashFraction - Exact decimal string fraction paid in cash in `[0, 1]` (e.g. `"0.5"`); the PIK fraction is `1 - cashFraction`.
/// @returns A checked split coupon mode.
/// @throws Error - Throws with kind `invalid_type` for a non-string or `validation` for an invalid decimal or a fraction outside `[0, 1]`.
#[wasm_bindgen(js_name = pikModeSplit, unchecked_return_type = "generated.valuations.PikMode")]
pub fn pik_mode_split(
    #[wasm_bindgen(js_name = cashFraction, unchecked_param_type = "string")] cash_fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let cash_fraction = crate::utils::wire::js_decimal(&cash_fraction, "cashFraction")?.0;
    let mode = PikMode::split(cash_fraction).map_err(to_js_err)?;
    to_js_value(&mode)
}

/// Specify the two coupon rates available for a PIK election.
/// @param cashRate - Finite nonnegative annual decimal rate if paid in cash.
/// @param pikRate - Finite nonnegative annual decimal rate if added to principal.
/// @returns A checked toggle coupon mode. An exercise rule selects the applicable rate.
/// @throws Error - Throws with kind `invalid_type` for non-numbers or `validation` for negative or non-finite rates.
#[wasm_bindgen(js_name = pikModeToggle, unchecked_return_type = "generated.valuations.PikMode")]
pub fn pik_mode_toggle(
    #[wasm_bindgen(js_name = cashRate, unchecked_param_type = "number")] cash_rate: JsValue,
    #[wasm_bindgen(js_name = pikRate, unchecked_param_type = "number")] pik_rate: JsValue,
) -> Result<JsValue, JsValue> {
    let mode = PikMode::toggle(
        js_f64(&cash_rate, "cashRate")?,
        js_f64(&pik_rate, "pikRate")?,
    )
    .map_err(to_js_err)?;
    to_js_value(&mode)
}

/// Build a PIK schedule with cash payments before the first step.
/// @param steps - Pairs of strictly ascending finite year fractions from valuation and their coupon modes, as an array or JSON string.
/// @returns The checked schedule, with each mode in force from its step time inclusive.
/// @throws Error - Throws with kind `validation` for malformed pairs, invalid modes or non-increasing step times.
#[wasm_bindgen(js_name = pikScheduleStepped, unchecked_return_type = "generated.valuations.PikSchedule")]
pub fn pik_schedule_stepped(
    #[wasm_bindgen(
        unchecked_param_type = "Array<[number, generated.valuations.PikMode]> | string"
    )]
    steps: JsValue,
) -> Result<JsValue, JsValue> {
    let schedule = PikSchedule::stepped(from_js_json(&steps, "steps")?).map_err(to_js_err)?;
    to_js_value(&schedule)
}

/// The PIK mode in force at a time (mirrors Rust `PikSchedule::mode_at`).
/// @param schedule - `PikSchedule` plain object or JSON string.
/// @param t - Finite year fraction from valuation.
/// @returns The `PikMode` applying at `t`.
/// @throws Error - Throws with kind `validation` for an invalid schedule or non-finite time, and kind `invalid_type` if `t` is not a number.
#[wasm_bindgen(js_name = pikScheduleModeAt, unchecked_return_type = "generated.valuations.PikMode")]
pub fn pik_schedule_mode_at(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.PikSchedule | string")]
    schedule: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] t: JsValue,
) -> Result<JsValue, JsValue> {
    let schedule: PikSchedule = from_js_json(&schedule, "schedule")?;
    to_js_value(&schedule.mode_at(js_f64(&t, "t")?).map_err(to_js_err)?)
}
