//! Checked matrix extraction and nullable Core table interchange.
//!
//! Both exports preserve calendar positions, including lost anchors. The
//! table carries row-level release dates. Cell-specific dates stay on the
//! fit because interpolation and differencing can move them independently.

use super::{prepare::invalid, types::PreparationFit};
use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Result,
    table::{TableColumn, TableColumnData, TableEnvelope},
};
use std::collections::BTreeSet;

const KEYS: [&str; 8] = [
    "id",
    "entity",
    "period",
    "period_end",
    "available",
    "revision",
    "source_row",
    "label",
];

pub(super) fn check_output_names(names: &[String]) -> Result<()> {
    check_names(names, false)?;
    if names.is_empty() || names.iter().any(|x| KEYS.contains(&x.trim())) {
        return Err(invalid(
            "invalid prepared variable name or collision with a row key",
        ));
    }
    Ok(())
}

impl PreparationFit {
    fn validate_view(&self) -> Result<()> {
        let s = &self.calendar.sample;
        let (n, k) = (s.rows.len(), s.names.len());
        check_workspace(
            n.saturating_mul(k.saturating_mul(10).saturating_add(48))
                .saturating_add(k.saturating_mul(32)),
        )?;
        check_output_names(&s.names)?;
        if self.calendar.frequency == 0
            || s.present.len() != n
            || s.lag == 0
            || s.lead == 0
            || s.source_rows.len() != n
            || self.labels.len() != n
            || s.units.len() != k
            || self.variables.len() != k
            || self.matrix.len() != n
            || self.usable.len() != n
            || s.positions.iter().flatten().count() != n
            || self.labels.iter().flatten().any(|x| x.trim().is_empty())
        {
            return Err(invalid("invalid prepared dimensions or labels"));
        }
        let mut sources = BTreeSet::new();
        for (j, v) in self.variables.iter().enumerate() {
            if v.name != s.names[j]
                || !sources.insert(v.source.trim())
                || v.unit != s.units[j]
                || v.unit.trim().is_empty()
                || v.source.trim().is_empty()
                || v.transformed_unit != super::transforms::units(v.code, &v.unit)
                || v.description.as_ref().is_some_and(|d| d.trim().is_empty())
                || !(1..=7).contains(&v.code)
            {
                return Err(invalid("invalid prepared column metadata"));
            }
        }
        check_names(&s.peers, false)?;
        let peers: BTreeSet<_> = s.peers.iter().collect();
        let mut ids = BTreeSet::new();
        for (i, r) in s.rows.iter().enumerate() {
            let row = &self.matrix[i];
            let days = &self.usable[i];
            if r.id.trim().is_empty()
                || r.entity.trim().is_empty()
                || !peers.contains(&r.entity)
                || !ids.insert(&r.id)
                || s.positions.get(s.source_rows[i]) != Some(&Some(i))
                || r.period > self.calendar.origin
                || r.available > s.as_of
                || r.period_end > s.data_cutoff
                || r.values.len() != k
                || s.present[i].len() != k
                || r.values
                    .iter()
                    .zip(&s.present[i])
                    .any(|(value, &present)| value.is_some() != present)
                || row.len() != k
                || days.len() != k
                || r.values.iter().flatten().any(|x| !x.is_finite())
                || row.iter().zip(days).any(|(x, d)| {
                    x.is_some() != d.is_some()
                        || x.is_some_and(|v| !v.is_finite())
                        || d.is_some_and(|day| day > s.as_of || day < r.available)
                })
            {
                return Err(invalid(
                    "invalid prepared keys, release dates or matrix shape",
                ));
            }
        }
        if s.rows.windows(2).any(|x| {
            (&x[0].entity, x[0].period) >= (&x[1].entity, x[1].period)
                || (x[0].entity == x[1].entity && x[0].period_end >= x[1].period_end)
        }) {
            return Err(invalid("invalid prepared row ordering"));
        }
        Ok(())
    }

    /// Extract a nullable transformed column in selected observation order.
    ///
    /// # Arguments
    ///
    /// * `name` - Choose a [`crate::PreparedVariable::name`] from this fit.
    ///   Lookup is exact and case-sensitive, including any surrounding
    ///   whitespace. If a rename was supplied, use the resulting label
    ///   instead of the source key.
    ///
    /// # Returns
    ///
    /// One cell per calendar row, including missing values and the initial
    /// observations needed as anchors. The result includes rows excluded from
    /// `self.retained`. Position `i` corresponds to `self.matrix[i]`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the variable is absent or the stored shape is invalid.
    pub fn column(&self, name: &str) -> Result<Vec<Option<f64>>> {
        self.validate_view()?;
        let j = self
            .variables
            .iter()
            .position(|v| v.name == name)
            .ok_or_else(|| invalid("unknown prepared column"))?;
        Ok(self.matrix.iter().map(|r| r[j]).collect())
    }
}

/// Export the full aligned transformation matrix and observation keys as a Core table.
///
/// # Arguments
///
/// * `fit` - Pass an intact [`crate::PreparationFit`] from [`crate::prepare_sample()`].
///   The calendar, labels, transformed matrix and usable dates must refer to
///   the same vintage and row positions. Keep the full grid even when the
///   estimator uses a common sample. Variable order and unit metadata come
///   from `fit.variables`.
///
/// # Returns
///
/// A wide table with `id`, `entity`, `period`, `period_end`, `available`,
/// `revision`, zero-based `source_row` and nullable `label`, then one nullable
/// numeric column per output variable. Periods are ordinals. Day fields
/// count from 1970-01-01. Table metadata gives frequency, origin and cutoffs.
///
/// **Point-in-time use.** The `available` column dates the source release
/// only. Filtering on it can admit a later donor or revision. Rebuild each
/// decision vintage with [`crate::prepare_sample()`] and check the earliest
/// usable day in `fit.usable[row][column]` for each transformed cell.
/// Review `fit.uses_future` for retrospective operations and select the
/// estimation rows with `fit.retained`.
///
/// # Errors
///
/// Rejects malformed layouts, inconsistent identifiers, unobservable dates and nonfinite cells.
pub fn prepared_table(fit: &PreparationFit) -> Result<TableEnvelope> {
    fit.validate_view()?;
    let s = &fit.calendar.sample;
    let mut columns = vec![
        TableColumn::new(
            "id",
            TableColumnData::String(s.rows.iter().map(|r| r.id.clone()).collect()),
        ),
        TableColumn::new(
            "entity",
            TableColumnData::String(s.rows.iter().map(|r| r.entity.clone()).collect()),
        ),
        TableColumn::new(
            "period",
            TableColumnData::Int64(s.rows.iter().map(|r| i64::from(r.period)).collect()),
        ),
        TableColumn::new(
            "period_end",
            TableColumnData::Int64(s.rows.iter().map(|r| i64::from(r.period_end)).collect()),
        ),
        TableColumn::new(
            "available",
            TableColumnData::Int64(s.rows.iter().map(|r| i64::from(r.available)).collect()),
        ),
        TableColumn::new(
            "revision",
            TableColumnData::UInt32(s.rows.iter().map(|r| r.revision).collect()),
        ),
        TableColumn::new(
            "source_row",
            TableColumnData::Int64(s.source_rows.iter().map(|&i| i as i64).collect()),
        ),
        TableColumn::new("label", TableColumnData::NullableString(fit.labels.clone())),
    ];
    for (j, v) in fit.variables.iter().enumerate() {
        let mut c = TableColumn::new(
            &v.name,
            TableColumnData::NullableFloat64(fit.matrix.iter().map(|r| r[j]).collect()),
        );
        c.metadata
            .insert("unit".into(), v.transformed_unit.clone().into());
        c.metadata
            .insert("source_unit".into(), v.unit.clone().into());
        c.metadata
            .insert("source_name".into(), v.source.clone().into());
        c.metadata.insert("code".into(), v.code.into());
        if let Some(d) = &v.description {
            c.metadata.insert("description".into(), d.clone().into());
        }
        columns.push(c);
    }
    let mut metadata = TableEnvelope::metadata_with_layout("wide", "prepare_sample");
    metadata.insert("frequency".into(), fit.calendar.frequency.into());
    metadata.insert("origin".into(), fit.calendar.origin.into());
    metadata.insert("as_of".into(), s.as_of.into());
    metadata.insert("data_cutoff".into(), s.data_cutoff.into());
    TableEnvelope::new(columns, metadata)
}
