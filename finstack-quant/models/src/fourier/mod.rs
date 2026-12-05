//! Fourier pricing engines.

pub mod cos;
mod errors;
mod law;

pub(crate) use errors::{invalid_input, numerical};
