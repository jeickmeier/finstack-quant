//! Canonical instrument discriminators exposed through the schema namespace.

use crate::instruments::json_loader::INSTRUMENT_TYPES;

/// Return the tags accepted in the canonical `instrument.type` field, in registry order.
#[must_use]
pub fn instrument_types() -> &'static [&'static str] {
    INSTRUMENT_TYPES
}
