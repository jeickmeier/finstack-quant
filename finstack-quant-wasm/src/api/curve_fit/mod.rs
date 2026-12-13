//! WASM bindings for penalized additive curve fits.
//!
//! A model spec crosses the boundary as the plain object its serde contract
//! describes, typed by the generated `curve_fit` TypeScript declarations.
//! Every check runs in `finstack-quant-curve_fit`.

mod spec;

pub use spec::*;
