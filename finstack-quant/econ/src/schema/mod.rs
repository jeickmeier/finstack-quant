//! Published econometric specifications, results and examples.

mod adoption;
pub(crate) mod causal;
mod choice;
mod comparisons;
pub(crate) mod credit;
mod custom;
mod diagnostics;
pub(crate) mod evaluation;
pub(crate) mod finance;
pub(crate) mod forecast;
mod instruments;
mod limited;
mod macro_econ;
mod model_search;
mod moments;
mod panel_ardl;
mod panel_choice;
mod panel_errors;
mod resistant;
mod sandwich;
mod smooth;
mod static_panel;
mod system_gmm;
mod systems;

mod registry;
pub(crate) mod regression;
pub(crate) mod series;

pub use registry::ARTIFACTS;
