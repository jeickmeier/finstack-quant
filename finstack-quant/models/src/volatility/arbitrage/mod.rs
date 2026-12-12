//! Volatility surface arbitrage detection framework.
//!
//! Provides model-free arbitrage detection for any
//! [`VolSurface`](finstack_quant_core::market_data::surfaces::VolSurface) regardless of how
//! it was constructed (market quotes, SABR, SVI, etc.).
//!
//! # Architecture
//!
//! - **Types**: violation taxonomy ([`ArbitrageType`], [`ViolationLocation`]),
//!   coverage verdict ([`ArbitrageStatus`]) and report ([`ArbitrageViolation`],
//!   [`ArbitrageReport`])
//! - [`check_surface`] validates inputs and runs the selected checks on one surface.
//!
//! # Usage
//!
//! ```rust
//! use finstack_quant_core::market_data::surfaces::{
//!     VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
//! };
//! use finstack_quant_models::volatility::arbitrage::{check_surface, ArbitrageCheckConfig};
//!
//! let surface = VolSurface::builder("TEST")
//!     .expiries(&[0.5, 1.0, 2.0])
//!     .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
//!     .secondary_axis(VolSurfaceAxis::Strike)
//!     .quote_type(VolQuoteType::BlackLognormal)
//!     .interpolation_mode(VolInterpolationMode::Vol)
//!     .row(&[0.30, 0.25, 0.20, 0.22, 0.28])
//!     .row(&[0.28, 0.24, 0.19, 0.21, 0.26])
//!     .row(&[0.26, 0.22, 0.18, 0.20, 0.24])
//!     .build()
//!     .expect("surface should build");
//!
//! let report = check_surface(&surface, &ArbitrageCheckConfig {
//!     forward_prices: Some(vec![100.0; 3]),
//!     ..Default::default()
//! })?;
//!
//! if report.status == finstack_quant_models::volatility::arbitrage::ArbitrageStatus::Passed {
//!     println!("All selected probes passed");
//! } else {
//!     for v in &report.violations {
//!         println!("{}", v.description);
//!     }
//! }
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

mod checks;
mod engine;
mod surface_acceptance;
#[cfg(test)]
mod tests;
mod types;

pub use checks::CalendarProbeScope;
pub use engine::{ArbitrageCheckConfig, DEFAULT_ARBITRAGE_TOLERANCE, check_surface};
pub use types::{
    ArbitrageReport, ArbitrageStatus, ArbitrageType, ArbitrageViolation, CheckCoverage,
    ViolationLocation,
};
