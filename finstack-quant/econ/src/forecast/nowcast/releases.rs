//! Dated scalar releases and the values visible at an information cutoff.
//!
//! The ordinal limits reference periods independently of publication days.
//! Within each selected row, values, IDs and publication days share a column axis.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One observed scalar, possibly revising an earlier release of the same series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Unique source ID, stable under input reordering.
    pub id: String,
    /// Issuer key, or `macro` for a common economic series.
    pub entity: String,
    /// Series name. Keep one unit and accounting basis per name.
    pub name: String,
    /// Fiscal quarter ordinal, increasing by one per quarter regardless of filing gaps.
    pub period: i32,
    /// Final day covered, in days since 1970-01-01.
    pub period_end: i32,
    /// First publication day of this version, in days since 1970-01-01.
    pub available: i32,
    /// Observation in the declared series units, with genuine zeros retained.
    pub value: f64,
}

/// Release archive and the series to read from it at one cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleasesAsOfSpec {
    /// Unsorted releases of any entity and series. Every row is validated.
    pub releases: Vec<Release>,
    /// Nonblank entity key matched exactly against each release.
    pub entity: String,
    /// Distinct nonblank series names in output column order.
    pub names: Vec<String>,
    /// Inclusive last fiscal quarter ordinal.
    pub last: i32,
    /// Inclusive information cutoff in whole days since 1970-01-01.
    pub cutoff: i32,
}

/// Values of one fiscal quarter visible at the cutoff.
/// Each list has one entry per requested name, null if nothing was published by then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseRow {
    /// Fiscal quarter ordinal being measured.
    pub period: i32,
    /// Latest visible observations in the units of their series.
    pub values: Vec<Option<f64>>,
    /// Source IDs of the selected releases.
    pub ids: Vec<Option<String>>,
    /// Publication days of the selected releases, in days since 1970-01-01.
    pub available: Vec<Option<i32>>,
}

/// Select the latest release of each series and quarter visible at a cutoff.
///
/// A revision published on the cutoff day replaces earlier versions. Nothing is
/// carried forward: a quarter with no visible release of any requested series
/// has no row, and a series missing from a quarter is null in that row.
///
/// # Arguments
///
/// * `spec` - [`crate::ReleasesAsOfSpec`] selects an exact, nonblank entity and
///   ordered, distinct series names from an unsorted archive. Use `last` to limit
///   fiscal quarter ordinals and `cutoff` to limit publication days since 1970-01-01,
///   both inclusive. Supply one unique source ID per version. All rows undergo
///   validation, including those outside the selection.
///
/// # Returns
///
/// Rows in increasing quarter order, with columns in the order of `names`.
///
/// # Errors
///
/// Rejects a blank entity, blank or repeated names, and an archive holding a
/// blank label, a repeated source ID, a nonfinite value, inconsistent quarter
/// ends or two releases of one series and quarter on the same day. Also rejects
/// a request whose table of visible quarters by names exceeds the workspace limit.
///
/// # References
///
/// Croushore and Stark (2001), [A real-time data set for macroeconomists](https://www.sciencedirect.com/science/article/pii/S0304407601000720),
/// describe the vintage principle. This selector resolves revisions at the
/// individual series and quarter level with inclusive day precision.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{Release, ReleasesAsOfSpec, releases_as_of};
///
/// let release = |id: &str, available, value| Release {
///     id: id.into(),
///     entity: "macro".into(),
///     name: "output".into(),
///     period: 8101,
///     period_end: 20269,
///     available,
///     value,
/// };
/// let rows = releases_as_of(&ReleasesAsOfSpec {
///     releases: vec![release("revised", 20320, 0.012), release("first", 20292, 0.010)],
///     entity: "macro".into(),
///     names: vec!["output".into()],
///     last: 8101,
///     cutoff: 20319,
/// })?;
/// assert_eq!(rows[0].values, [Some(0.010)]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn releases_as_of(spec: &ReleasesAsOfSpec) -> Result<Vec<ReleaseRow>> {
    let selection = spec
        .releases
        .len()
        .saturating_add(spec.names.len())
        .saturating_mul(32);
    check_workspace(selection)?;
    if spec.entity.trim().is_empty() {
        return Err(Error::Validation(
            "Release selection requires a nonblank entity".into(),
        ));
    }
    check_names(&spec.names, false)?;
    check_releases(&spec.releases, &mut BTreeMap::new())?;
    let columns: BTreeMap<&str, usize> = spec
        .names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let mut versions: BTreeMap<(i32, usize), Vec<&Release>> = BTreeMap::new();
    for row in &spec.releases {
        if row.entity == spec.entity
            && row.period <= spec.last
            && let Some(&column) = columns.get(row.name.as_str())
        {
            versions.entry((row.period, column)).or_default().push(row);
        }
    }
    let mut visible = Vec::with_capacity(versions.len());
    for ((period, column), mut candidates) in versions {
        candidates.sort_unstable_by_key(|r| r.available);
        if let Some(latest) = latest_available(&candidates, spec.cutoff, |r| r.available) {
            visible.push((period, column, latest));
        }
    }
    // Every visible quarter gets a full row, however few of its cells are filled.
    let width = spec.names.len();
    let quarters = visible.chunk_by(|a, b| a.0 == b.0).count();
    let cell = size_of::<Option<f64>>() + size_of::<Option<String>>() + size_of::<Option<i32>>();
    let id_bytes = visible.iter().map(|(_, _, r)| r.id.len()).sum::<usize>();
    let output = quarters
        .saturating_mul(width)
        .saturating_mul(cell)
        .saturating_add(id_bytes)
        .div_ceil(size_of::<f64>());
    check_workspace(selection.saturating_add(output))?;
    let mut rows: BTreeMap<i32, ReleaseRow> = BTreeMap::new();
    for (period, column, latest) in visible {
        let row = rows.entry(period).or_insert_with(|| ReleaseRow {
            period,
            values: vec![None; width],
            ids: vec![None; width],
            available: vec![None; width],
        });
        row.values[column] = Some(latest.value);
        row.ids[column] = Some(latest.id.clone());
        row.available[column] = Some(latest.available);
    }
    Ok(rows.into_values().collect())
}

/// Last of `rows`, sorted by release day, that was available on `day`.
pub(super) fn latest_available<'a, T>(
    rows: &[&'a T],
    day: i32,
    available: impl Fn(&T) -> i32,
) -> Option<&'a T> {
    let n = rows.partition_point(|row| available(row) <= day);
    n.checked_sub(1).map(|i| rows[i])
}

/// Validate an archive and add its quarter ends to the calendar in `ends`.
pub(super) fn check_releases(releases: &[Release], ends: &mut BTreeMap<i32, i32>) -> Result<()> {
    let mut ids = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for row in releases {
        if row.id.trim().is_empty()
            || row.entity.trim().is_empty()
            || row.name.trim().is_empty()
            || !row.value.is_finite()
            || !ids.insert(&row.id)
            || !keys.insert((&row.entity, &row.name, row.period, row.available))
        {
            return Err(Error::Validation(
                "Invalid quarterly release, duplicate ID or ambiguous release day".into(),
            ));
        }
        if *ends.entry(row.period).or_insert(row.period_end) != row.period_end {
            return Err(Error::Validation(
                "Inconsistent quarterly period ends".into(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(id: &str, name: &str, period: i32, available: i32, value: f64) -> Release {
        Release {
            id: id.into(),
            entity: "Juniper Packaging".into(),
            name: name.into(),
            period,
            period_end: 20269 + 92 * (period - 8101),
            available,
            value,
        }
    }

    // Cutoff 100. The June quarter has a first print and two revisions, one on
    // the cutoff day and one the day after. September has only a later series.
    fn spec() -> ReleasesAsOfSpec {
        ReleasesAsOfSpec {
            releases: vec![
                release("fcf-2-late", "fcf", 8101, 101, 9.0),
                release("fcf-2-revised", "fcf", 8101, 100, 8.0),
                release("debt-3", "debt", 8102, 90, 400.0),
                release("fcf-2-first", "fcf", 8101, 80, 7.0),
                release("fcf-1", "fcf", 8100, 60, 0.0),
                release("fcf-3", "fcf", 8102, 120, 5.0),
                release("fcf-4", "fcf", 8103, 95, 6.0),
                Release {
                    entity: "Alder".into(),
                    ..release("alder", "fcf", 8101, 99, 1.0)
                },
            ],
            entity: "Juniper Packaging".into(),
            names: vec!["revenue".into(), "fcf".into(), "debt".into()],
            last: 8102,
            cutoff: 100,
        }
    }

    #[test]
    fn latest_visible_release_wins_and_unpublished_cells_are_null() {
        let rows = releases_as_of(&spec()).unwrap();
        let id = |s: &str| Some(s.to_owned());
        assert_eq!(
            rows,
            [
                ReleaseRow {
                    period: 8100,
                    values: vec![None, Some(0.0), None],
                    ids: vec![None, id("fcf-1"), None],
                    available: vec![None, Some(60), None],
                },
                ReleaseRow {
                    period: 8101,
                    values: vec![None, Some(8.0), None],
                    ids: vec![None, id("fcf-2-revised"), None],
                    available: vec![None, Some(100), None],
                },
                ReleaseRow {
                    period: 8102,
                    values: vec![None, None, Some(400.0)],
                    ids: vec![None, None, id("debt-3")],
                    available: vec![None, None, Some(90)],
                },
            ]
        );
    }

    #[test]
    fn cutoff_moves_one_vintage_at_a_time_and_input_order_is_irrelevant() {
        let mut spec = spec();
        let rows = releases_as_of(&spec).unwrap();
        spec.releases.reverse();
        assert_eq!(releases_as_of(&spec).unwrap(), rows);
        for (cutoff, expected) in [(99, 7.0), (101, 9.0)] {
            spec.cutoff = cutoff;
            assert_eq!(releases_as_of(&spec).unwrap()[1].values[1], Some(expected));
        }
        spec.cutoff = 59;
        assert_eq!(releases_as_of(&spec).unwrap(), []);
    }

    #[test]
    fn sparse_archives_with_an_oversized_dense_table_are_rejected() {
        let mut spec = ReleasesAsOfSpec {
            releases: (0..10_000)
                .map(|i| release(&format!("fcf-{i}"), "fcf", i, 0, 1.0))
                .collect(),
            entity: "Juniper Packaging".into(),
            names: (0..10_000).map(|i| format!("series-{i}")).collect(),
            last: 10_000,
            cutoff: 100,
        };
        spec.names[0] = "fcf".into();
        let error = releases_as_of(&spec).unwrap_err().to_string();
        assert!(error.contains("workspace exceeds"), "{error}");
        // Only quarters visible at the cutoff count towards the limit.
        spec.cutoff = -1;
        assert_eq!(releases_as_of(&spec).unwrap(), []);
    }

    #[test]
    fn ambiguous_archives_and_requests_are_rejected() {
        let valid = spec();
        let mut same_day = valid.clone();
        same_day
            .releases
            .push(release("other", "fcf", 8101, 100, 8.5));
        let mut same_id = valid.clone();
        same_id
            .releases
            .push(release("fcf-1", "fcf", 8099, 50, 1.0));
        let mut names = valid.clone();
        names.names.push("fcf".into());
        let mut entity = valid.clone();
        entity.entity = " ".into();
        let mut ends = valid;
        ends.releases[0].period_end += 1;
        for (invalid, message) in [
            (same_day, "ambiguous release day"),
            (same_id, "duplicate ID"),
            (names, "nique"),
            (entity, "nonblank entity"),
            (ends, "Inconsistent quarterly period ends"),
        ] {
            let error = releases_as_of(&invalid).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
    }
}
