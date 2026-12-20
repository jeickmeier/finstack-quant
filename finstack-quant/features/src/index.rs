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
    #[cfg(test)]
    PARTITION_BUILDS.set(PARTITION_BUILDS.get() + 1);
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

#[cfg(test)]
thread_local! {
    static PARTITION_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::PARTITION_BUILDS;
    use crate::{risk_scaled_weights, transform_panel};

    #[test]
    fn partition_builds_for_weight_routes() {
        PARTITION_BUILDS.set(0);
        let inputs = serde_json::from_str(
            r#"{
            "values":[1,2,3,4],"time_key":["a","a","b","b"],
            "operations":[
              {"family":"cross_sectional","name":"rank","op":"rank"},
              {"family":"cross_sectional","name":"weights","op":"long_short_weights","input":"rank"}
            ]}"#,
        )
        .unwrap();
        let result = transform_panel(&inputs).unwrap();
        assert_eq!(PARTITION_BUILDS.get(), 1);
        assert_eq!(
            result.columns[1].values,
            [Some(-0.5), Some(0.5), Some(-0.5), Some(0.5)]
        );
        PARTITION_BUILDS.set(0);
        let weights = risk_scaled_weights(
            &[Some(1.), Some(2.), None, Some(-1.)],
            &["a", "a", "b", "b"].map(str::to_owned),
            &[Some(1.), Some(1.), Some(1.), Some(1.)],
        )
        .unwrap();
        assert_eq!(PARTITION_BUILDS.get(), 1);
        assert_eq!(weights, [Some(-0.5), Some(0.5), None, Some(0.0)]);
    }
}
