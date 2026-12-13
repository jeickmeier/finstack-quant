//! WASM bindings for penalized additive curve fits.
//!
//! A model spec crosses the boundary as the plain object its serde contract
//! describes, typed by the generated `curve_fit` TypeScript declarations.
//! `fit` takes the typed table and returns the fitted model as a handle.
//! `FittedModel.publish` returns the published curve as a second handle,
//! which loads through the Rust strict loader and is queried without the
//! training data. Every check runs in `finstack-quant-curve_fit`.

mod fit;
mod publish;
mod spec;

pub use fit::*;
pub use publish::*;
pub use spec::*;
