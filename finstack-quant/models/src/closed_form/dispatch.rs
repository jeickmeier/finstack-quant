//! Canonical string-keyed dispatch for the closed-form exotic pricers.
//!
//! Python and WASM share Rust's barrier selectors. Each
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
use crate::types::OptionMarketParams;
use finstack_quant_core::types::BarrierType;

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
/// pair or the inputs are outside their domains. An unresolved numerical
/// result returns `Error::Internal`.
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
    let params = BarrierParams::new(spot, barrier, expiry, rate, div_yield, vol)?;
    barrier_price(&params, strike, barrier_type, option_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::types::OptionType;

    #[test]
    fn dispatch_matches_independent_bridge_integrals() {
        // Same conditional Gaussian integration as the barrier grid.
        for (barrier, direction, knock, call, put) in [
            (120.0, "up", "in", 8.094513367157004, 0.23061330871315722),
            (120.0, "up", "out", 1.1324921409971864, 6.099467318836727),
            (80.0, "down", "in", 0.09369907165592757, 4.597402864380455),
            (80.0, "down", "out", 9.133306436498058, 1.7326777631695751),
        ] {
            for (option_type, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let market = OptionMarketParams {
                    spot: 100.,
                    strike: 100.,
                    rate: 0.05,
                    volatility: 0.2,
                    time_to_expiry: 1.,
                    dividend_yield: 0.02,
                    option_type,
                };
                let value = barrier_option_price(&market, barrier, direction, knock).unwrap();
                assert!((value - expected).abs() < 1e-10);
            }
        }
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
}
