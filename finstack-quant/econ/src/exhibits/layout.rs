//! Partition by publication keys and infer extents directly from the displayed cells.
//!
//! Validate identity and source axes before filtering. Panel ranges include
//! interval limits and can be shared only across compatible axes. Validation
//! repeats the range checks when a host reloads serialized panels.

use super::{adapters::coordinates, types::*};
use crate::{check_finite, check_level, check_names, check_work, check_workspace};
use finstack_quant_core::{Error, Result};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(format!("exhibit: {message}"))
}

pub(super) fn budget(rows: usize, points: usize, text: usize) -> Result<()> {
    // Include the normalized path table, sort and partition keys, axis and
    // annotation copies, optional arrays and host round trips.
    check_workspace(
        rows.saturating_mul(320)
            .saturating_add(points.saturating_mul(64))
            .saturating_add(text.saturating_mul(3)),
    )?;
    check_work(
        rows.saturating_mul(32)
            .saturating_add(points)
            .saturating_add(text),
        "exhibit layout",
    )
}

pub(super) fn bytes(names: &[String]) -> usize {
    names
        .iter()
        .map(String::len)
        .fold(0usize, usize::saturating_add)
}

fn label(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.contains('\0') {
        return Err(invalid("all text must be nonblank without embedded NULs"));
    }
    Ok(())
}

fn strings(values: &[String]) -> Result<()> {
    budget(values.len(), 0, bytes(values))?;
    if values.is_empty() {
        return Err(invalid(
            "an explicit selection or category axis cannot be empty",
        ));
    }
    for text in values {
        label(text)?;
    }
    check_names(values, false)
}

type Key<'a> = (&'a str, Option<&'a str>, Option<&'a str>);

impl ExhibitSeries {
    fn key(&self) -> Key<'_> {
        (&self.variable, self.shock.as_deref(), self.group.as_deref())
    }

    fn text_len(&self) -> usize {
        self.variable
            .len()
            .saturating_add(self.unit.len())
            .saturating_add(self.shock.as_ref().map_or(0, String::len))
            .saturating_add(self.group.as_ref().map_or(0, String::len))
            .saturating_add(self.x_labels.as_deref().map_or(0, bytes))
    }

    fn validate(&self) -> Result<()> {
        label(&self.variable)?;
        label(&self.unit)?;
        for tag in self.shock.iter().chain(&self.group) {
            label(tag)?;
        }
        let n = self.x.len();
        if n == 0 || self.y.len() != n || self.x.windows(2).any(|v| v[0] >= v[1]) {
            return Err(invalid(
                "nonempty aligned x and y with strictly increasing x required",
            ));
        }
        check_finite(self.x.iter().chain(self.y.iter().flatten()))?;
        if let Some(axis) = &self.x_labels {
            if axis.len() != n {
                return Err(invalid("category count must match coordinates"));
            }
            strings(axis)?;
        }
        if let Some(band) = &self.band {
            match (band.kind, band.level) {
                (ExhibitInterval::Sensitivity, None) => {}
                (ExhibitInterval::Sensitivity, Some(_)) | (_, None) => {
                    return Err(invalid("only probabilistic intervals require a level"));
                }
                (_, Some(level)) => check_level(level)?,
            }
            if band.lower.len() != n || band.upper.len() != n {
                return Err(invalid("interval endpoints must match x"));
            }
            for ((lo, hi), y) in band.lower.iter().zip(&band.upper).zip(&self.y) {
                match (lo, hi) {
                    (None, None) => {}
                    (Some(a), Some(b))
                        if y.is_some() && a.is_finite() && b.is_finite() && a <= b => {}
                    _ => {
                        return Err(invalid(
                            "interval limits require an estimate and two ordered finite endpoints",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn panel_label(&self, grouping: ExhibitGrouping, title: &str) -> Result<String> {
        Ok(match grouping {
            ExhibitGrouping::Variable => self.variable.clone(),
            ExhibitGrouping::Shock => self
                .shock
                .clone()
                .ok_or_else(|| invalid("shock panels require named shocks"))?,
            ExhibitGrouping::Group => self
                .group
                .clone()
                .ok_or_else(|| invalid("group panels require named groups"))?,
            ExhibitGrouping::Series => {
                let mut label = self.variable.clone();
                if let Some(shock) = &self.shock {
                    label.push_str(" ← ");
                    label.push_str(shock);
                }
                if let Some(group) = &self.group {
                    label.push_str(" · ");
                    label.push_str(group);
                }
                label
            }
            ExhibitGrouping::Overlay => title.into(),
        })
    }
}

pub(super) fn check_series(series: &[ExhibitSeries]) -> Result<()> {
    let points = series
        .iter()
        .map(|s| s.x.len())
        .fold(0usize, usize::saturating_add);
    let text = series
        .iter()
        .map(ExhibitSeries::text_len)
        .fold(0usize, usize::saturating_add);
    budget(series.len(), points, text)?;
    for row in series {
        row.validate()?;
    }
    Ok(())
}

fn empty() -> [f64; 2] {
    [f64::INFINITY, f64::NEG_INFINITY]
}

fn include(range: &mut [f64; 2], v: f64) {
    range[0] = range[0].min(v);
    range[1] = range[1].max(v);
}

fn merge(range: &mut [f64; 2], other: [f64; 2]) {
    range[0] = range[0].min(other[0]);
    range[1] = range[1].max(other[1]);
}

fn categories(a: &ExhibitSeries, b: &ExhibitSeries) -> Result<()> {
    if a.x_labels != b.x_labels || (a.x_labels.is_some() && a.x != b.x) {
        return Err(invalid(
            "incompatible category labels or coordinates on a common axis",
        ));
    }
    Ok(())
}

fn extent(panel: &ExhibitPanel) -> Result<([f64; 2], [f64; 2])> {
    let first = panel.series.first().ok_or_else(|| invalid("empty panel"))?;
    let mut x = empty();
    let mut y = empty();
    for s in &panel.series {
        if s.unit != panel.unit {
            return Err(invalid("mixed vertical units in a panel"));
        }
        categories(first, s)?;
        for &v in &s.x {
            include(&mut x, v);
        }
        for &v in s.y.iter().flatten() {
            include(&mut y, v);
        }
        if let Some(band) = &s.band {
            for &v in band.lower.iter().chain(&band.upper).flatten() {
                include(&mut y, v);
            }
        }
    }
    Ok((x, y))
}

fn ranges(
    panels: &[ExhibitPanel],
    shared_x: bool,
    shared_y: bool,
) -> Result<Vec<([f64; 2], [f64; 2])>> {
    let first = panels
        .first()
        .ok_or_else(|| invalid("no selected panels"))?;
    let mut all_x = empty();
    let mut all_y = empty();
    let mut result = Vec::with_capacity(panels.len());
    for panel in panels {
        let (x, y) = extent(panel)?;
        if shared_x {
            categories(&first.series[0], &panel.series[0])?;
        }
        if shared_y && first.unit != panel.unit {
            return Err(invalid("sharing y requires matching units"));
        }
        merge(&mut all_x, x);
        merge(&mut all_y, y);
        result.push((x, y));
    }
    for (x, y) in &mut result {
        if shared_x {
            *x = all_x;
        }
        if shared_y {
            *y = all_y;
        }
        if !y[0].is_finite() {
            return Err(invalid(
                "no nonmissing observations on the requested vertical axis",
            ));
        }
    }
    Ok(result)
}

fn annotation(note: &ExhibitAnnotation) -> Result<()> {
    label(&note.text)?;
    if let Some(name) = &note.variable {
        label(name)?;
    }
    if !note.x.is_finite() {
        return Err(invalid("annotation coordinate must be finite"));
    }
    Ok(())
}

fn note_bytes(notes: &[ExhibitAnnotation]) -> usize {
    notes
        .iter()
        .map(|v| {
            v.text
                .len()
                .saturating_add(v.variable.as_ref().map_or(0, String::len))
                .saturating_add(96)
        })
        .fold(0usize, usize::saturating_add)
}

fn applies(panel: &ExhibitPanel, note: &ExhibitAnnotation) -> bool {
    note.variable
        .as_ref()
        .is_none_or(|v| panel.series.iter().any(|s| &s.variable == v))
}

impl ExhibitFit {
    /// Verify deserialized display axes, panel domains, unique paths, gaps and interval semantics.
    ///
    /// # Returns
    ///
    /// Unit when panel domains agree with the stored paths and scale
    /// settings. A successful check leaves the figure unchanged and still
    /// requires destination-specific escaping of all labels.
    ///
    /// # Errors
    ///
    /// Returns validation errors for inconsistent publication metadata, changed
    /// extents, damaged coordinates or incompatible annotation anchors.
    pub fn validate(&self) -> Result<()> {
        for s in [
            &self.title,
            &self.source,
            &self.model,
            &self.view,
            &self.x_label,
            &self.x_unit,
        ] {
            label(s)?;
        }
        // Bound the whole imported figure before allocating validation indexes.
        let mut rows = 0usize;
        let mut points = 0usize;
        let mut text = 0usize;
        for panel in &self.panels {
            rows = rows.saturating_add(panel.series.len());
            text = text
                .saturating_add(panel.label.len())
                .saturating_add(panel.unit.len())
                .saturating_add(note_bytes(&panel.annotations));
            for s in &panel.series {
                points = points.saturating_add(s.x.len());
                text = text.saturating_add(s.text_len());
            }
        }
        budget(rows.max(self.panels.len()), points, text)?;
        let mut keys = BTreeSet::new();
        let mut labels = BTreeSet::new();
        let mut work = 0usize;
        for panel in &self.panels {
            label(&panel.label)?;
            if !labels.insert(&panel.label) {
                return Err(invalid("duplicate panel label"));
            }
            check_series(&panel.series)?;
            for row in &panel.series {
                if !keys.insert(row.key()) {
                    return Err(invalid("duplicate variable, shock and group"));
                }
            }
            work = work.saturating_add(panel.annotations.len().saturating_mul(panel.series.len()));
            check_work(work, "exhibit annotations")?;
            for note in &panel.annotations {
                annotation(note)?;
                if !applies(panel, note) || note.x < panel.x_range[0] || note.x > panel.x_range[1] {
                    return Err(invalid("annotation does not belong on the selected axis"));
                }
            }
        }
        for (panel, (x, y)) in
            self.panels
                .iter()
                .zip(ranges(&self.panels, self.shared_x, self.shared_y)?)
        {
            // The limits are stored extrema copied from these same coordinates.
            if panel.x_range.partial_cmp(&x) != Some(std::cmp::Ordering::Equal)
                || panel.y_range.partial_cmp(&y) != Some(std::cmp::Ordering::Equal)
            {
                return Err(invalid("axis limits differ from stored coordinates"));
            }
        }
        Ok(())
    }
}

struct Selector<'a> {
    rank: BTreeMap<&'a str, usize>,
    used: BTreeSet<usize>,
}

impl<'a> Selector<'a> {
    fn new(values: Option<&'a [String]>) -> Result<Self> {
        if let Some(names) = values {
            strings(names)?;
        }
        let rank = values
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, s)| (s.as_str(), i))
            .collect();
        Ok(Self {
            rank,
            used: BTreeSet::new(),
        })
    }

    fn position(&self, label: Option<&str>) -> Option<usize> {
        if self.rank.is_empty() {
            Some(0)
        } else {
            self.rank.get(label?).copied()
        }
    }
}

fn select(spec: &ExhibitSpec, rows: Vec<ExhibitSeries>) -> Result<Vec<ExhibitPanel>> {
    let mut variables = Selector::new(spec.variables.as_deref())?;
    let mut shocks = Selector::new(spec.shocks.as_deref())?;
    let mut groups = Selector::new(spec.groups.as_deref())?;
    let mut selected = vec![];
    let mut identities = BTreeSet::new();
    for row in &rows {
        if !identities.insert(row.key()) {
            return Err(invalid("duplicate variable, shock and group"));
        }
    }
    for note in &spec.annotations {
        annotation(note)?;
        if note
            .variable
            .as_ref()
            .is_some_and(|name| !rows.iter().any(|s| &s.variable == name))
        {
            return Err(invalid("unknown variable in annotation"));
        }
    }
    drop(identities);
    for row in rows {
        let (v, s, g) = row.key();
        if let (Some(a), Some(b), Some(c)) = (
            variables.position(Some(v)),
            shocks.position(s),
            groups.position(g),
        ) {
            if let Some(level) = spec.level
                && row.band.as_ref().and_then(|band| band.level) != Some(level)
            {
                return Err(invalid(
                    "requested coverage does not match the stored limits",
                ));
            }
            variables.used.insert(a);
            shocks.used.insert(b);
            groups.used.insert(c);
            let order = match spec.panels {
                ExhibitGrouping::Shock => (b, a, c),
                ExhibitGrouping::Group => (c, a, b),
                _ => (a, b, c),
            };
            selected.push((order, row));
        }
    }
    for filter in [variables, shocks, groups] {
        if filter.used.len() < filter.rank.len() {
            return Err(invalid(
                "unknown or unsupported variable, shock or group selection",
            ));
        }
    }
    selected.sort_by_key(|(order, _)| *order);
    let mut indices = BTreeMap::new();
    let mut panels = Vec::<ExhibitPanel>::new();
    for (_, row) in selected {
        if spec.panels == ExhibitGrouping::Overlay && !panels.is_empty() {
            panels[0].series.push(row);
            continue;
        }
        let name = row.panel_label(spec.panels, &spec.title)?;
        if spec.panels == ExhibitGrouping::Series && indices.contains_key(&name) {
            return Err(invalid("ambiguous composite series label"));
        }
        let i = *indices.entry(name.clone()).or_insert_with(|| {
            panels.push(ExhibitPanel {
                label: name,
                unit: row.unit.clone(),
                x_range: empty(),
                y_range: empty(),
                series: vec![],
                annotations: vec![],
            });
            panels.len() - 1
        });
        panels[i].series.push(row);
    }
    Ok(panels)
}

/// Prepare labelled panels without changing stored estimates or uncertainty.
///
/// # Arguments
///
/// * `spec` - Pair an [`crate::ExhibitData`] view with title, source and axis
///   labels in [`crate::ExhibitSpec`]. For explicit paths, supply one
///   [`crate::ExhibitSeries`] per distinct variable, shock and group, with
///   strictly increasing coordinates and equally long estimates and bound
///   arrays. Preserve missing points as nulls. Select labels in the desired
///   order or omit selectors for source order. Panels group by variable
///   unless overridden. Scale sharing is opt-in. Annotation positions use
///   the horizontal axis unit. All labels are plain Unicode for escaping
///   by the destination renderer.
///
/// # Returns
///
/// A validated [`crate::ExhibitFit`] of ordered panels and their axis
/// extents. Models keep their original coordinate conventions and coverage.
/// A requested level must already match every selected band. Shared vertical
/// scales require identical units across all panels. The host draws the
/// figure and preserves gaps in estimates and limits.
///
/// # Examples
///
/// Preserve a missing measurement in an explicit path with confidence limits.
///
/// ```
/// use finstack_quant_econ::{
///     ExhibitBand, ExhibitData, ExhibitGrouping, ExhibitInterval,
///     ExhibitSeries, ExhibitSpec, exhibit,
/// };
/// # fn main() -> finstack_quant_core::Result<()> {
/// let path = ExhibitSeries {
///     variable: "volume".into(), unit: "tonnes".into(), shock: None, group: None,
///     x: vec![1., 2., 3.], x_labels: None,
///     y: vec![Some(11.), None, Some(14.)],
///     band: Some(ExhibitBand {
///         kind: ExhibitInterval::Confidence, level: Some(0.90),
///         lower: vec![Some(10.), None, Some(12.)],
///         upper: vec![Some(12.), None, Some(16.)],
///     }),
/// };
/// let figure = exhibit(&ExhibitSpec {
///     title: "Reported volume".into(), source: "Illustrative estimates".into(),
///     x_label: "Period".into(), x_unit: "quarters".into(),
///     data: ExhibitData::Series(vec![path]), panels: ExhibitGrouping::Variable,
///     variables: None, groups: None, shocks: None, level: Some(0.90),
///     shared_x: false, shared_y: false, annotations: vec![],
/// })?;
/// let displayed = &figure.panels[0].series[0];
/// assert!(displayed.y[1].is_none());
/// assert_eq!(displayed.band.as_ref().and_then(|b| b.level), Some(0.90));
/// figure.validate()?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Rejects unknown selectors, inconsistent dimensions, nonfinite data, invalid
/// intervals, incompatible units or categories, malformed annotations and
/// requests exceeding the workspace limit.
pub fn exhibit(spec: &ExhibitSpec) -> Result<ExhibitFit> {
    for text in [&spec.title, &spec.source, &spec.x_label, &spec.x_unit] {
        label(text)?;
    }
    if let Some(level) = spec.level {
        check_level(level)?;
    }
    let (model, view, rows) = coordinates(&spec.data)?;
    check_series(&rows)?;
    let notes = note_bytes(&spec.annotations);
    let metadata = spec
        .title
        .len()
        .saturating_add(spec.source.len())
        .saturating_add(spec.x_label.len())
        .saturating_add(spec.x_unit.len());
    budget(0, 0, metadata.saturating_add(notes))?;
    check_work(
        rows.len().saturating_mul(spec.annotations.len()),
        "exhibit annotations",
    )?;
    let mut panels = select(spec, rows)?;
    budget(0, 0, panels.len().saturating_mul(notes))?;
    let scales = ranges(&panels, spec.shared_x, spec.shared_y)?;
    for (panel, (x, y)) in panels.iter_mut().zip(scales) {
        panel.x_range = x;
        panel.y_range = y;
        panel.annotations = spec
            .annotations
            .iter()
            .filter(|a| applies(panel, a))
            .cloned()
            .collect();
    }
    let fit = ExhibitFit {
        title: spec.title.clone(),
        source: spec.source.clone(),
        x_label: spec.x_label.clone(),
        x_unit: spec.x_unit.clone(),
        model: model.into(),
        view: view.into(),
        panels,
        shared_x: spec.shared_x,
        shared_y: spec.shared_y,
    };
    fit.validate()?;
    Ok(fit)
}
