//! SABR (Stochastic Alpha Beta Rho) volatility model implementation.
//!
//! The SABR model is widely used for pricing interest rate derivatives and FX options
//! with volatility smile. It provides closed-form approximations for implied volatility
//! that capture the smile and skew observed in market prices.
//!
//! # Accuracy Limitations
//!
//! The expansion uses the exact signed CEV distance for the short-time term and
//! the Hagan et al. (2002) geometric-midpoint time correction. Normal, Black,
//! and shifted Black are separate asymptotic quotes, not exact conversions of a
//! single premium. A finite quote is not a bound on approximation error, an
//! arbitrage guarantee, or a qualification of the underlying transition law.
//!
//! References:
//! - Hagan, P. S., et al. (2002). "Managing Smile Risk." *Wilmott Magazine*.
//! - Obloj, J. (2008). "Fine-tune your smile: Correction to Hagan et al." arXiv:0708.0998v2
//!
//! # Conventions
//!
//! | Parameter | Convention | Units |
//! |-----------|-----------|-------|
//! | Forward (F) | Underlying forward rate/price | Decimal for rates, price units for equity |
//! | Strike (K) | Same units as forward | Decimal for rates, price units for equity |
//! | Alpha (α) | Initial stochastic vol | F^(1−β) per square root year |
//! | Time (T) | Time to expiry | Years |
//! | Output | Implied volatility — explicit Black, shifted Black, or Normal (Bachelier) output | Decimal (0.20 = 20%) / absolute rate units |

mod calibration;
mod expansion;
mod parameters;
mod smile;
#[cfg(test)]
mod tests;

pub use calibration::calibrator::{
    SabrCalibrationOutcome, SabrCalibrationRequest, SabrCalibrator, SabrFitControls, SabrFitMode,
};
pub use parameters::SabrParameters;
pub use smile::{SabrRepair, SabrSmile};
