//! Quanto option pricers.
//!
//! Only analytical pricing is supported. Monte Carlo pricing has been removed
//! because the quanto drift adjustment model cannot be correctly represented
//! in a simple 1D MC simulation without a 2D correlated equity/FX process.

use crate::quanto_option::types::QuantoOption;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use finstack_quant_models::closed_form::{QuantoPriceParams, quanto_option_price};

/// Helper to collect inputs for quanto option pricing.
pub(super) fn collect_quanto_inputs(
    inst: &QuantoOption,
    curves: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<(QuantoPriceParams, f64, f64)> {
    let t = inst
        .day_count
        .year_fraction(as_of, inst.expiry, DayCountContext::default())?;

    if t <= 0. {
        return Err(finstack_quant_core::Error::Validation(
            "live quanto requires positive model time".into(),
        ));
    }
    let (df_dom, r_dom, df_for, r_for) = crate::market_inputs::discount_rates_to(
        curves,
        &inst.domestic_discount_curve_id,
        &inst.foreign_discount_curve_id,
        as_of,
        inst.expiry,
        t,
        "QuantoOption",
    )?;

    let spot_scalar = curves.get_price(&inst.spot_id)?;
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            spot_scalar,
            inst.base_currency,
        )?;

    let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
        curves,
        inst.div_yield_id.as_ref(),
    )?;

    let prepared = |volatility, fx_volatility| {
        (
            QuantoPriceParams {
                spot,
                strike: inst.strike,
                time: t,
                foreign_log_carry: (-q).mul_add(t, -df_for.ln()),
                payment_df: df_dom,
                volatility,
                fx_volatility,
                correlation: inst.correlation,
                option_type: inst.option_type,
            },
            r_dom,
            r_for,
        )
    };
    // A held roll still uses the remaining time and conditioned rates.
    // Both effective volatilities belong to the opening surface clocks.
    if let Some((equity, fx)) = inst.theta_volatilities {
        return Ok(prepared(equity, fx));
    }

    let sigma_equity =
        finstack_quant_valuations_core::instruments::pricing::volatility::resolve_sigma_at(
            &inst.instrument_pricing_overrides.market_quotes,
            curves,
            inst.vol_surface_id.as_str(),
            t,
            inst.strike,
            inst.instrument_pricing_overrides
                .model_config
                .vol_surface_extrapolation,
            Some((as_of, inst.expiry)),
        )?;

    // The quanto drift adjustment uses ATM-forward FX vol, so absolute-strike
    // surfaces must be queried at the CIRP forward rather than moneyness 1.0.
    let sigma_fx = if let Some(fx_vol_surface_id) = &inst.fx_vol_surface_id {
        let s_fx = crate::market_inputs::resolve_fx_spot(
            curves,
            as_of,
            inst.base_currency,
            inst.quote_currency,
            inst.fx_spot_id.as_ref(),
            "QuantoOption",
        )?;
        let atm_fwd_fx = s_fx * ((r_dom - r_for) * t).exp();
        finstack_quant_core::validation::validate_f64_positive(
            atm_fwd_fx,
            "QuantoOption ATM forward FX",
        )?;
        let fx_pair = finstack_quant_core::money::fx::CurrencyPair::new(
            inst.base_currency,
            inst.quote_currency,
        )?;
        let fx_overrides =
            finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides::default();
        finstack_quant_valuations_core::instruments::pricing::volatility::resolve_fx_sigma(
            finstack_quant_valuations_core::instruments::pricing::volatility::FxVolatilityRequest {
                delta_rel_tol: 1e-3,
                overrides: &fx_overrides,
                curves,
                vol_surface_id: fx_vol_surface_id.as_str(),
                pair: fx_pair,
                as_of,
                expiry: inst.expiry,
                model_time: t,
                strike: atm_fwd_fx,
                forward: atm_fwd_fx,
                extrapolation: inst
                    .instrument_pricing_overrides
                    .model_config
                    .vol_surface_extrapolation,
            },
        )?
    } else {
        return Err(finstack_quant_core::Error::from(
            finstack_quant_core::InputError::NotFound {
                id: "fx_vol_surface_id".to_string(),
            },
        ));
    };

    Ok(prepared(sigma_equity, sigma_fx))
}

pub(super) fn payoff_scale(inst: &QuantoOption) -> finstack_quant_core::Result<f64> {
    // `inst.validate()` already ran at construction (builder + serde
    // `try_from` go through `validate`). Greek calculators that bump
    // instrument fields directly (e.g. `Correlation01Calculator`) validate
    // the bumped field locally. Re-running the full validation on every
    // pricing call cost ~3-4x for vanna/volga which call `value()` 4x.
    match (inst.quantity, inst.payoff_fx_rate) {
        (Some(quantity), Some(fx_rate)) => Ok(quantity * fx_rate),
        _ => Err(finstack_quant_core::Error::Validation(
            "QuantoOption requires explicit positive quantity and payoff_fx_rate".to_string(),
        )),
    }
}

/// Expiry value: the foreign-currency intrinsic converted at the contractual
/// fixed FX rate via [`payoff_scale`].
pub(super) fn quanto_intrinsic(
    quanto: &QuantoOption,
    spot: f64,
) -> finstack_quant_core::Result<Money> {
    let scale = payoff_scale(quanto)?;
    let strike = quanto.strike;
    let intrinsic_unit = match quanto.option_type {
        finstack_quant_models::types::OptionType::Call => (spot - strike).max(0.0),
        finstack_quant_models::types::OptionType::Put => (strike - spot).max(0.0),
    };
    Money::from_model_value(intrinsic_unit * scale, quanto.quote_currency)
}

/// Present value of a [`QuantoOption`] under the analytical Black-Scholes quanto model.
pub(crate) fn compute_pv(
    quanto: &QuantoOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    let raw = compute_pv_raw(quanto, market, as_of)?;
    Money::from_model_value(raw, quanto.quote_currency)
}

/// Raw full-precision present value of a [`QuantoOption`].
pub(crate) fn compute_pv_raw(
    quanto: &QuantoOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if as_of > quanto.expiry {
        return Ok(0.0);
    }

    if as_of == quanto.expiry {
        let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            market.get_price(&quanto.spot_id)?,
            quanto.base_currency,
        )?;
        let scale = payoff_scale(quanto)?;
        let intrinsic_unit = match quanto.option_type {
            finstack_quant_models::types::OptionType::Call => (spot - quanto.strike).max(0.0),
            finstack_quant_models::types::OptionType::Put => (quanto.strike - spot).max(0.0),
        };
        return Ok(intrinsic_unit * scale);
    }

    let (params, _, _) = collect_quanto_inputs(quanto, market, as_of)?;
    let price = quanto_option_price(&params)?;

    let scale = payoff_scale(quanto)?;
    Ok(price * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    /// Use discount rates over the option's life even when the curve base
    /// precedes the valuation date.
    #[test]
    fn quanto_inputs_use_date_based_discount_rates() {
        let curve_base = date!(2025 - 01 - 02);
        let as_of = date!(2025 - 07 - 01);
        let expiry = date!(2026 - 07 - 01);

        // Non-flat curves: the instantaneous forward rate rises across tenors,
        // so `df(t2)/df(t1) != df(t2 - t1)` and the curve-axis `zero_rate()` lookup
        // genuinely disagrees with date-based discounting.
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.5, 0.990_049_833_749_168_1),
                (1.5, 0.913_931_185_271_228_2),
                (3.0, 0.740_818_220_681_717_9),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let jpy = DiscountCurve::builder("JPY-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.5, 0.998_001_998_667_333_1),
                (1.5, 0.988_071_712_861_930_5),
                (3.0, 0.955_997_481_833_1),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("jpy curve");
        let eq_vol = VolSurface::builder("NKY-VOL")
            .expiries(&[2.0])
            .secondary_values(&[35000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.22])
            .build()
            .expect("equity vol");
        let fx_vol = VolSurface::builder("JPYUSD-VOL")
            .expiries(&[2.0])
            .secondary_values(&[1.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.10])
            .build()
            .expect("fx vol");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(jpy)
            .expect("insert market curve")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price(
                "NKY-SPOT",
                MarketScalar::price(Money::from((34000_i64, Currency::JPY))),
            )
            .insert_price(
                "JPYUSD-SPOT",
                MarketScalar::unitless(0.0068).expect("valid scalar"),
            );

        let quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-DISC"))
            .underlying_ticker("NKY".to_string())
            .strike(35_000.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .expiry(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity_opt(Some(4_000.0))
            .payoff_fx_rate_opt(Some(1.0 / 140.0))
            .base_currency(Currency::JPY)
            .quote_currency(Currency::USD)
            .correlation(-0.2)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
            .spot_id("NKY-SPOT".into())
            .vol_surface_id(CurveId::new("NKY-VOL"))
            .div_yield_id_opt(None)
            .fx_spot_id_opt(Some("JPYUSD-SPOT".into()))
            .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
            .attributes(Attributes::new())
            .build()
            .expect("quanto");

        let mut quanto = quanto;
        quanto
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        let (QuantoPriceParams { time: t, .. }, r_dom, r_for) =
            collect_quanto_inputs(&quanto, &market, as_of).expect("inputs");

        // Offline Hagan-West integration between ACT/365F days 180 and 545
        // from curve base. Annual continuous rates, within floating-point
        // roundoff. The first year from curve base has a distinct 4.2% USD rate.
        assert_eq!(t, 1.0);
        assert!((r_dom - 0.079_559_222_347_609_47).abs() < 1e-12);
        assert!((r_for - 0.009_939_708_290_383_195).abs() < 1e-12);
        let first_year_usd = market
            .get_discount("USD-OIS")
            .expect("usd")
            .zero_rate(t, finstack_quant_core::math::Compounding::Continuous)
            .expect("zero_rate");
        assert!((first_year_usd - 0.042).abs() < 1e-12);
    }

    /// Expiry-day convention: a quanto valued at `t <= 0` settles at the
    /// quanto-adjusted intrinsic (payoff converted at the fixed FX rate),
    /// matching the FxOption/digital/barrier siblings, not 0.
    #[test]
    fn quanto_settles_at_intrinsic_on_expiry_day() {
        let curve_base = date!(2025 - 01 - 02);
        let expiry = date!(2026 - 07 - 01);
        let as_of = expiry; // valuation on the expiry day → t == 0

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (3.0, 0.913_931_185_271_228_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let jpy = DiscountCurve::builder("JPY-OIS")
            .base_date(curve_base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (3.0, 0.970_445_533_548_508_2)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("jpy curve");
        let eq_vol = VolSurface::builder("NKY-VOL")
            .expiries(&[2.0])
            .secondary_values(&[35000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.22])
            .build()
            .expect("equity vol");
        let fx_vol = VolSurface::builder("JPYUSD-VOL")
            .expiries(&[2.0])
            .secondary_values(&[1.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.10])
            .build()
            .expect("fx vol");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(jpy)
            .expect("insert market curve")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price(
                "NKY-SPOT",
                MarketScalar::price(Money::from((36_000_i64, Currency::JPY))),
            );

        let quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-EXPIRY"))
            .underlying_ticker("NKY".to_string())
            .strike(35_000.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .expiry(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity_opt(Some(4_000.0))
            .payoff_fx_rate_opt(Some(1.0 / 140.0))
            .base_currency(Currency::JPY)
            .quote_currency(Currency::USD)
            .correlation(-0.2)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
            .spot_id("NKY-SPOT".into())
            .vol_surface_id(CurveId::new("NKY-VOL"))
            .div_yield_id_opt(None)
            .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
            .attributes(Attributes::new())
            .build()
            .expect("quanto");

        let result = quanto.value(&market, as_of).expect("expiry-day valuation");

        // Intrinsic (36 000 − 35 000) × payoff_scale, where the default
        // payoff_scale is notional / strike.
        let expected = 28_571.428_571_428_572;
        assert!(
            (result.amount() - expected).abs() < 1e-9,
            "expiry-day quanto must settle at quanto-adjusted intrinsic: \
             got {}, expected {expected}",
            result.amount()
        );

        // OTM put on the same fixture is worthless at expiry.
        let mut put = quanto;
        put.option_type = finstack_quant_models::types::OptionType::Put;
        let put_result = put.value(&market, as_of).expect("expiry-day put valuation");
        assert!(
            put_result.amount().abs() < 1e-12,
            "OTM expiry-day quanto put must be worthless, got {}",
            put_result.amount()
        );
    }

    /// Audit P2b regression: FX vol must be sampled at the ATM forward FX
    /// rate, not at the moneyness-1.0 wing. The fixture uses an absolute-
    /// strike FX surface where the ATM-forward column carries a different
    /// vol than the strike=1.0 column; the resolved `sigma_fx` must match
    /// the ATM-forward vol.
    #[test]
    fn quanto_fx_vol_uses_atm_forward_strike() {
        let as_of = date!(2026 - 01 - 02);
        let expiry = date!(2027 - 01 - 02);

        // Flat curves so the ATM-forward FX equals the spot:
        //   F_fx = S_fx · exp((r_dom − r_for) · t) = 1.10 · 1 = 1.10.
        // The surface stores **high** vol at 1.10 (ATM) and **low** vol at
        // 1.00 (wing). The previous `value_clamped(t, 1.0)` would pick the
        // wing vol and silently understate the quanto adjustment.
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd flat curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur flat curve");

        // Smile / skew surface: vol = 0.05 at 1.00, 0.20 at 1.10, 0.05 at 1.20.
        let fx_vol = VolSurface::builder("EURUSD-VOL")
            .expiries(&[1.0])
            .secondary_values(&[1.00, 1.10, 1.20])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.05, 0.20, 0.05])
            .build()
            .expect("smile fx vol");

        let eq_vol = VolSurface::builder("AAPL-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30])
            .build()
            .expect("equity vol");

        // Explicit FX spot via the optional `fx_spot_id` scalar — no FX
        // matrix needed. This is the standard production path.
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(eur)
            .expect("insert market curve")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::from((100_i64, Currency::EUR))),
            )
            .insert_price(
                "EURUSD-SPOT",
                MarketScalar::unitless(1.10).expect("valid scalar"),
            );

        let quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-ATM"))
            .underlying_ticker("AAPL".to_string())
            .strike(100.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .expiry(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity_opt(Some(10_000.0))
            .payoff_fx_rate_opt(Some(1.0))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .correlation(-0.5)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .spot_id("AAPL-SPOT".into())
            .vol_surface_id(CurveId::new("AAPL-VOL"))
            .div_yield_id_opt(None)
            .fx_spot_id_opt(Some("EURUSD-SPOT".into()))
            .fx_vol_surface_id_opt(Some(CurveId::new("EURUSD-VOL")))
            .attributes(Attributes::new())
            .build()
            .expect("quanto");

        let (
            QuantoPriceParams {
                fx_volatility: sigma_fx,
                ..
            },
            _,
            _,
        ) = collect_quanto_inputs(&quanto, &market, as_of).expect("inputs");

        // ATM forward is 1.10 (flat curves), where the surface holds 0.20.
        assert!(
            (sigma_fx - 0.20).abs() < 1e-12,
            "sigma_fx must be sampled at the ATM-forward strike (=1.10, σ=0.20); got {sigma_fx}"
        );
        // Sanity: the bug-fixed value is materially different from the
        // wing-1.0 vol (0.05) that the prior `value_clamped(t, 1.0)`
        // returned for this absolute-strike surface.
        assert!(
            (sigma_fx - 0.05).abs() > 0.01,
            "sigma_fx must differ from the legacy moneyness=1.0 wing vol (0.05); got {sigma_fx}"
        );
    }

    #[test]
    fn quanto_rejects_wrong_currency_equity_spot_price() {
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2026 - 01 - 02);
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd flat curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur flat curve");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert usd")
            .insert(eur)
            .expect("insert eur")
            .insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::from((100_i64, Currency::USD))),
            );
        let quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-CCY-CHECK"))
            .underlying_ticker("AAPL".to_string())
            .strike(100.0)
            .option_type(finstack_quant_models::types::OptionType::Call)
            .expiry(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity_opt(Some(10_000.0))
            .payoff_fx_rate_opt(Some(1.0))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .correlation(-0.5)
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .spot_id("AAPL-SPOT".into())
            .vol_surface_id(CurveId::new("AAPL-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("quanto");

        for date in [as_of, expiry] {
            let err =
                compute_pv(&quanto, &market, date).expect_err("USD spot must fail for EUR base");
            assert!(
                matches!(
                    err,
                    finstack_quant_core::Error::CurrencyMismatch {
                        expected: Currency::EUR,
                        actual: Currency::USD,
                    }
                ),
                "date={date}, unexpected error: {err:?}"
            );
        }
    }
}
