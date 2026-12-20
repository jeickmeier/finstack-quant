//! Tied order groups, rank mappings and exact integer quantile-bucket boundaries.

use super::{MAX_EXACT_COUNT, normalize_zero, validate_finite_slice};
use std::cmp::Ordering;

/// Half-open `[start, end)` range of tied entries in sorted rank order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TieGroup {
    /// Zero-based inclusive index of the first element in this tie run.
    pub start: usize,
    /// Zero-based exclusive index immediately after the last element in this tie run.
    pub end: usize,
}

/// Finite observations sorted by numeric value (`-0.0` normalized to `0.0`),
/// breaking ties deterministically by original source index.
#[derive(Clone, Debug, Default)]
pub struct RankedOrder {
    entries: Vec<(usize, f64)>,
}

impl RankedOrder {
    /// Build a deterministically sorted rank index over `(source_index, value)`
    /// pairs.
    ///
    /// Signed negative zeros are canonicalized to `0.0` so `+0.0` and `-0.0`
    /// always occupy the same tie group. Rejects non-finite values and slices
    /// exceeding `2^53`.
    ///
    /// # Arguments
    ///
    /// * `indexed_values` - Iterator of `(source_index, value)` finite pairs to
    ///   rank in ascending numeric order, breaking exact ties by `source_index`.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when any observation is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if more than `2^53` entries are
    ///   supplied.
    pub fn from_indexed(
        indexed_values: impl IntoIterator<Item = (usize, f64)>,
    ) -> crate::Result<Self> {
        let mut order = Self::default();
        order.refill(indexed_values)?;
        Ok(order)
    }

    /// Replace the observations while reusing this order's entry storage.
    ///
    /// # Arguments
    ///
    /// * `indexed_values` - Source indices and finite observations in one
    ///   partition. Ties are ordered by source index. Invalid input clears
    ///   this order and returns the same error as [Self::from_indexed].
    pub fn refill(
        &mut self,
        indexed_values: impl IntoIterator<Item = (usize, f64)>,
    ) -> crate::Result<()> {
        let entries = &mut self.entries;
        entries.clear();
        for (idx, val) in indexed_values {
            if !val.is_finite() {
                entries.clear();
                return Err(crate::InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(val),
                }
                .into());
            }
            entries.push((idx, normalize_zero(val)));
            if entries.len() > MAX_EXACT_COUNT {
                entries.clear();
                return Err(crate::Error::Validation(format!(
                    "Rank observation count exceeds exact count limit {MAX_EXACT_COUNT}"
                )));
            }
        }
        entries.sort_unstable_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| left.0.cmp(&right.0))
        });
        Ok(())
    }

    /// Build a deterministically sorted rank index over a dense slice of finite
    /// observations, preserving original slice positions `0..values.len()`.
    ///
    /// # Arguments
    ///
    /// * `values` - Finite observations to sort and partition into tie groups.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when any observation in `values` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if `values.len()` exceeds `2^53`.
    pub fn new(values: &[f64]) -> crate::Result<Self> {
        validate_finite_slice(values)?;
        Self::from_indexed(values.iter().copied().enumerate())
    }

    /// Number of ranked observations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Return `true` when there are no observations.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sorted `(source_index, canonical_value)` slice.
    #[must_use]
    pub fn entries(&self) -> &[(usize, f64)] {
        &self.entries
    }

    /// Iterate over contiguous half-open tie groups `[start, end)`.
    pub fn tie_groups(&self) -> impl Iterator<Item = TieGroup> + '_ {
        let mut pos = 0;
        let len = self.entries.len();
        std::iter::from_fn(move || {
            if pos >= len {
                return None;
            }
            let start = pos;
            let val = self.entries[start].1;
            pos += 1;
            while pos < len && self.entries[pos].1.total_cmp(&val) == Ordering::Equal {
                pos += 1;
            }
            Some(TieGroup { start, end: pos })
        })
    }
}

/// Features closed-interval rank `a / (n - 1)`, or `0.0` for `n <= 1`.
///
/// Uses the lowest zero-based position `a = group.start` of a tie group so all
/// tied entries receive identical ranks and singletons/all-tied partitions map
/// to `0.0`.
///
/// # Arguments
///
/// * `start` - Lowest zero-based sorted index `a` of the tie group.
/// * `n` - Total number of eligible observations in the partition.
#[must_use]
pub fn closed_rank(start: usize, n: usize) -> f64 {
    if n <= 1 {
        0.0
    } else {
        start as f64 / (n - 1) as f64
    }
}

/// Features open-interval plotting percentile `(a + b + 1) / (2 * (n + 1))`.
///
/// Uses average one-based rank across the half-open tie group `[start, end)`,
/// mapping singletons and all-equal partitions strictly to `0.5`.
///
/// # Arguments
///
/// * `start` - Inclusive zero-based start index `a` of the tie group.
/// * `end` - Exclusive zero-based end index `b` of the tie group.
/// * `n` - Total number of eligible observations in the partition.
#[must_use]
pub fn open_percentile(start: usize, end: usize, n: usize) -> f64 {
    let sum = (start as u128) + (end as u128) + 1;
    let denom = 2.0 * ((n as f64) + 1.0);
    (sum as f64) / denom
}

/// Zero-based average rank `(a + b - 1) / 2` across tie group `[start, end)`.
///
/// # Arguments
///
/// * `start` - Inclusive zero-based start index `a` of the tie group.
/// * `end` - Exclusive zero-based end index `b` of the tie group (`end > start`).
#[must_use]
pub fn midrank(start: usize, end: usize) -> f64 {
    let doubled = (start as u128) + (end as u128) - 1;
    (doubled as f64) * 0.5
}

/// Exact integer bucket index `min(buckets - 1, floor(start * buckets / (n - 1)))`
/// for Features quantile bucketing.
///
/// Returns `0` when `n <= 1`. Validates `1 <= buckets <= 2^53` so bucket labels
/// remain exact `f64` integers on 32-bit and 64-bit targets. Uses `u128`
/// arithmetic to avoid both floating-point boundary underflow (`(15/22)*22 -> 14`)
/// and 64-bit integer multiplication overflow.
///
/// # Arguments
///
/// * `start` - Lowest zero-based sorted index `a` of the tie group (`start < n`).
/// * `n` - Total number of eligible observations (`n >= 1`).
/// * `buckets` - Number of quantile buckets (`1 <= buckets <= 2^53`).
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `buckets == 0`, `buckets > 2^53`,
///   `n == 0`, or `start >= n`.
pub fn closed_rank_bucket(start: usize, n: usize, buckets: usize) -> crate::Result<usize> {
    if buckets == 0 || buckets > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(format!(
            "quantile buckets must be in 1..={MAX_EXACT_COUNT}, got {buckets}"
        )));
    }
    if n == 0 || start >= n {
        return Err(crate::Error::Validation(format!(
            "rank index {start} out of bounds for partition size {n}"
        )));
    }
    if n <= 1 {
        return Ok(0);
    }
    let idx =
        (((start as u128) * (buckets as u128)) / ((n - 1) as u128)).min((buckets - 1) as u128);
    Ok(idx as usize)
}

/// Exact integer bucket index `min(buckets - 1, floor((start + end) * buckets / (2 * n)))`
/// for Econ midrank portfolio assignment.
///
/// Uses `u128` integer division so exact boundary cutoffs assign to the higher
/// bucket consistently without floating-point rounding drift.
///
/// # Arguments
///
/// * `start` - Inclusive zero-based start index `a` of the tie group.
/// * `end` - Exclusive zero-based end index `b` of the tie group (`start < end <= n`).
/// * `n` - Total number of eligible observations (`n >= 1`).
/// * `buckets` - Number of quantile portfolios (`1 <= buckets <= 2^53`).
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `buckets == 0`, `buckets > 2^53`,
///   `n == 0`, `start >= end`, or `end > n`.
pub fn midrank_bucket(start: usize, end: usize, n: usize, buckets: usize) -> crate::Result<usize> {
    if buckets == 0 || buckets > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(format!(
            "quantile buckets must be in 1..={MAX_EXACT_COUNT}, got {buckets}"
        )));
    }
    if n == 0 || start >= end || end > n {
        return Err(crate::Error::Validation(format!(
            "invalid tie group [{start}, {end}) for partition size {n}"
        )));
    }
    let numer = ((start as u128) + (end as u128)) * (buckets as u128);
    let denom = 2 * (n as u128);
    let idx = (numer / denom).min((buckets - 1) as u128);
    Ok(idx as usize)
}

/// Single-pass count of finite elements strictly less than and equal to `query`,
/// with `-0.0` canonicalized to `0.0`.
///
/// Avoids sorting `values` when computing a single rolling rank or peer
/// percentile.
///
/// # Arguments
///
/// * `values` - Finite sample values to compare against `query`.
/// * `query` - Finite reference value whose rank counts are requested.
#[must_use]
pub fn count_less_and_equal(values: &[f64], query: f64) -> (usize, usize) {
    let q = normalize_zero(query);
    let mut less = 0usize;
    let mut equal = 0usize;
    for &raw in values {
        let v = normalize_zero(raw);
        match v.total_cmp(&q) {
            Ordering::Less => less += 1,
            Ordering::Equal => equal += 1,
            Ordering::Greater => {}
        }
    }
    (less, equal)
}
