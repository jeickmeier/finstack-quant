//! Cashflow builder specifications: constructors, presets and model
//! evaluations over wire values.
//!
//! Every spec crosses the boundary as the plain object (or wire string) its
//! serde contract describes, typed by the generated `cashflows` TypeScript
//! declarations. The Rust associated functions and methods are free functions
//! here: constructors return the canonical wire value, and methods take it as
//! their first argument.

use crate::api::core::market_context::JsMarketContext;
use crate::utils::input::{js_f64, js_f64_seq, js_uint};
use crate::utils::wire::{js_date, js_decimal, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CouponType, DefaultModelSpec, FeeBase, FeeSpec, FloatingLegCompounding,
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
/// @returns A `split` coupon type with the cash share encoded as a canonical decimal string.
/// @throws If the cash share is not a string (kind `invalid_type`), is malformed, or falls outside `[0, 1]` (kind `validation`).
#[wasm_bindgen(
    js_name = couponTypeSplit,
    unchecked_return_type = "generated.cashflows.CouponType"
)]
pub fn coupon_type_split(
    #[wasm_bindgen(js_name = cashFraction, unchecked_param_type = "string")] cash_fraction: JsValue,
) -> Result<JsValue, JsValue> {
    let cash = js_decimal(&cash_fraction, "cashFraction")?.0;
    to_js_value(&CouponType::split(cash).map_err(to_js_err)?)
}

/// Return the quoted share of a coupon paid in cash.
///
/// @param coupon - Coupon settlement: `"cash"`, `"pik"`, or a split carrying one exact decimal cash share. Accepts the wire value or its JSON text.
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

/// Return the derived share before capitalization rounding.
///
/// @param coupon - Coupon settlement: `"cash"`, `"pik"`, or a split carrying one exact decimal cash share. Accepts the wire value or its JSON text.
/// @returns Exact decimal share as a string: `"0"` for cash, `"1"` for PIK, or the exact complement of the cash share for a split.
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

/// Construct the undrawn base for periodic fees.
/// @param commitment - Static nonnegative commitment in the fee currency, as Money or its JSON text.
/// @returns A validated undrawn fee base with the exact commitment.
/// @throws FinstackError if the amount is negative or the Money wire value is invalid.
#[wasm_bindgen(js_name = feeBaseUndrawn, unchecked_return_type = "generated.cashflows.FeeBase")]
pub fn fee_base_undrawn(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.Money | string")]
    commitment: JsValue,
) -> Result<JsValue, JsValue> {
    let base = FeeBase::Undrawn {
        commitment: js_wire(&commitment, "commitment")?,
    };
    base.validate().map_err(to_js_err)?;
    to_js_value(&base)
}

/// Admit a periodic fee with signed annual basis points and explicit schedule terms.
/// @param spec - Tagged periodic_bp instruction or JSON text including stub and opening or integrated basis.
/// @returns A validated periodic fee with a canonical decimal quote.
/// @throws FinstackError for missing or invalid fields, a fixed instruction or an unknown payment calendar.
#[wasm_bindgen(js_name = feeSpecPeriodicBp, unchecked_return_type = "generated.cashflows.FeeSpec")]
pub fn fee_spec_periodic_bp(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FeeSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let fee = js_wire::<FeeSpec>(&spec, "spec")?;
    if !matches!(fee, FeeSpec::PeriodicBp { .. }) {
        return Err(to_js_err(finstack_quant_core::Error::Validation(
            "expected a periodic_bp fee".into(),
        )));
    }
    to_js_value(&fee)
}

/// Return the balance-sampling convention for a periodic fee.
///
/// @param spec - Fee specification as a tagged wire object or JSON text.
/// @returns `"opening"` for the starting balance, `"integrated"` for cumulative-accrual weighting, or `null` for a one-time fixed fee.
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
/// @returns The required periodic stub convention or `null` for a one-time fixed fee.
/// @throws If `spec` cannot be decoded as a fee specification (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = feeSpecGetStub, unchecked_return_type = "generated.cashflows.StubKind | null")]
pub fn fee_spec_get_stub(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.FeeSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    let spec = js_wire::<FeeSpec>(&spec, "spec")?;
    to_js_value(&spec.get_stub())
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

/// List the overnight fixings behind one accrual period and how they compound.
///
/// Uses the observation calendar, lookback, observation shift, lockout and daily
/// index bounds that the cashflow builder applies. The raw columns precede
/// daily bounds. Materialized model fixings have `published=false` and
/// `materialized=true`. The benchmark interval ends at `observation_end`
/// even when the coupon clips its calendar weight.
///
/// @param spec - `FloatingRateSpec` wire object with overnight compounding; an omitted `fixing_calendar_id` uses the registered index's own calendar, or weekends only for an unregistered index, which also needs `overnight_basis`.
/// @param accrualStart - ISO-8601 inclusive start of the coupon accrual period.
/// @param accrualEnd - ISO-8601 exclusive end of the coupon accrual period.
/// @param market - Supplies `FIXING:{index_id}` for published dates and the spec's forward curve for later ones.
/// @param asOf - ISO-8601 valuation date separating published from projected fixings.
/// @returns `TableEnvelope` with columns `observation_date`, `observation_end`, `raw_rate`, `raw_growth`, `materialized`, `weight_start`, `weight_end`, `weight_days`, `rate`, `published`, `growth_factor` and `accrued_return`, one row per fixing. The last `accrued_return` is the index part of the coupon return, before spread, gearing, all-in bounds and period-level index bounds. Under an observation shift the weight dates are the shifted days.
/// @throws `TypeError` for a mistyped argument. `FinstackError` has kind `validation` for invalid terms, empty or reversed windows or missing history, `not_found` for an absent forward curve and `computation` for an unresolved growth increment.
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
    crate::utils::to_js_table_numeric(&table)
}

// --- Validation ------------------------------------------------------------------

validate_specs! {
    /// Check a floating-rate specification's reset lag, caps and floors.
    ///
    /// @param spec - `FloatingRateSpec` wire object.
    /// @throws If required method, gearing, spread placement, or lag is absent, controls conflict, gearing is not positive, a calendar is unknown or a floor exceeds its cap (kind `validation`).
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

    /// Check a recovery model's primary rate or severity vector and lag.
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

// --- Notional ------------------------------------------------------------------

/// Construct a notional and check its terms independently of future funding.
///
/// @param initial - Opening principal as nonnegative money in the leg currency.
/// @param openingDate - ISO economic date of the opening balance, before same-day movements.
/// @param amort - Explicit scheduled amortization rule in that currency. Use "none" for no scheduled reductions.
/// @returns Checked notional with exact decimal amounts, ready to use in a schedule specification.
/// @throws If the balance is negative or the rule contains invalid amounts, currencies, weights or dates (kind `invalid_type` or `validation`).
#[wasm_bindgen(js_name = notionalNew, unchecked_return_type = "generated.cashflows.Notional")]
pub fn notional_new(
    #[wasm_bindgen(unchecked_param_type = "MoneyValue")] initial: JsValue,
    #[wasm_bindgen(js_name = "openingDate", unchecked_param_type = "string")] opening_date: JsValue,
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.AmortizationSpec")] amort: JsValue,
) -> Result<JsValue, JsValue> {
    let initial = js_wire(&initial, "initial")?;
    let opening_date = js_date(&opening_date, "openingDate")?;
    let amort = js_wire(&amort, "amort")?;
    to_js_value(&Notional::new(initial, opening_date, amort).map_err(to_js_err)?)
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
                to_js_value(&$ty::$method($($convert(&$arg, $label)?),+).map_err(to_js_err)?)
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

    /// Construct the SDA age profile without liquidation-window rules.
    ///
    /// @param speedMultiplier - Nonnegative multiple of the SDA curve, where 1 means 100% SDA.
    /// @returns A validated SDA model that peaks at month 30.
    /// @throws If the multiplier is nonnumeric, nonfinite, negative or implies a peak annual rate above 1.
    sda_age as default_model_spec_sda_age => defaultModelSpecSdaAge(
        speed_multiplier: "speedMultiplier" => js_f64: "number",
    );

    /// Construct a default curve from a sequence of annual default rates.
    ///
    /// @param annualCdr - Annual rates in [0, 1], starting with seasoning month one.
    /// @returns A validated default model that holds the final rate for later months.
    /// @throws If the sequence is empty or contains a nonnumeric, nonfinite or out-of-range rate.
    vector as default_model_spec_vector => defaultModelSpecVector(
        annual_cdr: "annualCdr" => js_f64_seq: "number[] | Float64Array",
    );

    /// Derive defaults from cumulative net losses and a constant severity.
    ///
    /// @param cumulativeNetLossPct - Nondecreasing monthly losses in percent of original par, where 1.5 means 1.5%.
    /// @param severity - Loss given default as a decimal in (0, 1].
    /// @returns A validated default model that holds the last cumulative loss beyond the supplied months.
    /// @throws If the inputs have invalid types, losses are empty, negative, nonfinite or decreasing, severity is out of range, or the horizon exceeds unsigned 32-bit months.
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

    /// Construct a PSA prepayment seasoning curve, flat after month 30 and capped at one annual CPR.
    ///
    /// @param speedMultiplier - Nonnegative multiple of the PSA ramp, where 1 reaches 6% CPR in month 30.
    /// @returns A validated PSA prepayment model with annual rates capped at 100%.
    /// @throws If the speed multiplier is nonnumeric, nonfinite or negative.
    psa as prepayment_model_spec_psa => prepaymentModelSpecPsa(
        speed_multiplier: "speedMultiplier" => js_f64: "number",
    );

    /// Apply zero prepayments during a lockout and a constant annual rate afterwards.
    ///
    /// @param lockoutMonths - Number of initial seasoning months without prepayments, a nonnegative integer.
    /// @param postLockoutCpr - Annual prepayment rate after the lockout as a decimal in [0, 1].
    /// @returns A validated prepayment model that applies the rate from the first month after lockout.
    /// @throws If the lockout is not an unsigned 32-bit integer or the rate is nonnumeric, nonfinite or outside [0, 1].
    lockout as prepayment_model_spec_lockout => prepaymentModelSpecLockout(
        lockout_months: "lockoutMonths" => js_uint: "number",
        post_lockout_cpr: "postLockoutCpr" => js_f64: "number",
    );

    /// Construct an ABS model that prepays a fixed share of original par each month.
    ///
    /// @param speed - Monthly prepayment as a decimal fraction of the original loan count in [0, 1].
    /// @returns A validated ABS model with monthly mortality capped at 100%.
    /// @throws If the speed is nonnumeric, nonfinite or outside [0, 1].
    abs as prepayment_model_spec_abs => prepaymentModelSpecAbs(
        speed: "speed" => js_f64: "number",
    );

    /// Construct a prepayment curve from a sequence of annual prepayment rates.
    ///
    /// @param annualCpr - Annual rates in [0, 1], starting with seasoning month one.
    /// @returns A validated prepayment model that holds the final rate for later months.
    /// @throws If the sequence is empty or contains a nonnumeric, nonfinite or out-of-range rate.
    vector as prepayment_model_spec_vector => prepaymentModelSpecVector(
        annual_cpr: "annualCpr" => js_f64_seq: "number[] | Float64Array",
    );
});

credit_model_factories!(RecoveryModelSpec, "generated.cashflows.RecoveryModelSpec" => {
    /// Construct a constant recovery assumption with a fixed payment lag.
    ///
    /// @param rate - Decimal recovery fraction of defaulted par in [0, 1].
    /// @param lagMonths - Calendar months from economic default to receipt.
    /// @returns A validated flat recovery model.
    /// @throws If the lag is outside unsigned 32-bit integers or the rate is nonnumeric, nonfinite or outside [0, 1].
    constant as recovery_model_spec_constant => recoveryModelSpecConstant(
        rate: "rate" => js_f64: "number",
        lag_months: "lagMonths" => js_uint: "number",
    );

    /// Construct a severity curve by month of economic default.
    ///
    /// @param severityByMonth - Nonempty decimal loss fractions in [0, 1], month one first, last held.
    /// @param lagMonths - Calendar months from economic default to receipt.
    /// @returns A validated vector model retaining the supplied severities.
    /// @throws If the lag is outside unsigned 32-bit integers, the vector is empty or any severity is invalid.
    vector as recovery_model_spec_vector => recoveryModelSpecVector(
        severity_by_month: "severityByMonth" => js_f64_seq: "number[] | Float64Array",
        lag_months: "lagMonths" => js_uint: "number",
    );
});

/// Evaluate monthly defaults against the supplied eligible exposure.
///
/// @param spec - Validated default assumptions or their plain wire representation.
/// @param month - Positive applied model month, starting at one.
/// @param availableFraction - Null for conditional curves, otherwise eligible default exposure divided by positive original par.
/// @returns A monthly probability in [0, 1].
/// @throws If any input is malformed, context is missing or inapplicable, demand exceeds capacity or a nonzero rate cannot be represented.
#[wasm_bindgen(js_name = defaultModelSpecMdr)]
pub fn default_model_spec_mdr(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.DefaultModelSpec")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] month: JsValue,
    #[wasm_bindgen(js_name = "availableFraction", unchecked_param_type = "number | null")]
    available_fraction: JsValue,
) -> Result<f64, JsValue> {
    let available = if available_fraction.is_null() {
        None
    } else {
        Some(js_f64(&available_fraction, "availableFraction")?)
    };
    js_wire::<DefaultModelSpec>(&spec, "spec")?
        .mdr(js_uint(&month, "month")?, available)
        .map_err(to_js_err)
}

/// Return cumulative gross defaults on the original reference through a model endpoint.
///
/// @param spec - Default assumptions with a conditional curve or original-par target.
/// @param month - Unsigned 32-bit endpoint including zero for the origin.
/// @returns Original-par fraction for target curves or undefined for conditional rates.
/// @throws If inputs are invalid or the target overflows or loses a nonzero value.
#[wasm_bindgen(js_name = defaultModelSpecGetTarget)]
pub fn default_model_spec_get_target(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.DefaultModelSpec")] spec: JsValue,
    #[wasm_bindgen(unchecked_param_type = "number")] month: JsValue,
) -> Result<Option<f64>, JsValue> {
    js_wire::<DefaultModelSpec>(&spec, "spec")?
        .get_target(js_uint(&month, "month")?)
        .map_err(to_js_err)
}

// --- PrepaymentModelSpec ---------------------------------------------------------

/// Single-month mortality (SMM) of a prepayment model at a seasoning month.
///
/// @param spec - `PrepaymentModelSpec` wire object.
/// @param month - One-based applied month from the chosen origin. ABS uses loan age.
/// @returns Monthly prepayment rate as a decimal; a constant CPR converts as `1 - (1 - CPR)^(1/12)`.
/// @throws If `spec` is not a `PrepaymentModelSpec`, its curve parameters are invalid or `month` is `0` (kind `validation`), or `month` is not a non-negative integer (kind `invalid_type`).
/// A positive rate too small to represent causes a computation error.
#[wasm_bindgen(js_name = prepaymentModelSpecSmm)]
pub fn prepayment_model_spec_smm(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.PrepaymentModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "month", unchecked_param_type = "number")] month: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<PrepaymentModelSpec>(&spec, "spec")?
        .smm(js_uint(&month, "month")?)
        .map_err(to_js_err)
}

// --- RecoveryModelSpec -----------------------------------------------------------

/// Read the recovery fraction for a default vintage.
///
/// @param spec - Constant recovery or vector severity assumptions.
/// @param defaultMonth - Positive month of economic default, independent of receipt lag.
/// @returns Decimal recovery fraction of defaulted par in [0, 1].
/// @throws If the model is invalid or the month is outside positive unsigned 32-bit integers.
#[wasm_bindgen(js_name = recoveryModelSpecGetRate)]
pub fn recovery_model_spec_get_rate(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.RecoveryModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "defaultMonth", unchecked_param_type = "number")]
    default_month: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<RecoveryModelSpec>(&spec, "spec")?
        .get_rate(js_uint(&default_month, "defaultMonth")?)
        .map_err(to_js_err)
}

/// Read the loss fraction for a default vintage.
///
/// @param spec - Constant recovery or vector severity assumptions.
/// @param defaultMonth - Positive month of economic default, independent of receipt lag.
/// @returns Decimal loss fraction of defaulted par in [0, 1].
/// @throws If the model is invalid or the month is outside positive unsigned 32-bit integers.
#[wasm_bindgen(js_name = recoveryModelSpecGetSeverity)]
pub fn recovery_model_spec_get_severity(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.RecoveryModelSpec")] spec: JsValue,
    #[wasm_bindgen(js_name = "defaultMonth", unchecked_param_type = "number")]
    default_month: JsValue,
) -> Result<f64, JsValue> {
    js_wire::<RecoveryModelSpec>(&spec, "spec")?
        .get_severity(js_uint(&default_month, "defaultMonth")?)
        .map_err(to_js_err)
}

/// Read calendar months between default and recovery receipt.
///
/// @param spec - Constant recovery or vector severity assumptions.
/// @returns Nonnegative lag in calendar months.
/// @throws If the model or recovery lag is invalid.
#[wasm_bindgen(js_name = recoveryModelSpecGetLagMonths)]
pub fn recovery_model_spec_get_lag_months(
    #[wasm_bindgen(unchecked_param_type = "generated.cashflows.RecoveryModelSpec")] spec: JsValue,
) -> Result<u32, JsValue> {
    Ok(js_wire::<RecoveryModelSpec>(&spec, "spec")?.get_lag_months())
}
