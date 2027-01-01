use super::spread_price::{
    price_from_asw_market, price_from_dm, price_from_oas, price_from_z_spread,
};
use super::types::BondQuoteSet;
use super::yield_price::{
    clean_price_from_japanese_simple_yield, price_from_i_spread, price_from_ytm, price_from_ytw,
};
use crate::BondQuoteInput;
use crate::bond::pricing::settlement::QuoteDateContext;
use crate::bond::{Bond, CashflowSpec};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::{ModelKey, PricingDispatch};
use std::sync::Arc;

/// Clear all price-driving market-quote overrides on a bond so downstream
/// pricing calls evaluate the model PV. Used by inversion helpers that need
/// the raw model response even when the bond carries a quoted price override.
pub(crate) fn clear_price_driving_overrides(bond: &mut Bond) {
    bond.instrument_pricing_overrides
        .market_quotes
        .clear_price_drivers();
}

/// Convert between price, yield, and spread metrics for a bond.
///
/// The engine:
/// - Normalizes the chosen `quote_input` into a **canonical dirty price in currency**.
/// - Derives the corresponding clean price (% of par) and stamps it into
///   `instrument_pricing_overrides.market_quotes.quoted_clean_price_pct` on an internal bond clone.
/// - Uses the selected pricing and metric registries to compute the remaining
///   metrics.
///
/// # Arguments
///
/// * `bond` - Bond to normalize and value. The function clones it before
///   applying the derived clean-price override, so the caller's instance is
///   unchanged.
/// * `market` - Market context supplying the bond schedule, discount curves,
///   forward curves, and other metric dependencies.
/// * `as_of` - Valuation or trade date from which settlement-aware accrued
///   interest and clean/dirty conversion are determined.
/// * `quote_input` - One observed clean/dirty price, yield, or spread quote
///   used to seed the internally consistent quote set.
/// * `options` - Pricing model, pricer registry, metric registry, configuration,
///   market history, and recalibration provider used by the quote conversion
///   and every downstream metric reprice. When no model is supplied, the
///   bond's default model is used.
///
/// # Returns
///
/// A `BondQuoteSet` containing all computed price, yield, and spread metrics.
/// Each yield and spread is the value of the metric of the same name on the bond
/// at this clean price. A field is `None` when it does not apply to the bond or
/// its metric has no finite value. The per-100 quote needs a positive face.
///
/// # Errors
///
/// Returns `Err` when the input quote cannot be normalized, required market
/// data or cashflows are unavailable for that normalization, or the selected
/// model cannot produce the base value, or an applicable metric fails. Metric
/// errors identify the metric and instrument, and one failure fails the whole
/// set: a bond with a call or put on the quote date below the price fails its
/// `z_spread`, and a bond with exercise rights and no HW1F parameters fails its
/// `oas`. Discount margin is omitted for non-floating bonds. Asset-swap quotes
/// support fixed-coupon bullet and amortizing bonds under Decision #2 (A1/B1),
/// and reject PIK bonds (C1).
///
/// A quote kind that does not apply to the bond is an error rather than an empty
/// set:
///
/// | `quote_input` | Fails on |
/// | --- | --- |
/// | `DiscountMargin` | a bond with no floating coupons |
/// | `AswMarket`, `JapaneseSimpleYield` | a bond with a floating coupon; `AswMarket` also on PIK bonds |
/// | `ZSpread`, `AswMarket` | a bond with exercise rights, whose workout path depends on the price |
/// | any | a non-finite value, or a non-positive `DirtyPriceCurrency` |
///
/// # Examples
///
/// ```
/// use finstack_quant_valuations_fixed_income::BondQuoteInput;
/// use finstack_quant_valuations_fixed_income::bond::Bond;
/// use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::compute_quotes;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::market_data::term_structures::DiscountCurve;
/// use finstack_quant_core::dates::{Date, DayCount};
/// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
///
/// # let as_of = Date::from_calendar_date(2024, time::Month::January, 15).unwrap();
/// # let bond = Bond::example().unwrap();
/// # let curves = MarketContext::new().insert(
/// #     DiscountCurve::builder("USD-TREASURY")
/// #         .base_date(as_of)
/// #         .day_count(DayCount::Act365F)
/// #         .knots([(0.0, 1.0), (10.0, 0.6)])
/// #         .interp(InterpStyle::Linear)
/// #         .extrapolation(ExtrapolationPolicy::Extend)
/// #         .build()?,
/// # )?;
/// let quotes = compute_quotes(
///     &bond,
///     &curves,
///     as_of,
///     BondQuoteInput::CleanPricePct(98.5),
///     finstack_quant_valuations_core::instruments::PricingOptions::default()
///         .with_model(finstack_quant_valuations_core::pricer::ModelKey::Discounting),
/// )?;
/// assert_eq!(quotes.clean_price_pct, 98.5);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn compute_quotes(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    quote_input: BondQuoteInput,
    options: PricingOptions,
) -> Result<BondQuoteSet> {
    let model = options.model.unwrap_or_else(|| bond.default_model());
    let pricer_registry = options
        .registry
        .clone()
        .unwrap_or_else(|| bond.family().shared_pricers());
    let pricing_dispatch = PricingDispatch::registered(model, Arc::clone(&pricer_registry));

    // Work on a local clone so we never mutate the caller's bond instance.
    let mut bond_for_metrics = bond.clone();

    let notional = bond_for_metrics.notional.amount();
    if !notional.is_finite() || notional <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "bond quote set requires finite positive quote face".into(),
        ));
    }

    // Quote normalization (clean/dirty conversion) must use accrued at quote/settlement date.
    let quote_ctx = QuoteDateContext::new(&bond_for_metrics, market, as_of)?;
    let accrued_currency = quote_ctx.accrued_at_quote_date()?;

    // 1) Stamp the quote input into the corresponding settlement-price driver,
    //    validate it through the canonical bond boundary, and normalize it
    //    without routing the settlement value through `Instrument::value`
    //    (whose contract is always an `as_of` NPV).
    clear_price_driving_overrides(&mut bond_for_metrics);
    let asw_par_dirty = match quote_input {
        BondQuoteInput::AswPar(v) => Some(super::spread_price::price_from_asw_par(
            &bond_for_metrics,
            market,
            as_of,
            v,
        )?),
        _ => None,
    };
    {
        let quotes = &mut bond_for_metrics.instrument_pricing_overrides.market_quotes;
        match quote_input {
            BondQuoteInput::CleanPricePct(v) => quotes.quoted_clean_price_pct = Some(v),
            BondQuoteInput::DirtyPriceCurrency(v) => quotes.quoted_dirty_price_currency = Some(v),
            BondQuoteInput::Ytm(v) => quotes.quoted_ytm = Some(v),
            BondQuoteInput::Ytw(v) => quotes.quoted_ytw = Some(v),
            BondQuoteInput::ZSpread(v) => quotes.quoted_z_spread = Some(v),
            BondQuoteInput::DiscountMargin(v) => quotes.quoted_discount_margin = Some(v),
            BondQuoteInput::Oas(v) => quotes.quoted_oas = Some(v),
            BondQuoteInput::AswPar(_) => quotes.quoted_dirty_price_currency = asw_par_dirty,
            BondQuoteInput::AswMarket(v) => quotes.quoted_asw_market = Some(v),
            BondQuoteInput::ISpread(v) => quotes.quoted_i_spread = Some(v),
            BondQuoteInput::JapaneseSimpleYield(v) => quotes.quoted_japanese_simple_yield = Some(v),
        }
    }
    bond_for_metrics.validate()?;

    let dirty_price_currency = settlement_dirty_from_quote_overrides(
        &bond_for_metrics,
        market,
        as_of,
        model,
        Some(&pricing_dispatch),
    )?
    .ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "bond quote input did not produce a settlement dirty price".to_string(),
        )
    })?;
    let clean_price_currency = dirty_price_currency - accrued_currency;
    let clean_price_pct = quote_ctx.price_pct(clean_price_currency)?;

    // Pin the exact unrounded settlement dirty price currency amount into
    // `bond_for_metrics` instead of synthetically restamping `quoted_clean_price_pct`
    // (VALUATIONS-BONDS-03 §8 & VALUATIONS-BONDS-10 §9).
    clear_price_driving_overrides(&mut bond_for_metrics);
    bond_for_metrics
        .instrument_pricing_overrides
        .market_quotes
        .quoted_dirty_price_currency = Some(dirty_price_currency);

    // 2) Build metric context with the same model and registries for the rest.
    let base_value = finstack_quant_core::money::Money::from_model_value(
        pricing_dispatch.price_raw(&bond_for_metrics, market, as_of)?,
        bond_for_metrics.notional.currency(),
    )?;
    let metric_registry = match options.metric_registry.as_deref() {
        Some(registry) => registry,
        None => bond_for_metrics.family().metrics(),
    };

    let instrument_arc: Arc<dyn Instrument> = Arc::new(bond_for_metrics.clone());
    let curves_arc = Arc::new(market.clone());
    let mut ctx = MetricContext::new(
        instrument_arc,
        curves_arc,
        as_of,
        base_value,
        options
            .config
            .clone()
            .unwrap_or_else(MetricContext::default_config),
    );
    ctx.set_recalibration_provider(options.recalibration_provider.clone());
    ctx.set_pricer_dispatch(pricing_dispatch);
    ctx.set_metric_pricing_overrides(bond_for_metrics.get_metric_pricing_overrides().cloned());
    bond_for_metrics.seed_metric_context(&mut ctx, market, as_of);

    // Pre-populate accrued since we've already computed it.
    ctx.insert_computed(MetricId::Accrued, accrued_currency)?;

    // Request the core price/yield/spread metrics.
    let metric_ids = [
        MetricId::Ytm,
        MetricId::Ytw,
        MetricId::ZSpread,
        MetricId::DiscountMargin,
        MetricId::Oas,
        MetricId::ASWPar,
        MetricId::ASWMarket,
        MetricId::ISpread,
        MetricId::JapaneseSimpleYield,
        MetricId::MoosmullerYtm,
    ];

    let asset_swap_applicable = !bond_for_metrics.has_custom_cashflows()
        && super::annuity::is_asw_fixed_spec(&bond_for_metrics.cashflow_spec)
        && bond_for_metrics
            .instrument_pricing_overrides
            .model_config
            .asw_forward_curve_id
            .is_some()
        && super::annuity::has_supported_asw_principal(
            &bond_for_metrics,
            market,
            as_of,
            quote_ctx.quote_date,
        )?;
    let japanese_simple_yield_applicable = matches!(
        &bond_for_metrics.cashflow_spec,
        CashflowSpec::Fixed(spec)
            if matches!(
                spec.coupon_type,
                finstack_quant_cashflows::builder::CouponType::Cash
            )
    ) && !bond_for_metrics.has_custom_cashflows()
        && !bond_for_metrics.has_exercise_rights();
    let moosmuller_applicable =
        super::is_moosmuller_applicable(&bond_for_metrics, quote_ctx.quote_date);
    let i_spread_applicable = super::annuity::has_i_spread_benchmark(&bond_for_metrics, market);
    for metric_id in &metric_ids {
        // The Tokyo simple yield is defined only for straight level cash-pay bullet bonds.
        if (*metric_id == MetricId::DiscountMargin && !bond_for_metrics.has_floating_coupons())
            || ((*metric_id == MetricId::ASWPar || *metric_id == MetricId::ASWMarket)
                && !asset_swap_applicable)
            || (*metric_id == MetricId::ISpread && !i_spread_applicable)
            || (*metric_id == MetricId::JapaneseSimpleYield && !japanese_simple_yield_applicable)
            || (*metric_id == MetricId::MoosmullerYtm && !moosmuller_applicable)
        {
            continue;
        }
        metric_registry
            .compute(std::slice::from_ref(metric_id), &mut ctx)
            .map_err(|err| {
                finstack_quant_core::Error::Validation(format!(
                    "bond quote metric '{}' for instrument '{}' failed: {err}",
                    metric_id.as_str(),
                    bond.id.as_str(),
                ))
            })?;
    }

    // The registry validates calculated measures. Optional quote fields are
    // absent when their calculation does not apply to this bond.
    let measure = |id: &MetricId| ctx.computed.get(id).copied();
    let ytm = measure(&MetricId::Ytm);
    let ytw = measure(&MetricId::Ytw);
    let z_spread = measure(&MetricId::ZSpread);
    let discount_margin = measure(&MetricId::DiscountMargin);
    let oas = measure(&MetricId::Oas);
    let asw_par = measure(&MetricId::ASWPar);
    let asw_market = measure(&MetricId::ASWMarket);
    let i_spread = measure(&MetricId::ISpread);
    let japanese_simple_yield = measure(&MetricId::JapaneseSimpleYield);
    let moosmuller_ytm = measure(&MetricId::MoosmullerYtm);

    Ok(BondQuoteSet {
        clean_price_currency,
        clean_price_pct,
        dirty_price_currency,
        ytm,
        ytw,
        z_spread,
        discount_margin,
        oas,
        asw_par,
        asw_market,
        i_spread,
        japanese_simple_yield,
        moosmuller_ytm,
    })
}

/// Resolve a bond price override into settlement-date dirty currency units.
///
/// The returned value is deliberately not an [`Instrument::value`] result:
/// it remains anchored at the bond's quote/settlement date. Callers that need
/// an `as_of` NPV must use
/// [`crate::bond::pricing::settlement::quote_dirty_at_as_of`].
///
/// `model` identifies the bond model for the native fallback. When
/// `pricing_dispatch` is present, OAS quotes are priced through that dispatch
/// so custom pricer registries remain authoritative; other quote forms retain
/// their market-convention inversion helpers.
///
/// Returns `Ok(None)` when no price-driving override is configured.
pub(crate) fn settlement_dirty_from_quote_overrides(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    model: ModelKey,
    pricing_dispatch: Option<&PricingDispatch>,
) -> Result<Option<f64>> {
    let quotes = &bond.instrument_pricing_overrides.market_quotes;
    quotes.validate()?;

    if !quotes.has_price_driver() {
        return Ok(None);
    }
    let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
    let dirty = if let Some(dirty) = quotes.quoted_dirty_price_currency {
        dirty
    } else if let Some(clean_pct) = quotes.quoted_clean_price_pct {
        quote_ctx.dirty_from_clean_pct(clean_pct)?
    } else if let Some(ytm) = quotes.quoted_ytm {
        let flows = quote_ctx.entitled_flows(bond, curves, as_of)?;
        price_from_ytm(bond, &flows, quote_ctx.quote_date, ytm)?
    } else if let Some(ytw) = quotes.quoted_ytw {
        price_from_ytw(bond, curves, as_of, ytw)?
    } else if let Some(z) = quotes.quoted_z_spread {
        price_from_z_spread(bond, curves, as_of, z)?
    } else if let Some(oas) = quotes.quoted_oas {
        let quote_date = quote_ctx.quote_date;
        if quote_date <= as_of {
            match pricing_dispatch {
                Some(dispatch) => dispatch.price_raw(bond, curves, as_of)?,
                None => price_from_oas(bond, curves, as_of, model, oas)?,
            }
        } else if QuoteDateContext::curve_starts_after_as_of(bond, model, curves, as_of) {
            let market_at_quote = quote_ctx.vendor_settlement_origin_market(bond, curves, as_of)?;
            match pricing_dispatch {
                Some(dispatch) => dispatch.price_raw(bond, &market_at_quote, quote_date)?,
                None => price_from_oas(bond, &market_at_quote, quote_date, model, oas)?,
            }
        } else {
            let f_df =
                crate::bond::pricing::settlement::financing_df(bond, curves, as_of, quote_date)?;
            let buyer_claim = match model {
                ModelKey::Discounting | ModelKey::HazardRate => {
                    crate::bond::pricing::discount::price_buyer_claim_with_oas(
                        bond, curves, as_of, quote_date, oas,
                    )?
                }
                ModelKey::Tree => {
                    let cfg = crate::bond::pricing::tree::bond_tree_config(bond, curves)?;
                    crate::bond::pricing::tree::TreePricer::with_config(cfg)
                        .prepare_buyer_claim(bond, curves, as_of, quote_date)?
                        .price(oas * 10_000.0)?
                        .amount
                }
                _ => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' quoted_oas settlement bridge is unavailable for model '{}' \
                         when settlement_date ({quote_date}) > as_of ({as_of})",
                        bond.id.as_str(),
                        model.as_str()
                    )));
                }
            };
            buyer_claim / f_df
        }
    } else if let Some(dm) = quotes.quoted_discount_margin {
        price_from_dm(bond, curves, as_of, dm)?
    } else if let Some(i_spread) = quotes.quoted_i_spread {
        price_from_i_spread(bond, curves, as_of, i_spread)?
    } else if let Some(asw) = quotes.quoted_asw_market {
        price_from_asw_market(bond, curves, as_of, asw)?
    } else if let Some(simple_yield) = quotes.quoted_japanese_simple_yield {
        quote_ctx.dirty_from_clean_pct(clean_price_from_japanese_simple_yield(
            bond,
            quote_ctx.quote_date,
            simple_yield,
        )?)?
    } else {
        return Ok(None);
    };

    if !dirty.is_finite() || dirty <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "bond quote implies a non-positive or non-finite settlement dirty price: {dirty}"
        )));
    }

    Ok(Some(dirty))
}
