//! Portfolio-level P&L attribution aggregation, reconciliation, and reporting.

use crate::Portfolio;
use crate::error::{Error, Result};
use crate::evaluation::try_map_positions;
use crate::evaluation::{EvaluationProfile, PortfolioEvaluationPlan, PositionExecution};
use crate::types::PositionId;
use crate::valuation::{
    PortfolioValuation, PortfolioValuationOptions, PositionValue, RequestedMetrics,
};
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, PnlAttribution, PnlBucket, PnlBucketShare,
    default_attribution_metrics, translate_to_target_currency,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

/// Portfolio-level P&L attribution result.
///
/// Aggregates P&L attribution across all positions with currency conversion
/// to portfolio base currency.
///
/// # FX Translation Effects
///
/// For positions denominated in currencies other than the portfolio's base currency,
/// the attribution includes FX translation effects. The `total_pnl` field represents
/// the **all-in P&L** including both:
///
/// 1. **Instrument-level P&L** converted to base currency at T₁ FX rates
/// 2. **FX translation P&L** from the revaluation of opening principal
///
/// The decomposition is:
///
/// ```text
/// total_pnl = sum(factor_pnl_at_T1_FX) + fx_translation_pnl + residual
/// ```
///
/// Where each factor bucket (carry, rates, credit, vol, etc.) is converted to
/// base currency using the T₁ FX rate. This means the implicit FX translation
/// of the P&L *flow* (i.e., `PnL_native × (FX_T1 - FX_T0)`) is absorbed into
/// each factor bucket rather than isolated in `fx_translation_pnl`.
///
/// `fx_translation_pnl` captures **only** the revaluation of the opening
/// principal:
///
/// ```text
/// fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
/// ```
///
/// This convention is consistent with systems that convert factor P&L at
/// closing rates and report principal revaluation separately.
///
/// # Note on by_position Attribution
///
/// The `by_position` map contains instrument-currency attribution before FX
/// translation effects are applied. To reconcile with `total_pnl`, apply the
/// FX rates and add the principal revaluation effect.
///
/// # Conventions
///
/// The portfolio-level aggregates are reported in portfolio base currency,
/// while `by_position` remains in each instrument's native currency so callers
/// can inspect raw instrument attribution before FX translation.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioAttribution {
    /// Total portfolio P&L in base currency.
    ///
    /// This is the **all-in P&L** that includes:
    /// - All factor attributions converted to base currency at T₁ rates
    /// - FX translation effects from opening principal revaluation
    ///
    /// Note: This differs from a simple sum of factor attributions because
    /// cross-currency positions include FX translation P&L on the principal.
    pub total_pnl: Money,

    /// Carry P&L (theta + accruals) in base currency.
    pub carry: Money,

    /// Interest rate curves P&L in base currency.
    pub rates_curves_pnl: Money,

    /// Credit hazard curves P&L in base currency.
    pub credit_curves_pnl: Money,

    /// Inflation curves P&L in base currency.
    pub inflation_curves_pnl: Money,

    /// Base correlation curves P&L in base currency.
    pub correlations_pnl: Money,

    /// FX rate changes P&L in base currency.
    ///
    /// This captures FX exposure within instruments (e.g., cross-currency swaps),
    /// not the translation effect from converting instrument P&L to base currency.
    pub fx_pnl: Money,

    /// FX translation P&L from revaluing opening principal to base currency.
    ///
    /// For cross-currency positions, this captures the effect of FX rate changes
    /// on the T₀ position value:
    ///
    /// ```text
    /// fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
    /// ```
    ///
    /// Note: The implicit FX translation of each factor's P&L flow
    /// (converting native-currency factor P&L at T₁ FX rather than T₀ FX) is
    /// absorbed into the respective factor buckets (carry, rates, etc.) and is
    /// **not** included here.
    ///
    /// This is separate from `fx_pnl` which captures FX exposure within instruments.
    pub fx_translation_pnl: Money,

    /// Cross-factor interaction P&L in base currency.
    ///
    /// Aggregated from each position's native-currency `cross_factor_pnl`
    /// after conversion to portfolio base currency.
    pub cross_factor_pnl: Money,

    /// Implied volatility changes P&L in base currency.
    pub vol_pnl: Money,

    /// Model parameters P&L in base currency.
    pub model_params_pnl: Money,

    /// Market scalars P&L in base currency.
    pub market_scalars_pnl: Money,

    /// Residual P&L (unexplained) in base currency.
    pub residual: Money,

    /// Attribution by position in instrument-native currency.
    ///
    /// Note: These values are in each instrument's native currency and do not
    /// include FX translation effects. Use the portfolio-level aggregates for
    /// base-currency totals.
    pub by_position: IndexMap<PositionId, PnlAttribution>,

    /// True if any constituent position's attribution was flagged invalid
    /// (for example, a non-finite factor sensitivity — see
    /// [`PnlAttribution::result_invalid`]). When `true`, the portfolio
    /// aggregates and [`PortfolioAttribution::reconciliation_check`] are not
    /// trustworthy and must not be relied on for reporting.
    ///
    pub result_invalid: bool,

    /// FX policy applied translating positions into the base currency
    /// (factors at T1 FX, opening principal's FX move in
    /// `fx_translation_pnl`). `None` when every position is in the base
    /// currency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_policy: Option<finstack_quant_core::money::fx::FxPolicyMeta>,

    /// Diagnostic notes merged from the position attributions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Report from reconciling an attribution's effect buckets against its total.
///
/// Returned by [`PortfolioAttribution::reconciliation_check`] (factor P&L
/// buckets plus FX translation against `total_pnl`) and by
/// [`crate::fi_attribution::FiAttributionResult::reconciliation_check`] (the
/// five Campisi effect totals against the active return).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReconciliationReport {
    /// Closure error, total minus the sum of its effect buckets:
    /// `total_pnl - (factor buckets + residual + fx_translation_pnl)` for P&L
    /// attribution, `active_return - (allocation + carry + treasury + spread +
    /// selection)` for Campisi attribution. The sum includes the attribution's
    /// own unexplained `residual` (or Campisi selection) bucket, so this is not
    /// that residual: a consistent attribution closes to zero here however
    /// large its residual bucket is.
    ///
    /// `NaN` when the buckets cannot be summed (a currency mismatch or an
    /// overflowing bucket total); non-finite values travel as the string
    /// sentinels `"nan"`, `"inf"` and `"-inf"` so the report round-trips.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub closure_error: f64,
    /// Whether the reconciliation passes within tolerance.
    pub is_reconciled: bool,
    /// Tolerance used for the check.
    pub tolerance: f64,
}

impl finstack_quant_core::wire::NonFiniteFields for ReconciliationReport {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["closure_error"];
}

pub(super) struct PositionAttributionData {
    pub(super) position_id: PositionId,
    pub(super) pos_attr: PnlAttribution,
    pub(super) val_t0_native: Money,
}

impl PortfolioAttribution {
    /// The portfolio result for a base-currency aggregate of its positions.
    pub(super) fn from_aggregate(
        aggregate: PnlAttribution,
        by_position: IndexMap<PositionId, PnlAttribution>,
    ) -> Self {
        Self {
            total_pnl: aggregate.total_pnl,
            carry: aggregate.carry,
            rates_curves_pnl: aggregate.rates_curves_pnl,
            credit_curves_pnl: aggregate.credit_curves_pnl,
            inflation_curves_pnl: aggregate.inflation_curves_pnl,
            correlations_pnl: aggregate.correlations_pnl,
            fx_pnl: aggregate.fx_pnl,
            fx_translation_pnl: aggregate.fx_translation_pnl,
            cross_factor_pnl: aggregate.cross_factor_pnl,
            vol_pnl: aggregate.vol_pnl,
            model_params_pnl: aggregate.model_params_pnl,
            market_scalars_pnl: aggregate.market_scalars_pnl,
            residual: aggregate.residual,
            by_position,
            result_invalid: aggregate.result_invalid,
            fx_policy: aggregate.meta.fx_policy,
            notes: aggregate.meta.notes,
        }
    }
}

pub(super) fn attribute_composite_primitives(
    target: (
        &str,
        finstack_quant_core::currency::Currency,
        Vec<finstack_quant_valuations::results::composite::PrimitiveExposure>,
    ),
    markets: (&MarketContext, &MarketContext),
    dates: (Date, Date),
    config: &FinstackConfig,
    method: &AttributionMethod,
    pre_shock: Option<&MarketContext>,
) -> Result<PnlAttribution> {
    let (instrument_id, reporting_currency, primitives) = target;
    let (market_t0, market_t1) = markets;
    let (as_of_t0, as_of_t1) = dates;
    let mut aggregate = PnlAttribution::new(
        Money::from((0_i64, reporting_currency)),
        instrument_id,
        as_of_t0,
        as_of_t1,
        method.clone(),
    );
    aggregate.mark_to_market_pnl = Some(Money::from((0_i64, reporting_currency)));
    aggregate.pv_t0 = Some(Money::from((0_i64, reporting_currency)));
    aggregate.pv_t1 = Some(Money::from((0_i64, reporting_currency)));
    aggregate.residual = Money::from((0_i64, reporting_currency));

    for exposure in primitives {
        let instrument = exposure.instrument.ok_or_else(|| {
            Error::valuation(
                instrument_id,
                finstack_quant_core::ErrorKind::Computation,
                format!(
                    "primitive path '{}' lost its embedded definition",
                    exposure.path.join("/")
                ),
            )
        })?;
        let mut primitive = finstack_quant_attribution::attribute_pnl(
            method,
            &AttributionRequest {
                strict_validation: pre_shock.is_some(),
                simulated_closing: pre_shock.is_some(),
                pre_shock,
                ..AttributionRequest::new(
                    &instrument,
                    market_t0,
                    market_t1,
                    as_of_t0,
                    as_of_t1,
                    config,
                )
            },
        )
        .map_err(Error::Core)?;
        primitive.scale(exposure.quantity)?;
        let value_t0 = primitive.pv_t0.ok_or_else(|| {
            Error::invalid_input(format!(
                "primitive path '{}' is priced in different currencies at its endpoints",
                exposure.path.join("/")
            ))
        })?;
        translate_to_target_currency(
            &mut primitive,
            value_t0,
            reporting_currency,
            market_t0,
            market_t1,
            as_of_t0,
            as_of_t1,
        )?;
        // `accumulate` sums amounts only; the composite records the FX
        // policy its translated legs applied.
        if aggregate.meta.fx_policy.is_none() {
            aggregate.meta.fx_policy = primitive.meta.fx_policy.clone();
        }
        aggregate.accumulate(primitive)?;
    }

    aggregate.meta.notes.push(
        "Composite attribution is the reporting-currency sum of frozen primitive paths; detailed leaf reports remain available through primitive decomposition"
            .to_string(),
    );
    aggregate.compute_residual().map_err(Error::Core)?;
    Ok(aggregate)
}

/// Exact canonical evaluation profile required by an attribution method.
///
/// `MetricsBased` needs a cross-instrument menu of sensitivities, so each
/// position requests the part its own instrument type supports. Every other
/// method reprices directly and needs PV alone.
pub(crate) fn attribution_endpoint_profile(method: &AttributionMethod) -> EvaluationProfile {
    if matches!(method, AttributionMethod::MetricsBased) {
        EvaluationProfile::strict_attribution_metrics(&default_attribution_metrics())
    } else {
        EvaluationProfile::from_options(&PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(Vec::new()),
        })
    }
}

/// Prepare the exact ordinary endpoint values consumed by repricing methods.
///
/// Contracts with a dated record are restated at each endpoint.
///
/// Both endpoints enter through the canonical portfolio executor once. The
/// attribution methods then perform only their financially distinct carry,
/// factor-restoration, and sensitivity repricings.
pub(super) fn prepare_endpoints(
    portfolio: &Portfolio,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    config: &FinstackConfig,
    method: &AttributionMethod,
) -> Result<(PortfolioValuation, PortfolioValuation)> {
    let profile = attribution_endpoint_profile(method);
    let mut plan = PortfolioEvaluationPlan::new(config);
    let portfolio_t0 = plan.register_portfolio(recorded_portfolio(portfolio, as_of_t0)?);
    let portfolio_t1 = plan.register_portfolio(recorded_portfolio(portfolio, as_of_t1)?);
    let market_t0_state = plan.register_market(std::borrow::Cow::Borrowed(market_t0), as_of_t0);
    let market_t1_state = plan.register_market(std::borrow::Cow::Borrowed(market_t1), as_of_t1);
    let t0_job = plan.register_evaluation(
        market_t0_state,
        portfolio_t0,
        profile.clone(),
        PositionExecution::Auto,
    )?;
    let t1_job = plan.register_evaluation(
        market_t1_state,
        portfolio_t1,
        profile,
        PositionExecution::Auto,
    )?;
    let mut outcome = plan.execute();
    let prepared_t0 = outcome
        .take_valuation(t0_job)
        .map_err(|error| attribution_endpoint_error(error, "T0"))?;
    let prepared_t1 = outcome
        .take_valuation(t1_job)
        .map_err(|error| attribution_endpoint_error(error, "T1"))?;
    Ok((prepared_t0, prepared_t1))
}

/// `portfolio` with every contract that carries a dated record stated at
/// `as_of`, borrowed when no position changes.
pub(crate) fn recorded_portfolio(portfolio: &Portfolio, as_of: Date) -> Result<Cow<'_, Portfolio>> {
    restate_portfolio(Cow::Borrowed(portfolio), |instrument| {
        Ok(instrument.recorded_at(as_of))
    })
}

/// Resolve observations for holdings already stated at the opening cut.
/// Live pricers use the fully shocked closing volatility surface.
pub(crate) fn simulated_portfolio<'a>(
    portfolio: Cow<'a, Portfolio>,
    opening: &MarketContext,
    start: Date,
    end: Date,
) -> Result<Cow<'a, Portfolio>> {
    use finstack_quant_valuations::instruments::HorizonHold;
    if start == end {
        return Ok(portfolio);
    }
    restate_portfolio(portfolio, |contract| {
        contract.horizon_observed_state(
            opening,
            start,
            end,
            contract.default_model(),
            HorizonHold {
                observations: true,
                volatility: false,
            },
        )
    })
}

fn restate_portfolio<'a>(
    mut portfolio: Cow<'a, Portfolio>,
    state: impl Fn(&dyn Instrument) -> finstack_quant_core::Result<Option<Box<dyn Instrument>>>,
) -> Result<Cow<'a, Portfolio>> {
    let mut recorded = Cow::Borrowed(portfolio.positions());
    for (index, position) in portfolio.positions().iter().enumerate() {
        if let Some(instrument) = state(position.instrument.as_ref())? {
            recorded.to_mut()[index].instrument = Arc::from(instrument);
        }
    }
    if let Cow::Owned(positions) = recorded {
        portfolio.to_mut().set_positions(positions)?;
    }
    Ok(portfolio)
}

/// Validate and return the unscaled valuation result prepared for a position.
pub(super) fn prepared_valuation_result<'a>(
    position: &crate::position::Position,
    position_value: &'a PositionValue,
    as_of: Date,
    endpoint: &str,
    require_complete_metrics: bool,
) -> Result<&'a finstack_quant_valuations::results::ValuationResult> {
    if position_value.position_id != position.position_id {
        return Err(Error::valuation(
            position.position_id.clone(),
            finstack_quant_core::ErrorKind::Validation,
            format!(
                "Attribution {endpoint} prepared position ID '{}' does not match '{}'",
                position_value.position_id, position.position_id
            ),
        ));
    }

    if require_complete_metrics
        && let Some(failure) = position_value
            .valuation_result
            .as_ref()
            .and_then(|result| result.metric_failure.as_ref())
    {
        return Err(Error::valuation(
            position.position_id.clone(),
            failure.cause,
            format!(
                "Attribution {endpoint} valuation is incomplete: {}",
                failure.message
            ),
        ));
    }
    if require_complete_metrics && !position_value.risk_metrics_complete {
        return Err(Error::valuation(
            position.position_id.clone(),
            finstack_quant_core::ErrorKind::Validation,
            format!(
                "Attribution {endpoint} valuation is incomplete and cannot satisfy a strict metrics-based attribution request"
            ),
        ));
    }

    let valuation_result = position_value.valuation_result.as_ref().ok_or_else(|| {
        Error::valuation(
            position.position_id.clone(),
            finstack_quant_core::ErrorKind::NotFound,
            format!("Attribution {endpoint} valuation result is missing"),
        )
    })?;

    if valuation_result.instrument_id != position.instrument.id() {
        return Err(Error::valuation(
            position.position_id.clone(),
            finstack_quant_core::ErrorKind::Validation,
            format!(
                "Attribution {endpoint} valuation instrument stamp '{}' does not match '{}'",
                valuation_result.instrument_id,
                position.instrument.id()
            ),
        ));
    }

    if valuation_result.as_of != as_of {
        return Err(Error::valuation(
            position.position_id.clone(),
            finstack_quant_core::ErrorKind::Validation,
            format!(
                "Attribution {endpoint} valuation date stamp {} does not match {as_of}",
                valuation_result.as_of
            ),
        ));
    }

    Ok(valuation_result)
}
/// Reduce exact ordinary endpoint valuations through a repricing attribution
/// method without pricing either endpoint again.
/// A scenario supplies its admitted market before shocks (the opening market
/// without a roll). Recorded attribution and replay supply no such market.
pub(crate) fn reduce_prepared(
    portfolio: &Portfolio,
    markets: (&MarketContext, &MarketContext),
    dates: (Date, Date),
    config: &FinstackConfig,
    method: &AttributionMethod,
    (prepared_t0, prepared_t1): (&PortfolioValuation, &PortfolioValuation),
    pre_shock: Option<&MarketContext>,
) -> Result<PortfolioAttribution> {
    let (market_t0, market_t1) = markets;
    let (as_of_t0, as_of_t1) = dates;
    let require_complete_metrics = matches!(method, AttributionMethod::MetricsBased);
    if prepared_t0.as_of != as_of_t0 {
        return Err(Error::invalid_input(format!(
            "prepared attribution T0 portfolio valuation is stamped {} instead of {as_of_t0}",
            prepared_t0.as_of
        )));
    }
    if prepared_t1.as_of != as_of_t1 {
        return Err(Error::invalid_input(format!(
            "prepared attribution T1 portfolio valuation is stamped {} instead of {as_of_t1}",
            prepared_t1.as_of
        )));
    }

    let reduce_position =
        |position: &crate::position::Position| -> Result<PositionAttributionData> {
            let position_t0 = prepared_t0
                .get_position_value(position.position_id.as_str())
                .ok_or_else(|| {
                    Error::valuation(
                        position.position_id.clone(),
                        finstack_quant_core::ErrorKind::NotFound,
                        "Attribution T0 prepared position valuation is missing",
                    )
                })?;
            let position_t1 = prepared_t1
                .get_position_value(position.position_id.as_str())
                .ok_or_else(|| {
                    Error::valuation(
                        position.position_id.clone(),
                        finstack_quant_core::ErrorKind::NotFound,
                        "Attribution T1 prepared position valuation is missing",
                    )
                })?;
            let val_t0 = prepared_valuation_result(
                position,
                position_t0,
                as_of_t0,
                "T0",
                require_complete_metrics,
            )?;
            let val_t1 = prepared_valuation_result(
                position,
                position_t1,
                as_of_t1,
                "T1",
                require_complete_metrics,
            )?;
            let attribution_failed = |error: finstack_quant_core::Error| Error::ValuationError {
                position_id: position.position_id.clone(),
                message: format!("Attribution failed: {error}"),
                kind: error.kind(),
            };
            let mut pos_attr = if let Some((reporting_currency, primitives)) = position
                .instrument
                .composite_primitives()
                .map_err(Error::Core)?
            {
                let mut composite = attribute_composite_primitives(
                    (position.instrument.id(), reporting_currency, primitives),
                    (market_t0, market_t1),
                    (as_of_t0, as_of_t1),
                    config,
                    method,
                    pre_shock,
                )?;
                if pre_shock.is_some() {
                    // Leaf reduction clears leaf-specific provenance. Retain
                    // the prepared parent request, including bump policy.
                    let model = position.instrument.default_model();
                    let stamp = |value: &finstack_quant_valuations::results::ValuationResult| {
                        value.provenance.as_ref()
                            .filter(|proof| proof.requested_as_of == value.as_of && proof.model == model)
                            .cloned()
                            .map(Box::new)
                            .ok_or_else(|| Error::valuation(
                                position.position_id.clone(),
                                finstack_quant_core::ErrorKind::Validation,
                                format!("missing or inconsistent composite endpoint provenance at {}", value.as_of),
                            ))
                    };
                    composite.meta.opening_provenance = Some(stamp(val_t0)?);
                    composite.meta.closing_provenance = Some(stamp(val_t1)?);
                }
                composite
            } else {
                finstack_quant_attribution::attribute_pnl(
                    method,
                    &AttributionRequest {
                        strict_validation: pre_shock.is_some(),
                        prepared_endpoints: Some((val_t0.value, val_t1.value)),
                        prepared_measures: Some((val_t0, val_t1)),
                        simulated_closing: pre_shock.is_some(),
                        pre_shock,
                        ..AttributionRequest::new(
                            &position.instrument,
                            market_t0,
                            market_t1,
                            as_of_t0,
                            as_of_t1,
                            config,
                        )
                    },
                )
                .map_err(attribution_failed)?
            };

            pos_attr
                .scale(position.scale_factor())
                .map_err(|error| Error::ValuationError {
                    position_id: position.position_id.clone(),
                    message: format!("Attribution scaling failed: {error}"),
                    kind: error.kind(),
                })?;
            Ok(PositionAttributionData {
                position_id: position.position_id.clone(),
                pos_attr,
                val_t0_native: position_t0.value_native,
            })
        };

    let position_data = try_map_positions(portfolio.positions(), reduce_position)?;

    aggregate_position_attributions(
        portfolio,
        method,
        market_t0,
        market_t1,
        as_of_t0,
        as_of_t1,
        position_data,
    )
}

/// Aggregate ordered, native-currency position attributions into the
/// portfolio base currency and apply opening-principal FX translation.
pub(super) fn aggregate_position_attributions(
    portfolio: &Portfolio,
    method: &AttributionMethod,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    position_data: Vec<PositionAttributionData>,
) -> Result<PortfolioAttribution> {
    let mut aggregate = PnlAttribution::new(
        Money::from((0_i64, portfolio.base_currency)),
        portfolio.id.as_str(),
        as_of_t0,
        as_of_t1,
        method.clone(),
    );
    let mut by_position: IndexMap<PositionId, PnlAttribution> =
        IndexMap::with_capacity(position_data.len());

    for PositionAttributionData {
        position_id,
        pos_attr,
        val_t0_native,
    } in position_data
    {
        // Factors at T1 FX; the opening principal's FX move lands in
        // fx_translation_pnl. A base-currency position is unchanged.
        let mut in_base = pos_attr.clone();
        translate_to_target_currency(
            &mut in_base,
            val_t0_native,
            portfolio.base_currency,
            market_t0,
            market_t1,
            as_of_t0,
            as_of_t1,
        )?;
        // `accumulate` sums amounts only; record the FX policy the
        // translated positions applied.
        if aggregate.meta.fx_policy.is_none() {
            aggregate.meta.fx_policy = in_base.meta.fx_policy.clone();
        }
        aggregate.accumulate(in_base)?;
        by_position.insert(position_id, pos_attr);
    }

    Ok(PortfolioAttribution::from_aggregate(aggregate, by_position))
}

pub(super) fn attribution_endpoint_error(error: Error, endpoint: &str) -> Error {
    match error {
        Error::ValuationError {
            position_id,
            message,
            kind,
        } => Error::valuation(
            position_id,
            kind,
            format!("Attribution {endpoint} valuation failed: {message}"),
        ),
        other => other,
    }
}

/// Perform P&L attribution for an entire portfolio.
///
/// Attributes each position's P&L and aggregates to portfolio base currency.
/// Each position is attributed using the specified method (Parallel, Waterfall,
/// or MetricsBased), and the results are converted to the portfolio's base
/// currency with explicit FX translation P&L tracking.
///
/// # Arguments
///
/// * `portfolio` - Portfolio to attribute
/// * `market_t0` - Market context at T₀
/// * `market_t1` - Market context at T₁
/// * `as_of_t0` - Valuation date at T₀ (typically yesterday for day-over-day)
/// * `as_of_t1` - Valuation date at T₁ (typically today for day-over-day)
/// * `config` - Finstack configuration
/// * `method` - Attribution methodology (Parallel, Waterfall, or MetricsBased)
///
/// # Returns
///
/// Portfolio-level attribution with per-position breakdown.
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
/// let equity = Equity::new("ABC","ABC",Currency::USD, 1.0, "USD").with_spot_id("ABC");
/// let lot = Position::new("lot","fund","ABC",Arc::new(equity),2.,PositionUnit::Units)?;
/// let portfolio = Portfolio::builder("desk").as_of(as_of)
///     .base_currency(Currency::USD).entity(Entity::new("fund"))
///     .position(lot).build()?;
/// # let usd = finstack_quant_core::market_data::term_structures::DiscountCurve::flat(
/// #     "USD", as_of, 0.03, finstack_quant_core::dates::DayCount::Act365F)?;
/// let market = MarketContext::new().insert(usd)?.insert_price("ABC",MarketScalar::unitless(100.)?);
/// use finstack_quant_portfolio::attribution::attribute_portfolio_pnl;
/// use finstack_quant_attribution::AttributionMethod;
/// let close = market.clone().insert_price("ABC",MarketScalar::unitless(105.)?);
/// let attribution = attribute_portfolio_pnl(&portfolio,&market,&close,as_of,date!(2025-11-21),
///     &FinstackConfig::default(),AttributionMethod::Parallel)?;
/// assert_eq!(attribution.total_pnl.amount(),10.);
/// assert_eq!(attribution.by_position["lot"].market_scalars_pnl.amount(),10.);
/// assert_eq!(attribution.carry.amount(),0.);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - Parametric risk-reporting background: `docs/REFERENCES.md#jpmorgan1996RiskMetrics`
///
///
/// # Errors
///
/// Propagates per-position valuation and attribution errors. For a position
/// outside the base currency, both market contexts must provide an FX matrix
/// and a conversion rate to the base currency at their respective as-of dates;
/// otherwise the call returns missing-market-data or FX-conversion errors.
pub fn attribute_portfolio_pnl(
    portfolio: &Portfolio,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    config: &FinstackConfig,
    method: AttributionMethod,
) -> Result<PortfolioAttribution> {
    let (prepared_t0, prepared_t1) = prepare_endpoints(
        portfolio, market_t0, market_t1, as_of_t0, as_of_t1, config, &method,
    )?;
    reduce_prepared(
        portfolio,
        (market_t0, market_t1),
        (as_of_t0, as_of_t1),
        config,
        &method,
        (&prepared_t0, &prepared_t1),
        None,
    )
}

fn bucket_display_label(bucket: PnlBucket) -> &'static str {
    match bucket {
        PnlBucket::Carry => "Carry",
        PnlBucket::RatesCurvesPnl => "Rates Curves",
        PnlBucket::CreditCurvesPnl => "Credit Curves",
        PnlBucket::InflationCurvesPnl => "Inflation",
        PnlBucket::CorrelationsPnl => "Correlations",
        PnlBucket::FxPnl => "FX",
        PnlBucket::FxTranslationPnl => "FX Translation",
        PnlBucket::CrossFactorPnl => "Cross Factor",
        PnlBucket::VolPnl => "Vol",
        PnlBucket::ModelParamsPnl => "Model Params",
        PnlBucket::MarketScalarsPnl => "Market Scalars",
        PnlBucket::Residual => "Residual",
    }
}

impl PortfolioAttribution {
    /// All twelve base-currency P&L buckets in struct field order.
    fn buckets(&self) -> [(PnlBucket, Money); 12] {
        [
            (PnlBucket::Carry, self.carry),
            (PnlBucket::RatesCurvesPnl, self.rates_curves_pnl),
            (PnlBucket::CreditCurvesPnl, self.credit_curves_pnl),
            (PnlBucket::InflationCurvesPnl, self.inflation_curves_pnl),
            (PnlBucket::CorrelationsPnl, self.correlations_pnl),
            (PnlBucket::FxPnl, self.fx_pnl),
            (PnlBucket::FxTranslationPnl, self.fx_translation_pnl),
            (PnlBucket::CrossFactorPnl, self.cross_factor_pnl),
            (PnlBucket::VolPnl, self.vol_pnl),
            (PnlBucket::ModelParamsPnl, self.model_params_pnl),
            (PnlBucket::MarketScalarsPnl, self.market_scalars_pnl),
            (PnlBucket::Residual, self.residual),
        ]
    }

    /// Only exact monetary zero precludes a proportional allocation.
    fn total_is_zero(&self) -> bool {
        self.total_pnl.amount_decimal().is_zero()
    }

    /// Generate explanation tree for portfolio attribution.
    ///
    /// Each bucket line shows its amount and its share of `total_pnl`; the
    /// share prints as `0.0%` when `total_pnl` is exactly zero under the
    /// same rule as [`Self::pct_of_total_by_bucket`], which returns `None`
    /// shares there.
    pub fn explain(&self) -> String {
        let shares = self.pct_of_total_by_bucket();
        let last = shares.len().saturating_sub(1);
        let mut lines = Vec::with_capacity(shares.len() + 1);
        lines.push(format!("Portfolio P&L: {}", self.total_pnl));
        for (index, share) in shares.into_iter().enumerate() {
            let branch = if index == last { "└─" } else { "├─" };
            let label = bucket_display_label(share.field);
            let pct = share.pct_of_total.unwrap_or(0.0);
            lines.push(format!("  {branch} {label}: {} ({pct:.1}%)", share.amount));
        }
        lines.join("\n")
    }

    /// Every base-currency money bucket with its share of total P&L, in the
    /// struct's field order.
    ///
    /// Lists the eleven factor buckets and `residual`, the same twelve
    /// amounts [`Self::reconciliation_check`] adds up, so a report reads the
    /// buckets from Rust instead of naming them and a bucket added to this
    /// struct cannot silently go missing. `total_pnl` is the headline value,
    /// not a bucket; `by_position` holds native-currency detail and is not
    /// listed. Each share is `amount / total_pnl * 100`.
    ///
    /// # Returns
    ///
    /// Twelve [`PnlBucketShare`] records whose `field` is this struct's wire
    /// field name; `pct_of_total` is `None` on every record when `total_pnl`
    /// is exactly zero.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_attribution::PnlBucket;
    /// use finstack_quant_core::{currency::Currency, money::Money};
    /// use finstack_quant_portfolio::attribution::PortfolioAttribution;
    /// use indexmap::IndexMap;
    ///
    /// let usd = |amount: i64| Money::from((amount, Currency::USD));
    /// let attribution = PortfolioAttribution {
    ///     total_pnl: usd(200),
    ///     carry: usd(50),
    ///     rates_curves_pnl: usd(150),
    ///     credit_curves_pnl: usd(0),
    ///     inflation_curves_pnl: usd(0),
    ///     correlations_pnl: usd(0),
    ///     fx_pnl: usd(0),
    ///     fx_translation_pnl: usd(0),
    ///     cross_factor_pnl: usd(0),
    ///     vol_pnl: usd(0),
    ///     model_params_pnl: usd(0),
    ///     market_scalars_pnl: usd(0),
    ///     residual: usd(0),
    ///     by_position: IndexMap::new(),
    ///     result_invalid: false,
    ///     fx_policy: None,
    ///     notes: Vec::new(),
    /// };
    /// let buckets = attribution.pct_of_total_by_bucket();
    /// assert_eq!(buckets[0].field, PnlBucket::Carry);
    /// assert_eq!(buckets[0].pct_of_total, Some(25.0));
    /// ```
    #[must_use]
    pub fn pct_of_total_by_bucket(&self) -> Vec<PnlBucketShare> {
        self.buckets()
            .into_iter()
            .map(|(field, amount)| PnlBucketShare {
                field,
                amount,
                pct_of_total: self.pct_of_total(amount.amount()),
            })
            .collect()
    }

    /// Signed share of `total_pnl` represented by `amount`, in percentage points (`amount / total_pnl * 100`).
    ///
    /// Returns `None` for an exact zero total or an unrepresentable ratio.
    ///
    /// # Arguments
    ///
    /// * `amount` - Signed P&L amount in the base currency of [`Self::total_pnl`].
    #[must_use]
    pub fn pct_of_total(&self, amount: f64) -> Option<f64> {
        (!self.total_is_zero())
            .then(|| amount / self.total_pnl.amount() * 100.0)
            .filter(|pct| pct.is_finite())
    }

    /// Share of `total_pnl` accounted for by the sum of all twelve buckets, in percentage points.
    ///
    /// Sums the same eleven factor buckets and `residual` reconciled by
    /// [`Self::reconciliation_check`] in exact checked [`Money`] arithmetic,
    /// returning `None` when [`Self::result_invalid`] is set, `total_pnl` is
    /// exactly zero, any bucket currency disagrees with `total_pnl`, or
    /// the bucket sum overflows `Decimal`.
    #[must_use]
    pub fn explained_pct_of_total(&self) -> Option<f64> {
        if self.result_invalid || self.total_is_zero() {
            return None;
        }
        let explained = self.sum_buckets()?;
        Some(explained.amount() / self.total_pnl.amount() * 100.0)
    }

    fn sum_buckets(&self) -> Option<Money> {
        Money::zero(self.total_pnl.currency())
            .checked_sum(self.buckets().into_iter().map(|(_, amount)| amount))
            .ok()
    }

    fn closure_money(&self) -> finstack_quant_core::Result<Money> {
        self.total_pnl.checked_sum(
            self.buckets().into_iter().map(|(_, amount)| {
                Money::from_decimal(-amount.amount_decimal(), amount.currency())
            }),
        )
    }

    /// Check that the sum of all factor P&L buckets plus FX translation
    /// reconciles against `total_pnl` within the given tolerance.
    ///
    /// This computes `total_pnl - sum(buckets)` in exact checked [`Money`]
    /// arithmetic across all twelve buckets and `total_pnl`. If any bucket's
    /// currency disagrees with `total_pnl` or the exact difference overflows
    /// `Decimal`, `closure_error` is `f64::NAN` and `is_reconciled` is `false`.
    /// Non-finite or negative `tolerance` values are rejected with
    /// `is_reconciled = false`.
    ///
    /// If [`PortfolioAttribution::result_invalid`] is set, `is_reconciled` is
    /// forced to `false` regardless of the numeric residual: an aggregate built
    /// from a corrupted constituent must never be reported as reconciled.
    ///
    /// # Arguments
    ///
    /// * `tolerance` - Finite, non-negative absolute tolerance in base-currency
    ///   units (e.g. `0.01` for one-cent precision). Non-finite or negative
    ///   values yield `is_reconciled = false`.
    pub fn reconciliation_check(&self, tolerance: f64) -> ReconciliationReport {
        let valid_tolerance = tolerance.is_finite() && tolerance >= 0.0;
        let (closure_error, within_tolerance) = match self.closure_money() {
            Ok(diff) => {
                let err_f64 = diff.amount();
                let within = valid_tolerance
                    && match finstack_quant_core::decimal::f64_to_decimal(tolerance) {
                        Ok(tol) => diff.amount_decimal().abs() <= tol,
                        Err(_) => err_f64.abs() <= tolerance,
                    };
                (err_f64, within)
            }
            Err(_) => (f64::NAN, false),
        };
        // A portfolio aggregated from an invalid constituent cannot be trusted
        // to reconcile, even if the (equally corrupted) buckets happen to net
        // to within tolerance — never report `is_reconciled` in that case.
        let is_reconciled = !self.result_invalid && within_tolerance;

        ReconciliationReport {
            closure_error,
            is_reconciled,
            tolerance,
        }
    }
}
