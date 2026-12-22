//! Cashflow builder specifications: constructors, presets and model
//! evaluations over wire values.
//!
//! Every spec crosses the boundary as the plain object (or wire string) its
//! serde contract describes, typed by the generated `cashflows` TypeScript
//! declarations. The Rust associated functions and methods are free functions
//! here: constructors return the canonical wire value, and methods take it as
//! their first argument.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{js_currency, js_f64, js_f64_seq, js_uint};
use crate::utils::wire::{js_date, js_decimal, js_opt_wire, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CouponType, DefaultModelSpec, FeeSpec, FloatingLegCompounding,
    FloatingRateSpec, Notional, PrepaymentModelSpec, RecoveryModelSpec, ScheduleParams,
};
use finstack_quant_core::wire::DecimalWire;
use wasm_bindgen::prelude::*;

/// Repay a fixed share of original principal at every coupon accrual boundary.
///
/// @param fraction - Exact decimal string in `[0, 1]`. `"0.05"` means 5% per boundary regardless of its length.
/// @returns A `percent_of_original_per_period` rule with the fraction encoded as a canonical decimal string.
/// @throws If `fraction` is not a string (kind `invalid_type`), is malformed, exceeds decimal precision or falls outside the allowed range (kind `validation`).
#[wasm_bindgen(
    js_name = amortizationSpecPercentOfOriginalPerPeriod,
    unchecked_return_type = "generated.cashflows.AmortizationSpec"
)]
pub fn amortization_spec_percent_of_original_per_period(
    #[wasm_bindgen(unchecked_param_type = "string")] fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let fraction = js_decimal(&fraction, "fraction")?.0;
    to_js_value(&AmortizationSpec::percent_of_original_per_period(fraction).map_err(to_js_err)?)
}

/// Repay a fixed share of the remaining principal at every coupon accrual boundary.
///
/// @param fraction - Exact decimal string in `[0, 1]`. `"0.05"` means 5% per boundary regardless of its length.
/// @returns A `percent_of_remaining_per_period` rule with the fraction encoded as a canonical decimal string.
/// @throws If `fraction` is not a string (kind `invalid_type`), is malformed, exceeds decimal precision or falls outside the allowed range (kind `validation`).
#[wasm_bindgen(
    js_name = amortizationSpecPercentOfRemainingPerPeriod,
    unchecked_return_type = "generated.cashflows.AmortizationSpec"
)]
pub fn amortization_spec_percent_of_remaining_per_period(
    #[wasm_bindgen(unchecked_param_type = "string")] fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let fraction = js_decimal(&fraction, "fraction")?.0;
    to_js_value(&AmortizationSpec::percent_of_remaining_per_period(fraction).map_err(to_js_err)?)
}

/// Construct a coupon paid partly in cash and partly capitalized into principal.
///
/// @param cashFraction - Exact decimal string in `[0, 1]`: the share of each coupon paid in cash.
/// @param pikFraction - Exact decimal string in `[0, 1]`: the share added to principal. The two shares must sum to exactly one.
/// @returns A `split` coupon type with both shares encoded as canonical decimal strings.
/// @throws If a share is not a string (kind `invalid_type`), is malformed, falls outside `[0, 1]`, or the shares do not sum to one (kind `validation`).
#[wasm_bindgen(
    js_name = couponTypeSplit,
    unchecked_return_type = "generated.cashflows.CouponType"
)]
pub fn coupon_type_split(
    #[wasm_bindgen(js_name = cashFraction, unchecked_param_type = "string")] cash_fraction: JsValue,
    #[wasm_bindgen(js_name = pikFraction, unchecked_param_type = "string")] pik_fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let cash = js_decimal(&cash_fraction, "cashFraction")?.0;
    let pik = js_decimal(&pik_fraction, "pikFraction")?.0;
    to_js_value(&CouponType::split(cash, pik).map_err(to_js_err)?)
}

/// Return the quoted share of a coupon paid in cash.
///
/// @param coupon - Coupon settlement: `"cash"`, `"pik"`, or a split carrying both shares as exact decimal strings. Accepts the wire value or its JSON text.
/// @returns Exact decimal share as a string: `"1"` for cash, `"0"` for PIK, or the stored cash fraction for a split. Split shares are reported as quoted.
/// @throws If `coupon` cannot be decoded as a coupon type (kind `invalid_type` or `validation`).
#[wasm_bindgen(
    js_name = couponTypeGetCashFraction,
    unchecked_return_type = "generated.valuations.DecimalWire"
)]
pub fn coupon_type_get_cash_fraction(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.CouponType | string")]
    coupon: JsValue,
) -> Result<JsValue, JsValue> {
    let coupon = js_wire::<CouponType>(&coupon, "coupon")?;
    to_js_value(&DecimalWire::from(coupon.get_cash_fraction()))
}

/// Return the quoted share of a coupon capitalized into principal.
///
/// @param coupon - Coupon settlement: `"cash"`, `"pik"`, or a split carrying both shares as exact decimal strings. Accepts the wire value or its JSON text.
/// @returns Exact decimal share as a string: `"0"` for cash, `"1"` for PIK, or the stored PIK fraction for a split. Split shares are reported as quoted.
/// @throws If `coupon` cannot be decoded as a coupon type (kind `invalid_type` or `validation`).
#[wasm_bindgen(
    js_name = couponTypeGetPikFraction,
    unchecked_return_type = "generated.valuations.DecimalWire"
)]
pub fn coupon_type_get_pik_fraction(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.CouponType | string")]
    coupon: JsValue,
) -> Result<JsValue, JsValue> {
    let coupon = js_wire::<CouponType>(&coupon, "coupon")?;
    to_js_value(&DecimalWire::from(coupon.get_pik_fraction()))
}

/// Return the balance-sampling convention for a periodic fee.
///
/// @param spec - Fee specification as a tagged wire object or JSON text.
/// @returns `"point_in_time"` for starting-balance accrual (also the default), `"time_weighted_average"` for accrual over constant-balance intervals, or `null` for a one-time fixed fee.
/// @throws If `spec` cannot be decoded as a fee specification (kind `invalid_type` or `validation`).
#[wasm_bindgen(
    js_name = feeSpecGetAccrualBasis,
    unchecked_return_type = "generated.cashflows.FeeAccrualBasis | null"
)]
pub fn fee_spec_get_accrual_basis(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FeeSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec = js_wire::<FeeSpec>(&spec, "spec")?;
    to_js_value(&spec.get_accrual_basis())
}

/// Return the irregular-period convention for a periodic fee schedule.
///
/// @param spec - Fee specification as a tagged wire object or JSON text.
/// @returns The stub convention, `"short_front"` if omitted, or `null` for a one-time fixed fee.
/// @throws If `spec` cannot be decoded as a fee specification (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = feeSpecGetStub, unchecked_return_type = "generated.cashflows.StubKind | null")]
pub fn fee_spec_get_stub(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FeeSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec = js_wire::<FeeSpec>(&spec, "spec")?;
    to_js_value(&spec.get_stub())
}

macro_rules! zero_arg_specs {
    ($ty:ident, $ret_ty:literal => {
        $(
            $(#[$doc:meta])*
            $method:ident as $fn_name:ident => $js_name:ident;
        )+
    }) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name, unchecked_return_type = $ret_ty)]
            pub fn $fn_name() -> Result<JsValue, JsValue> {
                to_js_value(&$ty::$method())
            }
        )+
    };
}

macro_rules! validate_specs {
    ($(
        $(#[$doc:meta])*
        fn $fn_name:ident($param:ident : $ty:ty => $param_ty:literal) as $js_name:ident;
    )+) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name)]
            pub fn $fn_name(
                #[wasm_bindgen(unchecked_param_type = $param_ty)] $param: JsValue,
            ) -> Result<(), JsValue> {
                js_wire::<$ty>(&$param, stringify!($param))?
                    .validate()
                    .map_err(to_js_err)
            }
        )+
    };
}

macro_rules! spread_float_specs {
    ($(
        $(#[$doc:meta])*
        $method:ident as $fn_name:ident => $js_name:ident;
    )+) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name, unchecked_return_type = "generated.cashflows.FloatingRateSpec")]
            pub fn $fn_name(
                #[wasm_bindgen(js_name = "spreadBp", unchecked_param_type = "string")]
                spread_bp: JsValue,
            ) -> Result<JsValue, JsValue> {
                to_js_value(&FloatingRateSpec::$method(
                    js_decimal(&spread_bp, "spreadBp")?.0,
                ))
            }
        )+
    };
}

/// List the overnight fixings behind one accrual period and how they compound.
///
/// Uses the observation calendar, lookback, observation shift, lockout and daily
/// index bounds that the cashflow builder applies.
///
/// @param spec - `FloatingRateSpec` wire object with overnight compounding; an omitted `fixing_calendar_id` uses the registered index's own calendar, or weekends only for an unregistered index, which also needs `overnight_basis`.
/// @param accrualStart - ISO-8601 inclusive start of the coupon accrual period.
/// @param accrualEnd - ISO-8601 exclusive end of the coupon accrual period.
/// @param market - Supplies `FIXING:{index_id}` for published dates and the spec's forward curve for later ones.
/// @param asOf - ISO-8601 valuation date separating published from projected fixings.
/// @returns `TableEnvelope` with columns `observation_date`, `weight_start`, `weight_end`, `weight_days`, `rate`, `published`, `growth_factor` and `accrued_return`, one row per fixing. The last `accrued_return` is the index part of the coupon return, before spread, gearing, all-in bounds and period-level index bounds. Under an observation shift the weight dates are the shifted days.
/// @throws `TypeError` for a mistyped argument; `FinstackError` (kind `validation`) when the spec does not compound an overnight rate, the dates are reversed or a published fixing is missing, and (kind `not_found`) when a projected fixing has no forward curve.
#[wasm_bindgen(
    js_name = floatingRateSpecOvernightFixings,
    unchecked_return_type = "TableEnvelope"
)]
pub fn floating_rate_spec_overnight_fixings(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FloatingRateSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "accrualStart", unchecked_param_type = "string")]
    accrual_start: JsValue,
    #[wasm_bindgen(js_name = "accrualEnd", unchecked_param_type = "string")] accrual_end: JsValue,
    market: &JsMarketContext,
    #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
) -> Result<JsValue, JsValue> {
    let table = js_wire::<FloatingRateSpec>(&spec, "spec")?
        .overnight_fixings(
            js_date(&accrual_start, "accrualStart")?,
            js_date(&accrual_end, "accrualEnd")?,
            market.inner(),
            js_date(&as_of, "asOf")?,
        )
        .and_then(|fixings| fixings.to_table())
        .map_err(to_js_err)?;
    to_js_value(&table)
}

// --- Validation ------------------------------------------------------------------

validate_specs! {
    /// Check a floating-rate specification's reset lag, caps and floors.
    ///
    /// @param spec - `FloatingRateSpec` wire object.
    /// @throws If `spec` is not a `FloatingRateSpec`, its reset lag is negative, its index floor exceeds its index cap, or its all-in floor exceeds its all-in cap (kind `validation`).
    fn floating_rate_spec_validate(spec: FloatingRateSpec => "generated.cashflows.FloatingRateSpec") as floatingRateSpecValidate;

    /// Check a standalone notional assuming no extra funding for its balloon.
    ///
    /// @param notional - `Notional` wire object.
    /// @throws If `notional` is not a `Notional`, its initial balance is negative or non-finite, or its amortization rule mixes currencies, exceeds the initial balance, has a percentage outside `[0, 1]` or has dates out of order (kind `validation`).
    fn notional_validate(notional: Notional => "generated.cashflows.Notional") as notionalValidate;

    /// Check a default model's curve parameters.
    ///
    /// @param spec - `DefaultModelSpec` wire object.
    /// @throws If `spec` is not a `DefaultModelSpec`, or its CDR, SDA multiplier, vector, cumulative-loss or timing parameters are out of range (kind `validation`).
    fn default_model_spec_validate(spec: DefaultModelSpec => "generated.cashflows.DefaultModelSpec") as defaultModelSpecValidate;

    /// Check a prepayment model's curve parameters.
    ///
    /// @param spec - `PrepaymentModelSpec` wire object.
    /// @throws If `spec` is not a `PrepaymentModelSpec`, or its CPR, PSA multiplier, ABS speed or vector is out of range (kind `validation`).
    fn prepayment_model_spec_validate(spec: PrepaymentModelSpec => "generated.cashflows.PrepaymentModelSpec") as prepaymentModelSpecValidate;

    /// Check a recovery model's rate and severity vector.
    ///
    /// @param spec - `RecoveryModelSpec` wire object.
    /// @throws If `spec` is not a `RecoveryModelSpec`, its rate is outside `[0, 1]`, or its severity vector is empty or holds a value outside `[0, 1]` (kind `validation`).
    fn recovery_model_spec_validate(spec: RecoveryModelSpec => "generated.cashflows.RecoveryModelSpec") as recoveryModelSpecValidate;

    /// Check schedule conventions before building a schedule.
    ///
    /// @param params - `ScheduleParams` wire object.
    /// @throws If `params` is not a `ScheduleParams`, its `calendar_id` names no registered holiday calendar (other than `"weekends_only"`), or its payment lag is negative (kind `validation`).
    fn schedule_params_validate(params: ScheduleParams => "generated.cashflows.ScheduleParams") as scheduleParamsValidate;
}

// --- Floating-rate conventions ----------------------------------------------

zero_arg_specs! { FloatingLegCompounding, "generated.cashflows.FloatingLegCompounding" => {
    /// USD SOFR FRN compounding convention: ISDA 2021 observation shift of 2 business days (Rust `FloatingLegCompounding::sofr_observation_shift`).
    ///
    /// @returns `FloatingLegCompounding` wire value `{ compounded_with_observation_shift: { shift_days: 2 } }`.
    sofr_observation_shift as floating_leg_compounding_sofr_observation_shift => floatingLegCompoundingSofrObservationShift;

    /// GBP SONIA FRN compounding convention: ISDA 2021 observation shift of 5 business days (Rust `FloatingLegCompounding::sonia_observation_shift`).
    ///
    /// @returns `FloatingLegCompounding` wire value `{ compounded_with_observation_shift: { shift_days: 5 } }`.
    sonia_observation_shift as floating_leg_compounding_sonia_observation_shift => floatingLegCompoundingSoniaObservationShift;
}}

/// Whether a compounding convention builds the period rate from daily overnight
/// fixings (Rust `FloatingLegCompounding::is_overnight`).
///
/// @param value - `FloatingLegCompounding` wire value (for example `"simple"` or `{ compounded_in_arrears: { lookback_days: 0 } }`).
/// @returns `false` for `"simple"`, `true` for every other convention.
/// @throws If `value` is not a `FloatingLegCompounding` wire value (kind `validation`).
#[wasm_bindgen(js_name = floatingLegCompoundingIsOvernight)]
pub fn floating_leg_compounding_is_overnight(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FloatingLegCompounding")]
    value: JsValue,
) -> Result<bool, JsValue> {
    Ok(js_wire::<FloatingLegCompounding>(&value, "value")?.is_overnight())
}

spread_float_specs! {
    /// USD SOFR floating-rate specification (curve `USD-SOFR`, compounded in arrears).
    ///
    /// @param spreadBp - Spread over the index in basis points, as an exact decimal string (`"150"` = 1.50%).
    /// @returns `FloatingRateSpec` wire object with the Rust SOFR conventions.
    /// @throws If `spreadBp` is not a string (kind `invalid_type`) or not a decimal number (kind `validation`).
    sofr as floating_rate_spec_sofr => floatingRateSpecSofr;

    /// GBP SONIA floating-rate specification (curve `GBP-SONIA`, compounded in arrears).
    ///
    /// @param spreadBp - Spread over the index in basis points, as an exact decimal string (`"150"` = 1.50%).
    /// @returns `FloatingRateSpec` wire object with the Rust SONIA conventions.
    /// @throws If `spreadBp` is not a string (kind `invalid_type`) or not a decimal number (kind `validation`).
    sonia as floating_rate_spec_sonia => floatingRateSpecSonia;

    /// EUR 3-month EURIBOR floating-rate specification (term rate set in advance).
    ///
    /// @param spreadBp - Spread over the index in basis points, as an exact decimal string (`"150"` = 1.50%).
    /// @returns `FloatingRateSpec` wire object with the Rust EURIBOR 3M conventions.
    /// @throws If `spreadBp` is not a string (kind `invalid_type`) or not a decimal number (kind `validation`).
    euribor_3m as floating_rate_spec_euribor_3m => floatingRateSpecEuribor3m;
}

// --- Notional ------------------------------------------------------------------

/// Construct a notional and check its terms independently of future funding.
///
/// @param initial - Opening principal as nonnegative money in the leg currency.
/// @param amort - Optional amortization rule in that currency, defaulting to a bullet. Schedule construction checks funding on each economic date.
/// @returns Checked notional with exact decimal amounts, ready to use in a schedule specification.
/// @throws If the balance is negative or the rule contains invalid amounts, currencies, weights or dates (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = notionalNew, unchecked_return_type = "generated.cashflows.Notional")]
pub fn notional_new(
    #[wasm_bindgen(unchecked_param_type = "MoneyValue")] initial: JsValue,
    #[wasm_bindgen(unchecked_optional_param_type = "generated.cashflows.AmortizationSpec | null")]
    amort: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let initial = js_wire(&initial, "initial")?;
    let amort = js_opt_wire(amort.as_ref(), "amort")?.unwrap_or_default();
    to_js_value(&Notional::new(initial, amort).map_err(to_js_err)?)
}

/// Bullet notional of a given amount: no amortization.
///
/// @param amount - Finite, nonnegative opening balance in major currency units.
/// @param currency - ISO-4217 currency code such as `"USD"`.
/// @returns `Notional` wire object `{ initial, amort: "none" }`.
/// @throws If `amount` is negative, non-finite or outside the decimal range, or `currency` is not an ISO-4217 code (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = notionalPar, unchecked_return_type = "generated.cashflows.Notional")]
pub fn notional_par(
    #[wasm_bindgen(unchecked_param_type = "number")] amount: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "generated.core.Currency | Lowercase<generated.core.Currency>"
    )]
    currency: JsValue,
) -> Result<JsValue, JsValue> {
    let currency = js_currency(&currency, "currency")?;
    let notional = Notional::par(js_f64(&amount, "amount")?, currency).map_err(to_js_err)?;
    to_js_value(&notional)
}

// --- Credit model constructors ----------------------------------------------------

macro_rules! credit_model_factories {
    ($ty:ident, $ret_ty:literal => {
        $(
            $(#[$doc:meta])*
            $method:ident as $fn_name:ident => $js_name:ident(
                $($arg:ident : $label:literal => $convert:ident : $ts:literal),+ $(,)?
            );
        )+
    }) => {
        $(
            #[finstack_quant_wasm_macros::plain_docs]
            $(#[$doc])*
            #[wasm_bindgen(js_name = $js_name, unchecked_return_type = $ret_ty)]
            pub fn $fn_name(
                $(#[wasm_bindgen(js_name = $label, unchecked_param_type = $ts)] $arg: JsValue),+
            ) -> Result<JsValue, JsValue> {
                let model = $ty::$method($($convert(&$arg, $label)?),+);
                model.validate().map_err(to_js_err)?;
                to_js_value(&model)
            }
        )+
    };
}

credit_model_factories!(DefaultModelSpec, "generated.cashflows.DefaultModelSpec" => {
    /// Construct a constant annual default rate model.
    ///
    /// @param cdr - Annual default rate as a decimal in [0, 1].
    /// @returns A validated default model with the same rate at every seasoning month.
    /// @throws If the rate is nonnumeric, nonfinite or outside [0, 1].
    constant_cdr as default_model_spec_constant_cdr => defaultModelSpecConstantCdr(
        cdr: "cdr" => js_f64: "number",
    );

    /// Construct a Standard Default Assumption seasoning curve.
    ///
    /// @param speedMultiplier - Nonnegative multiple of the SDA curve, where 1 means 100% SDA.
    /// @returns A validated SDA model that peaks at month 30.
    /// @throws If the multiplier is nonnumeric, nonfinite, negative or implies a peak annual rate above 1.
    sda as default_model_spec_sda => defaultModelSpecSda(
        speed_multiplier: "speedMultiplier" => js_f64: "number",
    );

    /// Construct a default curve from a sequence of annual default rates.
    ///
    /// @param monthlyCdr - Annual rates in [0, 1], starting with seasoning month one.
    /// @returns A validated default model that holds the final rate for later months.
    /// @throws If the sequence is empty or contains a nonnumeric, nonfinite or out-of-range rate.
    vector as default_model_spec_vector => defaultModelSpecVector(
        monthly_cdr: "monthlyCdr" => js_f64_seq: "number[] | Float64Array",
    );

    /// Derive defaults from cumulative net losses and a constant severity.
    ///
    /// @param cumulativeNetLossPct - Nondecreasing monthly losses in percent of original par, where 1.5 means 1.5%.
    /// @param severity - Loss given default as a decimal in (0, 1].
    /// @returns A validated default model that holds the last cumulative loss beyond the supplied months.
    /// @throws If the inputs have invalid types, losses are empty, negative, nonfinite or decreasing, severity is out of range, or implied defaults are nonfinite.
    cumulative_loss as default_model_spec_cumulative_loss => defaultModelSpecCumulativeLoss(
        cumulative_net_loss_pct: "cumulativeNetLossPct" => js_f64_seq: "number[] | Float64Array",
        severity: "severity" => js_f64: "number",
    );

    /// Construct a default model with normalized yearly timing weights.
    ///
    /// @param cumulativeDefaultRate - Lifetime defaults as a fraction of original par in [0, 1].
    /// @param annualWeights - Finite nonnegative relative weights for consecutive seasoning years. At least one year must have positive weight.
    /// @returns A validated default timing model with the original relative weights.
    /// @throws If an input has the wrong type or any rate, weight or horizon is invalid.
    timing as default_model_spec_timing => defaultModelSpecTiming(
        cumulative_default_rate: "cumulativeDefaultRate" => js_f64: "number",
        annual_weights: "annualWeights" => js_f64_seq: "number[] | Float64Array",
    );
});

credit_model_factories!(PrepaymentModelSpec, "generated.cashflows.PrepaymentModelSpec" => {
    /// Construct a constant annual prepayment rate model.
    ///
    /// @param cpr - Annual prepayment rate as a decimal in [0, 1].
    /// @returns A validated prepayment model with no seasoning adjustment.
    /// @throws If the rate is nonnumeric, nonfinite or outside [0, 1].
    constant_cpr as prepayment_model_spec_constant_cpr => prepaymentModelSpecConstantCpr(
        cpr: "cpr" => js_f64: "number",
    );

    /// Construct a PSA prepayment seasoning curve.
    ///
    /// @param speedMultiplier - Nonnegative multiple of the PSA ramp, where 1 reaches 6% CPR in month 30.
    /// @returns A validated PSA prepayment model with annual rates capped at 100%.
    /// @throws If the speed multiplier is nonnumeric, nonfinite or negative.
    psa as prepayment_model_spec_psa => prepaymentModelSpecPsa(
        speed_multiplier: "speedMultiplier" => js_f64: "number",
    );

    /// Apply zero prepayments during a CMBS lockout and a constant annual rate afterwards.
    ///
    /// @param lockoutMonths - Number of initial seasoning months without prepayments, a nonnegative integer.
    /// @param postLockoutCpr - Annual prepayment rate after the lockout as a decimal in [0, 1].
    /// @returns A validated prepayment model that applies the rate from the first month after lockout.
    /// @throws If the lockout is not an unsigned 32-bit integer or the rate is nonnumeric, nonfinite or outside [0, 1].
    cmbs_with_lockout as prepayment_model_spec_cmbs_with_lockout => prepaymentModelSpecCmbsWithLockout(
        lockout_months: "lockoutMonths" => js_uint: "number",
        post_lockout_cpr: "postLockoutCpr" => js_f64: "number",
    );

    /// Construct an ABS model that prepays a fixed share of original par each month.
    ///
    /// @param speed - Monthly prepayment as a decimal fraction of the original balance in [0, 1].
    /// @returns A validated ABS model with monthly mortality capped at 100%.
    /// @throws If the speed is nonnumeric, nonfinite or outside [0, 1].
    abs as prepayment_model_spec_abs => prepaymentModelSpecAbs(
        speed: "speed" => js_f64: "number",
    );

    /// Construct a prepayment curve from a sequence of annual prepayment rates.
    ///
    /// @param monthlyCpr - Annual rates in [0, 1], starting with seasoning month one.
    /// @returns A validated prepayment model that holds the final rate for later months.
    /// @throws If the sequence is empty or contains a nonnumeric, nonfinite or out-of-range rate.
    vector as prepayment_model_spec_vector => prepaymentModelSpecVector(
        monthly_cpr: "monthlyCpr" => js_f64_seq: "number[] | Float64Array",
    );
});

credit_model_factories!(RecoveryModelSpec, "generated.cashflows.RecoveryModelSpec" => {
    /// Construct a recovery model with a fixed payment lag.
    ///
    /// @param rate - Recovery as a decimal fraction of defaulted par in [0, 1].
    /// @param recoveryLag - Number of months between default and recovery payment, a nonnegative integer.
    /// @returns A validated recovery model with a constant recovery rate.
    /// @throws If the lag is not an unsigned 32-bit integer or the rate is nonnumeric, nonfinite or outside [0, 1].
    with_lag as recovery_model_spec_with_lag => recoveryModelSpecWithLag(
        rate: "rate" => js_f64: "number",
        recovery_lag: "recoveryLag" => js_uint: "number",
    );
});

/// Replace a recovery model's loss severity curve by seasoning month of default.
///
/// @param spec - Recovery model providing the base rate and payment lag.
/// @param severityVector - Monthly loss severities as decimal fractions of defaulted par in [0, 1], month one first.
/// @returns A validated copy using one minus the severity for recoveries, holding the last severity for later months.
/// @throws If the model cannot be decoded, the base rate is invalid, or the sequence is empty or contains a nonnumeric, nonfinite or out-of-range severity.
#[wasm_bindgen(js_name = recoveryModelSpecWithSeverityVector, unchecked_return_type = "generated.cashflows.RecoveryModelSpec")]
pub fn recovery_model_spec_with_severity_vector(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.RecoveryModelSpec")] spec: JsValue,
    #[wasm_bindgen(
        js_name = "severityVector",
        unchecked_param_type = "number[] | Float64Array"
    )]
    severity_vector: JsValue,
) -> Result<JsValue, JsValue> {
    let model = js_wire::<RecoveryModelSpec>(&spec, "spec")?
        .with_severity_vector(js_f64_seq(&severity_vector, "severityVector")?);
    model.validate().map_err(to_js_err)?;
    to_js_value(&model)
}

/// Monthly default rate (MDR) of a default model at a seasoning month.
///
/// @param spec - `DefaultModelSpec` wire object.
/// @param seasoningMonths - Months since origination or pool start (positive integer, 1-indexed).
/// @returns Monthly default rate as a decimal; a constant CDR converts as `1 - (1 - CDR)^(1/12)`.
/// @throws If `spec` is not a `DefaultModelSpec`, its curve parameters are invalid, `seasoningMonths` is `0`, or a positive timing result is too small to represent (kind `validation`), or `seasoningMonths` is not a non-negative integer (kind `invalid_type`).
#[wasm_bindgen(js_name = defaultModelSpecMdr)]
pub fn default_model_spec_mdr(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.DefaultModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "seasoningMonths", unchecked_param_type = "number")] seasoning_months: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<DefaultModelSpec>(&spec, "spec")?
        .mdr(js_uint(&seasoning_months, "seasoningMonths")?)
        .map_err(to_js_err)
}

/// Survival-adjusted monthly default rate (Rust `DefaultModelSpec::mdr_with_survival`).
///
/// Identical to `defaultModelSpecMdr` for constant, SDA and vector curves. For
/// cumulative-loss and timing curves the month's default share of the original
/// balance is divided by `survivingBalanceFraction`, so applying the rate to the
/// current balance reproduces the curve's defaults.
///
/// @param spec - `DefaultModelSpec` wire object.
/// @param seasoningMonths - Months since origination or pool start (positive integer, 1-indexed).
/// @param survivingBalanceFraction - Current pool balance divided by the balance the curve is expressed against, as a finite non-negative decimal (may exceed 1.0 after par build).
/// @returns Monthly default rate as a decimal in `[0, 1]`. A timing curve returns zero in months with no scheduled defaults.
/// @throws If `spec` is not a `DefaultModelSpec`, its curve parameters are invalid, `seasoningMonths` is `0`, `survivingBalanceFraction` is negative or non-finite, default demand exceeds survival, or a positive timing result is too small to represent (kind `validation`); if `seasoningMonths` is not a non-negative integer or `survivingBalanceFraction` is not a number (kind `invalid_type`).
#[wasm_bindgen(js_name = defaultModelSpecMdrWithSurvival)]
pub fn default_model_spec_mdr_with_survival(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.DefaultModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "seasoningMonths", unchecked_param_type = "number")] seasoning_months: JsValue,
    #[wasm_bindgen(js_name = "survivingBalanceFraction", unchecked_param_type = "number")]
    surviving_balance_fraction: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<DefaultModelSpec>(&spec, "spec")?
        .mdr_with_survival(
            js_uint(&seasoning_months, "seasoningMonths")?,
            js_f64(&surviving_balance_fraction, "survivingBalanceFraction")?,
        )
        .map_err(to_js_err)
}

/// Cumulative defaults through a seasoning month as a fraction of the original
/// balance (Rust `DefaultModelSpec::cumulative_default_fraction`).
///
/// @param spec - `DefaultModelSpec` wire object.
/// @param seasoningMonths - Months since origination (non-negative integer); month 0 is before any default.
/// @returns The fraction for cumulative-loss and timing curves (may exceed 1.0 with replenishment or par build); `undefined` for rate-based curves.
/// @throws If `spec` is not a `DefaultModelSpec`, its curve parameters are invalid, or a positive timing target is too small to represent (kind `validation`), or `seasoningMonths` is not a non-negative integer (kind `invalid_type`).
#[wasm_bindgen(js_name = defaultModelSpecCumulativeDefaultFraction)]
pub fn default_model_spec_cumulative_default_fraction(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.DefaultModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "seasoningMonths", unchecked_param_type = "number")] seasoning_months: JsValue,
) -> Result<Option<f64>, JsValue> {
    js_wire::<DefaultModelSpec>(&spec, "spec")?
        .cumulative_default_fraction(js_uint(&seasoning_months, "seasoningMonths")?)
        .map_err(to_js_err)
}

// --- PrepaymentModelSpec ---------------------------------------------------------

/// Single-month mortality (SMM) of a prepayment model at a seasoning month.
///
/// @param spec - `PrepaymentModelSpec` wire object.
/// @param seasoningMonths - Months since origination or pool start (positive integer, 1-indexed).
/// @returns Monthly prepayment rate as a decimal; a constant CPR converts as `1 - (1 - CPR)^(1/12)`.
/// @throws If `spec` is not a `PrepaymentModelSpec`, its curve parameters are invalid or `seasoningMonths` is `0` (kind `validation`), or `seasoningMonths` is not a non-negative integer (kind `invalid_type`).
#[wasm_bindgen(js_name = prepaymentModelSpecSmm)]
pub fn prepayment_model_spec_smm(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.PrepaymentModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "seasoningMonths", unchecked_param_type = "number")] seasoning_months: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<PrepaymentModelSpec>(&spec, "spec")?
        .smm(js_uint(&seasoning_months, "seasoningMonths")?)
        .map_err(to_js_err)
}

// --- RecoveryModelSpec -----------------------------------------------------------

/// Recovery rate of a recovery model for a default in a seasoning month.
///
/// @param spec - `RecoveryModelSpec` wire object.
/// @param seasoningMonths - Months since origination of the defaulting balance (positive integer, 1-indexed).
/// @returns Recovery as a decimal fraction of defaulted par: `1 − severity` for the month when a severity vector is set, otherwise the flat `rate`.
/// @throws If `spec` is not a `RecoveryModelSpec`, its `rate` is outside `[0, 1]`, its severity vector is empty or out of range, or `seasoningMonths` is `0` (kind `validation`; the spec is validated before the query, as Python validates at construction), or `seasoningMonths` is not a non-negative integer (kind `invalid_type`).
#[wasm_bindgen(js_name = recoveryModelSpecRecoveryRate)]
pub fn recovery_model_spec_recovery_rate(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.RecoveryModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "seasoningMonths", unchecked_param_type = "number")] seasoning_months: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<RecoveryModelSpec>(&spec, "spec")?
        .recovery_rate(js_uint(&seasoning_months, "seasoningMonths")?)
        .map_err(to_js_err)
}

// --- ScheduleParams ----------------------------------------------------------------

zero_arg_specs! { ScheduleParams, "generated.cashflows.ScheduleParams" => {
    /// Quarterly Act/360 schedule with Modified Following on a weekends-only calendar.
    ///
    /// @returns `ScheduleParams` wire object: short-front stubs, no end-of-month roll, no payment lag.
    /// @throws If the parameters cannot be serialized.
    quarterly_act360 as schedule_params_quarterly_act360 => scheduleParamsQuarterlyAct360;

    /// Semi-annual 30/360 schedule with Modified Following on a weekends-only calendar.
    ///
    /// @returns `ScheduleParams` wire object: short-front stubs, no end-of-month roll, no payment lag.
    /// @throws If the parameters cannot be serialized.
    semiannual_30360 as schedule_params_semiannual_30360 => scheduleParamsSemiannual30360;

    /// Annual ISDA Act/Act schedule with Following on a weekends-only calendar.
    ///
    /// Treasury schedules require ICMA and the security's contractual roll.
    ///
    /// @returns `ScheduleParams` wire object: short-front stubs, no end-of-month roll, no payment lag.
    /// @throws If the parameters cannot be serialized.
    annual_actact as schedule_params_annual_actact => scheduleParamsAnnualActact;

    /// USD corporate bond: semi-annual, 30/360, Following, USNY.
    ///
    /// @returns `ScheduleParams` wire object for a plain USD corporate coupon schedule.
    /// @throws If the parameters cannot be serialized.
    usd_corporate_bond as schedule_params_usd_corporate_bond => scheduleParamsUsdCorporateBond;

    /// EUR €STR swap leg: annual, Act/360, Modified Following, TARGET2, T+1 payment lag.
    ///
    /// @returns `ScheduleParams` wire object for a €STR-style floating leg.
    /// @throws If the parameters cannot be serialized.
    eur_estr_swap as schedule_params_eur_estr_swap => scheduleParamsEurEstrSwap;

    /// EUR government bond: annual, Act/Act, Following, TARGET2.
    ///
    /// @returns `ScheduleParams` wire object for an annual EUR government coupon schedule.
    /// @throws If the parameters cannot be serialized.
    eur_gov_bond as schedule_params_eur_gov_bond => scheduleParamsEurGovBond;

    /// GBP SONIA swap leg: annual, Act/365F, Modified Following, GBLO, no payment lag.
    ///
    /// @returns `ScheduleParams` wire object for a SONIA-style floating leg.
    /// @throws If the parameters cannot be serialized.
    gbp_sonia_swap as schedule_params_gbp_sonia_swap => scheduleParamsGbpSoniaSwap;

    /// JPY TONA swap leg: annual, Act/365F, Modified Following, JPTO, T+2 payment lag.
    ///
    /// @returns `ScheduleParams` wire object for a TONA-style floating leg.
    /// @throws If the parameters cannot be serialized.
    jpy_tona_swap as schedule_params_jpy_tona_swap => scheduleParamsJpyTonaSwap;
}}
