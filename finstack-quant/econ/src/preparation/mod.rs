//! Labelled typed samples, vintage-specific preparation and inversion of dated paths.
//!
//! Select a release window before repairing levels. The aligned sample keeps
//! source indices through sorting and revision selection. Inversion uses
//! separate anchors per uninterrupted spell so that no difference spans a gap.

mod prepare;
mod repairs;
mod transforms;
mod types;
mod views;

pub use prepare::prepare_sample;
pub use transforms::restore_sample;
pub use types::*;
pub use views::prepared_table;
