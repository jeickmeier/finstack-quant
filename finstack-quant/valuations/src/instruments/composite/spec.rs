//! Unresolved composite specification: construction, validation,
//! initialization, and quantity resolution.

use super::instrument::CompositeInstrument;
use super::reporting::CompositeRebalanceResult;
use super::spec_support::{
    CompositeLegSpec, CompositeMarketObservation, CompositeState, MAX_COMPOSITE_DEPTH,
    MAX_COMPOSITE_LEGS, MIN_ABS_INPUT, RebalanceRule, WeightingMethod, convert_amount, leg_index,
    normalized_scores, unit_pnl_series, validate_history,
};
use crate::instruments::json_loader::InstrumentJson;
use crate::instruments::{Instrument, PricingOptions};
use crate::metrics::{MetricAggregation, MetricId};
use crate::results::composite::ResolvedCompositeLeg;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::expr::{CompiledExpr, Expr, SimpleContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::stats::exact::sample_volatility;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[cfg(test)]
thread_local! {
    pub(super) static LEG_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static DEFINITION_HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Annualize unit P&L sample variance before rounding its square root.
///
/// Shared by volatility weighting and the user-defined `leg.{id}.volatility` column
/// so both record one definition.
fn annualized_volatility(pnl: &[f64], annualization_factor: f64) -> Result<f64> {
    if pnl.len() < 2 || pnl.iter().any(|value| !value.is_finite()) {
        return Err(Error::Validation(
            "unit-P&L volatility requires at least two finite observations".to_string(),
        ));
    }
    sample_volatility(pnl, annualization_factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_pnl_annualization_preserves_sample_scale_and_validation() -> Result<()> {
        // Two observations separated by u have sample variance u²/2. With
        // u the smallest subnormal, eight periods give exactly 2u annually.
        let pnl = [0.0, f64::from_bits(1)];
        assert_eq!(annualized_volatility(&pnl, 8.0)?.to_bits(), 2);
        // At half a period the exact root is u/2, a tie with zero.
        assert!(matches!(
            annualized_volatility(&pnl, 0.5),
            Err(Error::Internal(message))
                if message == "sample projection outside the finite nonzero binary64 range"
        ));
        for invalid in [&[][..], &[1.0], &[1.0, f64::NAN], &[f64::INFINITY, 0.0]] {
            assert!(matches!(
                annualized_volatility(invalid, 252.0),
                Err(Error::Validation(message))
                    if message == "unit-P&L volatility requires at least two finite observations"
            ));
        }
        Ok(())
    }
}

/// Market, date and pricing options used when weighting prices the legs.
struct LegPricing<'a> {
    market: &'a MarketContext,
    as_of: Date,
    options: &'a PricingOptions,
}

fn is_monetary_metric(
    instrument: &dyn Instrument,
    metric: &MetricId,
    market: &MarketContext,
    options: &PricingOptions,
) -> bool {
    let registry = options
        .metric_registry
        .as_deref()
        .unwrap_or_else(|| instrument.family().metrics());
    registry
        .metric_basis_in_market(metric, instrument, market)
        .is_some_and(|basis| {
            matches!(
                basis.aggregation,
                MetricAggregation::NativeMoney | MetricAggregation::ThetaPeriodMoney
            )
        })
}

struct VolatilityWeightingConfig<'a> {
    anchor_leg_id: &'a InstrumentId,
    anchor_quantity: f64,
    lookback: usize,
    min_observations: usize,
    annualization_factor: f64,
}

/// Unresolved composite definition and rebalance policy.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeSpec {
    /// Stable composite instrument identifier.
    pub id: InstrumentId,
    /// Currency in which value, P&L, additive risk, and capital are reported.
    pub reporting_currency: Currency,
    /// Positive return denominator per composite unit.
    pub capital: Money,
    /// Self-contained underlying instrument definitions.
    pub legs: Vec<CompositeLegSpec>,
    /// Rule used to resolve quantities at initialization and rebalance.
    pub weighting_method: WeightingMethod,
    /// Dates on which explicit dynamic resolution becomes eligible.
    pub rebalance_rule: RebalanceRule,
    /// Ordered market FX direction for whole-composite FX01.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx01_pair: Option<crate::instruments::FxPair>,
    /// Scenario-selection and reporting metadata.
    pub attributes: Attributes,
}

impl CompositeSpec {
    /// Construct an unresolved composite specification.
    ///
    /// The constructor does not validate. Call [`Self::validate`] or
    /// [`Self::initialize`] / [`Self::initialize_fixed`] before pricing.
    ///
    /// # Arguments
    ///
    /// * `id` - Stable composite identifier used for pricing, serialization,
    ///   and primitive exposure paths.
    /// * `reporting_currency` - Currency for capital, value, additive risk,
    ///   cashflows, P&L, and period returns.
    /// * `capital` - Positive return denominator per composite unit; amount
    ///   must be finite and denominated in `reporting_currency`.
    /// * `legs` - At least two self-contained signed legs with unique
    ///   identifiers that match their embedded instruments.
    /// * `weighting_method` - Policy used only during initialization or
    ///   explicit rebalance; pricing never re-solves quantities.
    /// * `rebalance_rule` - Manual, explicit-date, or calendar-aware rule
    ///   that marks when a new state becomes eligible.
    #[must_use]
    pub fn new(
        id: impl Into<InstrumentId>,
        reporting_currency: Currency,
        capital: Money,
        legs: Vec<CompositeLegSpec>,
        weighting_method: WeightingMethod,
        rebalance_rule: RebalanceRule,
    ) -> Self {
        Self {
            id: id.into(),
            reporting_currency,
            capital,
            legs,
            weighting_method,
            rebalance_rule,
            fx01_pair: None,
            attributes: Attributes::new(),
        }
    }

    /// Validate the complete embedded instrument tree and weighting policy.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid capital, leg counts, identifiers, embedded
    /// instruments, scores, anchors, expressions, schedules, or resource limits.
    pub fn validate(&self) -> Result<()> {
        let mut seen = Vec::new();
        let mut count = 0usize;
        let check_tree_dups = self
            .legs
            .iter()
            .any(|leg| matches!(leg.instrument.as_ref(), InstrumentJson::Composite(_)));
        self.validate_tree(0, &mut count, check_tree_dups.then_some(&mut seen))
    }

    fn validate_tree<'a>(
        &'a self,
        depth: usize,
        count: &mut usize,
        mut seen: Option<&mut Vec<(&'a str, &'a InstrumentJson)>>,
    ) -> Result<()> {
        if depth >= MAX_COMPOSITE_DEPTH {
            return Err(Error::Validation(format!(
                "composite '{}' exceeds maximum nesting depth {MAX_COMPOSITE_DEPTH}",
                self.id
            )));
        }
        if self.legs.len() < 2 {
            return Err(Error::Validation(format!(
                "composite '{}' requires at least two legs",
                self.id
            )));
        }
        if !self.capital.amount().is_finite()
            || self.capital.amount() <= 0.0
            || self.capital.currency() != self.reporting_currency
        {
            return Err(Error::Validation(format!(
                "composite '{}' capital must be positive and denominated in {}",
                self.id, self.reporting_currency
            )));
        }
        if let Some(pair) = self.fx01_pair
            && pair.base == pair.quote
        {
            return Err(Error::Validation(
                "composite FX01 requires distinct currencies".into(),
            ));
        }
        self.rebalance_rule.validate()?;
        let use_hash = self.legs.len() > 16;
        let mut local_ids = use_hash.then(|| {
            finstack_quant_core::FxHashSet::with_capacity_and_hasher(
                self.legs.len(),
                Default::default(),
            )
        });
        for (idx, leg) in self.legs.iter().enumerate() {
            #[cfg(test)]
            LEG_VISITS.with(|count| count.set(count.get() + 1));
            *count += 1;
            if *count > MAX_COMPOSITE_LEGS {
                return Err(Error::Validation(format!(
                    "composite '{}' exceeds maximum total leg count {MAX_COMPOSITE_LEGS}",
                    self.id
                )));
            }
            if !leg.score.is_finite() || leg.score.abs() <= MIN_ABS_INPUT {
                return Err(Error::Validation(format!(
                    "composite leg '{}' score must be finite and non-zero",
                    leg.instrument_id
                )));
            }
            let leg_id = leg.instrument_id.as_str();
            let duplicate = match &mut local_ids {
                Some(set) => !set.insert(leg_id),
                None => self.legs[..idx]
                    .iter()
                    .any(|prev| prev.instrument_id.as_str() == leg_id),
            };
            if duplicate {
                return Err(Error::Validation(format!(
                    "composite '{}' contains duplicate leg id '{}'",
                    self.id, leg.instrument_id
                )));
            }
            // Bound nested definitions before canonicalizing them. Re-entering
            // the loader here would restart both the depth and count budgets.
            let definition = leg.instrument.as_ref();
            let embedded_id = match definition {
                InstrumentJson::Composite(nested) => {
                    nested
                        .spec
                        .validate_tree(depth + 1, count, seen.as_deref_mut())?;
                    nested.validate_local()?;
                    nested.metric_pricing_overrides.validate()?;
                    nested.scenario_pricing_overrides.validate()?;
                    nested.id()
                }
                InstrumentJson::Equity(eq) => {
                    eq.validate_for_pricing()?;
                    eq.id()
                }
                primitive => {
                    primitive.validate_for_pricing()?;
                    primitive.as_dyn_instrument().id()
                }
            };
            if embedded_id != leg.instrument_id.as_str() {
                return Err(Error::Validation(format!(
                    "composite leg id '{}' does not match embedded instrument id '{}'",
                    leg.instrument_id, embedded_id
                )));
            }
            if let Some(seen_list) = seen.as_deref_mut() {
                if let Some((_, first)) = seen_list.iter().find(|(id, _)| *id == leg_id) {
                    #[cfg(test)]
                    DEFINITION_HASHES.with(|count| count.set(count.get() + 2));
                    if !first.same_definition(definition)? {
                        return Err(Error::Validation(format!(
                            "instrument id '{}' is reused with conflicting definitions",
                            leg.instrument_id
                        )));
                    }
                } else {
                    seen_list.push((leg_id, definition));
                }
            }
        }
        self.validate_weighting()
    }

    fn validate_weighting(&self) -> Result<()> {
        let validate_anchor = |anchor: &InstrumentId, quantity: f64| -> Result<()> {
            if !quantity.is_finite() || quantity.abs() <= MIN_ABS_INPUT {
                return Err(Error::Validation(
                    "composite anchor quantity must be finite and non-zero".to_string(),
                ));
            }
            if !self.legs.iter().any(|leg| leg.instrument_id == *anchor) {
                return Err(Error::Validation(format!(
                    "composite anchor leg '{}' is not present",
                    anchor
                )));
            }
            Ok(())
        };
        match &self.weighting_method {
            WeightingMethod::FixedQuantity => Ok(()),
            WeightingMethod::NotionalWeighted { gross_notional } => {
                if !gross_notional.amount().is_finite()
                    || gross_notional.amount() <= 0.0
                    || gross_notional.currency() != self.reporting_currency
                {
                    return Err(Error::Validation(format!(
                        "gross notional must be positive and denominated in {}",
                        self.reporting_currency
                    )));
                }
                Ok(())
            }
            WeightingMethod::MetricWeighted {
                anchor_leg_id,
                anchor_quantity,
                neutralize,
                ..
            } => {
                validate_anchor(anchor_leg_id, *anchor_quantity)?;
                if *neutralize {
                    let positive = self.legs.iter().any(|leg| leg.score > 0.0);
                    let negative = self.legs.iter().any(|leg| leg.score < 0.0);
                    if !(positive && negative) {
                        return Err(Error::Validation(
                            "neutral composite weighting requires both positive and negative scores"
                                .to_string(),
                        ));
                    }
                }
                Ok(())
            }
            WeightingMethod::VolatilityWeighted {
                anchor_leg_id,
                anchor_quantity,
                lookback,
                min_observations,
                annualization_factor,
            } => {
                validate_anchor(anchor_leg_id, *anchor_quantity)?;
                if *lookback == 0
                    || *min_observations < 2
                    || *min_observations > *lookback
                    || !annualization_factor.is_finite()
                    || *annualization_factor <= 0.0
                {
                    return Err(Error::Validation(
                        "volatility weighting requires lookback >= min_observations >= 2 and a positive annualization factor"
                            .to_string(),
                    ));
                }
                Ok(())
            }
            WeightingMethod::UserDefined {
                quantity_expressions,
                annualization_factor,
                ..
            } => {
                if !annualization_factor.is_finite() || *annualization_factor <= 0.0 {
                    return Err(Error::Validation(
                        "user-defined weighting requires a positive annualization factor"
                            .to_string(),
                    ));
                }
                if quantity_expressions.len() != self.legs.len() {
                    return Err(Error::Validation(
                        "user-defined weighting requires exactly one expression per leg"
                            .to_string(),
                    ));
                }
                for leg in &self.legs {
                    let expression = quantity_expressions
                        .get(leg.instrument_id.as_str())
                        .ok_or_else(|| {
                            Error::Validation(format!(
                                "missing quantity expression for leg '{}'",
                                leg.instrument_id
                            ))
                        })?;
                    let _ = CompiledExpr::try_from(expression)?;
                }
                Ok(())
            }
        }
    }

    /// Resolve a fixed-quantity specification without consulting market data.
    ///
    /// Each leg's `weight` becomes its frozen quantity. Dynamic weighting
    /// methods must use [`Self::initialize`] instead.
    ///
    /// Python and WASM expose only [`Self::initialize`]; that path also
    /// resolves [`WeightingMethod::FixedQuantity`] and does not require
    /// historical observations.
    ///
    /// # Arguments
    ///
    /// * `effective_date` - Date from which the fixed quantities are held
    ///   until the next explicit rebalance.
    ///
    /// # Errors
    ///
    /// Returns an error when the specification is invalid or uses a dynamic method.
    pub fn initialize_fixed(&self, effective_date: Date) -> Result<CompositeRebalanceResult> {
        self.validate()?;
        if !matches!(self.weighting_method, WeightingMethod::FixedQuantity) {
            return Err(Error::Validation(
                "initialize_fixed is available only for fixed-quantity composites".to_string(),
            ));
        }
        let quantities: Vec<f64> = self.legs.iter().map(|leg| leg.score).collect();
        self.build_rebalance_result(effective_date, quantities, IndexMap::new(), None)
    }

    /// Resolve quantities using current and, when required, historical market data.
    ///
    /// Volatility weighting requires `history` to be strictly increasing and
    /// to end on `as_of`. User-defined expressions populate
    /// `leg.{id}.volatility` only when `history` has at least three
    /// observations (two unit-P&L increments), annualized with
    /// `sqrt(annualization_factor)` from [`WeightingMethod::UserDefined`].
    ///
    /// # Arguments
    ///
    /// * `market` - Complete current market used for unit values, additive
    ///   metrics, notionals, and reporting-currency FX conversion.
    /// * `as_of` - Effective date of the new immutable holdings state; no
    ///   later history observation is permitted.
    /// * `history` - Strictly increasing dated snapshots available through
    ///   `as_of`. Required for volatility weighting; optional otherwise.
    /// * `options` - Pricing options used when metric-weighted or
    ///   user-defined weighting prices the legs, as for
    ///   the host `price_instrument` entry points; quote-recalibrated
    ///   weighting metrics such as `cs01` need a recalibration provider.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid input, missing market data, unsupported
    /// weighting measures, insufficient history, or non-finite resolved quantities.
    pub fn initialize(
        &self,
        market: &MarketContext,
        as_of: Date,
        history: &[CompositeMarketObservation],
        options: PricingOptions,
    ) -> Result<CompositeRebalanceResult> {
        self.validate()?;
        validate_history(history, Some(as_of))?;
        let (quantities, inputs) = self.resolve_quantities(market, as_of, history, options)?;
        self.build_rebalance_result(as_of, quantities, inputs, None)
    }

    pub(super) fn build_rebalance_result(
        &self,
        effective_date: Date,
        quantities: Vec<f64>,
        weighting_inputs: IndexMap<String, f64>,
        previous: Option<&CompositeInstrument>,
    ) -> Result<CompositeRebalanceResult> {
        if quantities.len() != self.legs.len() {
            return Err(Error::Internal(
                "composite quantity resolver returned the wrong leg count".to_string(),
            ));
        }
        let resolved_legs: Vec<ResolvedCompositeLeg> = self
            .legs
            .iter()
            .zip(quantities)
            .map(|(leg, quantity)| ResolvedCompositeLeg {
                instrument_id: leg.instrument_id.clone(),
                quantity,
            })
            .collect();
        if resolved_legs
            .iter()
            .any(|leg| !leg.quantity.is_finite() || leg.quantity.abs() <= MIN_ABS_INPUT)
        {
            return Err(Error::Validation(
                "composite resolved quantities must be finite and non-zero".to_string(),
            ));
        }
        let instrument = CompositeInstrument {
            spec: self.clone(),
            state: CompositeState {
                effective_date,
                resolved_legs,
                weighting_inputs,
            },
            instrument_pricing_overrides: previous
                .map(|prior| prior.instrument_pricing_overrides.clone())
                .unwrap_or_default(),
            metric_pricing_overrides: previous
                .map(|prior| prior.metric_pricing_overrides.clone())
                .unwrap_or_default(),
            scenario_pricing_overrides: previous
                .map(|prior| prior.scenario_pricing_overrides.clone())
                .unwrap_or_default(),
        };
        instrument.validate_local()?;
        let trades = instrument.execution_trades_validated(previous)?;
        Ok(CompositeRebalanceResult { instrument, trades })
    }

    pub(super) fn resolve_quantities(
        &self,
        market: &MarketContext,
        as_of: Date,
        history: &[CompositeMarketObservation],
        options: PricingOptions,
    ) -> Result<(Vec<f64>, IndexMap<String, f64>)> {
        match &self.weighting_method {
            WeightingMethod::FixedQuantity => Ok((
                self.legs.iter().map(|leg| leg.score).collect(),
                IndexMap::new(),
            )),
            WeightingMethod::NotionalWeighted { gross_notional } => {
                self.resolve_notional_weighted(market, as_of, *gross_notional)
            }
            WeightingMethod::MetricWeighted {
                metric,
                anchor_leg_id,
                anchor_quantity,
                neutralize,
            } => self.resolve_metric_weighted(
                LegPricing {
                    market,
                    as_of,
                    options: &options,
                },
                metric,
                anchor_leg_id,
                *anchor_quantity,
                *neutralize,
            ),
            WeightingMethod::VolatilityWeighted {
                anchor_leg_id,
                anchor_quantity,
                lookback,
                min_observations,
                annualization_factor,
            } => self.resolve_volatility_weighted(
                as_of,
                history,
                VolatilityWeightingConfig {
                    anchor_leg_id,
                    anchor_quantity: *anchor_quantity,
                    lookback: *lookback,
                    min_observations: *min_observations,
                    annualization_factor: *annualization_factor,
                },
            ),
            WeightingMethod::UserDefined {
                required_metrics,
                quantity_expressions,
                annualization_factor,
            } => self.resolve_user_defined(
                LegPricing {
                    market,
                    as_of,
                    options: &options,
                },
                history,
                required_metrics,
                quantity_expressions,
                *annualization_factor,
            ),
        }
    }

    fn resolve_notional_weighted(
        &self,
        market: &MarketContext,
        as_of: Date,
        gross_notional: Money,
    ) -> Result<(Vec<f64>, IndexMap<String, f64>)> {
        let score_total = self.legs.iter().map(|leg| leg.score.abs()).sum::<f64>();
        if !score_total.is_finite() || score_total <= MIN_ABS_INPUT {
            return Err(Error::Validation(
                "composite absolute score total must be finite and non-zero".to_string(),
            ));
        }
        let mut notionals = Vec::with_capacity(self.legs.len());
        let mut inputs = IndexMap::new();
        for leg in &self.legs {
            let instrument = leg.instrument.as_ref().clone().into_boxed()?;
            let notional = instrument.notional()?.ok_or_else(|| {
                Error::Validation(format!(
                    "instrument '{}' does not expose a weighting notional",
                    leg.instrument_id
                ))
            })?;
            let converted = convert_amount(
                market,
                notional.amount(),
                notional.currency(),
                self.reporting_currency,
                as_of,
            )?;
            if !converted.is_finite() || converted.abs() <= MIN_ABS_INPUT {
                return Err(Error::Validation(format!(
                    "instrument '{}' has zero or non-finite weighting notional",
                    leg.instrument_id
                )));
            }
            inputs.insert(format!("leg.{}.notional", leg.instrument_id), converted);
            notionals.push(converted.abs());
        }
        let quantities = self
            .legs
            .iter()
            .zip(notionals)
            .map(|(leg, notional)| {
                leg.score.signum() * gross_notional.amount() * leg.score.abs()
                    / score_total
                    / notional
            })
            .collect();
        Ok((quantities, inputs))
    }

    fn resolve_metric_weighted(
        &self,
        pricing: LegPricing<'_>,
        metric: &MetricId,
        anchor_leg_id: &InstrumentId,
        anchor_quantity: f64,
        neutralize: bool,
    ) -> Result<(Vec<f64>, IndexMap<String, f64>)> {
        let LegPricing {
            market,
            as_of,
            options,
        } = pricing;
        let scores = normalized_scores(&self.legs, neutralize)?;
        let mut measures = Vec::with_capacity(self.legs.len());
        let mut inputs = IndexMap::new();
        for leg in &self.legs {
            let instrument = leg.instrument.as_ref().clone().into_boxed()?;
            let result = instrument.price_with_metrics(
                market,
                as_of,
                std::slice::from_ref(metric),
                options.clone(),
            )?;
            let mut value = result.get_measures().get(metric).copied().ok_or_else(|| {
                Error::Validation(format!(
                    "metric '{}' is not available for composite leg '{}'",
                    metric, leg.instrument_id
                ))
            })?;
            if is_monetary_metric(instrument.as_ref(), metric, market, options) {
                value = convert_amount(
                    market,
                    value,
                    result.value.currency(),
                    self.reporting_currency,
                    as_of,
                )?;
            }
            if !value.is_finite() || value.abs() <= MIN_ABS_INPUT {
                return Err(Error::Validation(format!(
                    "metric '{}' is zero or non-finite for composite leg '{}'",
                    metric, leg.instrument_id
                )));
            }
            inputs.insert(
                format!("leg.{}.metric.{}", leg.instrument_id, metric),
                value,
            );
            measures.push(value);
        }
        let anchor_index = leg_index(&self.legs, anchor_leg_id)?;
        let anchor_score = scores[anchor_index];
        let anchor_measure = measures[anchor_index];
        if (anchor_quantity * anchor_measure).signum() != anchor_score.signum() {
            return Err(Error::Validation(
                "anchor quantity and unit metric must have the anchor score's sign".to_string(),
            ));
        }
        let anchor_contribution = anchor_quantity * anchor_measure;
        let quantities = scores
            .iter()
            .zip(measures)
            .map(|(score, measure)| (score / anchor_score) * anchor_contribution / measure)
            .collect();
        Ok((quantities, inputs))
    }

    fn resolve_volatility_weighted(
        &self,
        as_of: Date,
        history: &[CompositeMarketObservation],
        config: VolatilityWeightingConfig<'_>,
    ) -> Result<(Vec<f64>, IndexMap<String, f64>)> {
        if history
            .last()
            .is_none_or(|observation| observation.date != as_of)
        {
            return Err(Error::Validation(
                "volatility weighting history must end on the rebalance date".to_string(),
            ));
        }
        let mut volatilities = Vec::with_capacity(self.legs.len());
        let mut inputs = IndexMap::new();
        for leg in &self.legs {
            let pnl = unit_pnl_series(leg.instrument.as_ref(), self.reporting_currency, history)?;
            let start = pnl.len().saturating_sub(config.lookback);
            let sample = &pnl[start..];
            if sample.len() < config.min_observations {
                return Err(Error::Validation(format!(
                    "leg '{}' has {} P&L observations; {} required",
                    leg.instrument_id,
                    sample.len(),
                    config.min_observations
                )));
            }
            let volatility = annualized_volatility(sample, config.annualization_factor)?;
            if !volatility.is_finite() || volatility <= MIN_ABS_INPUT {
                return Err(Error::Validation(format!(
                    "leg '{}' has zero or non-finite unit-P&L volatility",
                    leg.instrument_id
                )));
            }
            inputs.insert(format!("leg.{}.volatility", leg.instrument_id), volatility);
            volatilities.push(volatility);
        }
        let anchor_index = leg_index(&self.legs, config.anchor_leg_id)?;
        let anchor_score = self.legs[anchor_index].score;
        if config.anchor_quantity.signum() != anchor_score.signum() {
            return Err(Error::Validation(
                "anchor quantity must have the anchor score's sign".to_string(),
            ));
        }
        let anchor_volatility = volatilities[anchor_index];
        let quantities = self
            .legs
            .iter()
            .zip(volatilities)
            .map(|(leg, volatility)| {
                (leg.score / anchor_score) * config.anchor_quantity * anchor_volatility / volatility
            })
            .collect();
        Ok((quantities, inputs))
    }

    fn resolve_user_defined(
        &self,
        pricing: LegPricing<'_>,
        history: &[CompositeMarketObservation],
        required_metrics: &[MetricId],
        quantity_expressions: &IndexMap<String, Expr>,
        annualization_factor: f64,
    ) -> Result<(Vec<f64>, IndexMap<String, f64>)> {
        let LegPricing {
            market,
            as_of,
            options,
        } = pricing;
        let mut columns = IndexMap::<String, f64>::new();
        columns.insert("as_of_days".to_string(), f64::from(as_of.to_julian_day()));
        for leg in &self.legs {
            let instrument = leg.instrument.as_ref().clone().into_boxed()?;
            let result =
                instrument.price_with_metrics(market, as_of, required_metrics, options.clone())?;
            let value = convert_amount(
                market,
                result.value.amount(),
                result.value.currency(),
                self.reporting_currency,
                as_of,
            )?;
            let fx_rate = convert_amount(
                market,
                1.0,
                result.value.currency(),
                self.reporting_currency,
                as_of,
            )?;
            columns.insert(format!("leg.{}.score", leg.instrument_id), leg.score);
            columns.insert(format!("leg.{}.value", leg.instrument_id), value);
            columns.insert(format!("leg.{}.fx_rate", leg.instrument_id), fx_rate);
            if let Some(notional) = instrument.notional()? {
                let converted = convert_amount(
                    market,
                    notional.amount(),
                    notional.currency(),
                    self.reporting_currency,
                    as_of,
                )?;
                columns.insert(format!("leg.{}.notional", leg.instrument_id), converted);
            }
            for metric in required_metrics {
                let mut value = result.get_measures().get(metric).copied().ok_or_else(|| {
                    Error::Validation(format!(
                        "required metric '{}' is unavailable for leg '{}'",
                        metric, leg.instrument_id
                    ))
                })?;
                if is_monetary_metric(instrument.as_ref(), metric, market, options) {
                    value *= fx_rate;
                }
                columns.insert(
                    format!("leg.{}.metric.{}", leg.instrument_id, metric),
                    value,
                );
            }
            if history.len() >= 3 {
                let pnl =
                    unit_pnl_series(leg.instrument.as_ref(), self.reporting_currency, history)?;
                let volatility = annualized_volatility(&pnl, annualization_factor)?;
                columns.insert(format!("leg.{}.volatility", leg.instrument_id), volatility);
            }
        }
        let names: Vec<String> = columns.keys().cloned().collect();
        let data: Vec<Vec<f64>> = columns.values().map(|value| vec![*value]).collect();
        let refs: Vec<&[f64]> = data.iter().map(Vec::as_slice).collect();
        let context = SimpleContext::new(names)?;
        let mut quantities = Vec::with_capacity(self.legs.len());
        for leg in &self.legs {
            let expression = quantity_expressions
                .get(leg.instrument_id.as_str())
                .ok_or_else(|| {
                    Error::Validation(format!(
                        "missing quantity expression for leg '{}'",
                        leg.instrument_id
                    ))
                })?;
            let compiled = CompiledExpr::try_from(expression)?;
            let evaluated = compiled.eval(&context, &refs, 1)?;
            let quantity = evaluated.first().copied().ok_or_else(|| {
                Error::Validation(format!(
                    "quantity expression for leg '{}' returned no value",
                    leg.instrument_id
                ))
            })?;
            quantities.push(quantity);
        }
        Ok((quantities, columns))
    }
}
