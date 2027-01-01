//! Quanto option pricers.
//!
//! Only analytical pricing is supported. Monte Carlo pricing has been removed
//! because the quanto drift adjustment model cannot be correctly represented
//! in a simple 1D MC simulation without a 2D correlated equity/FX process.

use crate::market_inputs::cip_forward_from_dfs;
use crate::quanto_option::types::QuantoOption;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::{QuantoPriceParams, quanto_option_price};
use finstack_quant_valuations_core::instruments::PaymentDisposition;

/// Resolve the authoritative expiry fixing on or after `quanto.expiry`.
pub(super) fn resolve_expiry_fixing(
    quanto: &QuantoOption,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if let Some(fixing) = quanto.observed_fixing {
        finstack_quant_core::validation::validate_f64_positive(
            fixing,
            "QuantoOption observed_fixing",
        )?;
        return Ok(fixing);
    }
    if as_of == quanto.expiry {
        return quanto.spot_price(market);
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "QuantoOption '{}' after expiry ({}) requires observed_fixing or discharged payment_status at {as_of}",
        quanto.id, quanto.expiry
    )))
}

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
    let (df_dom_exp, r_dom, df_for, r_for) = crate::market_inputs::discount_rates_to(
        curves,
        &inst.domestic_discount_curve_id,
        &inst.foreign_discount_curve_id,
        as_of,
        inst.expiry,
        t,
        "QuantoOption",
    )?;
    let payment_df = if inst.payment_date == inst.expiry {
        df_dom_exp
    } else {
        curves
            .get_discount(inst.domestic_discount_curve_id.as_str())?
            .df_between_dates(as_of, inst.payment_date)?
    };

    let spot = inst.spot_price(curves)?;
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
                payment_df,
                volatility,
                fx_volatility,
                correlation: inst.correlation,
                option_type: inst.option_type,
            },
            r_dom,
            r_for,
        )
    };
    // A held roll (or local rho isolation) keeps both opening volatilities fixed.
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

    // Sample the FX strike grid at the bridged, dated ATM forward FX rate.
    let sigma_fx = if let Some(fx_vol_surface_id) = &inst.fx_vol_surface_id {
        let domestic = curves.get_discount(inst.domestic_discount_curve_id.as_str())?;
        let foreign = curves.get_discount(inst.foreign_discount_curve_id.as_str())?;
        let raw_fx = crate::market_inputs::resolve_fx_spot(
            curves,
            as_of,
            inst.base_currency,
            inst.quote_currency,
            inst.fx_spot_id.as_ref(),
            "QuantoOption",
        )?;
        let (s_fx_cash, _, _) =
            inst.spot_basis
                .cash_rate(raw_fx, domestic.as_ref(), foreign.as_ref(), as_of)?;
        let fx_fwd_date = inst.fx_value_date.unwrap_or(inst.expiry);
        let df_dom_fx = domestic.df_between_dates(as_of, fx_fwd_date)?;
        let df_for_fx = foreign.df_between_dates(as_of, fx_fwd_date)?;
        let atm_fwd_fx =
            cip_forward_from_dfs(s_fx_cash, df_for_fx, df_dom_fx, "QuantoOption ATM forward")?;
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

/// Positive contract payoff scaling `quantity * payoff_fx_rate`.
pub(super) fn payoff_scale(inst: &QuantoOption) -> finstack_quant_core::Result<f64> {
    if !inst.quantity.is_finite()
        || inst.quantity <= 0.0
        || !inst.payoff_fx_rate.is_finite()
        || inst.payoff_fx_rate <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "QuantoOption requires positive finite quantity and payoff_fx_rate".to_string(),
        ));
    }
    Ok(inst.quantity * inst.payoff_fx_rate)
}

/// Signed expiry cash settlement in quote currency: `position * quantity * payoff_fx_rate * intrinsic`.
pub(super) fn quanto_intrinsic(
    quanto: &QuantoOption,
    spot: f64,
) -> finstack_quant_core::Result<Money> {
    let scale = payoff_scale(quanto)?;
    let intrinsic_unit = quanto.option_type.intrinsic(spot, quanto.strike);
    Money::from_model_value(
        quanto.position.sign() * intrinsic_unit * scale,
        quanto.quote_currency,
    )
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
    if quanto.payment_status == Some(PaymentDisposition::Discharged) && as_of >= quanto.payment_date
    {
        return Ok(0.0);
    }

    if as_of >= quanto.expiry {
        let fixing = resolve_expiry_fixing(quanto, market, as_of)?;
        let scale = payoff_scale(quanto)?;
        let intrinsic_unit = quanto.option_type.intrinsic(fixing, quanto.strike);
        if intrinsic_unit == 0.0 {
            if quanto.payment_status == Some(PaymentDisposition::Discharged)
                && quanto.payment_date > as_of
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "future cash due {} cannot be discharged at {as_of}",
                    quanto.payment_date
                )));
            }
            return Ok(0.0);
        }
        if !PaymentDisposition::payable(quanto.payment_status, quanto.payment_date, as_of)? {
            return Ok(0.0);
        }
        let cash = quanto.position.sign() * intrinsic_unit * scale;
        if as_of == quanto.payment_date {
            return Ok(cash);
        }
        let df = market
            .get_discount(quanto.domestic_discount_curve_id.as_str())?
            .df_between_dates(as_of, quanto.payment_date)?;
        return Ok(cash * df);
    }

    if quanto.payment_status == Some(PaymentDisposition::Discharged) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "future cash due {} cannot be discharged at {as_of}",
            quanto.payment_date
        )));
    }

    let (params, _, _) = collect_quanto_inputs(quanto, market, as_of)?;
    let price = quanto_option_price(&params)?;

    let scale = payoff_scale(quanto)?;
    Ok(quanto.position.sign() * price * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_inputs::FxSpotBasis;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::{Instrument, Position};
    use time::macros::date;

    #[test]
    fn quanto_inputs_use_date_based_discount_rates() {
        let curve_base = date!(2025 - 01 - 02);
        let as_of = date!(2025 - 07 - 01);
        let expiry = date!(2026 - 07 - 01);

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

        let mut quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-DISC"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .underlying_ticker("NKY".to_string())
            .strike(35_000.0)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .payment_date(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity(4_000.0)
            .payoff_fx_rate(1.0 / 140.0)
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

        quanto
            .instrument_pricing_overrides
            .model_config
            .vol_surface_extrapolation =
            finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
        let (QuantoPriceParams { time: t, .. }, r_dom, r_for) =
            collect_quanto_inputs(&quanto, &market, as_of).expect("inputs");

        assert_eq!(t, 1.0);
        assert!((r_dom - 0.079_559_222_347_609_47).abs() < 1e-12);
        assert!((r_for - 0.009_939_708_290_383_195).abs() < 1e-12);
    }

    #[test]
    fn quanto_settles_at_intrinsic_on_expiry_and_retains_post_expiry_claim() {
        // Includes QUANTO-DRIFT decision check #2:
        // JPY 40,400 fixing on strike 39,000, qty 125, conversion 0.0072 -> USD 1,260.00;
        // at DF 0.997 -> PV USD 1,256.22; on unpaid due day -> PV USD 1,260.00.
        let expiry = date!(2026 - 07 - 01);
        let post = date!(2026 - 07 - 02);
        let due = date!(2026 - 07 - 03);
        let dt = DayCount::Act365F
            .year_fraction(post, due, DayCountContext::default())
            .expect("dt");
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(post)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (dt, 0.997), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let market = MarketContext::new().insert(usd).expect("usd");

        let mut quanto = QuantoOption::builder()
            .id(InstrumentId::new("QUANTO-POST-CLAIM"))
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .underlying_ticker("NKY".to_string())
            .strike(39_000.0)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .payment_date(due)
            .observed_fixing_opt(Some(40_400.0))
            .notional(Money::new(125.0 * 0.0072 * 39_000.0, Currency::USD).expect("notional"))
            .quantity(125.0)
            .payoff_fx_rate(0.0072)
            .base_currency(Currency::JPY)
            .quote_currency(Currency::USD)
            .correlation(0.55)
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

        let pv_post = quanto.value(&market, post).expect("post pv").amount();
        assert!((pv_post - 1_256.22).abs() < 1e-8, "pv_post={pv_post}");

        // On due day without payment_status -> rejected; Pending -> USD 1,260.00.
        assert!(quanto.value(&MarketContext::new(), due).is_err());
        quanto.payment_status = Some(PaymentDisposition::Pending);
        assert!(
            (quanto
                .value(&MarketContext::new(), due)
                .expect("due")
                .amount()
                - 1_260.0)
                .abs()
                < 1e-8
        );

        // Short position negates claim.
        quanto.position = Position::Short;
        assert!(
            (quanto
                .value(&MarketContext::new(), due)
                .expect("short due")
                .amount()
                + 1_260.0)
                .abs()
                < 1e-8
        );

        // Discharged -> 0.0.
        quanto.payment_status = Some(PaymentDisposition::Discharged);
        assert_eq!(
            quanto
                .value(&MarketContext::new(), due)
                .expect("discharged")
                .amount(),
            0.0
        );
    }

    #[test]
    fn quanto_decision_check_1_call_put_and_reversed_correlation() {
        // Independent QUANTO-DRIFT decision check #1:
        // S=38,000, K=39,000, qty=125, kappa=0.0072, T=1.0, DF_f=0.982, q=0.013,
        // DF_pay=0.965, sigma_eq=0.22, sigma_fx=0.11, rho=0.55:
        //   long call = 2,383.80775241, long put = 3,520.05912390,
        //   rho=-0.55 long call = 2,830.88233620.
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01); // 365 days = 1.0 ACT/365F
        let pay = date!(2026 - 01 - 05);
        let t_pay = DayCount::Act365F
            .year_fraction(as_of, pay, DayCountContext::default())
            .expect("t_pay");
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (t_pay, 0.965)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let jpy = DiscountCurve::builder("JPY-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.982), (2.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("jpy");
        let eq_vol = VolSurface::builder("NKY-VOL")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[35_000.0, 39_000.0, 43_000.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.22; 3])
            .row(&[0.22; 3])
            .row(&[0.22; 3])
            .build()
            .expect("eq_vol");
        let fx_vol = VolSurface::builder("JPYUSD-VOL")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[0.005, 0.007, 0.009])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.11; 3])
            .row(&[0.11; 3])
            .row(&[0.11; 3])
            .build()
            .expect("fx_vol");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(jpy)
            .expect("jpy")
            .insert_surface(eq_vol)
            .insert_surface(fx_vol)
            .insert_price(
                "NKY-SPOT",
                MarketScalar::price(Money::from((38_000_i64, Currency::JPY))),
            )
            .insert_price("NKY-DIV", MarketScalar::unitless(0.013).expect("div"))
            .insert_price("JPYUSD-SPOT", MarketScalar::unitless(0.0072).expect("fx"));

        let make = |opt_type: OptionType, corr: f64, pos: Position| {
            QuantoOption::builder()
                .id(InstrumentId::new("QUANTO-REF1"))
                .position(pos)
                .spot_basis(FxSpotBasis::Cash)
                .underlying_ticker("NKY".to_string())
                .strike(39_000.0)
                .option_type(opt_type)
                .expiry(expiry)
                .payment_date(pay)
                .notional(Money::new(125.0 * 0.0072 * 39_000.0, Currency::USD).expect("notional"))
                .quantity(125.0)
                .payoff_fx_rate(0.0072)
                .base_currency(Currency::JPY)
                .quote_currency(Currency::USD)
                .correlation(corr)
                .day_count(DayCount::Act365F)
                .domestic_discount_curve_id(CurveId::new("USD-OIS"))
                .foreign_discount_curve_id(CurveId::new("JPY-OIS"))
                .spot_id("NKY-SPOT".into())
                .vol_surface_id(CurveId::new("NKY-VOL"))
                .div_yield_id_opt(Some(PriceId::new("NKY-DIV")))
                .fx_spot_id_opt(Some(PriceId::new("JPYUSD-SPOT")))
                .fx_vol_surface_id_opt(Some(CurveId::new("JPYUSD-VOL")))
                .attributes(Attributes::new())
                .build()
                .expect("quanto")
        };

        let call = make(OptionType::Call, 0.55, Position::Long)
            .value(&market, as_of)
            .expect("call")
            .amount();
        let put = make(OptionType::Put, 0.55, Position::Long)
            .value(&market, as_of)
            .expect("put")
            .amount();
        let call_neg = make(OptionType::Call, -0.55, Position::Long)
            .value(&market, as_of)
            .expect("call neg")
            .amount();
        let short_call = make(OptionType::Call, 0.55, Position::Short)
            .value(&market, as_of)
            .expect("short call")
            .amount();

        assert!((call - 2_383.807_752_41).abs() < 1e-6, "call={call}");
        assert!((put - 3_520.059_123_90).abs() < 1e-6, "put={put}");
        assert!(
            (call_neg - 2_830.882_336_20).abs() < 1e-6,
            "call_neg={call_neg}"
        );
        assert!((short_call + call).abs() < 1e-8);
    }

    #[test]
    fn quanto_fx_vol_uses_atm_forward_strike() {
        let as_of = date!(2026 - 01 - 02);
        let expiry = date!(2027 - 01 - 02);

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
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .underlying_ticker("AAPL".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .payment_date(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity(10_000.0)
            .payoff_fx_rate(1.0)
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

        assert!((sigma_fx - 0.20).abs() < 1e-12);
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
            .position(Position::Long)
            .spot_basis(FxSpotBasis::Cash)
            .underlying_ticker("AAPL".to_string())
            .strike(100.0)
            .option_type(OptionType::Call)
            .expiry(expiry)
            .payment_date(expiry)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .quantity(10_000.0)
            .payoff_fx_rate(1.0)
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
            assert!(matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::EUR,
                    actual: Currency::USD,
                }
            ));
        }
    }
}
