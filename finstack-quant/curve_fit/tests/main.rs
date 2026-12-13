//! Integration tests for this crate.
//!
//! Every `tests/*.rs` file is a module of this one target, so the crate
//! links once instead of once per file.

#[path = "calibration.rs"]
mod calibration;
#[path = "common.rs"]
mod common;
#[path = "constraint_spec.rs"]
mod constraint_spec;
#[path = "constraints.rs"]
mod constraints;
#[path = "contracts.rs"]
mod contracts;
#[path = "errors.rs"]
mod errors;
#[path = "fit.rs"]
mod fit;
#[path = "identifiability.rs"]
mod identifiability;
#[path = "joint.rs"]
mod joint;
#[path = "knots.rs"]
mod knots;
#[path = "reference.rs"]
mod reference;
#[path = "robust.rs"]
mod robust;
#[path = "serving.rs"]
mod serving;
#[path = "spec.rs"]
mod spec;
