//! Sector accounts, backward-looking linear systems and finite-state decisions.
//! Use supplier rows and purchaser columns for industry flows. The
//! simultaneous linear model, CES network and Bellman operator each
//! use a separate state or price convention.

pub(crate) mod accounts;
pub(crate) mod balance;
pub(crate) mod bellman;
mod ces;
pub(crate) mod equilibrium;
pub(crate) mod footprint;
pub(crate) mod incidence;
pub(crate) mod input_output;
pub(crate) mod io_reader;
pub(crate) mod providers;
pub(crate) mod regional;
pub(crate) mod sparse_io;
pub(crate) mod structural;
pub(crate) mod value_chain;
