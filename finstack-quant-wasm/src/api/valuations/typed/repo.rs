//! A fixed-term repurchase agreement with explicit collateral terms.

use crate::api::core::dates::JsDayCount;
use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::rates::repo::{
    OvernightRepoParams, Repo, RepoBuilder, TermRepoParams,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(js_class = Repo)]
impl JsRepo {
    /// Build an overnight repo with explicit contractual conventions.
    ///
    /// Mirrors Rust `Repo::overnight`: every field (`haircut`, `day_count`,
    /// `business_day_convention`, `calendar_id`, `discount_curve_id`) is
    /// stated explicitly on `params`; no currency defaults are inferred.
    /// @param params - `OvernightRepoParams` object or JSON text with `id`, `cash_amount`, `collateral`, `repo_rate`, `start_date`, `haircut`, `day_count`, `business_day_convention`, `calendar_id`, and `discount_curve_id`.
    /// @returns The validated overnight repo.
    /// @throws Error - Throws with kind `validation` if `params` is malformed, the rate or haircut is out of range, or the repo fails validation; kind `not_found` if `calendar_id` is unknown; kind `invalid_type` if `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = overnight)]
    pub fn overnight(
        #[wasm_bindgen(unchecked_param_type = "OvernightRepoParams | JsonInput")] params: JsValue,
    ) -> Result<JsRepo, JsValue> {
        let params: OvernightRepoParams = crate::utils::input::from_js_json(&params, "params")?;
        Repo::overnight(params)
            .map(|inner| JsRepo { inner })
            .map_err(crate::utils::to_js_err)
    }

    /// Build a term repo with explicit contractual conventions and stated maturity.
    ///
    /// Mirrors Rust `Repo::term`: every field (`haircut`, `day_count`,
    /// `business_day_convention`, `calendar_id`, `discount_curve_id`) is
    /// stated explicitly on `params`; no currency defaults are inferred.
    /// @param params - `TermRepoParams` object or JSON text with `id`, `cash_amount`, `collateral`, `repo_rate`, `start_date`, `maturity`, `haircut`, `day_count`, `business_day_convention`, `calendar_id`, and `discount_curve_id`.
    /// @returns The validated term repo.
    /// @throws Error - Throws with kind `validation` if `params` is malformed, the rate or haircut is out of range, or the repo fails validation (for example a maturity that does not follow start_date); kind `not_found` if `calendar_id` is unknown; kind `invalid_type` if `params` is not an object or JSON text.
    #[wasm_bindgen(js_name = term)]
    pub fn term(
        #[wasm_bindgen(unchecked_param_type = "TermRepoParams | JsonInput")] params: JsValue,
    ) -> Result<JsRepo, JsValue> {
        let params: TermRepoParams = crate::utils::input::from_js_json(&params, "params")?;
        Repo::term(params)
            .map(|inner| JsRepo { inner })
            .map_err(crate::utils::to_js_err)
    }
}

instrument_class!(
    /// A fixed-term repurchase agreement with explicit collateral terms.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const future = valuations.instruments.Repo.example();
    /// console.log(future.id);
    /// future.free();
    /// ```
    JsRepo,
    "Repo",
    Repo
);
instrument_surface!(JsRepo, "Repo", JsRepoBuilder, "generated.valuations.Repo");
factories!(JsRepo, "Repo", Repo, {
    /// Construct the native example for this instrument.
    /// @returns Validated contract with its lifecycle and market dependencies.
    /// @throws FinstackError if the example terms are invalid.
    example as example,
});
getters!(JsRepo, "Repo", |i| {
    /// Effective expiry of the contract.
    /// @returns The ISO expiry, or null if the instrument defines none.
    expiry as expiry: "string | null" => opt_date(Instrument::expiry(i)),
    /// Registered pricing model for the contract.
    /// @returns The registered default pricing model name.
    default_model as defaultModel: "string" => text(Instrument::default_model(i)),
    /// Read the contract's cash amount.
    /// @returns Cash amount being lent/borrowed
    cash_amount as cashAmount: "Money" => money(i.cash_amount),
    /// Read the contract's collateral.
    /// @returns Collateral specification
    collateral as collateral: "generated.valuations.Repo['collateral']" => json(i.collateral),
    /// Read the contract's repo rate.
    /// @returns Repo rate (annual, as decimal)
    repo_rate as repoRate: "string" => text(i.repo_rate),
    /// Read the contract's start date.
    /// @returns Start date of the repo
    start_date as startDate: "string" => date(i.start_date),
    /// Read the contract's maturity.
    /// @returns Maturity date of the repo
    maturity as maturity: "string" => date(i.maturity),
    /// Read the contract's haircut.
    /// @returns Haircut percentage (as decimal, e.g., 0.02 = 2%)
    haircut as haircut: "number" => json(i.haircut),
    /// Read the contract's day count.
    /// @returns Day count convention for interest calculations
    day_count as dayCount: "DayCount" => day_count(i.day_count),
    /// Read the contract's business day convention.
    /// @returns Business day convention
    business_day_convention as businessDayConvention: "generated.valuations.Repo['business_day_convention']" => json(i.business_day_convention),
    /// Read the contract's calendar id.
    /// @returns Optional calendar for business day adjustments
    calendar_id as calendarId: "string | null" => opt_text(i.calendar_id),
    /// Read the contract's discount curve id.
    /// @returns Discount curve identifier for valuation
    discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
});
common_getters!(JsRepo, "Repo");
to_builder_method!(
    /// Seed an independent builder from the complete contract.
    /// @returns Builder carrying contractual terms, settlement state and market identifiers.
    JsRepo,
    "Repo",
    JsRepoBuilder
);

builder_class!(
    /// Builder for an instrument.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const initial = valuations.instruments.Repo.example();
    /// const builder = initial.toBuilder();
    /// const updated = builder.id("CONTRACT-REVIEW").build();
    /// console.log(updated.id);
    /// updated.free();
    /// initial.free();
    /// ```
    JsRepoBuilder,
    "RepoBuilder",
    RepoBuilder,
    JsRepo,
    |b| b.build()
);

setters!(JsRepoBuilder, "RepoBuilder", {
    /// Set the stable contract identifier.
    /// @param value - Identifier used for scenario selection and metrics.
    /// @returns The active builder.
    /// @throws FinstackError for invalid inputs or an inactive builder.
    id as id: "string" => id,
    /// Set the contract's collateral.
    /// @param value - Collateral specification
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    collateral as collateral: "generated.valuations.Repo['collateral']" => js_wire,
    /// Set the contract's repo rate.
    /// @param value - Repo rate (annual, as decimal)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    repo_rate as repoRate: "string" => exact_decimal,
    /// Set the contract's start date.
    /// @param value - Start date of the repo
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    start_date as startDate: "string" => js_date,
    /// Set the contract's maturity.
    /// @param value - Maturity date of the repo
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    maturity as maturity: "string" => js_date,
    /// Set the contract's haircut.
    /// @param value - Haircut percentage (as decimal, e.g., 0.02 = 2%)
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    haircut as haircut: "number" => js_f64,
    /// Set the contract's business day convention.
    /// @param value - Business day convention
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    business_day_convention as businessDayConvention: "generated.valuations.Repo['business_day_convention']" => js_wire,
    /// Set the contract's calendar id.
    /// @param value - Optional calendar for business day adjustments
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    calendar_id as calendarId: "string | null" => optional_id via calendar_id_opt,
    /// Set the contract's discount curve id.
    /// @param value - Discount curve identifier for valuation
    /// @returns The active builder.
    /// @throws FinstackError when the value cannot be converted or the builder has already been consumed.
    discount_curve_id as discountCurveId: "string" => id,
});
common_setters!(JsRepoBuilder, "RepoBuilder");

handle_setters!(JsRepoBuilder, "RepoBuilder", {
    /// Set the contract's cash amount.
    /// @param value - Cash amount being lent/borrowed
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    cash_amount as cashAmount => JsMoney,
    /// Set the contract's day count.
    /// @param value - Day count convention for interest calculations
    /// @returns The active builder.
    /// @throws FinstackError if the builder has already been consumed.
    day_count as dayCount => JsDayCount,
});
