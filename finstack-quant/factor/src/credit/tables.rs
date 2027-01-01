//! Canonical columnar projections for credit factor model and decomposition outputs.

use super::decomposition::{LevelsAtDate, PeriodDecomposition};
use super::hierarchy::{CreditFactorModel, HierarchyDimension, dimension_key};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::{serde_label, serde_tag};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

impl CreditFactorModel {
    /// Export issuer beta rows with their calibration labels and fit statistics.
    ///
    /// Rows follow stored issuer order. Tags, level betas and loading decisions
    /// use compact JSON. Residual volatility sources use the variant name.
    /// Missing fit statistics and durations are null cells.
    ///
    /// # Errors
    ///
    /// Returns an error when the current model is invalid, a calibration
    /// label has no string wire form or a column cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let count = self.issuer_betas.len();
        let mut ids = Vec::with_capacity(count);
        let mut tags = Vec::with_capacity(count);
        let mut modes = Vec::with_capacity(count);
        let mut beta_pc = Vec::with_capacity(count);
        let mut beta_levels = Vec::with_capacity(count);
        let mut loadings = Vec::with_capacity(count);
        let mut adder_at_anchor = Vec::with_capacity(count);
        let mut adder_vol_annualized = Vec::with_capacity(count);
        let mut adder_vol_source = Vec::with_capacity(count);
        let mut r_squared = Vec::with_capacity(count);
        let mut n_obs = Vec::with_capacity(count);
        let mut spread_duration = Vec::with_capacity(count);

        for row in &self.issuer_betas {
            ids.push(Some(row.issuer_id.as_str().to_owned()));
            tags.push(Some(json_text(&row.tags)?));
            modes.push(Some(serde_label(&row.mode)?));
            beta_pc.push(Some(row.betas.pc));
            beta_levels.push(Some(json_text(&row.betas.levels)?));
            loadings.push(Some(json_text(&row.loadings)?));
            adder_at_anchor.push(Some(row.adder_at_anchor));
            adder_vol_annualized.push(Some(row.adder_vol_annualized));
            adder_vol_source.push(Some(serde_tag(&row.adder_vol_source)?));
            r_squared.push(row.fit_quality.as_ref().map(|fit| fit.r_squared));
            n_obs.push(row.fit_quality.as_ref().map(|fit| fit.n_obs as f64));
            spread_duration.push(row.spread_duration);
        }

        TableEnvelope::new(
            vec![
                TableColumn::new("issuer_id", TableColumnData::NullableString(ids)),
                TableColumn::new("tags", TableColumnData::NullableString(tags)),
                TableColumn::new("mode", TableColumnData::NullableString(modes)),
                TableColumn::new("beta_pc", TableColumnData::NullableFloat64(beta_pc)),
                TableColumn::new("beta_levels", TableColumnData::NullableString(beta_levels)),
                TableColumn::new("loadings", TableColumnData::NullableString(loadings)),
                TableColumn::new(
                    "adder_at_anchor",
                    TableColumnData::NullableFloat64(adder_at_anchor),
                ),
                TableColumn::new(
                    "adder_vol_annualized",
                    TableColumnData::NullableFloat64(adder_vol_annualized),
                ),
                TableColumn::new(
                    "adder_vol_source",
                    TableColumnData::NullableString(adder_vol_source),
                ),
                TableColumn::new("r_squared", TableColumnData::NullableFloat64(r_squared)),
                TableColumn::new("n_obs", TableColumnData::NullableFloat64(n_obs)),
                TableColumn::new(
                    "spread_duration",
                    TableColumnData::NullableFloat64(spread_duration),
                ),
            ],
            Default::default(),
        )
    }
}

impl LevelsAtDate {
    /// Export bucket values in hierarchy level order and sorted bucket order.
    ///
    /// The date is ISO text and bucket values are expressed in basis points.
    ///
    /// # Errors
    ///
    /// Rejects invalid current state, level indices outside the signed
    /// 64-bit range and errors constructing columns.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let buckets = BucketColumns::project(
            self.by_level
                .iter()
                .map(|level| (level.level_index, &level.dimension, &level.values)),
        )?;
        let mut columns = vec![date_column("date", self.date, buckets.values.len())];
        columns.extend(buckets.into_columns("value"));
        TableEnvelope::new(columns, Default::default())
    }
}

impl PeriodDecomposition {
    /// Export bucket deltas in hierarchy level order and sorted bucket order.
    ///
    /// The earlier and later dates are ISO text. Bucket deltas are expressed
    /// in basis points.
    ///
    /// # Errors
    ///
    /// Rejects invalid current state, level indices outside the signed
    /// 64-bit range and errors constructing columns.
    pub fn to_level_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let buckets = BucketColumns::project(
            self.by_level
                .iter()
                .map(|level| (level.level_index, &level.dimension, &level.deltas)),
        )?;
        let count = buckets.values.len();
        let mut columns = vec![
            date_column("from_date", self.from, count),
            date_column("to_date", self.to, count),
        ];
        columns.extend(buckets.into_columns("delta"));
        TableEnvelope::new(columns, Default::default())
    }

    /// Export issuer adder deltas in sorted issuer order.
    ///
    /// The earlier and later dates are ISO text. Issuer adder deltas are
    /// expressed in basis points.
    ///
    /// # Errors
    ///
    /// Rejects invalid current state and errors constructing columns.
    pub fn to_adder_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let count = self.d_adder.len();
        TableEnvelope::new(
            vec![
                date_column("from_date", self.from, count),
                date_column("to_date", self.to, count),
                TableColumn::new(
                    "issuer_id",
                    TableColumnData::NullableString(
                        self.d_adder
                            .keys()
                            .map(|id| Some(id.as_str().to_owned()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "d_adder",
                    TableColumnData::NullableFloat64(
                        self.d_adder.values().copied().map(Some).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

#[derive(Default)]
struct BucketColumns {
    indices: Vec<Option<i64>>,
    dimensions: Vec<Option<String>>,
    names: Vec<Option<String>>,
    values: Vec<Option<f64>>,
}

impl BucketColumns {
    fn project<'a>(
        levels: impl IntoIterator<Item = (usize, &'a HierarchyDimension, &'a BTreeMap<String, f64>)>,
    ) -> Result<Self> {
        let mut columns = Self::default();
        for (index, dimension, buckets) in levels {
            for (name, value) in buckets {
                let index = i64::try_from(index).map_err(|_| {
                    Error::Validation(format!(
                        "column 'level_index' expected int64 or null, got {index}"
                    ))
                })?;
                columns.indices.push(Some(index));
                columns
                    .dimensions
                    .push(Some(dimension_key(dimension).to_owned()));
                columns.names.push(Some(name.clone()));
                columns.values.push(Some(*value));
            }
        }
        Ok(columns)
    }

    fn into_columns(self, value_name: &str) -> [TableColumn; 4] {
        [
            TableColumn::new("level_index", TableColumnData::NullableInt64(self.indices)),
            TableColumn::new(
                "dimension",
                TableColumnData::NullableString(self.dimensions),
            ),
            TableColumn::new("bucket", TableColumnData::NullableString(self.names)),
            TableColumn::new(value_name, TableColumnData::NullableFloat64(self.values)),
        ]
    }
}

fn date_column(name: &str, date: finstack_quant_core::dates::Date, count: usize) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableString(vec![Some(date.to_string()); count]),
    )
}

fn json_text(value: &impl serde::Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|error| Error::Validation(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credit::calibration::{
        BucketSizeThresholds, BucketWeighting, CovarianceStrategy, CreditCalibrationConfig,
        CreditCalibrationInputs, CreditCalibrator, GenericFactorSeries, HistoryPanel,
        IssuerTagPanel, monthly_config,
    };
    use crate::credit::decomposition::{decompose_levels, decompose_period};
    use crate::credit::hierarchy::{CreditHierarchySpec, GenericFactorSpec, IssuerTags};
    use finstack_quant_core::types::IssuerId;
    use time::macros::date;

    fn table_model(levels: Vec<HierarchyDimension>, thresholds: Vec<usize>) -> CreditFactorModel {
        let a = IssuerId::new("A");
        let b = IssuerId::new("B");
        let tags = |name: &str| {
            IssuerTags(BTreeMap::from([
                ("rating".into(), "IG".into()),
                ("region".into(), "EU".into()),
                ("custom".into(), name.into()),
            ]))
        };
        let mut inputs = CreditCalibrationInputs::from_panel(
            HistoryPanel {
                observation_cut: "close".into(),
                dates: vec![
                    date!(2024 - 04 - 30),
                    date!(2024 - 05 - 31),
                    date!(2024 - 06 - 30),
                ],
                spreads: BTreeMap::from([
                    (a.clone(), vec![Some(0.0103), Some(0.0104), Some(0.0103)]),
                    (b.clone(), vec![Some(0.0101), Some(0.0103), Some(0.0101)]),
                ]),
            },
            IssuerTagPanel {
                tags: BTreeMap::from([(a.clone(), tags("A")), (b.clone(), tags("B"))]),
            },
            GenericFactorSeries {
                observation_cut: "close".into(),
                spec: GenericFactorSpec {
                    name: "Index".into(),
                    series_id: "IG".into(),
                },
                values: vec![0.0100, 0.0101, 0.0100],
            },
            BTreeMap::new(),
        )
        .unwrap();
        // Singleton bucket residuals need explicit annual volatility sources.
        inputs.idiosyncratic_overrides = BTreeMap::from([(a, 0.001), (b, 0.001)]);
        CreditCalibrator::new(CreditCalibrationConfig {
            bucket_weighting: BucketWeighting::Equal,
            covariance_strategy: CovarianceStrategy::Diagonal,
            hierarchy: CreditHierarchySpec { levels },
            min_bucket_size_per_level: BucketSizeThresholds {
                per_level: thresholds,
            },
            ..monthly_config()
        })
        .calibrate(inputs)
        .unwrap()
    }

    fn june(model: &CreditFactorModel) -> LevelsAtDate {
        let spreads = BTreeMap::from([(IssuerId::new("B"), 0.0101), (IssuerId::new("A"), 0.0103)]);
        decompose_levels(model, &spreads, 0.0100, date!(2024 - 06 - 30), None).unwrap()
    }

    #[test]
    fn credit_bucket_table_preserves_order_and_rejects_invalid_state() {
        let model = table_model(
            vec![
                HierarchyDimension::Rating,
                HierarchyDimension::Region,
                HierarchyDimension::Custom("custom".into()),
            ],
            vec![3, 3, 1],
        );
        // The first two levels fold. Relative to a 100 bp index the two
        // singleton buckets at level two hold 3 and 1 bp respectively.
        let mut snapshot = june(&model);
        let table = snapshot.to_table().expect("bucket table");
        assert_eq!(
            table.get_columns(),
            vec![
                TableColumn::new(
                    "date",
                    TableColumnData::NullableString(vec![Some("2024-06-30".into()); 2])
                ),
                TableColumn::new(
                    "level_index",
                    TableColumnData::NullableInt64(vec![Some(2); 2])
                ),
                TableColumn::new(
                    "dimension",
                    TableColumnData::NullableString(vec![Some("custom".to_owned()); 2]),
                ),
                TableColumn::new(
                    "bucket",
                    TableColumnData::NullableString(vec![
                        Some("IG.EU.A".to_owned()),
                        Some("IG.EU.B".to_owned())
                    ]),
                ),
                TableColumn::new(
                    "value",
                    TableColumnData::NullableFloat64(vec![Some(3.0), Some(1.0)])
                ),
            ],
        );
        snapshot.by_level[2]
            .values
            .insert("IG.EU.A".into(), f64::NAN);
        assert!(
            snapshot
                .to_table()
                .unwrap_err()
                .to_string()
                .contains("finite")
        );
        let mut invalid_shape = june(&model);
        invalid_shape.by_level.drain(..2);
        invalid_shape.by_level[0].values =
            BTreeMap::from([("A".into(), f64::NAN), ("B".into(), 1.)]);
        invalid_shape.issuers.clear();
        invalid_shape.adder.clear();
        assert!(invalid_shape.to_table().is_err());
    }

    #[test]
    fn credit_delta_tables_keep_declared_schema_and_issuer_order() {
        let model = table_model(vec![], vec![]);
        let from = june(&model);
        // No bucket factors and an unchanged generic. A widens from 103 to
        // 105 bp and B tightens from 101 to 100 bp.
        let spreads = BTreeMap::from([(IssuerId::new("B"), 0.0100), (IssuerId::new("A"), 0.0105)]);
        let to = decompose_levels(&model, &spreads, 0.0100, date!(2024 - 07 - 01), None).unwrap();
        let mut deltas = decompose_period(&from, &to).unwrap();
        let level = deltas.to_level_table().expect("empty level table");
        assert_eq!(level.get_row_count(), 0);
        assert_eq!(
            level
                .get_columns()
                .iter()
                .map(|column| column.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "from_date",
                "to_date",
                "level_index",
                "dimension",
                "bucket",
                "delta"
            ],
        );
        let adder = deltas.to_adder_table().expect("adder table");
        assert_eq!(
            adder.get_columns(),
            vec![
                TableColumn::new(
                    "from_date",
                    TableColumnData::NullableString(vec![Some("2024-06-30".into()); 2])
                ),
                TableColumn::new(
                    "to_date",
                    TableColumnData::NullableString(vec![Some("2024-07-01".into()); 2])
                ),
                TableColumn::new(
                    "issuer_id",
                    TableColumnData::NullableString(vec![
                        Some("A".to_owned()),
                        Some("B".to_owned())
                    ]),
                ),
                TableColumn::new(
                    "d_adder",
                    TableColumnData::NullableFloat64(vec![Some(2.0), Some(-1.0)])
                ),
            ],
        );
        deltas.d_adder.insert(IssuerId::new("B"), f64::INFINITY);
        assert!(deltas.to_level_table().is_err());
        assert!(deltas.to_adder_table().is_err());
    }
}
