//! Panel binary likelihoods and finite-state rational attention models.

mod attention;
mod estimation;

pub use attention::{
    AttentionEnvironment, AttentionFit, AttentionLogitFit, AttentionLogitSpec, AttentionPolicy,
    AttentionSpec, attention, attention_logit,
};
pub use estimation::{PanelChoiceFit, PanelChoiceModel, PanelChoiceSpec, PanelLink, panel_choice};
