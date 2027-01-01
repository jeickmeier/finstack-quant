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
use crate::types::{EntityId, PositionId};
use crate::valuation::PortfolioValuation;
use finstack_quant_core::FxHashSet;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_valuations::metrics::{
    MetricAggregation, MetricBasis, MetricConvention, MetricId,
};
use finstack_quant_valuations::results::MetricFailure;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

/// One ordered sum of compatible contributions to a named metric.
/// Native money is translated at valuation FX. Named factor quantities
/// retain their original units. Incompatible risk experiments and horizons
/// are reported separately in [`PortfolioMetrics::subtotals`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AggregatedMetric {
    /// Metric identifier
    pub metric_id: String,

    /// Owner-declared unit family and economic shock for this group.
    pub basis: MetricBasis,
    /// Reporting currency for money measures. Factor quantities have no currency.
    pub currency: Option<Currency>,
    /// Realized calendar-day horizon for a theta total.
    pub theta_period_days: Option<f64>,
    /// Applicable holdings without qualified contributions. Empty for a complete group.
    #[serde(default)]
    pub missing_positions: Vec<PositionId>,
    /// Signed sum for this basis and horizon, subject to the stated coverage.
    pub total: f64,

    /// Aggregated values by entity
    pub by_entity: IndexMap<EntityId, f64>,
}

/// Complete portfolio metrics results.
///
/// Holds both aggregated metrics and per-position values returned
/// by `aggregate_metrics`.
///
/// Only complete, unambiguous totals are exposed through the key-only
/// accessors. Inspect [`Self::subtotals`] for separate shock bases, theta
/// horizons and incomplete groups. A position with no applicable measure
/// does not contribute a zero or prevent a complete total.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioMetrics {
    /// Aggregated metrics (summable only)
    pub aggregated: IndexMap<MetricId, AggregatedMetric>,

    /// Distinct financial bases or incomplete sums grouped by the original key.
    /// A key appears here or in [`Self::aggregated`], never both. A group
    /// requires at least one successful contribution, including an actual zero.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub subtotals: IndexMap<MetricId, Vec<AggregatedMetric>>,

    /// Metrics by position with signed sizing and native currency context.
    ///
    /// Size-linear measures (sensitivities and the unqualified Greeks
    /// `delta`, `gamma`, `vega`, ...) are position-sized: multiplied by the
    /// position's signed quantity scale. Ratios and levels (`ytm`,
    /// `duration`, prices) stay per unit.
    pub by_position: IndexMap<PositionId, PositionMetrics>,

    /// Positions with an admitted PV but a failed risk batch. Affected
    /// sums are labeled with the actual missing positions in [`Self::subtotals`].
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
    /// measure lacking a compatible owner declaration).
    ///
    /// Sorted and de-duplicated. The per-position values remain available in
    /// `by_position` in their native currency.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unaggregated_metrics: Vec<String>,
}

/// Position-level metrics with explicit native currency context.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionMetrics {
    /// Native currency for this position's valuation and non-summable metrics.
    pub currency: Currency,
    /// Metric values for the position: size-linear measures position-sized,
    /// ratios and levels per unit.
    pub metrics: IndexMap<MetricId, f64>,
    /// Failed calculator or dependency and the requested keys withheld with it.
    /// Present even if this position published no measures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric_failure: Option<Box<MetricFailure>>,
    /// Producer metadata keyed by the complete factor coordinate.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub metric_bases: Arc<IndexMap<MetricId, MetricBasis>>,
    /// Original quote units and economic denominators declared by the producer.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub metric_conventions: IndexMap<MetricId, MetricConvention>,
    /// Measures whose signed native value is outside binary64 range.
    /// Their converted value may still be representable in a monetary total.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unrepresentable_metrics: Vec<MetricId>,
}

impl PortfolioMetrics {
    /// Get a uniquely qualified, complete metric by its full identifier.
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

    /// Get the unique complete total, returning `None` for ambiguous or missing coverage.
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
    /// Returns a validation error for ambiguity, incomplete coverage or a
    /// known key with no usable contribution. Unknown keys return a not-found error.
    pub fn require_total(&self, metric_id: &str) -> crate::Result<f64> {
        if let Some(groups) = self.subtotals.get(metric_id) {
            let reason = if groups.len() > 1 {
                "ambiguous basis"
            } else {
                "incomplete coverage"
            };
            return Err(crate::Error::invalid_input(format!(
                "metric '{metric_id}' has {reason}"
            )));
        }
        if let Some(total) = self.get_total(metric_id) {
            return Ok(total);
        }
        if self.inapplicable_positions.contains_key(metric_id)
            || self.unaggregated_metrics.iter().any(|id| id == metric_id)
            || self.by_position.values().any(|row| {
                row.metric_failure
                    .as_ref()
                    .is_some_and(|failure| batch_omitted(failure, metric_id))
            })
        {
            return Err(crate::Error::invalid_input(format!(
                "metric '{metric_id}' is unavailable: no qualified contributions"
            )));
        }
        Err(
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: format!("metric '{metric_id}'"),
            })
            .into(),
        )
    }

    pub(crate) fn groups(&self) -> impl Iterator<Item = (&MetricId, &AggregatedMetric)> {
        self.aggregated.iter().chain(
            self.subtotals
                .iter()
                .flat_map(|(id, groups)| groups.iter().map(move |group| (id, group))),
        )
    }

    /// Return decoded components and aggregate payloads for a composite metric.
    ///
    /// Complete keys are returned first, then typed subtotals. Each set
    /// keeps first-occurrence order and preserves the financial basis.
    /// The scalar aggregate stored directly under `base` is excluded. Typed
    /// canonical metric keys prevent aliases between distinct coordinates.
    ///
    /// # Arguments
    ///
    /// * `base` - Composite metric identifier whose decoded series components
    ///   should be collected from [`Self::aggregated`] and [`Self::subtotals`].
    ///
    /// # Returns
    ///
    /// One [`MetricSeriesEntry`] per aggregated key that encodes a component of
    /// `base`; empty when `base` has no series entries.
    pub fn metric_series(&self, base: &MetricId) -> Vec<MetricSeriesEntry<'_>> {
        self.groups()
            .filter_map(|(key, aggregate)| {
                key.decode_components(base)
                    .map(|components| MetricSeriesEntry {
                        components,
                        complete: self.aggregated.contains_key(key),
                        basis: aggregate.basis,
                        currency: aggregate.currency,
                        theta_period_days: aggregate.theta_period_days,
                        missing_positions: Cow::Borrowed(&aggregate.missing_positions),
                        total: aggregate.total,
                        by_entity: Cow::Borrowed(&aggregate.by_entity),
                    })
            })
            .collect()
    }
}

/// One decoded entry of [`PortfolioMetrics::metric_series`].
///
/// Preserves the unit, horizon and coverage of its aggregate.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricSeriesEntry<'a> {
    /// Decoded key components after the base metric, e.g. `["USD-OIS", "10y"]`
    /// for `bucketed_dv01::USD-OIS::10y`.
    pub components: Vec<String>,
    /// True when the full metric key has one complete, unambiguous total.
    pub complete: bool,
    /// Owner-declared financial basis of the contributions.
    pub basis: MetricBasis,
    /// Reporting currency for monetary values, absent for factor quantities.
    pub currency: Option<Currency>,
    /// Calendar-day horizon for theta, absent for non-period measures.
    pub theta_period_days: Option<f64>,
    /// Holdings whose missing contributions prevent complete coverage.
    pub missing_positions: Cow<'a, [PositionId]>,
    /// Signed portfolio sum on this series point's reported basis.
    pub total: f64,
    /// Per-entity sums on the same financial basis, in ascending position-id
    /// first-appearance order.
    pub by_entity: Cow<'a, IndexMap<EntityId, f64>>,
}

/// Aggregate a valuation using its own unit declarations and frozen FX evidence.
///
/// Instruments publish per-unit measures. Signed holding size applies to
/// linear outputs once. Only money converts to the reporting currency. For
/// each full key, shock basis and theta horizon, the reduction follows
/// position-id order, so the bits do not depend on how the valuation lists its
/// holdings, and uses a separate compensated sum per entity. `by_position`
/// keeps the valuation's order.
///
/// # Arguments
///
/// * `valuation` - Canonical position results at one valuation cut. Each
///   out-of-base monetary response must carry the positive finite spot
///   used to convert that holding's native PV, including when PV is zero.
///
/// # Errors
///
/// Returns a conversion error for missing or invalid required FX, or a
/// validation error for an invalid horizon or unrepresentable total.
pub fn aggregate_metrics(valuation: &PortfolioValuation) -> Result<PortfolioMetrics> {
    let base_currency = valuation.total_base_currency.currency();
    let mut output = PortfolioMetrics {
        by_position: IndexMap::with_capacity(valuation.position_values.len()),
        degraded_positions: valuation.degraded_positions.clone(),
        ..Default::default()
    };
    let mut unaggregated = FxHashSet::default();
    let mut totals =
        IndexMap::<&MetricId, IndexMap<(MetricBasis, Option<u64>), MetricTotals<'_>>>::new();
    let mut missing: IndexMap<&MetricId, Vec<&PositionId>> = IndexMap::new();
    let mut failures = Vec::new();
    // Fold in position-id order, so totals and the order of `aggregated`,
    // `subtotals` and `by_entity` do not depend on the order the valuation
    // lists positions in (a JavaScript object enumerates integer-like ids
    // first). `by_position` is put back in valuation order below.
    let mut fold_order: Vec<_> = valuation.position_values.iter().collect();
    fold_order.sort_by_key(|(id, _)| *id);
    for (position_id, position) in fold_order {
        for id in &position.inapplicable_metrics {
            output
                .inapplicable_positions
                .entry(id.clone())
                .or_default()
                .push(position_id.clone());
        }
        if !position.risk_metrics_complete {
            failures.push(position);
        }
        let Some(result) = &position.valuation_result else {
            continue;
        };
        let mut row = PositionMetrics {
            currency: position.value_native.currency(),
            metrics: IndexMap::with_capacity(result.get_measures().len()),
            metric_failure: result.metric_failure.clone(),
            metric_bases: Arc::clone(&position.metric_bases),
            metric_conventions: result.get_metric_conventions().clone(),
            unrepresentable_metrics: Vec::new(),
        };
        for (id, &raw) in result.get_measures() {
            let basis = position.metric_bases.get(id).copied();
            let scale = if basis.is_some() {
                position.metric_scale
            } else {
                1.0
            };
            let native = raw * scale;
            if native.is_finite() && (native != 0.0 || raw == 0.0 || scale == 0.0) {
                row.metrics.insert(id.clone(), native);
            } else {
                row.unrepresentable_metrics.push(id.clone());
            }
            let Some(basis) = basis.filter(|basis| basis.is_additive(id)) else {
                unaggregated.insert(id.as_str());
                missing.entry(id).or_default().push(position_id);
                continue;
            };
            let horizon = if basis.aggregation == MetricAggregation::ThetaPeriodMoney {
                let is_carry = matches!(
                    id.as_str(),
                    "carry_total" | "coupon_income" | "pull_to_par" | "roll_down" | "funding_cost"
                );
                let stamp_id = if is_carry {
                    &MetricId::CarryPeriodDays
                } else {
                    &MetricId::ThetaPeriodDays
                };
                match result.get_measures().get(stamp_id).copied() {
                    Some(days) => Some(theta_horizon(Some(days), raw, id, position_id)?.to_bits()),
                    None if !is_carry => {
                        // Analytic/local diffusion theta publishes no `ThetaPeriodDays`
                        // (Rec 11 Cl. 9 / Rec 13 Cl. 6 & 11) and must never be summed
                        // into an elapsed-horizon theta total or crash mixed portfolios.
                        unaggregated.insert(id.as_str());
                        missing.entry(id).or_default().push(position_id);
                        continue;
                    }
                    None => Some(theta_horizon(None, raw, id, position_id)?.to_bits()),
                }
            } else {
                None
            };
            let fx = if basis.aggregation == MetricAggregation::FactorQuantity {
                1.0
            } else {
                fx_rate_for_position(position, base_currency)?
            };
            let contribution = checked_contribution(raw, scale, fx)?;
            let sum = totals
                .entry(id)
                .or_default()
                .entry((basis, horizon))
                .or_default();
            sum.total.add(contribution)?;
            sum.by_entity
                .entry(&position.entity_id)
                .or_default()
                .add(contribution)?;
        }
        output.by_position.insert(position_id.clone(), row);
    }

    let mut rows = std::mem::take(&mut output.by_position);
    output.by_position = valuation
        .position_values
        .keys()
        .filter_map(|id| rows.swap_remove(id).map(|row| (id.clone(), row)))
        .collect();

    output.aggregated.reserve(totals.len());
    for (id, groups) in totals {
        let mut omissions: Vec<PositionId> = missing
            .swap_remove(id)
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect();
        for position in &failures {
            if missing_from_batch(position, id) {
                omissions.push(position.position_id.clone());
            }
        }
        let complete = groups.len() == 1 && omissions.is_empty();
        for ((basis, horizon), sums) in groups {
            let mut by_entity = IndexMap::with_capacity(sums.by_entity.len());
            for (entity, sum) in sums.by_entity {
                by_entity.insert(entity.clone(), sum.get_total()?);
            }
            let group = AggregatedMetric {
                metric_id: id.to_string(),
                basis,
                currency: (basis.aggregation != MetricAggregation::FactorQuantity)
                    .then_some(base_currency),
                theta_period_days: horizon.map(f64::from_bits),
                missing_positions: omissions.clone(),
                total: sums.total.get_total()?,
                by_entity,
            };
            if complete {
                output.aggregated.insert(id.clone(), group);
            } else {
                output.subtotals.entry(id.clone()).or_default().push(group);
            }
        }
    }
    output.unaggregated_metrics = unaggregated.into_iter().map(str::to_owned).collect();
    output.unaggregated_metrics.sort_unstable();
    Ok(output)
}

#[derive(Default)]
struct MetricTotals<'a> {
    total: NeumaierAccumulator,
    by_entity: IndexMap<&'a EntityId, NeumaierAccumulator>,
}

// A failed root metric withholds its qualified coordinates. A failed
// sibling does not invalidate an independent, base-owned measure.
fn missing_from_batch(position: &crate::valuation::PositionValue, id: &MetricId) -> bool {
    if position
        .inapplicable_metrics
        .iter()
        .any(|root| requested_key(root, id.as_str()))
    {
        return false;
    }
    let Some(result) = &position.valuation_result else {
        return true;
    };
    if result.get_measures().contains_key(id) {
        return false;
    }
    result
        .metric_failure
        .as_ref()
        .is_none_or(|failure| batch_omitted(failure, id.as_str()))
}

fn requested_key(root: &MetricId, id: &str) -> bool {
    id == root.as_str()
        || id
            .strip_prefix(root.as_str())
            .is_some_and(|tail| tail.starts_with("::"))
}

fn batch_omitted(failure: &MetricFailure, id: &str) -> bool {
    failure
        .metric_id
        .iter()
        .chain(&failure.withheld_metrics)
        .any(|root| requested_key(root, id))
}

pub(crate) fn theta_horizon(
    days: Option<f64>,
    value: f64,
    id: &MetricId,
    position_id: &PositionId,
) -> Result<f64> {
    days.filter(|d| d.is_finite() && (*d > 0.0 || (*d == 0.0 && value == 0.0)))
        .map(f64::abs)
        .ok_or_else(|| {
            crate::Error::invalid_input(format!(
                "metric '{id}' on '{position_id}' needs a valid theta horizon"
            ))
        })
}

/// How a position measure enters a portfolio-level linear form (the optimizer's
/// weighted sums).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MeasureKind {
    /// A size-independent level or ratio with no declared basis, such as
    /// `ytm` or `duration_mod`.
    Level,
    /// An amount in the position's native currency, linear in size.
    Money,
    /// A quantity of the named factor (a share count), linear in size.
    FactorQuantity,
    /// Linear in size, but with no portfolio sum under its declared basis
    /// (an unqualified Greek such as `delta`).
    Unaggregable,
}

/// Classify one position measure by the basis its producer declared, with the
/// same rules [`aggregate_metrics`] applies: an undeclared measure is a
/// per-unit level, a declared one is size-linear, and among those only an
/// additive basis has a portfolio sum, in money or in factor units.
pub(crate) fn measure_kind(metric_id: &MetricId, basis: Option<MetricBasis>) -> MeasureKind {
    match basis {
        None => MeasureKind::Level,
        Some(basis) if !basis.is_additive(metric_id) => MeasureKind::Unaggregable,
        Some(basis) if basis.aggregation == MetricAggregation::FactorQuantity => {
            MeasureKind::FactorQuantity
        }
        Some(_) => MeasureKind::Money,
    }
}

/// The spot rate the valuation stamped to convert a position into the base
/// currency, or one for a base-currency position.
pub(crate) fn fx_rate_for_position(
    position: &crate::valuation::PositionValue,
    base_currency: Currency,
) -> Result<f64> {
    let native = position.value_native.currency();
    if native == base_currency {
        return Ok(1.0);
    }
    position
        .fx_rate
        .filter(|rate| rate.is_finite() && *rate > 0.0)
        .ok_or(crate::Error::FxConversionFailed {
            from: native,
            to: base_currency,
        })
}

// A representable final contribution can have an overflowing or subnormal
// intermediate native value. Combine the exponents only on this rare path.
pub(crate) fn checked_contribution(value: f64, scale: f64, fx: f64) -> Result<f64> {
    let native = value * scale;
    let amount = if native.is_normal() || value == 0.0 || scale == 0.0 {
        native * fx
    } else {
        finstack_quant_core::math::scaled::ScaledFloat::new(value)
            .mul_scaled(finstack_quant_core::math::scaled::ScaledFloat::new(scale))
            .mul_scaled(finstack_quant_core::math::scaled::ScaledFloat::new(fx))
            .to_f64()
            .map_err(|_| {
                crate::Error::invalid_input("scaled metric contribution outside binary64 range")
            })?
    };
    if !amount.is_finite() || (amount == 0.0 && value != 0.0 && scale != 0.0) {
        return Err(crate::Error::invalid_input(
            "scaled metric contribution outside binary64 range",
        ));
    }
    Ok(amount)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Portfolio;
    use crate::position::{Position, PositionUnit};
    use crate::test_utils::market_with_usd;
    use crate::types::Entity;
    use crate::valuation::{PositionValue, value_portfolio};
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::money::fx::FxConversionPolicy;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use finstack_quant_valuations::metrics::ShockBasis;
    use finstack_quant_valuations::results::ValuationResult;
    use time::macros::date;

    #[test]
    fn portfolio_metric_maps_reject_noncanonical_wire_keys() {
        let invalid = "bucketed_dv01::USD_x2dOIS::10y";
        let aggregate = serde_json::json!({
            "aggregated": {invalid: {"metric_id": invalid, "basis": rate_basis(), "total": 1.0, "by_entity": {}}},
            "by_position": {}
        });
        assert!(serde_json::from_value::<PortfolioMetrics>(aggregate).is_err());
        let position = serde_json::json!({
            "aggregated": {},
            "by_position": {"POS": {"currency": "USD", "metrics": {invalid: 1.0}}}
        });
        assert!(serde_json::from_value::<PortfolioMetrics>(position).is_err());
    }

    fn rate_basis() -> MetricBasis {
        MetricBasis::new(MetricAggregation::NativeMoney, ShockBasis::DirectRate)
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
                    basis: rate_basis(),
                    currency: Some(Currency::USD),
                    theta_period_days: None,
                    missing_positions: Vec::new(),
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
        assert!(series.iter().all(|entry| entry.complete));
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
                    basis: rate_basis(),
                    currency: Some(Currency::USD),
                    theta_period_days: None,
                    missing_positions: Vec::new(),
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
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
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

        let market = market_with_usd();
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
        // The USD 1,003,875 redemption occurs in 31 ACT/365F days.
        // Central ±1 bp discount changes, allowing endpoint subtraction roundoff.
        assert!((position_metrics.metrics[&MetricId::Dv01] + 8.52606164393812).abs() < 1e-7);
        assert!((metrics.require_total("dv01").unwrap() + 8.52606164393812).abs() < 1e-7);
        assert!(Arc::ptr_eq(
            &position_metrics.metric_bases,
            &valuation.position_values["POS_001"].metric_bases,
        ));
    }

    fn metric_valuation(
        rows: impl IntoIterator<Item = (&'static str, Currency, IndexMap<MetricId, f64>)>,
    ) -> PortfolioValuation {
        let as_of = date!(2024 - 01 - 01);
        let mut position_values = IndexMap::new();
        for (i, (entity, currency, measures)) in rows.into_iter().enumerate() {
            let position_id = PositionId::new(format!("P{i}"));
            let valuation_result = ValuationResult::stamped(
                position_id.as_str(),
                as_of,
                Money::from((0_i64, currency)),
            )
            .with_measures(measures)
            .expect("finite measures");
            position_values.insert(
                position_id.clone(),
                PositionValue {
                    metric_bases: Arc::new(
                        valuation_result
                            .get_measures()
                            .keys()
                            .map(|id| (id.clone(), rate_basis()))
                            .collect(),
                    ),
                    position_id,
                    entity_id: EntityId::new(entity),
                    value_native: Money::from((0_i64, currency)),
                    value_base: Money::from((0_i64, Currency::USD)),
                    fx_rate: None,
                    fx_triangulated: None,
                    metric_scale: 1.0,
                    risk_metrics_complete: true,
                    risk_error: None,
                    inapplicable_metrics: Vec::new(),
                    valuation_result: Some(valuation_result.into()),
                },
            );
        }
        PortfolioValuation {
            as_of,
            position_values,
            total_base_currency: Money::from((0_i64, Currency::USD)),
            by_entity: IndexMap::new(),
            degraded_positions: Vec::new(),
            fx_collapse_policy: FxConversionPolicy::CashflowDate,
            provenance: None,
        }
    }

    #[test]
    fn aggregate_metrics_reports_fx_errors_in_position_order() {
        let valuation = metric_valuation(
            [Currency::EUR, Currency::GBP]
                .map(|currency| ("ENTITY", currency, IndexMap::from([(MetricId::Dv01, 1.0)]))),
        );

        let error =
            aggregate_metrics(&valuation).expect_err("both positions have missing FX quotes");
        assert!(matches!(
            error,
            crate::Error::FxConversionFailed {
                from: Currency::EUR,
                ..
            }
        ));
    }

    #[test]
    fn aggregate_metrics_preserves_first_seen_metric_and_entity_order() {
        let a = MetricId::composite(&MetricId::Cs01, &["A"]);
        let b = MetricId::composite(&MetricId::Cs01, &["B"]);
        let mut valuation = metric_valuation([
            ("Y", Currency::USD, IndexMap::from([(b.clone(), 3.0)])),
            (
                "X",
                Currency::USD,
                IndexMap::from([(a.clone(), 5.0), (b.clone(), 7.0)]),
            ),
            (
                "Y",
                Currency::USD,
                IndexMap::from([(b.clone(), -1.0), (a.clone(), 2.0)]),
            ),
        ]);
        // A failed CS01 batch leaves the independently published B mark intact.
        let partial = &mut valuation.position_values["P0"];
        partial.risk_metrics_complete = false;
        valuation
            .degraded_positions
            .push(partial.position_id.clone());
        Arc::make_mut(partial.valuation_result.as_mut().unwrap()).metric_failure =
            Some(Box::new(MetricFailure {
                metric_id: Some(a.clone()),
                withheld_metrics: vec![],
                cause: finstack_quant_core::ErrorKind::Validation,
                message: "invalid credit input".into(),
            }));
        let result = aggregate_metrics(&valuation).expect("valid metrics");
        assert!(result.aggregated.keys().eq([&b]));
        assert_eq!(
            result.subtotals[&a][0].missing_positions,
            [PositionId::new("P0")]
        );
        let entities = |key: &MetricId| {
            result
                .aggregated
                .get(key)
                .unwrap_or_else(|| &result.subtotals[key][0])
                .by_entity
                .iter()
                .map(|(id, total)| (id.as_str(), *total))
                .collect::<Vec<_>>()
        };
        assert_eq!(entities(&b), [("Y", 2.0), ("X", 7.0)]);
        assert_eq!(entities(&a), [("X", 5.0), ("Y", 2.0)]);
        assert!(!result.by_position["P0"].metrics.contains_key(&a));
        let round_trip: PortfolioMetrics =
            serde_json::from_value(serde_json::to_value(&result).unwrap()).unwrap();
        assert_eq!(round_trip.get_total(a.as_str()), None);
        assert_eq!(round_trip.subtotals[&a][0].total, 7.0);
    }

    #[test]
    fn published_zero_requires_coverage_only_for_its_own_batch() {
        let bucket = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "5y"]);
        let mut valuation = metric_valuation([
            (
                "A",
                Currency::USD,
                [(bucket.clone(), 0.0), (MetricId::Dv01, 3.0)].into(),
            ),
            ("B", Currency::USD, IndexMap::new()),
        ]);
        valuation.position_values["P1"].inapplicable_metrics = vec![MetricId::BucketedDv01];
        let complete = aggregate_metrics(&valuation).unwrap();
        assert_eq!(complete.require_total(bucket.as_str()).unwrap(), 0.0);

        let failed = &mut valuation.position_values["P1"];
        failed.inapplicable_metrics.clear();
        failed.risk_metrics_complete = false;
        valuation
            .degraded_positions
            .push(failed.position_id.clone());
        let result = Arc::make_mut(failed.valuation_result.as_mut().unwrap());
        result.metric_failure = Some(Box::new(MetricFailure {
            metric_id: Some(MetricId::Cs01),
            withheld_metrics: vec![MetricId::BucketedDv01],
            cause: finstack_quant_core::ErrorKind::Validation,
            message: "invalid credit input".into(),
        }));
        let partial = aggregate_metrics(&valuation).unwrap();
        assert_eq!(partial.require_total("dv01").unwrap(), 3.0);
        assert_eq!(partial.get_total(bucket.as_str()), None);
        assert_eq!(partial.subtotals[&bucket][0].total, 0.0);
        assert_eq!(
            partial.subtotals[&bucket][0].missing_positions,
            [PositionId::new("P1")]
        );
        assert!(
            partial
                .require_total("cs01")
                .unwrap_err()
                .to_string()
                .contains("unavailable")
        );
        assert!(!partial.subtotals.contains_key("cs01"));
        assert_eq!(
            partial.require_total("unknown").unwrap_err().kind(),
            finstack_quant_core::ErrorKind::NotFound
        );
    }

    #[test]
    fn streaming_metric_totals_preserve_mixed_sign_cancellation() {
        let metric = MetricId::Dv01;
        let valuation = metric_valuation([1e16, 1.0, -1e16].map(|value| {
            (
                "ENTITY",
                Currency::USD,
                IndexMap::from([(metric.clone(), value)]),
            )
        }));
        let result = aggregate_metrics(&valuation).expect("finite metrics");
        assert_eq!(result.aggregated[&metric].total, 1.0);
        assert_eq!(result.aggregated[&metric].by_entity["ENTITY"], 1.0);
        assert_eq!(result.by_position.len(), 3);
    }

    #[test]
    fn frozen_fx_applies_at_zero_pv_and_never_to_quantities() {
        let mut value = metric_valuation([("E", Currency::EUR, [(MetricId::Dv01, 10.0)].into())]);
        value.position_values["P0"].fx_rate = Some(1.25);
        assert_eq!(
            aggregate_metrics(&value).unwrap().get_total("dv01"),
            Some(12.50)
        );
        for rate in [None, Some(0.0), Some(-1.0), Some(f64::NAN)] {
            value.position_values["P0"].fx_rate = rate;
            assert!(aggregate_metrics(&value).is_err());
        }
        let delta = MetricId::composite(&MetricId::Delta, &["EUR-LEG"]);
        let mut value = metric_valuation([("E", Currency::EUR, [(delta.clone(), 1.0)].into())]);
        Arc::make_mut(&mut value.position_values["P0"].metric_bases).insert(
            delta.clone(),
            MetricBasis::new(MetricAggregation::FactorQuantity, ShockBasis::None),
        );
        assert_eq!(
            aggregate_metrics(&value).unwrap().get_total(delta.as_str()),
            Some(1.0)
        );
    }

    #[test]
    fn complete_scale_fx_product_survives_intermediate_range_loss() {
        for (raw, scale, rate, expected) in [
            (f64::MAX, 2.0, 0.25, f64::MAX / 2.0),
            (1e-300, -1e-100, 1e200, -1e-200),
        ] {
            let mut value =
                metric_valuation([("E", Currency::EUR, [(MetricId::Dv01, raw)].into())]);
            value.position_values["P0"].metric_scale = scale;
            value.position_values["P0"].fx_rate = Some(rate);
            let report = aggregate_metrics(&value).unwrap();
            assert!((report.require_total("dv01").unwrap() / expected - 1.0).abs() < 1e-14);
            assert_eq!(
                report.by_position["P0"].unrepresentable_metrics,
                [MetricId::Dv01]
            );
            assert!(!report.by_position["P0"].metrics.contains_key("dv01"));
        }
        assert!(checked_contribution(f64::MAX, 2.0, 1.0).is_err());
    }

    #[test]
    fn theta_horizons_and_credit_experiments_are_distinct() {
        let credit = MetricId::composite(&MetricId::Cs01, &["ACME"]);
        let mut value = metric_valuation([1.0, 7.0].map(|days| {
            (
                "E",
                Currency::USD,
                [
                    (MetricId::Theta, 10.0),
                    (MetricId::ThetaPeriodDays, days),
                    (credit.clone(), 5.0),
                ]
                .into(),
            )
        }));
        for (position, shock) in value
            .position_values
            .values_mut()
            .zip([ShockBasis::ParSpread, ShockBasis::ZSpread])
        {
            position.metric_bases = Arc::new(
                [
                    (
                        MetricId::Theta,
                        MetricBasis::new(MetricAggregation::ThetaPeriodMoney, ShockBasis::None),
                    ),
                    (
                        credit.clone(),
                        MetricBasis::new(MetricAggregation::NativeMoney, shock),
                    ),
                ]
                .into(),
            );
        }
        let report = aggregate_metrics(&value).unwrap();
        assert_eq!(report.get_total("theta"), None);
        assert_eq!(report.subtotals["theta"][1].theta_period_days, Some(7.0));
        assert_eq!(report.get_total(credit.as_str()), None);
        assert_eq!(report.metric_series(&MetricId::Cs01).len(), 2);
        assert!(
            report
                .metric_series(&MetricId::Cs01)
                .iter()
                .all(|entry| !entry.complete)
        );
        assert_eq!(
            report.metric_series(&MetricId::Cs01)[1].basis.shock,
            ShockBasis::ZSpread
        );
        let restored: PortfolioMetrics =
            serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
        assert_eq!(
            restored.subtotals[&credit][1].basis.shock,
            ShockBasis::ZSpread
        );
        let result = Arc::make_mut(
            value.position_values["P1"]
                .valuation_result
                .as_mut()
                .unwrap(),
        );
        result
            .set_measure(MetricId::ThetaPeriodDays, 1.0)
            .expect("finite measure");
        assert_eq!(
            aggregate_metrics(&value).unwrap().get_total("theta"),
            Some(20.0)
        );
        Arc::make_mut(
            value.position_values["P1"]
                .valuation_result
                .as_mut()
                .unwrap(),
        )
        .retain_measures(|id| *id != MetricId::ThetaPeriodDays);
        let mixed = aggregate_metrics(&value).expect("mixed analytic/horizon theta succeeds");
        assert_eq!(mixed.get_total("theta"), None);
        assert!(mixed.unaggregated_metrics.iter().any(|m| m == "theta"));
        assert_eq!(mixed.subtotals["theta"].len(), 1);
        assert_eq!(mixed.subtotals["theta"][0].theta_period_days, Some(1.0));
        assert_eq!(mixed.subtotals["theta"][0].total, 10.0);
        assert_eq!(
            mixed.subtotals["theta"][0].missing_positions,
            vec![PositionId::new("P1")]
        );
        assert_eq!(mixed.by_position["P1"].metrics.get("theta"), Some(&10.0));

        // Invalid explicit horizon stamps still error.
        Arc::make_mut(
            value.position_values["P1"]
                .valuation_result
                .as_mut()
                .unwrap(),
        )
        .set_measure(MetricId::ThetaPeriodDays, -1.0)
        .expect("finite measure");
        assert!(aggregate_metrics(&value).is_err());
    }
}
