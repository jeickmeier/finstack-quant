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

impl RowEvidence {
    fn matches(&self, row: &PositionValue, instrument_id: &str) -> bool {
        self.native == row.value_native
            && self.base == row.value_base
            && self.fx_rate == row.fx_rate.map(f64::to_bits)
            && self.triangulated == row.fx_triangulated
            && self.inapplicable.as_ref() == row.inapplicable_metrics
            && self.bases.as_ptr() == Arc::as_ptr(&row.metric_bases)
            && row.valuation_result.as_ref().is_some_and(|result| {
                self.result.as_ptr() == Arc::as_ptr(result)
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
        Self::new(merged, self.risk_policy)
    }

    fn new(metrics: Vec<MetricId>, risk_policy: RiskFailurePolicy) -> Self {
        Self {
            metrics: if metrics.is_empty() {
                EvaluationMetricProfile::PvOnly
            } else {
                EvaluationMetricProfile::Menu(metrics.into_boxed_slice())
            },
            risk_policy,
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
            < portfolio_state.portfolio.positions.len()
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
                    state.portfolio.positions.len() <= STATE_PARALLEL_MAX_POSITIONS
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
            .shift_remove(&id)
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
        || prior.position_values.len() != portfolio.positions.len()
        || provenance.rows.len() != portfolio.positions.len()
        || prior.total_base_currency.currency() != portfolio.base_currency
    {
        return false;
    }

    // `PositionInvalidation::new` sorts and deduplicates these indices. Use a
    // cursor instead of allocating an O(N) dirty mask for every selective run.
    if reprice_indices
        .last()
        .is_some_and(|&index| index >= portfolio.positions.len())
    {
        return false;
    }

    let mut next_dirty = reprice_indices.iter().copied().peekable();
    for (index, position) in portfolio.positions.iter().enumerate() {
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
mod tests {
    use super::*;

    use crate::position::{Position, PositionUnit};
    use crate::test_utils::build_test_market;
    use crate::types::DUMMY_ENTITY_ID;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations::pricer::InstrumentType;
    use finstack_quant_valuations::results::ValuationResult;
    use std::any::Any;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use time::macros::date;

    #[derive(Clone)]
    struct CountingInstrument {
        id: String,
        attributes: Attributes,
        base_calls: Arc<AtomicUsize>,
        metric_calls: Arc<AtomicUsize>,
        metrics_fail: bool,
    }

    finstack_quant_valuations::impl_empty_cashflow_provider!(
        CountingInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for CountingInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        /// Test mock: reads no market data.
        fn market_dependencies(
            &self,
        ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
        {
            Ok(finstack_quant_valuations::instruments::MarketDependencies::new())
        }

        fn id(&self) -> &str {
            &self.id
        }

        fn key(&self) -> InstrumentType {
            // Bond, not Basket: the metric menu is narrowed per position to
            // what the instrument type has calculators for, and `basket` has
            // no `dv01`. The mock must claim a type that can produce the
            // metrics these tests request.
            InstrumentType::Bond
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }

        fn attributes(&self) -> &Attributes {
            &self.attributes
        }

        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attributes
        }

        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }

        fn base_value(
            &self,
            _market: &MarketContext,
            _as_of: Date,
        ) -> finstack_quant_core::Result<Money> {
            self.base_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Money::from((100_i64, Currency::USD)))
        }

        fn price_with_metrics(
            &self,
            _market: &MarketContext,
            as_of: Date,
            _metrics: &[MetricId],
            options: PricingOptions,
        ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError>
        {
            self.metric_calls.fetch_add(1, Ordering::SeqCst);
            if self.metrics_fail {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "metric failure for {}",
                    self.id
                ))
                .into());
            }
            let config = options.config.ok_or_else(|| {
                finstack_quant_core::Error::Validation("missing config".to_string())
            })?;
            Ok(ValuationResult::stamped_with_meta(
                self.id(),
                as_of,
                Money::from((100_i64, Currency::USD)),
                finstack_quant_core::config::results_meta(config.as_ref()),
            ))
        }
    }

    fn counting_portfolio(
        id: &str,
        positions: usize,
        metrics_fail: bool,
    ) -> (Portfolio, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let base_calls = Arc::new(AtomicUsize::new(0));
        let metric_calls = Arc::new(AtomicUsize::new(0));
        let instrument_id = format!("{id}_INSTRUMENT");
        let instrument = CountingInstrument {
            id: instrument_id.clone(),
            attributes: Attributes::new(),
            base_calls: Arc::clone(&base_calls),
            metric_calls: Arc::clone(&metric_calls),
            metrics_fail,
        };
        let mut builder = Portfolio::builder(id)
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01));
        for index in 0..positions {
            builder = builder.position(
                Position::new(
                    format!("{id}_{index}"),
                    DUMMY_ENTITY_ID,
                    instrument_id.clone(),
                    Arc::new(instrument.clone()),
                    1.0,
                    PositionUnit::Units,
                )
                .expect("counting position"),
            );
        }
        (
            builder.build().expect("counting portfolio"),
            base_calls,
            metric_calls,
        )
    }

    fn empty_portfolio() -> Portfolio {
        Portfolio::builder("EVALUATION_TEST")
            .base_currency(Currency::USD)
            .as_of(date!(2024 - 01 - 01))
            .build()
            .expect("empty portfolio")
    }

    #[test]
    fn empty_only_profile_is_pv_only() {
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(Vec::new()),
        });
        assert_eq!(profile.metrics, EvaluationMetricProfile::PvOnly);
        assert_eq!(profile.risk_policy, RiskFailurePolicy::BestEffort);
    }

    #[test]
    fn metric_profiles_are_stably_deduplicated() {
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Theta, MetricId::Dv01]),
        });
        let EvaluationMetricProfile::Menu(menu) = profile.metrics else {
            panic!("expected metrics profile");
        };
        assert_eq!(menu.as_ref(), &[MetricId::Dv01, MetricId::Theta]);
        assert_eq!(profile.risk_policy, RiskFailurePolicy::Strict);
    }

    #[test]
    fn exact_jobs_are_deduplicated_but_state_and_policy_changes_are_not() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let portfolio = empty_portfolio();
        let mut plan = PortfolioEvaluationPlan::new(&config);
        let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
        let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let best_effort = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Standard,
        });

        let first = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                best_effort.clone(),
                PositionExecution::Auto,
            )
            .expect("first job");
        let duplicate = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                best_effort.clone(),
                PositionExecution::Auto,
            )
            .expect("duplicate job");
        assert_eq!(first, duplicate);
        assert_eq!(plan.jobs.len(), 1);

        let strict = EvaluationProfile {
            risk_policy: RiskFailurePolicy::Strict,
            ..best_effort.clone()
        };
        let strict_job = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                strict,
                PositionExecution::Auto,
            )
            .expect("strict job");
        assert_ne!(first, strict_job);

        let second_market_state = plan.register_market(
            Cow::Borrowed(&market),
            portfolio.as_of + time::Duration::days(1),
        );
        assert_ne!(market_state, second_market_state);
        let dated_job = plan
            .register_evaluation(
                second_market_state,
                portfolio_state,
                best_effort,
                PositionExecution::Auto,
            )
            .expect("dated job");
        assert_ne!(first, dated_job);
    }

    #[test]
    fn duplicate_pv_only_jobs_price_once() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let (portfolio, base_calls, metric_calls) = counting_portfolio("PV_ONLY", 1, false);
        let mut plan = PortfolioEvaluationPlan::new(&config);
        let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
        let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        });

        let first = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("first PV-only job");
        let duplicate = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                profile,
                PositionExecution::Parallel,
            )
            .expect("duplicate PV-only job");
        assert_eq!(
            first, duplicate,
            "execution policy does not change a job key"
        );

        let outcome = plan.execute();
        assert!(outcome.get(first).is_ok());
        assert_eq!(base_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            metric_calls.load(Ordering::SeqCst),
            1,
            "PV-only uses the canonical price_with_metrics(..., &[]) path"
        );
    }

    #[test]
    fn state_identity_keeps_distinct_as_of_dates() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let (portfolio, _, _) = counting_portfolio("DATED", 1, false);
        let mut plan = PortfolioEvaluationPlan::new(&config);
        let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
        let initial = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let next_date = portfolio.as_of + time::Duration::days(1);
        let next = plan.register_market(Cow::Borrowed(&market), next_date);
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        });
        let initial_job = plan
            .register_evaluation(
                initial,
                portfolio_state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("initial job");
        let next_job = plan
            .register_evaluation(next, portfolio_state, profile, PositionExecution::Auto)
            .expect("next-date job");

        let outcome = plan.execute();
        assert_ne!(initial_job, next_job);
        assert_eq!(
            outcome.get(initial_job).expect("initial result").as_of,
            portfolio.as_of
        );
        assert_eq!(outcome.get(next_job).expect("next result").as_of, next_date);
    }

    #[test]
    fn both_policies_reject_an_error_without_an_admitted_mark() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let (portfolio, base_calls, metric_calls) = counting_portfolio("METRICS", 1, true);
        let mut plan = PortfolioEvaluationPlan::new(&config);
        let portfolio_state = plan.register_portfolio(Cow::Borrowed(&portfolio));
        let market_state = plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let best_effort = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
        });
        let strict = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
        });
        let best_effort_job = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                best_effort,
                PositionExecution::Auto,
            )
            .expect("best-effort job");
        let strict_job = plan
            .register_evaluation(
                market_state,
                portfolio_state,
                strict,
                PositionExecution::Auto,
            )
            .expect("strict job");

        let outcome = plan.execute();
        assert!(
            outcome
                .get(best_effort_job)
                .expect_err("unqualified errors have no admitted mark")
                .to_string()
                .contains("metric failure for METRICS_INSTRUMENT")
        );
        assert!(
            outcome
                .get(strict_job)
                .expect_err("strict job must surface metric failure")
                .to_string()
                .contains("metric failure for METRICS_INSTRUMENT")
        );
        assert_eq!(metric_calls.load(Ordering::SeqCst), 2);
        assert_eq!(base_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn serial_and_parallel_position_evaluation_match_in_logical_order() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let (portfolio, _, _) = counting_portfolio("EXECUTION", 64, false);
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(Vec::new()),
        });

        let mut serial_plan = PortfolioEvaluationPlan::new(&config);
        let serial_portfolio = serial_plan.register_portfolio(Cow::Borrowed(&portfolio));
        let serial_market = serial_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let serial_job = serial_plan
            .register_evaluation(
                serial_market,
                serial_portfolio,
                profile.clone(),
                PositionExecution::Serial,
            )
            .expect("serial job");
        let serial = serial_plan
            .execute()
            .take_valuation(serial_job)
            .expect("serial result");

        let mut parallel_plan = PortfolioEvaluationPlan::new(&config);
        let parallel_portfolio = parallel_plan.register_portfolio(Cow::Borrowed(&portfolio));
        let parallel_market =
            parallel_plan.register_market(Cow::Borrowed(&market), portfolio.as_of);
        let parallel_job = parallel_plan
            .register_evaluation(
                parallel_market,
                parallel_portfolio,
                profile,
                PositionExecution::Parallel,
            )
            .expect("parallel job");
        let parallel = parallel_plan
            .execute()
            .take_valuation(parallel_job)
            .expect("parallel result");

        assert_eq!(serial.as_of, parallel.as_of);
        assert_eq!(serial.total_base_currency, parallel.total_base_currency);
        assert_eq!(
            serial.position_values.keys().collect::<Vec<_>>(),
            parallel.position_values.keys().collect::<Vec<_>>()
        );
        for (position_id, serial_value) in &serial.position_values {
            assert_eq!(
                parallel.position_values[position_id].value_base,
                serial_value.value_base
            );
        }
    }

    #[test]
    fn state_parallel_failures_remain_in_registration_order() {
        let config = FinstackConfig::default();
        let market = build_test_market();
        let (first_portfolio, _, _) = counting_portfolio("FIRST", 1, true);
        let (second_portfolio, _, _) = counting_portfolio("SECOND", 1, true);
        let mut plan = PortfolioEvaluationPlan::new(&config);
        let first_state = plan.register_portfolio(Cow::Borrowed(&first_portfolio));
        let second_state = plan.register_portfolio(Cow::Borrowed(&second_portfolio));
        let market_state = plan.register_market(Cow::Borrowed(&market), first_portfolio.as_of);
        let profile = EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![MetricId::Dv01]),
        });
        let first = plan
            .register_evaluation(
                market_state,
                first_state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("first failure");
        let second = plan
            .register_evaluation(
                market_state,
                second_state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("second failure");
        for _ in 0..3 {
            let state = plan.register_portfolio(Cow::Borrowed(&first_portfolio));
            plan.register_evaluation(
                market_state,
                state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("additional failure");
            let state = plan.register_portfolio(Cow::Borrowed(&second_portfolio));
            plan.register_evaluation(
                market_state,
                state,
                profile.clone(),
                PositionExecution::Auto,
            )
            .expect("additional failure");
        }

        let outcome = plan.execute();
        let failure_ids = outcome
            .results
            .iter()
            .filter_map(|(id, result)| result.is_err().then_some(*id))
            .collect::<Vec<_>>();
        assert_eq!(failure_ids[0], first);
        assert_eq!(failure_ids[1], second);
        assert!(
            outcome
                .get(first)
                .expect_err("first failure")
                .to_string()
                .contains("FIRST_INSTRUMENT")
        );
    }
}
