//! Exact-profile request planning and bounded batch execution.

use super::executor::{EvaluationInput, PositionExecution, SelectiveSeed, evaluate_portfolio};
use super::state::{PreparedMarketState, PreparedPortfolioState};
use crate::Portfolio;
use crate::error::{Error, Result};
use crate::valuation::{
    PortfolioValuation, PortfolioValuationOptions, PositionValue, RequestedMetrics,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::metrics::{MetricBasis, MetricId};
use finstack_quant_valuations::results::{ValuationDetails, ValuationResult};
use indexmap::IndexMap;
use std::borrow::Cow;
use std::sync::{Arc, Weak};

#[cfg(not(target_arch = "wasm32"))]
const STATE_PARALLEL_MIN_JOBS: usize = 8;
/// Prefer parallel dates for batches of small books. Larger books select
/// position parallelism from each job's distinct instrument count.
#[cfg(not(target_arch = "wasm32"))]
const STATE_PARALLEL_MAX_POSITIONS: usize = super::POSITION_PARALLEL_MIN_POSITIONS - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MarketStateId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PortfolioStateId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EvaluationId(u32);

/// Metric plan carried by an [`EvaluationProfile`].
///
/// A portfolio metric list is a **menu**, not a per-position request. It is
/// chosen once for a book whose positions have different instrument types, and
/// the API offers no way to say "`delta` for the options, `cs01` for the
/// credit"; a single flat list is therefore the union a caller wants *where it
/// applies*. Each position accordingly requests the part of the menu its own
/// instrument type has a calculator for, and the rest is recorded on
/// [`PositionValue::inapplicable_metrics`] rather than dropped unseen.
///
/// Narrowing is confined to structural inapplicability. A metric an instrument
/// type does support but fails to compute is still governed by
/// [`RiskFailurePolicy`], and an identifier that is not a standard metric at
/// all is rejected earlier, when the request is parsed.
///
/// [`PositionValue::inapplicable_metrics`]: crate::valuation::PositionValue::inapplicable_metrics
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EvaluationMetricProfile {
    /// No metrics at all; positions are priced for PV only.
    PvOnly,
    /// Menu offered to every position, de-duplicated and in request order.
    Menu(Box<[MetricId]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RiskFailurePolicy {
    Strict,
    BestEffort,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct EvaluationProfile {
    pub(crate) metrics: EvaluationMetricProfile,
    pub(crate) risk_policy: RiskFailurePolicy,
    /// When `true`, drop credit cross-gamma metrics on positions whose
    /// declared dependencies carry no credit curve or credit index, matching
    /// `finstack_quant_attribution`'s default menu narrowing.
    pub(crate) filter_default_attribution_menu: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct EvaluationProvenance {
    pub(crate) profile: EvaluationProfile,
    pub(crate) portfolio_state_id: u64,
    pub(crate) base_currency: Currency,
    as_of: Date,
    config: Arc<FinstackConfig>,
    pub(crate) market: Arc<MarketContext>,
    fx_revision: Option<(u64, u64)>,
    rows: Arc<[RowEvidence]>,
}

// An Arc copy or a Weak reference prevents mutation of the underlying result
// through Arc::get_mut. Arc::make_mut detaches, which invalidates this identity.
// Compare the independently mutable fields directly. Hashing both Decimal
// amounts on capture and again on reuse is expensive for large books.
#[derive(Debug)]
struct RowEvidence {
    result: Weak<ValuationResult>,
    bases: Weak<IndexMap<MetricId, MetricBasis>>,
    native: Money,
    base: Money,
    fx_rate: Option<u64>,
    triangulated: Option<bool>,
    inapplicable: Box<[MetricId]>,
}

fn weak_matches_arc<T>(weak: &Weak<T>, arc: &Arc<T>) -> bool {
    weak.upgrade().is_some_and(|live| Arc::ptr_eq(&live, arc))
}

impl RowEvidence {
    fn matches(&self, row: &PositionValue, instrument_id: &str) -> bool {
        self.native == row.value_native
            && self.base == row.value_base
            && self.fx_rate == row.fx_rate.map(f64::to_bits)
            && self.triangulated == row.fx_triangulated
            && self.inapplicable.as_ref() == row.inapplicable_metrics
            && weak_matches_arc(&self.bases, &row.metric_bases)
            && row.valuation_result.as_ref().is_some_and(|result| {
                weak_matches_arc(&self.result, result)
                    && result.metric_failure.is_none()
                    && result.instrument_id == instrument_id
            })
    }
}

impl EvaluationProvenance {
    pub(super) fn capture<'a>(
        input: &EvaluationInput<'_>,
        rows: impl Iterator<Item = &'a PositionValue>,
    ) -> Option<Self> {
        Some(Self {
            profile: input.profile.clone(),
            portfolio_state_id: input.portfolio.evaluation_state_id,
            base_currency: input.portfolio.base_currency,
            as_of: input.as_of,
            config: input.pricing_options.config.clone()?,
            market: Arc::new(input.market.clone()),
            fx_revision: input.fx_revision,
            rows: rows
                .map(|row| RowEvidence {
                    result: row
                        .valuation_result
                        .as_ref()
                        .map(Arc::downgrade)
                        .unwrap_or_default(),
                    bases: Arc::downgrade(&row.metric_bases),
                    native: row.value_native,
                    base: row.value_base,
                    fx_rate: row.fx_rate.map(f64::to_bits),
                    triangulated: row.fx_triangulated,
                    inapplicable: row.inapplicable_metrics.as_slice().into(),
                })
                .collect(),
        })
    }

    pub(crate) fn fx_changed(&self, target: &MarketContext) -> bool {
        crate::dependencies::fx_changed(&self.market, self.fx_revision, target)
    }
}

fn has_internal_fx(result: &ValuationResult) -> bool {
    let Some(ValuationDetails::Composite(details)) = &result.details else {
        return false;
    };
    details.leg_results.iter().any(|leg| {
        leg.native_value.currency() != details.reporting_currency || has_internal_fx(&leg.valuation)
    })
}

impl EvaluationProfile {
    /// Build the evaluation profile a caller's valuation options describe.
    ///
    /// # Arguments
    ///
    /// * `options` - Caller valuation options. Their
    ///   [`RequestedMetrics`] selection becomes the position metric menu
    ///   (de-duplicated, first occurrence keeping its place), and
    ///   [`PortfolioValuationOptions::strict_risk`] picks the risk-failure
    ///   policy applied when a supported metric fails to compute.
    pub(crate) fn from_options(options: &PortfolioValuationOptions) -> Self {
        let metrics = match &options.metrics {
            RequestedMetrics::Standard => standard_metrics(),
            RequestedMetrics::StandardPlus(extra) => {
                let mut metrics = standard_metrics();
                extend_unique(&mut metrics, extra);
                metrics
            }
            RequestedMetrics::Only(metrics) => stable_unique(metrics),
        };

        Self::new(
            metrics,
            if options.strict_risk {
                RiskFailurePolicy::Strict
            } else {
                RiskFailurePolicy::BestEffort
            },
        )
    }

    /// Strict profile offering an engine-chosen metric menu.
    ///
    /// # Arguments
    ///
    /// * `metrics` - Menu of metric identifiers, in engine order; duplicates
    ///   are removed and the first occurrence keeps its place. An empty slice
    ///   yields [`EvaluationMetricProfile::PvOnly`].
    pub(crate) fn strict_metrics(metrics: &[MetricId]) -> Self {
        Self::new(stable_unique(metrics), RiskFailurePolicy::Strict)
    }

    /// Strict profile for the default metrics-based attribution menu, dropping
    /// credit cross-gamma on positions without declared credit curves.
    pub(crate) fn strict_attribution_metrics(metrics: &[MetricId]) -> Self {
        let mut profile = Self::strict_metrics(metrics);
        profile.filter_default_attribution_menu = true;
        profile
    }

    /// Widen this profile's menu, keeping its risk policy unchanged.
    ///
    /// # Arguments
    ///
    /// * `metrics` - Additional menu entries, in engine order; entries already
    ///   on the menu are ignored and the rest are appended.
    pub(crate) fn with_metrics(self, metrics: &[MetricId]) -> Self {
        let mut merged = match self.metrics {
            EvaluationMetricProfile::PvOnly => Vec::new(),
            EvaluationMetricProfile::Menu(existing) => existing.into_vec(),
        };
        extend_unique(&mut merged, metrics);
        Self {
            filter_default_attribution_menu: self.filter_default_attribution_menu,
            ..Self::new(merged, self.risk_policy)
        }
    }

    fn new(metrics: Vec<MetricId>, risk_policy: RiskFailurePolicy) -> Self {
        Self {
            metrics: if metrics.is_empty() {
                EvaluationMetricProfile::PvOnly
            } else {
                EvaluationMetricProfile::Menu(metrics.into_boxed_slice())
            },
            risk_policy,
            filter_default_attribution_menu: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct EvaluationKey {
    market_state: MarketStateId,
    portfolio_state: PortfolioStateId,
    profile: EvaluationProfile,
}

pub(crate) struct PositionInvalidation {
    reprice_indices: Vec<usize>,
    refresh_base_currency: bool,
    authoritative_portfolio_change: bool,
}

impl PositionInvalidation {
    pub(crate) fn new(mut reprice_indices: Vec<usize>, refresh_base_currency: bool) -> Self {
        reprice_indices.sort_unstable();
        reprice_indices.dedup();
        Self {
            reprice_indices,
            refresh_base_currency,
            authoritative_portfolio_change: false,
        }
    }

    pub(crate) fn with_authoritative_portfolio_change(mut self) -> Self {
        self.authoritative_portfolio_change = true;
        self
    }
}

struct SelectiveJob<'a> {
    prior: &'a PortfolioValuation,
    reprice_indices: Vec<usize>,
    refresh_base_currency: bool,
}

struct EvaluationJob<'a> {
    id: EvaluationId,
    key: EvaluationKey,
    execution: PositionExecution,
    selective: Option<SelectiveJob<'a>>,
}

pub(crate) struct PortfolioEvaluationPlan<'a> {
    config: &'a FinstackConfig,
    markets: Vec<PreparedMarketState<'a>>,
    portfolios: Vec<PreparedPortfolioState<'a>>,
    jobs: Vec<EvaluationJob<'a>>,
    jobs_by_key: FxHashMap<EvaluationKey, EvaluationId>,
}

pub(crate) struct PortfolioEvaluationOutcome {
    results: IndexMap<EvaluationId, Result<Arc<PortfolioValuation>>>,
}

impl<'a> PortfolioEvaluationPlan<'a> {
    pub(crate) fn new(config: &'a FinstackConfig) -> Self {
        Self {
            config,
            markets: Vec::new(),
            portfolios: Vec::new(),
            jobs: Vec::new(),
            jobs_by_key: FxHashMap::default(),
        }
    }

    pub(crate) fn register_market(
        &mut self,
        market: Cow<'a, MarketContext>,
        as_of: Date,
    ) -> MarketStateId {
        let id = MarketStateId(next_id(self.markets.len()));
        self.markets
            .push(PreparedMarketState::new(id, market, as_of, self.config));
        id
    }

    pub(crate) fn register_portfolio(&mut self, portfolio: Cow<'a, Portfolio>) -> PortfolioStateId {
        let id = PortfolioStateId(next_id(self.portfolios.len()));
        self.portfolios
            .push(PreparedPortfolioState::new(id, portfolio));
        id
    }

    pub(crate) fn register_evaluation(
        &mut self,
        market: MarketStateId,
        portfolio: PortfolioStateId,
        profile: EvaluationProfile,
        execution: PositionExecution,
    ) -> Result<EvaluationId> {
        self.validate_state_ids(market, portfolio)?;
        let key = EvaluationKey {
            market_state: market,
            portfolio_state: portfolio,
            profile,
        };
        if let Some(id) = self.jobs_by_key.get(&key) {
            return Ok(*id);
        }

        let id = EvaluationId(next_id(self.jobs.len()));
        self.jobs.push(EvaluationJob {
            id,
            key: key.clone(),
            execution,
            selective: None,
        });
        self.jobs_by_key.insert(key, id);
        Ok(id)
    }

    pub(crate) fn register_selective_evaluation(
        &mut self,
        market: MarketStateId,
        portfolio: PortfolioStateId,
        profile: EvaluationProfile,
        parent: &'a PortfolioValuation,
        mut invalidation: PositionInvalidation,
    ) -> Result<EvaluationId> {
        self.validate_state_ids(market, portfolio)?;
        let key = EvaluationKey {
            market_state: market,
            portfolio_state: portfolio,
            profile: profile.clone(),
        };
        if let Some(id) = self.jobs_by_key.get(&key) {
            return Ok(*id);
        }

        let portfolio_state = self.portfolio(portfolio)?;
        let market_state = self.market(market)?;
        // The engine's scenario manifest covers its own edits. An external
        // provider can also move independently between the two price calls.
        if !invalidation.refresh_base_currency
            && parent
                .provenance
                .as_ref()
                .is_some_and(|prior| prior.fx_changed(&market_state.market))
        {
            return self.register_evaluation(market, portfolio, profile, PositionExecution::Auto);
        }
        // These conversions move the native mark itself. A fresh reporting
        // conversion alone would keep the composite's old internal FX.
        if invalidation.refresh_base_currency {
            invalidation.reprice_indices.extend(
                parent
                    .position_values
                    .values()
                    .enumerate()
                    .filter_map(|(i, row)| {
                        row.valuation_result
                            .as_deref()
                            .is_some_and(has_internal_fx)
                            .then_some(i)
                    }),
            );
            invalidation.reprice_indices.sort_unstable();
            invalidation.reprice_indices.dedup();
        }
        let reusable = invalidation.reprice_indices.len()
            < portfolio_state.portfolio.positions().len()
            && parent.as_of == market_state.as_of
            && parent.provenance.as_ref().is_some_and(|provenance| {
                provenance.profile == profile
                    && provenance.as_of == market_state.as_of
                    && provenance.config.as_ref() == self.config
                    && provenance.base_currency == portfolio_state.portfolio.base_currency
                    && (provenance.portfolio_state_id
                        == portfolio_state.portfolio.evaluation_state_id
                        || invalidation.authoritative_portfolio_change)
            })
            && prior_matches_portfolio(
                parent,
                &portfolio_state.portfolio,
                &invalidation.reprice_indices,
            );
        let selective = reusable.then_some(SelectiveJob {
            prior: parent,
            reprice_indices: invalidation.reprice_indices,
            refresh_base_currency: invalidation.refresh_base_currency,
        });

        let id = EvaluationId(next_id(self.jobs.len()));
        self.jobs.push(EvaluationJob {
            id,
            key: key.clone(),
            execution: PositionExecution::Auto,
            selective,
        });
        self.jobs_by_key.insert(key, id);
        Ok(id)
    }

    pub(crate) fn execute(self) -> PortfolioEvaluationOutcome {
        #[cfg(not(target_arch = "wasm32"))]
        let state_parallel = self.jobs.len() >= STATE_PARALLEL_MIN_JOBS
            && self.jobs.iter().all(|job| {
                self.portfolio(job.key.portfolio_state).is_ok_and(|state| {
                    state.portfolio.positions().len() <= STATE_PARALLEL_MAX_POSITIONS
                })
            });

        #[cfg(not(target_arch = "wasm32"))]
        let ordered_results: Vec<Result<PortfolioValuation>> = if state_parallel {
            use rayon::prelude::*;
            self.jobs
                .par_iter()
                .map(|job| self.execute_job(job, PositionExecution::Serial))
                .collect()
        } else {
            self.jobs
                .iter()
                .map(|job| self.execute_job(job, job.execution))
                .collect()
        };

        #[cfg(target_arch = "wasm32")]
        let ordered_results: Vec<Result<PortfolioValuation>> = self
            .jobs
            .iter()
            .map(|job| self.execute_job(job, job.execution))
            .collect();

        let results = self
            .jobs
            .iter()
            .zip(ordered_results)
            .map(|(job, result)| (job.id, result.map(Arc::new)))
            .collect();
        PortfolioEvaluationOutcome { results }
    }

    fn execute_job(
        &self,
        job: &EvaluationJob<'a>,
        execution: PositionExecution,
    ) -> Result<PortfolioValuation> {
        let market = self.market(job.key.market_state)?;
        let portfolio = self.portfolio(job.key.portfolio_state)?;
        evaluate_portfolio(EvaluationInput {
            portfolio: &portfolio.portfolio,
            market: &market.market,
            fx_revision: market.fx_revision,
            as_of: market.as_of,
            profile: &job.key.profile,
            pricing_options: &market.pricing_options,
            execution,
            seed: job.selective.as_ref().map(|selective| SelectiveSeed {
                prior: selective.prior,
                reprice_indices: &selective.reprice_indices,
                refresh_base_currency: selective.refresh_base_currency,
            }),
        })
    }

    fn validate_state_ids(&self, market: MarketStateId, portfolio: PortfolioStateId) -> Result<()> {
        self.market(market)?;
        self.portfolio(portfolio)?;
        Ok(())
    }

    fn market(&self, id: MarketStateId) -> Result<&PreparedMarketState<'a>> {
        self.markets
            .get(id.0 as usize)
            .filter(|state| state.id == id)
            .ok_or_else(|| Error::invalid_input(format!("unknown market state {}", id.0)))
    }

    fn portfolio(&self, id: PortfolioStateId) -> Result<&PreparedPortfolioState<'a>> {
        self.portfolios
            .get(id.0 as usize)
            .filter(|state| state.id == id)
            .ok_or_else(|| Error::invalid_input(format!("unknown portfolio state {}", id.0)))
    }
}

impl PortfolioEvaluationOutcome {
    pub(crate) fn get(&self, id: EvaluationId) -> Result<&Arc<PortfolioValuation>> {
        self.results
            .get(&id)
            .ok_or_else(|| Error::invalid_input(format!("unknown evaluation result {}", id.0)))?
            .as_ref()
            .map_err(Clone::clone)
    }

    pub(crate) fn take_valuation(&mut self, id: EvaluationId) -> Result<PortfolioValuation> {
        let result = self
            .results
            .swap_remove(&id)
            .ok_or_else(|| Error::invalid_input(format!("unknown evaluation result {}", id.0)))??;
        Ok(Arc::try_unwrap(result).unwrap_or_else(|shared| shared.as_ref().clone()))
    }
}

fn next_id(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// Risk metrics offered by [`RequestedMetrics::Standard`].
///
/// The default menu is deliberately small: PV is always produced, and the
/// only additional standard metric is `dv01`. Every pricer that carries rate
/// exposure supports `dv01`, so a plain book (bonds, swaps, deposits) values
/// under `strict_risk = true` with nothing narrowed away. Metrics that only
/// some pricers support (`theta`, `cs01`, Greeks, bucketed ladders) are opt-in
/// through [`RequestedMetrics::Only`] or [`RequestedMetrics::StandardPlus`];
/// like every entry on the menu they are requested per position only where the
/// instrument type supports them, and the positions that do not are listed on
/// [`PositionValue::inapplicable_metrics`](crate::valuation::PositionValue::inapplicable_metrics).
pub(crate) fn standard_metrics() -> Vec<MetricId> {
    vec![MetricId::Dv01]
}

fn stable_unique(metrics: &[MetricId]) -> Vec<MetricId> {
    let mut unique = Vec::with_capacity(metrics.len());
    extend_unique(&mut unique, metrics);
    unique
}

fn extend_unique(target: &mut Vec<MetricId>, metrics: &[MetricId]) {
    for metric in metrics {
        if !target.contains(metric) {
            target.push(metric.clone());
        }
    }
}

fn prior_matches_portfolio(
    prior: &PortfolioValuation,
    portfolio: &Portfolio,
    reprice_indices: &[usize],
) -> bool {
    let Some(provenance) = &prior.provenance else {
        return false;
    };
    if prior.fx_collapse_policy != finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate
        || prior.position_values.len() != portfolio.positions().len()
        || provenance.rows.len() != portfolio.positions().len()
        || prior.total_base_currency.currency() != portfolio.base_currency
    {
        return false;
    }

    // `PositionInvalidation::new` sorts and deduplicates these indices. Use a
    // cursor instead of allocating an O(N) dirty mask for every selective run.
    if reprice_indices
        .last()
        .is_some_and(|&index| index >= portfolio.positions().len())
    {
        return false;
    }

    let mut next_dirty = reprice_indices.iter().copied().peekable();
    for (index, position) in portfolio.positions().iter().enumerate() {
        let Some((prior_id, value)) = prior.position_values.get_index(index) else {
            return false;
        };
        if prior_id != &position.position_id || value.position_id != position.position_id {
            return false;
        }

        let dirty = next_dirty.peek().copied() == Some(index);
        if dirty {
            next_dirty.next();
            continue;
        }

        if !value.risk_metrics_complete
            || value.risk_error.is_some()
            || !provenance.rows[index].matches(value, position.instrument.id())
            || value.entity_id != position.entity_id
            || value.metric_scale.to_bits() != position.scale_factor().to_bits()
            || value.value_base.currency() != portfolio.base_currency
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
#[path = "tests/plan.rs"]
mod tests;
