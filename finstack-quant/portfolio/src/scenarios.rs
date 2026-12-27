//! Scenario application for portfolios.
//!
//! Applies [`ScenarioSpec`] to a
//! cloned market context and a borrowed-or-owned portfolio state, then
//! optionally re-values with the stressed data.

use crate::Portfolio;
use crate::error::{Error, Result};
use crate::types::PositionId;
use crate::{dependencies::MarketFactorKey, evaluation::PositionInvalidation};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::ErrorKind;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    ApplicationReport, ExecutionContext, ScenarioChangeManifest, ScenarioEngine,
    ScenarioMarketTarget,
};
use finstack_quant_scenarios::{CurveKind, ScenarioSpec};
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};
use finstack_quant_valuations::recalibration::RecalibrationProvider;
use indexmap::IndexMap;
use std::borrow::Cow;
use std::sync::Arc;

const SCENARIO_BATCH_MAX_ACTIVE_STATES: usize = 8;

/// Stressed portfolio valuation paired with its scenario application report.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ScenarioRevalueView {
    /// Stressed portfolio valuation.
    pub valuation: crate::valuation::PortfolioValuation,
    /// Scenario application report.
    pub report: ApplicationReport,
}

struct AppliedScenarioState<'a> {
    portfolio: Cow<'a, Portfolio>,
    market: MarketContext,
    as_of: finstack_quant_core::dates::Date,
    report: ApplicationReport,
}

fn selective_invalidation(
    portfolio: &Portfolio,
    changes: &ScenarioChangeManifest,
    opening: &MarketContext,
    market: &MarketContext,
) -> Option<PositionInvalidation> {
    if changes.as_of_changed
        || changes.all_dirty
        || portfolio.dependency_index().indexed_position_count() != portfolio.positions.len()
        || changes
            .changed_instrument_indices
            .iter()
            .any(|index| *index >= portfolio.positions.len())
    {
        return None;
    }

    let mut changed_factors = Vec::with_capacity(changes.market_targets.len());
    for target in &changes.market_targets {
        let key = match target {
            ScenarioMarketTarget::Curve {
                curve_kind,
                curve_id,
            } => {
                let kind = match curve_kind {
                    CurveKind::Discount => RatesCurveKind::Discount,
                    CurveKind::Forward | CurveKind::Commodity => RatesCurveKind::Forward,
                    CurveKind::ParCDS => RatesCurveKind::Credit,
                    CurveKind::Inflation => RatesCurveKind::Inflation,
                };
                MarketFactorKey::curve(curve_id.clone(), kind)
            }
            ScenarioMarketTarget::VolSurface { vol_surface_id, .. } => {
                MarketFactorKey::vol_surface(vol_surface_id.as_str())
            }
            ScenarioMarketTarget::EquityPrice { spot_id } => {
                MarketFactorKey::spot(spot_id.as_str())
            }
            ScenarioMarketTarget::BaseCorrelation { surface_id, .. } => {
                MarketFactorKey::BaseCorrelation(surface_id.clone())
            }
            // A direct FX quote can feed triangulated crosses used inside an
            // instrument's native PV, while volatility-index
            // targets have no exact normalized dependency key. Selective reuse
            // cannot conservatively express those changes, so reprice the full book.
            ScenarioMarketTarget::Fx { .. } | ScenarioMarketTarget::VolatilityIndex { .. } => {
                return None;
            }
        };
        changed_factors.push(key);
    }

    let Ok(mut reprice_indices) =
        portfolio
            .dependency_index()
            .affected_between(&changed_factors, opening, market)
    else {
        // Let canonical pricing report the first missing input in holding order.
        return None;
    };
    reprice_indices.extend(changes.changed_instrument_indices.iter().copied());

    let invalidation = PositionInvalidation::new(reprice_indices, false);
    Some(if changes.changed_instrument_indices.is_empty() {
        invalidation
    } else {
        invalidation.with_authoritative_portfolio_change()
    })
}

/// Apply a scenario to a portfolio.
///
/// # Aliasing contract
///
/// The input `portfolio` and `market` references are **never mutated**.
/// Market-only scenarios borrow the portfolio and own only the cloned,
/// stressed market. Instrument-mutating scenarios additionally own a cloned
/// portfolio with rebuilt indexes. The returned effective date comes from the
/// scenario execution context, including time rolls.
///
/// # Arguments
///
/// * `portfolio` - Portfolio to borrow or clone according to scenario effects.
/// * `scenario` - Scenario specification describing desired transformations.
/// * `market` - Market data context subject to the scenario operations.
/// * `config` - Library configuration handed to the scenario engine.
/// * `provider` - Optional recalibration provider for market rebuilds; `None`
///   uses the engine default.
///
/// # Returns
///
/// [`Result`] containing the prepared portfolio/market/date state and the
/// application report.
///
/// # Errors
///
/// Returns [`Error::ScenarioError`] when the scenario engine reports a failure.
fn apply_scenario<'a>(
    portfolio: &'a Portfolio,
    scenario: &ScenarioSpec,
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
    provider: Option<Arc<dyn RecalibrationProvider>>,
) -> Result<AppliedScenarioState<'a>> {
    let mut market_copy = market.clone();
    let mut instruments = scenario.requires_instruments().then(|| {
        portfolio
            .positions
            .iter()
            .map(|position| position.instrument.clone_box())
            .collect::<Vec<Box<dyn Instrument>>>()
    });

    let mut ctx = ExecutionContext {
        market: &mut market_copy,
        model: None,
        instruments: instruments.as_mut(),
        calendar: None,
        as_of: portfolio.as_of,
    };

    let engine = match provider {
        Some(provider) => {
            ScenarioEngine::with_config(config.clone()).with_recalibration_provider(provider)
        }
        None => ScenarioEngine::with_config(config.clone()),
    };
    let report = engine
        .apply(scenario, &mut ctx)
        .map_err(|e| Error::scenario(e.kind(), e.to_string()))?;
    let as_of = ctx.as_of;

    let portfolio = if scenario.mutates_instruments() {
        let mut portfolio_copy = portfolio.clone();
        let instruments = instruments.ok_or_else(|| {
            Error::scenario(
                ErrorKind::Validation,
                "scenario classified as instrument-mutating without instrument state",
            )
        })?;
        replace_portfolio_instruments(&mut portfolio_copy, instruments)?;
        portfolio_copy.as_of = as_of;
        Cow::Owned(portfolio_copy)
    } else {
        Cow::Borrowed(portfolio)
    };

    Ok(AppliedScenarioState {
        portfolio,
        market: market_copy,
        as_of,
        report,
    })
}

fn replace_portfolio_instruments(
    portfolio: &mut Portfolio,
    instruments: Vec<Box<dyn Instrument>>,
) -> Result<()> {
    let position_count = portfolio.positions.len();
    let instrument_count = instruments.len();
    if position_count != instrument_count {
        return Err(Error::scenario(
            ErrorKind::Validation,
            format!(
                "scenario engine returned {instrument_count} instruments for {position_count} portfolio positions"
            ),
        ));
    }

    for (position, modified_inst) in portfolio.positions.iter_mut().zip(instruments) {
        position.instrument = Arc::from(modified_inst);
    }
    portfolio.rebuild_index();

    Ok(())
}

/// Apply a scenario and re-value the portfolio.
///
/// Revaluation uses the requested metrics and risk failure policy.
///
/// # Arguments
///
/// * `portfolio` - Original portfolio used as the base case.
/// * `scenario` - Scenario specification to apply.
/// * `market` - Base market inputs to copy before applying shocks.
/// * `config` - Active configuration used for scenario-report provenance and
///   stressed valuation.
/// * `options` - Requested metric set and risk failure policy. `None`
///   selects standard metrics and strict risk failures.
///
/// # Returns
///
/// [`Result`] containing the re-valued [`PortfolioValuation`](crate::valuation::PortfolioValuation)
/// along with the scenario [`ApplicationReport`].
///
/// # Errors
///
/// Propagates errors from the internal `apply_scenario` helper and
/// [`value_portfolio`](crate::valuation::value_portfolio). With strict risk
/// enabled, a failed requested metric aborts the call.
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_core::{currency::Currency, config::FinstackConfig};
/// # use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
/// # use finstack_quant_valuations::instruments::equity::spot::Equity;
/// # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
/// # use time::macros::date;
/// # use std::sync::Arc;
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let as_of = date!(2025-11-20);
/// let equity = Equity::new("ABC","ABC",Currency::USD, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .position(lot).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let market = MarketContext::new().insert(usd)?.insert_price("ABC",MarketScalar::unitless(100.)?);
/// use finstack_quant_scenarios::{OperationSpec,ScenarioSpec};
/// let scenario = ScenarioSpec {
///     id:"down".into(), name:None, description:None, priority:0, resolution_mode:Default::default(),
///     operations:vec![OperationSpec::EquityPricePct {ids:vec!["ABC".into()], pct:-10.}],
/// };
/// use finstack_quant_portfolio::scenarios::apply_scenario_and_revalue;
/// let result = apply_scenario_and_revalue(&portfolio,&scenario,&market,&FinstackConfig::default(),None)?;
/// assert_eq!(result.valuation.total_base_currency.amount(),180.);
/// # Ok(())
/// # }
/// ```
pub fn apply_scenario_and_revalue(
    portfolio: &Portfolio,
    scenario: &ScenarioSpec,
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
    options: Option<&crate::valuation::PortfolioValuationOptions>,
) -> Result<ScenarioRevalueView> {
    let AppliedScenarioState {
        portfolio,
        market,
        as_of,
        report,
    } = apply_scenario(portfolio, scenario, market, config, None)?;
    let mut plan = crate::evaluation::PortfolioEvaluationPlan::new(config);
    let market_state = plan.register_market(Cow::Owned(market), as_of);
    let portfolio_state = plan.register_portfolio(portfolio);
    let defaults = crate::valuation::PortfolioValuationOptions::default();
    let profile = crate::evaluation::EvaluationProfile::from_options(options.unwrap_or(&defaults));
    let evaluation = plan.register_evaluation(
        market_state,
        portfolio_state,
        profile,
        crate::evaluation::PositionExecution::Auto,
    )?;
    let valuation = plan.execute().take_valuation(evaluation)?;

    Ok(ScenarioRevalueView { valuation, report })
}
/// Scenario-attributable profit and loss, in the portfolio base currency.
///
/// Produced by [`scenario_pnl`] as the difference between the stressed and the
/// unstressed [`PortfolioValuation`](crate::valuation::PortfolioValuation).
/// Every amount is a [`Money`] in the portfolio's base currency — the
/// computation never leaves `Money`, so the Decimal rounding contract of
/// [`crate::valuation::value_portfolio`] carries through to the P&L unchanged.
///
/// # Reconciliation
///
/// `by_position` sums to `total` in the base currency: both sides are derived
/// from the same per-position `value_base` amounts, so a desk-style
/// "does the drill-down foot to the headline" check passes.
///
/// # Ordering
///
/// `by_position` is deterministically ordered: positions present in the
/// stressed valuation come first, in stressed-valuation order, followed by any
/// position that only exists in the base valuation, in base-valuation order.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ScenarioPnl {
    /// Total scenario P&L in the portfolio base currency
    /// (`stressed.total_base_currency - base.total_base_currency`).
    pub total: Money,

    /// Per-position scenario P&L in the portfolio base currency.
    pub by_position: IndexMap<PositionId, Money>,

    /// Unstressed portfolio value in the base currency
    /// (`base.total_base_currency`), the denominator of
    /// [`ScenarioPnl::total_return`].
    pub base_value: Money,
}

impl ScenarioPnl {
    /// Scenario P&L as a decimal share of the unstressed portfolio value
    /// (`total / base_value`; `-0.0172` is a 1.72% loss).
    ///
    /// # Errors
    ///
    /// Returns a validation error when the unstressed portfolio value is zero,
    /// where no return is defined.
    pub fn total_return(&self) -> Result<f64> {
        let base = self.base_value.amount();
        if base == 0.0 {
            return Err(Error::invalid_input(
                "scenario total return is undefined for a zero base portfolio value",
            ));
        }
        Ok(self.total.amount() / base)
    }
}

/// Historical position-risk source from a batch of scenario P&L.
///
/// Arranges [`scenario_pnl`] results position-major, as
/// [`PositionRiskSource::historical`](finstack_quant_factor::risk::PositionRiskSource::historical)
/// takes them: one row per position in `position_ids` order, one column per
/// scenario in batch order, each the position's base-currency P&L (losses
/// negative). Each scenario's `scenario_id` labels its column, so the stress
/// attribution's tail scenarios carry it.
///
/// # Arguments
///
/// * `batch` - Ordered results of [`scenario_pnl`], one per historical scenario
///   (for example one per day).
/// * `position_ids` - Positions to include, in the order the risk request names
///   them; every one must appear in every scenario's `by_position`.
///
/// # Errors
///
/// Returns an error when `batch` is empty, a position is missing from a
/// scenario's P&L (a position is never zero-filled), or the matrix fails
/// [`PositionRiskSource::historical`](finstack_quant_factor::risk::PositionRiskSource::historical)
/// validation.
pub fn historical_risk_source(
    batch: &[ScenarioPnlBatchItem],
    position_ids: &[PositionId],
) -> Result<finstack_quant_factor::risk::PositionRiskSource> {
    if batch.is_empty() {
        return Err(Error::invalid_input(
            "historical risk source needs at least one scenario P&L",
        ));
    }
    let pnls = position_ids
        .iter()
        .map(|position_id| {
            batch
                .iter()
                .map(|item| {
                    item.pnl
                        .by_position
                        .get(position_id)
                        .map(Money::amount)
                        .ok_or_else(|| {
                            Error::invalid_input(format!(
                                "position '{position_id}' has no P&L in scenario '{}'",
                                item.scenario_id
                            ))
                        })
                })
                .collect::<Result<Vec<f64>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let scenario_ids = batch.iter().map(|item| item.scenario_id.clone()).collect();
    Ok(finstack_quant_factor::risk::PositionRiskSource::historical(
        pnls,
        Some(scenario_ids),
    )?)
}

/// One scenario's P&L with its provenance: each ordered entry of
/// [`scenario_pnl`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ScenarioPnlBatchItem {
    /// Identifier copied from the input scenario.
    pub scenario_id: String,
    /// Display name copied from the input scenario, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_name: Option<String>,
    /// Scenario-attributable portfolio P&L.
    pub pnl: ScenarioPnl,
    /// Application provenance and warnings for this scenario.
    pub report: ApplicationReport,
}

/// Difference two portfolio valuations into a per-position P&L ladder.
///
/// Positions present on only one side are **zero-filled** against the missing
/// side (see [`scenario_pnl`] for the rationale and the caller-visible
/// contract).
fn diff_valuations(
    base: &crate::valuation::PortfolioValuation,
    stressed: &crate::valuation::PortfolioValuation,
) -> Result<ScenarioPnl> {
    let mut by_position: IndexMap<PositionId, Money> =
        IndexMap::with_capacity(stressed.position_values.len());

    for (position_id, stressed_value) in &stressed.position_values {
        let stressed_base = stressed_value.value_base;
        let delta = match base.position_values.get(position_id) {
            Some(base_value) => stressed_base.checked_sub(base_value.value_base)?,
            // Position added by the scenario: the base leg contributes nothing.
            None => stressed_base,
        };
        by_position.insert(position_id.clone(), delta);
    }

    for (position_id, base_value) in &base.position_values {
        if stressed.position_values.contains_key(position_id) {
            continue;
        }
        // Position removed by the scenario: the stressed leg contributes nothing,
        // so the P&L is the negated base value.
        let zero = Money::from((0_i64, base_value.value_base.currency()));
        by_position.insert(
            position_id.clone(),
            zero.checked_sub(base_value.value_base)?,
        );
    }

    let total = stressed
        .total_base_currency
        .checked_sub(base.total_base_currency)?;

    Ok(ScenarioPnl {
        total,
        by_position,
        base_value: base.total_base_currency,
    })
}

/// Attribution of a stressed portfolio under a market-then-contract sequence.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct ScenarioAttributionView {
    /// Stressed portfolio valuation and complete scenario application report.
    pub revaluation: ScenarioRevalueView,
    /// Factor attribution of the original contracts on the stressed market and date.
    pub market_attribution: crate::attribution::PortfolioAttribution,
    /// Incremental mark from changes to the positions or contracts, measured on the stressed market.
    pub contract_pnl: ScenarioPnl,
    /// Change in marked PV from opening to the fully stressed portfolio.
    pub mark_pnl: ScenarioPnl,
    /// Economic attribution including the selected market method's carry and the contract change.
    pub total_pnl: Money,
}

/// Apply a scenario and attribute its P&L under a market-then-contract sequence.
///
/// The original portfolio is repriced on the stressed market and effective
/// date to explain the market and carry move. The final portfolio is valued
/// on that same endpoint; its difference from the unchanged contracts
/// measures the contract leg. Each portfolio leg uses the same valuation
/// policy and registered pricing path. Opening and closing market inputs
/// stay immutable.
///
/// # Arguments
/// * `portfolio` - Opening portfolio, including native amounts and base currency.
/// * `scenario` - Ordered market, clock and contract shocks to apply.
/// * `market` - Opening market snapshot for unshocked valuation and scenario application.
/// * `config` - Common pricing and scenario policy for every leg.
/// * `method` - Method used to attribute unchanged contracts between the two markets.
///
/// # Errors
/// Propagates scenario, pricing, attribution and currency reconciliation errors.
pub fn attribute_scenario_pnl(
    portfolio: &Portfolio,
    scenario: &ScenarioSpec,
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
    method: &finstack_quant_attribution::AttributionMethod,
) -> Result<ScenarioAttributionView> {
    use crate::attribution::{attribution_endpoint_profile, recorded_portfolio, reduce_prepared};
    use crate::evaluation::{PortfolioEvaluationPlan, PositionExecution};

    let AppliedScenarioState {
        portfolio: stressed_book,
        market: stressed_market,
        as_of,
        report,
    } = apply_scenario(portfolio, scenario, market, config, None)?;
    let mut plan = PortfolioEvaluationPlan::new(config);
    let opening_portfolio =
        plan.register_portfolio(recorded_portfolio(portfolio, portfolio.as_of)?);
    let closing_portfolio = if as_of == portfolio.as_of {
        opening_portfolio
    } else {
        plan.register_portfolio(recorded_portfolio(portfolio, as_of)?)
    };
    let opening_market = plan.register_market(Cow::Borrowed(market), portfolio.as_of);
    let closing_market = plan.register_market(Cow::Borrowed(&stressed_market), as_of);
    let profile = attribution_endpoint_profile(method);
    let opening_job = plan.register_evaluation(
        opening_market,
        opening_portfolio,
        profile.clone(),
        PositionExecution::Auto,
    )?;
    let market_only_job = plan.register_evaluation(
        closing_market,
        closing_portfolio,
        profile.clone(),
        PositionExecution::Auto,
    )?;
    let contract_job = match &stressed_book {
        Cow::Borrowed(_) => None,
        Cow::Owned(edited) => {
            let edited = plan.register_portfolio(recorded_portfolio(edited, as_of)?);
            Some(plan.register_evaluation(
                closing_market,
                edited,
                profile,
                PositionExecution::Auto,
            )?)
        }
    };
    let mut valued = plan.execute();
    let opening = valued.take_valuation(opening_job)?;
    let market_only = valued.take_valuation(market_only_job)?;
    let market_attribution = reduce_prepared(
        portfolio,
        (market, &stressed_market),
        (portfolio.as_of, as_of),
        config,
        method,
        (&opening, &market_only),
        true,
    )?;
    let (valuation, contract_pnl) = match contract_job {
        Some(job) => {
            let edited = valued.take_valuation(job)?;
            let contract_pnl = diff_valuations(&market_only, &edited)?;
            (edited, contract_pnl)
        }
        None => {
            let contract_pnl = diff_valuations(&market_only, &market_only)?;
            (market_only, contract_pnl)
        }
    };
    let mark_pnl = diff_valuations(&opening, &valuation)?;
    let total_pnl = market_attribution
        .total_pnl
        .checked_add(contract_pnl.total)?;
    Ok(ScenarioAttributionView {
        revaluation: ScenarioRevalueView { valuation, report },
        market_attribution,
        contract_pnl,
        mark_pnl,
        total_pnl,
    })
}

/// Compute the profit and loss attributable to each scenario, sharing one base valuation.
///
/// The base portfolio is valued once with a PV-only profile. Each scenario is
/// applied to its own copy of the market, and the stressed states are valued
/// in bounded waves, so retained memory is proportional to the active wave plus
/// the returned P&L ladders rather than the full positions-by-scenarios
/// valuation cube. Both legs require the canonical PV pricing path; a pricing
/// failure aborts rather than switching either leg independently to
/// `Instrument::value`. Unlike [`apply_scenario_and_revalue`], this function
/// does not compute the standard risk set.
///
/// The arithmetic stays in [`Money`] end to end (Decimal-backed): position
/// deltas are currency-checked subtractions of the base-currency position
/// values, never f64 round-trips. A currency mismatch is therefore an error,
/// not a silent coercion.
///
/// # Positions present on only one side
///
/// The scenario engine may add or remove positions. Such positions are
/// **zero-filled against the missing side**, not rejected:
///
/// - added by the scenario → P&L = stressed value (full gain/loss of the new leg);
/// - removed by the scenario → P&L = negated base value (the leg's value drops out).
///
/// Zero-filling is chosen over an error because it preserves the reconciliation
/// identity `sum(by_position) == total`: a portfolio whose composition changes
/// still foots. Callers who require a fixed position set should compare
/// `by_position.len()` against their expected position count.
///
/// # Arguments
///
/// * `portfolio` - Portfolio to value for the shared base and every scenario.
/// * `scenarios` - Ordered scenario specifications, one or many. Pass a slice
///   of one (`std::slice::from_ref(&scenario)`) for a single scenario. An
///   empty slice returns an empty vector without performing valuation.
/// * `market` - Unstressed market snapshot used for the shared base and as the
///   source for each independently applied scenario.
/// * `config` - Active configuration used for every scenario report and
///   executor state, so the base and stressed legs share one rounding and
///   convention policy while retaining separate immutable market states and
///   calibration caches.
///
/// # Returns
///
/// One [`ScenarioPnlBatchItem`] per scenario, in input order, each holding the
/// scenario `id`, the [`ScenarioPnl`] ladder and the scenario
/// [`ApplicationReport`], so the P&L is never separated from its provenance.
///
/// # Errors
///
/// Returns the first error in input order: [`Error::ScenarioError`] when the
/// scenario engine fails, any canonical valuation error raised by the shared
/// evaluation executor on either leg, and [`Error::Core`] when a position's
/// stressed and base values carry different currencies. No best-effort PV
/// fallback is used.
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_core::{currency::Currency, config::FinstackConfig};
/// # use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
/// # use finstack_quant_valuations::instruments::equity::spot::Equity;
/// # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
/// # use time::macros::date;
/// # use std::sync::Arc;
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let as_of = date!(2025-11-20);
/// let equity = Equity::new("ABC","ABC",Currency::USD, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .position(lot).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let market = MarketContext::new().insert(usd)?.insert_price("ABC",MarketScalar::unitless(100.)?);
/// use finstack_quant_scenarios::{OperationSpec,ScenarioSpec};
/// let scenario = ScenarioSpec {
///     id:"down".into(), name:None, description:None, priority:0, resolution_mode:Default::default(),
///     operations:vec![OperationSpec::EquityPricePct {ids:vec!["ABC".into()], pct:-10.}],
/// };
/// use finstack_quant_portfolio::scenarios::scenario_pnl;
/// let batch = scenario_pnl(&portfolio,&[scenario],&market,&FinstackConfig::default())?;
/// assert_eq!(batch[0].pnl.total.amount(),-20.);
/// assert_eq!(batch[0].pnl.by_position["lot"].amount(),-20.);
/// # Ok(())
/// # }
/// ```
pub fn scenario_pnl(
    portfolio: &Portfolio,
    scenarios: &[ScenarioSpec],
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
) -> Result<Vec<ScenarioPnlBatchItem>> {
    if scenarios.is_empty() {
        return Ok(Vec::new());
    }

    let options = crate::valuation::PortfolioValuationOptions {
        strict_risk: true,
        metrics: crate::valuation::RequestedMetrics::Only(Vec::new()),
    };
    let base = crate::valuation::value_portfolio(portfolio, market, config, &options)?;
    let profile = crate::evaluation::EvaluationProfile::from_options(&options);
    let mut results = Vec::with_capacity(scenarios.len());
    let recalibration_provider: Arc<dyn RecalibrationProvider> =
        Arc::new(CachedRecalibrationProvider::default());

    for wave in scenarios.chunks(SCENARIO_BATCH_MAX_ACTIVE_STATES) {
        let mut applied = Vec::with_capacity(wave.len());
        let mut application_error = None;
        for scenario in wave {
            match apply_scenario(
                portfolio,
                scenario,
                market,
                config,
                Some(Arc::clone(&recalibration_provider)),
            ) {
                Ok(state) => applied.push(((scenario.id.clone(), scenario.name.clone()), state)),
                Err(error) => {
                    application_error = Some(error);
                    break;
                }
            }
        }

        let mut plan = crate::evaluation::PortfolioEvaluationPlan::new(config);
        let shared_portfolio = plan.register_portfolio(Cow::Borrowed(portfolio));
        let mut jobs = Vec::with_capacity(applied.len());
        for (
            scenario_key,
            AppliedScenarioState {
                portfolio: stressed_portfolio,
                market: stressed_market,
                as_of,
                report,
            },
        ) in applied
        {
            let invalidation = selective_invalidation(
                stressed_portfolio.as_ref(),
                &report.changes,
                market,
                &stressed_market,
            );
            let market_state = plan.register_market(Cow::Owned(stressed_market), as_of);
            let portfolio_state = match stressed_portfolio {
                Cow::Borrowed(_) => shared_portfolio,
                Cow::Owned(portfolio) => plan.register_portfolio(Cow::Owned(portfolio)),
            };
            let evaluation = if let Some(invalidation) = invalidation {
                plan.register_selective_evaluation(
                    market_state,
                    portfolio_state,
                    profile.clone(),
                    &base,
                    invalidation,
                )?
            } else {
                plan.register_evaluation(
                    market_state,
                    portfolio_state,
                    profile.clone(),
                    crate::evaluation::PositionExecution::Auto,
                )?
            };
            jobs.push((scenario_key, report, evaluation));
        }

        let outcome = plan.execute();
        for ((scenario_id, scenario_name), report, evaluation) in jobs {
            let stressed = outcome.get(evaluation)?;
            results.push(ScenarioPnlBatchItem {
                scenario_id,
                scenario_name,
                pnl: diff_valuations(&base, stressed)?,
                report,
            });
        }
        if let Some(error) = application_error {
            return Err(error);
        }
    }

    Ok(results)
}
#[cfg(test)]
#[path = "tests/scenarios.rs"]
mod tests;
