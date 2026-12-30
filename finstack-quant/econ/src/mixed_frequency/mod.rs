//! Exact mixed-frequency measurements, conditional monthly draws and nowcasting.
//!
//! Use the fixed-parameter model to isolate measurement uncertainty, or a
//! Minnesota prior to update monthly dynamics alongside latent rows.

mod model;
mod simulation;
mod types;

pub use model::mixed_var;
pub use types::{
    MixedNowcast, MixedTarget, MixedVarDraw, MixedVarFit, MixedVarParameters, MixedVarSpec,
};
