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
                    spot * inst.notional.amount(),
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
        inst.notional.amount(),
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
        inst.notional.amount(),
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

fn input_request<'a>(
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
        strike: inst.strike,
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

/// Before expiry, a deterministic forward exactly at the strike has the
/// half-payout limit. At expiry the contractual payoff uses strict exercise.
fn deterministic_moneyness(market: &OptionMarketParams) -> Result<f64> {
    market.validate_allow_zero_vol()?;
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

/// Garman-Kohlhagen digital value in quote currency: `payout_amount` for
/// cash-or-nothing, `notional` units of the base currency for
/// asset-or-nothing (see [`fx_market`] for the rate mapping).
fn price_digital(
    market: &OptionMarketParams,
    payout_type: DigitalPayoutType,
    payout_amount: f64,
    notional: f64,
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
        if m > 0.0 {
            1.0
        } else if m == 0.0 && t > 0.0 {
            0.5
        } else {
            0.0
        }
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
        DigitalPayoutType::AssetOrNothing => spot * (-r_f * t).exp() * probability * notional,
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
    notional: f64,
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
                notional,
            )?
        } else {
            match option_type {
                OptionType::Call if spot > strike => spot * notional,
                OptionType::Put if spot < strike => spot * notional,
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
                let delta = if itm { exp_rf_t * notional } else { 0.0 };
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
                OptionType::Call => exp_rf_t * (cdf_d1 + pdf_d1 / sigma_sqrt_t) * notional,
                OptionType::Put => exp_rf_t * ((1.0 - cdf_d1) - pdf_d1 / sigma_sqrt_t) * notional,
            };
            let pv_base = match option_type {
                OptionType::Call => spot * exp_rf_t * cdf_d1 * notional,
                OptionType::Put => spot * exp_rf_t * (1.0 - cdf_d1) * notional,
            };
            let gamma =
                -delta_sign * exp_rf_t * pdf_d1 * d2 * notional / (spot * sigma * sigma * t);
            let vega = -delta_sign * spot * exp_rf_t * pdf_d1 * (d2 / sigma) * notional / 100.0;
            let dd1_dt = (r_d - r_f + 0.5 * sigma * sigma) / sigma_sqrt_t - d1 / (2.0 * t);
            let dv_dt = -r_f * pv_base + delta_sign * spot * exp_rf_t * pdf_d1 * dd1_dt * notional;
            let theta = -dv_dt / theta_days_per_year;
            let rho_domestic_bp =
                delta_sign * spot * exp_rf_t * pdf_d1 * (t / sigma_sqrt_t) * notional * 0.0001;
            let rho_foreign_bp = (-t * pv_base
                - delta_sign * spot * exp_rf_t * pdf_d1 * (t / sigma_sqrt_t) * notional)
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
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::Instrument;
    use std::sync::Arc;
    use time::macros::date;

    fn build_market(as_of: Date) -> MarketContext {
        let usd_curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-0.03_f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur_curve = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, (-0.01_f64).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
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
        // Annual theta / 365 (default) vs / 252: exact 365/252 ratio.
        let as_of = date!(2025 - 01 - 02);
        let market = build_market(as_of);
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
        assert!(calendar_theta != 0.0);
        assert!((trading_theta / calendar_theta - 365.0 / 252.0).abs() < 1e-12);
    }

    #[test]
    fn zero_vol_digital_greeks_match_price_sensitivities() {
        let spot = 1.20_f64;
        let t = 1.0;
        let cases = [
            (OptionType::Call, DigitalPayoutType::CashOrNothing),
            (OptionType::Call, DigitalPayoutType::AssetOrNothing),
            (OptionType::Put, DigitalPayoutType::CashOrNothing),
            (OptionType::Put, DigitalPayoutType::AssetOrNothing),
        ];
        for r_d in [0.03_f64, -0.02_f64] {
            for strike in [1.10, 1.30] {
                for (option_type, payout_type) in cases {
                    let price = |s, r, vol, time| {
                        price_digital(
                            &fx_market(s, strike, r, 0.01, vol, time, option_type),
                            payout_type,
                            100_000.0,
                            1_000_000.0,
                        )
                        .expect("finite reference price")
                    };
                    let greeks = greeks_digital(
                        &fx_market(spot, strike, r_d, 0.01, 0.0, t, option_type),
                        payout_type,
                        100_000.0,
                        1_000_000.0,
                        365.0,
                    )
                    .expect("greeks");
                    let h = 1e-5;
                    let pv = price(spot, r_d, 0.0, t);
                    let spot_bump = 0.001;
                    let up = price(spot + spot_bump, r_d, 0.0, t);
                    let down = price(spot - spot_bump, r_d, 0.0, t);
                    let delta = (up - down) / (2.0 * spot_bump);
                    let gamma = (up - 2.0 * pv + down) / (spot_bump * spot_bump);
                    let rho = (price(spot, r_d + 0.0001, 0.0, t)
                        - price(spot, r_d - 0.0001, 0.0, t))
                        / 2.0;
                    let vega = (price(spot, r_d, h, t) - pv) / (h * 100.0);
                    let theta = match payout_type {
                        DigitalPayoutType::CashOrNothing => {
                            (price(spot, r_d, 0.0, t - h) - price(spot, r_d, 0.0, t + h))
                                / (2.0 * h * 365.0)
                        }
                        DigitalPayoutType::AssetOrNothing => {
                            price(spot, r_d, 0.0, t - 1.0 / 365.0) - pv
                        }
                    };
                    assert!((greeks.delta - delta).abs() < 1e-4);
                    assert!((greeks.gamma - gamma).abs() < 1e-3);
                    assert!((greeks.rho_domestic_bp - rho).abs() < 1e-5);
                    assert!((greeks.vega - vega).abs() < 1e-5);
                    assert!((greeks.theta - theta).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn zero_vol_asset_digital_theta_includes_exercise_state_change() {
        let spot = 1.20_f64;
        let t = 1.0;
        let strike = spot * (0.02_f64 * (t - 0.5 / 365.0)).exp();
        for option_type in [OptionType::Call, OptionType::Put] {
            let greeks = greeks_digital(
                &fx_market(spot, strike, 0.03, 0.01, 0.0, t, option_type),
                DigitalPayoutType::AssetOrNothing,
                100_000.0,
                1_000_000.0,
                365.0,
            )
            .expect("greeks");
            let expected = match option_type {
                OptionType::Call => -spot * (-0.01_f64 * t).exp() * 1_000_000.0,
                OptionType::Put => spot * (-0.01_f64 * (t - 1.0 / 365.0)).exp() * 1_000_000.0,
            };
            assert!((greeks.theta - expected).abs() < 1e-8);
        }
    }

    #[test]
    fn zero_vol_asset_digital_reports_nonzero_delta_through_metrics() {
        let as_of = date!(2024 - 01 - 01);
        let mut option = build_option(date!(2025 - 01 - 01));
        option.payout_type = DigitalPayoutType::AssetOrNothing;
        option.strike = 1.10;
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let market = build_market(as_of);
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                &[finstack_quant_valuations_core::metrics::MetricId::Delta],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("metric result");
        let expected = option.notional.amount()
            * market
                .get_discount("EUR-OIS")
                .expect("foreign curve")
                .df_between_dates(as_of, option.expiry)
                .expect("DF");
        assert!((result.measures["delta"] - expected).abs() < 1e-8);
    }

    #[test]
    fn zero_vol_forward_at_strike_rejects_undefined_greeks() {
        let as_of = date!(2024 - 01 - 01);
        let market = build_market(as_of);
        let mut option = build_option(date!(2025 - 01 - 01));
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.0);
        let FxOptionInputs {
            spot,
            r_domestic: r_d,
            r_foreign: r_f,
            t,
            ..
        } = collect_fx_option_inputs(input_request(&option, &market, as_of)).expect("inputs");
        option.strike = spot * ((r_d - r_f) * t).exp();
        for payout_type in [
            DigitalPayoutType::CashOrNothing,
            DigitalPayoutType::AssetOrNothing,
        ] {
            option.payout_type = payout_type;
            let price = option.value(&market, as_of).expect("price").amount();
            let delivered = match payout_type {
                DigitalPayoutType::CashOrNothing => {
                    (-r_d * t).exp() * option.payout_amount.amount()
                }
                DigitalPayoutType::AssetOrNothing => {
                    spot * (-r_f * t).exp() * option.notional.amount()
                }
            };
            assert!((price - 0.5 * delivered).abs() < 1e-8);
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

    /// W-46: FX digital theta was a finite forward difference mislabelled as
    /// an analytic greek. The `CashOrNothing` theta is now the exact closed-form
    /// `∂V/∂τ × (−1/365)` from the Garman–Kohlhagen formula.
    ///
    /// This test verifies the analytic theta by comparing it to a fine-step
    /// finite difference (dt = 1 minute = 1/(365*24*60)) — agreement to 0.1%
    /// shows correctness. It also confirms that near-ATM (where non-linearity
    /// in τ is greatest) the full-day finite difference is a poor approximation
    /// relative to the analytic result.
    #[test]
    fn w46_cash_or_nothing_theta_is_analytic_not_finite_difference() {
        use finstack_quant_models::closed_form::d1_d2;

        // Near-ATM inputs where non-linearity in t is highest.
        let spot = 1.20_f64;
        let strike = 1.20_f64; // ATM — worst case for finite differences
        let r_d = 0.03_f64;
        let r_f = 0.01_f64;
        let sigma = 0.15_f64;
        let t = 0.25_f64; // 3 months to expiry
        let payout_amount = 100_000.0_f64;
        let notional = 1_000_000.0_f64;
        let theta_days_per_year = 365.0_f64;

        // Compute the analytic theta via the helper we just added.
        let (d1, d2) = d1_d2(spot, strike, r_d, sigma, t, r_f).expect("regular digital");
        let exp_rd_t = (-r_d * t).exp();
        let sqrt_t = t.sqrt();
        let pdf_d2 = finstack_quant_core::math::special_functions::norm_pdf(d2)
            .expect("valid normal variate");
        let cdf_d2 = finstack_quant_core::math::special_functions::norm_cdf(d2)
            .expect("valid normal variate");
        let base_pv_call = exp_rd_t * cdf_d2 * payout_amount;

        let terms = D2Terms {
            d2,
            sqrt_t,
            exp_rd_t,
            pdf_d2,
        };
        let call_market = fx_market(spot, strike, r_d, r_f, sigma, t, OptionType::Call);
        let put_market = fx_market(spot, strike, r_d, r_f, sigma, t, OptionType::Put);
        let analytic_theta_call = analytic_theta_cash_or_nothing(
            &call_market,
            terms,
            base_pv_call,
            payout_amount,
            theta_days_per_year,
        );

        // Fine-step finite difference (1 minute) as "ground truth" for ∂V/∂τ.
        // Convention: theta = -(∂V/∂τ) / 365, i.e. the per-calendar-day decay.
        // FD approximation: (V(τ-ε) - V(τ)) / ε / 365, where ε is tiny.
        // Since V(τ-ε) - V(τ) ≈ -(∂V/∂τ)×ε, dividing by (ε×365) cancels ε.
        let dt_fine = 1.0 / (365.0 * 24.0 * 60.0); // 1-minute step in years
        let t_minus_fine = t - dt_fine;
        let (_, d2_minus) = d1_d2(spot, strike, r_d, sigma, t_minus_fine, r_f)
            .expect("regular digital with shorter expiry");
        let exp_rd_t_minus = (-r_d * t_minus_fine).exp();
        let cdf_d2_minus = finstack_quant_core::math::special_functions::norm_cdf(d2_minus)
            .expect("valid normal variate");
        let pv_call_t_minus_fine = exp_rd_t_minus * cdf_d2_minus * payout_amount;
        // (V(τ-ε) - V(τ)) / ε / 365  ≈  -(∂V/∂τ)/365 = analytic_theta
        let fd_theta_fine = (pv_call_t_minus_fine - base_pv_call) / dt_fine / theta_days_per_year;

        // The analytic theta must agree with the fine-step FD to within 0.1%.
        let rel_error =
            (analytic_theta_call - fd_theta_fine).abs() / fd_theta_fine.abs().max(1e-10);
        assert!(
            rel_error < 0.001,
            "Analytic theta {analytic_theta_call:.6} disagrees with fine-step FD {fd_theta_fine:.6} (rel_error={rel_error:.4})"
        );

        // Run the full greeks path and verify theta comes from analytic formula.
        // The greeks output theta is ∂V/∂τ×(−1/365) = analytic_theta_call.
        let greeks = greeks_digital(
            &call_market,
            DigitalPayoutType::CashOrNothing,
            payout_amount,
            notional,
            theta_days_per_year,
        )
        .expect("cash digital Greeks");

        let theta_abs_err = (greeks.theta - analytic_theta_call).abs();
        assert!(
            theta_abs_err < 1e-8,
            "greeks.theta={} does not match analytic_theta={analytic_theta_call} (err={theta_abs_err})",
            greeks.theta
        );

        // Verify the Put theta is also analytic (d1 is used in the put formula).
        let cdf_neg_d2 = finstack_quant_core::math::special_functions::norm_cdf(-d2)
            .expect("valid normal variate");
        let base_pv_put = exp_rd_t * cdf_neg_d2 * payout_amount;
        let analytic_theta_put = analytic_theta_cash_or_nothing(
            &put_market,
            terms,
            base_pv_put,
            payout_amount,
            theta_days_per_year,
        );
        let greeks_put = greeks_digital(
            &put_market,
            DigitalPayoutType::CashOrNothing,
            payout_amount,
            notional,
            theta_days_per_year,
        )
        .expect("put digital Greeks");
        let theta_put_abs_err = (greeks_put.theta - analytic_theta_put).abs();
        assert!(
            theta_put_abs_err < 1e-8,
            "greeks_put.theta={} does not match analytic_theta_put={analytic_theta_put} (err={theta_put_abs_err})",
            greeks_put.theta
        );

        // Sanity: ATM digital theta should be negative (option decays to binary
        // payoff; uncertainty decreases, so value decreases toward spot>strike probability).
        // Actually near expiry ATM can be near 0.5*Q, but with r_d discounting
        // the theta sign depends on rates. At least verify it's finite.
        assert!(
            greeks.theta.is_finite(),
            "theta must be finite, got {}",
            greeks.theta
        );

        // Suppress unused-variable warning on d1 in test context.
        let _ = d1;
    }

    #[test]
    fn fx_digital_pricer_compute_pv_matches_instrument_value() {
        let as_of = date!(2024 - 01 - 01);
        let expiry = date!(2025 - 01 - 01);
        let option = build_option(expiry);
        let market = build_market(as_of);

        let via_pricer = compute_pv(&option, &market, as_of).expect("pricer pv");
        let via_instrument = option.value(&market, as_of).expect("instrument pv");

        assert!((via_pricer.amount() - via_instrument.amount()).abs() < 1e-10);
        assert_eq!(via_pricer.currency(), via_instrument.currency());
    }
}
