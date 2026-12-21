//! Portfolio-level margin aggregation.
//!
//! This module provides netting set management and portfolio-wide margin
//! aggregation, building on the instrument-level margin calculations from
//! the valuations crate.
//!
//! # Overview
//!
//! Margin requirements are typically aggregated at the netting set level,
//! where instruments under the same CSA or CCP can offset each other.
//! This module provides:
//!
//! - **Netting Set Management**: Grouping positions by CSA/CCP
//! - **Portfolio Margin Aggregation**: Combining sensitivities across positions
//! - **Margin Reporting**: Summary views of margin requirements
//!
//! # Conventions
//!
//! - Initial margin is calculated per netting set and then aggregated into the
//!   portfolio base currency.
//! - Variation margin uses netted mark-to-market values, FX-converted into the
//!   base currency when positions are not already denominated in that currency.
//! - Positions that fail sensitivity or mark-to-market extraction are tracked as
//!   degraded outputs rather than silently dropped.
//!
//! # References
//!
//! - `docs/REFERENCES.md#isda-simm`
//!
//! # Usage
//!
//! ```rust
//! # use finstack_quant_core::{currency::Currency, config::FinstackConfig};
//! # use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
//! # use finstack_quant_valuations::instruments::equity::spot::Equity;
//! # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
//! # use time::macros::date;
//! # use std::sync::Arc;
//! # fn main() -> Result<(),Box<dyn std::error::Error>> {
//! let as_of = date!(2025-11-20);
//! let equity = Equity::new("ABC","ABC",Currency::USD, "USD").with_spot_id("ABC");
//! let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
//! let portfolio = Portfolio::builder("desk").as_of(as_of)
//!     .base_currency(Currency::USD).entity(Entity::new("fund"))
//!     .position(lot).build()?;
//! # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
//! #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
//! let market = MarketContext::new().insert(usd)?.insert_price("ABC",MarketScalar::unitless(100.)?);
//! use finstack_quant_portfolio::margin::portfolio_margin;
//! // An outright cash equity lot has no derivatives margin agreement.
//! let margins = portfolio_margin(&portfolio,&market,as_of,&Default::default())?;
//! assert_eq!(margins.total_positions,0);
//! assert_eq!(margins.positions_without_margin,1);
//! assert_eq!(margins.total_initial_margin.amount(),0.);
//! assert_eq!(margins.total_variation_margin.amount(),0.);
//! # Ok(())
//! # }
//! ```

mod aggregator;
mod csr_quotes;
mod exposure;
mod frtb;
mod girr_quotes;
mod netting_set;
mod regulatory_quotes;
mod results;
mod wire;

pub use aggregator::portfolio_margin;
pub use csr_quotes::{
    CsrQuoteClassification, CsrQuoteDelta, CsrQuoteRisk, CsrQuoteSource, csr_quote_delta,
};
pub use girr_quotes::{
    GirrQuoteDelta, GirrQuoteRisk, GirrQuoteSource, GirrQuoteTarget, girr_quote_delta,
};
pub use regulatory_quotes::RegulatoryQuoteReprice;
pub use results::{NettingSetMargin, PortfolioMarginResult};

pub use frtb::{
    FrtbUnmappedPosition, OrdinaryDeltaStatus, PortfolioFrtbConfig,
    PortfolioFrtbSensitivitiesResult, portfolio_frtb_sensitivities,
};

pub use exposure::{
    ExposureCashVm, ExposureFactor, ExposurePathSpec, ExposureSimulationConfig,
    instrument_exposure_profile, portfolio_exposure_profile,
};
