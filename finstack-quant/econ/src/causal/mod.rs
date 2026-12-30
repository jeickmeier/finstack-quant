//! Instrumental variables, linear moments, adoption effects and cutoff designs.
//!
//! For scalar treatment, IV and Anderson–Rubin share a reduced form.
//! Linear GMM accepts a complete moment design. Adoption and cutoff designs
//! instead identify effects through comparisons in time or around a score.

pub(crate) mod did;
pub(crate) mod gmm;
pub(crate) mod iv;
pub(crate) mod rd;
