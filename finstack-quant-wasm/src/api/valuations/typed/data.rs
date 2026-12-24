//! Constructors and methods of the instrument data types.
//!
//! Instrument sub-specs (pool assets, tranches, penalties, PIK schedules,
//! index presets, ...) cross the boundary as plain objects typed by the
//! schema-generated TypeScript types. The Rust constructors and methods of
//! those types are bound here as free functions that take and return the
//! plain object: `PoolAsset::fixed_rate_bond` is
//! `valuations.instruments.poolAssetFixedRateBond`, and so on. Monetary
//! amounts, tenors and day counts are their serde shapes here
//! (`{ amount, currency }`, `"act_360"`), not WASM handles.

use super::structured::JsTrancheBuilder;
use crate::utils::input::{
    from_js_json, js_f64, js_int, js_opt_f64, js_opt_string, js_string, js_uint,
};
use crate::utils::wire::{js_date, js_opt_date, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams;
use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::{
    AmortizationEvent, FacilityProjection,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, CoverageRules, CoverageTestSpec, InstrumentCollateral, LiquidationSpec,
    PenaltyStep, PoolAccounts, PoolAsset, PrepaymentPenalty, Tranche, TrancheCashflows,
    TrancheStructure, Waterfall,
};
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
/// const merton = new models.credit.MertonModel(100, 0.2, 80, 0.03);
/// const config = new valuations.instruments.MertonMcConfig(merton.toJson(), 0.4).stepsPerYear(24);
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
    /// Create a configuration with the Rust defaults (cash coupons, discrete barrier monitoring).
    /// @param merton - `MertonModel` plain object or JSON string: asset value, asset volatility, debt barrier and risk-free rate.
    /// @param recoveryRate - Recovery on default as a decimal fraction of the accreted notional, in `[0, 1]`.
    /// @returns The configuration with Rust defaults for every other field.
    /// @throws Error - Throws with kind `validation` if `merton` does not match the `MertonModel` schema or `recoveryRate` is outside `[0, 1]`, and kind `invalid_type` for a wrong argument type.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "generated.valuations.MertonModel | string")] merton: JsValue,
        #[wasm_bindgen(js_name = "recoveryRate", unchecked_param_type = "number")]
        recovery_rate: JsValue,
    ) -> Result<JsMertonMcConfig, JsValue> {
        MertonMcConfig::new(
            from_js_json(&merton, "merton")?,
            js_f64(&recovery_rate, "recoveryRate")?,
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
/// @param cashFraction - Decimal fraction paid in cash, in [0, 1].
/// @param pikFraction - Decimal fraction capitalized into principal, in [0, 1].
/// @returns A checked split coupon mode.
/// @throws Error - Throws with kind `invalid_type` for non-numbers or `validation` for invalid fractions or a sum differing from one by more than 1e-10.
#[wasm_bindgen(js_name = pikModeSplit, unchecked_return_type = "generated.valuations.PikMode")]
pub fn pik_mode_split(
    #[wasm_bindgen(js_name = cashFraction, unchecked_param_type = "number")] cash_fraction: JsValue,
    #[wasm_bindgen(js_name = pikFraction, unchecked_param_type = "number")] pik_fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let mode = PikMode::split(
        js_f64(&cash_fraction, "cashFraction")?,
        js_f64(&pik_fraction, "pikFraction")?,
    )
    .map_err(to_js_err)?;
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

// ---------------------------------------------------------------------------
// Structured-credit collateral and liabilities
// ---------------------------------------------------------------------------

/// Create a fluent `TrancheBuilder` (mirrors Rust `Tranche::builder`).
/// @returns An empty tranche builder.
#[wasm_bindgen(js_name = trancheBuilder)]
pub fn tranche_builder() -> JsTrancheBuilder {
    JsTrancheBuilder::new()
}

/// Build a tranche structure whose attachment points come from the balances.
///
/// Mirrors Rust `TrancheStructure::from_balances`: tranches are ordered by
/// seniority and each one attaches where the more junior ones detach.
/// @param tranches - `Tranche` plain objects (or a JSON array string).
/// @returns The validated `TrancheStructure` plain object.
/// @throws Error - Throws with kind `validation` if a tranche does not match the `Tranche` schema or the structure is invalid (empty, mixed currencies, duplicate ids).
#[wasm_bindgen(js_name = trancheStructureFromBalances, unchecked_return_type = "generated.valuations.TrancheStructure")]
pub fn tranche_structure_from_balances(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.Tranche[] | string")]
    tranches: JsValue,
) -> Result<JsValue, JsValue> {
    let tranches: Vec<Tranche> = from_js_json(&tranches, "tranches")?;
    to_js_value(&TrancheStructure::from_balances(tranches).map_err(to_js_err)?)
}

/// Sum the tranche balances on the structure's native currency basis.
/// @param structure - Tranche structure object or JSON text.
/// @returns Total tranche balance as a Money wire value.
/// @throws Error - Throws if the structure is malformed, currencies differ, or the amount overflows.
#[wasm_bindgen(js_name = trancheStructureTotalSize, unchecked_return_type = "MoneyValue")]
pub fn tranche_structure_total_size(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.TrancheStructure | string")]
    structure: JsValue,
) -> Result<JsValue, JsValue> {
    let structure: TrancheStructure = from_js_json(&structure, "structure")?;
    to_js_value(&structure.total_size().map_err(to_js_err)?)
}

/// Resolve whether the tranche's interest must be paid without deferral.
/// @param tranche - Tranche object or JSON text, including any explicit non-deferrable election.
/// @returns The resolved interest treatment, using the tranche rules when the flag is absent.
/// @throws Error - Throws if the input does not match the tranche schema.
#[wasm_bindgen(js_name = trancheIsNonDeferrable)]
pub fn tranche_is_non_deferrable(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.Tranche | string")]
    tranche: JsValue,
) -> Result<bool, JsValue> {
    let tranche: Tranche = from_js_json(&tranche, "tranche")?;
    Ok(tranche.is_non_deferrable())
}

/// Read the tranche's waterfall payment priority.
/// @param tranche - Tranche object or JSON text, including its optional authored priority.
/// @returns The nonnegative integer priority used to order tranche payments.
/// @throws Error - Throws if the input does not match the tranche schema.
#[wasm_bindgen(js_name = tranchePaymentPriority)]
pub fn tranche_payment_priority(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.Tranche | string")]
    tranche: JsValue,
) -> Result<u32, JsValue> {
    let tranche: Tranche = from_js_json(&tranche, "tranche")?;
    Ok(tranche.payment_priority)
}

/// Resolve liquidation proceeds after modeled costs.
/// @param spec - Liquidation specification object or JSON text, with recovery and cost terms.
/// @returns Net proceeds as a decimal fraction of the liquidated balance.
/// @throws Error - Throws if the input does not match the liquidation specification.
#[wasm_bindgen(js_name = liquidationSpecNetProceedsFraction)]
pub fn liquidation_spec_net_proceeds_fraction(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.LiquidationSpec | string")]
    spec: JsValue,
) -> Result<f64, JsValue> {
    let spec: LiquidationSpec = from_js_json(&spec, "spec")?;
    Ok(spec.net_proceeds_fraction())
}

/// Compute lender cashflows of an asset-backed facility projection.
/// @param projection - Facility projection object or JSON text containing the projected payments, fees and draws.
/// @returns Dated signed lender cashflows as ISO date and Money wire value pairs.
/// @throws Error - Throws for malformed projection data or when the signed cashflows cannot be combined.
#[wasm_bindgen(js_name = facilityProjectionLenderCashflows, unchecked_return_type = "[string, MoneyValue][]")]
pub fn facility_projection_lender_cashflows(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.FacilityProjection | string")]
    projection: JsValue,
) -> Result<JsValue, JsValue> {
    let projection: FacilityProjection = from_js_json(&projection, "projection")?;
    let cashflows: Vec<_> = projection
        .lender_cashflows()
        .map_err(to_js_err)?
        .into_iter()
        .map(|(date, money)| (date.to_string(), money))
        .collect();
    to_js_value(&cashflows)
}

/// Total every amount column of an asset-backed facility projection.
///
/// Free-function twin of Python `FacilityProjection.totals` (Rust `FacilityProjection::totals`).
/// @param projection - Facility projection object or JSON text containing the projected payments, fees and draws.
/// @returns `TableEnvelope` with one row and columns `interest`, `principal`, `commitment_fee`, `draw`, `lender_total` and `residual`: undiscounted sums in the facility currency.
/// @throws Error - Throws for malformed projection data, mixed currencies, or a total that is not finite.
#[wasm_bindgen(js_name = facilityProjectionTotals, unchecked_return_type = "TableEnvelope")]
pub fn facility_projection_totals(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.FacilityProjection | string")]
    projection: JsValue,
) -> Result<JsValue, JsValue> {
    let projection: FacilityProjection = from_js_json(&projection, "projection")?;
    to_js_value(&projection.totals().map_err(to_js_err)?)
}

/// Create a fixed-rate bond pool asset (mirrors Rust `PoolAsset::fixed_rate_bond`).
/// @param id - Asset identifier, unique within the pool.
/// @param balance - Current balance as a `Money` plain object.
/// @param rate - Annual coupon as a decimal (`0.07` = 7%).
/// @param maturity - Maturity date as an ISO-8601 string.
/// @param dayCount - Day-count serde name, e.g. `"30_360"`.
/// @returns The `PoolAsset` plain object.
/// @throws Error - Throws with kind `validation` if `balance`, `maturity` or `dayCount` is malformed, and kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = poolAssetFixedRateBond, unchecked_return_type = "generated.valuations.PoolAsset")]
pub fn pool_asset_fixed_rate_bond(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MoneyValue")] balance: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] rate: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] maturity: JsValue,
    #[wasm_bindgen(
        js_name = "dayCount",
        unchecked_param_type = "generated.valuations.PoolAsset['day_count']"
    )]
    day_count: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&PoolAsset::fixed_rate_bond(
        js_string(&id, "id")?,
        from_js_json(&balance, "balance")?,
        js_f64(&rate, "rate")?,
        js_date(&maturity, "maturity")?,
        js_wire(&day_count, "dayCount")?,
    ))
}

/// Create a floating-rate loan pool asset (mirrors Rust `PoolAsset::floating_rate_loan`).
/// @param id - Asset identifier, unique within the pool.
/// @param balance - Current balance as a `Money` plain object.
/// @param forwardCurveId - Forward curve projecting the loan's index, e.g. `"USD-SOFR-3M"`.
/// @param spreadBp - Margin over the index in basis points.
/// @param maturity - Maturity date as an ISO-8601 string.
/// @param dayCount - Day-count serde name, e.g. `"act_360"`.
/// @param resetLagDays - Business days (`weekends_only` calendar) before each accrual start on which the index fixes, e.g. `2` for term SOFR; must be non-negative for the deal to validate.
/// @returns The `PoolAsset` plain object.
/// @throws Error - Throws with kind `validation` if `balance`, `maturity` or `dayCount` is malformed, and kind `invalid_type` for a wrong argument type or a non-integer `resetLagDays`.
#[wasm_bindgen(js_name = poolAssetFloatingRateLoan, unchecked_return_type = "generated.valuations.PoolAsset")]
pub fn pool_asset_floating_rate_loan(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(unchecked_param_type = "MoneyValue")] balance: JsValue,
    #[wasm_bindgen(js_name = "forwardCurveId", unchecked_param_type = "string")]
    forward_curve_id: JsValue,
    #[wasm_bindgen(js_name = "spreadBp", unchecked_param_type = "number")] spread_bp: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] maturity: JsValue,
    #[wasm_bindgen(
        js_name = "dayCount",
        unchecked_param_type = "generated.valuations.PoolAsset['day_count']"
    )]
    day_count: JsValue,
    #[wasm_bindgen(js_name = "resetLagDays", unchecked_param_type = "number")]
    reset_lag_days: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&PoolAsset::floating_rate_loan(
        js_string(&id, "id")?,
        from_js_json(&balance, "balance")?,
        js_string(&forward_curve_id, "forwardCurveId")?,
        js_f64(&spread_bp, "spreadBp")?,
        js_date(&maturity, "maturity")?,
        js_wire(&day_count, "dayCount")?,
        js_int(&reset_lag_days, "resetLagDays")?,
    ))
}

/// Return a copy of a pool with its reserve account configured.
/// @param pool - `AssetPool` plain object or JSON string.
/// @param reserveAccount - Opening reserve balance as a `Money` plain object.
/// @param reserveAccountRate - Annual interest rate earned on the reserve, as a decimal.
/// @param reserveTarget - Optional reserve target as a `Money` plain object; omit for no target.
/// @param reserveInterestDestination - Optional `ReserveInterestDestination` plain object; omit for the Rust default (interest stays in the reserve).
/// @returns A new `AssetPool` plain object with the reserve fields set.
/// @throws Error - Throws with kind `validation` if an argument does not match its schema, and kind `invalid_type` if `reserveAccountRate` is not a number.
#[wasm_bindgen(js_name = assetPoolWithReserve, unchecked_return_type = "generated.valuations.AssetPool")]
pub fn asset_pool_with_reserve(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(js_name = "reserveAccount", unchecked_param_type = "MoneyValue")]
    reserve_account: JsValue,
    #[wasm_bindgen(js_name = "reserveAccountRate", unchecked_param_type = "number")]
    reserve_account_rate: JsValue,
    #[wasm_bindgen(
        js_name = "reserveTarget",
        unchecked_optional_param_type = "MoneyValue | null"
    )]
    reserve_target: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "reserveInterestDestination",
        unchecked_optional_param_type = "generated.valuations.AssetPool['reserve_interest_destination'] | null"
    )]
    reserve_interest_destination: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(
        &pool.with_reserve(
            from_js_json(&reserve_account, "reserveAccount")?,
            js_f64(&reserve_account_rate, "reserveAccountRate")?,
            present(reserve_target.as_ref())
                .map(|value| from_js_json(value, "reserveTarget"))
                .transpose()?,
            present(reserve_interest_destination.as_ref())
                .map(|value| from_js_json(value, "reserveInterestDestination"))
                .transpose()?,
        ),
    )
}

/// Read a pool policy from its canonical shorthand label or structured JSON value.
fn parse_pool_option<T>(value: &JsValue, field: &str) -> Result<T, JsValue>
where
    T: std::str::FromStr<Err = finstack_quant_core::Error> + serde::de::DeserializeOwned,
{
    if let Some(text) = value.as_string() {
        let trimmed = text.trim();
        if trimmed.starts_with('{') {
            return from_js_json(value, field);
        }
        return trimmed.parse().map_err(to_js_err);
    }
    from_js_json(value, field)
}

/// Return a copy of a pool backed by instrument collateral (mirrors Rust `AssetPool::with_instruments`).
///
/// Constructs `InstrumentCollateral::new(...)`, defaulting omitted or `null`
/// `callExercise` and `putExercise` policies to the Rust defaults
/// (`"contractual"` and `"never"`). Both shorthand strings (`"first_call"`,
/// `"first_put"`, etc.) and structured policy objects/JSON strings are accepted.
/// @param pool - `AssetPool` plain object or JSON string.
/// @param bonds - Optional array of `Bond` plain objects (or JSON string); defaults to empty.
/// @param termLoans - Optional array of `TermLoan` plain objects (or JSON string); defaults to empty.
/// @param revolvers - Optional array of `RevolvingCredit` plain objects (or JSON string); defaults to empty.
/// @param callExercise - Optional deal-level call exercise policy shorthand string (`"contractual"`, `"first_call"`, `"worst"`), `CallExercisePolicy` object, or JSON string; defaults to `"contractual"`.
/// @param putExercise - Optional deal-level put exercise policy shorthand string (`"never"`, `"first_put"`), `PutExercisePolicy` object, or JSON string; defaults to `"never"`.
/// @param overrides - Optional array of `InstrumentExerciseOverride` objects (or JSON string); defaults to empty.
/// @returns A new `AssetPool` plain object with `instruments` populated.
/// @throws Error - Throws with kind `validation` if `pool`, any instrument array, an exercise policy, or `overrides` fails parsing or validation.
#[wasm_bindgen(js_name = assetPoolWithInstruments, unchecked_return_type = "generated.valuations.AssetPool")]
pub fn asset_pool_with_instruments(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['bonds'] | string | null"
    )]
    bonds: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "termLoans",
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['term_loans'] | string | null"
    )]
    term_loans: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['revolvers'] | string | null"
    )]
    revolvers: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "callExercise",
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['call_exercise'] | string | null"
    )]
    call_exercise: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "putExercise",
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['put_exercise'] | string | null"
    )]
    put_exercise: Option<JsValue>,
    #[wasm_bindgen(
        unchecked_optional_param_type = "NonNullable<generated.valuations.AssetPool['instruments']>['overrides'] | string | null"
    )]
    overrides: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    let bonds = present(bonds.as_ref())
        .map(|value| from_js_json(value, "bonds"))
        .transpose()?
        .unwrap_or_default();
    let term_loans = present(term_loans.as_ref())
        .map(|value| from_js_json(value, "termLoans"))
        .transpose()?
        .unwrap_or_default();
    let revolvers = present(revolvers.as_ref())
        .map(|value| from_js_json(value, "revolvers"))
        .transpose()?
        .unwrap_or_default();
    let call_exercise = present(call_exercise.as_ref())
        .map(|value| parse_pool_option(value, "callExercise"))
        .transpose()?;
    let put_exercise = present(put_exercise.as_ref())
        .map(|value| parse_pool_option(value, "putExercise"))
        .transpose()?;
    let overrides = present(overrides.as_ref())
        .map(|value| from_js_json(value, "overrides"))
        .transpose()?
        .unwrap_or_default();
    let collateral = InstrumentCollateral::new(
        bonds,
        term_loans,
        revolvers,
        call_exercise,
        put_exercise,
        overrides,
    );
    to_js_value(&pool.with_instruments(collateral))
}

/// Return a copy of a pool with account balances and performance tallies partially merged.
///
/// Mirrors Rust `AssetPool::with_accounts`: every non-`null` field provided in
/// `accounts` replaces the corresponding field on `pool`, while omitted or
/// `null` fields preserve `pool`'s existing value.
/// @param pool - `AssetPool` plain object or JSON string.
/// @param accounts - `PoolAccounts` plain object or JSON string with any subset of `original_balance`, `cumulative_defaults`, `cumulative_recoveries`, `cumulative_prepayments`, `cumulative_scheduled_amortization`, `collection_account`, and `excess_spread_account`.
/// @returns A new `AssetPool` plain object with the provided account fields updated.
/// @throws Error - Throws with kind `validation` if `pool` or `accounts` does not match its schema.
#[wasm_bindgen(js_name = assetPoolWithAccounts, unchecked_return_type = "generated.valuations.AssetPool")]
pub fn asset_pool_with_accounts(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.PoolAccounts | string")]
    accounts: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    let accounts: PoolAccounts = from_js_json(&accounts, "accounts")?;
    to_js_value(&pool.with_accounts(accounts))
}

/// Current balance of the whole pool (mirrors Rust `AssetPool::total_balance`).
///
/// Sums the loan-level assets, the representative lines or the instrument
/// collateral, whichever represents the pool; defaulted assets are included.
/// @param pool - `AssetPool` plain object or JSON string.
/// @returns Pool balance as a `Money` plain object (`{ amount, currency }`) in the pool currency.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, carries both asset rows and representative lines, or mixes currencies.
#[wasm_bindgen(js_name = assetPoolTotalBalance, unchecked_return_type = "MoneyValue")]
pub fn asset_pool_total_balance(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(&pool.total_balance().map_err(to_js_err)?)
}

/// Balance of the performing (non-defaulted) collateral (mirrors Rust `AssetPool::performing_balance`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @returns Performing balance as a `Money` plain object in the pool currency; equals the total balance when the pool has no loan-level assets.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema or its representation or currencies are inconsistent.
#[wasm_bindgen(js_name = assetPoolPerformingBalance, unchecked_return_type = "MoneyValue")]
pub fn asset_pool_performing_balance(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(&pool.performing_balance().map_err(to_js_err)?)
}

/// Weighted-average coupon of the performing fixed-rate collateral (mirrors Rust `AssetPool::wac`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @returns Balance-weighted coupon as an annual decimal (`0.07` = 7%); `undefined` when no performing fixed-rate collateral exists.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema.
#[wasm_bindgen(js_name = assetPoolWac)]
pub fn asset_pool_wac(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
) -> Result<Option<f64>, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    Ok(pool.wac())
}

/// Weighted-average spread of the performing collateral that carries an explicit spread (mirrors Rust `AssetPool::weighted_avg_spread_bp`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @returns Balance-weighted spread in basis points; `undefined` when no performing asset carries a spread.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema.
#[wasm_bindgen(js_name = assetPoolWeightedAvgSpreadBp)]
pub fn asset_pool_weighted_avg_spread_bp(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
) -> Result<Option<f64>, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    Ok(pool.weighted_avg_spread_bp())
}

/// Balance-weighted average remaining maturity (mirrors Rust `AssetPool::weighted_avg_maturity`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @param asOf - ISO-8601 date the remaining maturities are measured from.
/// @returns Weighted average maturity in years (ACT/365F from `asOf`); `undefined` when the pool balance is zero.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, `asOf` is malformed, or the pool balances are inconsistent.
#[wasm_bindgen(js_name = assetPoolWeightedAvgMaturity)]
pub fn asset_pool_weighted_avg_maturity(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<Option<f64>, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    pool.weighted_avg_maturity(js_date(&as_of, "asOf")?)
        .map_err(to_js_err)
}

/// Moody's diversity score of the pool (mirrors Rust `AssetPool::diversity_score`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @returns Diversity score over the assets that name an obligor; `undefined` when the pool balance is zero or no asset names an obligor.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema or the pool balances are inconsistent.
#[wasm_bindgen(js_name = assetPoolDiversityScore)]
pub fn asset_pool_diversity_score(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
) -> Result<Option<f64>, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    pool.diversity_score().map_err(to_js_err)
}

/// Loan-level assets of one obligor (mirrors Rust `AssetPool::assets_by_obligor`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @param obligorId - Obligor identifier matched exactly against each asset's `obligor_id`.
/// @returns `PoolAsset` plain objects in pool order; empty when none match.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, and kind `invalid_type` if `obligorId` is not a string.
#[wasm_bindgen(js_name = assetPoolAssetsByObligor, unchecked_return_type = "generated.valuations.PoolAsset[]")]
pub fn asset_pool_assets_by_obligor(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(js_name = "obligorId", unchecked_param_type = "string")] obligor_id: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(&pool.assets_by_obligor(&js_string(&obligor_id, "obligorId")?))
}

/// Loan-level assets in one industry (mirrors Rust `AssetPool::assets_by_industry`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @param industry - Industry label matched exactly against each asset's `industry`.
/// @returns `PoolAsset` plain objects in pool order; empty when none match.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, and kind `invalid_type` if `industry` is not a string.
#[wasm_bindgen(js_name = assetPoolAssetsByIndustry, unchecked_return_type = "generated.valuations.PoolAsset[]")]
pub fn asset_pool_assets_by_industry(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] industry: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(&pool.assets_by_industry(&js_string(&industry, "industry")?))
}

/// One row per payment date of a tranche's flows (mirrors Rust `TrancheCashflows::to_table`).
///
/// Python reaches the same table through `TrancheCashflows.to_dataframe`.
/// @param cashflows - `TrancheCashflows` plain object or JSON string, as `StructuredCredit.trancheCashflows` returns it.
/// @returns `TableEnvelope` with a `date` column in ascending order and float `cashflow`, `interest`, `principal`, `pik`, `deferred` and `writedown` columns in the flows' one currency, which the table does not state (read `total_interest.currency`). Flows on one date are summed per kind; a kind with no flow on a date is zero; the columns remain when there are no rows.
/// @throws Error - Throws with kind `validation` if `cashflows` does not match the `TrancheCashflows` schema or mixes currencies.
#[wasm_bindgen(js_name = trancheCashflowsTable, unchecked_return_type = "TableEnvelope")]
pub fn tranche_cashflows_table(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.TrancheCashflows | string")]
    cashflows: JsValue,
) -> Result<JsValue, JsValue> {
    let cashflows: TrancheCashflows = from_js_json(&cashflows, "cashflows")?;
    crate::utils::to_js_table_numeric(&cashflows.to_table().map_err(to_js_err)?)
}

/// Statistics, WARF and concentration of a collateral pool (mirrors Rust `pool_report`).
///
/// Each concentration table covers every asset row, defaulted assets included in balances and denominator, so its shares sum to 100%. Assets with no value on a dimension form one row with a null key. Rows are ordered by balance descending, then key ascending with the null key first. Representative lines and instrument collateral are normalized to asset rows first and land in the null-key rows.
/// @param pool - `AssetPool` plain object or JSON string, in any of its three representations.
/// @param asOf - ISO-8601 date the remaining maturities are measured from. It also stands in for the closing date when a pool is normalized: it ages representative lines and counts the delayed draws already funded on instrument collateral.
/// @returns `PoolReport` plain object: `total_balance` (the denominator of every share), `stats` (`PoolStats` of the same rows), `warf` (Moody's rating factor weighted by balance over the performing rows, unrated assets at the `NR` factor) and `by_obligor`, `by_industry`, `by_rating`, each a list of `PoolConcentrationEntry` with `balance_pct` in percent points. An empty pool reports zero balances and empty tables. `poolReportFieldUnits` states every unit.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, `asOf` is malformed, the pool cannot be normalized, an asset is not in the pool's base currency, or a rating has no Moody's factor.
#[wasm_bindgen(js_name = poolReport, unchecked_return_type = "generated.valuations.PoolReport")]
pub fn pool_report(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(
        &finstack_quant_valuations::instruments::fixed_income::structured_credit::pool_report(
            &pool,
            js_date(&as_of, "asOf")?,
        )
        .map_err(to_js_err)?,
    )
}

/// The three concentration tables of a pool report stacked as one long table (mirrors Rust `PoolReport::to_table`).
///
/// Python reaches the same table through `PoolReport.to_dataframe`.
/// @param report - `PoolReport` plain object or JSON string, as `poolReport` returns it.
/// @returns `TableEnvelope` with the obligor rows, then industry, then rating, each in report order, and columns `dimension` (`obligor`, `industry` or `rating`), `key` (nullable string, null for the assets with no value on the dimension), `balance` (float), `currency` (ISO code of the balance), `balance_pct` (percent points) and `asset_count` (integer). The columns remain when every table is empty.
/// @throws Error - Throws with kind `validation` if `report` does not match the `PoolReport` schema.
#[wasm_bindgen(js_name = poolReportTable, unchecked_return_type = "TableEnvelope")]
pub fn pool_report_table(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.PoolReport | string")]
    report: JsValue,
) -> Result<JsValue, JsValue> {
    let report: finstack_quant_valuations::instruments::fixed_income::structured_credit::PoolReport =
        from_js_json(&report, "report")?;
    crate::utils::to_js_table_numeric(&report.to_table())
}

/// Collateral-pool statistics at a date (mirrors Rust `calculate_pool_stats`).
/// @param pool - `AssetPool` plain object or JSON string.
/// @param asOf - ISO-8601 date the remaining maturities are measured from.
/// @returns `PoolStats` plain object: weighted-average coupon, spread (bp) and maturity (years), diversity score, obligor and industry counts, defaulted balance in percent points and undrawn commitment.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, `asOf` is malformed, or the pool balances are inconsistent.
#[wasm_bindgen(js_name = calculatePoolStats, unchecked_return_type = "generated.valuations.PoolStats")]
pub fn calculate_pool_stats(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.AssetPool | string")] pool: JsValue,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let pool: AssetPool = from_js_json(&pool, "pool")?;
    to_js_value(
        &finstack_quant_valuations::instruments::fixed_income::structured_credit::calculate_pool_stats(
            &pool,
            js_date(&as_of, "asOf")?,
        )
        .map_err(to_js_err)?,
    )
}

/// A present optional argument (`null` and `undefined` mean absent).
fn present(value: Option<&JsValue>) -> Option<&JsValue> {
    value.filter(|value| !value.is_null() && !value.is_undefined())
}

/// Validate a prepayment penalty and return its plain object.
fn penalty(value: PrepaymentPenalty) -> Result<JsValue, JsValue> {
    value.validate().map_err(to_js_err)?;
    to_js_value(&value)
}

/// `PrepaymentPenalty::Lockout`: voluntary prepayment is not allowed.
/// @param through - Optional last date of the lockout as an ISO-8601 string; omit for a lockout to maturity.
/// @returns The `PrepaymentPenalty` plain object.
/// @throws Error - Throws with kind `validation` if `through` is malformed, and kind `invalid_type` if it is not a string.
#[wasm_bindgen(js_name = prepaymentPenaltyLockout, unchecked_return_type = "generated.valuations.PrepaymentPenalty")]
pub fn prepayment_penalty_lockout(
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] through: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    penalty(PrepaymentPenalty::Lockout {
        through: js_opt_date(through.as_ref(), "through")?,
    })
}

/// `PrepaymentPenalty::Fixed`: a fixed percentage of the prepaid balance.
/// @param pct - Penalty in percent of the prepaid balance (`3` = 3%).
/// @param through - Optional last date the penalty applies, as an ISO-8601 string; omit for the life of the loan.
/// @returns The `PrepaymentPenalty` plain object.
/// @throws Error - Throws with kind `validation` if `pct` is negative or not finite or `through` is malformed, and kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = prepaymentPenaltyFixed, unchecked_return_type = "generated.valuations.PrepaymentPenalty")]
pub fn prepayment_penalty_fixed(
    #[wasm_bindgen(unchecked_param_type = "number")] pct: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] through: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    penalty(PrepaymentPenalty::Fixed {
        pct: js_f64(&pct, "pct")?,
        through: js_opt_date(through.as_ref(), "through")?,
    })
}

/// `PrepaymentPenalty::StepDown`: a declining schedule of percentages.
/// @param schedule - `[throughDate, pct]` pairs in increasing date order: `pct` percent of the prepaid balance applies through each ISO-8601 date.
/// @returns The `PrepaymentPenalty` plain object.
/// @throws Error - Throws with kind `validation` if `schedule` is not an array of `[string, number]` pairs, a date is malformed, or the schedule is empty, unordered or has a negative percentage.
#[wasm_bindgen(js_name = prepaymentPenaltyStepDown, unchecked_return_type = "generated.valuations.PrepaymentPenalty")]
pub fn prepayment_penalty_step_down(
    #[wasm_bindgen(unchecked_param_type = "[string, number][] | string")] schedule: JsValue,
) -> Result<JsValue, JsValue> {
    let rows: Vec<(String, f64)> = from_js_json(&schedule, "schedule")?;
    let schedule = rows
        .into_iter()
        .map(|(through, pct)| {
            Ok(PenaltyStep {
                through: crate::utils::parse_iso_date(&through)?,
                pct,
            })
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    penalty(PrepaymentPenalty::StepDown { schedule })
}

/// `PrepaymentPenalty::YieldMaintenance`: the lender is made whole on lost interest.
/// @param reinvestmentRate - Optional flat reinvestment rate as a decimal; omit to discount on `discountCurveId`.
/// @param discountCurveId - Optional discount curve used for the reinvestment yield; omit to use `reinvestmentRate`.
/// @param floorPct - Optional minimum penalty in percent of the prepaid balance.
/// @param through - Optional last date the penalty applies, as an ISO-8601 string; omit for the life of the loan.
/// @returns The `PrepaymentPenalty` plain object.
/// @throws Error - Throws with kind `validation` if neither or both of `reinvestmentRate` and `discountCurveId` are usable, a value is negative or not finite, or `through` is malformed; and kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = prepaymentPenaltyYieldMaintenance, unchecked_return_type = "generated.valuations.PrepaymentPenalty")]
pub fn prepayment_penalty_yield_maintenance(
    #[wasm_bindgen(
        js_name = "reinvestmentRate",
        unchecked_optional_param_type = "number | null"
    )]
    reinvestment_rate: Option<JsValue>,
    #[wasm_bindgen(
        js_name = "discountCurveId",
        unchecked_optional_param_type = "string | null"
    )]
    discount_curve_id: Option<JsValue>,
    #[wasm_bindgen(js_name = "floorPct", unchecked_optional_param_type = "number | null")]
    floor_pct: Option<JsValue>,
    #[wasm_bindgen(unchecked_optional_param_type = "string | null")] through: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    penalty(PrepaymentPenalty::YieldMaintenance {
        discount_curve_id: js_opt_string(discount_curve_id.as_ref(), "discountCurveId")?
            .map(Into::into),
        reinvestment_rate: js_opt_f64(reinvestment_rate.as_ref(), "reinvestmentRate")?,
        floor_pct: js_opt_f64(floor_pct.as_ref(), "floorPct")?,
        through: js_opt_date(through.as_ref(), "through")?,
    })
}

/// Standard CLO par-value test rules (mirrors Rust `CoverageRules::clo_standard`).
///
/// Performing collateral at par, defaulted collateral at recovery, a 7.5%
/// CCC bucket carried at market value and an 80% discount-obligation threshold.
/// @returns The `CoverageRules` plain object.
/// @throws Error - Throws if the value cannot be converted to JavaScript.
#[wasm_bindgen(js_name = coverageRulesCloStandard, unchecked_return_type = "generated.valuations.CoverageRules")]
pub fn coverage_rules_clo_standard() -> Result<JsValue, JsValue> {
    to_js_value(&CoverageRules::clo_standard())
}

/// Validate coverage rules (mirrors Rust `CoverageRules::validate`).
/// @param rules - `CoverageRules` plain object or JSON string.
/// @throws Error - Throws with kind `validation` if `rules` does not match the `CoverageRules` schema or a haircut, threshold or carry value is out of range.
#[wasm_bindgen(js_name = coverageRulesValidate)]
pub fn coverage_rules_validate(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.CoverageRules | string")]
    rules: JsValue,
) -> Result<(), JsValue> {
    let rules: CoverageRules = from_js_json(&rules, "rules")?;
    rules.validate().map_err(to_js_err)
}

/// Coverage tests a waterfall evaluates, in tier order (mirrors Rust `Waterfall::coverage_tests`).
/// @param waterfall - `Waterfall` plain object or JSON string.
/// @returns `CoverageTestSpec` plain objects in the order the waterfall runs them.
/// @throws Error - Throws with kind `validation` if `waterfall` does not match the `Waterfall` schema.
#[wasm_bindgen(js_name = waterfallCoverageTests, unchecked_return_type = "generated.valuations.CoverageTestSpec[]")]
pub fn waterfall_coverage_tests(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.Waterfall | string")]
    waterfall: JsValue,
) -> Result<JsValue, JsValue> {
    let waterfall: Waterfall = from_js_json(&waterfall, "waterfall")?;
    let tests: Vec<&CoverageTestSpec> = waterfall.coverage_tests().collect();
    to_js_value(&tests)
}

// ---------------------------------------------------------------------------
// Asset-backed facility terms
// ---------------------------------------------------------------------------

/// Validate an amortization event and return its plain object.
fn amortization_event(event: AmortizationEvent) -> Result<JsValue, JsValue> {
    event.validate().map_err(to_js_err)?;
    to_js_value(&event)
}

/// `AmortizationEvent::Date`: revolving stops on a scheduled date.
/// @param date - Date revolving stops, as an ISO-8601 string.
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if `date` is malformed, and kind `invalid_type` if it is not a string.
#[wasm_bindgen(js_name = amortizationEventDate, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_date(
    #[wasm_bindgen(unchecked_param_type = "string")] date: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::Date {
        date: js_date(&date, "date")?,
    })
}

/// `AmortizationEvent::CumulativeLoss`: revolving stops when losses pass a limit.
/// @param maxCumulativeLoss - Cumulative net loss limit as a decimal fraction of the original pool balance (`0.05` = 5%).
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if the limit is outside `(0, 1]`, and kind `invalid_type` if it is not a number.
#[wasm_bindgen(js_name = amortizationEventCumulativeLoss, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_cumulative_loss(
    #[wasm_bindgen(js_name = "maxCumulativeLoss", unchecked_param_type = "number")]
    max_cumulative_loss: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::CumulativeLoss {
        max_cumulative_loss: js_f64(&max_cumulative_loss, "maxCumulativeLoss")?,
    })
}

/// `AmortizationEvent::ExcessSpread`: revolving stops when excess spread falls below a floor.
/// @param minExcessSpread3m - Minimum three-month average annualized excess spread as a decimal (`0.01` = 1%).
/// @returns The `AmortizationEvent` plain object.
/// @throws Error - Throws with kind `validation` if the floor is not finite, and kind `invalid_type` if it is not a number.
#[wasm_bindgen(js_name = amortizationEventExcessSpread, unchecked_return_type = "generated.valuations.AmortizationEvent")]
pub fn amortization_event_excess_spread(
    #[wasm_bindgen(js_name = "minExcessSpread3m", unchecked_param_type = "number")]
    min_excess_spread_3m: JsValue,
) -> Result<JsValue, JsValue> {
    amortization_event(AmortizationEvent::ExcessSpread {
        min_excess_spread_3m: js_f64(&min_excess_spread_3m, "minExcessSpread3m")?,
    })
}

// ---------------------------------------------------------------------------
// CDS index and tranche presets
// ---------------------------------------------------------------------------

/// One `CdsIndexParams` preset factory `(series, version, couponBp)`.
macro_rules! index_preset {
    ($(#[$doc:meta])* $name:ident as $js_name:ident => $preset:ident) => {
        #[finstack_quant_wasm_macros::plain_docs]
        $(#[$doc])*
        /// @param series - Published series number of the index.
        /// @param version - Index version within the series after credit events (1 at launch).
        /// @param couponBp - Running fixed coupon in basis points.
        /// @returns The `CdsIndexParams` plain object for `CdsIndex.fromPreset`.
        /// @throws Error - Throws with kind `invalid_type` if `series` or `version` is not a whole number in `0..=65535` or `couponBp` is not a number.
        #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.valuations.CdsIndexParams")]
        pub fn $name(
            #[wasm_bindgen(unchecked_param_type = "number")] series: JsValue,
            #[wasm_bindgen(unchecked_param_type = "number")] version: JsValue,
            #[wasm_bindgen(js_name = "couponBp", unchecked_param_type = "number")] coupon_bp: JsValue,
        ) -> Result<JsValue, JsValue> {
            to_js_value(&CdsIndexParams::$preset(
                js_uint(&series, "series")?,
                js_uint(&version, "version")?,
                js_f64(&coupon_bp, "couponBp")?,
            ))
        }
    };
}

index_preset!(
    /// CDX North America Investment Grade preset (mirrors Rust `CdsIndexParams::cdx_na_ig`).
    cds_index_params_cdx_na_ig as cdsIndexParamsCdxNaIg => cdx_na_ig
);
index_preset!(
    /// CDX North America High Yield preset (mirrors Rust `CdsIndexParams::cdx_na_hy`).
    cds_index_params_cdx_na_hy as cdsIndexParamsCdxNaHy => cdx_na_hy
);
index_preset!(
    /// iTraxx Europe preset (mirrors Rust `CdsIndexParams::itraxx_europe`).
    cds_index_params_itraxx_europe as cdsIndexParamsItraxxEurope => itraxx_europe
);

/// Construct validated CDS tranche parameters from their named wire fields.
///
/// # Arguments
///
/// * `fields` - Tranche terms in the wire shape. Attachment and detachment are
///   in percent points, notional is positive Money, and coupon is in basis points.
///   Supply index version, dated pool credit events, and the copula selection.
///
/// @param fields - Tranche terms, with attachment and detachment in percent points, a positive Money notional, ISO-8601 maturity, and a finite running coupon in basis points. Supply the index version, dated pool credit events, and copula selection.
/// @returns The validated `CdsTrancheParams` object, including its credit history and dependence law.
/// @throws Error - Throws with kind `invalid_type` if the argument cannot be represented as JSON, and kind `validation` for invalid fields or tranche bounds.
#[wasm_bindgen(js_name = cdsTrancheParams, unchecked_return_type = "generated.valuations.CdsTrancheParams")]
pub fn cds_tranche_params(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.CdsTrancheParams")] fields: JsValue,
) -> Result<JsValue, JsValue> {
    let params: CdsTrancheParams = from_js_json(&fields, "fields")?;
    to_js_value(&params)
}

/// One `CdsTrancheParams` factory `(indexName, series, notional, maturity, couponBp)`.
macro_rules! tranche_preset {
    ($(#[$doc:meta])* $name:ident as $js_name:ident => $preset:ident) => {
        #[finstack_quant_wasm_macros::plain_docs]
        $(#[$doc])*
        /// @param indexName - Index family name, e.g. `"CDX.NA.IG"`.
        /// @param series - Published series number of the index.
        /// @param notional - Positive tranche notional as a `Money` plain object.
        /// @param maturity - Maturity date as an ISO-8601 string.
        /// @param couponBp - Finite running coupon in basis points.
        /// @returns The `CdsTrancheParams` plain object for `CdsTranche.standard`.
        /// @throws Error - Throws with kind `validation` for malformed market terms or a nonpositive `notional`, and kind `invalid_type` for a wrong argument type.
        #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.valuations.CdsTrancheParams")]
        pub fn $name(
            #[wasm_bindgen(js_name = "indexName", unchecked_param_type = "string")] index_name: JsValue,
            #[wasm_bindgen(unchecked_param_type = "number")] series: JsValue,
            #[wasm_bindgen(unchecked_param_type = "MoneyValue")] notional: JsValue,
            #[wasm_bindgen(unchecked_param_type = "string")] maturity: JsValue,
            #[wasm_bindgen(js_name = "couponBp", unchecked_param_type = "number")] coupon_bp: JsValue,
        ) -> Result<JsValue, JsValue> {
            let params = CdsTrancheParams::$preset(
                js_string(&index_name, "indexName")?,
                js_uint(&series, "series")?,
                from_js_json(&notional, "notional")?,
                js_date(&maturity, "maturity")?,
                js_f64(&coupon_bp, "couponBp")?,
            )
            .map_err(to_js_err)?;
            to_js_value(&params)
        }
    };
}

tranche_preset!(
    /// Equity tranche, 0% to 3% (mirrors Rust `CdsTrancheParams::gaussian_equity_tranche`).
    cds_tranche_params_gaussian_equity_tranche as cdsTrancheParamsGaussianEquityTranche => gaussian_equity_tranche
);
tranche_preset!(
    /// Mezzanine tranche, 3% to 7% (mirrors Rust `CdsTrancheParams::gaussian_mezzanine_tranche`).
    cds_tranche_params_gaussian_mezzanine_tranche as cdsTrancheParamsGaussianMezzanineTranche => gaussian_mezzanine_tranche
);

// ---------------------------------------------------------------------------
// Instrument JSON helpers
// ---------------------------------------------------------------------------

/// Wrap a bare instrument spec in the canonical envelope after validating it.
///
/// Mirrors Rust `pricer::instrument_envelope_from_spec`. This is the
/// construction route for every instrument type without a typed class (FRA,
/// deposit, inflation swaps, exotics, ...): build the type's `spec` object and
/// pass the returned envelope object straight to `priceInstrument` or
/// `instrumentCashflows`.
/// @param typeTag - Canonical instrument discriminator, one of `valuations.schema.instrumentTypes()`, e.g. `"forward_rate_agreement"` or `"fx_spot"`.
/// @param spec - The bare `spec` object for that type (plain object or JSON string); tagged `{type, spec}` payloads and envelopes are rejected.
/// @returns The canonical `finstack_quant.instrument/1` envelope as a plain object (`{ schema, instrument: { type, spec } }`); use `JSON.stringify` when the wire text is needed.
/// @throws Error - Throws with kind `validation` if `spec` is not a bare object, does not deserialize as a `typeTag` instrument, or fails instrument validation; kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = instrumentEnvelopeFromSpec, unchecked_return_type = "generated.valuations.InstrumentEnvelope")]
pub fn instrument_envelope_from_spec(
    #[wasm_bindgen(js_name = "typeTag", unchecked_param_type = "string")] type_tag: JsValue,
    #[wasm_bindgen(unchecked_param_type = "JsonInput")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let envelope = finstack_quant_valuations::pricer::instrument_envelope_from_spec(
        &js_string(&type_tag, "typeTag")?,
        crate::utils::input::from_js_json(&spec, "spec")?,
    )
    .map_err(to_js_err)?;
    crate::utils::to_js_value(&envelope)
}
