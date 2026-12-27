//! Shared panel grouping: entity sort and time-key partitions.

use std::collections::BTreeMap;

/// Sort row indices by `entity`, then lexicographic `order`, then input index.
pub(crate) fn sorted_indices(entity: &[String], order: &[String]) -> Vec<usize> {
    let mut indices = (0..entity.len()).collect::<Vec<_>>();
    indices.sort_by(|left, right| {
        entity[*left]
            .cmp(&entity[*right])
            .then(order[*left].cmp(&order[*right]))
            .then(left.cmp(right))
    });
    indices
}

/// Split an already-sorted row index permutation into contiguous per-entity runs.
pub(crate) fn entity_runs<'a>(entity: &[String], indices: &'a [usize]) -> Vec<&'a [usize]> {
    let mut runs = Vec::new();
    let mut start = 0;
    while start < indices.len() {
        let mut end = start + 1;
        while end < indices.len() && entity[indices[end]] == entity[indices[start]] {
            end += 1;
        }
        runs.push(&indices[start..end]);
        start = end;
    }
    runs
}

/// Iterate trailing windows of length at most `window` ending at each index.
///
/// Yields `(end_row_index, window_slice_in_entity_order)`.
pub(crate) fn trailing_windows(
    indices: &[usize],
    window: usize,
) -> impl Iterator<Item = (usize, &[usize])> {
    indices.iter().enumerate().map(move |(pos, &idx)| {
        let start = pos.saturating_sub(window - 1);
        (idx, &indices[start..=pos])
    })
}

/// Partition row indices into sorted buckets keyed by `K`, preserving row order.
pub(crate) fn partition_by<K: Ord>(keys: impl Iterator<Item = K>) -> BTreeMap<K, Vec<usize>> {
    let mut partitions: BTreeMap<K, Vec<usize>> = BTreeMap::new();
    // Date-major panels usually have long runs of one key. Insert just
    // once per run, appending any later run in the original row order.
    let mut rows = keys.enumerate().peekable();
    while let Some((start, key)) = rows.next() {
        let mut end = start + 1;
        while rows.next_if(|(_, next)| *next == key).is_some() {
            end += 1;
        }
        partitions.entry(key).or_default().extend(start..end);
    }
    partitions
}
