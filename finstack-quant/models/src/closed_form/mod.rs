//! Closed-form and semi-analytical pricing formulas with academic citations.
//!
//! This module provides closed-form and semi-analytical pricing formulas for
//! options and derivatives. These implementations serve dual purposes:
//! 1. **Production pricing** when analytical methods are appropriate
//! 2. **Validation** of Monte Carlo and numerical implementations
//!
//! All formulas are implemented with academic citations to ensure correctness
//! and traceability to authoritative sources.
//!
//! # Supported Models
//!
//! ## Black-Scholes-Merton Framework
//!
//! - **Vanilla options**: European calls and puts with dividends
//! - **Greeks**: Delta, gamma, vega, theta, rho with analytical formulas
//! - **Base model**: Black & Scholes (1973), Merton (1973)
//!
//! ## Path-Dependent Options
//!
//! - **Asian options**: Discrete geometric averaging and a two-moment lognormal approximation for arithmetic averaging
//! - **Barrier options**: Continuous monitoring (Reiner & Rubinstein 1991)
//! - **Lookback options**: Fixed and floating strike (Conze & Viswanathan 1991)
//!
//! ## Multi-Asset and Stochastic Volatility
//!
//! - **Quanto options**: Cross-currency adjustments (Garman & Kohlhagen 1983)
//! - **Heston model**: Stochastic volatility via Fourier transform (Heston 1993, Carr & Madan 1999)
//!
//! # Academic References
//!
//! ## Foundational Papers
//!
//! - Black, F., & Scholes, M. (1973). "The Pricing of Options and Corporate Liabilities."
//!   *Journal of Political Economy*, 81(3), 637-654. `docs/REFERENCES.md#black-scholes-1973`
//! - Merton, R. C. (1973). "Theory of Rational Option Pricing."
//!   *Bell Journal of Economics and Management Science*, 4(1), 141-183. `docs/REFERENCES.md#merton-1973`
//!
//! ## Asian Options
//!
//! - Kemna, A. G. Z., & Vorst, A. C. F. (1990). "A Pricing Method for Options Based on
//!   Average Asset Values." *Journal of Banking & Finance*, 14(1), 113-129. `docs/REFERENCES.md#kemna-vorst-1990`
//! - Turnbull, S. M., & Wakeman, L. M. (1991). "A Quick Algorithm for Pricing European
//!   Average Options." *Journal of Financial and Quantitative Analysis*, 26(3), 377-389.
//!
//! ## Barrier Options
//!
//! - Reiner, E., & Rubinstein, M. (1991). "Breaking Down the Barriers."
//!   *Risk Magazine*, 4(8), 28-35. `docs/REFERENCES.md#reiner-rubinstein-1991`
//! - Merton, R. C. (1973). "Theory of Rational Option Pricing."
//!   (Also covers barrier option fundamentals) `docs/REFERENCES.md#merton-1973`
//!
//! ## Lookback Options
//!
//! - Conze, A., & Viswanathan (1991). "Path Dependent Options: The Case of Lookback Options."
//!   *Journal of Finance*, 46(5), 1893-1907. `docs/REFERENCES.md#conze-viswanathan-1991`
//! - Goldman, M. B., Sosin, H. B., & Gatto, M. A. (1979). "Path Dependent Options:
//!   Buy at the Low, Sell at the High." *Journal of Finance*, 34(5), 1111-1127. `docs/REFERENCES.md#goldman-sosin-gatto-1979`
//! - Haug, E. G. (2007). *The Complete Guide to Option Pricing Formulas* (2nd ed.).
//!   McGraw-Hill. Chapter 4. `docs/REFERENCES.md#haug-2007-option-formulas`
//!
//! ## Quanto Options
//!
//! - Garman, M. B., & Kohlhagen, S. W. (1983). "Foreign Currency Option Values."
//!   *Journal of International Money and Finance*, 2(3), 231-237. `docs/REFERENCES.md#garman-kohlhagen-1983`
//! - Derman, E., Karasinski, P., & Wecker, J. (1990). "Understanding Guaranteed
//!   Exchange-Rate Contracts in Foreign Stock Investments." Goldman Sachs Quantitative
//!   Strategies Research Notes.
//! - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models - Theory and Practice*
//!   (2nd ed.). Springer. Section 13.16. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
//!
//! ## Stochastic Volatility (Heston)
//!
//! - Heston, S. L. (1993). "A Closed-Form Solution for Options with Stochastic Volatility
//!   with Applications to Bond and Currency Options." *Review of Financial Studies*, 6(2), 327-343. `docs/REFERENCES.md#heston-1993`
//! - Carr, P., & Madan, D. (1999). "Option Valuation Using the Fast Fourier Transform."
//!   *Journal of Computational Finance*, 2(4), 61-73. `docs/REFERENCES.md#carr-madan-1999-fft`
//! - Albrecher, H., Mayer, P., Schoutens, W., & Tistaert, J. (2007). "The Little Heston Trap."
//!   *Wilmott Magazine*, January, 83-92. `docs/REFERENCES.md#albrecher-2007-little-heston-trap`
//! - Lord, R., & Kahl, C. (2010). "Complex Logarithms in Heston-Like Models."
//!   *Mathematical Finance*, 20(4), 671-694.
//!
//! # Implementation Notes
//!
//! - Rate and dividend-yield inputs use continuous compounding. Asian pricing takes
//!   projected forwards and a separate payment discount factor.
//! - Greeks are computed analytically from first principles
//! - Numerical stability is prioritized (avoiding division by zero, handling edge cases)
//! - Edge cases (zero time, zero volatility) are handled explicitly
//!
//! # Examples
//!
//! ## Black-Scholes Greeks
//!
//! ```rust
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//! use finstack_quant_models::closed_form::bs_greeks;
//!
//! let market = OptionMarketParams {
//!     spot: 100.0,
//!     strike: 100.0,
//!     rate: 0.05,
//!     volatility: 0.20,
//!     time_to_expiry: 1.0,
//!     dividend_yield: 0.02,
//!     option_type: OptionType::Call,
//! };
//!
//! let greeks = bs_greeks(&market, 365.0)?.expect("regular domain");
//!
//! assert!((greeks.get_delta() - 0.5).abs() < 0.1);
//! assert!(greeks.get_gamma() > 0.0);
//! assert!(greeks.get_vega() > 0.0);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! ## Barrier Option
//!
//! ```
//! use finstack_quant_core::types::BarrierType;
//! use finstack_quant_models::closed_form::{barrier_price, BarrierParams};
//! use finstack_quant_models::types::OptionType;
//!
//! let spot = 100.0;
//! let strike = 100.0;
//! let barrier = 90.0;
//! let time = 1.0;
//! let rate = 0.05;
//! let div_yield = 0.02;
//! let vol = 0.20;
//!
//! let params = BarrierParams::new(spot, strike, barrier, time, rate, div_yield, vol);
//! let price = barrier_price(&params, BarrierType::DownAndOut, OptionType::Call);
//! assert!(price > 0.0);
//! ```
//!
//! # See Also
//!
//! - [`bs_price`] / [`bs_greeks`] for Black-Scholes pricing and Greeks (delta, gamma, vega, theta, rho)
//! - [`delta_hedge()`] for the dated ledger of a financed delta hedge
//! - [`asian_option_price`] for discrete averages with observed and projected fixings
//! - [`barrier_price`] for barrier option pricing
//! - [`fixed_strike_lookback_call`] / [`floating_strike_lookback_call`] for lookback option pricing
//! - [`quanto_option_price`] for quanto option pricing
//! - [`heston_price`] for stochastic volatility pricing
//! - [`black76_price`] / [`bachelier_price`] for checked Black-76 / Bachelier / shifted-Black
//!   prices and [`ForwardGreeks`]
//! - [`barrier_option_price`] / [`lookback_option_price`] for the string-selected exotic closed forms

mod asian;
mod bachelier;
mod barrier;
mod black;
mod calculation;
mod delta_hedge;
mod dispatch;
mod forward;
mod heston;
mod implied_vol;
mod lookback;
mod quanto;
#[cfg(test)]
mod tests;
mod vanilla;

pub use asian::{AsianPriceParams, AsianProjection, asian_option_price};
pub(crate) use bachelier::{
    bachelier_call, bachelier_delta_call, bachelier_delta_put, bachelier_gamma, bachelier_put,
    bachelier_vega,
};
pub use barrier::pricing::{
    BarrierParams, barrier_price, barrier_rebate, barrier_touch_probability,
    expired_barrier_payoff, validate_rebate_timing,
};
pub(crate) use black::{
    black_call, black_delta_call, black_delta_put, black_gamma, black_put, black_vega,
};
pub(crate) use black::{black_log_time_value, deterministic_log_moneyness};
pub use black::{d1_d2, d1_d2_black76};
pub(crate) use calculation::price_at;
pub use calculation::{
    OptionCalculation, OptionCalculationResult, OptionGreeks, OptionModel, OptionSolve,
    option_calculation,
};
pub use delta_hedge::{DeltaHedgeLedger, DeltaHedgeRow, delta_hedge};
pub use dispatch::{DEFAULT_LOOKBACK_STRIKE_TYPE, barrier_option_price, lookback_option_price};
pub use forward::{
    ForwardGreeks, bachelier_greeks, bachelier_price, black_shifted_greeks, black_shifted_price,
    black76_greeks, black76_price,
};
pub use heston::fourier_prices::heston_price;
pub use implied_vol::{IvControls, implied_vol};
pub use lookback::{
    fixed_strike_lookback_call, fixed_strike_lookback_put, floating_strike_lookback_call,
    floating_strike_lookback_put,
};
pub use quanto::quanto_option_price;
pub(crate) use vanilla::bs_price_unchecked;
pub use vanilla::{
    BsGreeks, DEFAULT_THETA_DAYS_PER_YEAR, bs_greeks, bs_greeks_many, bs_price, bs_price_many,
    checked_closed_form_value, vanilla_expiry_payoff, vanilla_expiry_payoff_curve,
};
