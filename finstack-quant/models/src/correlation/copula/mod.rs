//! Copula models for portfolio default correlation.
//!
//! [`Copula`](spec::Copula) evaluates the family and parameters chosen in a
//! [`CopulaSpec`](spec::CopulaSpec).
//!
//! # Supported Models
//!
//! - **Gaussian**: Standard one-factor Gaussian copula (market default)
//! - **Student-t**: Fat-tailed copula capturing tail dependence
//! - **Random Factor Loading (RFL)**: Stochastic correlation model
//! - **Two-factor Gaussian**: Sector-based correlation structure
//!
//! # Gaussian Model
//!
//! Latent variable for entity i, with asset correlation ρ, common factor
//! Z ~ N(0,1) and idiosyncratic factor εᵢ ~ N(0,1):
//! ```text
//! Aᵢ = √ρ · Z + √(1-ρ) · εᵢ
//! ```
//!
//! Default occurs when Aᵢ ≤ Φ⁻¹(PD), so given the systematic factor:
//! ```text
//! P(default | Z) = Φ((Φ⁻¹(PD) - √ρ · Z) / √(1-ρ))
//! ```
//!
//! Every valid correlation in `[0, 1]` is preserved exactly, including the
//! independence and comonotonic limits. Tail dependence is zero below perfect
//! correlation, and the correlation smile needs the base correlation framework.
//! The two-factor form splits the common variance between a global and a
//! sector shock.
//!
//! # References
//!
//! - Gaussian copula background: `docs/REFERENCES.md#li-2000-gaussian-copula`
//!
//! - Random recovery and random-factor-loading extensions: `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
//!
//! - Analytical CDO valuation context: `docs/REFERENCES.md#hull-white-2004-cdo`
//!

pub(crate) mod random_factor_loading;
pub(crate) mod spec;
pub(crate) mod student_t;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) use spec::{Copula, CopulaSpec};
