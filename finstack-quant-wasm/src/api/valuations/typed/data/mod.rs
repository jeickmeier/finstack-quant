//! Constructors and methods of the instrument data types.
//!
//! Instrument sub-specs (pool assets, tranches, penalties, PIK schedules,
//! index presets, ...) cross the boundary as plain objects typed by the
//! schema-generated TypeScript types. The Rust constructors and methods of
//! those types are bound here as free functions that take and return the
//! plain object: `PoolAsset::fixed_rate_bond` is
//! `valuations.instruments.poolAssetFixedRateBond`, and so on. Monetary
//! amounts, tenors and day counts are their serde shapes here
//! (`{ amount, currency }`, `"act_360"`), not WASM handles.

mod credit_presets;
mod envelope;
mod facility_terms;
mod merton_mc;
mod structured;

pub use credit_presets::*;
pub use envelope::*;
pub use facility_terms::*;
pub use merton_mc::*;
pub use structured::*;
