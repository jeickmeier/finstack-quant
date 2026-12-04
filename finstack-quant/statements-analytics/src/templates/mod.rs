//! Financial statement modeling templates.
//!
//! Each template lives in its own subdirectory. To add a new template, create a
//! directory under `templates/` with a `mod.rs` and register it here. Templates
//! are free functions that take and return a
//! [`ModelBuilder`](finstack_quant_statements::builder::ModelBuilder).
//!
//! - [`crate::templates::roll_forward`] — beginning + changes = ending balance pattern
//! - [`crate::templates::working_capital`] — DSO / DIO / DPO working-capital and ΔNWC schedule
//! - [`crate::templates::cash_tax`] — IRC §163(j) interest-limitation and NOL cash-tax schedule
//! - [`crate::templates::real_estate`] — NOI/NCF/rent-roll/property operating statement builders
//! - [`crate::templates::vintage`] — cohort/vintage buildup via convolution
//!
//! For property modeling, [`crate::templates::real_estate`] provides the richest public surface:
//! rent-roll, NOI, EGI, management-fee, and NCF builders that generate
//! statement nodes using consistent naming conventions.
//!
//! # Build-time vs Runtime
//!
//! These templates are **build-time** helpers that extend
//! [`ModelBuilder`](finstack_quant_statements::builder::ModelBuilder)
//! to create properly connected node structures. For **runtime validation** of these
//! structures after evaluation, see [`crate::extensions::CorkscrewExtension`].
//!
//! | Template | Build-time | Runtime Validation |
//! |----------|------------|-------------------|
//! | Roll-forward | [`crate::templates::roll_forward::add_roll_forward`] | [`crate::extensions::CorkscrewExtension`] |
//! | Working capital | [`crate::templates::working_capital::add_working_capital_schedule`] | [`crate::analysis::WorkingCapitalConsistency`] |
//! | Leveraged cash tax | [`crate::templates::cash_tax::add_leveraged_tax_schedule`] | [`crate::extensions::CorkscrewExtension`] |
//! | Vintage | [`crate::templates::vintage::add_vintage_buildup`] | N/A |
//! | Real estate | [`crate::templates::real_estate::add_property_operating_statement`] | Model-specific |
//!
//! ## Conventions
//!
//! - Template helpers mutate the model graph at build time; they do not add
//!   bespoke runtime behavior.
//! - Real-estate template amounts are expressed per model period, not annualized,
//!   unless a specific struct field states otherwise.
//! - Generated node ids are intended to be stable and report-friendly, so callers
//!   should pass explicit node names when integrating with reporting layers.
//! - Roll-forward `{name}` pairs with corkscrew as `node_id = "{name}_end"`,
//!   `beginning_balance_node = "{name}_beg"`, `changes = increases`,
//!   `decreases = disposals`. Decrease nodes stay positive; corkscrew subtracts
//!   them (`expected = beginning + Σ changes − Σ decreases`).
//! - Vintage `decay_curve[k]` is indexed in **model periods**, not calendar
//!   years. On a quarterly model, `k = 1` is the next quarter.
//!
//! # Example
//!
//! ```
//! use finstack_quant_core::dates::PeriodId;
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::types::AmountOrScalar;
//! use finstack_quant_statements_analytics::templates::roll_forward::add_roll_forward;
//!
//! # fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
//! # let q1 = PeriodId::quarter(2025, 1)?;
//! # let values: &[(PeriodId, AmountOrScalar)] = &[(q1, AmountOrScalar::scalar(10.0))];
//! let mut builder = {
//!     let mut model_builder = ModelBuilder::new("demo");
//!     model_builder.periods("2025Q1..2025Q4", None)?;
//!     model_builder.value("additions", values);
//!     model_builder.value("disposals", values);
//!     model_builder
//! };
//! add_roll_forward(&mut builder, "inventory", &["additions"], &["disposals"], 0.0);
//! let model = builder.build()?;
//! # let _ = model;
//! # Ok(())
//! # }
//! ```

pub mod cash_tax;
pub mod real_estate;
pub mod roll_forward;
pub mod vintage;
pub mod working_capital;

mod format;

pub(crate) use format::fmt_f64;
