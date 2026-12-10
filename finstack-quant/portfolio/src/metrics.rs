//! Portfolio metrics aggregation.
//!
//! Provides utilities to determine which valuation metrics are summable and
//! to consolidate per-position measures into portfolio-level analytics.
//!
//! # FX Conversion
//!
//! When aggregating risk metrics across a multi-currency portfolio, position-level
//! sensitivities must be converted to the portfolio's base currency before summation.
//! For example, a EUR position's DV01 (reported in EUR) and a USD position's DV01
//! (reported in USD) cannot be meaningfully summed without FX conversion.
//!
//! `aggregate_metrics` converts each summable metric with the spot rate stamped
//! on the position at valuation ([`PositionValue::fx_rate`](crate::valuation::PositionValue::fx_rate)),
//! the same factor that collapsed the position's PV, so a position's PV and
//! its risk are always converted alike.

use crate::error::Result;
use crate::evaluation::try_map_positions;
use crate::types::{EntityId, PositionId};
use crate::valuation::PortfolioValuation;
use finstack_quant_core::FxHashSet;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId, is_additive_metric};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Aggregated metric across the portfolio.
///
/// Contains portfolio-wide totals as well as breakdowns by entity.
///
/// # Additive versus non-additive metrics
///
/// Summing currency-denominated rate and credit sensitivities across
/// positions is standard desk practice: `dv01`, `cs01`, `pv01` and their
/// bucketed series all measure a change per basis point of the *same* kind of
/// risk factor, and their sum is a portfolio-level number a risk manager can
/// hedge with (Tuckman & Serrat, *Fixed Income Securities*). `fx01` and
/// `index_delta` are likewise currency-denominated and linear in size.
///
/// Unqualified scalar Greeks (`delta`, `gamma`, `vega`, `vanna`, `volga`)
/// are not additive because their risk factors may differ across positions.
/// Portfolio totals require factor-qualified keys such as
/// `delta::<underlying>` whose producer declares an aggregation basis
/// ([`PositionValue::metric_bases`](crate::valuation::PositionValue::metric_bases)):
/// a `factor_quantity` key such as an equity's `delta::AAPL` (a share count)
/// is summed without FX conversion, a money key such as
/// `bucketed_vega::<surface>::<expiry>::<strike>` is FX-converted, and an
/// undeclared factor-qualified key is listed on
/// [`PortfolioMetrics::unaggregated_metrics`] instead of being summed.
/// Instrument-specific measures such as yield and duration remain in
/// [`PortfolioMetrics::by_position`] and are listed on
/// [`PortfolioMetrics::unaggregated_metrics`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AggregatedMetric {
    /// Metric identifier
    pub metric_id: String,

    /// Total value across all positions (for summable metrics)
    pub total: f64,

    /// Aggregated values by entity
    pub by_entity: IndexMap<EntityId, f64>,
}

/// Complete portfolio metrics results.
///
/// Holds both aggregated metrics and per-position values returned
/// by `aggregate_metrics`.
///
/// # Completeness of the aggregated totals
///
/// A total in [`aggregated`](Self::aggregated) is not necessarily a sum over
/// every position in the portfolio. Four fields make each omission visible,
/// and consumers that report totals should surface all four:
///
/// - [`degraded_positions`](Self::degraded_positions) — positions that fell
///   back to a PV-only valuation, so they carry **no** risk measures and
///   contribute zero to every total.
/// - [`inapplicable_positions`](Self::inapplicable_positions) — per metric,
///   positions whose instrument type has no calculator for it. Usually the
///   instrument has no such exposure, but not always (a basket of bonds has
///   rate risk and no `dv01` calculator), so the list is disclosed rather
///   than assumed harmless.
/// - [`skipped_metrics`](Self::skipped_metrics) — individual non-finite
///   values excluded from a total.
/// - [`unaggregated_metrics`](Self::unaggregated_metrics) — metrics that
///   exist per position but are not portfolio-summable, so they have no
///   total at all.
///
/// [`aggregated_metrics_to_table`](crate::dataframe::aggregated_metrics_to_table)
/// carries the per-metric counts as columns.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PortfolioMetrics {
    /// Aggregated metrics (summable only)
    pub aggregated: IndexMap<MetricId, AggregatedMetric>,

    /// Metrics by position (all metrics), with explicit native currency context.
    ///
    /// Size-linear measures (sensitivities and the unqualified Greeks
    /// `delta`, `gamma`, `vega`, ...) are position-sized: multiplied by the
    /// position's signed quantity scale. Ratios and levels (`ytm`,
    /// `duration`, prices) stay per unit.
    pub by_position: IndexMap<PositionId, PositionMetrics>,

    /// Positions whose non-finite metric values were excluded from aggregation.
    ///
    /// Each entry records the position and metric that was skipped, allowing
    /// callers to detect incomplete aggregation (analogous to
    /// [`crate::valuation::PortfolioValuation::degraded_positions`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_metrics: Vec<SkippedMetric>,

    /// Positions that carried no risk measures at all because their valuation
    /// fell back to PV-only.
    ///
    /// Mirrored from
    /// [`PortfolioValuation::degraded_positions`](crate::valuation::PortfolioValuation::degraded_positions)
    /// (positions with `risk_metrics_complete == false`). Such positions
    /// contribute zero to every total without producing a
    /// [`SkippedMetric`] entry — that field only records non-finite values —
    /// so this list is the only signal that the aggregate is partial.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub degraded_positions: Vec<PositionId>,

    /// Positions each requested metric was not computed for, because their
    /// instrument type has no calculator for it, keyed by metric.
    ///
    /// Mirrored from every
    /// [`PositionValue::inapplicable_metrics`](crate::valuation::PositionValue::inapplicable_metrics).
    /// Such a position contributes nothing to that metric's total. That is
    /// complete when the instrument truly has no such exposure, but not when it
    /// does and simply lacks a calculator (a basket of bonds asked for `dv01`),
    /// so a total should be read together with this list.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub inapplicable_positions: IndexMap<MetricId, Vec<PositionId>>,

    /// Metric identifiers present in [`by_position`](Self::by_position) that
    /// were not aggregated into a portfolio total because they are not
    /// summable across positions (for example `ytm`, `duration`, or any
    /// metric outside the additive allowlist).
    ///
    /// Sorted and de-duplicated. The per-position values remain available in
    /// `by_position` in their native currency.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unaggregated_metrics: Vec<String>,
}

/// Position-level metrics with explicit native currency context.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PositionMetrics {
    /// Native currency for this position's valuation and non-summable metrics.
    pub currency: Currency,
    /// Metric values for the position: size-linear measures position-sized,
    /// ratios and levels per unit.
    pub metrics: IndexMap<MetricId, f64>,
}

impl PortfolioMetrics {
    /// Get an aggregated metric by identifier.
    ///
    /// # Arguments
    ///
    /// * `metric_id` - Identifier of the metric to look up.
    pub fn get_metric(&self, metric_id: &str) -> Option<&AggregatedMetric> {
        self.aggregated.get(metric_id)
    }

    /// Get metrics for a specific position.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Identifier of the position to query.
    pub fn get_position_metrics(&self, position_id: &str) -> Option<&PositionMetrics> {
        self.by_position.get(position_id)
    }

    /// Get the total value of a specific metric across the portfolio.
    ///
    /// # Arguments
    ///
    /// * `metric_id` - Identifier of the metric.
    pub fn get_total(&self, metric_id: &str) -> Option<f64> {
        self.aggregated.get(metric_id).map(|m| m.total)
    }

    /// Get the aggregated total of one metric, failing when it was not produced.
    ///
    /// # Arguments
    ///
    /// * `metric_id` - Fully qualified identifier of the metric to retrieve
    ///   (for example `dv01` or `bucketed_dv01::USD-OIS::10y`).
    ///
    /// # Errors
    ///
    /// Returns a not-found [`crate::Error`] naming `metric_id` when no
    /// aggregate was produced for it.
    pub fn require_total(&self, metric_id: &str) -> crate::Result<f64> {
        self.get_total(metric_id).ok_or_else(|| {
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: format!("metric '{metric_id}'"),
            })
            .into()
        })
    }

    /// Return decoded components and aggregate payloads for a composite metric.
    ///
    /// Entries retain the deterministic insertion order of [`Self::aggregated`].
    /// The scalar aggregate stored directly under `base` is excluded. Typed
    /// canonical metric keys prevent aliases between distinct coordinates.
    ///
    /// # Arguments
    ///
    /// * `base` - Composite metric identifier whose decoded series components
    ///   should be collected from [`Self::aggregated`].
    ///
    /// # Returns
    ///
    /// One [`MetricSeriesEntry`] per aggregated key that encodes a component of
    /// `base`; empty when `base` has no series entries.
    pub fn metric_series(&self, base: &MetricId) -> Vec<MetricSeriesEntry<'_>> {
        self.aggregated
            .iter()
            .filter_map(|(key, aggregate)| {
                key.decode_components(base)
                    .map(|components| MetricSeriesEntry {
                        components,
                        total: aggregate.total,
                        by_entity: &aggregate.by_entity,
                    })
            })
            .collect()
    }
}

/// One decoded entry of [`PortfolioMetrics::metric_series`].
///
/// Serializes as `{components, total, by_entity}`, the object WASM
/// `portfolioMetricsSeries` returns.
#[derive(Clone, Debug, Serialize)]
pub struct MetricSeriesEntry<'a> {
    /// Decoded key components after the base metric, e.g. `["USD-OIS", "10y"]`
    /// for `bucketed_dv01::USD-OIS::10y`.
    pub components: Vec<String>,
    /// Portfolio total of this series point, in the portfolio base currency.
    pub total: f64,
    /// Per-entity totals of this series point in aggregation order, in the
    /// portfolio base currency.
    pub by_entity: &'a IndexMap<EntityId, f64>,
}

/// A metric value that was excluded from portfolio aggregation because it was
/// non-finite (NaN or ±Inf).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct SkippedMetric {
    /// Position that produced the non-finite value.
    pub position_id: PositionId,
    /// Metric identifier that was skipped.
    pub metric_id: String,
    /// The non-finite value that was encountered.
    pub value: f64,
}

/// Aggregate metrics from portfolio valuation results.
///
/// Collects position metrics (in parallel when enabled), FX-converts summable
/// metrics to the portfolio base currency, rolls those up by entity and
/// portfolio total, and stores non-summable metrics per position in native
/// currency.
///
/// # FX Conversion
///
/// Position-level risk sensitivities are typically denominated in the instrument's
/// native currency. Before portfolio-level summation, each metric value is
/// multiplied by the spot rate the valuation stamped on the position
/// ([`PositionValue::fx_rate`](crate::valuation::PositionValue::fx_rate)),
/// the factor that converted its PV. Positions already in base currency use a
/// conversion factor of one. Measures the registry declares `factor_quantity`
/// (see [`PositionValue::metric_bases`](crate::valuation::PositionValue::metric_bases))
/// are quantities of a named factor, not money, and are summed unconverted.
///
/// # Warning: scalar spot and vol Greeks are not summed
///
/// `dv01` / `cs01` / `pv01` / `fx01` / `index_delta` totals are
/// portfolio-level numbers. Scalar `delta`, `gamma` and `vega` are excluded
/// from those totals because they mix unrelated underlyings and volatility
/// surfaces; read them per position or via the bucketed series. See
/// [`AggregatedMetric`] for the full discussion.
///
/// # Completeness
///
/// Totals may cover fewer than all positions. Degraded positions (PV-only
/// fallback) are listed on [`PortfolioMetrics::degraded_positions`],
/// individual non-finite values on [`PortfolioMetrics::skipped_metrics`], and
/// non-summable metric names on
/// [`PortfolioMetrics::unaggregated_metrics`].
///
/// # Arguments
///
/// * `valuation` - Portfolio valuation containing per-position valuation
///   results. Its base currency (`total_base_currency`) is the aggregation
///   currency; each out-of-base position's stamped `fx_rate` converts its
///   metrics.
///
/// # Returns
///
/// [`Result`] with a populated [`PortfolioMetrics`] structure.
///
/// # Parallelism
///
/// Per-position metrics are collected in parallel using rayon and then
/// deterministically aggregated with a serial Neumaier fold in position-id
/// order, so totals are bit-identical whatever order the valuation lists its
/// positions in. `by_position` keeps the valuation's order.
///
/// # References
///
/// - Fixed-income risk conventions: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
///
/// - Numerically stable aggregation: `docs/REFERENCES.md#kahan-1965`
///
///
/// # Errors
///
/// Returns [`crate::Error::FxConversionFailed`] when an out-of-base position
/// carries no stamped `fx_rate` (a hand-built or edited valuation). Non-finite
/// summable metric values are recorded as skipped in the result rather than
/// failing aggregation.
pub fn aggregate_metrics(valuation: &PortfolioValuation) -> Result<PortfolioMetrics> {
    let base_currency = valuation.total_base_currency.currency();

    let position_entries: Vec<_> = valuation.position_values.iter().collect();

    let collect_position =
        |(position_id, position_value): (&PositionId, &crate::valuation::PositionValue)| {
            position_value.valuation_result.as_ref().map(|val_result| {
                let metrics: IndexMap<MetricId, f64> = val_result
                    .measures
                    .iter()
                    .map(|(id, v)| {
                        let scaled = scale_position_metric(id, *v, position_value.metric_scale);
                        (id.clone(), scaled)
                    })
                    .collect();
                let fx_rate = fx_rate_for_position(position_value, base_currency)?;
                Ok(PositionMetricData {
                    position_id: (*position_id).clone(),
                    entity_id: position_value.entity_id.clone(),
                    currency: position_value.value_native.currency(),
                    metrics,
                    bases: position_value.metric_bases.clone(),
                    fx_rate,
                })
            })
        };

    let collected: Vec<PositionMetricData> =
        try_map_positions(&position_entries, |&(position_id, position_value)| {
            collect_position((position_id, position_value)).transpose()
        })?
        .into_iter()
        .flatten()
        .collect();

    let mut metrics = aggregate_collected_metrics(collected)?;
    metrics
        .degraded_positions
        .clone_from(&valuation.degraded_positions);
    for (position_id, position_value) in &valuation.position_values {
        for metric_id in &position_value.inapplicable_metrics {
            metrics
                .inapplicable_positions
                .entry(metric_id.clone())
                .or_default()
                .push(position_id.clone());
        }
    }
    Ok(metrics)
}

/// The FX factor from a position's native currency to base currency: the spot
/// rate its valuation stamped, or one for a base-currency position.
pub(crate) fn fx_rate_for_position(
    position_value: &crate::valuation::PositionValue,
    base_currency: Currency,
) -> Result<f64> {
    let native_currency = position_value.value_native.currency();
    if native_currency == base_currency {
        return Ok(1.0);
    }
    position_value
        .fx_rate
        .ok_or(crate::Error::FxConversionFailed {
            from: native_currency,
            to: base_currency,
        })
}

/// Scale a position metric by the position size when it is linear in size.
///
/// Every metric on the `is_additive_metric` allowlist (currency-denominated
/// and linear, including bucketed composite keys) scales, and so do the
/// unqualified Greeks (`delta`, `gamma`, `vega`, `vanna`, `volga`,
/// `bucketed_vega`): they are linear in size but have no portfolio total
/// because their risk factor is unnamed. Ratios and levels such as `ytm`,
/// `duration` or a per-share price are size-independent and pass through.
fn scale_position_metric(metric_id: &MetricId, value: f64, metric_scale: f64) -> f64 {
    if is_additive_metric(metric_id) || is_unqualified_greek(metric_id) {
        value * metric_scale
    } else {
        value
    }
}

/// Unqualified Greeks: linear in position size but not summable across
/// positions, because the underlying or surface they refer to is unnamed.
fn is_unqualified_greek(metric_id: &MetricId) -> bool {
    matches!(
        metric_id.as_str(),
        "delta" | "gamma" | "vega" | "vanna" | "volga" | "bucketed_vega"
    )
}

/// Collected per-position metric data ready for aggregation.
#[derive(Clone)]
struct PositionMetricData {
    position_id: PositionId,
    entity_id: EntityId,
    currency: Currency,
    metrics: IndexMap<MetricId, f64>,
    bases: IndexMap<MetricId, MetricAggregation>,
    fx_rate: f64,
}

/// How a position measure relates to position size and currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureKind {
    /// A size-independent level or ratio, such as `ytm` or `duration_mod`.
    Level,
    /// An amount in the position's native currency, linear in size.
    Money,
    /// A quantity of the named factor (a share count), linear in size.
    FactorQuantity,
    /// Linear in size, but neither a currency amount nor a quantity of a named
    /// factor: an unqualified Greek, or a factor-qualified Greek with no
    /// declared basis.
    Unaggregable,
}

/// Classify one position measure by the registry basis it was stamped with.
///
/// The name allowlist decides additivity. Among additive measures, a declared
/// `FactorQuantity` is a quantity of the named factor and a declared money
/// basis is a native-currency amount. A factor-qualified Greek with no
/// declared basis is unaggregable, since neither its units nor whether its
/// suffix names a real factor are known (the commodity spread option's
/// `delta::leg1` would otherwise be summed across underlyings). Any other
/// additive measure is a native-currency amount.
pub(crate) fn measure_kind(metric_id: &MetricId, basis: Option<MetricAggregation>) -> MeasureKind {
    if is_unqualified_greek(metric_id) {
        return MeasureKind::Unaggregable;
    }
    if !is_additive_metric(metric_id) {
        return MeasureKind::Level;
    }
    match basis {
        Some(MetricAggregation::FactorQuantity) => MeasureKind::FactorQuantity,
        None if is_factor_qualified_greek(metric_id) => MeasureKind::Unaggregable,
        Some(MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney) | None => {
            MeasureKind::Money
        }
    }
}

/// The factor that converts one position measure into its portfolio-total
/// units, or `None` when the measure has no portfolio total: a money measure
/// converts with the position's FX rate, and a factor quantity sums
/// unconverted.
fn total_conversion(
    metric_id: &MetricId,
    basis: Option<MetricAggregation>,
    fx_rate: f64,
) -> Option<f64> {
    match measure_kind(metric_id, basis) {
        MeasureKind::Money => Some(fx_rate),
        MeasureKind::FactorQuantity => Some(1.0),
        MeasureKind::Level | MeasureKind::Unaggregable => None,
    }
}

/// A Greek qualified by a factor suffix, such as `delta::AAPL`.
fn is_factor_qualified_greek(metric_id: &MetricId) -> bool {
    metric_id
        .as_str()
        .split_once("::")
        .is_some_and(|(base, _)| {
            matches!(
                base,
                "delta" | "gamma" | "vega" | "vanna" | "volga" | "bucketed_vega"
            )
        })
}

/// Aggregate collected position metric data into portfolio metrics.
fn aggregate_collected_metrics(collected: Vec<PositionMetricData>) -> Result<PortfolioMetrics> {
    let n = collected.len();
    let mut by_position: IndexMap<PositionId, PositionMetrics> = IndexMap::with_capacity(n);

    // IndexMap keeps aggregated/by_entity insertion order stable for snapshots.
    let mut metric_values: IndexMap<MetricId, NeumaierAccumulator> = IndexMap::new();
    let mut entity_values: IndexMap<MetricId, IndexMap<EntityId, NeumaierAccumulator>> =
        IndexMap::new();
    let mut skipped_metrics: Vec<SkippedMetric> = Vec::new();
    let mut unaggregated: FxHashSet<String> = FxHashSet::default();

    // Fold in position-id order, so totals and the order of `aggregated` and
    // `by_entity` do not depend on the order the valuation lists positions in
    // (a JavaScript object enumerates integer-like ids first).
    let mut fold_order: Vec<&PositionMetricData> = collected.iter().collect();
    fold_order.sort_by(|a, b| a.position_id.cmp(&b.position_id));
    for data in fold_order {
        let fx_rate = data.fx_rate;
        let entity_id = &data.entity_id;

        for (metric_id, value) in &data.metrics {
            let metric_name = metric_id.as_str();
            let conversion =
                total_conversion(metric_id, data.bases.get(metric_id).copied(), fx_rate);
            if let Some(conversion) = conversion {
                if !value.is_finite() {
                    tracing::warn!(
                        metric_id = %metric_name,
                        position_id = %data.position_id,
                        value,
                        "Skipping non-finite metric value"
                    );
                    skipped_metrics.push(SkippedMetric {
                        position_id: data.position_id.clone(),
                        metric_id: metric_name.to_string(),
                        value: *value,
                    });
                    continue;
                }

                let value_base = *value * conversion;

                metric_values
                    .entry(metric_id.clone())
                    .or_default()
                    .add(value_base)?;

                entity_values
                    .entry(metric_id.clone())
                    .or_default()
                    .entry(entity_id.clone())
                    .or_default()
                    .add(value_base)?;
            } else {
                unaggregated.insert(metric_name.to_string());
            }
        }
    }

    // `by_position` keeps the valuation's position order.
    for data in collected {
        by_position.insert(
            data.position_id,
            PositionMetrics {
                currency: data.currency,
                metrics: data.metrics,
            },
        );
    }

    let mut aggregated: IndexMap<MetricId, AggregatedMetric> =
        IndexMap::with_capacity(metric_values.len());

    for (metric_id, values) in metric_values {
        let total = values.get_total()?;

        let by_entity: IndexMap<EntityId, f64> = entity_values
            .shift_remove(&metric_id)
            .into_iter()
            .flat_map(|entity_map| {
                entity_map
                    .into_iter()
                    .map(|(eid, vals)| vals.get_total().map(|v| (eid, v)))
            })
            .collect::<finstack_quant_core::Result<_>>()?;

        let metric_string = metric_id.to_string();
        aggregated.insert(
            metric_id,
            AggregatedMetric {
                metric_id: metric_string,
                total,
                by_entity,
            },
        );
    }

    let mut unaggregated_metrics: Vec<String> = unaggregated.into_iter().collect();
    unaggregated_metrics.sort_unstable();

    Ok(PortfolioMetrics {
        aggregated,
        by_position,
        skipped_metrics,
        degraded_positions: Vec::new(),
        inapplicable_positions: IndexMap::new(),
        unaggregated_metrics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Portfolio;
    use crate::position::{Position, PositionUnit};
    use crate::test_utils::build_test_market;
    use crate::types::Entity;
    use crate::valuation::{PositionValue, value_portfolio};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::FxConversionPolicy;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use finstack_quant_valuations::results::ValuationResult;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn portfolio_metric_maps_reject_noncanonical_wire_keys() {
        let invalid = "bucketed_dv01::USD_x2dOIS::10y";
        let aggregate = serde_json::json!({
            "aggregated": {invalid: {"metric_id": invalid, "total": 1.0, "by_entity": {}}},
            "by_position": {}
        });
        assert!(serde_json::from_value::<PortfolioMetrics>(aggregate).is_err());
        let position = serde_json::json!({
            "aggregated": {},
            "by_position": {"POS": {"currency": "USD", "metrics": {invalid: 1.0}}}
        });
        assert!(serde_json::from_value::<PortfolioMetrics>(position).is_err());
    }

    fn is_additive(metric: &str) -> bool {
        is_additive_metric(&metric.parse::<MetricId>().expect("metric id"))
    }

    #[test]
    fn test_is_summable() {
        assert!(is_additive("dv01"));
        assert!(is_additive("cs01"));
        assert!(is_additive("fx01"));
        assert!(is_additive("index_delta"));
        assert!(!is_additive("delta"));
        assert!(!is_additive("gamma"));
        assert!(!is_additive("vega"));
        assert!(is_additive("delta::AAPL"));
        assert!(is_additive("gamma::SPX"));
        assert!(is_additive("vega::SPX_VOL"));
        assert!(!is_additive("ytm"));
        assert!(!is_additive("duration"));

        assert!(is_additive("bucketed_dv01::2y"));
        assert!(is_additive("bucketed_cs01::AAA::5y"));
        assert!(is_additive("bucketed_vega::SURFACE::1y"));
        assert!(!is_additive("unknown::2y"));
    }

    #[test]
    fn portfolio_metric_series_decodes_components_in_aggregate_order() {
        let mut aggregated = IndexMap::new();
        for (metric_id, total) in [
            ("bucketed_dv01", -3.0),
            ("bucketed_dv01::USD-OIS::10y", -1.0),
            ("bucketed_cs01::ACME", 8.0),
            ("bucketed_dv01::EUR/USD::", -2.0),
        ] {
            aggregated.insert(
                MetricId::custom(metric_id),
                AggregatedMetric {
                    metric_id: metric_id.to_string(),
                    total,
                    by_entity: IndexMap::new(),
                },
            );
        }
        let metrics = PortfolioMetrics {
            aggregated,
            ..Default::default()
        };

        let series = metrics.metric_series(&MetricId::BucketedDv01);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].components, vec!["USD-OIS", "10y"]);
        assert_eq!(series[0].total, -1.0);
        assert_eq!(series[1].components, vec!["EUR/USD", ""]);
        assert_eq!(series[1].total, -2.0);
    }

    #[test]
    fn portfolio_metric_series_preserves_literal_escape_coordinates() {
        let mut aggregated = IndexMap::new();
        for (metric_id, total) in [
            ("bucketed_dv01::curve-ray", -1.0),
            ("bucketed_dv01::curve_x2dray", -2.0),
            ("bucketed_dv01::curve_xray", -3.0),
        ] {
            aggregated.insert(
                MetricId::custom(metric_id),
                AggregatedMetric {
                    metric_id: metric_id.to_string(),
                    total,
                    by_entity: IndexMap::new(),
                },
            );
        }
        let metrics = PortfolioMetrics {
            aggregated,
            ..Default::default()
        };

        assert_eq!(
            metrics
                .metric_series(&MetricId::BucketedDv01)
                .into_iter()
                .map(|entry| (entry.components, entry.total))
                .collect::<Vec<_>>(),
            vec![
                (vec!["curve-ray".to_string()], -1.0),
                (vec!["curve_x2dray".to_string()], -2.0),
                (vec!["curve_xray".to_string()], -3.0),
            ]
        );
    }

    #[test]
    fn test_aggregate_metrics_basic() {
        let as_of = date!(2024 - 01 - 01);

        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .expect("test should succeed");

        let position = Position::new(
            "POS_001",
            "ENTITY_A",
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"))
            .position(position)
            .build()
            .expect("test should succeed");

        let market = build_test_market();
        let config = FinstackConfig::default();

        let valuation = value_portfolio(&portfolio, &market, &config, &Default::default())
            .expect("test should succeed");
        let metrics = aggregate_metrics(&valuation).expect("test should succeed");

        assert_eq!(valuation.position_values.len(), 1);
        assert!(
            !metrics.by_position.is_empty(),
            "Should have position metrics"
        );
        let position_metrics = metrics
            .get_position_metrics("POS_001")
            .expect("position metrics should be present");
        assert_eq!(position_metrics.currency, Currency::USD);
    }

    /// The stamped valuation rate converts metrics, not a ratio of PVs.
    /// Here the PV ratio is 3.60 / 3.33 while the stamped spot is 1.08.
    #[test]
    fn fx_rate_for_position_uses_the_stamped_rate() {
        let position_value = PositionValue {
            position_id: PositionId::from("EUR_POS".to_string()),
            entity_id: EntityId::from("ENTITY".to_string()),
            value_native: Money::new(3.33, Currency::EUR).expect("valid money fixture"),
            value_base: Money::new(3.60, Currency::USD).expect("valid money fixture"),
            fx_rate: Some(1.08),
            fx_triangulated: Some(false),
            metric_scale: 1.0,
            risk_metrics_complete: true,
            risk_error: None,
            inapplicable_metrics: Vec::new(),
            metric_bases: IndexMap::new(),
            valuation_result: None,
        };
        let rate = fx_rate_for_position(&position_value, Currency::USD).expect("stamped rate");
        assert_eq!(rate, 1.08);
    }

    #[test]
    fn aggregate_metrics_reports_fx_errors_in_position_order() {
        let as_of = date!(2024 - 01 - 01);
        let entity_id = EntityId::from("ENTITY".to_string());
        let mut position_values = IndexMap::new();
        for (position_id, currency) in [("FIRST_EUR", Currency::EUR), ("SECOND_GBP", Currency::GBP)]
        {
            let position_id = PositionId::from(position_id.to_string());
            let measures = IndexMap::from([(MetricId::Dv01, 1.0)]);
            let valuation_result = ValuationResult::stamped(
                position_id.as_str(),
                as_of,
                Money::from((0_i64, currency)),
            )
            .with_measures(measures);
            position_values.insert(
                position_id.clone(),
                PositionValue {
                    position_id,
                    entity_id: entity_id.clone(),
                    value_native: Money::from((0_i64, currency)),
                    value_base: Money::from((0_i64, Currency::USD)),
                    fx_rate: None,
                    fx_triangulated: None,
                    metric_scale: 1.0,
                    risk_metrics_complete: true,
                    risk_error: None,
                    inapplicable_metrics: Vec::new(),
                    metric_bases: IndexMap::new(),
                    valuation_result: Some(valuation_result),
                },
            );
        }
        let valuation = PortfolioValuation {
            as_of,
            position_values,
            total_base_currency: Money::from((0_i64, Currency::USD)),
            by_entity: IndexMap::new(),
            degraded_positions: Vec::new(),
            fallback_positions: Vec::new(),
            fx_collapse_policy: FxConversionPolicy::CashflowDate,
            provenance: None,
        };
        let error =
            aggregate_metrics(&valuation).expect_err("neither position carries a stamped FX rate");
        let message = error.to_string();
        assert!(
            message.contains("EUR"),
            "logical first position must win: {message}"
        );
        assert!(
            !message.contains("GBP"),
            "later position error must not win: {message}"
        );
    }

    // IndexMap determinism

    /// `aggregate_collected_metrics` uses `IndexMap` so the iteration
    /// order of `PortfolioMetrics.aggregated` and
    /// `AggregatedMetric.by_entity` matches the insertion order of
    /// metric IDs and entity IDs across repeated calls with the same
    /// input. This guarantees deterministic CSV / JSON snapshots for
    /// downstream tooling; a `HashMap`-backed implementation would
    /// produce different orderings across CI runs.
    #[test]
    fn aggregate_metrics_output_order_is_deterministic_within_a_run() {
        fn make_data(name: &str, entity: &str) -> PositionMetricData {
            let mut metrics = indexmap::IndexMap::new();
            metrics.insert(MetricId::Dv01, 100.0);
            metrics.insert(MetricId::Cs01, 50.0);
            metrics.insert(MetricId::Fx01, 25.0);
            PositionMetricData {
                position_id: PositionId::from(name.to_string()),
                entity_id: EntityId::from(entity.to_string()),
                currency: Currency::USD,
                fx_rate: 1.0,
                bases: IndexMap::new(),
                metrics,
            }
        }

        let collected = vec![
            make_data("POS_A", "ENTITY_X"),
            make_data("POS_B", "ENTITY_Y"),
            make_data("POS_C", "ENTITY_X"),
        ];
        let a = aggregate_collected_metrics(collected.clone()).expect("finite metrics");
        let b = aggregate_collected_metrics(collected).expect("finite metrics");

        let a_order: Vec<_> = a.aggregated.keys().cloned().collect();
        let b_order: Vec<_> = b.aggregated.keys().cloned().collect();
        assert_eq!(
            a_order, b_order,
            "aggregated metric order must be deterministic across calls"
        );

        // Also verify by_entity ordering is deterministic.
        for (key, agg) in &a.aggregated {
            let a_entities: Vec<_> = agg.by_entity.keys().cloned().collect();
            let b_entities: Vec<_> = b
                .aggregated
                .get(key)
                .expect("same key")
                .by_entity
                .keys()
                .cloned()
                .collect();
            assert_eq!(
                a_entities, b_entities,
                "by_entity order for {key} must be deterministic"
            );
        }
    }
    #[test]
    fn totals_and_entity_order_do_not_depend_on_position_order() {
        fn data(position: &str, entity: &str, dv01: f64) -> PositionMetricData {
            PositionMetricData {
                position_id: position.into(),
                entity_id: entity.into(),
                currency: Currency::USD,
                metrics: IndexMap::from([(MetricId::Dv01, dv01)]),
                bases: IndexMap::new(),
                fx_rate: 1.0,
            }
        }
        // Python folds a book in insertion order ("10", "2", "A"); a JavaScript
        // object hands the same book over as ("2", "10", "A").
        let insertion = vec![
            data("10", "LATER", 0.1),
            data("2", "EARLIER", 0.2),
            data("A", "LATER", 0.3),
        ];
        let js_order = vec![
            insertion[1].clone(),
            insertion[0].clone(),
            insertion[2].clone(),
        ];
        let a = aggregate_collected_metrics(insertion).expect("finite metrics");
        let b = aggregate_collected_metrics(js_order).expect("finite metrics");

        let dv01 = &MetricId::Dv01;
        assert_eq!(
            a.aggregated[dv01].total.to_bits(),
            b.aggregated[dv01].total.to_bits()
        );
        // Folded by position id: "10" < "2" < "A", so LATER is met first.
        let entities = |m: &PortfolioMetrics| -> Vec<String> {
            m.aggregated[dv01]
                .by_entity
                .keys()
                .map(ToString::to_string)
                .collect()
        };
        assert_eq!(entities(&a), ["LATER", "EARLIER"]);
        assert_eq!(entities(&b), ["LATER", "EARLIER"]);
        // `by_position` keeps each input's own order.
        let positions: Vec<_> = b.by_position.keys().map(ToString::to_string).collect();
        assert_eq!(positions, ["2", "10", "A"]);
    }

    #[test]
    fn streaming_metric_totals_preserve_mixed_sign_cancellation() {
        let metric = MetricId::Dv01;
        let collected = [1e16, 1.0, -1e16]
            .into_iter()
            .enumerate()
            .map(|(index, value)| PositionMetricData {
                position_id: format!("P{index}").into(),
                entity_id: "ENTITY".into(),
                currency: Currency::USD,
                metrics: IndexMap::from([(metric.clone(), value)]),
                bases: IndexMap::new(),
                fx_rate: 1.0,
            })
            .collect();
        let result = aggregate_collected_metrics(collected).expect("finite metrics");
        assert_eq!(result.aggregated[&metric].total, 1.0);
        assert_eq!(
            result.aggregated[&metric].by_entity[&EntityId::new("ENTITY")],
            1.0
        );
        assert_eq!(result.by_position.len(), 3);
    }
}
