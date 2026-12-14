//! Metric registry for financial statement definitions.
//!
//! The registry allows you to define reusable financial metrics that can be
//! shared across models. Metrics are organized into namespaces (e.g., `fin`)
//! and referenced using qualified identifiers (e.g., `fin.net_debt`).
//!
//! # Namespace Behavior
//!
//! ## Qualified References
//!
//! Metrics are stored with fully-qualified IDs like `"fin.net_debt"`.
//! In formulas, reference them using the qualified form:
//!
//! ```no_run
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::registry::Registry;
//!
//! # fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
//! # let mut model: ModelBuilder = unimplemented!("build a ModelBuilder");
//! let registry = Registry::with_builtins()?;
//! model.add_metric_from_registry("fin.net_debt", &registry)?;
//! model.compute("net_debt_share", "fin.net_debt / total_debt")?;
//! # Ok(())
//! # }
//! ```
//!
//! ## Namespace Resolution
//!
//! When a metric formula references another identifier:
//! 1. Check if it exists as a qualified metric ID (e.g., `fin.net_debt`)
//! 2. Check if it exists as a node ID in the model
//! 3. If neither, report an unknown identifier error
//!
//! ## Shadowing Warning
//!
//! **User-defined nodes can shadow registry metrics if they use the same qualified ID.**
//!
//! For example:
//! - Registry defines `fin.net_debt`
//! - User creates a node with `node_id = "fin.net_debt"`
//! - The user node will shadow the registry metric
//!
//! ### Best Practices
//!
//! 1. **Use custom namespaces** for your metrics (e.g., `"custom.my_metric"`)
//! 2. **Don't create nodes** with IDs that match `namespace.metric_id` patterns
//! 3. **Prefix user nodes** with clear identifiers (e.g., `"model_revenue"` not `"revenue"`)
//! 4. **Document dependencies** when mixing registry and custom metrics
//!
//! # Example: Safe Custom Metric Definition
//!
//! ```no_run
//! use finstack_quant_core::dates::PeriodId;
//! use finstack_quant_statements::builder::ModelBuilder;
//! use finstack_quant_statements::types::AmountOrScalar;
//!
//! # fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
//! # let mut model: ModelBuilder = unimplemented!("build a ModelBuilder");
//! // Offer the standard metrics under the "fin" namespace
//! model.add_available_metrics(&finstack_quant_statements::registry::Registry::with_builtins()?);
//!
//! // Define custom metrics under "custom" namespace (no collision)
//! # let values: &[(PeriodId, AmountOrScalar)] = &[];
//! model.value("total_debt", values);
//! model.value("cash", values);
//! model.compute("custom.net_debt_share", "fin.net_debt / total_debt")?;
//! //                                       ^^^^^^^^^^^^   ^^^^^^^^^^
//! //                                       registry metric  user node
//! # Ok(())
//! # }
//! ```
//!
//! # See Also
//!
//! - [`crate::registry::Registry`] - Main registry type
//! - [`ModelBuilder::add_available_metrics`](crate::builder::ModelBuilder::add_available_metrics)
//! - [`Taxonomy`](crate::taxonomy::Taxonomy), the standard items the `fin.*` metrics read
//! - Metric files in `finstack-quant/statements/data/metrics/`

pub(crate) mod builtins;
pub(crate) mod dynamic;
pub(crate) mod schema;
pub(crate) mod validation;

pub use dynamic::{Registry, StoredMetric};
pub use schema::{MetricDefinition, MetricRegistry, UnitType};
