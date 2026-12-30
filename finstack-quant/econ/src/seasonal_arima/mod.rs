//! Multiplicative seasonal regression models with ARIMA disturbances.
//!
//! Use [`crate::sarima()`] to hold orders fixed or compare candidates with
//! common differencing. The estimated regression lives in levels while the
//! stationary recursion operates on differenced regression residuals.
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
