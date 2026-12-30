//! Choose a covariance model by the source of variation.
//! [`crate::bekk()`] propagates shocks across a panel of innovations.
//! [`crate::garch_midas()`] separates a single return's fast dynamics
//! from slower drivers aligned by publication date. Both can filter at
//! fixed parameters or estimate them from the supplied history.

mod bekk;
mod midas;

pub use bekk::{BekkFit, BekkModel, BekkParameters, BekkSpec, bekk};
pub use midas::{GarchMidasFit, GarchMidasParameters, GarchMidasSpec, VarianceDriver, garch_midas};
