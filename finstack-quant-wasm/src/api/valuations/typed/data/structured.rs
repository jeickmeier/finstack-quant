//! Structured-credit collateral, liability, pool, and coverage helpers.

use super::super::structured::JsTrancheBuilder;
use crate::utils::input::{
    from_js_json, js_f64, js_int, js_opt_f64, js_opt_string, js_string, present,
};
use crate::utils::wire::{js_date, js_opt_date, js_wire};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, CoverageRules, CoverageTestSpec, InstrumentCollateral, LiquidationSpec, PenaltyStep,
    PoolAccounts, PoolAsset, PrepaymentPenalty, Tranche, TrancheCashflows, TrancheStructure,
    Waterfall,
};
use wasm_bindgen::prelude::*;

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
/// @throws Error - Throws with kind `validation` if the structure is malformed, currencies differ, or the amount overflows.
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
/// @throws Error - Throws with kind `validation` if the input does not match the tranche schema.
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
/// @throws Error - Throws with kind `validation` if the input does not match the tranche schema.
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
/// @throws Error - Throws with kind `validation` if the input does not match the liquidation specification.
#[wasm_bindgen(js_name = liquidationSpecNetProceedsFraction)]
pub fn liquidation_spec_net_proceeds_fraction(
    #[wasm_bindgen(unchecked_param_type = "generated.valuations.LiquidationSpec | string")]
    spec: JsValue,
) -> Result<f64, JsValue> {
    let spec: LiquidationSpec = from_js_json(&spec, "spec")?;
    Ok(spec.net_proceeds_fraction())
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
/// Python reaches the same table through `TrancheCashflows.to_pandas`, `to_polars`, or `to_arrow`.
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
/// @returns `PoolReport` plain object: `total_balance` (the denominator of every share), `stats` (`PoolStats` of the same rows), `warf` (dimensionless factor weighted by positive performing par, unavailable when the pool lacks a selected `rating_factor_table` or complete coverage) and `by_obligor`, `by_industry`, `by_rating`, each a list of `PoolConcentrationEntry` with `balance_pct` in percent points. An empty pool reports zero balances and empty tables. `poolReportFieldUnits` states every unit.
/// @throws Error - Throws with kind `validation` if `pool` does not match the `AssetPool` schema, `asOf` is malformed, the pool cannot be normalized or an asset is outside the pool's base currency.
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
/// Python reaches the same table through `PoolReport.to_pandas`, `to_polars`, or `to_arrow`.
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
    crate::utils::to_js_table_numeric(&report.to_table().map_err(to_js_err)?)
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
/// @param dayCount - Required day-count convention for discounting the lost coupon stream (e.g. `"act_365f"` or `"30_360"`).
/// @param reinvestmentRate - Optional flat reinvestment rate as a decimal; omit to discount on `discountCurveId`.
/// @param discountCurveId - Optional discount curve used for the reinvestment yield; omit to use `reinvestmentRate`.
/// @param floorPct - Optional minimum penalty in percent of the prepaid balance.
/// @param through - Optional last date the penalty applies, as an ISO-8601 string; omit for the life of the loan.
/// @returns The `PrepaymentPenalty` plain object.
/// @throws Error - Throws with kind `validation` if `dayCount` is unknown, neither or both of `reinvestmentRate` and `discountCurveId` are usable, a value is negative or not finite, or `through` is malformed; and kind `invalid_type` for a wrong argument type.
#[wasm_bindgen(js_name = prepaymentPenaltyYieldMaintenance, unchecked_return_type = "generated.valuations.PrepaymentPenalty")]
pub fn prepayment_penalty_yield_maintenance(
    #[wasm_bindgen(js_name = "dayCount", unchecked_param_type = "generated.core.DayCount")]
    day_count: JsValue,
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
    let day_count = crate::utils::wire::js_wire(&day_count, "dayCount")?;
    penalty(PrepaymentPenalty::YieldMaintenance {
        discount_curve_id: js_opt_string(discount_curve_id.as_ref(), "discountCurveId")?
            .map(Into::into),
        reinvestment_rate: js_opt_f64(reinvestment_rate.as_ref(), "reinvestmentRate")?,
        floor_pct: js_opt_f64(floor_pct.as_ref(), "floorPct")?,
        through: js_opt_date(through.as_ref(), "through")?,
        day_count,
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
