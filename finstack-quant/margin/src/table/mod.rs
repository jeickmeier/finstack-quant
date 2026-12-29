//! Long-format sensitivity rows and [`TableEnvelope`](finstack_quant_core::table::TableEnvelope) exports for the
//! regulatory sensitivity containers.
//!
//! [`FrtbSensitivities`](crate::regulatory::frtb::FrtbSensitivities) and
//! [`SimmSensitivities`](crate::types::SimmSensitivities) store their inputs as
//! many `HashMap<key tuple, f64>` buckets. Exporting one column per bucket would
//! give a different schema for every portfolio, so both export the same long
//! format instead: one [`SensitivityRow`] per populated bucket, with the
//! columns `risk_class`, `bucket`, `tenor`, `issuer`, `kind`, `amount`. FRTB
//! adds `curve_id` (for ordinary GIRR delta rows) and the default-risk (DRC)
//! columns `sector`, `seniority`, `maturity_years` and `pnl_adjustment`; SIMM
//! adds `expiry_tenor` for curvature rows.
//!
//! The encoding and its inverse live together: `to_rows` / `to_table` emit
//! the rows and `from_rows` reads them back, so a row set exported by one
//! container rebuilds an equivalent container.
//!
//! Rows are sorted by their key columns before the table is built, because
//! `HashMap` iteration order is not stable across runs; two exports of the
//! same container are therefore identical.
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_margin::regulatory::frtb::FrtbSensitivities;
//!
//! let mut sens = FrtbSensitivities::new(Currency::USD);
//! sens.add_girr_delta(Currency::USD, "USD-OIS", "5Y", 25_000.0)?;
//! sens.add_equity_curvature("ACME", 1, 70.0, -60.0)?;
//!
//! let rows = sens.to_rows()?;
//! let restored = FrtbSensitivities::from_rows(Currency::USD, &rows)?;
//! assert_eq!(restored, sens);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

mod results;
mod sensitivities;

pub use results::ExposureRow;
pub use sensitivities::SensitivityRow;
