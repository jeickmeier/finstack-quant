//! One closed-form option calculation: a price or an implied volatility, and
//! the Greeks at the resulting volatility.
//!
//! [`option_calculation`] dispatches an [`OptionCalculation`] onto the checked
//! scalar kernels ([`bs_price`], [`black76_price`], [`bachelier_price`], their
//! implied-volatility inverses and their Greeks), so a host sends one request
//! instead of choosing and sequencing those calls itself.
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_models::closed_form::{
//!     IvControls, OptionCalculation, OptionModel, OptionSolve, option_calculation,
//! };
//!
//! let request = OptionCalculation {
//!     model: OptionModel::Black76 {
//!         forward: 100.0,
//!         strike: 100.0,
//!         expiry: 1.0,
//!         is_call: true,
//!     },
//!     solve: OptionSolve::Price { vol: 0.2 },
//! };
//! let result = option_calculation(&request)?;
//! let inverse = option_calculation(&OptionCalculation {
//!     solve: OptionSolve::ImpliedVol { price: result.get_price(), controls: IvControls::new(5.0, 1e-13, 100, 0.0, 1e-9)? },
//!     ..request
//! })?;
//! assert!((inverse.get_vol() - 0.2).abs() < 1e-8);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use finstack_quant_core::Result;

use super::{IvControls, black_shifted_greeks, black_shifted_price, implied_vol};
use crate::closed_form::{
    BsGreeks, DEFAULT_THETA_DAYS_PER_YEAR, ForwardGreeks, bachelier_greeks, bachelier_price,
    black76_greeks, black76_price, bs_greeks, bs_price,
};
use crate::types::{OptionMarketParams, OptionType};

/// A closed-form model and the option terms it reads.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OptionModel {
    /// Black-Scholes-Merton on spot with continuous rate and dividend yield.
    BlackScholes {
        /// Underlying spot price, positive.
        spot: f64,
        /// Exercise price in the same units as `spot`, positive.
        strike: f64,
        /// Continuously compounded domestic risk-free rate as a decimal.
        rate: f64,
        /// Continuously compounded dividend yield or foreign rate as a decimal.
        div_yield: f64,
        /// Time to expiry in years.
        expiry: f64,
        /// `true` for a call, `false` for a put.
        is_call: bool,
        /// Theta denominator in days per year; omitted uses
        /// [`DEFAULT_THETA_DAYS_PER_YEAR`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theta_days_per_year: Option<f64>,
    },
    /// Black-76 on a forward in unit premium coordinates.
    Black76 {
        /// Forward price or rate at expiry, positive.
        forward: f64,
        /// Exercise price in the forward's units, positive.
        strike: f64,
        /// Time to expiry in years.
        expiry: f64,
        /// `true` for a call, `false` for a put.
        is_call: bool,
    },
    /// Shifted Black on a forward in unit premium coordinates.
    ShiftedBlack {
        /// Original forward in price or rate units.
        forward: f64,
        /// Strike in the forward's units.
        strike: f64,
        /// Common signed displacement making both coordinates positive.
        shift: f64,
        /// Time to expiry in model years.
        expiry: f64,
        /// True selects a call, false a put.
        is_call: bool,
    },
    /// Bachelier (normal) on a forward, undiscounted.
    Bachelier {
        /// Forward price or rate at expiry; any sign.
        forward: f64,
        /// Exercise price in the forward's units; any sign.
        strike: f64,
        /// Time to expiry in years.
        expiry: f64,
        /// `true` for a call, `false` for a put.
        is_call: bool,
    },
}

/// What the calculation solves for.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OptionSolve {
    /// Price the option at a volatility.
    Price {
        /// Annualized volatility: a decimal Black vol for Black-Scholes and
        /// Black-76, an absolute normal vol in the forward's units for
        /// Bachelier.
        vol: f64,
    },
    /// Invert a price to its implied volatility.
    ImpliedVol {
        /// Spot premium for Black-Scholes, unit forward premium for every other model.
        price: f64,
        /// Explicit annual volatility search and premium acceptance controls.
        controls: IvControls,
    },
}

/// One option calculation request: a model with its terms and what to solve.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct OptionCalculation {
    /// Closed-form model and option terms.
    pub model: OptionModel,
    /// Price at a volatility, or implied volatility of a price.
    pub solve: OptionSolve,
}

/// Greeks of the calculated option, by model family.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OptionGreeks {
    /// Black-Scholes Greeks.
    BlackScholes(BsGreeks),
    /// Black-76 or Bachelier forward Greeks.
    Forward(ForwardGreeks),
}

/// Result of an [`OptionCalculation`].
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawOptionCalculationResult")]
pub struct OptionCalculationResult {
    price: f64,
    vol: f64,
    greeks: Option<OptionGreeks>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required"=["price","vol","greeks"]))]
struct RawOptionCalculationResult {
    /// Price per unit, equal to the supplied premium for an inverse.
    #[schemars(range(min = 0.0))]
    price: f64,
    /// Supplied or solved annual model volatility.
    #[schemars(range(min = 0.0))]
    vol: f64,
    /// Whole Greek bundle, null at zero volatility or zero time.
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    greeks: Option<OptionGreeks>,
}

impl TryFrom<RawOptionCalculationResult> for OptionCalculationResult {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawOptionCalculationResult) -> Result<Self> {
        use finstack_quant_core::validation::validate_f64_non_negative;
        validate_f64_non_negative(raw.price, "option price")?;
        validate_f64_non_negative(raw.vol, "option volatility")?;
        if raw.vol == 0.0 && raw.greeks.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "zero volatility requires null Greeks".into(),
            ));
        }
        Ok(Self {
            price: raw.price,
            vol: raw.vol,
            greeks: raw.greeks,
        })
    }
}

impl OptionCalculationResult {
    /// Spot or unit-forward premium. For an inverse this retains the supplied target.
    #[must_use]
    pub fn get_price(&self) -> f64 {
        self.price
    }

    /// Supplied or solved annual volatility in the model's units.
    #[must_use]
    pub fn get_vol(&self) -> f64 {
        self.vol
    }

    /// Complete native Greek bundle, unavailable at zero time or volatility.
    #[must_use]
    pub fn get_greeks(&self) -> Option<OptionGreeks> {
        self.greeks
    }
}

/// Price an option or invert its price, then evaluate the Greeks at the
/// resulting volatility.
///
/// # Arguments
///
/// * `request` - Model, option terms and the solve; every value is validated
///   by the scalar kernel it reaches.
///
/// # Errors
///
/// Returns the kernel's validation error for an input outside the model's
/// domain or a price whose implied volatility cannot be solved.
pub fn option_calculation(request: &OptionCalculation) -> Result<OptionCalculationResult> {
    let (price, vol) = match request.solve {
        OptionSolve::Price { vol } => (price_at(&request.model, vol)?, vol),
        OptionSolve::ImpliedVol { price, controls } => {
            (price, implied_vol(&request.model, price, &controls)?)
        }
    };
    RawOptionCalculationResult {
        price,
        vol,
        greeks: greeks_at(&request.model, vol)?,
    }
    .try_into()
}

pub(crate) fn price_at(model: &OptionModel, vol: f64) -> Result<f64> {
    match *model {
        OptionModel::BlackScholes {
            spot,
            strike,
            rate,
            div_yield,
            expiry,
            is_call,
            ..
        } => bs_price(&crate::types::OptionMarketParams {
            spot,
            strike,
            rate,
            dividend_yield: div_yield,
            volatility: vol,
            time_to_expiry: expiry,
            option_type: OptionType::from(is_call),
        }),
        OptionModel::Black76 {
            forward,
            strike,
            expiry,
            is_call,
        } => black76_price(forward, strike, vol, expiry, OptionType::from(is_call)),
        OptionModel::ShiftedBlack {
            forward,
            strike,
            shift,
            expiry,
            is_call,
        } => black_shifted_price(
            forward,
            strike,
            vol,
            expiry,
            shift,
            OptionType::from(is_call),
        ),
        OptionModel::Bachelier {
            forward,
            strike,
            expiry,
            is_call,
        } => bachelier_price(forward, strike, vol, expiry, OptionType::from(is_call)),
    }
}

fn greeks_at(model: &OptionModel, vol: f64) -> Result<Option<OptionGreeks>> {
    match *model {
        OptionModel::BlackScholes {
            spot,
            strike,
            rate,
            div_yield,
            expiry,
            is_call,
            theta_days_per_year,
        } => bs_greeks(
            &OptionMarketParams {
                spot,
                strike,
                rate,
                volatility: vol,
                time_to_expiry: expiry,
                dividend_yield: div_yield,
                option_type: OptionType::from(is_call),
            },
            theta_days_per_year.unwrap_or(DEFAULT_THETA_DAYS_PER_YEAR),
        )
        .map(|greeks| greeks.map(OptionGreeks::BlackScholes)),
        OptionModel::Black76 {
            forward,
            strike,
            expiry,
            is_call,
            ..
        } => black76_greeks(forward, strike, vol, expiry, OptionType::from(is_call))
            .map(|greeks| greeks.map(OptionGreeks::Forward)),
        OptionModel::ShiftedBlack {
            forward,
            strike,
            shift,
            expiry,
            is_call,
        } => black_shifted_greeks(
            forward,
            strike,
            vol,
            expiry,
            shift,
            OptionType::from(is_call),
        )
        .map(|greeks| greeks.map(OptionGreeks::Forward)),
        OptionModel::Bachelier {
            forward,
            strike,
            expiry,
            is_call,
        } => bachelier_greeks(forward, strike, vol, expiry, OptionType::from(is_call))
            .map(|greeks| greeks.map(OptionGreeks::Forward)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn black_scholes() -> OptionModel {
        OptionModel::BlackScholes {
            spot: 100.0,
            strike: 105.0,
            rate: 0.03,
            div_yield: 0.01,
            expiry: 0.75,
            is_call: false,
            theta_days_per_year: None,
        }
    }

    #[test]
    fn price_solve_matches_the_kernels() -> Result<()> {
        let result = option_calculation(&OptionCalculation {
            model: black_scholes(),
            solve: OptionSolve::Price { vol: 0.25 },
        })?;
        let put = OptionType::Put;
        assert_eq!(
            result.price,
            bs_price(&crate::types::OptionMarketParams {
                spot: 100.0,
                strike: 105.0,
                rate: 0.03,
                dividend_yield: 0.01,
                volatility: 0.25,
                time_to_expiry: 0.75,
                option_type: put
            })?
        );
        assert_eq!(result.vol, 0.25);
        assert_eq!(
            result.greeks,
            bs_greeks(
                &OptionMarketParams {
                    spot: 100.0,
                    strike: 105.0,
                    rate: 0.03,
                    volatility: 0.25,
                    time_to_expiry: 0.75,
                    dividend_yield: 0.01,
                    option_type: put
                },
                DEFAULT_THETA_DAYS_PER_YEAR
            )?
            .map(OptionGreeks::BlackScholes)
        );
        Ok(())
    }

    #[test]
    fn singular_result_wire_requires_explicit_null_greeks() {
        let valid = r#"{"price":0.0,"vol":0.0,"greeks":null}"#;
        assert!(
            serde_json::from_str::<OptionCalculationResult>(valid)
                .unwrap()
                .greeks
                .is_none()
        );
        assert!(
            serde_json::from_str::<OptionCalculationResult>(r#"{"price":0.0,"vol":0.0}"#).is_err()
        );
    }

    #[test]
    fn implied_vol_solve_inverts_each_model() -> Result<()> {
        let models = [
            black_scholes(),
            OptionModel::Black76 {
                forward: 0.04,
                strike: 0.035,
                expiry: 2.0,
                is_call: true,
            },
            OptionModel::Bachelier {
                forward: -0.002,
                strike: 0.001,
                expiry: 1.5,
                is_call: true,
            },
        ];
        for (model, vol) in models.into_iter().zip([0.25, 0.3, 0.006]) {
            let priced = option_calculation(&OptionCalculation {
                model,
                solve: OptionSolve::Price { vol },
            })?;
            let solved = option_calculation(&OptionCalculation {
                model,
                solve: OptionSolve::ImpliedVol {
                    price: priced.price,
                    controls: IvControls::new(5.0, 1e-14, 100, 0.0, 1e-9)?,
                },
            })?;
            assert!((solved.vol - vol).abs() < 1e-7, "{model:?}");
            assert_eq!(solved.price, priced.price);
        }
        Ok(())
    }

    #[test]
    fn wire_form_is_tagged_and_strict() -> Result<()> {
        let json = r#"{"model":{"kind":"black76","forward":100.0,"strike":100.0,"expiry":1.0,"is_call":true},"solve":{"kind":"price","vol":0.2}}"#;
        let request: OptionCalculation = serde_json::from_str(json)
            .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
        assert_eq!(serde_json::to_string(&request).ok().as_deref(), Some(json));
        let unknown = json.replace(r#""expiry":1.0"#, r#""df":0.98,"expiry":1.0"#);
        assert!(serde_json::from_str::<OptionCalculation>(&unknown).is_err());
        let result = option_calculation(&request)?;
        let wire = serde_json::to_value(result)
            .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
        assert_eq!(wire["greeks"]["kind"], "forward");
        Ok(())
    }

    #[test]
    fn invalid_terms_are_rejected_by_the_kernel() {
        let mut model = black_scholes();
        if let OptionModel::BlackScholes {
            theta_days_per_year,
            ..
        } = &mut model
        {
            *theta_days_per_year = Some(0.0);
        }
        assert!(
            option_calculation(&OptionCalculation {
                model,
                solve: OptionSolve::Price { vol: 0.25 },
            })
            .is_err()
        );
    }
}
