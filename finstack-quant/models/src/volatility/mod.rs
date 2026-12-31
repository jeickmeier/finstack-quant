//! Volatility models and Black-Scholes pricing helpers.
//!
//! This module provides stochastic volatility models, local volatility surfaces,
//! and fundamental Black-Scholes building blocks used throughout the pricing
//! framework.
//!
//! # Features
//!
//! - **Black-Scholes Helpers**: d₁, d₂, N(x) for option pricing
//! - **SABR Model**: Stochastic alpha-beta-rho for smile calibration
//! - **Heston Model**: Stochastic volatility with mean reversion
//! - **Local Volatility**: Dupire local vol surface construction
//! - **Normal Model**: Bachelier pricing for negative rates
//! - **FX delta quotes**: ATM DNS / risk-reversal / butterfly conversion and
//!   smile evaluation (`get_fx_delta_vol`, `materialize_fx_delta_surface`)
//!
//! # Volatility Models
//!
//! | Model | Use Case | Calibration |
//! |-------|----------|-------------|
//! | Black-Scholes | Vanilla options | Single implied vol |
//! | SABR | Smile/skew fitting | α, β, ρ, ν to market quotes |
//! | Heston | Exotic path-dependent | κ, θ, σ, ρ, v₀ to surface |
//! | Local Vol | Barrier options | Dupire from call prices |
//! | Normal | Rate options | Bachelier vol |
//!
//! # SABR Model
//!
//! The SABR model captures volatility smile dynamics:
//!
//! ```text
//! dF = σ F^β dW₁
//! dσ = ν σ dW₂
//! ⟨dW₁, dW₂⟩ = ρ dt
//! ```
//!
//! where β controls backbone, ρ controls skew, ν controls smile wings.
//!
//! # Quick Example
//!
//! ```
//! use finstack_quant_models::closed_form::{bs_greeks, d1_d2};
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//!
//! let market = OptionMarketParams {
//!     spot: 100.0, strike: 105.0, rate: 0.05, volatility: 0.20,
//!     time_to_expiry: 0.5, dividend_yield: 0.02, option_type: OptionType::Call,
//! };
//! let (d1, d2) = d1_d2(market.spot, market.strike, market.rate,
//!     market.volatility, market.time_to_expiry, market.dividend_yield)?;
//! let greeks = bs_greeks(&market)?.expect("regular spot option");
//!
//! // Python math standardized moneyness and QuantLib BlackCalculator spot delta.
//! assert!((d1 + 0.16822186409746634).abs() < 1e-12);
//! assert!((d2 + 0.30964322033477587).abs() < 1e-12);
//! assert!((greeks.get_delta() - 0.42889391498526186).abs() < 1e-12);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! # Academic References
//!
//! - Black, F., & Scholes, M. (1973). "The Pricing of Options and Corporate Liabilities." `docs/REFERENCES.md#black-scholes-1973`
//! - Hagan, P. S., et al. (2002). "Managing Smile Risk." *Wilmott Magazine*. `docs/REFERENCES.md#hagan-2002-sabr`
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic Volatility." `docs/REFERENCES.md#heston-1993`
//! - Dupire, B. (1994). "Pricing with a Smile." *Risk Magazine*. `docs/REFERENCES.md#dupire-1994`
//!
//! # See Also
//!
//! - [`sabr::SabrParameters`] for SABR smile interpolation
//! - [`get_fx_delta_vol`] and [`materialize_fx_delta_surface`] for FX delta-quoted smile evaluation and grid materialization
//! - [`crate::closed_form`] for analytical formulas

pub mod arbitrage;
mod convert;
mod dupire;
mod fx;
pub mod heston;
pub mod local_vol;
mod local_vol_calibration;
mod premium_grid;
pub mod rough_heston;
pub mod sabr;
mod source;
pub mod svi;
/// Carr-Madan discrete variance replication for variance swaps.
pub mod variance_replication;

pub use convert::{VolatilityConvention, convert_atm_volatility};
pub use source::{
    VolBoundary, VolPoint, VolQuote, VolSource, get_cube_expiry_slice_vol,
    get_cube_expiry_slice_vol_clamped, get_cube_vol, get_cube_vol_clamped, get_surface_vol,
    get_surface_vol_clamped, materialize_cube_expiry_slice, materialize_cube_tenor_slice,
    measure_vol_surface_shift,
};

pub use fx::{
    FxDeltaPillarVols, FxDeltaQuote, delta_to_strike, get_fx_delta_pillar_vols, get_fx_delta_vol,
    materialize_fx_delta_surface, strike_to_delta,
};

use convert::same_number;
