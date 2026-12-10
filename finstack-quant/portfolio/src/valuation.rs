//! Portfolio valuation and aggregation.

use crate::Portfolio;
use crate::Result;
use crate::types::{EntityId, PositionId};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxConversionPolicy;
use finstack_quant_valuations::metrics::{MetricAggregation, MetricId};
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Result of valuing a single position.
///
/// Holds both native-currency and base-currency valuations along with
/// the underlying [`ValuationResult`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PositionValue {
    /// Position identifier
    pub position_id: PositionId,

    /// Entity that owns this position
    pub entity_id: EntityId,

    /// Value in the instrument's native currency
    pub value_native: Money,

    /// Value converted to portfolio base currency
    pub value_base: Money,

    /// Spot FX rate applied to collapse [`value_native`](Self::value_native)
    /// into [`value_base`](Self::value_base): units of the portfolio base
    /// currency per one unit of the native currency, observed at the
    /// valuation date, so `value_native × fx_rate = value_base` (up to the
    /// base currency's `Money` rounding).
    ///
    /// Absent when the native currency is the base currency (no FX lookup is
    /// made).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_rate: Option<f64>,

    /// Whether [`fx_rate`](Self::fx_rate) was built by triangulating through
    /// the FX matrix's pivot currency (`true`) or read from a direct or
    /// inverse quote (`false`).
    ///
    /// Absent exactly when `fx_rate` is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_triangulated: Option<bool>,

    /// Linear scaling factor to apply to summable risk measures.
    ///
    /// This mirrors the economic position size and sign used for PV scaling,
    /// but is kept separate so ratios and levels such as YTM remain unscaled
    /// at the position drill-down level. Size-linear measures, including the
    /// unqualified Greeks, are multiplied by it.
    pub metric_scale: f64,

    /// Whether every risk metric requested *of this position* was computed
    /// successfully.
    ///
    /// The requested set is the portfolio metric menu narrowed to what this
    /// position's instrument type supports, so structural narrowing does not
    /// clear this flag; the narrowed-away entries are listed on
    /// [`inapplicable_metrics`](Self::inapplicable_metrics). `false` means a
    /// supported metric failed to compute and the position fell back to
    /// PV-only.
    pub risk_metrics_complete: bool,

    /// Original metrics failure message when the valuation fell back to PV-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_error: Option<String>,

    /// Metrics on the portfolio menu that this position's instrument type has
    /// no calculator for, and which were therefore never requested of it.
    ///
    /// A portfolio metric list is a menu offered to a heterogeneous book (see
    /// [`RequestedMetrics`]), so this records the per-position narrowing that
    /// makes such a list usable. It is not a failure report: unlike
    /// [`PortfolioValuation::degraded_positions`] and
    /// [`PortfolioMetrics::skipped_metrics`](crate::metrics::PortfolioMetrics::skipped_metrics),
    /// nothing here could have been computed and was not. An entry means the
    /// model gives this instrument type no such exposure, so the position
    /// contributes nothing to that metric's portfolio total by construction.
    ///
    /// Listed in menu order. Empty for a position that supports the whole menu.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inapplicable_metrics: Vec<MetricId>,

    /// Aggregation basis the metric registry declares for each of this
    /// position's measures, keyed by the measure's full identifier.
    ///
    /// `native_money` and `theta_period_money` measures are amounts in the
    /// native currency and are FX-converted before summation;
    /// `factor_quantity` measures (for example `delta::AAPL` on an equity, a
    /// share count) are quantities of the named factor and are summed
    /// unconverted. A measure absent here has no declared basis: a
    /// factor-qualified Greek key (`delta::<x>`, `vega::<x>`, ...) is then left
    /// out of portfolio totals, because neither its units nor its factor are
    /// known, and any other additive measure is treated as a native-currency
    /// amount.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub metric_bases: IndexMap<MetricId, MetricAggregation>,

    /// Full valuation result with metrics (including computed risk measures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valuation_result: Option<ValuationResult>,
}

/// Complete portfolio valuation results.
///
/// Provides per-position valuations, totals by entity, and the grand total.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PortfolioValuation {
    /// Valuation date carried through from the portfolio.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub as_of: finstack_quant_core::dates::Date,

    /// Values for each position
    pub position_values: IndexMap<PositionId, PositionValue>,

    /// Total portfolio value in base currency
    pub total_base_currency: Money,

    /// Aggregated values by entity
    pub by_entity: IndexMap<EntityId, Money>,

    /// Positions whose valuation fell back to PV-only because requested risk
    /// metrics could not be computed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub degraded_positions: Vec<PositionId>,

    /// Positions whose PV did not come from the canonical pricer: pricing
    /// failed and `Instrument::value` supplied the PV (best-effort runs only).
    ///
    /// A superset of [`degraded_positions`](Self::degraded_positions): it also
    /// lists PV-only runs, where nothing risk-related is missing but the
    /// position switched pricing paths, so
    /// [`total_base_currency`](Self::total_base_currency) mixes models. Each
    /// position's [`PositionValue::risk_error`] records the canonical failure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_positions: Vec<PositionId>,

    /// FX policy applied when collapsing position values to the base currency.
    ///
    /// Base-currency rollups use an explicit spot-equivalent conversion at
    /// [`as_of`](Self::as_of) through the market FX matrix; this records the
    /// applied [`FxConversionPolicy`] so the result envelope satisfies the
    /// policy-visibility invariant (the FX strategy is stamped, not implied).
    pub fx_collapse_policy: FxConversionPolicy,

    /// Request-local compatibility stamp used only for safe selective reuse.
    ///
    /// The stamp is deliberately omitted from serialization: a deserialized
    /// valuation cannot prove that it still belongs to the same immutable
    /// portfolio state and therefore falls back to a full evaluation.
    #[serde(skip)]
    pub(crate) provenance: Option<crate::evaluation::EvaluationProvenance>,
}

impl PortfolioValuation {
    /// Look up the value for a single position by string id.
    ///
    /// The underlying `position_values` field is `IndexMap<PositionId, _>`
    /// where [`PositionId`] is a newtype around `String`. Callers that have a
    /// `&str` (e.g. from a CLI argument, a binding, or a foreign string)
    /// would otherwise have to round-trip through `PositionId::new` / a
    /// `Borrow<str>` lookup; this accessor provides the borrow-aware path
    /// directly. Internal callers (selective repricing, liquidity scoring,
    /// FX checks) all rely on it.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Identifier to query.
    pub fn get_position_value(&self, position_id: &str) -> Option<&PositionValue> {
        self.position_values.get(position_id)
    }

    /// Look up the total value for a single entity by string id.
    ///
    /// Same `&str` ergonomics rationale as [`Self::get_position_value`] —
    /// avoids a `EntityId::new` allocation at every call site. Used by
    /// margin and metric-aggregation paths that already hold borrowed entity
    /// strings.
    ///
    /// # Arguments
    ///
    /// * `entity_id` - Entity identifier to query (accepts `&str` or `&EntityId`).
    pub fn get_entity_value(&self, entity_id: &str) -> Option<&Money> {
        self.by_entity.get(entity_id)
    }
}

/// Which metric set to offer every position in the portfolio.
///
/// # A portfolio metric list is a menu
///
/// Whichever variant is used, the resulting list is a **menu**, not a request
/// made of each position individually. It is chosen once for a book whose
/// positions have different instrument types, and there is no way to say
/// "`delta` for the options, `cs01` for the credit" — so a mixed book is only
/// valuable at all if each position takes the part of the list that applies to
/// it. Each position is therefore asked for exactly the entries its own
/// instrument type has a calculator for.
///
/// Narrowing is confined to structural inapplicability, and it is reported,
/// not silent:
///
/// - The entries skipped for a position are listed on
///   [`PositionValue::inapplicable_metrics`].
/// - An identifier the standard metric registry does not know is still
///   rejected when the request is parsed, by [`Self::try_from_metric_names`],
///   so a typo fails loudly instead of narrowing away everywhere.
/// - A composite position is asked for the additive entries at least one of
///   its legs supports (see `Instrument::applicable_metrics`).
/// - A metric an instrument type *does* support but fails to compute is
///   governed by
///   [`PortfolioValuationOptions::strict_risk`](PortfolioValuationOptions::strict_risk),
///   which is unchanged: the valuation aborts, or the position degrades to
///   PV-only and is listed on [`PortfolioValuation::degraded_positions`].
///
/// Single-instrument pricing keeps the opposite contract: it rejects any
/// requested metric its instrument type has no calculator for, because there
/// the caller chose the list against that one instrument.
///
/// Deserialization resolves every listed name against the standard metric
/// registry, exactly as [`Self::try_from_metric_names`] does, so a misspelled
/// metric in serialized options fails to parse instead of becoming a custom
/// metric that no instrument computes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "mode",
    content = "metrics",
    rename_all = "snake_case",
    try_from = "RequestedMetricsWire"
)]
pub enum RequestedMetrics {
    /// Standard portfolio metric set only: PV plus `dv01`.
    ///
    /// Kept intentionally small so a plain book values with nothing narrowed
    /// away; pricer-specific metrics (`theta`, `cs01`, Greeks, bucketed
    /// ladders) are offered explicitly through
    /// [`RequestedMetrics::StandardPlus`] or [`RequestedMetrics::Only`].
    #[default]
    Standard,
    /// Standard menu plus the listed extra metrics (de-duplicated).
    StandardPlus(Vec<MetricId>),
    /// Only the listed metrics; the standard menu is not included.
    Only(Vec<MetricId>),
}

/// Which risk metrics a portfolio valuation requests of its positions; every
/// listed name must be a standard metric identifier.
#[derive(Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "mode", content = "metrics", rename_all = "snake_case")]
enum RequestedMetricsWire {
    /// Standard portfolio metric set only: PV plus `dv01`.
    ///
    /// Kept intentionally small so a plain book values with nothing narrowed
    /// away; pricer-specific metrics (`theta`, `cs01`, Greeks, bucketed
    /// ladders) are offered explicitly through
    /// [`RequestedMetrics::StandardPlus`] or [`RequestedMetrics::Only`].
    Standard,
    /// Standard menu plus the listed extra metrics (de-duplicated).
    StandardPlus(Vec<MetricId>),
    /// Only the listed metrics; the standard menu is not included.
    Only(Vec<MetricId>),
}

impl TryFrom<RequestedMetricsWire> for RequestedMetrics {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: RequestedMetricsWire) -> finstack_quant_core::Result<Self> {
        let resolve = |ids: Vec<MetricId>| {
            let names: Vec<String> = ids.iter().map(|id| id.as_str().to_owned()).collect();
            finstack_quant_valuations::pricer::STANDARD
                .metrics()
                .resolve_metric_ids(&names)
        };
        Ok(match wire {
            RequestedMetricsWire::Standard => Self::Standard,
            RequestedMetricsWire::StandardPlus(names) => Self::StandardPlus(resolve(names)?),
            RequestedMetricsWire::Only(names) => Self::Only(resolve(names)?),
        })
    }
}

impl RequestedMetrics {
    /// Strictly build a metric selection from binding-supplied metric-id
    /// strings.
    ///
    /// This is the canonical conversion behind the Python `value_portfolio`
    /// `metrics=` keyword and the WASM `valuePortfolio` `metrics` parameter,
    /// so both hosts resolve names identically:
    ///
    /// - `None` requests [`RequestedMetrics::Standard`].
    /// - `Some(names)` requests [`RequestedMetrics::Only`] with each name
    ///   resolved against the standard metric registry, the same resolution
    ///   single-instrument pricing uses: every id `list_standard_metrics`
    ///   returns is accepted. An empty list therefore performs a PV-only
    ///   valuation.
    ///
    /// `MetricId`'s `FromStr` is deliberately not used here: it is infallible
    /// (unknown names silently become custom metrics the valuation engine
    /// cannot compute), so a typo would degrade to PV-only valuation instead
    /// of failing loudly at the API boundary.
    ///
    /// # Arguments
    ///
    /// * `metrics` - Optional exact metric-id strings to request.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::UnknownMetric`] when a name is
    /// neither a standard metric identifier nor registered in the standard
    /// metric registry; the error lists the closest standard ids.
    pub fn try_from_metric_names(
        metrics: Option<Vec<String>>,
    ) -> finstack_quant_core::Result<Self> {
        match metrics {
            None => Ok(Self::Standard),
            Some(names) => Ok(Self::Only(
                finstack_quant_valuations::pricer::STANDARD
                    .metrics()
                    .resolve_metric_ids(&names)?,
            )),
        }
    }
}

/// Options controlling portfolio valuation behaviour.
///
/// The default is a risk run: [`strict_risk`](Self::strict_risk) is `true`
/// and [`metrics`](Self::metrics) is [`RequestedMetrics::Standard`]. A
/// failed requested risk metric aborts the valuation. Set `strict_risk` to
/// `false` only when a PV-preserving best-effort fallback is intentional.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct PortfolioValuationOptions {
    /// When `true` (default), any failure to compute the risk metrics
    /// requested of a position causes the entire portfolio valuation to fail.
    ///
    /// When `false`, the engine falls back to PV-only valuation for that
    /// position if metrics fail, preserving aggregate PV but leaving those
    /// risk metrics missing (see [`PortfolioValuation::degraded_positions`]).
    ///
    /// This governs computation failures only. A metric the position's
    /// instrument type has no calculator for is never requested of it in the
    /// first place (see [`RequestedMetrics`]) and so fails neither mode; it is
    /// reported on [`PositionValue::inapplicable_metrics`].
    pub strict_risk: bool,

    /// Which metric set to request. See [`RequestedMetrics`].
    pub metrics: RequestedMetrics,
}

impl Default for PortfolioValuationOptions {
    fn default() -> Self {
        Self {
            strict_risk: true,
            metrics: RequestedMetrics::Standard,
        }
    }
}

/// Value all positions in a portfolio with full metrics.
///
/// Uses compensated summation during aggregation and treats `PositionUnit` as
/// part of the pricing contract, so totals reflect scaled holdings rather than
/// raw instrument PVs.
///
/// # Arguments
///
/// * `portfolio` - Portfolio to value.
/// * `market` - Market data context supplying curves and FX.
/// * `config` - Runtime configuration for the valuation engine.
/// * `options` - Valuation and risk-metric selection. The default
///   ([`PortfolioValuationOptions::default`]) requests the standard risk
///   set with `strict_risk = true`, so an unavailable requested metric
///   fails the run. Set `strict_risk` to `false` only for an intentional
///   PV-only fallback.
///
/// # Returns
///
/// [`Result`] containing [`PortfolioValuation`] on success.
///
/// # Errors
///
/// Returns [`crate::Error`] in the following cases:
///
/// - [`crate::Error::ValuationError`] - Instrument pricing failed for a
///   position, or a requested risk metric failed while `strict_risk` is `true`
///   (the default)
/// - [`crate::Error::MissingMarketData`] - FX matrix unavailable for cross-currency conversion
/// - [`crate::Error::FxConversionFailed`] - Required FX rate not found in the matrix
/// - [`crate::Error::Core`] - Monetary arithmetic overflow during aggregation
///
/// # Parallelism
///
/// Position valuations are computed in parallel using rayon. Results are
/// deterministically reduced to ensure consistency across runs (per-position
/// results are collected in input order, then a serial Neumaier fold produces
/// the aggregate totals).
///
/// # Examples
///
/// ```no_run
/// use finstack_quant_core::config::FinstackConfig;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_portfolio::valuation::{value_portfolio, PortfolioValuationOptions};
///
/// # fn main() -> finstack_quant_portfolio::Result<()> {
/// # let portfolio: finstack_quant_portfolio::Portfolio = unimplemented!("Provide a portfolio");
/// # let market: MarketContext = unimplemented!("Provide market data");
/// let config = FinstackConfig::default();
/// let valuation = value_portfolio(
///     &portfolio,
///     &market,
///     &config,
///     &PortfolioValuationOptions::default(),
/// )?;
///
/// println!("Total base PV: {}", valuation.total_base_currency);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - Numerically stable aggregation: `docs/REFERENCES.md#kahan-1965`
///
pub fn value_portfolio(
    portfolio: &Portfolio,
    market: &MarketContext,
    config: &FinstackConfig,
    options: &PortfolioValuationOptions,
) -> Result<PortfolioValuation> {
    value_portfolio_at(portfolio, market, config, options, portfolio.as_of)
}

/// Value a portfolio at an explicit valuation date.
///
/// This is useful for replay and historical what-if workflows where the
/// portfolio definition has a static book date but each market snapshot must
/// be priced and FX-converted at the snapshot date.
///
/// The result is stamped with `as_of`. The default options treat this as a
/// risk run (`strict_risk = true`): a failed requested metric aborts the
/// valuation. `strict_risk = false` records the failure and retains a
/// PV-only position value.
///
/// # Arguments
///
/// * `portfolio` - Portfolio to price, including positions, base currency, and
///   static book metadata.
/// * `market` - Market snapshot supplying curves, quotes, FX, and other data
///   required by each instrument valuation.
/// * `config` - Library configuration controlling market-data lookup and
///   financial-convention behavior.
/// * `options` - Valuation and risk-metric selection. Default is
///   `strict_risk = true` with [`RequestedMetrics::Standard`]; an
///   unavailable requested metric then invalidates the full valuation.
/// * `as_of` - Explicit valuation date stamped on the result and used for
///   pricing, cashflow eligibility, and FX conversion.
///
/// # Errors
///
/// Returns a position valuation error when pricing fails (or metric pricing
/// fails in strict-risk mode), and propagates missing/invalid FX data needed to
/// convert a native PV to the portfolio base currency. It also returns errors
/// while assembling the portfolio-level totals.
pub fn value_portfolio_at(
    portfolio: &Portfolio,
    market: &MarketContext,
    config: &FinstackConfig,
    options: &PortfolioValuationOptions,
    as_of: Date,
) -> Result<PortfolioValuation> {
    let mut plan = crate::evaluation::PortfolioEvaluationPlan::new(config);
    let market_state = plan.register_market(std::borrow::Cow::Borrowed(market), as_of);
    let portfolio_state = plan.register_portfolio(std::borrow::Cow::Borrowed(portfolio));
    let profile = crate::evaluation::EvaluationProfile::from_options(options);
    let evaluation = plan.register_evaluation(
        market_state,
        portfolio_state,
        profile,
        crate::evaluation::PositionExecution::Auto,
    )?;
    plan.execute().take_valuation(evaluation)
}

/// Revalue only the positions affected by a set of changed market factor keys.
///
/// Consults the portfolio's [`crate::dependencies::DependencyIndex`] to
/// determine which positions depend on the supplied keys, reprices those
/// against the updated market, and patches the prior valuation. Unaffected
/// positions keep their prior values. Positions whose dependencies could not
/// be resolved are always repriced.
///
/// The resulting [`PortfolioValuation`] is fully recomputed (totals, entity
/// rollups, degraded-risk tracking) and is identical to what
/// [`value_portfolio`] would produce if the same updated market
/// were used for a full revaluation.
///
/// # Arguments
///
/// * `portfolio` - Portfolio whose positions to selectively reprice.
/// * `market` - Market data context **after** the factor change has been applied.
/// * `config` - Runtime configuration forwarded to the pricing engine.
/// * `options` - Valuation options (strict_risk, metrics, etc.).
/// * `prior` - Previous full valuation whose unaffected positions are reused.
/// * `changed` - Market factor keys that moved; only positions depending on
///   at least one of these keys will be repriced.
///
/// # Returns
///
/// [`Result`] containing the patched [`PortfolioValuation`].
///
/// # Errors
///
/// Propagates any pricing or FX conversion errors encountered when revaluing
/// affected positions (same error semantics as [`value_portfolio`]).
///
/// # References
///
/// - Numerically stable aggregation: `docs/REFERENCES.md#kahan-1965`
///
pub fn revalue_affected(
    portfolio: &Portfolio,
    market: &MarketContext,
    config: &FinstackConfig,
    options: &PortfolioValuationOptions,
    prior: &PortfolioValuation,
    changed: &[crate::dependencies::MarketFactorKey],
) -> Result<PortfolioValuation> {
    debug_assert_eq!(
        portfolio.dependency_index().indexed_position_count(),
        portfolio.positions.len(),
        "dependency index is stale: positions were mutated without updating \
         the index — call Portfolio::rebuild_index after direct mutation"
    );
    let affected_indices = portfolio
        .dependency_index()
        .affected_positions(changed, market)?;
    let refresh_base_currency = changed
        .iter()
        .any(|key| matches!(key, crate::dependencies::MarketFactorKey::Fx { .. }));
    let profile = crate::evaluation::EvaluationProfile::from_options(options);
    let mut plan = crate::evaluation::PortfolioEvaluationPlan::new(config);
    let market_state = plan.register_market(std::borrow::Cow::Borrowed(market), portfolio.as_of);
    let portfolio_state = plan.register_portfolio(std::borrow::Cow::Borrowed(portfolio));
    let evaluation = plan.register_selective_evaluation(
        market_state,
        portfolio_state,
        profile,
        prior,
        crate::evaluation::PositionInvalidation::new(affected_indices, refresh_base_currency),
    )?;
    plan.execute().take_valuation(evaluation)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::position::{Position, PositionUnit};
    use crate::test_utils::build_test_market;
    use crate::types::{DUMMY_ENTITY_ID, Entity};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;
    use time::macros::date;

    fn one_month_deposit(id: &str, as_of: Date) -> Deposit {
        Deposit::builder()
            .id(id.into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .expect("valid deposit fixture")
    }

    /// The metric menu resolves names exactly as single-instrument pricing
    /// does: every id the standard registry lists is accepted, a typo is not.
    #[test]
    fn metric_names_resolve_against_the_standard_registry() {
        let listed = finstack_quant_valuations::pricer::list_standard_metrics();
        assert!(
            listed
                .iter()
                .any(|name| MetricId::parse_strict(name).is_err())
        );
        let RequestedMetrics::Only(resolved) =
            RequestedMetrics::try_from_metric_names(Some(listed.clone()))
                .expect("every listed standard metric is a valid portfolio metric")
        else {
            panic!("explicit names request an Only menu");
        };
        assert_eq!(
            resolved.iter().map(MetricId::as_str).collect::<Vec<_>>(),
            listed
        );
        let err = RequestedMetrics::try_from_metric_names(Some(vec!["dv011".to_string()]))
            .expect_err("a typo is still rejected");
        assert!(err.to_string().contains("dv011"), "{err}");
    }

    /// A composite aggregates its metrics over its legs, so its position is
    /// offered the additive menu entries a leg supports — `dv01` for a
    /// deposit-leg composite — even though no calculator is registered for
    /// the composite instrument type itself. A non-additive entry is reported
    /// as inapplicable instead of failing the valuation.
    #[test]
    fn composite_positions_are_offered_the_additive_metrics_their_legs_support() {
        use finstack_quant_valuations::instruments::composite::{
            CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
        };
        use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

        let as_of = date!(2024 - 01 - 01);
        let composite = CompositeSpec::new(
            "DEP-PAIR",
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            vec![
                CompositeLegSpec::new(
                    "DEP-A",
                    InstrumentJson::Deposit(one_month_deposit("DEP-A", as_of)),
                    1.0,
                ),
                CompositeLegSpec::new(
                    "DEP-B",
                    InstrumentJson::Deposit(one_month_deposit("DEP-B", as_of)),
                    2.0,
                ),
            ],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)
        .expect("fixed-quantity composite")
        .instrument;
        let position = Position::new(
            "POS_COMPOSITE",
            DUMMY_ENTITY_ID,
            "DEP-PAIR",
            Arc::new(composite),
            1.0,
            PositionUnit::Units,
        )
        .expect("valid position");
        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("valid portfolio");
        let market = build_test_market();
        let config = FinstackConfig::default();

        let standard = value_portfolio(
            &portfolio,
            &market,
            &config,
            &PortfolioValuationOptions::default(),
        )
        .expect("standard menu values the composite");
        let value = &standard.position_values["POS_COMPOSITE"];
        assert!(value.inapplicable_metrics.is_empty(), "{value:?}");
        assert!(value.risk_metrics_complete);
        let measures = &value
            .valuation_result
            .as_ref()
            .expect("valuation result")
            .measures;
        assert!(measures.contains_key(&MetricId::Dv01), "{measures:?}");

        let with_ytm = value_portfolio(
            &portfolio,
            &market,
            &config,
            &PortfolioValuationOptions {
                metrics: RequestedMetrics::Only(vec![MetricId::Dv01, MetricId::Ytm]),
                ..PortfolioValuationOptions::default()
            },
        )
        .expect("a non-additive menu entry narrows away");
        assert_eq!(
            with_ytm.position_values["POS_COMPOSITE"].inapplicable_metrics,
            vec![MetricId::Ytm]
        );
    }

    #[test]
    fn test_value_single_position() {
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
            DUMMY_ENTITY_ID,
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("test should succeed");

        let market = build_test_market();
        let config = FinstackConfig::default();

        let valuation = value_portfolio(&portfolio, &market, &config, &Default::default())
            .expect("test should succeed");

        assert_eq!(valuation.position_values.len(), 1);
        // One base-currency position: the total is exactly its value.
        let only = valuation
            .position_values
            .values()
            .next()
            .expect("one position");
        assert_eq!(valuation.total_base_currency, only.value_base);
        assert_eq!(valuation.by_entity.len(), 1);
    }

    #[test]
    fn test_value_multiple_entities() {
        let as_of = date!(2024 - 01 - 01);

        let dep1 = Deposit::builder()
            .id("DEP_1".into())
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

        let dep2 = Deposit::builder()
            .id("DEP_2".into())
            .notional(Money::from((500_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 03 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .build()
            .expect("test should succeed");

        let pos1 = Position::new(
            "POS_001",
            "ENTITY_A",
            "DEP_1",
            Arc::new(dep1),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let pos2 = Position::new(
            "POS_002",
            "ENTITY_B",
            "DEP_2",
            Arc::new(dep2),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"))
            .entity(Entity::new("ENTITY_B"))
            .position(pos1)
            .position(pos2)
            .build()
            .expect("test should succeed");

        let market = build_test_market();
        let config = FinstackConfig::default();

        let valuation = value_portfolio(&portfolio, &market, &config, &Default::default())
            .expect("test should succeed");

        assert_eq!(valuation.position_values.len(), 2);
        assert_eq!(valuation.by_entity.len(), 2);
        assert!(valuation.get_entity_value("ENTITY_A").is_some());
        assert!(valuation.get_entity_value("ENTITY_B").is_some());
    }

    /// One USD deposit position in a portfolio reporting in `base`.
    fn usd_deposit_portfolio(base: Currency) -> Portfolio {
        let as_of = date!(2024 - 01 - 01);
        let position = Position::new(
            "POS_USD",
            DUMMY_ENTITY_ID,
            "DEP_USD",
            Arc::new(one_month_deposit("DEP_USD", as_of)),
            1.0,
            PositionUnit::Units,
        )
        .expect("valid position");
        Portfolio::builder("TEST")
            .base_currency(base)
            .as_of(as_of)
            .position(position)
            .build()
            .expect("valid portfolio")
    }

    fn fx_matrix(
        pivot: Currency,
        quotes: &[(Currency, Currency, f64)],
    ) -> finstack_quant_core::money::fx::FxMatrix {
        use finstack_quant_core::money::fx::{FxConfig, FxMatrix, SimpleFxProvider};
        let fx = FxMatrix::with_config(
            Arc::new(SimpleFxProvider::new()),
            FxConfig {
                pivot_currency: Some(pivot),
                cache_capacity: 32,
            },
        )
        .expect("valid fx config");
        fx.set_quotes(quotes).expect("quotes should seed");
        fx
    }

    /// The exported FX rate reproduces the base-currency value from the
    /// native one, and is absent when no conversion happened.
    #[test]
    fn position_value_records_the_fx_rate_applied() {
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions::default();

        let same = value_portfolio(
            &usd_deposit_portfolio(Currency::USD),
            &build_test_market(),
            &config,
            &options,
        )
        .expect("same-currency valuation");
        let same = &same.position_values["POS_USD"];
        assert_eq!(same.fx_rate, None);
        assert_eq!(same.fx_triangulated, None);
        assert_eq!(same.value_native, same.value_base);
        let json = serde_json::to_value(same).expect("serializes");
        assert!(json.get("fx_rate").is_none() && json.get("fx_triangulated").is_none());

        let direct_market = build_test_market().insert_fx(fx_matrix(
            Currency::USD,
            &[(Currency::USD, Currency::EUR, 0.92)],
        ));
        let direct = value_portfolio(
            &usd_deposit_portfolio(Currency::EUR),
            &direct_market,
            &config,
            &options,
        )
        .expect("cross-currency valuation");
        let direct = &direct.position_values["POS_USD"];
        let rate = direct
            .fx_rate
            .expect("cross-currency position records its rate");
        assert!((rate - 0.92).abs() < 1e-15, "{rate}");
        assert_eq!(direct.fx_triangulated, Some(false));
        assert_eq!(direct.value_native.currency(), Currency::USD);
        assert_eq!(
            Money::new(direct.value_native.amount() * rate, Currency::EUR).expect("valid money"),
            direct.value_base
        );

        // The fields survive the wire round-trip.
        let reparsed: PositionValue =
            serde_json::from_str(&serde_json::to_string(direct).expect("serializes"))
                .expect("round-trips");
        assert_eq!(reparsed.fx_rate, direct.fx_rate);
        assert_eq!(reparsed.fx_triangulated, Some(false));
    }

    /// A rate built through the pivot currency is flagged as triangulated.
    #[test]
    fn position_value_flags_a_triangulated_fx_rate() {
        let market = build_test_market().insert_fx(fx_matrix(
            Currency::EUR,
            &[
                (Currency::USD, Currency::EUR, 0.92),
                (Currency::EUR, Currency::GBP, 0.85),
            ],
        ));
        let valuation = value_portfolio(
            &usd_deposit_portfolio(Currency::GBP),
            &market,
            &FinstackConfig::default(),
            &PortfolioValuationOptions::default(),
        )
        .expect("triangulated valuation");
        let value = &valuation.position_values["POS_USD"];
        let rate = value.fx_rate.expect("rate recorded");
        assert!((rate - 0.92 * 0.85).abs() < 1e-12, "{rate}");
        assert_eq!(value.fx_triangulated, Some(true));
        assert_eq!(
            Money::new(value.value_native.amount() * rate, Currency::GBP).expect("valid money"),
            value.value_base
        );
    }

    /// Selective revaluation after an FX move refreshes the recorded rate
    /// together with the base-currency value of reused positions.
    #[test]
    fn revalue_affected_refreshes_the_recorded_fx_rate() {
        let portfolio = usd_deposit_portfolio(Currency::EUR);
        let config = FinstackConfig::default();
        let options = PortfolioValuationOptions::default();
        let market_at = |rate: f64| {
            build_test_market().insert_fx(fx_matrix(
                Currency::USD,
                &[(Currency::USD, Currency::EUR, rate)],
            ))
        };
        let prior = value_portfolio(&portfolio, &market_at(0.92), &config, &options)
            .expect("prior valuation");
        let moved = market_at(0.80);
        let patched = revalue_affected(
            &portfolio,
            &moved,
            &config,
            &options,
            &prior,
            &[crate::dependencies::MarketFactorKey::fx(
                Currency::USD,
                Currency::EUR,
            )],
        )
        .expect("selective revaluation");
        let full = value_portfolio(&portfolio, &moved, &config, &options).expect("full valuation");
        let patched = &patched.position_values["POS_USD"];
        let full = &full.position_values["POS_USD"];
        assert_eq!(patched.fx_rate, full.fx_rate);
        assert_eq!(patched.value_base, full.value_base);
        assert!((patched.fx_rate.expect("rate recorded") - 0.80).abs() < 1e-15);
    }
}
