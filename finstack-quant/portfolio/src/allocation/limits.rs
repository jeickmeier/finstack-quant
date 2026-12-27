//! Byte-budget guards, bounded sequence decoders, and zero-allocation JSON
//! limit pre-pass for strategy allocation inputs and results.

use super::engine::{
    AllocationCovarianceProvenance, AllocationSampleProvenance, StrategyAllocation,
    StrategyAllocationInput,
};
use crate::error::{Error, Result};
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::linalg::QUADRATIC_BYTES_PER_AXIS;
use finstack_quant_core::wire::DateWire;
use serde::{Deserialize, Deserializer};

// All live matrix copies, including wire rows, retained/replayed source,
// Option-valued correlations, both principal blocks and factorization scratch.
const BYTES_PER_COVARIANCE_CELL: usize = 12 * size_of::<f64>();
// See Core's exact quadratic refinement. Also reserve space for model scores,
// exact quotas, allocation records and ordered indexes in every scheme.
const SLEEVE_BYTES: usize = 4096;

pub(super) fn check_bytes(bytes: usize) -> Result<()> {
    if bytes > MAX_WORKSPACE_BYTES {
        return Err(Error::contract_limit_exceeded(
            "allocation workspace bytes",
            bytes,
            MAX_WORKSPACE_BYTES,
        ));
    }
    Ok(())
}

pub(super) fn square_cells(n: usize) -> Result<usize> {
    n.checked_mul(n).ok_or_else(|| {
        Error::contract_limit_exceeded(
            "allocation square dimension",
            n,
            MAX_WORKSPACE_BYTES.isqrt(),
        )
    })
}

pub(super) fn covariance_bytes(rows: usize) -> Result<usize> {
    Ok(square_cells(rows)?
        .saturating_mul(BYTES_PER_COVARIANCE_CELL)
        .saturating_add(rows.saturating_mul(QUADRATIC_BYTES_PER_AXIS)))
}

// Bound each dimension while reading nested rows, before trusting size hints
// or materializing an oversized matrix. The typed path checks dimensions again.
pub(super) fn decode_covariance<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec<f64>>, D::Error> {
    #[derive(Deserialize)]
    struct Row(#[serde(deserialize_with = "bounded_axis")] Vec<f64>);
    let rows: Vec<Row> = bounded_axis(d)?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

pub(super) fn max_covariance_axis() -> usize {
    static MAX_AXIS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *MAX_AXIS.get_or_init(|| {
        let mut lo = 0usize;
        let mut hi = MAX_WORKSPACE_BYTES.isqrt();
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if AllocationCovarianceProvenance::check_shape(mid, mid).is_ok() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    })
}

fn check_axis_len(n: usize) -> Result<()> {
    let limit = max_covariance_axis();
    if n > limit {
        Err(Error::contract_limit_exceeded(
            "allocation covariance axis",
            n,
            limit,
        ))
    } else {
        Ok(())
    }
}

pub(super) fn bounded_axis<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    decode_list(d, |n, _| check_axis_len(n))
}

pub(super) fn bounded_history<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    decode_list(d, |n, _| check_bytes(history_bytes::<T>(n)))
}

pub(super) fn bounded_return_history<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<f64>, D::Error> {
    decode_list(d, |n, _| {
        AllocationSampleProvenance::check_return_history_len(n)
    })
}

pub(super) fn history_bytes<T>(n: usize) -> usize {
    // One wire/source copy and the retained source of the live or replayed result.
    n.saturating_mul(2 * size_of::<T>())
}

pub(super) fn sleeve_bytes(sleeve_count: usize) -> usize {
    sleeve_count.saturating_mul(SLEEVE_BYTES)
}

pub(super) fn workspace_bytes(sleeve_count: usize, total_returns: usize) -> usize {
    sleeve_bytes(sleeve_count).saturating_add(history_bytes::<f64>(total_returns))
}

pub(super) fn bounded_strategies<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<StrategyAllocationInput>, D::Error> {
    let mut id_bytes = 0usize;
    let mut total_returns = 0usize;
    decode_list(d, |count, row: &StrategyAllocationInput| {
        id_bytes = id_bytes.saturating_add(row.id.len().saturating_mul(4));
        total_returns = total_returns.saturating_add(row.returns.len());
        AllocationSampleProvenance::check_return_history_len(total_returns)?;
        check_bytes(workspace_bytes(count, total_returns).saturating_add(id_bytes))
    })
}

pub(super) fn bounded_reports<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<StrategyAllocation>, D::Error> {
    let mut id_bytes = 0usize;
    decode_list(d, |count, row: &StrategyAllocation| {
        id_bytes = id_bytes.saturating_add(row.id.len());
        check_bytes(sleeve_bytes(count).saturating_add(id_bytes))
    })
}

fn record_limit_err<E: serde::de::Error>(
    slot: &mut Option<Error>,
    res: Result<()>,
) -> std::result::Result<(), E> {
    match res {
        Ok(()) => Ok(()),
        Err(err) => {
            if matches!(err, Error::ContractLimitExceeded { .. }) {
                *slot = Some(err);
            }
            Err(E::custom("allocation contract limit exceeded"))
        }
    }
}

fn skip_seq<'de, A: serde::de::SeqAccess<'de>>(mut seq: A) -> std::result::Result<(), A::Error> {
    while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
    Ok(())
}

fn skip_map<'de, A: serde::de::MapAccess<'de>>(mut map: A) -> std::result::Result<(), A::Error> {
    while map
        .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
        .is_some()
    {}
    Ok(())
}

macro_rules! ignore_primitives {
    ($ret:ty, $val:expr) => {
        fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_bool<E: serde::de::Error>(self, _: bool) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> std::result::Result<$ret, E> {
            Ok($val)
        }
        fn visit_string<E: serde::de::Error>(self, _: String) -> std::result::Result<$ret, E> {
            Ok($val)
        }
    };
}

enum ScanField {
    Sample,
    Covariance,
    Strategies,
    Source,
    Allocations,
    Dates,
    StrategyIds,
    ColumnIds,
    Values,
    Id,
    Returns,
    Ignore,
}

impl<'de> Deserialize<'de> for ScanField {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct FieldVisitor;
        impl serde::de::Visitor<'_> for FieldVisitor {
            type Value = ScanField;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a field name")
            }
            fn visit_str<E: serde::de::Error>(
                self,
                value: &str,
            ) -> std::result::Result<Self::Value, E> {
                Ok(match value {
                    "sample" => ScanField::Sample,
                    "covariance" => ScanField::Covariance,
                    "strategies" => ScanField::Strategies,
                    "source" => ScanField::Source,
                    "allocations" => ScanField::Allocations,
                    "dates" => ScanField::Dates,
                    "strategy_ids" => ScanField::StrategyIds,
                    "column_ids" => ScanField::ColumnIds,
                    "values" => ScanField::Values,
                    "id" => ScanField::Id,
                    "returns" => ScanField::Returns,
                    _ => ScanField::Ignore,
                })
            }
        }
        d.deserialize_identifier(FieldVisitor)
    }
}

struct StrLenSeed;
impl<'de> serde::de::DeserializeSeed<'de> for StrLenSeed {
    type Value = usize;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<usize, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = usize;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("any")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> std::result::Result<usize, E> {
                Ok(v.len())
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> std::result::Result<usize, E> {
                Ok(v.len())
            }
            fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<usize, E> {
                Ok(0)
            }
            fn visit_bool<E: serde::de::Error>(self, _: bool) -> std::result::Result<usize, E> {
                Ok(0)
            }
            fn visit_i64<E: serde::de::Error>(self, _: i64) -> std::result::Result<usize, E> {
                Ok(0)
            }
            fn visit_u64<E: serde::de::Error>(self, _: u64) -> std::result::Result<usize, E> {
                Ok(0)
            }
            fn visit_f64<E: serde::de::Error>(self, _: f64) -> std::result::Result<usize, E> {
                Ok(0)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                s: A,
            ) -> std::result::Result<usize, A::Error> {
                skip_seq(s)?;
                Ok(0)
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                m: A,
            ) -> std::result::Result<usize, A::Error> {
                skip_map(m)?;
                Ok(0)
            }
        }
        d.deserialize_any(V)
    }
}

enum SeqKind {
    Count(fn(usize) -> Result<()>),
    Matrix,
    Strategies,
    Allocations,
}
struct SeqSeed<'a> {
    slot: &'a mut Option<Error>,
    kind: SeqKind,
}
impl<'de> serde::de::DeserializeSeed<'de> for SeqSeed<'_> {
    type Value = usize;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> std::result::Result<usize, D::Error> {
        struct V<'a> {
            slot: &'a mut Option<Error>,
            kind: SeqKind,
        }
        impl<'de> serde::de::Visitor<'de> for V<'_> {
            type Value = usize;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("seq")
            }
            ignore_primitives!(usize, 0);
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                m: A,
            ) -> std::result::Result<usize, A::Error> {
                skip_map(m)?;
                Ok(0)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<usize, A::Error> {
                let mut count = 0usize;
                match self.kind {
                    SeqKind::Count(check) => {
                        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                            count += 1;
                            record_limit_err(self.slot, check(count))?;
                        }
                    }
                    SeqKind::Matrix => {
                        while seq
                            .next_element_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Count(check_axis_len),
                            })?
                            .is_some()
                        {
                            count += 1;
                            record_limit_err(self.slot, check_axis_len(count))?;
                        }
                    }
                    SeqKind::Strategies => {
                        let (mut id_bytes, mut total_returns) = (0usize, 0usize);
                        while let Some((id_len, row_returns)) = seq.next_element_seed(MapSeed {
                            slot: self.slot,
                            kind: MapKind::StrategyRow,
                        })? {
                            count += 1;
                            id_bytes = id_bytes.saturating_add(id_len.saturating_mul(4));
                            total_returns = total_returns.saturating_add(row_returns);
                            record_limit_err(
                                self.slot,
                                AllocationSampleProvenance::check_return_history_len(total_returns),
                            )?;
                            record_limit_err(
                                self.slot,
                                check_bytes(
                                    workspace_bytes(count, total_returns).saturating_add(id_bytes),
                                ),
                            )?;
                        }
                    }
                    SeqKind::Allocations => {
                        let mut id_bytes = 0usize;
                        while let Some((id_len, _)) = seq.next_element_seed(MapSeed {
                            slot: self.slot,
                            kind: MapKind::AllocationRow,
                        })? {
                            count += 1;
                            id_bytes = id_bytes.saturating_add(id_len);
                            record_limit_err(
                                self.slot,
                                check_bytes(sleeve_bytes(count).saturating_add(id_bytes)),
                            )?;
                        }
                    }
                }
                Ok(count)
            }
        }
        d.deserialize_any(V {
            slot: self.slot,
            kind: self.kind,
        })
    }
}

enum MapKind {
    Spec { is_result: bool },
    Sample,
    Covariance,
    StrategyRow,
    AllocationRow,
}
struct MapSeed<'a> {
    slot: &'a mut Option<Error>,
    kind: MapKind,
}
impl<'de> serde::de::DeserializeSeed<'de> for MapSeed<'_> {
    type Value = (usize, usize);
    fn deserialize<D: Deserializer<'de>>(
        self,
        d: D,
    ) -> std::result::Result<(usize, usize), D::Error> {
        struct V<'a> {
            slot: &'a mut Option<Error>,
            kind: MapKind,
        }
        impl<'de> serde::de::Visitor<'de> for V<'_> {
            type Value = (usize, usize);
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("map")
            }
            ignore_primitives!((usize, usize), (0, 0));
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                s: A,
            ) -> std::result::Result<(usize, usize), A::Error> {
                skip_seq(s)?;
                Ok((0, 0))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<(usize, usize), A::Error> {
                let (mut id_len, mut returns) = (0usize, 0usize);
                while let Some(field) = map.next_key::<ScanField>()? {
                    match (&self.kind, field) {
                        (MapKind::Spec { is_result: false }, ScanField::Sample) => {
                            let _ = map.next_value_seed(MapSeed {
                                slot: self.slot,
                                kind: MapKind::Sample,
                            })?;
                        }
                        (MapKind::Spec { is_result: false }, ScanField::Covariance) => {
                            let _ = map.next_value_seed(MapSeed {
                                slot: self.slot,
                                kind: MapKind::Covariance,
                            })?;
                        }
                        (MapKind::Spec { is_result: false }, ScanField::Strategies) => {
                            let _ = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Strategies,
                            })?;
                        }
                        (MapKind::Spec { is_result: true }, ScanField::Source) => {
                            let _ = map.next_value_seed(MapSeed {
                                slot: self.slot,
                                kind: MapKind::Spec { is_result: false },
                            })?;
                        }
                        (MapKind::Spec { is_result: true }, ScanField::Allocations) => {
                            let _ = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Allocations,
                            })?;
                        }
                        (MapKind::Sample, ScanField::Dates) => {
                            let _ = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Count(|n| check_bytes(history_bytes::<DateWire>(n))),
                            })?;
                        }
                        (MapKind::Covariance, ScanField::StrategyIds | ScanField::ColumnIds) => {
                            let _ = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Count(check_axis_len),
                            })?;
                        }
                        (MapKind::Covariance, ScanField::Values) => {
                            let _ = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Matrix,
                            })?;
                        }
                        (MapKind::StrategyRow | MapKind::AllocationRow, ScanField::Id) => {
                            id_len = map.next_value_seed(StrLenSeed)?;
                        }
                        (MapKind::StrategyRow, ScanField::Returns) => {
                            returns = map.next_value_seed(SeqSeed {
                                slot: self.slot,
                                kind: SeqKind::Count(
                                    AllocationSampleProvenance::check_return_history_len,
                                ),
                            })?;
                        }
                        _ => {
                            let _ = map.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                }
                Ok((id_len, returns))
            }
        }
        d.deserialize_any(V {
            slot: self.slot,
            kind: self.kind,
        })
    }
}

/// Zero-allocation streaming pre-pass enforcing workspace limits before typed
/// deserialization so `Error::ContractLimitExceeded` is preserved directly.
pub(super) fn check_allocation_json_limits(input: &str, is_result: bool) -> Result<()> {
    use serde::de::DeserializeSeed;
    let mut limit_err = None;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let _ = (MapSeed {
        slot: &mut limit_err,
        kind: MapKind::Spec { is_result },
    })
    .deserialize(&mut deserializer);
    limit_err.map_or(Ok(()), Err)
}

fn decode_list<'de, D, T, F>(d: D, admit: F) -> std::result::Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
    F: FnMut(usize, &T) -> Result<()>,
{
    struct List<T, F>(F, std::marker::PhantomData<T>);
    impl<'de, T, F> serde::de::Visitor<'de> for List<T, F>
    where
        T: Deserialize<'de>,
        F: FnMut(usize, &T) -> Result<()>,
    {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded allocation input or result sequence")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            mut self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut values = Vec::new();
            while let Some(value) = seq.next_element()? {
                if let Err(err) = self.0(values.len() + 1, &value) {
                    return Err(serde::de::Error::custom(err));
                }
                values.push(value);
            }
            Ok(values)
        }
    }
    d.deserialize_seq(List(admit, std::marker::PhantomData))
}
