//! Convertible bond instruments with embedded equity conversion features.
//!
//! Convertible bonds combine fixed income and equity characteristics,
//! providing bondholders the option to convert into common stock at
//! predetermined conversion ratios. Pricing requires hybrid models
//! accounting for both credit and equity risks.
//!
//! # Structure
//!
//! - **Bond component**: Fixed coupons, principal, credit spread
//! - **Conversion option**: Right to convert to equity at conversion price
//! - **Call provision**: Issuer can redeem subject to the holder's conversion rights
//! - **Put provision**: Holder can put back to issuer
//!
//! # Conversion Mechanics
//!
//! - **Conversion ratio**: Shares received per bond unit
//! - **Conversion price**: Effective stock price = Par / Conversion ratio
//! - **Conversion value**: Stock price × Conversion ratio
//! - **Conversion premium**: (Bond price - Conversion value) / Conversion value
//!
//! # Pricing Models
//!
//! Both registered models use a one-factor CRR equity lattice. Conversion
//! replaces principal with shares but retains earned coupons as cash.
//!
//! - `tree` (default): issuer default wipes out the stock and pays fractional
//!   recovery of outstanding principal. Only this model with issuer credit
//!   supports `jump_to_default`.
//! - `tsiveriotis_fernandes`: discount cash at the risk-free rate plus
//!   `hazard * (1 - recovery)` and the equity component at the risk-free
//!   rate. No default event or separate recovery payment.
//!
//! Under either selection, `oas` solves for the whole constant spread on
//! cash, not an increment to the hazard-derived spread.
//!
//! # Key Features
//!
//! - **Credit quality**: Optional issuer hazard curve and explicit recovery
//! - **Anti-dilution**: Adjustments for stock splits, dividends
//! - **Soft call**: Single-observation spot triggers (`observation_days == 1`
//!   and `required_days_above == 1`) are admitted deterministically; unresolved
//!   rolling-count history fails model admission (Rec 02 §5)
//! - **Make-whole**: Additional compensation if called early
//!
//! # References
//!
//! - Tsiveriotis, K., & Fernandes, C. (1998). "Valuing Convertible Bonds with
//!   Credit Risk." *Journal of Fixed Income*, 8(2), 95-102. `docs/REFERENCES.md#tsiveriotis-fernandes-1998`
//!
//! - Ayache, E., Forsyth, P. A., & Vetzal, K. R. (2003). "Valuation of
//!   Convertible Bonds with Credit Risk." *Journal of Derivatives*, 11(1), 9-29. `docs/REFERENCES.md#ayache-forsyth-vetzal-2003`
//!
//! # See Also
//!
//! - [`ConvertibleBond`] for instrument struct
//! - `ConversionSpec` for conversion terms
//! - `AntiDilutionPolicy` for adjustment policies

mod market_inputs;
pub(crate) mod metrics;
pub(crate) mod pricing;
pub(crate) mod spec;
mod types;

pub use types::{
    ConvertibleBond, ConvertibleBondBuilder, ConvertibleGreeks, ConvertibleSettlement,
};

pub use metrics::cs01::{HazardSpreadControls, implied_hazard_spread};
pub use metrics::implied_vol::{IvControls, crr_domain_lower_bound, implied_vol_with_controls};
pub use pricing::engine::{
    ConvertibleModel, DEFAULT_CONVERTIBLE_TREE_STEPS, calculate_accrued_interest,
    calculate_accrued_interest_with_ex_dates, calculate_convertible_greeks, calculate_parity,
    price_convertible_bond, settlement_date,
};
pub use pricing::spot_ladder::{
    ConvertibleRegime, ConvertibleSpotLadder, ConvertibleSpotRow, convertible_spot_ladder,
};
