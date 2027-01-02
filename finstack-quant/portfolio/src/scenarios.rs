//! Scenario application for portfolios.
//!
//! Applies [`ScenarioSpec`] to a cloned market context and a borrowed or
//! owned portfolio state, then optionally revalues with the stressed data.

use crate::Portfolio;
use crate::attribution::recorded_portfolio;
use crate::error::{Error, Result};
pub use crate::scenario_reconciliation::{
    ScenarioHoldingMarks, ScenarioHoldingValue, ScenarioPnlReconciliation,
};
use crate::types::PositionId;
use crate::{dependencies::MarketFactorKey, evaluation::PositionInvalidation};
use finstack_quant_core::ErrorKind;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_scenarios::{
    ApplicationReport, ExecutionContext, ScenarioChangeManifest, ScenarioEngine,
    ScenarioMarketTarget,
};
use finstack_quant_scenarios::{CurveKind, ScenarioSpec};
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};
use indexmap::IndexMap;
use std::borrow::Cow;

const SCENARIO_BATCH_MAX_ACTIVE_STATES: usize = 8;

/// Stressed portfolio valuation paired with its scenario application report.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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
    pre_shock: Option<MarketContext>,
}

fn selective_invalidation(
    portfolio: &Portfolio,
    changes: &ScenarioChangeManifest,
    opening: &MarketContext,
    market: &MarketContext,
) -> Option<PositionInvalidation> {
    if changes.as_of_changed
        || changes.all_dirty
        || portfolio.dependency_index().indexed_position_count() != portfolio.positions().len()
        || changes
            .changed_instrument_indices
            .iter()
            .any(|index| *index >= portfolio.positions().len())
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
                    CurveKind::ParCDS | CurveKind::HazardIntensity => RatesCurveKind::Credit,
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
/// * `portfolio` - Holdings already restated at their opening valuation date.
/// * `scenario` - Scenario specification describing desired transformations.
/// * `market` - Market data context subject to the scenario operations.
/// * `config` - Library configuration handed to the scenario engine.
/// * `capture_roll` - Retain the unshocked rolled market for attribution.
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
    capture_roll: bool,
) -> Result<AppliedScenarioState<'a>> {
    let mut market_copy = market.clone();
    let mut instruments = scenario.requires_instruments().then(|| {
        portfolio
            .positions()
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

    let engine = ScenarioEngine::with_config(config.clone());
    let engine = if scenario.operations.iter().any(|op| {
        matches!(op,
            finstack_quant_scenarios::OperationSpec::TimeRollForward { policy, .. } if policy.carry
        )
    }) {
        let positions = portfolio
            .positions()
            .iter()
            .map(crate::position::Position::carry_position)
            .collect::<Result<Vec<_>>>()?;
        engine.with_carry_positions(positions)
    } else {
        engine
    };
    let (report, pre_shock) = if capture_roll {
        engine.apply_for_attribution(scenario, &mut ctx, None)
    } else {
        engine
            .apply(scenario, &mut ctx)
            .map(|report| (report, None))
    }
    .map_err(|e| Error::scenario(e.kind(), e.to_string()))?;
    // Portfolio revaluation uses the default deterministic waterfall. An
    // asset-correlation scenario explicitly selects stochastic copula pricing.
    if scenario.operations.iter().any(|operation| {
        matches!(
            operation,
            finstack_quant_scenarios::OperationSpec::AssetCorrelationPts { .. }
        )
    }) {
        return Err(Error::scenario(
            ErrorKind::Validation,
            "asset correlation requires structured_credit_stochastic revaluation",
        ));
    }
    let as_of = ctx.as_of;

    let stressed = if scenario.mutates_instruments() {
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

    // Attribution prepares the market-only and contract-edited states
    // separately. Standalone and batch revaluation use the same hold here.
    let portfolio = if !capture_roll && as_of > portfolio.as_of {
        crate::attribution::simulated_portfolio(stressed, market, portfolio.as_of, as_of)?
    } else {
        stressed
    };
    Ok(AppliedScenarioState {
        portfolio,
        market: market_copy,
        as_of,
        report,
        pre_shock,
    })
}

fn replace_portfolio_instruments(
    portfolio: &mut Portfolio,
    instruments: Vec<Box<dyn Instrument>>,
) -> Result<()> {
    portfolio.replace_instruments(instruments)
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
/// # use finstack_quant_core::market_data::context::MarketContext;
/// # use finstack_quant_valuations::instruments::equity::spot::Equity;
/// # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
/// # use time::macros::date;
/// # use std::sync::Arc;
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let as_of = date!(2025-11-20);
/// let equity = Equity::new("ABC","ABC",Currency::USD, 1.0, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .position(lot).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let mut market = MarketContext::new().insert(usd)?;
/// market.insert_equity_quote("ABC", 100., Currency::USD)?;
/// use finstack_quant_scenarios::{OperationSpec,ScenarioSpec};
/// let scenario = ScenarioSpec {
///     id:"down".into(), name:None, description:None, priority:0, template_lineage:Vec::new(), resolution_mode:Default::default(),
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
    let opening = recorded_portfolio(portfolio, portfolio.as_of)?;
    let AppliedScenarioState {
        portfolio,
        market,
        as_of,
        report,
        ..
    } = apply_scenario(&opening, scenario, market, config, false)?;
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
/// The headline is the change in checked NAV. A batch carries the ordered
/// holding subtotal, its arithmetic difference from the headline, and the
/// endpoint marks in [`ScenarioPnlBatchItem::reconciliation`]. Small
/// differences can arise when Money rounds a sub-minor amount at NAV scale.
/// A standalone ladder carries only a common currency, without endpoint proof.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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

#[derive(serde::Deserialize)]
#[serde(remote = "ScenarioPnl", deny_unknown_fields)]
struct PnlFields {
    total: Money,
    #[serde(deserialize_with = "position_changes")]
    by_position: IndexMap<PositionId, Money>,
    base_value: Money,
}

fn position_changes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<IndexMap<PositionId, Money>, D::Error> {
    struct Positions;
    impl<'de> serde::de::Visitor<'de> for Positions {
        type Value = IndexMap<PositionId, Money>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("one Money change per distinct portfolio position")
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut changes = IndexMap::new();
            while let Some((id, value)) = map.next_entry::<PositionId, Money>()? {
                if changes.insert(id, value).is_some() {
                    return Err(serde::de::Error::custom("scenario P&L repeats a position"));
                }
            }
            Ok(changes)
        }
    }
    deserializer.deserialize_map(Positions)
}

impl<'de> serde::Deserialize<'de> for ScenarioPnl {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let pnl = PnlFields::deserialize(deserializer)?;
        pnl.validate_currency().map_err(serde::de::Error::custom)?;
        Ok(pnl)
    }
}

impl ScenarioPnl {
    pub(crate) fn validate_currency(&self) -> Result<()> {
        let base = self.base_value.currency();
        if self.total.currency() != base
            || self
                .by_position
                .values()
                .any(|value| value.currency() != base)
        {
            return Err(Error::invalid_input(
                "scenario P&L currency disagrees with the base value",
            ));
        }
        Ok(())
    }

    /// Scenario P&L as a decimal share of the unstressed portfolio value
    /// (`total / base_value`; `-0.0172` is a 1.72% loss).
    ///
    /// # Errors
    ///
    /// Returns an error for inconsistent currencies or a zero base value.
    pub fn total_return(&self) -> Result<f64> {
        self.validate_currency()?;
        if self.base_value.amount_decimal().is_zero() {
            return Err(Error::invalid_input(
                "scenario total return is undefined for a zero base portfolio value",
            ));
        }
        Ok(self.total.ratio(self.base_value)?)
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
/// Returns an error for an empty batch, inconsistent signed holding evidence,
/// a different opening or horizon, a missing or repeated position, or when the matrix fails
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
    let first = &batch[0];
    for item in batch {
        item.validate()?;
        if item.pnl.base_value != first.pnl.base_value
            || !first
                .reconciliation
                .shares_opening_and_horizon(&item.reconciliation)
        {
            return Err(Error::invalid_input(
                "historical scenario P&L needs one opening portfolio, currency and horizon",
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    if position_ids.iter().any(|id| !seen.insert(id)) {
        return Err(Error::invalid_input(
            "historical scenario P&L position identifiers must be unique",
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
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioPnlBatchItem {
    /// Identifier copied from the input scenario.
    pub scenario_id: String,
    /// Display name copied from the input scenario, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_name: Option<String>,
    /// Scenario-attributable portfolio P&L.
    pub pnl: ScenarioPnl,
    /// Signed position marks supporting the reported headline and ladder.
    pub reconciliation: ScenarioPnlReconciliation,
    /// Application provenance and warnings for this scenario.
    pub report: ApplicationReport,
}

#[derive(serde::Deserialize)]
#[serde(remote = "ScenarioPnlBatchItem", deny_unknown_fields)]
struct BatchItemFields {
    scenario_id: String,
    #[serde(default)]
    scenario_name: Option<String>,
    pnl: ScenarioPnl,
    reconciliation: ScenarioPnlReconciliation,
    report: ApplicationReport,
}

impl<'de> serde::Deserialize<'de> for ScenarioPnlBatchItem {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let mut item = BatchItemFields::deserialize(deserializer)?;
        // JSON object order is not the holding axis. Restore in the explicit
        // array order, checking duplicate, extra and missing IDs in the process.
        if item.pnl.by_position.len() != item.reconciliation.holdings.len() {
            return Err(serde::de::Error::custom(
                "scenario P&L position count mismatch",
            ));
        }
        let mut changes = std::mem::take(&mut item.pnl.by_position);
        for row in &item.reconciliation.holdings {
            let (id, value) = changes.swap_remove_entry(&row.position_id).ok_or_else(|| {
                serde::de::Error::custom("scenario P&L position identity mismatch")
            })?;
            item.pnl.by_position.insert(id, value);
        }
        item.validate().map_err(serde::de::Error::custom)?;
        Ok(item)
    }
}

/// Difference two portfolio valuations into a per-position P&L ladder.
///
/// This general attribution helper includes entries present on only one
/// side. A scenario batch separately requires the exact opening inventory
/// and validates every endpoint before publishing a result.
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
#[serde(deny_unknown_fields)]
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
    use crate::attribution::{attribution_endpoint_profile, reduce_prepared, simulated_portfolio};
    use crate::evaluation::{PortfolioEvaluationPlan, PositionExecution};

    let stated = recorded_portfolio(portfolio, portfolio.as_of)?;
    let portfolio = stated.as_ref();
    let AppliedScenarioState {
        portfolio: stressed_book,
        market: stressed_market,
        as_of,
        report,
        pre_shock,
    } = apply_scenario(portfolio, scenario, market, config, true)?;
    let mut plan = PortfolioEvaluationPlan::new(config);
    let opening_portfolio = plan.register_portfolio(Cow::Borrowed(portfolio));
    let closing_portfolio = if as_of == portfolio.as_of {
        opening_portfolio
    } else {
        plan.register_portfolio(simulated_portfolio(
            Cow::Borrowed(portfolio),
            market,
            portfolio.as_of,
            as_of,
        )?)
    };
    let opening_market = plan.register_market(Cow::Borrowed(market), portfolio.as_of);
    let closing_market = plan.register_market(Cow::Borrowed(&stressed_market), as_of);
    // Simulated carry is measured on the admitted pre-shock state. Generic
    // one-day Theta has a different clock and settlement window.
    let profile = if matches!(
        method,
        finstack_quant_attribution::AttributionMethod::MetricsBased
    ) {
        let mut metrics = finstack_quant_attribution::default_attribution_metrics();
        metrics.retain(|metric| *metric != finstack_quant_valuations::metrics::MetricId::Theta);
        crate::evaluation::EvaluationProfile::strict_metrics(&metrics)
    } else {
        attribution_endpoint_profile(method)
    };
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
    let contract_job = match stressed_book {
        Cow::Borrowed(_) => None,
        Cow::Owned(edited) => {
            let edited = plan.register_portfolio(simulated_portfolio(
                Cow::Owned(edited),
                market,
                portfolio.as_of,
                as_of,
            )?);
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
        Some(pre_shock.as_ref().unwrap_or(market)),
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
/// # Reconciliation
///
/// The opening and stressed valuations must retain the full ordered holding
/// inventory. Every result checks signed native marks, endpoint FX and the
/// NAVs against the holding evidence. Each checked NAV and the subtotal use
/// the same many-term Money rule. The batch discloses the difference between
/// the change in NAV and the holding subtotal, including sub-minor rounding.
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
/// # use finstack_quant_core::market_data::context::MarketContext;
/// # use finstack_quant_valuations::instruments::equity::spot::Equity;
/// # use finstack_quant_portfolio::{Portfolio, position::{Position,PositionUnit},types::Entity};
/// # use time::macros::date;
/// # use std::sync::Arc;
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let as_of = date!(2025-11-20);
/// let equity = Equity::new("ABC","ABC",Currency::USD, 1.0, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .position(lot).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let mut market = MarketContext::new().insert(usd)?;
/// market.insert_equity_quote("ABC", 100., Currency::USD)?;
/// use finstack_quant_scenarios::{OperationSpec,ScenarioSpec};
/// let scenario = ScenarioSpec {
///     id:"down".into(), name:None, description:None, priority:0, template_lineage:Vec::new(), resolution_mode:Default::default(),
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
    scenario_pnl_batch(portfolio, scenarios, market, config, |spec| {
        Ok(Cow::Borrowed(spec))
    })
}

/// Evaluate an ordered scenario array using the same valuation and error order
/// as [`scenario_pnl`]. Only the bounded JSON container is checked up front.
/// Each item must decode to a validated [`ScenarioSpec`] before application.
///
/// # Arguments
///
/// * `portfolio` - Opening holdings and valuation date for the shared base leg.
/// * `json` - JSON array of scenario specifications in execution order. An
///   empty array returns no results without valuing the portfolio.
/// * `market` - Unshocked market used for the base and each independent stress.
/// * `config` - Rounding and convention policy shared by both legs.
///
/// # Errors
///
/// Rejects malformed JSON, duplicate keys and oversized requests. A base
/// valuation failure precedes scenario errors. After the base valuation,
/// the first invalid scenario or stressed valuation in input order wins.
pub fn scenario_pnl_from_json(
    portfolio: &Portfolio,
    json: &str,
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
) -> Result<Vec<ScenarioPnlBatchItem>> {
    use finstack_quant_core::contract::{ContractError, LoadLimits, parse_json_value};
    use serde::Deserialize;
    let limits = LoadLimits::default();
    let document = parse_json_value(json.as_bytes(), &limits).map_err(|error| match error {
        ContractError::LimitExceeded { what, found, limit } => {
            Error::contract_limit_exceeded(what, found, limit)
        }
        other => Error::invalid_input(format!("scenarios: {other}")),
    })?;
    let scenarios = document
        .as_array()
        .ok_or_else(|| Error::invalid_input("scenarios must be an array"))?;
    if scenarios.len() > limits.max_artifacts {
        return Err(Error::contract_limit_exceeded(
            "scenarios",
            scenarios.len(),
            limits.max_artifacts,
        ));
    }
    scenario_pnl_batch(portfolio, scenarios, market, config, |entry| {
        ScenarioSpec::deserialize(entry)
            .map(Cow::Owned)
            .map_err(|error| Error::invalid_input(format!("scenarios: {error}")))
    })
}

fn scenario_pnl_batch<'a, T>(
    portfolio: &Portfolio,
    scenarios: &'a [T],
    market: &MarketContext,
    config: &finstack_quant_core::config::FinstackConfig,
    load: impl Fn(&'a T) -> Result<Cow<'a, ScenarioSpec>>,
) -> Result<Vec<ScenarioPnlBatchItem>> {
    if scenarios.is_empty() {
        return Ok(Vec::new());
    }

    let options = crate::valuation::PortfolioValuationOptions {
        strict_risk: true,
        metrics: crate::valuation::RequestedMetrics::Only(Vec::new()),
    };
    // Dated records belong to the opening state shared by every wave.
    // Prepare them only once, before the base leg and scenario dispatch.
    let opening = recorded_portfolio(portfolio, portfolio.as_of)?;
    let portfolio = opening.as_ref();
    let base = crate::valuation::value_portfolio(portfolio, market, config, &options)?;
    let profile = crate::evaluation::EvaluationProfile::from_options(&options);
    let mut results = Vec::with_capacity(scenarios.len());

    for wave in scenarios.chunks(SCENARIO_BATCH_MAX_ACTIVE_STATES) {
        let mut applied = Vec::with_capacity(wave.len());
        let mut application_error = None;
        for entry in wave {
            let outcome = load(entry).and_then(|scenario| {
                let state = apply_scenario(portfolio, &scenario, market, config, false)?;
                Ok(((scenario.id.clone(), scenario.name.clone()), state))
            });
            match outcome {
                Ok(item) => applied.push(item),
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
                ..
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
            let pnl = diff_valuations(&base, stressed)?;
            let reconciliation =
                ScenarioPnlReconciliation::capture(portfolio, &base, stressed, &pnl)?;
            let item = ScenarioPnlBatchItem {
                scenario_id,
                scenario_name,
                pnl,
                reconciliation,
                report,
            };
            item.validate()?;
            results.push(item);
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
