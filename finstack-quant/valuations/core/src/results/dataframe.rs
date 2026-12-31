//! DataFrame export helpers for valuation results.
//!
//! Provides row-oriented helpers to convert valuation results into
//! flat, generic structures suitable for Polars/Pandas DataFrame
//! construction. No metric is special-cased: every entry in
//! [`ValuationResult::get_measures`] becomes a named column.

use super::ValuationResult;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};

/// Flat row representation of a [`ValuationResult`] for DataFrame export.
///
/// Keeps identifying/PV columns strictly separate from computed `measures` so
/// no custom metric key (for example `"pv"` or `"currency"`) can collide with
/// row identity fields.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuationRow {
    /// Instrument identifier.
    pub instrument_id: String,
    /// Valuation date (ISO 8601 format).
    pub as_of_date: String,
    /// Present value amount (in `currency`).
    pub pv: f64,
    /// Currency code.
    pub currency: String,
    /// All computed measures, keyed by metric id string.
    pub measures: IndexMap<String, f64>,
}

/// One measure of a [`ValuationResult`] in lossless tidy (long) form.
///
/// Carries the full canonical key, decoded base metric, ordered decoded
/// coordinates (empty for scalars, preserving empty coordinates where present),
/// optional unit family, and numeric value. `curve` and `bucket` are populated
/// only when unambiguous (`bucket` only for arity 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuationLongRow {
    /// Full canonical metric key (for example `bucketed_dv01::USD-OIS::10y`).
    pub key: String,
    /// Base metric name (`bucketed_dv01`, `pv01`, `dv01`).
    pub metric: String,
    /// Ordered decoded composite coordinates; empty for scalar metrics.
    pub coordinates: Vec<String>,
    /// First composite coordinate, usually a curve or surface id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<String>,
    /// Second composite coordinate when the measure has exactly two coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<String>,
    /// Unit family name when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Measure value in the unit documented for `metric`.
    pub value: f64,
}

impl ValuationResult {
    fn measure_to_long_row(
        base: crate::metrics::MetricId,
        id: &crate::metrics::MetricId,
        value: f64,
    ) -> ValuationLongRow {
        let coordinates = id.decode_components(&base).unwrap_or_default();
        let curve = coordinates.first().cloned();
        let bucket = (coordinates.len() == 2)
            .then(|| coordinates.get(1).cloned())
            .flatten();
        let unit = serde_json::to_value(id.unit())
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        ValuationLongRow {
            key: id.as_str().to_owned(),
            metric: base.to_string(),
            coordinates,
            curve,
            bucket,
            unit,
            value,
        }
    }

    /// Flatten every measure into one [`ValuationLongRow`] per key.
    ///
    /// Rows follow `measures` insertion order. This is the shape a risk desk
    /// consumes bucketed risk in: filter on `metric`, pivot on
    /// `curve`/`bucket`, or inspect lossless `key`/`coordinates`.
    pub fn to_long_rows(&self) -> Vec<ValuationLongRow> {
        self.get_measures()
            .iter()
            .map(|(id, &value)| Self::measure_to_long_row(id.base(), id, value))
            .collect()
    }

    /// Select composite rows for a base metric in the order of
    /// [`Self::metric_series`]: curve by curve, each curve's tenor buckets
    /// from the shortest to the longest.
    ///
    /// # Arguments
    ///
    /// * `base` - Exact base metric name, such as `bucketed_dv01`; scalar
    ///   entries and other bases are excluded, and an unknown name returns no rows.
    pub fn to_series_rows(&self, base: &str) -> Vec<ValuationLongRow> {
        let Ok(base) = base.parse::<crate::metrics::MetricId>() else {
            return Vec::new();
        };
        let unit = serde_json::to_value(base.unit())
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned));
        self.metric_series(&base)
            .into_iter()
            .filter_map(|(coordinates, value)| {
                let curve = coordinates.first()?.clone();
                let bucket = (coordinates.len() == 2)
                    .then(|| coordinates.get(1).cloned())
                    .flatten();
                let refs: Vec<&str> = coordinates.iter().map(String::as_str).collect();
                let key = crate::metrics::MetricId::composite(&base, &refs)
                    .as_str()
                    .to_owned();
                Some(ValuationLongRow {
                    key,
                    metric: base.to_string(),
                    coordinates,
                    curve: Some(curve),
                    bucket,
                    unit: unit.clone(),
                    value,
                })
            })
            .collect()
    }

    /// Export identity, present value and computed measures as a one-row table.
    ///
    /// Present value is the numeric amount in the row's currency. Measure
    /// names are literal metric keys, including any bucket or curve suffixes.
    ///
    /// # Errors
    ///
    /// Returns the table validation errors from [`Self::concat`].
    pub fn to_table(&self) -> Result<TableEnvelope> {
        Self::concat(std::iter::once(self))
    }

    /// Stack valuation results in input order, using the union of metric keys.
    ///
    /// The identifying fields are first, followed by the metric columns.
    /// Within each input row, new metric columns enter in lexical order.
    /// A metric absent from a result makes that cell null.
    ///
    /// # Arguments
    ///
    /// * `results` - Ordered valuations providing one row per result.
    ///   An empty iterator yields the four identity columns without rows.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a metric key collides with an identity
    /// column, or if the table rejects its columns.
    pub fn concat<'a>(results: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let rows: Vec<_> = results.into_iter().map(Self::to_row).collect();
        let mut columns = vec![
            TableColumn::new(
                "instrument_id",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.instrument_id.clone()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "as_of_date",
                TableColumnData::NullableString(
                    rows.iter()
                        .map(|row| Some(row.as_of_date.clone()))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "pv",
                TableColumnData::NullableFloat64(rows.iter().map(|row| Some(row.pv)).collect()),
            ),
            TableColumn::new(
                "currency",
                TableColumnData::NullableString(
                    rows.iter().map(|row| Some(row.currency.clone())).collect(),
                ),
            ),
        ];
        let mut metric_names = IndexSet::new();
        for row in &rows {
            let mut names: Vec<_> = row.measures.keys().map(String::as_str).collect();
            names.sort_unstable();
            metric_names.extend(names);
        }
        for name in metric_names {
            if matches!(name, "instrument_id" | "as_of_date" | "pv" | "currency") {
                return Err(Error::Validation(format!(
                    "valuation metric key {name:?} matches an identity column"
                )));
            }
            let values = rows
                .iter()
                .map(|row| row.measures.get(name).copied())
                .collect();
            columns.push(TableColumn::new(
                name,
                TableColumnData::NullableFloat64(values),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }

    /// Export every valuation measure as a row in the order it was calculated.
    ///
    /// Scalar measures have null curve and bucket columns.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table rejects its columns.
    pub fn to_long_table(&self) -> Result<TableEnvelope> {
        long_rows_to_table(self.to_long_rows())
    }

    /// Export the curve and bucket rows for one base metric.
    ///
    /// # Arguments
    ///
    /// * `base` - Exact base metric name such as `bucketed_dv01`. An unknown
    ///   base produces an empty table with the standard long-format columns.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table rejects its columns.
    pub fn metric_series_table(&self, base: &str) -> Result<TableEnvelope> {
        long_rows_to_table(self.to_series_rows(base))
    }

    /// Convert this result to a flat row for DataFrame export.
    ///
    /// All measures are emitted as named columns; no metric is
    /// hard-coded or renamed.
    pub fn to_row(&self) -> ValuationRow {
        let measures = self
            .get_measures()
            .iter()
            .map(|(id, &v)| (id.to_string(), v))
            .collect();
        ValuationRow {
            instrument_id: self.instrument_id.clone(),
            as_of_date: self.as_of.to_string(),
            pv: self.value.amount(),
            currency: self.value.currency().to_string(),
            measures,
        }
    }
}

fn long_rows_to_table(rows: Vec<ValuationLongRow>) -> Result<TableEnvelope> {
    let mut keys = Vec::with_capacity(rows.len());
    let mut metrics = Vec::with_capacity(rows.len());
    let mut curves = Vec::with_capacity(rows.len());
    let mut buckets = Vec::with_capacity(rows.len());
    let mut units = Vec::with_capacity(rows.len());
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        keys.push(Some(row.key));
        metrics.push(Some(row.metric));
        curves.push(row.curve);
        buckets.push(row.bucket);
        units.push(row.unit);
        values.push(Some(row.value));
    }
    TableEnvelope::new(
        vec![
            TableColumn::new("key", TableColumnData::NullableString(keys)),
            TableColumn::new("metric", TableColumnData::NullableString(metrics)),
            TableColumn::new("curve", TableColumnData::NullableString(curves)),
            TableColumn::new("bucket", TableColumnData::NullableString(buckets)),
            TableColumn::new("unit", TableColumnData::NullableString(units)),
            TableColumn::new("value", TableColumnData::NullableFloat64(values)),
        ],
        Default::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::MetricId;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::money::Money;
    use indexmap::IndexMap;

    fn jan15() -> Date {
        Date::from_calendar_date(2025, time::Month::January, 15).expect("valid date")
    }

    #[test]
    fn series_rows_order_each_curves_buckets_by_tenor() {
        let base = MetricId::custom("bucketed_cs01");
        let mut measures = IndexMap::new();
        for (curve, bucket, value) in [
            ("ACME", "10y", 3.0),
            ("ACME", "1y", 1.0),
            ("BETA", "6m", 4.0),
            ("ACME", "5y", 2.0),
        ] {
            measures.insert(MetricId::composite(&base, &[curve, bucket]), value);
        }
        let result = ValuationResult::stamped(
            "CDS",
            jan15(),
            Money::new(0.0, Currency::USD).expect("valid money fixture"),
        )
        .with_measures(measures)
        .expect("finite measures");
        let rows = result.to_series_rows("bucketed_cs01");
        let order: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| {
                (
                    r.curve.as_deref().unwrap_or_default(),
                    r.bucket.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                ("ACME", "1y"),
                ("ACME", "5y"),
                ("ACME", "10y"),
                ("BETA", "6m")
            ]
        );
    }

    #[test]
    fn to_row_carries_identity_and_all_measures() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Dv01, 1250.0);
        measures.insert(MetricId::Convexity, 125.5);
        measures.insert(MetricId::Ytm, 0.0425);

        let result = ValuationResult::stamped(
            "BOND-001",
            jan15(),
            Money::new(1_042_315.67, Currency::USD).expect("valid money fixture"),
        )
        .with_measures(measures)
        .expect("finite measures");

        let row = result.to_row();

        assert_eq!(row.instrument_id, "BOND-001");
        assert_eq!(row.currency, "USD");
        assert_eq!(row.as_of_date, "2025-01-15");
        assert!((row.pv - 1_042_315.67).abs() < 0.01);
        assert_eq!(row.measures.get("dv01"), Some(&1250.0));
        assert_eq!(row.measures.get("convexity"), Some(&125.5));
        assert_eq!(row.measures.get("ytm"), Some(&0.0425));
        assert!(row.measures.get("duration_mod").is_none());
    }

    #[test]
    fn stacked_tables_preserve_row_order_and_missing_metric_cells() {
        let pv = Money::from((1_i64, Currency::USD));
        let first = ValuationResult::stamped("FIRST", jan15(), pv)
            .with_measures(IndexMap::from([
                (MetricId::Ytm, 0.05),
                (MetricId::Dv01, 1.0),
            ]))
            .expect("finite measures");
        let second = ValuationResult::stamped("SECOND", jan15(), pv)
            .with_measures(IndexMap::from([
                (MetricId::Convexity, 2.0),
                (MetricId::Dv01, 3.0),
            ]))
            .expect("finite measures");
        let table = ValuationResult::concat([&first, &second]).expect("valid result table");

        assert_eq!(
            table
                .get_columns()
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>(),
            [
                "instrument_id",
                "as_of_date",
                "pv",
                "currency",
                "dv01",
                "ytm",
                "convexity"
            ],
        );
        assert_eq!(
            table.column("instrument_id").map(|column| &column.data),
            Some(&TableColumnData::NullableString(vec![
                Some("FIRST".into()),
                Some("SECOND".into())
            ])),
        );
        assert_eq!(
            table.column("ytm").map(|column| &column.data),
            Some(&TableColumnData::NullableFloat64(vec![Some(0.05), None])),
        );
        assert_eq!(
            table.column("convexity").map(|column| &column.data),
            Some(&TableColumnData::NullableFloat64(vec![None, Some(2.0)])),
        );
    }

    #[test]
    fn to_long_rows_decodes_composite_coordinates() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Dv01, 1.0);
        measures.insert(MetricId::composite(&MetricId::Pv01, &["USD-OIS"]), 2.0);
        measures.insert(
            MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "10y"]),
            3.0,
        );
        measures.insert(
            MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "5y"]),
            4.0,
        );
        let rows = ValuationResult::stamped("L", jan15(), Money::from((1_i64, Currency::USD)))
            .with_measures(measures)
            .expect("finite measures")
            .to_long_rows();

        let shape = |row: &ValuationLongRow| {
            (
                row.key.clone(),
                row.metric.clone(),
                row.coordinates.clone(),
                row.curve.clone(),
                row.bucket.clone(),
                row.value,
            )
        };
        assert_eq!(rows.len(), 4);
        assert_eq!(
            shape(&rows[0]),
            ("dv01".into(), "dv01".into(), vec![], None, None, 1.0)
        );
        assert_eq!(
            shape(&rows[1]),
            (
                "pv01::USD-OIS".into(),
                "pv01".into(),
                vec!["USD-OIS".into()],
                Some("USD-OIS".into()),
                None,
                2.0
            )
        );
        assert_eq!(
            shape(&rows[2]),
            (
                "bucketed_dv01::USD-OIS::10y".into(),
                "bucketed_dv01".into(),
                vec!["USD-OIS".into(), "10y".into()],
                Some("USD-OIS".into()),
                Some("10y".into()),
                3.0
            )
        );
        assert_eq!(
            shape(&rows[3]),
            (
                "bucketed_dv01::USD-OIS::5y".into(),
                "bucketed_dv01".into(),
                vec!["USD-OIS".into(), "5y".into()],
                Some("USD-OIS".into()),
                Some("5y".into()),
                4.0
            )
        );
    }

    #[test]
    fn to_long_rows_preserves_distinct_three_coordinate_tuples() {
        let mut measures = IndexMap::new();
        let k1 = MetricId::composite(&MetricId::BucketedDv01, &["USD", "a::b", "c"]);
        let k2 = MetricId::composite(&MetricId::BucketedDv01, &["USD", "a", "b::c"]);
        measures.insert(k1, 1.0);
        measures.insert(k2, 2.0);
        let rows = ValuationResult::stamped("L3", jan15(), Money::from((1_i64, Currency::USD)))
            .with_measures(measures)
            .expect("finite measures")
            .to_long_rows();

        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0].key, rows[1].key);
        assert_eq!(rows[0].coordinates, vec!["USD", "a::b", "c"]);
        assert_eq!(rows[1].coordinates, vec!["USD", "a", "b::c"]);
        assert_eq!(rows[0].bucket, None);
        assert_eq!(rows[1].bucket, None);
    }

    #[test]
    fn to_row_preserves_measure_insertion_order() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Ytm, 0.05);
        measures.insert(MetricId::Dv01, 100.0);
        measures.insert(MetricId::Convexity, 12.3);

        let result =
            ValuationResult::stamped("BOND-ORDER", jan15(), Money::from((1_i64, Currency::USD)))
                .with_measures(measures)
                .expect("finite measures");

        let row = result.to_row();
        let keys: Vec<&str> = row.measures.keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["ytm", "dv01", "convexity"]);
    }

    #[test]
    fn row_serde_isolates_measures_from_identity_fields() {
        let mut measures = IndexMap::new();
        measures.insert(MetricId::Dv01, 500.0);
        measures.insert(MetricId::custom("pv"), 999.0);

        let row = ValuationResult::stamped(
            "BOND-SERDE",
            jan15(),
            Money::from((1_000_000_i64, Currency::USD)),
        )
        .with_measures(measures)
        .expect("finite measures")
        .to_row();

        let json = serde_json::to_string(&row).expect("should serialize");
        let back: ValuationRow = serde_json::from_str(&json).expect("should deserialize");
        assert_eq!(back.instrument_id, "BOND-SERDE");
        assert_eq!(back.pv, 1_000_000.0);
        assert_eq!(back.measures.get("dv01"), Some(&500.0));
        assert_eq!(back.measures.get("pv"), Some(&999.0));
    }

    #[test]
    // schema-rejection-test
    fn valuation_long_row_rejects_unknown_fields() {
        let mut json = serde_json::to_value(ValuationLongRow {
            key: "dv01".to_string(),
            metric: "dv01".to_string(),
            coordinates: Vec::new(),
            curve: None,
            bucket: None,
            unit: Some("currency".to_string()),
            value: 10.0,
        })
        .expect("serialize");
        json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<ValuationLongRow>(json).is_err());
    }
}
