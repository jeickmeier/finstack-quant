//! Typed `CdsOption` class (option on a CDS spread or clean index price) and
//! its fluent builder.

use crate::api::core::money::JsMoney;
use finstack_quant_valuations::instruments::Instrument;
use wasm_bindgen::prelude::*;

instrument_class!(
    /// Typed wrapper for the Rust `CdsOption` instrument: a European option on a single-name or index CDS, struck on a forward spread or a clean index price. A call is the right to buy protection (payer), a put the right to sell it (receiver). Use `impliedVol` to invert a holder premium.
    ///
    /// @example
    /// ```typescript
    /// import init, { valuations } from "finstack-quant-wasm";
    /// await init();
    /// const option = valuations.instruments.CdsOption.example();
    /// console.log(option.id, option.optionType, option.strike);
    /// option.free();
    /// ```
    JsCdsOption,
    "CdsOption",
    finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption
);

instrument_surface!(
    JsCdsOption,
    "CdsOption",
    JsCdsOptionBuilder,
    "generated.valuations.CdsOption"
);

to_builder_method!(
    /// Copy this CDS option into an independent editable builder.
    /// @returns Builder seeded with the strike representation, expiry, underlying CDS conventions and pricing overrides.
    JsCdsOption,
    "CdsOption",
    JsCdsOptionBuilder
);

#[wasm_bindgen(js_class = CdsOption)]
impl JsCdsOption {
    /// Recover annual lognormal spread volatility from a total holder premium.
    /// @param marketJson - Serialized MarketContext with discount and hazard curves. No volatility surface is required.
    /// @param asOf - ISO valuation date strictly before exercise.
    /// @param targetPrice - Nonnegative total long-option PV in the notional currency, including settlement and front-end protection.
    /// @param premiumTolerance - Positive maximum absolute repricing error including numerical allowances, in the notional currency.
    /// @param initialGuess - Optional annual decimal volatility in [0, 5] to shorten the first bracket step. Omit for the total-deviation step.
    /// @returns Annual decimal spread volatility in [0, 5].
    /// @throws Error - If inputs are invalid, currencies differ, curves are missing, the target is unreachable, volatility is unidentified or the solve or repricing check fails.
    #[wasm_bindgen(js_name = impliedVol)]
    pub fn implied_vol(
        &self,
        #[wasm_bindgen(js_name = "marketJson", unchecked_param_type = "JsonInput")]
        market_json: JsValue,
        #[wasm_bindgen(js_name = "asOf", unchecked_param_type = "string")] as_of: JsValue,
        #[wasm_bindgen(js_name = "targetPrice")] target_price: &JsMoney,
        #[wasm_bindgen(js_name = "premiumTolerance")] premium_tolerance: &JsMoney,
        #[wasm_bindgen(
            js_name = "initialGuess",
            unchecked_optional_param_type = "number | null"
        )]
        initial_guess: Option<JsValue>,
    ) -> Result<f64, JsValue> {
        let market = crate::api::core::market_context::load_market(&market_json, "marketJson")?;
        let as_of = crate::utils::wire::js_date(&as_of, "asOf")?;
        let guess = crate::utils::input::js_opt_f64(initial_guess.as_ref(), "initialGuess")?;
        self.inner
            .implied_vol(
                &market,
                as_of,
                target_price.inner,
                premium_tolerance.inner,
                guess,
            )
            .map_err(crate::utils::to_js_err)
    }
}

getters!(JsCdsOption, "CdsOption", |i| {
        /// Canonical model key used when `model="default"` is passed to `price`.
        /// @returns The spread quadrature model key `cds_spread_quadrature`.
        default_model as defaultModel: "string" => text(Instrument::default_model(i)),
        /// Option strike in its serde form.
        /// @returns `{ spread: "<decimal rate>" }` or `{ clean_price_pct: "<price points>" }`.
        strike as strike: "generated.valuations.CdsOption['strike']" => json(i.strike),
        /// Whether the option is a payer (call) or receiver (put) on CDS protection.
        /// @returns `"call"` (right to buy protection) or `"put"` (right to sell protection).
        option_type as optionType: "generated.valuations.CdsOption['option_type']" => json(i.option_type),
        /// Legal option expiry date.
        /// @returns ISO-8601 expiry date.
        expiry as expiry: "string" => date(i.expiry),
        /// Maturity of the underlying CDS.
        /// @returns ISO-8601 maturity date.
        underlying_maturity as underlyingMaturity: "string" => date(i.underlying_maturity),
        /// Option notional.
        /// @returns Currency-tagged notional of the underlying CDS.
        notional as notional: "Money" => money(i.notional),
        /// Settlement type of the exercise proceeds.
        /// @returns `"cash"` or `"physical"`.
        settlement as settlement: "generated.valuations.CdsOption['settlement']" => json(i.settlement),
        /// Confirmed default, exercise or transfer status.
        /// @returns The outcome in wire form or `null` for an unresolved option.
        outcome as outcome: "NonNullable<generated.valuations.CdsOption['outcome']> | null" => json(i.outcome),
        /// Explicit exercise proceeds payment date.
        /// @returns The date, or `null` for legal expiry.
        exercise_settlement_date as exerciseSettlementDate: "string | null" => opt_date(i.exercise_settlement_date),
        /// Explicit accrual-effective date of the underlying CDS.
        /// @returns The date, or `null` when `protectionStartConvention` selects it.
        underlying_start_date as underlyingStartDate: "string | null" => opt_date(i.underlying_start_date),
        /// Accrual-start convention of the synthetic underlying CDS.
        /// @returns `"spot"` or `"forward"`.
        protection_start_convention as protectionStartConvention: "NonNullable< generated.valuations.CdsOption['protection_start_convention'] >" => json(i.protection_start_convention),
        /// Whether the option knocks out on default before expiry.
        /// @returns `true` for knock-out options.
        knockout as knockout: "boolean" => json(i.knockout),
        /// Recovery rate assumption.
        /// @returns Recovery as a decimal (`0.4` = 40%).
        recovery_rate as recoveryRate: "number" => json(i.recovery_rate),
        /// Discount curve identifier.
        /// @returns Discount curve id in the market context.
        discount_curve_id as discountCurveId: "string" => text(i.discount_curve_id),
        /// Hazard (credit) curve identifier.
        /// @returns Hazard curve id in the market context.
        credit_curve_id as creditCurveId: "string" => text(i.credit_curve_id),
        /// Volatility surface identifier.
        /// @returns Vol surface id in the market context.
        vol_surface_id as volSurfaceId: "string" => text(i.vol_surface_id),
        /// ISDA convention of the underlying CDS (serde name).
        /// @returns `"isda_na"`, `"isda_eu"`, `"isda_as"` or `"custom"`.
        underlying_convention as underlyingConvention: "NonNullable< generated.valuations.CdsOption['underlying_convention'] >" => json(i.underlying_convention),
        /// Effective spread convention used to value the option at exercise.
        /// @returns The explicit model if supplied. Otherwise, non-knockout index options use `"cdx_market"` and all other options use `"dated"`.
        spread_model as spreadModel: "NonNullable< generated.valuations.CdsOption['spread_model'] >" => json(i.effective_spread_model()),
        /// Whether the underlying is a CDS index.
        /// @returns `true` for an index option, `false` for a single name.
        underlying_is_index as underlyingIsIndex: "boolean" => json(i.underlying_is_index),
        /// Current index factor `f`.
        /// @returns Surviving fraction of original index notional, in `[0, 1]` for a non-knockout index.
        index_factor as indexFactor: "number" => json(i.index_factor),
        /// Original index factor `f0` used to scale contractual exercise cash.
        /// @returns Surviving fraction at inception, or `null` for a single name.
        strike_index_factor as strikeIndexFactor: "number | null" => json(i.strike_index_factor),
        /// Settled cumulative index loss since option inception.
        /// @returns Decimal fraction of original index notional.
        realized_loss as realizedLoss: "number" => json(i.realized_loss),
        /// Number of names in the original index pool.
        /// @returns The count, or `null` for a single name or when unset.
        num_constituents as numConstituents: "NonNullable<generated.valuations.CdsOption['num_constituents']> | null" => json(i.num_constituents),
        /// Running coupon of the underlying CDS in basis points.
        /// @returns Exact decimal string, or `null` when the strike spread is the coupon.
        coupon_bp as couponBp: "string | null" => opt_exact_decimal(i.coupon_bp),
});

common_getters!(JsCdsOption, "CdsOption");

factories!(JsCdsOption, "CdsOption", finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption, {
        /// Canonical 100bp-strike call on a 5-year USD 10,000,000 corporate CDS (mirrors Rust `CdsOption::example`): expiry 2025-06-20, CDS maturity 2030-06-20, cash settlement, 40% recovery, curves `USD-OIS` / `CORP-HAZARD`, vol surface `CDSOPT-VOL`.
        /// @returns The example option.
        /// @throws Error - Throws if the canonical example fails validation (does not occur for a released build).
        example as example,
});

builder_class!(
    /// Fluent builder for `CdsOption`; one setter per Rust `FinancialBuilder` setter.
    ///
    /// Required: `id`, `strike`, `optionType`, `expiry`,
    /// `underlyingMaturity`, `notional`, `settlement`, `recoveryRate`,
    /// `discountCurveId`, `creditCurveId`, and `volSurfaceId` (`underlyingIsIndex`
    /// defaults to `false`). Index options require `strikeIndexFactor` and
    /// `couponBp`. Each setter returns the builder and `build()` validates and consumes it.
    ///
    /// @example
    /// ```typescript
    /// import init, { core, valuations } from "finstack-quant-wasm";
    /// await init();
    /// const option = valuations.instruments.CdsOption.builder()
    ///   .id("CDSO-1")
    ///   .strike({ spread: "0.0125" })
    ///   .optionType("put")
    ///   .expiry("2025-06-20")
    ///   .underlyingMaturity("2030-06-20")
    ///   .notional(new core.Money(5_000_000, new core.Currency("USD")))
    ///   .settlement("physical")
    ///   .recoveryRate(0.4)
    ///   .discountCurveId("USD-OIS")
    ///   .creditCurveId("CORP-HAZARD")
    ///   .volSurfaceId("CDSOPT-VOL")
    ///   .underlyingIsIndex(false)
    ///   .build();
    /// console.log(option.optionType, option.settlement);
    /// option.free();
    /// ```
    JsCdsOptionBuilder,
    "CdsOptionBuilder",
    finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionBuilder,
    JsCdsOption,
    |b| b.build()
);

setters!(JsCdsOptionBuilder, "CdsOptionBuilder", {
        /// Set the instrument identifier.
        /// @param value - Unique identifier for the option.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        id as id: "string" => id,
        /// Set the strike, as a forward spread or a clean price.
        /// @param value - `{ spread: "0.0325" }` (decimal forward spread) or `{ clean_price_pct: "107.0" }` (clean price points), as a plain object or JSON string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        strike as strike: "generated.valuations.CdsOption['strike'] | string" => from_js_json,
        /// Set the option type.
        /// @param value - `"call"` buys protection at expiry, `"put"` sells it.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        option_type as optionType: "'call' | 'put'" => js_wire,
        /// Set the option expiry date.
        /// @param value - Legal expiry as an ISO-8601 string; must precede the underlying maturity.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        expiry as expiry: "string" => js_date,
        /// Set the underlying CDS maturity date.
        /// @param value - Maturity of the CDS delivered or cash-settled at exercise, as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        underlying_maturity as underlyingMaturity: "string" => js_date,
        /// Set the settlement type.
        /// @param value - `"cash"` or `"physical"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        settlement as settlement: "generated.valuations.CdsOption['settlement']" => js_wire,
        /// Replace live option pricing with a confirmed exercise or earlier default.
        /// @param value - Confirmed status, effective date for earlier default, signed holder cash in the trade currency when owed and the delivered trade for physical exercise.
        /// @returns This builder for chaining.
        /// @throws Error - If the outcome cannot be decoded or the builder was consumed.
        outcome as outcome: "NonNullable<generated.valuations.CdsOption['outcome']>" => from_js_json,
        /// Set the exercise proceeds payment date.
        /// @param value - On or after expiry and before CDS maturity, as an ISO-8601 string; when never set legal expiry is used.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        exercise_settlement_date as exerciseSettlementDate: "string" => js_date,
        /// Set the underlying CDS accrual-effective date.
        /// @param value - Accrual start for the forward spread and risky annuity, as an ISO-8601 string.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        underlying_start_date as underlyingStartDate: "string" => js_date,
        /// Set the underlying accrual-start convention.
        /// @param value - `"spot"` (default, prior CDS roll) or `"forward"` (option expiry).
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        protection_start_convention as protectionStartConvention: "'spot' | 'forward'" => js_wire,
        /// Set whether the option knocks out on default before expiry.
        /// @param value - `true` for a knock-out spread option. Defaults to `false`, which is required for clean-price strikes and `"cdx_market"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        knockout as knockout: "boolean" => js_bool,
        /// Set the recovery rate assumption.
        /// @param value - Recovery as a decimal in `[0, 1]`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        recovery_rate as recoveryRate: "number" => js_f64,
        /// Set the discount curve identifier.
        /// @param value - Discount curve id in the market context.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        discount_curve_id as discountCurveId: "string" => id,
        /// Set the hazard (credit) curve identifier.
        /// @param value - Hazard curve id in the market context.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        credit_curve_id as creditCurveId: "string" => id,
        /// Set the volatility surface identifier.
        /// @param value - Vol surface id in the market context.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        vol_surface_id as volSurfaceId: "string" => id,
        /// Set the ISDA convention of the underlying CDS.
        /// @param value - `"isda_na"` (default), `"isda_eu"`, `"isda_as"` or `"custom"`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        underlying_convention as underlyingConvention: "NonNullable<generated.valuations.CdsOption['underlying_convention']>" => js_wire,
        /// Override the spread convention. Both models use dated forward and strike values and calculate the risky annuity internally.
        /// @param value - `"cdx_market"` is the default for non-knockout index options and applies only to them. It uses ACT/360 lognormal diffusion and a continuous risky annuity for the simulated spreads. `"dated"` uses ACT/365F and reprices the dated CDS at each spread. It is the default for single names and knockouts.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` for a wrong JavaScript type or `validation` for an unknown model or a consumed builder.
        spread_model as spreadModel: "NonNullable<generated.valuations.CdsOption['spread_model']>" => js_wire,
        /// Set whether the underlying is a CDS index.
        /// @param value - `true` for an index option (index factor applies), `false` for a single name.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        underlying_is_index as underlyingIsIndex: "boolean" => js_bool,
        /// Set the current index factor.
        /// @param value - Surviving fraction of the original index notional, in `[0, 1]` for a non-knockout index; default `1.0`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        index_factor as indexFactor: "number" => js_f64,
        /// Bind the original index factor for either type of index strike.
        /// @param value - Positive surviving fraction at inception, between the current factor and one inclusive. Omit for a single name.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        strike_index_factor as strikeIndexFactor: "number" => js_f64,
        /// Set the settled cumulative index loss since option inception.
        /// @param value - Decimal fraction of original index notional in `[0, 1]`; default `0.0`.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if the builder was already consumed by `build()`.
        realized_loss as realizedLoss: "number" => js_f64,
        /// Set the number of names in the original index pool.
        /// @param value - Pool size, e.g. `125` for CDX.NA.IG; each name is `1 / value` of the original notional. Needed only for `jump_to_default` on an index option; pricing does not read it. Omit for a single name.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` has the wrong JavaScript type, and kind `validation` if it cannot be converted or the builder was already consumed by `build()`.
        num_constituents as numConstituents: "number" => js_uint,
        /// Set the running coupon of the underlying CDS.
        /// @param value - Exact decimal string in basis points (`"100"` for CDX.NA.IG, `"500"` for CDX.NA.HY); JSON numbers are rejected. When never set the strike spread is the coupon.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `invalid_type` if `value` is not a string, and kind `validation` if it cannot be parsed as a decimal or the builder was already consumed by `build()`.
        coupon_bp as couponBp: "string" => exact_decimal,
});

common_setters!(JsCdsOptionBuilder, "CdsOptionBuilder");

handle_setters!(JsCdsOptionBuilder, "CdsOptionBuilder", {
        /// Set the option notional.
        /// @param value - Positive notional of the underlying CDS, as a `Money` handle.
        /// @returns The builder, for chaining.
        /// @throws Error - Throws with kind `validation` if the builder was already consumed by `build()`.
        notional as notional => JsMoney,
});
