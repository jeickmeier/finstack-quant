//! Multiplicative seasonal regression models with ARIMA disturbances.
mod difference;
mod estimate;
mod filter;
mod search;
mod types;
pub(crate) use estimate::{multiply, pacf};
pub use search::sarima;
pub use types::{
    SarimaCandidate, SarimaCriterion, SarimaDifferencing, SarimaFit, SarimaFixed, SarimaMethod,
    SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm,
};
