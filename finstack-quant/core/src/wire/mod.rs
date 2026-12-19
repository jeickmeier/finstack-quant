//! Canonical serde representations whose domain storage cannot describe its
//! JSON contract directly to `schemars`.

mod bounded_f64;
mod codec;
mod counts_wire;
mod date_wire;
mod decimal_wire;
mod fields;
mod non_finite;
mod seed_wire;
#[cfg(test)]
mod tests;

pub use bounded_f64::{
    ClosedUnitIntervalF64Wire, CorrelationWire, NonNegativeF64Wire, OpenUnitIntervalF64Wire,
    PercentageQuantityWire, PositiveF64Wire, TailConfidenceF64Wire, deserialize_correlation,
    deserialize_open_unit_interval_f64, deserialize_positive_f64, deserialize_tail_confidence_f64,
    serialize_correlation, serialize_open_unit_interval_f64, serialize_positive_f64,
    serialize_tail_confidence_f64,
};
pub use codec::{
    SchemaVersion, default_true, merge_json, parse_json, serde_label, serde_parse,
    serde_parse_with_context, serde_tag, stub_short_front,
};
pub(crate) use codec::{
    serde_parse_ascii_lowercase, serde_parse_ascii_lowercase_with_context, write_serde_label,
};
pub use counts_wire::{count, counts, signed_count};
pub use date_wire::DateWire;
pub use decimal_wire::{DecimalWire, decimal, optional_decimal};
pub(crate) use non_finite::nullable_non_finite_f64_seq;
pub use non_finite::{
    FiniteOrNanWire, NanSentinel, NonFiniteF64Wire, NonFiniteFields, NonFiniteSentinel,
    non_finite_f64, non_finite_f64_seq,
};
pub use seed_wire::{SeedWire, optional_seed, seed};
