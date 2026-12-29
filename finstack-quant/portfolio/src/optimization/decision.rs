//! Decision-space construction, weighting denominators, and per-position LP features.

use super::problem::PortfolioOptimizationProblem;
use super::types::{GROSS_BASE_TOL, MIN_WEIGHT_TOL, PV_PER_UNIT_TOL};
use super::types::{MetricExpr, MissingMetricPolicy, Objective, WeightingScheme};
use crate::error::{Error, Result};
use crate::position::PositionUnit;
use crate::types::{AttributeValue, EntityId, PositionId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::{MetricBasis, MetricId};
use indexmap::IndexMap;
use std::sync::Arc;

/// Result of building the decision space: items, features, current weights, and total PV.
type DecisionSpaceResult = (
    Vec<DecisionItem>,
    Vec<DecisionFeatures>,
    IndexMap<PositionId, f64>,
    OptimizationDenominators,
);

#[derive(Clone, Copy, Debug)]
pub(crate) struct OptimizationDenominators {
    pub gross_pv_base: f64,
    pub gross_notional: f64,
    /// Signed sum of existing base PVs.
    pub net_pv_base: f64,
    /// Signed sum of existing base deal notionals.
    pub net_notional: f64,
}

impl OptimizationDenominators {
    /// The budget `Σw` synthesized when the problem declares none: the net
    /// share `Σw₀ = net / gross` of the starting book, which keeps a long-only
    /// book at exactly 1 (net and gross are the same sum) and leaves a
    /// long-short book feasible as it stands. An empty or zero-gross book gets 1.
    pub(crate) fn implicit_budget(self, weighting: WeightingScheme) -> f64 {
        let (net, gross) = match weighting {
            WeightingScheme::NotionalWeight => (self.net_notional, self.gross_notional),
            WeightingScheme::ValueWeight | WeightingScheme::UnitScaling => {
                (self.net_pv_base, self.gross_pv_base)
            }
        };
        if gross > GROSS_BASE_TOL {
            net / gross
        } else {
            1.0
        }
    }
}

/// Internal representation of a decision variable.
#[derive(Clone, Debug)]
pub(crate) struct DecisionItem {
    pub position_id: PositionId,
    pub entity_id: EntityId,
    /// Whether this represents an existing portfolio position.
    pub is_existing: bool,
    /// Whether this position is held (weight locked to current).
    pub is_held: bool,
    /// Current quantity held (if any).
    ///
    /// Held positions retain this quantity under every weighting scheme;
    /// `UnitScaling` also uses it as the live multiplier baseline.
    pub current_quantity: f64,
    /// Quantity unit, used to convert scale-factor units back to
    /// [`crate::position::Position::quantity`] after ValueWeight /
    /// NotionalWeight reconstruction.
    pub unit: PositionUnit,
    /// Whether this position's pricing failed and its PV came from the
    /// PV-only fallback (its valuation carries a `risk_error`).
    pub metrics_failed: bool,
    /// Whether an input the objective or a metric bound reads is missing.
    pub missing_inputs: bool,
}

/// Per‑decision‑variable features used to build linear forms.
#[derive(Clone, Debug)]
pub(crate) struct DecisionFeatures {
    /// Current base‑currency PV (scaled by quantity; 0 for candidates).
    pub pv_base: f64,
    /// Base-currency PV per 1.0 of [`crate::position::Position::scale_factor`]
    /// (not raw `Position::quantity`). A `Percentage` holding of `50`
    /// therefore uses scale `0.5`. Used to reconstruct implied quantities
    /// under [`WeightingScheme::ValueWeight`].
    pub pv_per_unit: f64,
    /// Absolute base-currency instrument deal notional per 1.0 of scale.
    /// Zero when the weighting scheme
    /// is not [`WeightingScheme::NotionalWeight`].
    pub deal_notional_abs: f64,
    /// Metric measures keyed by canonical [`MetricId`] (as in
    /// `ValuationResult::get_measures`), per one instrument in its native currency.
    pub measures: IndexMap<MetricId, f64>,
    /// Registry aggregation basis of each measure, keyed by [`MetricId`].
    pub measure_bases: Arc<IndexMap<MetricId, MetricBasis>>,
    /// Factor turning a native-currency money measure into its LP
    /// coefficient, so that `wᵢ · coefficient` is the position's base-currency
    /// amount per unit of the weighting denominator. `None` when the weight
    /// cannot carry the amount (zero PV under ValueWeight, zero deal notional
    /// under NotionalWeight).
    pub money_scale: Option<f64>,
    /// Attributes used by attribute‑based constraints and filters.
    pub attributes: IndexMap<String, AttributeValue>,
    /// Minimum weight bound.
    pub min_weight: f64,
    /// Maximum weight bound.
    pub max_weight: f64,
    /// Name of the bound that set `min_weight`: the label of a user
    /// `WeightBounds` (`weight_bounds` when unlabeled) or `candidate_bounds`
    /// for a candidate's declared bounds. `None` while the side is still
    /// the scheme's default box for an existing position.
    pub min_weight_label: Option<String>,
    /// Name of the bound that set `max_weight`, under the same rule as
    /// [`Self::min_weight_label`].
    pub max_weight_label: Option<String>,
}

/// Bound name of an unlabeled user `WeightBounds`.
pub(crate) const WEIGHT_BOUNDS_LABEL: &str = "weight_bounds";
/// Bound name of a candidate's own declared `min_weight`/`max_weight`.
pub(crate) const CANDIDATE_BOUNDS_LABEL: &str = "candidate_bounds";

/// One declared weight bound of a free decision variable.
///
/// Reported in `constraint_slacks` under `{label}[{position_id}].min` or
/// `.max`, with slack `w - min` or `max - w`, so a position held at its
/// bound is classified as binding by the same slack rule as every row.
pub(crate) struct WeightBoundSlack {
    /// Index of the decision variable.
    pub index: usize,
    /// Reported constraint name.
    pub name: String,
    /// The bound's weight.
    pub bound: f64,
    /// Whether this is the upper bound.
    pub is_max: bool,
}

/// Every declared, finite weight bound of a free decision variable.
///
/// Default boxes are not declared limits and are skipped, as are held and
/// frozen positions, whose weight is pinned to its current value.
pub(crate) fn weight_bound_slacks(
    items: &[DecisionItem],
    features: &[DecisionFeatures],
) -> Vec<WeightBoundSlack> {
    let mut bounds = Vec::new();
    for (index, (item, feat)) in items.iter().zip(features).enumerate() {
        if item.is_held {
            continue;
        }
        for (label, bound, is_max) in [
            (&feat.min_weight_label, feat.min_weight, false),
            (&feat.max_weight_label, feat.max_weight, true),
        ] {
            if let Some(label) = label
                && bound.is_finite()
            {
                bounds.push(WeightBoundSlack {
                    index,
                    name: format!(
                        "{label}[{}].{}",
                        item.position_id,
                        if is_max { "max" } else { "min" }
                    ),
                    bound,
                    is_max,
                });
            }
        }
    }
    bounds
}

impl DecisionFeatures {
    /// Whether both sides are still the scheme's default box for an existing
    /// position. The first matching user `WeightBounds` replaces a default
    /// box; further user bounds intersect with it.
    pub(crate) fn has_default_bounds(&self) -> bool {
        self.min_weight_label.is_none() && self.max_weight_label.is_none()
    }
}

fn is_missing_required_metrics(
    problem: &PortfolioOptimizationProblem,
    entity_id: &EntityId,
    position_id: &PositionId,
    measures: &IndexMap<MetricId, f64>,
    attributes: &IndexMap<String, AttributeValue>,
) -> bool {
    let objective = match &problem.objective {
        Objective::Maximize(expr) | Objective::Minimize(expr) => expr,
    };
    std::iter::once(objective)
        .chain(
            problem
                .constraints
                .iter()
                .filter_map(|constraint| match constraint {
                    super::constraints::Constraint::MetricBound { metric, .. } => Some(metric),
                    _ => None,
                }),
        )
        .any(|expression| {
            let (metric, filter) = match expression {
                MetricExpr::WeightedSum { metric, filter }
                | MetricExpr::ValueWeightedAverage { metric, filter } => (metric, filter),
            };
            filter
                .as_ref()
                .is_none_or(|filter| filter.matches(entity_id, position_id, attributes))
                && metric.resolve(measures, attributes, 0.0).is_none()
        })
}

fn validate_attributes(
    owner_kind: &str,
    id: &PositionId,
    attributes: &IndexMap<String, AttributeValue>,
) -> Result<()> {
    for (key, value) in attributes {
        if let AttributeValue::Number(num) = value
            && !num.is_finite()
        {
            return Err(Error::invalid_input(format!(
                "{owner_kind} '{id}' has non-finite numeric attribute '{key}' ({num})"
            )));
        }
    }
    Ok(())
}

/// The factor turning a money measure (per instrument, native currency) into
/// its LP coefficient under `weighting`.
///
/// The coefficient is chosen so that `wᵢ · cᵢ · D = mᵢ · fxᵢ · scaleᵢ`, the
/// position's base-currency amount, where `D` is the weight denominator:
/// - `ValueWeight` (D = gross base PV): `cᵢ = mᵢ · fxᵢ / pv_per_unitᵢ`.
/// - `NotionalWeight` (D = gross base notional): `cᵢ = mᵢ · fxᵢ / notionalᵢ`.
/// - `UnitScaling` (w a multiplier, D = 1): `cᵢ = mᵢ · fxᵢ · scaleᵢ`.
///
/// `None` when the divisor is zero: such a position has no weight that could
/// carry its amount.
fn money_scale(
    weighting: WeightingScheme,
    fx_rate: f64,
    pv_per_unit: f64,
    deal_notional_abs: f64,
    metric_scale: f64,
) -> Option<f64> {
    let per_unit_of = |divisor: f64| (divisor.abs() > PV_PER_UNIT_TOL).then(|| fx_rate / divisor);
    match weighting {
        WeightingScheme::ValueWeight => per_unit_of(pv_per_unit),
        WeightingScheme::NotionalWeight => per_unit_of(deal_notional_abs),
        WeightingScheme::UnitScaling => Some(fx_rate * metric_scale),
    }
}

fn pv_per_scale_unit(pv_base: f64, scale: f64) -> f64 {
    if scale != 0.0 { pv_base / scale } else { 0.0 }
}

/// Base-currency PV per 1.0 of [`crate::position::Position::scale_factor`],
/// derived directly from the unscaled instrument PV when available so
/// zero-quantity tradeables retain their true unit PV.
fn unscaled_pv_per_scale_unit(
    entry: &crate::valuation::PositionValue,
    fx_rate: f64,
    fallback_scale: f64,
) -> Result<f64> {
    let pv_per_unit = match &entry.valuation_result {
        Some(val_result) => val_result.value.amount() * fx_rate,
        None => pv_per_scale_unit(entry.value_base.amount(), fallback_scale),
    };
    if !pv_per_unit.is_finite() {
        return Err(Error::invalid_input(format!(
            "non-finite base-currency PV per unit ({pv_per_unit}) for position '{}'",
            entry.position_id
        )));
    }
    Ok(pv_per_unit)
}

/// Absolute deal notional converted to the portfolio reporting currency.
fn require_deal_notional_abs(
    instrument: &dyn Instrument,
    id: &str,
    portfolio: &crate::Portfolio,
    market: &MarketContext,
) -> Result<f64> {
    let notional = instrument.notional()?.ok_or_else(|| {
        Error::invalid_input(format!(
            "NotionalWeight requires instrument.notional() for '{id}'; \
                 the instrument does not carry deal notional"
        ))
    })?;
    Ok(
        crate::fx::convert_to_base(notional, portfolio.as_of, market, portfolio.base_currency)?
            .amount()
            .abs(),
    )
}

/// Validate candidate definitions and assemble a unit-quantity portfolio so
/// candidates can be priced in the same [`crate::evaluation::PortfolioEvaluationPlan`]
/// as the starting portfolio.
pub(crate) fn build_candidate_portfolio(
    problem: &PortfolioOptimizationProblem,
) -> Result<Option<crate::Portfolio>> {
    for candidate in &problem.trade_universe.candidates {
        let (min, max) = (candidate.min_weight, candidate.max_weight);
        if !min.is_finite() || !max.is_finite() || min > max {
            return Err(Error::invalid_input(format!(
                "candidate '{}' weight bounds min ({min}) and max ({max}) must be finite \
                 with min <= max",
                candidate.id
            )));
        }
        if problem
            .portfolio
            .get_position(candidate.id.as_str())
            .is_some()
        {
            return Err(Error::invalid_input(format!(
                "candidate position ID '{}' already exists in the portfolio",
                candidate.id
            )));
        }
        validate_attributes("candidate", &candidate.id, &candidate.attributes)?;
    }

    if problem.trade_universe.candidates.is_empty() {
        return Ok(None);
    }

    let mut builder = crate::Portfolio::builder("CANDIDATES")
        .base_currency(problem.portfolio.base_currency)
        .as_of(problem.portfolio.as_of)
        .entity(crate::types::Entity::new("CANDIDATE_POOL"));

    for candidate in &problem.trade_universe.candidates {
        let mut pos = crate::position::Position::new(
            candidate.id.clone(),
            "CANDIDATE_POOL",
            candidate.instrument.id(),
            Arc::clone(&candidate.instrument),
            1.0,
            candidate.unit,
        )
        .map_err(|e| Error::invalid_input(e.to_string()))?;

        pos.attributes.clone_from(&candidate.attributes);
        builder = builder.position(pos);
    }

    let candidate_portfolio = builder
        .build()
        .map_err(|e| Error::invalid_input(e.to_string()))?;
    Ok(Some(candidate_portfolio))
}

/// Build decision items and associated features from the portfolio and trade universe.
pub(crate) fn build_decision_space(
    problem: &PortfolioOptimizationProblem,
    valuation: &crate::valuation::PortfolioValuation,
    candidate_valuation: Option<&crate::valuation::PortfolioValuation>,
    required_metrics: &[MetricId],
    market: &MarketContext,
) -> Result<DecisionSpaceResult> {
    let mut items = Vec::new();
    let mut features = Vec::new();
    let mut current_weights = IndexMap::new();

    let mut gross_pv_acc = NeumaierAccumulator::new();
    let mut net_pv_acc = NeumaierAccumulator::new();
    let mut gross_notional_acc = NeumaierAccumulator::new();
    let mut net_notional_acc = NeumaierAccumulator::new();
    let mut position_notionals: IndexMap<PositionId, f64> = IndexMap::new();

    for position in problem.portfolio.positions() {
        validate_attributes("position", &position.position_id, &position.attributes)?;
        let pv_entry = valuation
            .position_values
            .get(&position.position_id)
            .ok_or_else(|| {
                Error::invalid_input(format!(
                    "missing valuation for position '{}'",
                    position.position_id
                ))
            })?;

        let pv_base = pv_entry.value_base.amount();
        gross_pv_acc.add(pv_base.abs())?;
        net_pv_acc.add(pv_base)?;
        let deal_notional_abs = if matches!(problem.weighting, WeightingScheme::NotionalWeight) {
            let deal_abs = require_deal_notional_abs(
                position.instrument.as_ref(),
                position.position_id.as_str(),
                &problem.portfolio,
                market,
            )?;
            let signed_notional = deal_abs * position.scale_factor();
            position_notionals.insert(position.position_id.clone(), signed_notional);
            gross_notional_acc.add(signed_notional.abs())?;
            net_notional_acc.add(signed_notional)?;
            deal_abs
        } else {
            0.0
        };

        let mut measures = IndexMap::new();
        if let Some(val_result) = &pv_entry.valuation_result {
            measures = val_result.get_measures().clone();
        } else if !required_metrics.is_empty()
            && matches!(problem.missing_metric_policy, MissingMetricPolicy::Strict)
        {
            return Err(Error::valuation(
                position.position_id.clone(),
                finstack_quant_core::ErrorKind::Validation,
                "valuation result missing required metrics",
            ));
        }

        let missing_required_metrics = is_missing_required_metrics(
            problem,
            &position.entity_id,
            &position.position_id,
            &measures,
            &position.attributes,
        );

        let explicit_hold = if let Some(ref held) = problem.trade_universe.held_filter {
            held.matches(
                &position.entity_id,
                &position.position_id,
                &position.attributes,
            )
        } else {
            false
        };

        let is_tradeable = problem.trade_universe.tradeable_filter.matches(
            &position.entity_id,
            &position.position_id,
            &position.attributes,
        );
        let is_excluded = !is_tradeable && !explicit_hold;
        let freeze_for_missing_metrics = missing_required_metrics
            && matches!(problem.missing_metric_policy, MissingMetricPolicy::Exclude);
        let is_held = explicit_hold || is_excluded || freeze_for_missing_metrics;

        let fx_rate =
            crate::metrics::fx_rate_for_position(pv_entry, problem.portfolio.base_currency)?;
        let pv_per_unit = unscaled_pv_per_scale_unit(pv_entry, fx_rate, position.scale_factor())?;
        if matches!(problem.weighting, WeightingScheme::ValueWeight)
            && !is_held
            && pv_per_unit.abs() <= PV_PER_UNIT_TOL
        {
            return Err(Error::invalid_input(format!(
                "existing position {} has zero base-currency PV per unit under ValueWeight; \
                 cannot reconstruct a non-zero optimized quantity",
                position.position_id
            )));
        }

        items.push(DecisionItem {
            position_id: position.position_id.clone(),
            entity_id: position.entity_id.clone(),
            is_existing: true,
            is_held,
            current_quantity: position.quantity,
            unit: position.unit,
            metrics_failed: pv_entry.risk_error.is_some(),
            missing_inputs: missing_required_metrics,
        });

        // UnitScaling variables are nonnegative multipliers, including for
        // short or negative-PV deals. Their budget/explicit bounds limit growth.
        let (min_weight, max_weight) = match problem.weighting {
            WeightingScheme::UnitScaling => (0.0, f64::INFINITY),
            WeightingScheme::NotionalWeight if position.scale_factor() < 0.0 => (-1.0, 0.0),
            WeightingScheme::ValueWeight if pv_base < 0.0 => (-1.0, 0.0),
            _ => (0.0, 1.0),
        };
        features.push(DecisionFeatures {
            pv_base,
            pv_per_unit,
            deal_notional_abs,
            measures,
            measure_bases: Arc::clone(&pv_entry.metric_bases),
            money_scale: money_scale(
                problem.weighting,
                fx_rate,
                pv_per_unit,
                deal_notional_abs,
                pv_entry.metric_scale,
            ),
            attributes: position.attributes.clone(),
            min_weight,
            max_weight,
            min_weight_label: None,
            max_weight_label: None,
        });
    }

    for candidate in &problem.trade_universe.candidates {
        let val_entry = candidate_valuation
            .and_then(|v| v.position_values.get(&candidate.id))
            .ok_or_else(|| {
                Error::valuation(
                    candidate.id.clone(),
                    finstack_quant_core::ErrorKind::NotFound,
                    "failed to value candidate",
                )
            })?;

        let fx_rate =
            crate::metrics::fx_rate_for_position(val_entry, problem.portfolio.base_currency)?;
        let unit_scale = candidate.unit.scale_of(1.0);
        let pv_per_unit = unscaled_pv_per_scale_unit(val_entry, fx_rate, unit_scale)?;
        let deal_notional_abs = if matches!(problem.weighting, WeightingScheme::NotionalWeight) {
            require_deal_notional_abs(
                candidate.instrument.as_ref(),
                candidate.id.as_str(),
                &problem.portfolio,
                market,
            )?
        } else {
            0.0
        };
        // ValueWeight reconstructs implied quantities as
        // `(w_star * gross_pv_base) / pv_per_unit` in scale-factor units.
        // A zero `pv_per_unit` candidate with any non-zero admissible weight
        // (long or short) would silently collapse to zero quantity. Reject
        // up-front unless the candidate is explicitly disabled at `[0, 0]`.
        if matches!(problem.weighting, WeightingScheme::ValueWeight)
            && pv_per_unit.abs() <= PV_PER_UNIT_TOL
            && (candidate.min_weight.abs() > PV_PER_UNIT_TOL
                || candidate.max_weight.abs() > PV_PER_UNIT_TOL)
        {
            return Err(Error::invalid_input(format!(
                "candidate {} has zero base-currency PV under the current market; \
                 ValueWeight optimisation cannot reconstruct a quantity from a target weight. \
                 Remove the candidate, fix its market data, or switch weighting scheme.",
                candidate.id
            )));
        }

        let measures = val_entry
            .valuation_result
            .as_ref()
            .map(|r| r.get_measures().clone())
            .unwrap_or_default();
        let missing_required_metrics = is_missing_required_metrics(
            problem,
            &candidate.entity_id,
            &candidate.id,
            &measures,
            &candidate.attributes,
        );

        items.push(DecisionItem {
            position_id: candidate.id.clone(),
            entity_id: candidate.entity_id.clone(),
            is_existing: false,
            is_held: missing_required_metrics
                && matches!(problem.missing_metric_policy, MissingMetricPolicy::Exclude),
            current_quantity: 0.0,
            unit: candidate.unit,
            metrics_failed: val_entry.risk_error.is_some(),
            missing_inputs: missing_required_metrics,
        });

        let candidate_min_weight = if problem.trade_universe.allow_short_candidates
            && candidate.min_weight.abs() < MIN_WEIGHT_TOL
        {
            -candidate.max_weight
        } else {
            candidate.min_weight
        };

        features.push(DecisionFeatures {
            pv_base: 0.0, // Currently held value is 0
            pv_per_unit,
            deal_notional_abs,
            measures,
            measure_bases: Arc::clone(&val_entry.metric_bases),
            money_scale: money_scale(
                problem.weighting,
                fx_rate,
                pv_per_unit,
                deal_notional_abs,
                val_entry.metric_scale,
            ),
            attributes: candidate.attributes.clone(),
            min_weight: candidate_min_weight,
            max_weight: candidate.max_weight,
            min_weight_label: Some(CANDIDATE_BOUNDS_LABEL.to_string()),
            max_weight_label: Some(CANDIDATE_BOUNDS_LABEL.to_string()),
        });
    }

    let gross_pv_base = gross_pv_acc.get_total()?;
    let net_pv_base = net_pv_acc.get_total()?;
    let gross_notional = gross_notional_acc.get_total()?;
    let net_notional = net_notional_acc.get_total()?;

    match problem.weighting {
        WeightingScheme::NotionalWeight => {
            // Signed deal-notional / gross absolute deal-notional.
            // notional_i = |instrument.notional().amount()| * scale_factor().
            if gross_notional.abs() > GROSS_BASE_TOL {
                for item in &items {
                    if item.is_existing {
                        let notional = position_notionals
                            .get(&item.position_id)
                            .copied()
                            .unwrap_or(0.0);
                        current_weights.insert(item.position_id.clone(), notional / gross_notional);
                    } else {
                        current_weights.insert(item.position_id.clone(), 0.0);
                    }
                }
            } else {
                for item in &items {
                    current_weights.insert(item.position_id.clone(), 0.0);
                }
            }
        }
        WeightingScheme::UnitScaling => {
            for item in &items {
                current_weights.insert(
                    item.position_id.clone(),
                    if item.is_existing { 1.0 } else { 0.0 },
                );
            }
        }
        WeightingScheme::ValueWeight => {
            // For ValueWeight: use signed PV / gross market value
            // This handles hedged portfolios where net PV is ~0 but we still want meaningful weights.
            if gross_pv_base.abs() > GROSS_BASE_TOL {
                for (item, feat) in items.iter().zip(&features) {
                    if item.is_existing {
                        current_weights
                            .insert(item.position_id.clone(), feat.pv_base / gross_pv_base);
                    } else {
                        current_weights.insert(item.position_id.clone(), 0.0);
                    }
                }
            } else {
                for item in &items {
                    current_weights.insert(item.position_id.clone(), 0.0);
                }
            }
        }
    }

    Ok((
        items,
        features,
        current_weights,
        OptimizationDenominators {
            gross_pv_base,
            gross_notional,
            net_pv_base,
            net_notional,
        },
    ))
}
