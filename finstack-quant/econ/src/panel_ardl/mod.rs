//! Dynamic heterogeneous panels in error correction form.
//!
//! Choose the restrictions in [`crate::PanelArdlMethod`] before interpreting a
//! long-run coefficient. [`crate::panel_ardl()`] fits unrestricted unit
//! equations even for pooled specifications to provide a common comparison
//! sample.

mod estimation;
mod profile;

pub use estimation::{
    PanelArdlFit, PanelArdlHausman, PanelArdlMethod, PanelArdlRow, PanelArdlSpec, PanelArdlTrend,
    PanelArdlUnit, panel_ardl,
};
