//! Analytical pricing formulas for quanto options.
//!
//! This module provides closed-form solutions for vanilla quanto options under the
//! Black-Scholes framework with quanto drift adjustment.
//!
//! # Conventions
//!
//! | Parameter | Convention | Units |
//! |-----------|-----------|-------|
//! | Rates (r, q) | Continuously compounded | Decimal (0.05 = 5%) |
//! | Volatility (σ_asset, σ_fx) | Annualized | Decimal (0.20 = 20%) |
//! | Correlation (ρ) | Asset–FX correlation | Decimal (-1.0 to 1.0) |
//! | Time (T) | ACT/365-style | Years (1.0 = 1 year) |
//! | Prices | Per unit of underlying | Currency units |
//!
//! # References
//!
//! - Garman, M. B., & Kohlhagen, S. W. (1983), "Foreign Currency Option Values" `docs/REFERENCES.md#garman-kohlhagen-1983`
//! - Brigo, D., & Mercurio, F. (2006), "Interest Rate Models—Theory and Practice" `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
//! - Hull, J. C., "Options, Futures, and Other Derivatives" (quanto adjustment overview) `docs/REFERENCES.md#hull-options-futures`
//!
//! # Quanto Adjustment
//!
//! A quanto option pays in a different currency than the underlying asset denomination.
//! The drift adjustment accounts for the correlation between the asset and FX rate:
//!
//! μ_quanto = μ_asset - ρ * σ_asset * σ_fx
//!
//! where:
//! - ρ is the correlation between asset and FX rate
//! - σ_asset is the asset volatility
//! - σ_fx is the FX rate volatility

use super::black::{D1D2Terms, SMALL_SD, deterministic_log_moneyness, regular_price, scaled_price};
use super::vanilla::{checked_closed_form_value, validate_spot_model_inputs};
use crate::types::{OptionMarketParams, OptionType};
#[cfg(test)]
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::{Error, Result};

/// Compute the quanto drift adjustment.
///
/// # Arguments
///
/// * `correlation` - Correlation between asset and FX rate (ρ)
/// * `vol_asset` - Asset volatility (σ_S)
/// * `vol_fx` - FX rate volatility (σ_X)
///
/// # Returns
///
/// Quanto adjustment: -ρ * σ_S * σ_X
///
/// This signed adjustment is added to the foreign risk-free rate in the BS formula.
#[inline]
fn quanto_drift_adjustment(correlation: f64, vol_asset: f64, vol_fx: f64) -> f64 {
    -correlation * vol_asset * vol_fx
}

/// Quanto option price in domestic currency, finiteness-checked.
///
/// Correlation is with the FX quote in domestic currency per foreign unit.
/// Discount the foreign asset payoff at the domestic rate. The product
/// owner applies the contractual conversion and quantity once.
///
/// # Arguments
///
/// * `market` - The foreign asset: `spot` and `strike` in foreign currency,
///   `rate` = the **domestic** risk-free rate and `dividend_yield` = the
///   asset's continuous dividend yield (continuously compounded decimals),
///   `volatility` = the annualized foreign-asset volatility (decimal),
///   `time_to_expiry` in years and the call/put `option_type`.
/// * `rate_foreign` - Foreign risk-free rate, continuously compounded decimal.
/// * `vol_fx` - Annualized FX-rate volatility, decimal.
/// * `correlation` - Correlation between asset and FX returns, in `[-1, 1]`.
///
/// # Errors
///
/// Returns `Error::Validation` if any input is outside its valid domain or
/// if the resulting option price is non-finite. Returns `Error::Internal`
/// for unresolved geometry or an unrepresentable positive premium.
pub fn quanto_option_price(
    market: &OptionMarketParams,
    rate_foreign: f64,
    vol_fx: f64,
    correlation: f64,
) -> Result<f64> {
    let &OptionMarketParams {
        spot,
        strike,
        rate: rate_domestic,
        volatility: vol_asset,
        time_to_expiry: expiry,
        dividend_yield: div_yield,
        ..
    } = market;
    validate_spot_model_inputs(
        "quanto option",
        spot,
        rate_domestic,
        div_yield,
        vol_asset,
        expiry,
    )?;
    finstack_quant_core::validation::validate_f64_positive(strike, "quanto option strike")?;
    if !rate_foreign.is_finite() {
        return Err(Error::Validation(format!(
            "quanto option rate_foreign must be finite, got {rate_foreign}"
        )));
    }
    if !vol_fx.is_finite() || vol_fx < 0.0 {
        return Err(Error::Validation(format!(
            "quanto option vol_fx must be finite and non-negative, got {vol_fx}"
        )));
    }
    if !correlation.is_finite() || !(-1.0..=1.0).contains(&correlation) {
        return Err(Error::Validation(format!(
            "quanto option correlation must be in [-1, 1], got {correlation}"
        )));
    }
    let side = market.option_type;
    if expiry == 0.0 {
        return Ok(side.intrinsic(spot, strike));
    }
    let drift = rate_foreign - div_yield + quanto_drift_adjustment(correlation, vol_asset, vol_fx);
    let terms = D1D2Terms::new(drift, 0.0, vol_asset, expiry);
    if !drift.is_finite()
        || !terms.sigma_sqrt_t.is_finite()
        || (vol_asset > 0.0 && terms.sigma_sqrt_t == 0.0)
    {
        return Err(Error::Internal(
            "unresolved quanto drift or volatility".into(),
        ));
    }
    // Keep the ordinary forward subtraction before payout discounting.
    // If either the forward or a tail is unresolved, work in payout units.
    let discount = (-rate_domestic * expiry).exp();
    if terms.sigma_sqrt_t >= SMALL_SD
        && discount.is_normal()
        && let Some(price) = regular_price(
            terms.evaluate(spot, strike),
            spot * (drift * expiry).exp(),
            strike,
            side,
        )
        && (discount * price).is_normal()
    {
        return Ok(discount * price);
    }
    let first = spot * ((drift - rate_domestic) * expiry).exp();
    let second = strike * discount;
    let price = if vol_asset == 0.0 {
        let m = deterministic_log_moneyness(spot, strike, rate_foreign, div_yield, expiry)
            .ok_or_else(|| Error::Internal("unresolved deterministic quanto strike".into()))?;
        let distance = if side == OptionType::Call { m } else { -m };
        if distance <= 0.0 {
            return Ok(0.0);
        }
        first.max(second) * -(-distance).exp_m1()
    } else {
        let m = terms
            .log_moneyness(spot, strike)
            .ok_or_else(|| Error::Internal("unresolved quanto strike".into()))?;
        scaled_price(m, terms.sigma_sqrt_t, first, second, side)
    };
    if price <= 0.0 {
        return Err(Error::Internal(
            "positive quanto premium is unresolved".into(),
        ));
    }
    checked_closed_form_value(price, "quanto option price")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quanto_drift_adjustment() {
        let adj = quanto_drift_adjustment(0.5, 0.2, 0.1);
        assert!((adj - (-0.01)).abs() < 1e-10);

        let adj_neg = quanto_drift_adjustment(-0.5, 0.2, 0.1);
        assert!((adj_neg - 0.01).abs() < 1e-10);
    }

    #[test]
    fn test_quanto_call_positive() {
        let price = quanto_option_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.01,
                option_type: OptionType::Call,
            },
            0.03,
            0.1,
            0.5,
        )
        .unwrap();
        assert!(price > 0.0);
        assert!(price < 100.0);
    }

    #[test]
    fn test_quanto_put_positive() {
        let price = quanto_option_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 1.0,
                dividend_yield: 0.01,
                option_type: OptionType::Put,
            },
            0.03,
            0.1,
            0.5,
        )
        .unwrap();
        assert!(price > 0.0);
        assert!(price < 100.0);
    }

    #[test]
    fn test_quanto_zero_correlation_vs_vanilla() {
        // With zero correlation and r_dom = r_for, should match vanilla BS
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let rate = 0.05;
        let div_yield = 0.02;
        let vol = 0.2;

        let quanto_call_price = quanto_option_price(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            rate,
            0.1,
            0.0,
        )
        .unwrap();

        let sqrt_t = time.sqrt();
        let d1 =
            ((spot / strike).ln() + (rate - div_yield + 0.5 * vol * vol) * time) / (vol * sqrt_t);
        let d2 = d1 - vol * sqrt_t;
        let vanilla =
            spot * (-div_yield * time).exp() * norm_cdf(d1).expect("valid Gaussian variate")
                - strike * (-rate * time).exp() * norm_cdf(d2).expect("valid Gaussian variate");

        assert!(
            (quanto_call_price - vanilla).abs() < 0.01,
            "Quanto with zero corr {} should match vanilla {}",
            quanto_call_price,
            vanilla
        );
    }

    #[test]
    fn test_quanto_put_call_parity() {
        // Modified put-call parity for quanto:
        // C - P = exp(-r_dom*T) * [F_adjusted - K]
        // where F_adjusted = S * exp((r_for - q + quanto_adj) * T)

        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let r_dom = 0.05;
        let r_for = 0.03;
        let div_yield = 0.01;
        let vol_asset = 0.2;
        let vol_fx = 0.1;
        let correlation = 0.5;

        let call = quanto_option_price(
            &OptionMarketParams {
                spot,
                strike,
                rate: r_dom,
                volatility: vol_asset,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            r_for,
            vol_fx,
            correlation,
        )
        .unwrap();
        let put = quanto_option_price(
            &OptionMarketParams {
                spot,
                strike,
                rate: r_dom,
                volatility: vol_asset,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Put,
            },
            r_for,
            vol_fx,
            correlation,
        )
        .unwrap();

        let quanto_adj = quanto_drift_adjustment(correlation, vol_asset, vol_fx);
        let forward_adj = spot * ((r_for - div_yield + quanto_adj) * time).exp();
        let discount = (-r_dom * time).exp();

        let lhs = call - put;
        let rhs = discount * (forward_adj - strike);

        assert!(
            (lhs - rhs).abs() < 0.01,
            "Quanto put-call parity failed: {} vs {}",
            lhs,
            rhs
        );
    }

    #[test]
    fn test_quanto_negative_correlation_higher_call() {
        // Negative correlation means when asset goes up, FX goes down
        // This increases the quanto-adjusted drift, making calls more valuable
        let spot = 100.0;
        let strike = 100.0;
        let time = 1.0;
        let r_dom = 0.05;
        let r_for = 0.03;
        let div_yield = 0.01;
        let vol_asset = 0.2;
        let vol_fx = 0.1;

        let call_neg_corr = quanto_option_price(
            &OptionMarketParams {
                spot,
                strike,
                rate: r_dom,
                volatility: vol_asset,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            r_for,
            vol_fx,
            -0.5,
        )
        .unwrap();
        let call_pos_corr = quanto_option_price(
            &OptionMarketParams {
                spot,
                strike,
                rate: r_dom,
                volatility: vol_asset,
                time_to_expiry: time,
                dividend_yield: div_yield,
                option_type: OptionType::Call,
            },
            r_for,
            vol_fx,
            0.5,
        )
        .unwrap();

        assert!(
            call_neg_corr > call_pos_corr,
            "Negative correlation call {} should be > positive correlation call {}",
            call_neg_corr,
            call_pos_corr
        );
    }

    #[test]
    fn quanto_rejects_nonfinite_premium() {
        // Degenerate maturity with a negative domestic rate drives the price
        // non-finite; the price must be rejected.
        assert!(
            quanto_option_price(
                &OptionMarketParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: -1.0,
                    volatility: 0.20,
                    time_to_expiry: 1.0e6,
                    dividend_yield: 0.0,
                    option_type: OptionType::Put
                },
                0.01,
                0.10,
                0.3
            )
            .is_err()
        );
    }
}
