//! Analytical pricing formulas for lookback options.
//!
//! This module provides closed-form solutions for lookback options with continuous monitoring
//! under the Black-Scholes framework.
//!
//! The checked request separates path carry from the payment discount.
//!
//! # Conventions
//!
//! | Parameter | Convention | Units |
//! |-----------|-----------|-------|
//! | Carry | Continuously compounded annual net carry | Signed decimal (0.05 = 5%) |
//! | Discount | Payment discount factor | Positive scalar |
//! | Volatility (σ) | Annualized | Decimal (0.20 = 20%) |
//! | Time (T) | Underlying model clock | Years (1.0 = 1 year) |
//! | Prices | Per unit of underlying | Currency units |
//!
//! # References
//!
//! - Conze, A., & Viswanathan, R. (1991), "Path Dependent Options: The Case of Lookback Options" `docs/REFERENCES.md#conze-viswanathan-1991`
//! - Cheuk, T. H. F., & Vorst, T. C. F. (1997), "Lookback Options and Binomial Trees"
//! - Haug, E. G. (2007), "The Complete Guide to Option Pricing Formulas", Chapter 6 `docs/REFERENCES.md#haug-2007-option-formulas`
//! - Goldman, Sosin & Gatto (1979), "Path Dependent Options: Buy at the Low, Sell at the High" `docs/REFERENCES.md#goldman-sosin-gatto-1979`
//!
//! # Types
//!
//! - **Fixed strike lookback**: Strike is fixed, payoff depends on max/min of path
//!   - Call: max(S_max - K, 0)
//!   - Put: max(K - S_min, 0)
//! - **Floating strike lookback**: Strike floats with path extremum
//!   - Call: S_T - S_min
//!   - Put: S_max - S_T
//!
//! # Implementation Notes
//!
//! The formulas handle the special case where r = q (rate equals dividend yield) using
//! L'Hôpital's rule limiting forms to avoid division by zero.

use super::black::{deterministic_log_moneyness, mills_quotient, shifted_log_moneyness};
use super::prepared::{log_premium, read_object};
use crate::types::OptionType;
use finstack_quant_core::math::special_functions::{log_norm_cdf, norm_cdf, norm_pdf};
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};

finstack_quant_core::wire_fields! {
    /// Prepared inputs for a continuously monitored lookback including current spot.
    #[derive(Debug,Clone,Copy,PartialEq,schemars::JsonSchema)]
    #[schemars(deny_unknown_fields,extend("required" = ["spot","strike","time","carry","discount","volatility","extremum","option_type"]))]
    pub struct LookbackPriceParams {
        /// Positive current price in underlying units.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub spot:f64,
        /// Positive fixed strike in spot units, or explicit null for floating.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        #[serde(deserialize_with="serde::Deserialize::deserialize")]
        pub strike:Option<f64>,
        /// Remaining inclusive monitoring horizon in nonnegative model years.
        #[schemars(range(min=0.0))]
        pub time:f64,
        /// Annual continuous net carry, signed decimal.
        pub carry:f64,
        /// Positive discount factor from payment to valuation.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub discount:f64,
        /// Nonnegative annual decimal relative volatility.
        #[schemars(range(min=0.0))]
        pub volatility:f64,
        /// Inclusive maximum for fixed calls and floating puts, minimum otherwise.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub extremum:f64,
        /// Call or put payoff direction.
        pub option_type:OptionType,
    }
    #[serde(remote="LookbackPriceParams",deny_unknown_fields)]
    struct LookbackPriceParamsWire;
}

impl LookbackPriceParams {
    fn maximum(&self) -> bool {
        self.strike.is_some() == (self.option_type == OptionType::Call)
    }
    fn validate(&self) -> Result<()> {
        validate_f64_positive(self.spot, "lookback spot")?;
        validate_f64_positive(self.extremum, "lookback extremum")?;
        if let Some(strike) = self.strike {
            validate_f64_positive(strike, "lookback strike")?;
        }
        validate_f64_positive(self.discount, "lookback discount")?;
        validate_f64_finite(self.carry, "lookback carry")?;
        validate_f64_non_negative(self.time, "lookback time")?;
        validate_f64_non_negative(self.volatility, "lookback volatility")?;
        if self.maximum() && self.extremum < self.spot {
            return Err(Error::Validation(format!(
                "lookback maximum {} must be at least current spot {}",
                self.extremum, self.spot
            )));
        }
        if !self.maximum() && self.extremum > self.spot {
            return Err(Error::Validation(format!(
                "lookback minimum {} must be at most current spot {}",
                self.extremum, self.spot
            )));
        }
        Ok(())
    }
}

impl serde::Serialize for LookbackPriceParams {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        LookbackPriceParamsWire::serialize(self, serializer)
    }
}
impl<'de> serde::Deserialize<'de> for LookbackPriceParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        read_object!(deserializer, LookbackPriceParams, LookbackPriceParamsWire)
    }
}

fn unresolved() -> Error {
    Error::Internal("unresolved lookback geometry or price".into())
}

// Log of the unscaled reflection divided by S exp(bT) w. The density
// factors cancel exactly in the difference of the two Mills ratios.
fn log_reflection(d: f64, h: f64, zero_carry: bool) -> Result<f64> {
    if d + h.abs() <= -4.0 {
        return Ok(-0.5 * (d + h) * (d + h) - 0.5 * std::f64::consts::TAU.ln()
            + mills_quotient(-d - h, -d + h).ln());
    }
    if zero_carry {
        return Ok((norm_pdf(d)? + d * norm_cdf(d)?).ln());
    }
    if h.abs() * (1. + d.abs()) < 1e-3 {
        // Integrate the density over [d-h,d+h] before dividing by 2h.
        // Retain the signed drift in the reflected exponential.
        let average = norm_pdf(d)? * (1. + (d * d - 1.) * h * h / 6.);
        let power = -2. * h * d;
        let relative = if power == 0. {
            1.
        } else {
            power.exp_m1() / power
        };
        return Ok((average + d * relative * norm_cdf(d - h)?).ln());
    }
    let first = log_norm_cdf(d + h)?;
    let second = -2. * h * d + log_norm_cdf(d - h)?;
    let (high, low) = if h > 0. {
        (first, second)
    } else {
        (second, first)
    };
    if high <= low {
        return Err(unresolved());
    }
    Ok(high + (-((low - high).exp_m1())).ln() - std::f64::consts::LN_2 - h.abs().ln())
}

/// Discounted value of a continuous fixed or floating strike lookback per underlying unit.
///
/// # Arguments
///
/// * `params` - Eligible inclusive history and spot, explicit strike or null,
///   remaining model years, constant decimal carry and volatility and the
///   independent payment discount factor.
///
/// # Errors
///
/// Inconsistent extrema and invalid terms are validation failures. Unresolved
/// geometry or unrepresentable positive premiums are computation failures.
pub fn lookback_option_price(params: &LookbackPriceParams) -> Result<f64> {
    params.validate()?;
    let p = params;
    let side = p.option_type;
    let locked = p.strike.map_or(0., |k| side.intrinsic(p.extremum, k));
    let threshold = match p.strike {
        Some(k) if p.maximum() => p.extremum.max(k),
        Some(k) => p.extremum.min(k),
        None => p.extremum,
    };
    let m = deterministic_log_moneyness(p.spot, threshold, p.carry, 0., p.time)
        .ok_or_else(unresolved)?;
    let growth = p.carry * p.time;
    let price = if p.time == 0. || p.volatility == 0. {
        let distance = if side == OptionType::Call { m } else { -m };
        if distance <= 0. && locked == 0. {
            return Ok(0.);
        }
        let premium = if p.time == 0. || p.carry == 0. {
            side.intrinsic(p.spot, threshold) * p.discount
        } else if distance <= 0. {
            0.
        } else {
            let fraction = -(-distance).exp_m1();
            let (level, log_scale) = if side == OptionType::Call {
                (p.spot, p.discount.ln() + growth)
            } else {
                (threshold, p.discount.ln())
            };
            let leg = level * log_scale.exp();
            if leg.is_normal() {
                leg * fraction
            } else {
                (level.ln() + log_scale + fraction.ln()).exp()
            }
        };
        p.discount * locked + premium
    } else {
        let root = p.time.sqrt();
        let sd = p.volatility * root;
        let log_sd = p.volatility.ln() + 0.5 * p.time.ln();
        let sign = if p.maximum() { 1. } else { -1. };
        let h = sign * p.carry * root / p.volatility;
        let ratio = shifted_log_moneyness(p.spot, threshold, 0.);
        let d = sign * (if ratio == 0. { 0. } else { ratio / sd } + 0.5 * sd);
        if !d.is_finite() || !h.is_finite() {
            return Err(unresolved());
        }
        let reflection = p.spot.ln() + growth + log_sd + log_reflection(d, h, p.carry == 0.)?;
        let vanilla = log_premium(side, threshold.ln(), m, sd, log_sd)?;
        (p.discount.ln() + log_add_exp(locked.ln(), log_add_exp(vanilla, reflection))).exp()
    };
    if price.is_finite() && price > 0. {
        Ok(price)
    } else {
        Err(unresolved())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent prices per unit of underlying. Integrate the tail probability
    // of the running log-Brownian maximum or minimum over levels beyond the
    // observed extreme and strike. Offline 128- and 256-node Gauss-Legendre
    // quadrature agree within 1e-11. Allow 1e-10 for f64 cancellation.
    #[test]
    fn wire_requires_nullable_strike_and_unique_object_fields() {
        let valid = r#"{"spot":100,"strike":null,"time":0,"carry":0,"discount":0.5,"volatility":0.2,"extremum":90,"option_type":"call"}"#;
        let p: LookbackPriceParams = serde_json::from_str(valid).unwrap();
        assert_eq!(lookback_option_price(&p).unwrap(), 5.0);
        for invalid in [
            valid.replace(r#""strike":null,"#, ""),
            valid.replace(r#""strike":null"#, r#""strike":null,"strike":10"#),
            valid.replace(r#""strike":null"#, r#""strike":null,"rate":0"#),
            r#"[100,null,0,0,0.5,0.2,90,"call"]"#.into(),
        ] {
            assert!(serde_json::from_str::<LookbackPriceParams>(&invalid).is_err());
        }
    }

    #[test]
    fn low_volatility_with_carry_preserves_locked_in_lookback_payoffs() {
        // Remote extremum, nonzero carry. Individual reflection factors
        // exceed exp(1.0,000) even though every premium is finite.
        for vol in [0.003, 0.001, 1e-5] {
            assert!(
                (lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: Some(90.0),
                    time: 1.0,
                    carry: 0.05,
                    discount: 0.951229424500714,
                    volatility: vol,
                    extremum: 110.0,
                    option_type: OptionType::Call
                })
                .unwrap()
                    - 19.02458849001428)
                    .abs()
                    < 1e-10
            );
            assert!(
                (lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: Some(110.0),
                    time: 1.0,
                    carry: -0.05,
                    discount: 1.0512710963760241,
                    volatility: vol,
                    extremum: 90.0,
                    option_type: OptionType::Put
                })
                .unwrap()
                    - 21.025421927520483)
                    .abs()
                    < 1e-10
            );
            assert!(
                (lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: None,
                    time: 1.0,
                    carry: -0.05,
                    discount: 1.0512710963760241,
                    volatility: vol,
                    extremum: 90.0,
                    option_type: OptionType::Call
                })
                .unwrap()
                    - 5.385601326157837)
                    .abs()
                    < 1e-10
            );
            assert!(
                (lookback_option_price(&LookbackPriceParams {
                    spot: 100.0,
                    strike: None,
                    time: 1.0,
                    carry: 0.05,
                    discount: 0.951229424500714,
                    volatility: vol,
                    extremum: 110.0,
                    option_type: OptionType::Put
                })
                .unwrap()
                    - 4.635236695078541)
                    .abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn fixed_call_premiums_include_seasoned_and_unreached_strikes() {
        for (spot, strike, time, carry, discount, extreme, expected) in [
            (
                100.0,
                100.0,
                1.0,
                0.03,
                0.951229424500714,
                100.0,
                17.907193020639337,
            ),
            (
                100.0,
                100.0,
                1.0,
                0.0,
                0.951229424500714,
                100.0,
                16.155941258205665,
            ),
            (100.0, 95.0, 0.0, 0.03, 1.0, 110.0, 15.0),
            (
                100.0,
                95.0,
                0.5,
                0.03,
                0.9753099120283326,
                110.0,
                19.712465385893836,
            ),
            (
                100.0,
                120.0,
                0.5,
                0.03,
                0.9753099120283326,
                105.0,
                1.739758715765551,
            ),
            (
                95.0,
                100.0,
                1.0,
                0.05,
                0.951229424500714,
                95.0,
                13.864993980112637,
            ),
        ] {
            let price = lookback_option_price(&LookbackPriceParams {
                spot,
                strike: Some(strike),
                time,
                carry,
                discount,
                volatility: 0.2,
                extremum: extreme,
                option_type: OptionType::Call,
            })
            .unwrap();
            assert!(
                (price - expected).abs() < 1e-10,
                "spot={spot} strike={strike} extreme={extreme} price={price}"
            );
        }
    }

    #[test]
    fn fixed_put_premiums_include_seasoned_and_unreached_strikes() {
        for (spot, strike, time, carry, discount, extreme, expected) in [
            (
                100.0,
                100.0,
                1.0,
                0.03,
                0.951229424500714,
                100.0,
                13.078984886299148,
            ),
            (
                100.0,
                100.0,
                1.0,
                0.0,
                0.951229424500714,
                100.0,
                14.25348240920425,
            ),
            (
                100.0,
                105.0,
                0.5,
                0.03,
                0.9753099120283326,
                90.0,
                17.570754297169984,
            ),
            (
                110.0,
                100.0,
                1.0,
                0.05,
                0.951229424500714,
                110.0,
                6.067922687618104,
            ),
        ] {
            let price = lookback_option_price(&LookbackPriceParams {
                spot,
                strike: Some(strike),
                time,
                carry,
                discount,
                volatility: 0.2,
                extremum: extreme,
                option_type: OptionType::Put,
            })
            .unwrap();
            assert!(
                (price - expected).abs() < 1e-10,
                "spot={spot} strike={strike} extreme={extreme} price={price}"
            );
        }
    }

    #[test]
    fn floating_strike_with_zero_and_nonzero_carry() {
        assert_eq!(
            lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: None,
                time: 0.0,
                carry: 0.03,
                discount: 1.0,
                volatility: 0.2,
                extremum: 95.0,
                option_type: OptionType::Call
            })
            .unwrap(),
            5.0
        );
        for (carry, discount, call, put) in [
            (
                0.03,
                0.951229424500714,
                16.482292576468463,
                15.449514501745037,
            ),
            (
                0.0,
                0.951229424500714,
                14.682559916532115,
                16.672632444748057,
            ),
            (
                1.9999999999881224e-7,
                0.9512292342548482,
                14.68256840992618,
                16.67262067566299,
            ),
            (
                0.02,
                0.9323938199059483,
                15.549189247887496,
                15.533966825852694,
            ),
        ] {
            let actual_call = lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: None,
                time: 1.0,
                carry,
                discount,
                volatility: 0.2,
                extremum: 95.0,
                option_type: OptionType::Call,
            })
            .unwrap();
            let actual_put = lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: None,
                time: 1.0,
                carry,
                discount,
                volatility: 0.2,
                extremum: 105.0,
                option_type: OptionType::Put,
            })
            .unwrap();
            assert!(
                (actual_call - call).abs() < 1e-10,
                "carry={carry} call={actual_call}"
            );
            assert!(
                (actual_put - put).abs() < 1e-10,
                "carry={carry} put={actual_put}"
            );
        }
    }

    #[test]
    fn reflection_transition_varies_with_standardized_carry() {
        // Paired rates straddle the reflection series boundary. Use relative
        // precision as premiums range from millionths to whole price units.
        for (vol, carry, discount, expected) in [
            (
                0.2,
                -0.00018181817999999997,
                1.0001818347099272,
                16.99491214269005,
            ),
            (
                0.2,
                -0.00018181818363636362,
                1.000181834713564,
                16.994912142902873,
            ),
            (
                0.2,
                0.00018181817999999997,
                0.9998181983479236,
                16.97364227437797,
            ),
            (
                0.2,
                0.00018181818363636362,
                0.9998181983442879,
                16.9736422741654,
            ),
            (
                0.0001,
                -9.99949992500375e-08,
                1.0000000999950043,
                0.00798409709017531,
            ),
            (
                0.0001,
                -9.99950012499375e-08,
                1.0000000999950063,
                0.007984097090275368,
            ),
            (
                0.0001,
                9.99949992500375e-08,
                0.9999999000050057,
                0.007974096792380514,
            ),
            (
                0.0001,
                9.99950012499375e-08,
                0.9999999000050037,
                0.007974096792280564,
            ),
            (
                5.960464477539063e-08,
                -5.960464240298741e-11,
                1.0000000000596045,
                4.758743695549269e-06,
            ),
            (
                5.960464477539063e-08,
                -5.960464359508028e-11,
                1.0000000000596045,
                4.758743695608905e-06,
            ),
            (
                5.960464477539063e-08,
                5.960464240298741e-11,
                0.9999999999403953,
                4.752783231025506e-06,
            ),
            (
                5.960464477539063e-08,
                5.960464359508028e-11,
                0.9999999999403953,
                4.752783230965933e-06,
            ),
        ] {
            let actual = lookback_option_price(&LookbackPriceParams {
                spot: 100.0,
                strike: None,
                time: 1.0,
                carry,
                discount,
                volatility: vol,
                extremum: 100.0,
                option_type: OptionType::Put,
            })
            .unwrap();
            assert!(
                (actual - expected).abs() < 1e-9 * expected,
                "carry={carry} vol={vol} price={actual}"
            );
        }
    }
    #[test]
    fn lookback_rejects_history_excluding_spot_before_pricing_limits() {
        let spot = 100.0_f64;
        for (strike, option_type, good, bad, bound) in [
            (
                Some(100.),
                OptionType::Call,
                spot.next_up(),
                spot.next_down(),
                "maximum",
            ),
            (
                Some(100.),
                OptionType::Put,
                spot.next_down(),
                spot.next_up(),
                "minimum",
            ),
            (
                None,
                OptionType::Call,
                spot.next_down(),
                spot.next_up(),
                "minimum",
            ),
            (
                None,
                OptionType::Put,
                spot.next_up(),
                spot.next_down(),
                "maximum",
            ),
        ] {
            for (time_to_expiry, volatility) in [(0.0, 0.2), (1.0, 0.0), (1.0, 0.2)] {
                let price = |extremum| {
                    lookback_option_price(&LookbackPriceParams {
                        spot,
                        strike,
                        option_type,
                        extremum,
                        time: time_to_expiry,
                        carry: 0.01,
                        volatility,
                        discount: 1.,
                    })
                };
                let error = price(bad).unwrap_err();
                assert!(matches!(error, Error::Validation(message) if message.contains(bound)));
                assert!(price(good).is_ok());
                assert!(price(spot).is_ok());
            }
        }
    }
}
