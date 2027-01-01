//! Repurchase agreements priced from the cash-lender perspective.
//!
//! [`Repo`] supports fixed-term and overnight repurchase agreements. Its full
//! contractual schedule contains three classified entries on two
//! business-day-adjusted payment dates: a `Notional` outflow at the start, then
//! a `Notional` principal repayment and `Fixed` simple repo interest at
//! maturity. Valuation-date filtering may omit settled entries.
//! [`CollateralType::Special`] identifies special collateral without altering
//! the contractual `repo_rate`; the haircut determines required collateral
//! but does not change those cashflows or base PV.
//!
//! # Margining boundary
//!
//! [`Repo`] implements [`finstack_quant_margin::Marginable`] without OTC CSA
//! terms or a synthetic netting-set identifier. Variation-margin MTM delegates
//! to repo PV; SIMM sensitivities require an authorized agreement and repriced
//! sensitivities and otherwise return an error. Repo margin calls, cash-margin
//! interest, substitutions and collateral haircuts are not modelled.
//!
//! These parameters cover selected GMRA-style maintenance terms; they are not
//! a complete GMRA legal or lifecycle implementation. Open-repo notice,
//! termination and roll events, securities-income/manufactured payments,
//! failed-delivery and default/close-out remedies, rehypothecation and
//! reinvestment economics, and currency/funding basis beyond supplied market
//! data are outside this model.

mod marginable;
pub(crate) mod metrics;
mod types;

pub use types::{
    CollateralSpec, CollateralType, OvernightRepoParams, Repo, RepoBuilder, TermRepoParams,
};

// Builder is generated via derive on `Repo`.
