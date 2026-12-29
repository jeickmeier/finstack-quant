//! Canonical string-keyed dispatch for the closed-form exotic pricers.
//!
//! Python and WASM share Rust's barrier and lookback selectors. Each
//! dispatcher checks its inputs and propagates pricing failures.
//!
//! # Examples
//! ```rust
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//! use finstack_quant_models::closed_form::barrier_option_price;
//!
//! let call = OptionMarketParams {
//!     spot: 100.0,
//!     strike: 100.0,
//!     rate: 0.05,
//!     volatility: 0.20,
//!     time_to_expiry: 1.0,
//!     dividend_yield: 0.02,
//!     option_type: OptionType::Call,
//! };
//! let barrier_call = barrier_option_price(&call, 90.0, "down", "out")?;
//! assert!(barrier_call > 0.0);
//! let put = OptionMarketParams { option_type: OptionType::Put, ..call.clone() };
//! let barrier_put = barrier_option_price(&put, 90.0, "down", "out")?;
//! assert!(barrier_put >= 0.0);
//!
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use finstack_quant_core::{Error, Result};

use super::barrier::{BarrierParams, barrier_price};
use super::lookback::{
    fixed_strike_lookback_call, fixed_strike_lookback_put, floating_strike_lookback_call,
    floating_strike_lookback_put,
};
use super::vanilla::{checked_closed_form_value, validate_spot_model_inputs};
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::types::BarrierType;

/// Strike convention host bindings use when `strike_type` is omitted from
/// [`lookback_option_price`]: `"fixed"`.
pub const DEFAULT_LOOKBACK_STRIKE_TYPE: &str = "fixed";

/// Parse a `(direction, knock)` string pair into a [`BarrierType`].
fn parse_barrier_type(direction: &str, knock: &str) -> Result<BarrierType> {
    match (direction, knock) {
        ("up", "in") => Ok(BarrierType::UpAndIn),
        ("up", "out") => Ok(BarrierType::UpAndOut),
        ("down", "in") => Ok(BarrierType::DownAndIn),
        ("down", "out") => Ok(BarrierType::DownAndOut),
        _ => Err(Error::Validation(format!(
            "unknown barrier spec: direction='{direction}' knock='{knock}'; \
             expected direction in {{'up','down'}} and knock in {{'in','out'}}"
        ))),
    }
}

/// Reiner-Rubinstein continuous-monitoring barrier option, selected by strings.
///
/// Parses the `(direction, knock)` pair into a [`BarrierType`] and calls
/// [`barrier_price`].
///
/// # Arguments
///
/// * `market` - Spot and strike in the same price units, continuously
///   compounded risk-free `rate` and `dividend_yield` (foreign rate for FX) as
///   decimals, annualized decimal `volatility`, `time_to_expiry` in years and
///   the call/put `option_type`.
/// * `barrier` - Continuously monitored barrier level in the same units as `spot`.
/// * `direction` - `"up"` for an upper barrier or `"down"` for a lower barrier.
/// * `knock` - `"in"` for knock-in or `"out"` for knock-out.
///
/// # Errors
///
/// Returns `Error::Validation` if `(direction, knock)` is not a supported
/// pair, if any input is outside its valid domain, or if the resulting
/// barrier price is non-finite.
pub fn barrier_option_price(
    market: &OptionMarketParams,
    barrier: f64,
    direction: &str,
    knock: &str,
) -> Result<f64> {
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: expiry,
        dividend_yield: div_yield,
        option_type,
    } = market;
    let barrier_type = parse_barrier_type(direction, knock)?;
    validate_spot_model_inputs("barrier", spot, rate, div_yield, vol, expiry)?;
    finstack_quant_core::validation::validate_f64_positive(strike, "barrier strike")?;
    finstack_quant_core::validation::validate_f64_positive(barrier, "barrier barrier")?;
    let params = BarrierParams::new(spot, strike, barrier, expiry, rate, div_yield, vol);
    let value = barrier_price(&params, barrier_type, option_type);
    checked_closed_form_value(value, "barrier price")
}

/// Conze-Viswanathan lookback option price, selected by strike convention.
///
/// Routes to [`fixed_strike_lookback_call`] / [`fixed_strike_lookback_put`]
/// or [`floating_strike_lookback_call`] / [`floating_strike_lookback_put`].
/// For `"floating"`, `strike` is ignored by the underlying formula.
///
/// # Arguments
///
/// * `market` - Spot and strike in the same price units, continuously
///   compounded risk-free `rate` and `dividend_yield` (foreign rate for FX) as
///   decimals, annualized decimal `volatility`, `time_to_expiry` in years and
///   the call/put `option_type`. The
///   `strike` is ignored (but must be finite) for `"floating"`.
/// * `extremum` - Running extremum including current `spot`, in the same price
///   units. A fixed call or floating put requires a maximum at least `spot`;
///   a fixed put or floating call requires a minimum at most `spot`.
/// * `strike_type` - `"fixed"` or `"floating"`.
///
/// # Errors
///
/// Returns `Error::Validation` if `strike_type` is not a supported
/// convention, any input is outside its valid domain, or the resulting
/// option price is non-finite.
pub fn lookback_option_price(
    market: &OptionMarketParams,
    extremum: f64,
    strike_type: &str,
) -> Result<f64> {
    let &OptionMarketParams {
        spot,
        strike,
        rate,
        volatility: vol,
        time_to_expiry: expiry,
        dividend_yield: div_yield,
        option_type,
    } = market;
    let fixed = match strike_type {
        "fixed" => true,
        "floating" => false,
        _ => {
            return Err(Error::Validation(format!(
                "unknown strike_type '{strike_type}'; expected 'fixed' or 'floating'"
            )));
        }
    };
    validate_spot_model_inputs("lookback option", spot, rate, div_yield, vol, expiry)?;
    finstack_quant_core::validation::validate_f64_positive(extremum, "lookback option extremum")?;
    let tracks_max = matches!(
        (fixed, option_type),
        (true, OptionType::Call) | (false, OptionType::Put)
    );
    if tracks_max && extremum < spot {
        return Err(Error::Validation(format!(
            "lookback maximum {extremum} must be at least current spot {spot}"
        )));
    }
    if !tracks_max && extremum > spot {
        return Err(Error::Validation(format!(
            "lookback minimum {extremum} must be at most current spot {spot}"
        )));
    }
    if fixed {
        finstack_quant_core::validation::validate_f64_positive(strike, "lookback option strike")?;
    } else {
        finstack_quant_core::validation::validate_f64_finite(strike, "lookback option strike")?;
    }
    let value = match (fixed, option_type) {
        (true, OptionType::Call) => {
            fixed_strike_lookback_call(spot, strike, expiry, rate, div_yield, vol, extremum)
        }
        (true, OptionType::Put) => {
            fixed_strike_lookback_put(spot, strike, expiry, rate, div_yield, vol, extremum)
        }
        (false, OptionType::Call) => {
            floating_strike_lookback_call(spot, expiry, rate, div_yield, vol, extremum)
        }
        (false, OptionType::Put) => {
            floating_strike_lookback_put(spot, expiry, rate, div_yield, vol, extremum)
        }
    };
    checked_closed_form_value(value, "lookback option price")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barrier_dispatch_matches_leaf_functions() {
        let (s, k, b, t, r, q, sigma) = (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.20);
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Call
                },
                b,
                "down",
                "out"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b, t, r, q, sigma),
                BarrierType::DownAndOut,
                OptionType::Call
            )
        );
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Call
                },
                b,
                "down",
                "in"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b, t, r, q, sigma),
                BarrierType::DownAndIn,
                OptionType::Call
            )
        );
        let b_up = 120.0;
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Call
                },
                b_up,
                "up",
                "out"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b_up, t, r, q, sigma),
                BarrierType::UpAndOut,
                OptionType::Call
            )
        );
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Call
                },
                b_up,
                "up",
                "in"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b_up, t, r, q, sigma),
                BarrierType::UpAndIn,
                OptionType::Call
            )
        );
    }

    #[test]
    fn barrier_put_dispatch_matches_leaf_functions() {
        let (s, k, b, t, r, q, sigma) = (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.20);
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                b,
                "down",
                "out"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b, t, r, q, sigma),
                BarrierType::DownAndOut,
                OptionType::Put
            )
        );
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                b,
                "down",
                "in"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b, t, r, q, sigma),
                BarrierType::DownAndIn,
                OptionType::Put
            )
        );
        let b_up = 120.0;
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                b_up,
                "up",
                "out"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b_up, t, r, q, sigma),
                BarrierType::UpAndOut,
                OptionType::Put
            )
        );
        assert_eq!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                b_up,
                "up",
                "in"
            )
            .unwrap(),
            barrier_price(
                &BarrierParams::new(s, k, b_up, t, r, q, sigma),
                BarrierType::UpAndIn,
                OptionType::Put
            )
        );
        assert!(
            barrier_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                b,
                "sideways",
                "out"
            )
            .is_err()
        );
    }

    #[test]
    fn barrier_dispatch_rejects_unknown_selector() {
        let err = barrier_option_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            90.0,
            "sideways",
            "out",
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("unknown barrier spec"), "message: {msg}");
        assert!(msg.contains("direction='sideways'"), "message: {msg}");
    }

    #[test]
    fn lookback_dispatch_matches_leaf_functions() {
        let (s, k, t, r, q, sigma, m) = (100.0, 100.0, 1.0, 0.05, 0.02, 0.20, 100.0);
        assert_eq!(
            lookback_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Call
                },
                m,
                "fixed"
            )
            .unwrap(),
            fixed_strike_lookback_call(s, k, t, r, q, sigma, m)
        );
        assert_eq!(
            lookback_option_price(
                &OptionMarketParams {
                    spot: s,
                    strike: k,
                    rate: r,
                    volatility: sigma,
                    time_to_expiry: t,
                    dividend_yield: q,
                    option_type: OptionType::Put
                },
                m,
                "floating"
            )
            .unwrap(),
            floating_strike_lookback_put(s, t, r, q, sigma, m)
        );
    }

    #[test]
    fn lookback_dispatch_rejects_unknown_strike_type() {
        let err = lookback_option_price(
            &OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.20,
                time_to_expiry: 1.0,
                dividend_yield: 0.02,
                option_type: OptionType::Call,
            },
            100.0,
            "adaptive",
        )
        .unwrap_err();
        assert!(err.to_string().contains("unknown strike_type 'adaptive'"));
    }

    #[test]
    fn lookback_rejects_history_excluding_spot_before_pricing_limits() {
        let spot = 100.0_f64;
        for (style, option_type, good, bad, bound) in [
            (
                "fixed",
                OptionType::Call,
                spot.next_up(),
                spot.next_down(),
                "maximum",
            ),
            (
                "fixed",
                OptionType::Put,
                spot.next_down(),
                spot.next_up(),
                "minimum",
            ),
            (
                "floating",
                OptionType::Call,
                spot.next_down(),
                spot.next_up(),
                "minimum",
            ),
            (
                "floating",
                OptionType::Put,
                spot.next_up(),
                spot.next_down(),
                "maximum",
            ),
        ] {
            for (time_to_expiry, volatility) in [(0.0, 0.2), (1.0, 0.0), (1.0, 0.2)] {
                let market = OptionMarketParams {
                    spot,
                    strike: 100.0,
                    rate: 0.02,
                    volatility,
                    time_to_expiry,
                    dividend_yield: 0.01,
                    option_type,
                };
                let error = lookback_option_price(&market, bad, style).unwrap_err();
                assert!(matches!(error, Error::Validation(message) if message.contains(bound)));
                assert!(lookback_option_price(&market, good, style).is_ok());
                assert!(lookback_option_price(&market, spot, style).is_ok());
            }
        }
    }
}
