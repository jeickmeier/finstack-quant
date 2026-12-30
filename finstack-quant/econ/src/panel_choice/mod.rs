//! Panel binary likelihoods and finite-state rational attention models.
//!
//! The binary panel models group decisions by entity. The attention
//! models instead group state-conditional choices by menu and prior and
//! make information costs explicit in the decision problem.

mod attention;
mod estimation;

pub use attention::{
    AttentionEnvironment, AttentionFit, AttentionLogitFit, AttentionLogitSpec, AttentionPolicy,
    AttentionSpec, attention, attention_logit,
};
pub use estimation::{PanelChoiceFit, PanelChoiceModel, PanelChoiceSpec, PanelLink, panel_choice};
