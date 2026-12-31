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

use super::black::deterministic_log_moneyness;
use super::prepared::{log_premium, read_object};
use crate::types::OptionType;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};
use finstack_quant_core::{Error, Result};

finstack_quant_core::wire_fields! {
    /// Terminal inputs for a unit fixed-conversion quanto under the payout measure.
    #[derive(Debug,Clone,Copy,PartialEq,schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct QuantoPriceParams {
        /// Positive price in asset currency.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub spot:f64,
        /// Positive strike in the same asset currency.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub strike:f64,
        /// Nonnegative time to fixing in model years.
        #[schemars(range(min = 0.0))]
        pub time:f64,
        /// Integrated foreign net carry through fixing, zero at zero time.
        pub foreign_log_carry:f64,
        /// Positive payout currency discount factor to payment.
        #[schemars(extend("exclusiveMinimum" = 0.0))]
        pub payment_df:f64,
        /// Nonnegative annual decimal asset volatility.
        #[schemars(range(min = 0.0))]
        pub volatility:f64,
        /// Nonnegative annual decimal FX volatility over the same horizon.
        #[schemars(range(min = 0.0))]
        pub fx_volatility:f64,
        /// Asset correlation with payout currency per asset currency in [-1,1].
        #[schemars(range(min = -1.0,max = 1.0))]
        pub correlation:f64,
        /// European call or put on the foreign asset.
        pub option_type:OptionType,
    }
    #[serde(remote = "QuantoPriceParams", deny_unknown_fields)]
    struct QuantoPriceParamsWire;
}

impl QuantoPriceParams {
    fn validate(&self) -> Result<()> {
        validate_f64_positive(self.spot, "quanto spot")?;
        validate_f64_positive(self.strike, "quanto strike")?;
        validate_f64_positive(self.payment_df, "quanto payment_df")?;
        validate_f64_finite(self.foreign_log_carry, "quanto foreign_log_carry")?;
        validate_f64_non_negative(self.time, "quanto time")?;
        validate_f64_non_negative(self.volatility, "quanto volatility")?;
        validate_f64_non_negative(self.fx_volatility, "quanto fx_volatility")?;
        if !(-1.0..=1.0).contains(&self.correlation) {
            return Err(Error::Validation(
                "quanto correlation must be in [-1, 1]".into(),
            ));
        }
        if self.time == 0.0 && self.foreign_log_carry != 0.0 {
            return Err(Error::Validation(
                "quanto foreign_log_carry must vanish at zero time".into(),
            ));
        }
        Ok(())
    }

    fn covariance(&self) -> Result<f64> {
        [self.volatility, self.fx_volatility, self.time]
            .into_iter()
            .fold(ScaledFloat::new(self.correlation), |product, value| {
                product.mul_scaled(ScaledFloat::new(value))
            })
            .checked_value()
            .map_err(|_| unresolved())
    }
}

impl serde::Serialize for QuantoPriceParams {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        QuantoPriceParamsWire::serialize(self, serializer)
    }
}
impl<'de> serde::Deserialize<'de> for QuantoPriceParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        read_object!(deserializer, QuantoPriceParams, QuantoPriceParamsWire)
    }
}

fn unresolved() -> Error {
    Error::Internal("unresolved quanto geometry or price".into())
}

/// Discounted premium per asset unit and unit contractual conversion.
///
/// # Arguments
///
/// * `params` - Foreign asset terms, integrated carry, payout discount and
///   annual volatilities. Correlate the asset with payout per asset currency.
///   Reverse the correlation sign for a reciprocal FX source before calling.
///
/// # Errors
///
/// Invalid input yields validation failure. Unresolved covariance or a
/// positive result outside the representable range yields a computation error.
pub fn quanto_option_price(params: &QuantoPriceParams) -> Result<f64> {
    params.validate()?;
    let p = params;
    let covariance = p.covariance()?;
    let m = deterministic_log_moneyness(p.spot, p.strike, p.foreign_log_carry, covariance, 1.0)
        .ok_or_else(unresolved)?;
    let sd = p.volatility * p.time.sqrt();
    let log_sd = p.volatility.ln() + 0.5 * p.time.ln();
    let premium = log_premium(p.option_type, p.strike.ln(), m, sd, log_sd)?;
    if log_sd == f64::NEG_INFINITY && premium == f64::NEG_INFINITY {
        return Ok(0.0);
    }
    let price = (p.payment_df.ln() + premium).exp();
    if price.is_finite() && price > 0.0 {
        Ok(price)
    } else {
        Err(unresolved())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> QuantoPriceParams {
        QuantoPriceParams {
            spot: 100.,
            strike: 100.,
            time: 1.,
            foreign_log_carry: 0.02,
            payment_df: 0.951229424500714,
            volatility: 0.2,
            fx_volatility: 0.1,
            correlation: 0.5,
            option_type: OptionType::Call,
        }
    }

    #[test]
    fn quanto_call_and_put_by_correlation() {
        // Independent Decimal integration under domestic pricing with
        // net foreign drifts of 1% and 3%. Allow binary64 rounding.
        for (option_type, correlation, foreign_log_carry, expected) in [
            (OptionType::Call, 0.5, 0.02, 8.102_643_534_463_217),
            (OptionType::Put, 0.5, 0.02, 7.146_642_069_302_296),
            (OptionType::Call, -0.5, 0.02, 9.227_005_508_154_049),
            (OptionType::Call, 0.0, 0.03, 9.227_005_508_154_049),
        ] {
            let actual = quanto_option_price(&QuantoPriceParams {
                option_type,
                correlation,
                foreign_log_carry,
                ..request()
            })
            .unwrap();
            assert!((actual - expected).abs() < 1e-12, "{actual}");
        }
    }

    #[test]
    fn scaled_covariance() {
        // Record 07, independent Gaussian integrals at unit total deviations
        // and at the tiny deviation equal to the integrated covariance.
        for (spot, time, volatility, fx_volatility, correlation, expected) in [
            (
                1.,
                f64::from_bits(1 << 34),
                2f64.powi(520),
                2f64.powi(520),
                0.5,
                0.144610075925,
            ),
            (
                2f64.powi(100),
                1.,
                2f64.powi(-100),
                2f64.powi(1000),
                2f64.powi(-1000),
                0.083315470588,
            ),
            (1e100, 1., 0., 1., 0., 1e100),
        ] {
            let mut p = QuantoPriceParams {
                spot,
                strike: spot,
                time,
                volatility,
                fx_volatility,
                correlation,
                foreign_log_carry: 0.,
                payment_df: 1.,
                option_type: OptionType::Call,
            };
            if volatility == 0. {
                p.strike = 1.;
                p.foreign_log_carry = 700.;
                p.payment_df = 9.85967654375977e-305;
            }
            assert!((quanto_option_price(&p).unwrap() / expected - 1.).abs() < 1e-11);
        }
    }

    #[test]
    fn quanto_rejects_nonfinite_premium() {
        assert!(matches!(
            quanto_option_price(&QuantoPriceParams {
                payment_df: f64::MAX,
                ..request()
            }),
            Err(Error::Internal(_))
        ));
        assert!(matches!(
            quanto_option_price(&QuantoPriceParams {
                time: 0.,
                ..request()
            }),
            Err(Error::Validation(_))
        ));
    }
}
