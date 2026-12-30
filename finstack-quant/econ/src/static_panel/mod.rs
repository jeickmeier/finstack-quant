//! Static panel transformations, variance components and specification tests.
//! See the static-panel reference record for conventions and comparisons.
//!
//! Use [`crate::static_panel()`] to fit a specified transformation.
//! [`crate::panel_test()`] starts from the original observations and
//! reconstructs the restricted and auxiliary regressions required by each
//! diagnostic.

mod absorption;
mod diagnostics;
mod estimation;

pub use absorption::CategoricalAbsorption;
pub use diagnostics::{PanelDiagnostic, PanelTestFit, PanelTestSpec, panel_test};
pub use estimation::{
    StaticPanelData, StaticPanelFit, StaticPanelMethod, StaticPanelSpec, SwamyArora, static_panel,
};
