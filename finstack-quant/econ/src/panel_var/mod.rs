//! Dynamic panel VARs, heterogeneous predictive tests and recursive quantiles.
//!
//! [`crate::panel_var()`] pools dynamic slopes and tests conditional
//! exclusions. [`crate::panel_causality()`] fits separate bivariate equations
//! by entity. [`crate::quantile_var()`] operates on a single ordered time
//! series of vectors without panel keys.

mod causality;
mod design;
mod estimation;
mod quantiles;
mod types;

pub use causality::{PanelCausalityFit, PanelCausalitySpec, panel_causality};
pub use estimation::panel_var;
pub use quantiles::{QuantileVarFit, QuantileVarPath, QuantileVarSpec, quantile_var};
pub use types::{
    PanelVarCriterion, PanelVarData, PanelVarFit, PanelVarModel, PanelVarScore, PanelVarSpec,
    PanelVarTransform, PanelVarWald,
};
