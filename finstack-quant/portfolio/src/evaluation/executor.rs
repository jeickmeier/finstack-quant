//! Canonical position-evaluation kernel.

use super::{EvaluationMetricProfile, EvaluationProfile, RiskFailurePolicy};
use crate::Portfolio;
use crate::error::{Error, Result};
use crate::position::Position;
use crate::types::{EntityId, PositionId};
use crate::valuation::{PortfolioValuation, PositionValue};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxRateResult};
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::metrics::{MetricBasis, MetricId, MetricRegistry};
use finstack_quant_valuations::pricer::STANDARD;
use indexmap::IndexMap;
use std::sync::Arc;

pub(crate) const POSITION_PARALLEL_MIN_POSITIONS: usize = 64;
// A handful of metric-bearing instruments can dominate a sparse update.
// Count distinct prices, independent of how many clean rows the book has.
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PRICES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PositionExecution {
    Auto,
    Serial,
    Parallel,
}

#[derive(Clone, Copy)]
pub(crate) struct SelectiveSeed<'a> {
    pub(crate) prior: &'a PortfolioValuation,
    pub(crate) reprice_indices: &'a [usize],
    pub(crate) refresh_base_currency: bool,
}

pub(crate) struct EvaluationInput<'a> {
    pub(crate) portfolio: &'a Portfolio,
    pub(crate) market: &'a MarketContext,
    pub(crate) as_of: Date,
    pub(crate) fx_revision: Option<(u64, u64)>,
    pub(crate) profile: &'a EvaluationProfile,
    pub(crate) pricing_options: &'a PricingOptions,
    pub(crate) execution: PositionExecution,
    pub(crate) seed: Option<SelectiveSeed<'a>>,
}

pub(crate) struct RawPortfolioEvaluation {
    endpoints: Vec<f64>,
}

impl RawPortfolioEvaluation {
    /// Unscaled base-currency PV of the position at `index`.
    pub(crate) fn endpoint(&self, index: usize) -> Option<f64> {
        self.endpoints.get(index).copied()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RawSelectiveSeed<'a> {
    pub(crate) prior: &'a RawPortfolioEvaluation,
    pub(crate) reprice_indices: &'a [usize],
}

pub(crate) struct RawEvaluationInput<'a> {
    pub(crate) portfolio: &'a Portfolio,
    pub(crate) market: &'a MarketContext,
    pub(crate) as_of: Date,
    pub(crate) execution: PositionExecution,
    pub(crate) seed: Option<RawSelectiveSeed<'a>>,
}

pub(crate) fn evaluate_portfolio(input: EvaluationInput<'_>) -> Result<PortfolioValuation> {
    let positions = input.portfolio.positions();
    let schedule = match input.seed {
        Some(seed) => pricing_schedule(positions, seed.reprice_indices.iter().copied()),
        None => pricing_schedule(positions, 0..positions.len()),
    };
    let price = |&i: &usize| value_position(&input, &positions[i]);
    let jobs = &schedule.instruments;
    match (input.execution, jobs.len()) {
        #[cfg(not(target_arch = "wasm32"))]
        (PositionExecution::Parallel, _) | (PositionExecution::Auto, MIN_PARALLEL_PRICES..) => {
            use rayon::prelude::*;
            let prices = jobs.par_iter().map(price);
            let results: Vec<_> = match input.profile.metrics {
                // Let Rayon batch cheap PVs. For risk, adjacent positions
                // can each require an expensive set of bumped prices.
                EvaluationMetricProfile::PvOnly => prices.collect(),
                EvaluationMetricProfile::Menu(_) => prices.with_max_len(1).collect(),
            };
            merge_positions(&input, &schedule, results.into_iter())
        }
        _ => merge_positions(&input, &schedule, jobs.iter().map(price)),
    }
}

fn merge_positions(
    input: &EvaluationInput<'_>,
    schedule: &PricingSchedule,
    mut results: impl Iterator<Item = Result<PositionValue>>,
) -> Result<PortfolioValuation> {
    let positions = input.portfolio.positions();
    // The plan validated the prior's exact row order. Its map can keep the
    // same keys and hash table, and untouched rows share their pricing detail.
    let mut values = input.seed.map_or_else(
        || IndexMap::with_capacity(positions.len()),
        |seed| seed.prior.position_values.clone(),
    );
    let mut priced = schedule.instruments.iter().copied().peekable();
    let mut lots = schedule.additional_lots.iter().copied().peekable();
    let refresh = input.seed.is_some_and(|seed| seed.refresh_base_currency);
    // Merge in position order so an earlier scaling or FX error wins over a
    // later pricing failure, regardless of which worker finished first.
    for (index, position) in positions.iter().enumerate() {
        let value = if priced.next_if_eq(&index).is_some() {
            results
                .next()
                .ok_or_else(|| Error::invalid_input("missing scheduled price"))??
        } else if let Some((_, first)) = lots.next_if(|(i, _)| *i == index) {
            value_additional_lot(input, position, &values[first])?
        } else {
            if refresh {
                refresh_conversion(input, &mut values[index])?;
            }
            continue;
        };
        if input.seed.is_some() {
            values[index] = value;
        } else {
            values.insert(value.position_id.clone(), value);
        }
    }
    assemble_valuation(values, input)
}

struct PricingSchedule {
    instruments: Vec<usize>,
    // (additional lot, first lot) in portfolio order, both in the dirty set.
    additional_lots: Vec<(usize, usize)>,
}

fn pricing_schedule(
    positions: &[Position],
    dirty: impl ExactSizeIterator<Item = usize>,
) -> PricingSchedule {
    let mut instruments = Vec::with_capacity(dirty.len());
    let mut additional_lots = Vec::new();
    let mut first_lots = FxHashMap::default();
    for index in dirty {
        let instrument = &positions[index].instrument;
        // Holdings keep the Arc alive and immutable for this job. Equal IDs
        // alone do not imply equal terms. Unique allocations need no lookup.
        if Arc::strong_count(instrument) > 1 {
            let key = Arc::as_ptr(instrument).cast::<()>();
            let first = *first_lots.entry(key).or_insert(index);
            if first != index {
                additional_lots.push((index, first));
                continue;
            }
        }
        instruments.push(index);
    }
    PricingSchedule {
        instruments,
        additional_lots,
    }
}

fn value_additional_lot(
    input: &EvaluationInput<'_>,
    position: &Position,
    first: &PositionValue,
) -> Result<PositionValue> {
    let result = first
        .valuation_result
        .as_ref()
        .ok_or_else(|| Error::invalid_input("missing first lot valuation"))?;
    let mut value = PositionValue {
        position_id: position.position_id.clone(),
        entity_id: position.entity_id.clone(),
        metric_scale: position.scale_factor(),
        value_native: position.scale_value(result.value)?,
        ..first.clone()
    };
    refresh_conversion(input, &mut value)?;
    Ok(value)
}

fn refresh_conversion(input: &EvaluationInput<'_>, value: &mut PositionValue) -> Result<()> {
    let (base, fx) = collapse_to_base(input, value.value_native)?;
    value.value_base = base;
    value.fx_rate = fx.as_ref().map(|fx| fx.rate);
    value.fx_triangulated = fx.map(|fx| fx.triangulated);
    Ok(())
}

/// Evaluate unscaled factor-stress endpoints in the portfolio base currency.
///
/// Each instrument is priced native via `value_raw_with_currency`, then
/// converted with the portfolio spot FX helper on **this** market at
/// `as_of`. Callers multiply the stressed-minus-base difference by
/// [`Position::scale_factor`]. This intentionally returns a dedicated `f64`
/// rather than forcing sensitivity endpoints through `Money` or
/// `PortfolioValuation`. Raw endpoints use the position count and dirty
/// fraction to schedule work, with deterministic ordering and selective reuse.
pub(crate) fn evaluate_raw_portfolio(
    input: RawEvaluationInput<'_>,
) -> Result<RawPortfolioEvaluation> {
    let position_count = input.portfolio.positions.len();
    let work = input
        .seed
        .map_or(position_count, |seed| seed.reprice_indices.len());
    let execution = match input.execution {
        PositionExecution::Auto
            if work >= POSITION_PARALLEL_MIN_POSITIONS
                && work.saturating_mul(4) >= position_count =>
        {
            PositionExecution::Parallel
        }
        PositionExecution::Auto => PositionExecution::Serial,
        requested => requested,
    };

    let endpoints = map_positions(
        &input.portfolio.positions,
        input.seed.map(|seed| seed.reprice_indices),
        execution,
        |position| raw_position_endpoint(&input, position),
        |index, position| reuse_raw_position(&input, index, position),
    )?;
    Ok(RawPortfolioEvaluation { endpoints })
}

/// Evaluate every position in portfolio order: `price` the positions listed in
/// `reprice_indices` (all of them when `None`) and `reuse` the rest.
///
/// Serial and parallel execution run the same per-position closure, so the
/// output and the reported (lowest-index) error are identical for both.
fn map_positions<T: Send>(
    positions: &[Position],
    reprice_indices: Option<&[usize]>,
    execution: PositionExecution,
    price: impl Fn(&Position) -> Result<T> + Sync + Send,
    reuse: impl Fn(usize, &Position) -> Result<T> + Sync + Send,
) -> Result<Vec<T>> {
    let dirty_mask = reprice_indices.map(|indices| {
        let mut mask = vec![false; positions.len()];
        for index in indices {
            if let Some(entry) = mask.get_mut(*index) {
                *entry = true;
            }
        }
        mask
    });
    let evaluate = |index: usize| {
        let position = &positions[index];
        if dirty_mask
            .as_ref()
            .is_none_or(|mask| mask.get(index).copied().unwrap_or(true))
        {
            price(position)
        } else {
            reuse(index, position)
        }
    };

    if execution == PositionExecution::Parallel {
        finstack_quant_core::parallel::try_map_ordered(0..positions.len(), evaluate)
    } else {
        (0..positions.len()).map(evaluate).collect()
    }
}

/// Map `items` in order on the Rayon pool once there are at least
/// [`POSITION_PARALLEL_MIN_POSITIONS`] of them, serially below that (and on
/// wasm32); the lowest-index error is returned either way.
pub(crate) fn try_map_positions<T, R>(
    items: &[T],
    f: impl Fn(&T) -> Result<R> + Sync + Send,
) -> Result<Vec<R>>
where
    T: Sync,
    R: Send,
{
    if items.len() < POSITION_PARALLEL_MIN_POSITIONS {
        items.iter().map(f).collect()
    } else {
        finstack_quant_core::parallel::try_map_ordered(items, f)
    }
}

/// Value one position under the evaluation profile's metric and risk policy.
///
/// Every result comes from the selected canonical pricing path. Best effort
/// can retain its admitted PV and base details when an atomic risk batch
/// fails. Structural exclusions are reported separately on the position.
fn value_position(input: &EvaluationInput<'_>, position: &Position) -> Result<PositionValue> {
    // Admission, pricing and the bases on the returned row must all use
    // the same registry. Borrow the request's owner for both lookups.
    let metric_registry = input
        .pricing_options
        .metric_registry
        .as_deref()
        .unwrap_or_else(|| STANDARD.metrics());
    let PositionMetricRequest {
        requested,
        inapplicable_metrics,
    } = requested_metrics(&input.profile.metrics, position, metric_registry);
    let mut pricing_options = input.pricing_options.clone();
    let best_effort =
        input.profile.risk_policy != RiskFailurePolicy::Strict && !requested.is_empty();
    pricing_options.retain_base_on_metric_failure = best_effort;
    if !requested.is_empty() {
        pricing_options.instrument_owner = Some(Arc::clone(&position.instrument));
    }
    let valuation_result = position
        .instrument
        .price_with_metrics(input.market, input.as_of, &requested, pricing_options)
        .map_err(|error| Error::ValuationError {
            position_id: position.position_id.clone(),
            message: error.to_string(),
            kind: error.kind(),
        })?;
    // Custom instrument overrides must honor the same strict boundary.
    if !best_effort && let Some(failure) = &valuation_result.metric_failure {
        return Err(Error::ValuationError {
            position_id: position.position_id.clone(),
            message: failure.message.clone(),
            kind: failure.cause,
        });
    }
    let risk_error = valuation_result
        .metric_failure
        .as_ref()
        .map(|failure| failure.message.clone());
    let risk_metrics_complete = risk_error.is_none();

    let value_native = position.scale_value(valuation_result.value)?;
    let (value_base, fx) = collapse_to_base(input, value_native)?;
    // Share the empty map only when the model emitted no measures. A PV-only
    // request can still carry model measures or child-specific composite bases.
    let metric_bases = match valuation_result.details.as_ref() {
        Some(finstack_quant_valuations::results::ValuationDetails::Composite(details)) => {
            Arc::new(details.metric_bases.clone())
        }
        _ if valuation_result.measures.is_empty() => {
            // Keep workers from contending on a single reference count.
            thread_local! {
                static EMPTY_BASES: Arc<IndexMap<MetricId, MetricBasis>> = Arc::default();
            }
            EMPTY_BASES.with(Arc::clone)
        }
        _ => Arc::new(metric_registry.metric_bases_in_market(
            valuation_result.measures.keys(),
            position.instrument.as_ref(),
            input.market,
        )),
    };

    Ok(PositionValue {
        position_id: position.position_id.clone(),
        entity_id: position.entity_id.clone(),
        value_native,
        value_base,
        fx_rate: fx.as_ref().map(|fx| fx.rate),
        fx_triangulated: fx.map(|fx| fx.triangulated),
        metric_scale: position.scale_factor(),
        risk_metrics_complete,
        risk_error,
        inapplicable_metrics,
        metric_bases,
        valuation_result: Some(Arc::new(valuation_result)),
    })
}

/// One position's share of an [`EvaluationProfile`]'s metric menu.
struct PositionMetricRequest {
    /// Menu entries this position's instrument type supports, in menu order.
    requested: Vec<MetricId>,
    /// Menu entries it does not support, in menu order. Surfaced on
    /// [`PositionValue::inapplicable_metrics`] so the narrowing is reported
    /// rather than silent.
    inapplicable_metrics: Vec<MetricId>,
}

/// Split the menu once, preserving request order for both lists.
fn requested_metrics(
    profile: &EvaluationMetricProfile,
    position: &Position,
    registry: &MetricRegistry,
) -> PositionMetricRequest {
    let EvaluationMetricProfile::Menu(menu) = profile else {
        return PositionMetricRequest {
            requested: Vec::new(),
            inapplicable_metrics: Vec::new(),
        };
    };
    let requested = position.instrument.applicable_metrics(menu, registry);
    let inapplicable_metrics = menu
        .iter()
        .filter(|metric| !requested.contains(metric))
        .cloned()
        .collect();
    PositionMetricRequest {
        requested,
        inapplicable_metrics,
    }
}

fn raw_position_endpoint(input: &RawEvaluationInput<'_>, position: &Position) -> Result<f64> {
    // Preserve the historical factor-stress error taxonomy: raw pricing
    // failures remain their originating core/input/calibration variants.
    let amount = crate::fx::raw_pv_in_base(
        position.instrument.as_ref(),
        input.market,
        input.as_of,
        input.portfolio.base_currency,
    )?;
    checked_raw_endpoint(&position.position_id, amount)
}
fn checked_raw_endpoint(id: &PositionId, amount: f64) -> Result<f64> {
    if !amount.is_finite() {
        return Err(Error::invalid_input(format!(
            "M-1: non-finite factor-stress PV for position '{id}' ({amount})"
        )));
    }
    Ok(amount)
}

fn reuse_raw_position(
    input: &RawEvaluationInput<'_>,
    index: usize,
    position: &Position,
) -> Result<f64> {
    input
        .seed
        .and_then(|seed| seed.prior.endpoint(index))
        .map_or_else(|| raw_position_endpoint(input, position), Ok)
}

/// Collapse a native-currency value into the portfolio base currency.
///
/// Returns the converted amount together with the FX matrix result that was
/// applied; the latter is `None` when the value is already in the base
/// currency and no lookup is made. The arithmetic is that of
/// [`crate::fx::convert_to_base`].
fn collapse_to_base(
    input: &EvaluationInput<'_>,
    value_native: Money,
) -> Result<(Money, Option<FxRateResult>)> {
    let base_currency = input.portfolio.base_currency;
    if value_native.currency() == base_currency {
        let value_base =
            crate::fx::convert_to_base(value_native, input.as_of, input.market, base_currency)?;
        return Ok((value_base, None));
    }
    let fx = crate::fx::spot_fx_to_base(
        value_native.currency(),
        input.as_of,
        input.market,
        base_currency,
    )?;
    Ok((
        Money::from_model_value(value_native.amount() * fx.rate, base_currency)?,
        Some(fx),
    ))
}

fn assemble_valuation(
    position_values: IndexMap<PositionId, PositionValue>,
    input: &EvaluationInput<'_>,
) -> Result<PortfolioValuation> {
    let base_currency = input.portfolio.base_currency;
    let mut entity_amounts: IndexMap<&EntityId, NeumaierAccumulator> = IndexMap::new();
    let mut degraded_positions = Vec::new();

    for value in position_values.values() {
        entity_amounts
            .entry(&value.entity_id)
            .or_default()
            .add(value.value_base.amount())?;
        if !value.risk_metrics_complete {
            degraded_positions.push(value.position_id.clone());
        }
    }

    let by_entity: IndexMap<EntityId, Money> = entity_amounts
        .into_iter()
        .map(|(entity_id, amounts)| {
            Money::from_model_value(amounts.get_total()?, base_currency)
                .map(|money| (entity_id.clone(), money))
        })
        .collect::<finstack_quant_core::Result<_>>()?;
    let total_base_currency = Money::from_model_value(
        neumaier_sum(by_entity.values().map(Money::amount))?,
        base_currency,
    )?;
    let provenance = super::EvaluationProvenance::capture(input, position_values.values());
    Ok(PortfolioValuation {
        as_of: input.as_of,
        position_values,
        total_base_currency,
        by_entity,
        degraded_positions,
        fx_collapse_policy: FxConversionPolicy::CashflowDate,
        provenance,
    })
}
