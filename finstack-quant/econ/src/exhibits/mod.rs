//! Publication data for host renderers. Text stays plain and unescaped.
//!
//! Model adapters map each stored result onto labelled axes. The layout step
//! applies selectors, checks units and categories, and computes display ranges.
//! Hosts own drawing, formatting and escaping.

mod adapters;
mod diagnostics;
mod forecasts;
mod layout;
mod models;
mod paths;
mod types;
pub use layout::exhibit;
pub use types::*;
