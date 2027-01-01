//! Margin data types: enum labels, netting-set ids, CSA specifications and
//! eligible-collateral schedules.
//!
//! These Rust types cross the boundary as plain JSON values (the generated
//! `ImMethodology`, `MarginTenor`, `CsaSpec`, … TypeScript types). The
//! functions here are the twins of the Python class factories and methods
//! that validate, default or compute in Rust: each takes and returns the
//! plain value. A payload-free enum variant (`"simm"`, `"daily"`, `"cash"`)
//! has no function; its twin is the TypeScript string literal.

use crate::api::core::config::JsFinstackConfig;
use crate::utils::input::js_currency;
use crate::utils::input::{from_js_json, js_f64, js_string};
use crate::utils::wire::{js_money, js_parse};
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_margin as fm;
use wasm_bindgen::prelude::*;
/// BCBS-IOSCO standard haircut for a collateral asset class.
/// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
/// @returns The haircut as a decimal fraction of collateral value (0.02 is 2%).
/// @throws FinstackError for an unknown label, or if the embedded margin registry cannot be loaded.
#[wasm_bindgen(js_name = collateralAssetClassStandardHaircut)]
pub fn collateral_asset_class_standard_haircut(
    #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
    asset_class: JsValue,
) -> Result<f64, JsValue> {
    js_parse::<fm::types::CollateralAssetClass>(&asset_class, "assetClass")?
        .standard_haircut()
        .map_err(to_js_err)
}

/// Additional haircut applied when collateral and exposure currencies differ.
/// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
/// @returns The FX add-on as a decimal fraction of collateral value (0.08 is 8%).
/// @throws FinstackError for an unknown label, or if the embedded margin registry cannot be loaded.
#[wasm_bindgen(js_name = collateralAssetClassFxAddon)]
pub fn collateral_asset_class_fx_addon(
    #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
    asset_class: JsValue,
) -> Result<f64, JsValue> {
    js_parse::<fm::types::CollateralAssetClass>(&asset_class, "assetClass")?
        .fx_addon()
        .map_err(to_js_err)
}

// ---------------------------------------------------------------------------
// CsaSpec
// ---------------------------------------------------------------------------

/// Deserialize and validate a CSA specification argument.
pub(super) fn parse_csa(csa: &JsValue, label: &str) -> Result<fm::types::CsaSpec, JsValue> {
    let csa: fm::types::CsaSpec = from_js_json(csa, label)?;
    csa.validate().map_err(to_js_err)?;
    Ok(csa)
}

/// Standard USD regulatory CSA specification (BCBS-IOSCO terms, SIMM initial margin).
/// @param collateralCurveId - Exact id of the discount curve that values USD collateral, e.g. `"USD-OIS"`; no curve is inferred from the currency.
/// @returns The canonical `CsaSpec` as a plain object.
/// @throws FinstackError if the embedded margin registry cannot be loaded or `collateralCurveId` is empty.
#[wasm_bindgen(js_name = csaSpecUsdRegulatory, unchecked_return_type = "CsaSpec")]
pub fn csa_spec_usd_regulatory(
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsValue, JsValue> {
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    to_js_value(&fm::types::CsaSpec::usd_regulatory(&collateral_curve_id).map_err(to_js_err)?)
}

/// Standard EUR regulatory CSA specification (BCBS-IOSCO terms, SIMM initial margin).
/// @param collateralCurveId - Exact id of the discount curve that values EUR collateral, e.g. `"EUR-ESTR"`; no curve is inferred from the currency.
/// @returns The canonical `CsaSpec` as a plain object.
/// @throws FinstackError if the embedded margin registry cannot be loaded or `collateralCurveId` is empty.
#[wasm_bindgen(js_name = csaSpecEurRegulatory, unchecked_return_type = "CsaSpec")]
pub fn csa_spec_eur_regulatory(
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsValue, JsValue> {
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    to_js_value(&fm::types::CsaSpec::eur_regulatory(&collateral_curve_id).map_err(to_js_err)?)
}

/// Builder for explicit variation-margin, collateral eligibility and settlement terms.
///
/// Every setter consumes this builder handle and returns a new `CsaSpecBuilder`
/// handle for fluent chaining (do not reuse an earlier handle after calling a
/// setter or `build()`).
///
/// @example
/// ```typescript
/// import { margin } from "finstack-quant-wasm";
/// const original = margin.csaSpecUsdRegulatory('USD-OIS');
/// const agreement = margin.csaSpecToBuilder(original).calendarId("usny").build();
/// console.log(agreement.base_currency);
/// ```
#[wasm_bindgen(js_name = CsaSpecBuilder)]
pub struct JsCsaSpecBuilder {
    inner: fm::types::CsaSpecBuilder,
}

/// Start authoring an agreement with an explicit currency and market reference.
/// @param id - Stable agreement identifier for trade and collateral account joins.
/// @param baseCurrency - ISO currency for transfers, thresholds and collateral amounts.
/// @param collateralCurveId - Exact curve identifier used to discount collateral cash.
/// @returns Builder requiring the agreement's terms, timing and calendar.
/// @throws FinstackError for an unknown currency or incompatible input type.
#[wasm_bindgen(js_name = csaSpecBuilder)]
pub fn csa_spec_builder(
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(js_name = "baseCurrency", unchecked_param_type = "string")]
    base_currency: JsValue,
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsCsaSpecBuilder, JsValue> {
    Ok(JsCsaSpecBuilder {
        inner: fm::types::CsaSpec::builder(
            js_string(&id, "id")?,
            js_currency(&base_currency, "baseCurrency")?,
            js_string(&collateral_curve_id, "collateralCurveId")?,
        ),
    })
}

/// Copy a complete CSA value into an independent builder.
/// @param value - The CSA terms to edit.
/// @returns Builder carrying the original CSA's agreement terms.
/// @throws FinstackError when the provided value has invalid contract fields.
#[wasm_bindgen(js_name = csaSpecToBuilder)]
pub fn csa_spec_to_builder(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec")] value: JsValue,
) -> Result<JsCsaSpecBuilder, JsValue> {
    let spec = parse_csa(&value, "csa")?;
    Ok(JsCsaSpecBuilder {
        inner: spec.to_builder(),
    })
}

#[wasm_bindgen(js_class = CsaSpecBuilder)]
impl JsCsaSpecBuilder {
    /// Validate and assemble the elected terms.
    /// @returns Plain, complete CSA agreement which can be used by margin engines.
    /// @throws FinstackError if required terms are absent or the agreement fails validation.
    #[wasm_bindgen(unchecked_return_type = "CsaSpec")]
    pub fn build(self) -> Result<JsValue, JsValue> {
        to_js_value(&self.inner.build().map_err(to_js_err)?)
    }

    /// Elect SIMM initial-margin terms in the agreement currency.
    /// @returns Builder with the SIMM terms selected from the embedded registry.
    /// @throws FinstackError if registry terms cannot be resolved.
    #[wasm_bindgen(js_name = imSimm)]
    pub fn im_simm(self) -> Result<JsCsaSpecBuilder, JsValue> {
        Ok(Self {
            inner: self.inner.im_simm().map_err(to_js_err)?,
        })
    }

    /// Set the uncollateralized allowance and minimum variation-margin transfer.
    /// @param threshold - Exact money in the agreement currency.
    /// @param mta - Exact minimum transfer in the same currency.
    /// @returns Builder with the elected terms.
    #[wasm_bindgen(js_name = vmThreshold)]
    pub fn vm_threshold(
        self,
        threshold: &crate::api::core::money::JsMoney,
        mta: &crate::api::core::money::JsMoney,
    ) -> JsCsaSpecBuilder {
        Self {
            inner: self.inner.vm_threshold(threshold.inner, mta.inner),
        }
    }

    /// Set the variation-margin rounding increment.
    /// @param rounding - Nonnegative increment in the agreement currency applied to each delivery and return amount; zero transfers exact amounts. It replaces the rounding of whichever VM terms are elected, before or after this call, at build.
    /// @returns Builder retaining the other elected VM terms. A negative or other-currency increment, or a builder without VM terms, fails at build.
    #[wasm_bindgen(js_name = vmRounding)]
    pub fn vm_rounding(self, rounding: &crate::api::core::money::JsMoney) -> JsCsaSpecBuilder {
        Self {
            inner: self.inner.vm_rounding(rounding.inner),
        }
    }

    /// Set the agreement's calendar id.
    /// @param value - Registered business-day calendar for the agreement.
    /// @returns Builder carrying the supplied agreement term.
    /// @throws FinstackError when the value does not match the required type.
    #[wasm_bindgen(js_name = calendarId)]
    pub fn calendar_id(
        self,
        #[wasm_bindgen(unchecked_param_type = "string")] value: JsValue,
    ) -> Result<JsCsaSpecBuilder, JsValue> {
        Ok(Self {
            inner: self.inner.calendar_id(js_string(&value, "value")?),
        })
    }

    /// Set the agreement's vm params.
    /// @param value - Canonical variation-margin terms and settlement frequency.
    /// @returns Builder carrying the supplied agreement term.
    /// @throws FinstackError when the value does not match the required type.
    #[wasm_bindgen(js_name = vmParams)]
    pub fn vm_params(
        self,
        #[wasm_bindgen(unchecked_param_type = "VmParameters")] value: JsValue,
    ) -> Result<JsCsaSpecBuilder, JsValue> {
        Ok(Self {
            inner: self.inner.vm_params(from_js_json(&value, "value")?),
        })
    }

    /// Set the agreement's im params.
    /// @param value - Initial-margin method, MPOR, minimum transfer, threshold and segregation. Pass null to clear.
    /// @returns Builder carrying the supplied agreement term.
    /// @throws FinstackError when the value does not match the required type.
    #[wasm_bindgen(js_name = imParams)]
    pub fn im_params(
        self,
        #[wasm_bindgen(unchecked_param_type = "ImParameters | null")] value: JsValue,
    ) -> Result<JsCsaSpecBuilder, JsValue> {
        let params = if value.is_null() {
            None
        } else {
            Some(from_js_json(&value, "value")?)
        };
        Ok(Self {
            inner: self.inner.im_params(params),
        })
    }

    /// Set the agreement's eligible collateral.
    /// @param value - Contractual list of eligible instruments and valuation haircuts.
    /// @returns Builder carrying the supplied agreement term.
    /// @throws FinstackError when the value does not match the required type.
    #[wasm_bindgen(js_name = eligibleCollateral)]
    pub fn eligible_collateral(
        self,
        #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule")] value: JsValue,
    ) -> Result<JsCsaSpecBuilder, JsValue> {
        Ok(Self {
            inner: self
                .inner
                .eligible_collateral(from_js_json(&value, "value")?),
        })
    }
}

/// Regulatory CSA specification for any supported base currency using embedded defaults.
/// @param currency - ISO-4217 base currency of the agreement; every CSA amount is in it.
/// @param id - Identifier stamped on the specification; must be non-empty (an empty or whitespace-only id is rejected).
/// @param collateralCurveId - Curve id used to discount and accrue interest on collateral, for example `"USD-OIS"`.
/// @returns The `CsaSpec` as a plain object.
/// @throws FinstackError for an empty or whitespace-only `id` or `collateralCurveId`, an unknown currency, or if the embedded margin registry has no regulatory terms for it or cannot be loaded.
#[wasm_bindgen(js_name = csaSpecRegulatory, unchecked_return_type = "CsaSpec")]
pub fn csa_spec_regulatory(
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsValue, JsValue> {
    let currency = js_currency(&currency, "currency")?;
    let id = js_string(&id, "id")?;
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    let csa = fm::types::CsaSpec::regulatory(currency, &id, &collateral_curve_id, None)
        .map_err(to_js_err)?;
    to_js_value(&csa)
}

/// Regulatory CSA specification built from a config's margin-registry overlay.
/// @param currency - ISO-4217 base currency of the agreement; every CSA amount is in it.
/// @param id - Identifier stamped on the specification; must be non-empty.
/// @param collateralCurveId - Curve id used to discount and accrue interest on collateral, for example `"USD-OIS"`.
/// @param config - `FinstackConfig` handle whose `"margin.registry.v1"` extension (if any) overlays the embedded margin registry.
/// @returns The `CsaSpec` as a plain object.
/// @throws FinstackError for an unknown currency, empty `id` or `collateralCurveId`, or if the overlay is malformed or fails registry validation.
#[wasm_bindgen(js_name = csaSpecRegulatoryWithConfig, unchecked_return_type = "CsaSpec")]
pub fn csa_spec_regulatory_with_config(
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
    config: &JsFinstackConfig,
) -> Result<JsValue, JsValue> {
    let currency = js_currency(&currency, "currency")?;
    let id = js_string(&id, "id")?;
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    let csa =
        fm::types::CsaSpec::regulatory(currency, &id, &collateral_curve_id, Some(&config.inner))
            .map_err(to_js_err)?;
    to_js_value(&csa)
}

/// Apply a CSA's initial margin terms to one gross IM figure.
///
/// Turns gross model IM into the collateral target after the CSA threshold
/// and the signed, MTA-filtered transfer against the current balance.
/// @param csa - `CsaSpec` (object or JSON) carrying initial margin terms.
/// @param grossInitialMargin - Gross model IM before contractual terms, in major units of the CSA base currency.
/// @param currentCollateral - Existing balance of this one-way IM account, in major units of the CSA base currency.
/// @returns The `ImCollateralResult` as a plain object (Money amounts as `{amount, currency}`).
/// @throws FinstackError if `csa` is malformed, invalid or has no initial margin terms, or an amount is non-finite or negative.
#[wasm_bindgen(js_name = csaSpecApplyImTerms, unchecked_return_type = "ImCollateralResult")]
pub fn csa_spec_apply_im_terms(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
    #[wasm_bindgen(js_name = "grossInitialMargin", unchecked_param_type = "number")]
    gross_initial_margin: JsValue,
    #[wasm_bindgen(js_name = "currentCollateral", unchecked_param_type = "number")]
    current_collateral: JsValue,
) -> Result<JsValue, JsValue> {
    let csa = parse_csa(&csa, "csa")?;
    let gross = js_money(
        &gross_initial_margin,
        "grossInitialMargin",
        csa.base_currency,
    )?;
    let current = js_money(&current_collateral, "currentCollateral", csa.base_currency)?;
    to_js_value(&csa.apply_im_terms(gross, current).map_err(to_js_err)?)
}

/// Validate a CSA specification: currencies, monetary bounds, eligible collateral schedule, and calendar lookup.
/// @param csa - `CsaSpec` (object or JSON) to check.
/// @throws FinstackError if `csa` is malformed, has unknown fields, mixes currencies, has a negative or non-finite amount, has invalid eligible collateral terms (such as `haircut + fx_haircut_addon > 1.0` or out-of-range limits), or names an unregistered calendar.
#[wasm_bindgen(js_name = csaSpecValidate)]
pub fn csa_spec_validate(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
) -> Result<(), JsValue> {
    parse_csa(&csa, "csa").map(|_| ())
}

/// Whether the agreement requires initial margin under its CSA terms.
/// @param csa - Canonical `CsaSpec` object or JSON with contractual margin and settlement terms.
/// @returns True when the agreement includes initial-margin terms.
/// @throws FinstackError for invalid CSA fields or contractual terms, or TypeError for a non-JSON argument.
#[wasm_bindgen(js_name = csaSpecRequiresIm)]
pub fn csa_spec_requires_im(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
) -> Result<bool, JsValue> {
    Ok(parse_csa(&csa, "csa")?.requires_im())
}

/// Resolve the legal counterparty for a margin netting set.
/// @param nettingSetId - Canonical bilateral or cleared `NettingSetId` object or JSON.
/// @returns The bilateral counterparty identifier or the clearing house's CCP identifier.
/// @throws FinstackError if the value does not match the netting-set schema, or TypeError for a non-JSON argument.
#[wasm_bindgen(js_name = nettingSetIdCounterpartyId)]
pub fn netting_set_id_counterparty_id(
    #[wasm_bindgen(
        js_name = "nettingSetId",
        unchecked_param_type = "NettingSetId | string"
    )]
    netting_set_id: JsValue,
) -> Result<String, JsValue> {
    let id: fm::types::NettingSetId = from_js_json(&netting_set_id, "nettingSetId")?;
    Ok(id.counterparty_id().to_owned())
}

/// Construct a cleared `NettingSetId` with explicit member, account, and service partitions (mirrors Rust `NettingSetId::cleared_partitioned`).
/// @param ccpId - Central counterparty identifier (e.g. `"LCH"`, `"ICE"`).
/// @param clearingMemberId - Optional clearing member identifier, or null.
/// @param accountId - Optional clearing account identifier (e.g. house vs segregated client), or null.
/// @param serviceId - Optional clearing service identifier (e.g. `"SwapClear"`), or null.
/// @returns Canonical cleared `NettingSetId` plain object.
/// @throws Error - Throws with kind `invalid_type` for a non-string argument.
#[wasm_bindgen(js_name = nettingSetIdClearedPartitioned, unchecked_return_type = "NettingSetId")]
pub fn netting_set_id_cleared_partitioned(
    #[wasm_bindgen(js_name = "ccpId", unchecked_param_type = "string")] ccp_id: JsValue,
    #[wasm_bindgen(
        js_name = "clearingMemberId",
        unchecked_optional_param_type = "string | null"
    )]
    clearing_member_id: Option<JsValue>,
    #[wasm_bindgen(js_name = "accountId", unchecked_optional_param_type = "string | null")]
    account_id: Option<JsValue>,
    #[wasm_bindgen(js_name = "serviceId", unchecked_optional_param_type = "string | null")]
    service_id: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let ccp_id = js_string(&ccp_id, "ccpId")?;
    let clearing_member_id =
        crate::utils::input::js_opt_string(clearing_member_id.as_ref(), "clearingMemberId")?;
    let account_id = crate::utils::input::js_opt_string(account_id.as_ref(), "accountId")?;
    let service_id = crate::utils::input::js_opt_string(service_id.as_ref(), "serviceId")?;
    to_js_value(&fm::types::NettingSetId::cleared_partitioned(
        ccp_id,
        clearing_member_id,
        account_id,
        service_id,
    ))
}

/// Construct a cleared `ClearingStatus` with explicit member, account, and service partitions.
/// @param ccp - Central counterparty identifier (e.g. `"LCH"`, `"CME"`, `"ICE"`).
/// @param clearingMemberId - Optional clearing member identifier, or null.
/// @param accountId - Optional clearing account identifier (e.g. house vs segregated client), or null.
/// @param serviceId - Optional CCP clearing service identifier (e.g. `"SwapClear"`), or null.
/// @returns Canonical cleared `ClearingStatus` plain object.
/// @throws Error - Throws with kind `invalid_type` for a non-string argument.
#[wasm_bindgen(js_name = clearingStatusClearedPartitioned, unchecked_return_type = "ClearingStatus")]
pub fn clearing_status_cleared_partitioned(
    #[wasm_bindgen(unchecked_param_type = "string")] ccp: JsValue,
    #[wasm_bindgen(
        js_name = "clearingMemberId",
        unchecked_optional_param_type = "string | null"
    )]
    clearing_member_id: Option<JsValue>,
    #[wasm_bindgen(js_name = "accountId", unchecked_optional_param_type = "string | null")]
    account_id: Option<JsValue>,
    #[wasm_bindgen(js_name = "serviceId", unchecked_optional_param_type = "string | null")]
    service_id: Option<JsValue>,
) -> Result<JsValue, JsValue> {
    let ccp = js_string(&ccp, "ccp")?;
    let clearing_member_id =
        crate::utils::input::js_opt_string(clearing_member_id.as_ref(), "clearingMemberId")?;
    let account_id = crate::utils::input::js_opt_string(account_id.as_ref(), "accountId")?;
    let service_id = crate::utils::input::js_opt_string(service_id.as_ref(), "serviceId")?;
    to_js_value(&fm::types::ClearingStatus::Cleared {
        ccp,
        clearing_member_id,
        account_id,
        service_id,
    })
}

// ---------------------------------------------------------------------------
// EligibleCollateralSchedule
// ---------------------------------------------------------------------------

/// Eligible-collateral schedule that accepts cash only.
/// @returns The `EligibleCollateralSchedule` as a plain object.
/// @throws FinstackError if the embedded margin registry cannot be loaded.
#[wasm_bindgen(js_name = eligibleCollateralScheduleCashOnly, unchecked_return_type = "EligibleCollateralSchedule")]
pub fn eligible_collateral_schedule_cash_only() -> Result<JsValue, JsValue> {
    to_js_value(&fm::types::EligibleCollateralSchedule::cash_only().map_err(to_js_err)?)
}

/// BCBS-IOSCO standard eligible-collateral schedule with regulatory haircuts.
/// @returns The `EligibleCollateralSchedule` as a plain object.
/// @throws FinstackError if the embedded margin registry cannot be loaded.
#[wasm_bindgen(js_name = eligibleCollateralScheduleBcbsStandard, unchecked_return_type = "EligibleCollateralSchedule")]
pub fn eligible_collateral_schedule_bcbs_standard() -> Result<JsValue, JsValue> {
    to_js_value(&fm::types::EligibleCollateralSchedule::bcbs_standard().map_err(to_js_err)?)
}

/// Eligible-collateral schedule for US Treasury repo collateral.
/// @returns The `EligibleCollateralSchedule` as a plain object.
/// @throws FinstackError if the embedded margin registry cannot be loaded.
#[wasm_bindgen(js_name = eligibleCollateralScheduleUsTreasuries, unchecked_return_type = "EligibleCollateralSchedule")]
pub fn eligible_collateral_schedule_us_treasuries() -> Result<JsValue, JsValue> {
    to_js_value(&fm::types::EligibleCollateralSchedule::us_treasuries().map_err(to_js_err)?)
}

/// Named eligible-collateral schedule from a config's margin-registry overlay.
/// @param config - `FinstackConfig` handle whose `"margin.registry.v1"` extension (if any) overlays the embedded margin registry; configured schedules take precedence.
/// @param scheduleId - Registry id of the schedule, e.g. `"bcbs_standard"`, `"cash_only"`, `"us_treasuries"` or an id the overlay adds.
/// @returns A copy of the merged registry's `EligibleCollateralSchedule` as a plain object.
/// @throws FinstackError if the overlay is malformed or `scheduleId` names no schedule.
#[wasm_bindgen(js_name = eligibleCollateralScheduleFromFinstackConfig, unchecked_return_type = "EligibleCollateralSchedule")]
pub fn eligible_collateral_schedule_from_finstack_config(
    config: &JsFinstackConfig,
    #[wasm_bindgen(js_name = "scheduleId", unchecked_param_type = "string")] schedule_id: JsValue,
) -> Result<JsValue, JsValue> {
    let schedule_id = js_string(&schedule_id, "scheduleId")?;
    let schedule =
        fm::types::EligibleCollateralSchedule::from_finstack_config(&config.inner, &schedule_id)
            .map_err(to_js_err)?;
    to_js_value(&schedule)
}

/// Whether a schedule accepts an asset class, by entry or through its default haircut.
/// @param schedule - `EligibleCollateralSchedule` (object or JSON).
/// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
/// @returns `true` when the asset class is listed or the schedule has a default haircut.
/// @throws FinstackError if `schedule` is malformed or the asset class label is unknown.
#[wasm_bindgen(js_name = eligibleCollateralScheduleIsEligible)]
pub fn eligible_collateral_schedule_is_eligible(
    #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule | string")] schedule: JsValue,
    #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
    asset_class: JsValue,
) -> Result<bool, JsValue> {
    let schedule: fm::types::EligibleCollateralSchedule = from_js_json(&schedule, "schedule")?;
    let asset_class = js_parse::<fm::types::CollateralAssetClass>(&asset_class, "assetClass")?;
    Ok(schedule.is_eligible(&asset_class))
}

/// Haircut a schedule applies to an asset class.
/// @param schedule - `EligibleCollateralSchedule` (object or JSON).
/// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
/// @returns The haircut as a decimal fraction, or `undefined` when the asset class is not eligible.
/// @throws FinstackError if `schedule` is malformed or the asset class label is unknown.
#[wasm_bindgen(js_name = eligibleCollateralScheduleHaircutFor)]
pub fn eligible_collateral_schedule_haircut_for(
    #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule | string")] schedule: JsValue,
    #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
    asset_class: JsValue,
) -> Result<Option<f64>, JsValue> {
    let schedule: fm::types::EligibleCollateralSchedule = from_js_json(&schedule, "schedule")?;
    let asset_class = js_parse::<fm::types::CollateralAssetClass>(&asset_class, "assetClass")?;
    Ok(schedule.haircut_for(&asset_class))
}

/// Haircut a schedule applies to an asset class at a given remaining maturity.
/// @param schedule - `EligibleCollateralSchedule` (object or JSON).
/// @param assetClass - `CollateralAssetClass` wire label such as `"government_bonds"`.
/// @param remainingYears - Remaining maturity of the collateral in years.
/// @returns The haircut as a decimal fraction, or `undefined` when no entry admits that maturity.
/// @throws FinstackError if `schedule` is malformed or the asset class label is unknown.
#[wasm_bindgen(js_name = eligibleCollateralScheduleHaircutForMaturity)]
pub fn eligible_collateral_schedule_haircut_for_maturity(
    #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule | string")] schedule: JsValue,
    #[wasm_bindgen(js_name = "assetClass", unchecked_param_type = "CollateralAssetClass")]
    asset_class: JsValue,
    #[wasm_bindgen(js_name = "remainingYears", unchecked_param_type = "number")]
    remaining_years: JsValue,
) -> Result<Option<f64>, JsValue> {
    let schedule: fm::types::EligibleCollateralSchedule = from_js_json(&schedule, "schedule")?;
    let asset_class = js_parse::<fm::types::CollateralAssetClass>(&asset_class, "assetClass")?;
    let remaining_years = js_f64(&remaining_years, "remainingYears")?;
    Ok(schedule.haircut_for_maturity(&asset_class, remaining_years))
}

/// Check a proposed collateral portfolio against a schedule's concentration limits.
/// @param schedule - `EligibleCollateralSchedule` (object or JSON).
/// @param allocations - Array of `[assetClass, amount]` pairs: a `CollateralAssetClass` wire label and a finite non-negative amount in one common currency; duplicate asset classes are summed before computing portfolio fractions.
/// @returns One `ConcentrationBreach` (`asset_class`, `fraction`, `limit`, `excess`) per breached matching schedule entry in agreement order; empty when total collateral is zero.
/// @throws FinstackError if `schedule` is malformed, `allocations` is not an array of `[string, number]` pairs, an asset class label is unknown, any allocation amount is negative or non-finite, a schedule `concentration_limit` is outside `[0, 1]`, or allocation summation overflows finite range.
#[wasm_bindgen(js_name = eligibleCollateralScheduleCheckConcentrationLimits, unchecked_return_type = "ConcentrationBreach[]")]
pub fn eligible_collateral_schedule_check_concentration_limits(
    #[wasm_bindgen(unchecked_param_type = "EligibleCollateralSchedule | string")] schedule: JsValue,
    #[wasm_bindgen(
        unchecked_param_type = "readonly (readonly [CollateralAssetClass, number])[] | string"
    )]
    allocations: JsValue,
) -> Result<JsValue, JsValue> {
    let schedule: fm::types::EligibleCollateralSchedule = from_js_json(&schedule, "schedule")?;
    let allocations = from_js_json::<Vec<(String, f64)>>(&allocations, "allocations")?
        .into_iter()
        .map(|(asset_class, amount)| {
            asset_class
                .parse::<fm::types::CollateralAssetClass>()
                .map(|asset_class| (asset_class, amount))
                .map_err(to_js_err)
        })
        .collect::<Result<Vec<_>, JsValue>>()?;
    let breaches = schedule
        .check_concentration_limits(&allocations)
        .map_err(to_js_err)?;
    to_js_value(&breaches)
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Margin constants needed to interpret inputs and results.
///
/// The Rust `MarginConstants::current()` value, published as
/// `margin.constants()` (the twin of Python `margin.CONSTANTS`): calendar days
/// per year, one basis point, tenor bucket thresholds, the BCBS-IOSCO schedule
/// id, the haircut margin period of risk, SIMM tenor labels, and the SIMM
/// commodity bucket count.
/// @returns The `MarginConstants` value as a plain object.
/// @throws FinstackError if the value cannot be converted to a JavaScript value.
#[wasm_bindgen(js_name = marginConstants, unchecked_return_type = "MarginConstants")]
pub fn margin_constants() -> Result<JsValue, JsValue> {
    to_js_value(&fm::constants::MarginConstants::current())
}

// ---------------------------------------------------------------------------
// OtcMarginSpec
// ---------------------------------------------------------------------------

fn parse_otc_margin_spec(spec: &JsValue, label: &str) -> Result<fm::types::OtcMarginSpec, JsValue> {
    let spec: fm::types::OtcMarginSpec = from_js_json(spec, label)?;
    spec.validate().map_err(to_js_err)?;
    Ok(spec)
}

/// Set ISDA SIMM on a copy of the bilateral agreement.
/// @param csa - Authored `CsaSpec` (object or JSON); collateral, variation margin and timing terms are preserved.
/// @returns OTC margin specification with the selected methodology if IM is elected.
/// @throws FinstackError if the CSA document cannot be decoded or fails CSA validation.
#[wasm_bindgen(js_name = otcMarginSpecBilateralSimm, unchecked_return_type = "OtcMarginSpec")]
pub fn otc_margin_spec_bilateral_simm(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
) -> Result<JsValue, JsValue> {
    let csa = parse_csa(&csa, "csa")?;
    to_js_value(&fm::types::OtcMarginSpec::bilateral_simm(csa))
}

/// Set schedule-based initial margin on a copy of the bilateral agreement.
/// @param csa - Authored `CsaSpec` (object or JSON); collateral, variation margin and timing terms are preserved.
/// @returns OTC margin specification with the selected methodology if IM is elected.
/// @throws FinstackError if the CSA document cannot be decoded or fails CSA validation.
#[wasm_bindgen(js_name = otcMarginSpecBilateralSchedule, unchecked_return_type = "OtcMarginSpec")]
pub fn otc_margin_spec_bilateral_schedule(
    #[wasm_bindgen(unchecked_param_type = "CsaSpec | string")] csa: JsValue,
) -> Result<JsValue, JsValue> {
    let csa = parse_csa(&csa, "csa")?;
    to_js_value(&fm::types::OtcMarginSpec::bilateral_schedule(csa))
}

/// Construct margin terms from the embedded cleared-derivative defaults (zero VM MTA, whole-unit rounding, T+0 settlement).
/// @param ccp - Identified clearinghouse, such as LCH; must be non-empty.
/// @param currency - ISO-4217 settlement and collateral currency.
/// @param collateralCurveId - Exact identifier of the discount curve that values collateral in `currency` (the CCP's price-alignment curve, e.g. `USD-OIS`); no curve id is inferred from the currency code.
/// @returns Native cleared OTC margin specification.
/// @throws FinstackError if `ccp` or `collateralCurveId` is empty or whitespace-only, the currency is invalid, or the native margin registry cannot be resolved.
#[wasm_bindgen(js_name = otcMarginSpecCleared, unchecked_return_type = "OtcMarginSpec")]
pub fn otc_margin_spec_cleared(
    #[wasm_bindgen(unchecked_param_type = "string")] ccp: JsValue,
    #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsValue, JsValue> {
    let ccp = js_string(&ccp, "ccp")?;
    let currency = js_currency(&currency, "currency")?;
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    to_js_value(
        &fm::types::OtcMarginSpec::cleared(ccp, currency, collateral_curve_id)
            .map_err(to_js_err)?,
    )
}

/// Construct a USD bilateral SIMM specification on the standard regulatory CSA.
/// @param collateralCurveId - Exact identifier of the discount curve that values USD collateral (for example `"USD-OIS"`); no curve id is inferred from the currency code.
/// @returns Bilateral USD regulatory `OtcMarginSpec` with ISDA SIMM initial margin.
/// @throws FinstackError if `collateralCurveId` is empty or whitespace-only, or if the embedded margin registry cannot be resolved.
#[wasm_bindgen(js_name = otcMarginSpecUsdBilateral, unchecked_return_type = "OtcMarginSpec")]
pub fn otc_margin_spec_usd_bilateral(
    #[wasm_bindgen(js_name = "collateralCurveId", unchecked_param_type = "string")]
    collateral_curve_id: JsValue,
) -> Result<JsValue, JsValue> {
    let collateral_curve_id = js_string(&collateral_curve_id, "collateralCurveId")?;
    to_js_value(&fm::types::OtcMarginSpec::usd_bilateral(&collateral_curve_id).map_err(to_js_err)?)
}

/// Validate an OTC margin specification's CSA terms and clearing-status compatibility.
/// @param spec - `OtcMarginSpec` (object or JSON) to check.
/// @throws FinstackError if the CSA fails validation, a cleared spec has a blank CCP id, or clearing status conflicts with IM methodology.
#[wasm_bindgen(js_name = otcMarginSpecValidate)]
pub fn otc_margin_spec_validate(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<(), JsValue> {
    parse_otc_margin_spec(&spec, "spec").map(|_| ())
}

/// Validate OTC margin terms required for credit-sensitive instruments.
/// @param spec - `OtcMarginSpec` (object or JSON) to check.
/// @throws FinstackError if general OTC margin validation fails or ISDA SIMM is elected without an explicit `simm_credit_classification`.
#[wasm_bindgen(js_name = otcMarginSpecValidateForCredit)]
pub fn otc_margin_spec_validate_for_credit(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<(), JsValue> {
    let spec: fm::types::OtcMarginSpec = from_js_json(&spec, "spec")?;
    spec.validate_for_credit().map_err(to_js_err)
}

/// Initial-margin methodology elected on an OTC margin specification, if any.
/// @param spec - `OtcMarginSpec` (object or JSON).
/// @returns The `ImMethodology` wire label (`"simm"`, `"schedule"`, `"haircut"`, or `"clearing_house"`), or `undefined` when no IM is required.
/// @throws FinstackError if `spec` is malformed or fails validation.
#[wasm_bindgen(js_name = otcMarginSpecGetImMethodology, unchecked_return_type = "ImMethodology | undefined")]
pub fn otc_margin_spec_get_im_methodology(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    match parse_otc_margin_spec(&spec, "spec")?.get_im_methodology() {
        Some(methodology) => to_js_value(&methodology),
        None => Ok(JsValue::UNDEFINED),
    }
}

/// Whether an OTC margin specification represents a centrally cleared trade.
/// @param spec - `OtcMarginSpec` (object or JSON).
/// @returns `true` when `clearing_status` is cleared through a CCP, otherwise `false`.
/// @throws FinstackError if `spec` is malformed or fails validation.
#[wasm_bindgen(js_name = otcMarginSpecIsCleared)]
pub fn otc_margin_spec_is_cleared(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<bool, JsValue> {
    Ok(parse_otc_margin_spec(&spec, "spec")?.is_cleared())
}

/// Whether an OTC margin specification represents an uncleared bilateral trade.
/// @param spec - `OtcMarginSpec` (object or JSON).
/// @returns `true` when `clearing_status` is bilateral, otherwise `false`.
/// @throws FinstackError if `spec` is malformed or fails validation.
#[wasm_bindgen(js_name = otcMarginSpecIsBilateral)]
pub fn otc_margin_spec_is_bilateral(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<bool, JsValue> {
    Ok(parse_otc_margin_spec(&spec, "spec")?.is_bilateral())
}

/// Central counterparty identifier of an OTC margin specification when cleared.
/// @param spec - `OtcMarginSpec` (object or JSON).
/// @returns Clearinghouse identifier string (for example `"LCH"`), or `undefined` for a bilateral trade.
/// @throws FinstackError if `spec` is malformed or fails validation.
#[wasm_bindgen(js_name = otcMarginSpecCcp)]
pub fn otc_margin_spec_ccp(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<Option<String>, JsValue> {
    Ok(parse_otc_margin_spec(&spec, "spec")?
        .ccp()
        .map(str::to_owned))
}

/// Base currency of an OTC margin specification's underlying CSA.
/// @param spec - `OtcMarginSpec` (object or JSON).
/// @returns ISO-4217 `Currency` wire code of the CSA base currency.
/// @throws FinstackError if `spec` is malformed or fails validation.
#[wasm_bindgen(js_name = otcMarginSpecBaseCurrency, unchecked_return_type = "generated.core.Currency")]
pub fn otc_margin_spec_base_currency(
    #[wasm_bindgen(unchecked_param_type = "OtcMarginSpec | string")] spec: JsValue,
) -> Result<JsValue, JsValue> {
    to_js_value(&parse_otc_margin_spec(&spec, "spec")?.base_currency())
}
