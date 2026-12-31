//! FX digital option pricer implementation.

use crate::fx_digital_option::types::{DigitalPayoutType, FxDigitalOption};
use crate::market_inputs::{FxOptionInputRequest, FxOptionInputs, collect_fx_option_inputs};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::d1_d2;
use finstack_quant_models::types::{OptionMarketParams, OptionType};

pub(crate) fn compute_pv(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    if as_of > inst.expiry {
        return Ok(Money::from((0_i64, inst.quote_currency)));
    }
    let FxOptionInputs {
        spot,
        r_domestic: r_d,
        r_foreign: r_f,
        sigma,
        t,
        ..
    } = collect_fx_option_inputs(input_request(inst, curves, as_of))?;

    if t <= 0.0 {
        let itm = match inst.option_type {
            OptionType::Call => spot > inst.strike,
            OptionType::Put => spot < inst.strike,
        };
        return if itm {
            match inst.payout_type {
                DigitalPayoutType::CashOrNothing => Ok(inst.payout_amount),
                DigitalPayoutType::AssetOrNothing => Ok(Money::from_model_value(
                    spot * inst.payout_amount.amount(),
                    inst.quote_currency,
                )?),
            }
        } else {
            Ok(Money::from((0_i64, inst.quote_currency)))
        };
    }

    let price = price_digital(
        &fx_market(spot, inst.strike, r_d, r_f, sigma, t, inst.option_type),
        inst.payout_type,
        inst.payout_amount.amount(),
    )?;

    Money::from_model_value(price, inst.quote_currency)
}

pub(crate) fn compute_greeks(
    inst: &FxDigitalOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<FxDigitalOptionGreeks> {
    if as_of > inst.expiry {
        return Ok(FxDigitalOptionGreeks::default());
    }
    let FxOptionInputs {
        spot,
        r_domestic: r_d,
        r_foreign: r_f,
        sigma,
        t,
        ..
    } = collect_fx_option_inputs(input_request(inst, curves, as_of))?;

    if t <= 0.0 {
        return Ok(FxDigitalOptionGreeks::default());
    }

    greeks_digital(
        &fx_market(spot, inst.strike, r_d, r_f, sigma, t, inst.option_type),
        inst.payout_type,
        inst.payout_amount.amount(),
        inst.metric_pricing_overrides.theta_days_per_year(),
    )
}

/// Garman-Kohlhagen market inputs as [`OptionMarketParams`]: the domestic
/// rate `r_d` is the discount `rate` and the foreign rate `r_f` the carry
/// `dividend_yield` (both continuously compounded decimals); `t` is the time
/// to expiry in years.
fn fx_market(
    spot: f64,
    strike: f64,
    r_d: f64,
    r_f: f64,
    sigma: f64,
    t: f64,
    option_type: OptionType,
) -> OptionMarketParams {
    OptionMarketParams {
        spot,
        strike,
        rate: r_d,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: r_f,
        option_type,
    }
}

pub(crate) fn input_request<'a>(
    inst: &'a FxDigitalOption,
    curves: &'a MarketContext,
    as_of: Date,
) -> FxOptionInputRequest<'a> {
    FxOptionInputRequest {
        market: curves,
        as_of,
        base_currency: inst.base_currency,
        quote_currency: inst.quote_currency,
        expiry: inst.expiry,
        delivery: inst.expiry,
        spot_basis: crate::market_inputs::FxSpotBasis::Cash,
        day_count: inst.day_count,
        domestic_discount_curve_id: &inst.domestic_discount_curve_id,
        foreign_discount_curve_id: &inst.foreign_discount_curve_id,
        vol_surface_id: inst.vol_surface_id.as_str(),
        vol_strike: Some(inst.strike),
        instrument_pricing_overrides: &inst.instrument_pricing_overrides,
        spot_id: None,
        rate_context: "FxDigitalOption",
    }
}

/// Greeks for an FX digital option.
///
/// `theta` is analytic for both payout types: `−∂V/∂τ / theta_days_per_year`,
/// where `τ` is time-to-expiry in years, i.e. the per-day value decay from the
/// closed-form Garman–Kohlhagen digital formula on the theta day basis.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FxDigitalOptionGreeks {
    pub(crate) delta: f64,
    pub(crate) gamma: f64,
    pub(crate) vega: f64,
    pub(crate) theta: f64,
    /// Quote PV per positive domestic basis point on the option model clock.
    pub(crate) rho_domestic_bp: f64,
    /// Quote PV per positive foreign basis point on the option model clock.
    pub(crate) rho_foreign_bp: f64,
}

/// Before expiry at exact zero volatility, both deterministic ties and expiry
/// ties use strict inequality and pay zero.
fn deterministic_moneyness(market: &OptionMarketParams) -> Result<f64> {
    market.validate()?;
    let forward =
        market.spot * ((market.rate - market.dividend_yield) * market.time_to_expiry).exp();
    finstack_quant_core::validation::validate_f64_positive(
        forward,
        "FX digital deterministic forward",
    )?;
    Ok(match market.option_type {
        OptionType::Call => forward - market.strike,
        OptionType::Put => market.strike - forward,
    })
}

/// Garman-Kohlhagen digital value in quote currency: `payout_amount` is in
/// quote currency for cash-or-nothing and in base currency for
/// asset-or-nothing (see [`fx_market`] for the rate mapping).
fn price_digital(
    market: &OptionMarketParams,
    payout_type: DigitalPayoutType,
    payout_amount: f64,
) -> Result<f64> {
    let &OptionMarketParams {
        spot,
        strike,
        rate: r_d,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: r_f,
        option_type,
    } = market;
    let probability = if sigma == 0.0 || t == 0.0 {
        let m = deterministic_moneyness(market)?;
        if m > 0.0 { 1.0 } else { 0.0 }
    } else {
        let (d1, d2) = d1_d2(spot, strike, r_d, sigma, t, r_f)?;
        let d = match payout_type {
            DigitalPayoutType::CashOrNothing => d2,
            DigitalPayoutType::AssetOrNothing => d1,
        };
        finstack_quant_core::math::special_functions::norm_cdf(match option_type {
            OptionType::Call => d,
            OptionType::Put => -d,
        })?
    };
    Ok(match payout_type {
        DigitalPayoutType::CashOrNothing => (-r_d * t).exp() * probability * payout_amount,
        DigitalPayoutType::AssetOrNothing => spot * (-r_f * t).exp() * probability * payout_amount,
    })
}

/// Garman-Kohlhagen intermediates shared by the cash-or-nothing price and its
/// theta: `d₂`, `√τ`, `exp(−r_d τ)` and the standard normal density `n(d₂)`.
#[derive(Clone, Copy)]
struct D2Terms {
    d2: f64,
    sqrt_t: f64,
    exp_rd_t: f64,
    pdf_d2: f64,
}

/// Analytic theta (per calendar day) for a cash-or-nothing digital option.
///
/// Returns `∂V/∂τ × (−1/365)` where `τ` is time-to-expiry in years — the
/// exact closed-form daily decay from the Garman–Kohlhagen digital formula,
/// matching the convention `V(τ − 1/365) − V(τ)` as `τ → ∞`.
///
/// For a **call**: `V = exp(−r_d τ) N(d₂) Q`
/// ```text
/// ∂V/∂τ = −r_d V + exp(−r_d τ) n(d₂) (∂d₂/∂τ) Q
/// ∂d₂/∂τ = (r_d − r_f − σ²/2)/(σ√τ) − d₂/(2τ)
/// ```
/// For a **put**: `V = exp(−r_d τ) N(−d₂) Q`
/// ```text
/// ∂V/∂τ = −r_d V − exp(−r_d τ) n(d₂) (∂d₂/∂τ) Q
/// ```
/// Theta per day = `−∂V/∂τ / theta_days_per_year` (negative = daily decay).
///
/// `market` supplies `r_d`, `r_f`, `σ`, `τ` and the call/put direction;
/// `terms` the intermediates already computed for the price.
fn analytic_theta_cash_or_nothing(
    market: &OptionMarketParams,
    terms: D2Terms,
    base_pv: f64,
    payout_amount: f64,
    theta_days_per_year: f64,
) -> f64 {
    let &OptionMarketParams {
        rate: r_d,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: r_f,
        option_type,
        ..
    } = market;
    let D2Terms {
        d2,
        sqrt_t,
        exp_rd_t,
        pdf_d2,
    } = terms;
    // ∂d₂/∂τ = (r_d - r_f - σ²/2)/(σ√τ) - d₂/(2τ)
    let dd2_dt = (r_d - r_f - 0.5 * sigma * sigma) / (sigma * sqrt_t) - d2 / (2.0 * t);
    // ∂V/∂τ differs by sign of the n(d₂)·∂d₂/∂τ term for put vs call.
    let dv_dt = match option_type {
        OptionType::Call => -r_d * base_pv + exp_rd_t * pdf_d2 * dd2_dt * payout_amount,
        OptionType::Put => -r_d * base_pv - exp_rd_t * pdf_d2 * dd2_dt * payout_amount,
    };
    // Theta per day: -∂V/∂τ / 365 (negative means option value decays each day)
    -dv_dt / theta_days_per_year
}

/// Garman-Kohlhagen digital Greeks (see [`FxDigitalOptionGreeks`] for units),
/// with theta on a `theta_days_per_year` day basis.
fn greeks_digital(
    market: &OptionMarketParams,
    payout_type: DigitalPayoutType,
    payout_amount: f64,
    theta_days_per_year: f64,
) -> Result<FxDigitalOptionGreeks> {
    let &OptionMarketParams {
        spot,
        strike,
        rate: r_d,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: r_f,
        option_type,
    } = market;
    let exp_rd_t = (-r_d * t).exp();
    let exp_rf_t = (-r_f * t).exp();
    // One-day finite difference, including a possible change in exercise state.
    let asset_theta = |base_pv: f64| -> Result<f64> {
        let t_minus = (t - 1.0 / theta_days_per_year).max(0.0);
        let pv_t_minus = if t_minus > 0.0 {
            price_digital(
                &OptionMarketParams {
                    time_to_expiry: t_minus,
                    ..market.clone()
                },
                payout_type,
                payout_amount,
            )?
        } else {
            match option_type {
                OptionType::Call if spot > strike => spot * payout_amount,
                OptionType::Put if spot < strike => spot * payout_amount,
                _ => 0.0,
            }
        };
        Ok(pv_t_minus - base_pv)
    };

    if sigma == 0.0 {
        let m = deterministic_moneyness(market)?;
        // Spot/rate derivatives do not exist at the binary discontinuity.
        if m == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "FxDigitalOption Greeks are undefined at zero volatility when the deterministic forward equals the strike"
                    .to_string(),
            ));
        }
        let itm = m > 0.0;
        return Ok(match payout_type {
            DigitalPayoutType::CashOrNothing => {
                let pv = if itm { exp_rd_t * payout_amount } else { 0.0 };
                FxDigitalOptionGreeks {
                    theta: r_d * pv / theta_days_per_year,
                    rho_domestic_bp: -t * pv * 0.0001,
                    ..Default::default()
                }
            }
            DigitalPayoutType::AssetOrNothing => {
                let delta = if itm { exp_rf_t * payout_amount } else { 0.0 };
                let pv = spot * delta;
                FxDigitalOptionGreeks {
                    delta,
                    theta: asset_theta(pv)?,
                    rho_foreign_bp: -t * pv * 0.0001,
                    ..Default::default()
                }
            }
        });
    }

    let (d1, d2) = d1_d2(spot, strike, r_d, sigma, t, r_f)?;
    let sqrt_t = t.sqrt();
    let pdf_d1 = finstack_quant_core::math::special_functions::norm_pdf(d1)?;
    let pdf_d2 = finstack_quant_core::math::special_functions::norm_pdf(d2)?;
    let cdf_d1 = finstack_quant_core::math::special_functions::norm_cdf(d1)?;
    let cdf_d2 = finstack_quant_core::math::special_functions::norm_cdf(d2)?;
    let sigma_sqrt_t = sigma * sqrt_t;
    Ok(match payout_type {
        DigitalPayoutType::CashOrNothing => {
            let delta_sign = match option_type {
                OptionType::Call => 1.0,
                OptionType::Put => -1.0,
            };
            let delta = delta_sign * exp_rd_t * pdf_d2 * payout_amount / (spot * sigma_sqrt_t);
            let gamma = -delta_sign * exp_rd_t * pdf_d2 * d1 * payout_amount
                / (spot * spot * sigma * sigma * t);
            let vega = -delta_sign * exp_rd_t * pdf_d2 * (d1 / sigma) * payout_amount / 100.0;

            let base_pv = match option_type {
                OptionType::Call => exp_rd_t * cdf_d2 * payout_amount,
                OptionType::Put => exp_rd_t * (1.0 - cdf_d2) * payout_amount,
            };
            // Analytic theta: exact −∂V/∂τ / theta_days_per_year from the
            // closed-form Garman–Kohlhagen formula.
            let theta = analytic_theta_cash_or_nothing(
                market,
                D2Terms {
                    d2,
                    sqrt_t,
                    exp_rd_t,
                    pdf_d2,
                },
                base_pv,
                payout_amount,
                theta_days_per_year,
            );

            let rho_sign = match option_type {
                OptionType::Call => 1.0,
                OptionType::Put => -1.0,
            };
            let rho_domestic_bp = (-t * base_pv
                + rho_sign * exp_rd_t * pdf_d2 * (t / sigma_sqrt_t) * payout_amount)
                * 0.0001;
            let rho_foreign_bp =
                -rho_sign * exp_rd_t * pdf_d2 * (t / sigma_sqrt_t) * payout_amount * 0.0001;

            FxDigitalOptionGreeks {
                delta,
                gamma,
                vega,
                theta,
                rho_domestic_bp,
                rho_foreign_bp,
            }
        }
        DigitalPayoutType::AssetOrNothing => {
            let delta_sign = match option_type {
                OptionType::Call => 1.0,
                OptionType::Put => -1.0,
            };
            let delta = match option_type {
                OptionType::Call => exp_rf_t * (cdf_d1 + pdf_d1 / sigma_sqrt_t) * payout_amount,
                OptionType::Put => {
                    exp_rf_t * ((1.0 - cdf_d1) - pdf_d1 / sigma_sqrt_t) * payout_amount
                }
            };
            let pv_base = match option_type {
                OptionType::Call => spot * exp_rf_t * cdf_d1 * payout_amount,
                OptionType::Put => spot * exp_rf_t * (1.0 - cdf_d1) * payout_amount,
            };
            let gamma =
                -delta_sign * exp_rf_t * pdf_d1 * d2 * payout_amount / (spot * sigma * sigma * t);
            let vega =
                -delta_sign * spot * exp_rf_t * pdf_d1 * (d2 / sigma) * payout_amount / 100.0;
            let dd1_dt = (r_d - r_f + 0.5 * sigma * sigma) / sigma_sqrt_t - d1 / (2.0 * t);
            let dv_dt =
                -r_f * pv_base + delta_sign * spot * exp_rf_t * pdf_d1 * dd1_dt * payout_amount;
            let theta = -dv_dt / theta_days_per_year;
            let rho_domestic_bp =
                delta_sign * spot * exp_rf_t * pdf_d1 * (t / sigma_sqrt_t) * payout_amount * 0.0001;
            let rho_foreign_bp = (-t * pv_base
                - delta_sign * spot * exp_rf_t * pdf_d1 * (t / sigma_sqrt_t) * payout_amount)
                * 0.0001;

            FxDigitalOptionGreeks {
                delta,
                gamma,
                vega,
                theta,
                rho_domestic_bp,
                rho_foreign_bp,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::Instrument;
    use std::sync::Arc;
    use time::macros::date;

    fn build_market(as_of: Date, eur_rate: f64) -> MarketContext {
        let curve = |id: &str, rate: f64| {
            DiscountCurve::from_zero_rates(
                id,
                as_of,
                &[(0.0, rate), (1.0, rate)],
                finstack_quant_core::math::Compounding::Continuous,
                DayCount::Act365F,
                finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
                finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            )
            .expect("flat zero curve")
        };
        let usd_curve = curve("USD-OIS", 0.03);
        let eur_curve = curve("EUR-OIS", eur_rate);
        let vol_surface = VolSurface::builder("EURUSD-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[0.9, 1.0, 1.1, 1.2, 1.3])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .row(&[0.15; 5])
            .build()
            .expect("vol surface");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.20)])
            .expect("valid rate");
        let fx_matrix = FxMatrix::new(Arc::new(provider), None);

        MarketContext::new()
            .insert(usd_curve)
            .expect("insert market curve")
            .insert(eur_curve)
            .expect("insert market curve")
            .insert_surface(vol_surface)
            .insert_fx(fx_matrix)
    }

    fn build_option(expiry: Date) -> FxDigitalOption {
        FxDigitalOption::builder()
            .id(InstrumentId::new("FX-DIGITAL-TEST"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .strike(1.20)
            .option_type(OptionType::Call)
            .payout_type(crate::fx_digital_option::DigitalPayoutType::CashOrNothing)
            .payout_amount(Money::from((100_000_i64, Currency::USD)))
            .expiry(expiry)
            .day_count(DayCount::Act365F)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .vol_surface_id(CurveId::new("EURUSD-VOL"))
            .attributes(Attributes::new())
            .build()
            .expect("fx digital option")
    }

    #[test]
    fn theta_day_basis_scales_analytic_theta() {
        // QuantLib 1.43 cash-or-nothing BlackCalculator, 181 ACT/365F days.
        // USD per calendar or trading day, within floating-point roundoff.
        let as_of = date!(2025 - 01 - 02);
        let market = build_market(as_of, 0.01);
        let calendar = build_option(date!(2025 - 07 - 02));
        let mut trading = calendar.clone();
        trading.metric_pricing_overrides.theta_day_basis =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252);

        let calendar_theta = compute_greeks(&calendar, &market, as_of)
            .expect("calendar greeks")
            .theta;
        let trading_theta = compute_greeks(&trading, &market, as_of)
            .expect("trading greeks")
            .theta;
        assert!((calendar_theta - (-0.274_824_762_176_039_4)).abs() < 1e-12);
        assert!((trading_theta - (-0.398_059_675_374_025_3)).abs() < 1e-12);
    }

    #[test]
    fn zero_vol_digital_greeks_match_price_sensitivities() {
        let spot = 1.20_f64;
        let t = 1.0;
        // One-year deterministic discounted payouts and derivatives, evaluated
        // offline. Cash theta uses annual decay / 365. Asset theta rolls one day.
        use DigitalPayoutType::{AssetOrNothing, CashOrNothing};
        use OptionType::{Call, Put};
        let asset = [
            1_188_059.800_499_001_8,
            990_049.833_749_168_1,
            0.0,
            32.550_029_464_051_28,
        ];
        for (r_d, cash) in [
            (
                0.03,
                [
                    97_044.553_354_850_81,
                    0.0,
                    -9.704_455_335_485_08,
                    7.976_264_659_302_807,
                ],
            ),
            (
                -0.02,
                [
                    102_020.134_002_675_58,
                    0.0,
                    -10.202_013_400_267_557,
                    -5.590_144_328_913_730_5,
                ],
            ),
        ] {
            for (strike, side, payout, [pv, delta, rho, theta]) in [
                (1.10, Call, CashOrNothing, cash),
                (1.10, Call, AssetOrNothing, asset),
                (1.30, Put, CashOrNothing, cash),
                (1.30, Put, AssetOrNothing, asset),
                (1.30, Call, CashOrNothing, [0.0; 4]),
                (1.30, Call, AssetOrNothing, [0.0; 4]),
                (1.10, Put, CashOrNothing, [0.0; 4]),
                (1.10, Put, AssetOrNothing, [0.0; 4]),
            ] {
                let market = fx_market(spot, strike, r_d, 0.01, 0.0, t, side);
                let amount = match payout {
                    CashOrNothing => 100_000.0,
                    AssetOrNothing => 1_000_000.0,
                };
                let price = price_digital(&market, payout, amount).expect("digital PV");
                let greeks = greeks_digital(&market, payout, amount, 365.0).expect("greeks");
                assert!((price - pv).abs() < 1e-8);
                assert!((greeks.delta - delta).abs() < 1e-4);
                assert_eq!(greeks.gamma, 0.0);
                assert!((greeks.rho_domestic_bp - rho).abs() < 1e-5);
                assert_eq!(greeks.vega, 0.0);
                assert!((greeks.theta - theta).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn zero_vol_asset_digital_theta_includes_exercise_state_change() {
        let spot = 1.20_f64;
        let t = 1.0;
        // Strike at the deterministic 364.5-day forward. USD per day.
        let strike = 1.224_208_067_625_593;
        for (option_type, expected) in [
            (OptionType::Call, -1_188_059.800_499_001_8),
            (OptionType::Put, 1_188_092.350_528_465_8),
        ] {
            let greeks = greeks_digital(
                &fx_market(spot, strike, 0.03, 0.01, 0.0, t, option_type),
                DigitalPayoutType::AssetOrNothing,
                1_000_000.0,
                365.0,
            )
            .expect("greeks");
            assert!((greeks.theta - expected).abs() < 1e-8);
        }
    }

    #[test]
    fn zero_vol_asset_digital_reports_nonzero_delta_through_metrics() {
        let as_of = date!(2024 - 01 - 01);
        let mut option = build_option(date!(2025 - 01 - 01));
        option.payout_type = DigitalPayoutType::AssetOrNothing;
        option.payout_amount = option.notional;
        option.strike = 1.10;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let market = build_market(as_of, 0.01);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("metric result");
        let expected = 990_022.709_467_755_9; // EUR 1m at 1%, 366 ACT/365F days
        assert!((result.get_measures()["delta"] - expected).abs() < 1e-8);
    }

    #[test]
    fn zero_vol_forward_at_strike_rejects_undefined_greeks() {
        let as_of = date!(2024 - 01 - 01);
        // ATM strikes from the ratio of the 1Y discount factors extended to
        // 366 ACT/365F days. Under accepted FX-DIGITAL Clause 3 (Decision #11
        // Option A), an exact deterministic zero-vol ATM tie pays strict zero.
        for (eur_rate, strike) in [(0.01, 1.224_308_691_601_943_2), (0.03, 1.20)] {
            let market = build_market(as_of, eur_rate);
            let mut option = build_option(date!(2025 - 01 - 01));
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(0.0);
            option.strike = strike;
            for payout_type in [
                DigitalPayoutType::CashOrNothing,
                DigitalPayoutType::AssetOrNothing,
            ] {
                option.payout_type = payout_type;
                option.payout_amount = match payout_type {
                    DigitalPayoutType::CashOrNothing => Money::from((100_000_i64, Currency::USD)),
                    DigitalPayoutType::AssetOrNothing => option.notional,
                };
                let price = option.value(&market, as_of).expect("price").amount();
                assert_eq!(
                    price, 0.0,
                    "ATM deterministic zero-vol price at {strike} must be 0.0"
                );
                let error = option
                    .price_with_metrics(
                        &market,
                        as_of,
                        &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                        finstack_quant_valuations_core::instruments::PricingOptions::default(),
                    )
                    .expect_err("undefined greeks");
                assert!(
                    error
                        .to_string()
                        .contains("deterministic forward equals the strike")
                );
            }
        }
    }

    /// QuantLib 1.43 BlackCalculator cash digital references, 0.25 years,
    /// 15% vol, USD 100k. Analytic USD/day theta distinguishes a one-day
    /// finite difference. Tight tolerances cover floating-point roundoff.
    #[test]
    fn cash_or_nothing_theta_is_analytic() {
        for (side, pv, theta) in [
            (
                OptionType::Call,
                50_781.126_451_988_33,
                -2.151_668_013_012_981_3,
            ),
            (
                OptionType::Put,
                48_471.679_029_925_51,
                10.309_432_847_142_897,
            ),
        ] {
            let market = fx_market(1.20, 1.20, 0.03, 0.01, 0.15, 0.25, side);
            let payout = DigitalPayoutType::CashOrNothing;
            let price = price_digital(&market, payout, 100_000.0).expect("digital PV");
            let greeks =
                greeks_digital(&market, payout, 100_000.0, 365.0).expect("cash digital Greeks");
            assert!((price - pv).abs() < 1e-8);
            assert!((greeks.theta - theta).abs() < 1e-8);
        }
    }

    #[test]
    fn fx_digital_pricer_compute_pv_matches_instrument_value() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of, 0.01);

        let via_pricer = compute_pv(&option, &market, as_of).expect("pricer pv");
        let via_instrument = option.value(&market, as_of).expect("instrument pv");

        assert!((via_pricer.amount() - via_instrument.amount()).abs() < 1e-10);
        assert_eq!(via_pricer.currency(), via_instrument.currency());
    }

    #[test]
    fn asset_or_nothing_scales_strictly_with_payout_amount_not_notional() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2024 - 12 - 31); // exact 365 days = 1.0 ACT/365F year
        let market = build_market(as_of, 0.01);
        let mut option = build_option(expiry);
        option.payout_type = DigitalPayoutType::AssetOrNothing;
        option.notional = Money::from((1_000_000_i64, Currency::EUR));
        option.payout_amount = Money::from((250_000_i64, Currency::EUR));
        option.strike = 1.10;

        // Offline Garman-Kohlhagen asset call: S=1.20, K=1.10, r_d=0.03, r_f=0.01,
        // sigma=0.15, T=1.0, payout_amount=250,000 EUR (not notional 1,000,000 EUR).
        let pv = option.value(&market, as_of).expect("live pv").amount();
        let expected_pv = 233_088.808_095_706_13;
        assert!(
            (pv - expected_pv).abs() < 1e-6,
            "live asset digital pv={pv}, expected {expected_pv}"
        );
        let greeks = compute_greeks(&option, &market, as_of).expect("greeks");
        let expected_delta = 676_676.472_020_041_2;
        assert!(
            (greeks.delta - expected_delta).abs() < 1e-5,
            "asset digital delta={0}, expected {expected_delta}",
            greeks.delta
        );

        // Expiry-day ITM (FX matrix 1.25 > 1.10) pays 1.25 * 250,000 EUR = 312,500 USD.
        let expiry_provider = SimpleFxProvider::new();
        expiry_provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.25)])
            .expect("valid rate");
        let expiry_market = market.insert_fx(FxMatrix::new(Arc::new(expiry_provider), None));
        let expiry_pv = option
            .value(&expiry_market, expiry)
            .expect("expiry pv")
            .amount();
        assert!(
            (expiry_pv - 312_500.0).abs() < 1e-8,
            "expiry asset digital pv={expiry_pv}, expected 312500.0"
        );
    }
}
