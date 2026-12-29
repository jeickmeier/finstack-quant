//! Relative value report: the comps table, peer statistics, regression scatter
//! and composite rich/cheap score of one subject against its filtered peers, in
//! one result.

use super::multiples::compute_multiple;
use super::peer_set::{PeerFilter, PeerSet};
#[cfg(doc)]
use super::scoring::score_relative_value;
use super::scoring::{
    DimensionEvaluation, DimensionExclusion, MetricExtractor, RelativeValueResult, ScoreDirection,
    ScoringDimension, composite_score, evaluate_dimension, is_finite_score,
    validate_dimension_weights,
};
use super::stats::{PeerStats, RegressionResult, peer_stats, percentile_rank, z_score};
use super::types::{CompanyId, CompanyMetrics, Multiple, PeriodBasis};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Request for [`relative_value_report`].
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValueReportConfig {
    /// Screen applied to the universe. Omitted, every other company is a peer.
    /// Any [`PeerFilter`] field may be omitted, meaning no constraint on it; an
    /// unknown field is rejected.
    #[serde(default)]
    pub filter: PeerFilter,
    /// Period basis the supplied metrics are stated on. It labels the report;
    /// the metrics are used as given.
    pub period_basis: PeriodBasis,
    /// Scoring dimensions, in the order the report returns them. May be empty
    /// when `multiples` is not.
    pub dimensions: Vec<ScoringDimension>,
    /// Columns of the comps table, in the order the report returns them. May be
    /// empty when `dimensions` is not.
    pub multiples: Vec<Multiple>,
}

/// One company's row in the comps table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValueCompany {
    /// Company identifier.
    pub id: CompanyId,
    /// Whether this row is the subject.
    pub is_subject: bool,
    /// One value per configured multiple, in config order; `None` when an input
    /// is missing, the denominator is not positive or the value is non-finite.
    pub values: Vec<Option<f64>>,
}

/// One column of the comps table, summarised over the peers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValueMultiple {
    /// The multiple.
    pub multiple: Multiple,
    /// Subject's value; `None` when it cannot be computed.
    pub subject_value: Option<f64>,
    /// Statistics of the peers' computable values; `None` when no peer has one.
    pub peer_stats: Option<PeerStats>,
    /// Share of those peer values at or below the subject's, from 0 to 1;
    /// `None` without a subject value or peer values.
    pub percentile: Option<f64>,
    /// Subject's z-score within those peer values; `None` without a subject
    /// value, with fewer than two peer values or when they do not differ.
    pub z_score: Option<f64>,
}

/// One company on a dimension's regression scatter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValuePoint {
    /// Company identifier.
    pub company_id: CompanyId,
    /// Whether this point is the subject's.
    pub is_subject: bool,
    /// X metric.
    pub x: f64,
    /// Y metric.
    pub y: f64,
    /// `intercept + slope * x` of the dimension's regression; `None` without a
    /// regression.
    pub fitted_y: Option<f64>,
}

/// One configured scoring dimension, used by the composite or not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValueDimension {
    /// Dimension label.
    pub label: String,
    /// Configured weight, not normalized.
    pub weight: f64,
    /// Rich/cheap sign convention of the Y metric.
    pub direction: ScoreDirection,
    /// Y metric extractor.
    pub y: MetricExtractor,
    /// X metric extractor; `None` for a dimension scored on its peer
    /// distribution.
    pub x: Option<MetricExtractor>,
    /// Subject's Y metric; `None` when missing or non-finite.
    pub subject_y: Option<f64>,
    /// Subject's X metric; `None` without an X extractor or when missing or
    /// non-finite.
    pub subject_x: Option<f64>,
    /// Statistics of Y over every peer that has it, including peers missing X;
    /// `None` when no peer has it.
    pub peer_stats: Option<PeerStats>,
    /// Share of those peer Y values at or below the subject's, from 0 to 1.
    pub percentile: Option<f64>,
    /// Subject's raw z-score within those peer Y values, before the direction
    /// convention is applied.
    pub z_score: Option<f64>,
    /// Fit of Y on X over the peers that have both, evaluated at the subject:
    /// `fitted_value` is the subject's fitted Y and `residual` its actual less
    /// fitted, in Y units. `None` without an X extractor, without both subject
    /// metrics, or when it cannot be fitted. It can be present on an excluded
    /// dimension.
    pub regression: Option<RegressionResult>,
    /// What this dimension contributes to the composite, positive meaning cheap:
    /// the standardized regression residual, or the z-score without an X
    /// extractor, with the sign set by `direction`. `None` when excluded.
    pub signal: Option<f64>,
    /// Why the composite leaves this dimension out; `None` when it is used.
    pub excluded_reason: Option<DimensionExclusion>,
    /// Regression scatter: the subject first when it has both metrics, then
    /// every peer with both metrics in universe order. Empty without an X
    /// extractor.
    pub points: Vec<RelativeValuePoint>,
}

/// Why a [`RelativeValueReport`] has no composite score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompositeExclusion {
    /// The config has no dimensions.
    NoDimensions,
    /// Every configured dimension is excluded; each says why.
    NoUsableDimension,
    /// Some but not all positive-weight dimensions supplied usable evidence.
    IncompleteDimensions,
    /// Usable dimensions combine to a value too large to represent.
    NonFiniteScore,
}

/// Comps table, peer statistics, regression scatter and composite score of one
/// subject. Returned by [`relative_value_report`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelativeValueReport {
    /// Subject company identifier.
    pub subject_id: CompanyId,
    /// Period basis from the config.
    pub period_basis: PeriodBasis,
    /// Number of peers, excluding the subject.
    pub peer_count: usize,
    /// Universe members the filter dropped, not counting the subject.
    pub excluded_count: usize,
    /// Comps table: the subject first, then the peers in universe order.
    pub companies: Vec<RelativeValueCompany>,
    /// One entry per configured multiple, in config order.
    pub multiples: Vec<RelativeValueMultiple>,
    /// One entry per configured dimension, in config order, including excluded
    /// ones.
    pub dimensions: Vec<RelativeValueDimension>,
    /// Result of [`score_relative_value`] over the same peers and dimensions;
    /// `None` when `composite_excluded_reason` is set.
    pub composite: Option<RelativeValueResult>,
    /// Why there is no composite; `None` when there is one.
    pub composite_excluded_reason: Option<CompositeExclusion>,
}

impl RelativeValueReport {
    /// Export the comps table, one row per company in
    /// [`companies`](Self::companies) order, as a [`TableEnvelope`].
    ///
    /// Columns: `id` (string), `is_subject` (bool), then one nullable float
    /// column per multiple named by its wire form (`ev_ebitda`, `pe`, ...), in
    /// [`multiples`](Self::multiples) order.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a multiple appears twice, or a company
    /// row does not hold one value per multiple.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.companies;
        let mut columns = vec![
            TableColumn::new(
                "id",
                TableColumnData::String(rows.iter().map(|c| c.id.as_str().to_string()).collect()),
            ),
            TableColumn::new(
                "is_subject",
                TableColumnData::Boolean(rows.iter().map(|c| c.is_subject).collect()),
            ),
        ];
        for (index, column) in self.multiples.iter().enumerate() {
            let values = rows
                .iter()
                .map(|company| {
                    company.values.get(index).copied().ok_or_else(|| {
                        Error::Validation(format!(
                            "company '{}' has no value for multiple '{}'",
                            company.id.as_str(),
                            column.multiple.as_str()
                        ))
                    })
                })
                .collect::<Result<_>>()?;
            columns.push(TableColumn::new(
                column.multiple.as_str(),
                TableColumnData::NullableFloat64(values),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

/// Compare one subject with its filtered peers: comps table, peer statistics,
/// regression scatter and composite rich/cheap score in one result.
///
/// Composes [`PeerSet::from_universe`], [`compute_multiple`], [`peer_stats`],
/// [`percentile_rank`], [`z_score`], the per-dimension evaluation of
/// [`score_relative_value`] and that function itself, so a used dimension and
/// the composite are exactly what `score_relative_value` returns on the same
/// inputs. Where that function fails because no dimension is usable, this one
/// still returns the table, with `composite` set to `None`.
///
/// Monetary metrics carry no currency, so every company's must already be in
/// one currency: normalization is the caller's. Duplicate peer IDs are rejected.
///
/// # Arguments
///
/// * `subject` - Company being evaluated. Its metrics are used as given and it
///   need not be in `universe`.
/// * `universe` - Candidate peers in the order the report returns them. A member
///   with the subject's id is never a peer and does not count as excluded.
/// * `config` - Filter, period basis, scoring dimensions (weights finite and
///   non-negative; zero disables a dimension) and the multiples to tabulate.
///
/// # Returns
///
/// The report: the subject first in `companies`, multiples and dimensions in
/// config order, and each dimension's exclusion reason when it has one.
///
/// # Errors
///
/// Returns a validation error when `config.dimensions` and `config.multiples`
/// are both empty, a dimension weight is negative or non-finite, or a
/// non-subject candidate ID is repeated.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_statements_analytics::analysis::{
///     relative_value_report, CompanyMetrics, MetricExtractor, Multiple, PeerFilter, PeriodBasis,
///     RelativeValueReportConfig, ScoreDirection, ScoringDimension,
/// };
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let company = |id: &str, leverage: f64, oas_bp: f64| {
///     let mut metrics = CompanyMetrics::new(id);
///     metrics.leverage = Some(leverage);
///     metrics.oas_bp = Some(oas_bp);
///     metrics
/// };
/// let universe = [
///     company("P1", 1.0, 100.0),
///     company("P2", 2.0, 200.0),
///     company("P3", 3.0, 310.0),
///     company("P4", 4.0, 380.0),
/// ];
/// let report = relative_value_report(
///     &company("SUBJECT", 2.5, 300.0),
///     &universe,
///     &RelativeValueReportConfig {
///         filter: PeerFilter::default(),
///         period_basis: PeriodBasis::Ltm,
///         dimensions: vec![ScoringDimension {
///             label: "Spread vs Leverage".to_string(),
///             y_extractor: MetricExtractor::Named("oas_bp".to_string()),
///             x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
///             weight: 1.0,
///             direction: ScoreDirection::HigherIsCheap,
///         }],
///         multiples: vec![Multiple::SpreadPerTurn],
///     },
/// )?;
/// assert_eq!(report.companies[0].values, vec![Some(120.0)]); // 300 / 2.5
/// let p1 = &report.dimensions[0].points[1];
/// assert!((p1.fitted_y.unwrap() - 105.0).abs() < 1e-9); // 10 + 95 * 1
/// // Subject residual 52.5 bp, peer sample variance 350/3.
/// assert!((report.composite.unwrap().composite_score-4.860555523805895).abs()<1e-9);
/// # Ok(())
/// # }
/// ```
pub fn relative_value_report(
    subject: &CompanyMetrics,
    universe: &[CompanyMetrics],
    config: &RelativeValueReportConfig,
) -> Result<RelativeValueReport> {
    if config.dimensions.is_empty() && config.multiples.is_empty() {
        return Err(Error::Validation(
            "a relative value report needs at least one scoring dimension or multiple".into(),
        ));
    }
    validate_dimension_weights(&config.dimensions)?;

    let (peer_set, excluded_count) = PeerSet::from_universe(
        subject.clone(),
        universe,
        &config.filter,
        config.period_basis.clone(),
    )?;

    let companies = std::iter::once(subject)
        .chain(&peer_set.peers)
        .enumerate()
        .map(|(index, company)| RelativeValueCompany {
            id: company.id.clone(),
            is_subject: index == 0,
            values: config
                .multiples
                .iter()
                .map(|&multiple| compute_multiple(company, multiple))
                .collect(),
        })
        .collect();
    let multiples = config
        .multiples
        .iter()
        .map(|&multiple| multiple_summary(&peer_set, multiple))
        .collect();
    let evaluations: Vec<_> = config
        .dimensions
        .iter()
        .map(|dim| evaluate_dimension(&peer_set, dim))
        .collect();
    let dimensions = config
        .dimensions
        .iter()
        .zip(&evaluations)
        .map(|(dim, evaluation)| dimension_row(&peer_set, dim, evaluation))
        .collect();

    let (composite, composite_excluded_reason) =
        if config.dimensions.is_empty() {
            (None, Some(CompositeExclusion::NoDimensions))
        } else {
            match composite_score(&peer_set, &config.dimensions, &evaluations) {
                None => {
                    let has_usable_dimension = config.dimensions.iter().zip(&evaluations).any(
                        |(dimension, evaluation)| {
                            dimension.weight > 0.0 && evaluation.signal.is_some()
                        },
                    );
                    let reason = if has_usable_dimension {
                        CompositeExclusion::IncompleteDimensions
                    } else {
                        CompositeExclusion::NoUsableDimension
                    };
                    (None, Some(reason))
                }
                Some(result) if is_finite_score(&result) => (Some(result), None),
                Some(_) => (None, Some(CompositeExclusion::NonFiniteScore)),
            }
        };

    Ok(RelativeValueReport {
        subject_id: subject.id.clone(),
        period_basis: config.period_basis.clone(),
        peer_count: peer_set.peer_count(),
        excluded_count,
        companies,
        multiples,
        dimensions,
        composite,
        composite_excluded_reason,
    })
}

/// Summarise one multiple over the peers and place the subject within them.
fn multiple_summary(peer_set: &PeerSet, multiple: Multiple) -> RelativeValueMultiple {
    let subject_value = compute_multiple(&peer_set.subject, multiple);
    let peer_values: Vec<f64> = peer_set
        .peers
        .iter()
        .filter_map(|peer| compute_multiple(peer, multiple))
        .collect();
    RelativeValueMultiple {
        multiple,
        subject_value,
        peer_stats: peer_stats(&peer_values),
        percentile: subject_value.and_then(|value| percentile_rank(&peer_values, value)),
        z_score: subject_value.and_then(|value| z_score(&peer_values, value)),
    }
}

/// Report one dimension from its shared evaluation, adding the scatter points.
fn dimension_row(
    peer_set: &PeerSet,
    dim: &ScoringDimension,
    evaluation: &DimensionEvaluation<'_>,
) -> RelativeValueDimension {
    let fitted = |x: f64| {
        evaluation
            .regression
            .as_ref()
            .map(|reg| reg.intercept + reg.slope * x)
            .filter(|value| value.is_finite())
    };
    let subject_point = evaluation.subject_x.zip(evaluation.subject_y);
    let points = subject_point
        .map(|(x, y)| (&peer_set.subject.id, true, x, y))
        .into_iter()
        .chain(
            evaluation
                .peer_pairs
                .iter()
                .map(|&(id, x, y)| (id, false, x, y)),
        )
        .map(|(id, is_subject, x, y)| RelativeValuePoint {
            company_id: id.clone(),
            is_subject,
            x,
            y,
            fitted_y: fitted(x),
        })
        .collect();
    RelativeValueDimension {
        label: dim.label.clone(),
        weight: dim.weight,
        direction: dim.direction,
        y: dim.y_extractor.clone(),
        x: dim.x_extractor.clone(),
        subject_y: evaluation.subject_y,
        subject_x: evaluation.subject_x,
        peer_stats: peer_stats(&evaluation.peer_y),
        percentile: evaluation.percentile,
        z_score: evaluation.z_score,
        regression: evaluation.regression.clone(),
        signal: evaluation.signal,
        excluded_reason: evaluation.excluded_reason,
        points,
    }
}
