//! Fluent builder API for financial models.

mod coverage;
mod mapped;
mod mixed;
mod model_builder;
mod nodes;
mod resolve;
#[cfg(test)]
mod tests;
mod validation;

pub use mixed::MixedNodeBuilder;
pub use model_builder::{ModelBuilder, ObservationUnits};
pub(crate) use validation::validate_node_id;
