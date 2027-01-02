//! Atomic [`OperationSpec`] market, statement, and instrument shock enum.

use super::types::*;
use super::validation::{check_finite, check_rate_curve_kind};
#[cfg(doc)]
use crate::ScenarioSpec;
use finstack_quant_core::market_data::hierarchy::HierarchyTarget;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::types::{AmountOrScalar, NodeId};
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Hazard-curve changes that do not shock a CDS spread.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HazardAction {
    /// Refit unchanged original observations against the current discount curve.
    RefitOriginal {
        /// Exact discount dependency in the recorded calibration.
        discount_curve_id: CurveId,
    },
    /// Replace recovery and refit original observations with discounting held fixed.
    RecoveryReplay {
        /// Exact discount dependency in the recorded calibration.
        discount_curve_id: CurveId,
        /// Replacement fractional recovery in [0, 1).
        recovery_rate: f64,
    },
    /// Replace recovery while holding the entire intensity evaluator fixed.
    FrozenRecovery {
        /// Replacement fractional recovery in [0, 1].
        recovery_rate: f64,
    },
}

impl HazardAction {
    pub(crate) fn discount_id(&self) -> Option<&CurveId> {
        match self {
            Self::RefitOriginal { discount_curve_id }
            | Self::RecoveryReplay {
                discount_curve_id, ..
            } => Some(discount_curve_id),
            Self::FrozenRecovery { .. } => None,
        }
    }

    pub(crate) fn recovery(&self) -> Option<f64> {
        match self {
            Self::RefitOriginal { .. } => None,
            Self::RecoveryReplay { recovery_rate, .. } | Self::FrozenRecovery { recovery_rate } => {
                Some(*recovery_rate)
            }
        }
    }
}

/// Individual operation within a scenario.
///
/// Each variant represents a specific type of shock or adjustment that can be
/// applied to market data, instruments, statements, or the valuation horizon.
/// Units are encoded in the variant name and field docs:
/// - `Pct` fields use percentage points (`5.0 = +5%`)
/// - `Bp` fields use additive rate basis points (1 bp = 1e-4)
/// - Vol-index `Pts` are **index points** (`1.0` on 18.5 → 19.5)
/// - Correlation / base-corr `Pts` are **decimal correlation** (`0.02` = +0.02)
///
/// Hierarchy-targeted variants are resolved into direct identifiers during
/// [`crate::ScenarioEngine::apply`] using the market hierarchy attached
/// to the execution context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OperationSpec {
    /// Refit original CDS observations or change recovery on the selected basis.
    HazardReplay {
        /// Exact identifier of the hazard curve to replace.
        curve_id: CurveId,
        /// Elected original-quote or frozen-intensity action.
        action: HazardAction,
    },
    /// FX rate percent shift.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    /// use finstack_quant_core::currency::Currency;
    ///
    /// let op = OperationSpec::MarketFxPct {
    ///     policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
    ///     base: Currency::USD,
    ///     quote: Currency::EUR,
    ///     pct: 5.0, // +5% means USD strengthens
    /// };
    /// ```
    MarketFxPct {
        /// Base currency in the FX pair.
        base: finstack_quant_core::currency::Currency,
        /// Quote currency in the FX pair.
        quote: finstack_quant_core::currency::Currency,
        /// Required reference lookup purpose at the scenario's effective date.
        /// The frozen shock still covers every retained date and policy.
        policy: finstack_quant_core::money::fx::FxConversionPolicy,
        /// Percentage change (positive means base strengthens).
        pct: f64,
    },

    /// Equity price percent shock.
    ///
    /// `pct >= -100`: exactly -100% wipes the price to zero (a default-style
    /// stress); below -100% is rejected at validation.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::EquityPricePct {
    ///     ids: vec!["SPY".into(), "QQQ".into()],
    ///     pct: -10.0, // -10% price drop
    /// };
    /// ```
    EquityPricePct {
        /// Exact listing and share-class identifiers, each listed once. Every
        /// key must bind a nonnegative monetary price or numeric equity quote
        /// with a currency. Historical fixings (`FIXING:` keys) are protected.
        ids: Vec<String>,
        /// Percentage price change.
        pct: f64,
    },

    /// Instrument price shock by exact attribute match.
    ///
    /// `pct >= -100`: exactly -100% is a full write-down; below -100% is
    /// rejected at validation.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    /// use indexmap::IndexMap;
    ///
    /// let mut attrs = IndexMap::new();
    /// attrs.insert("sector".into(), "Energy".into());
    /// attrs.insert("rating".into(), "BBB".into());
    ///
    /// let op = OperationSpec::InstrumentPricePctByAttr {
    ///     attrs,
    ///     pct: -3.0,
    /// };
    /// ```
    ///
    /// Matching semantics:
    /// - Only instrument metadata key/value pairs are considered (the `meta` map on
    ///   `Attributes`); tag sets are ignored.
    /// - Attribute keys and values match case-sensitively. Keys must be nonblank.
    /// - AND semantics (all provided pairs must match metadata)
    /// - An empty attribute map is rejected at validation time. Use
    ///   [`OperationSpec::InstrumentPricePctByType`] with an explicit list of
    ///   instrument types to apply a broad shock.
    InstrumentPricePctByAttr {
        /// Attributes to match. Matching uses AND semantics with
        /// case-sensitive key/value comparison. Empty strings differ from absent values.
        #[serde(deserialize_with = "deserialize_unique_strings")]
        attrs: IndexMap<String, String>,
        /// Percentage price change.
        pct: f64,
    },

    /// Parallel additive shift in rate basis points for a discount, forward,
    /// hazard intensity, par CDS or inflation curve. One basis point is 0.0001 in decimal rate space.
    ///
    /// The rate shifted depends on the curve kind: the continuous zero rate
    /// for discount and forward curves (`P' = P · exp(−δ t)`, so a +100bp
    /// shock moves a 12M simple forward at 10% by about 110.6bp), the
    /// annual-compounded CPI growth rate for inflation curves, native ending
    /// intensity parameters for hazard intensity curves, and the par
    /// CDS spread quotes (re-solved to par) for par CDS curves.
    /// Commodity curves use [`OperationSpec::CommodityCurveParallelPct`].
    /// Volatility index curves use [`OperationSpec::VolIndexParallelPts`].
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::{OperationSpec, CurveKind};
    ///
    /// let op = OperationSpec::CurveParallelBp {
    ///     curve_kind: CurveKind::Discount,
    ///     curve_id: "USD_SOFR".into(),
    ///     discount_curve_id: None,
    ///     bp: 50.0, // +50bp parallel shift
    /// };
    /// ```
    CurveParallelBp {
        /// Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
        curve_kind: CurveKind,
        /// Curve identifier.
        curve_id: CurveId,
        /// Discount curve a par-CDS bump re-bootstraps the hazard curve against.
        /// Required when `curve_kind` is `ParCDS` and rejected for every other
        /// kind; no discount curve is inferred from the market or a currency.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discount_curve_id: Option<CurveId>,
        /// Additive rate shift in basis points.
        bp: f64,
    },

    /// Node-specific additive rate shifts in basis points.
    ///
    /// One basis point is 0.0001 in decimal rate space, in the rate named for
    /// [`OperationSpec::CurveParallelBp`]. With
    /// [`TenorMatchMode::Interpolate`] the nodes define a shock curve in time
    /// (linear between adjacent requested tenors, flat beyond the first and
    /// last) and every native pillar moves by its value at the pillar's time,
    /// so steepeners, flatteners and twists apply as written; see
    /// [`TenorMatchMode`]. An inflation curve's base CPI at t = 0 and a
    /// par-CDS curve's origin are never moved.
    /// Commodity curves use [`OperationSpec::CommodityCurveNodePct`].
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::{OperationSpec, CurveKind, TenorMatchMode};
    ///
    /// let op = OperationSpec::CurveNodeBp {
    ///     curve_kind: CurveKind::Discount,
    ///     curve_id: "USD_SOFR".into(),
    ///     discount_curve_id: None,
    ///     nodes: vec![
    ///         ("2Y".into(), 25.0),
    ///         ("10Y".into(), -10.0),
    ///     ],
    ///     match_mode: TenorMatchMode::Interpolate,
    /// };
    /// ```
    CurveNodeBp {
        /// Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
        curve_kind: CurveKind,
        /// Curve identifier.
        curve_id: CurveId,
        /// Discount curve a par-CDS bump re-bootstraps the hazard curve against.
        /// Required when `curve_kind` is `ParCDS` and rejected for every other
        /// kind; no discount curve is inferred from the market or a currency.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discount_curve_id: Option<CurveId>,
        /// Pairs of node label (see [`TenorMatchMode`]) and shift in basis points.
        /// Exact par-CDS nodes bind a contractual maturity, `quote:<ID>` or
        /// `index:<zero-based recipe index>`. Each named quote must be unique.
        /// Numeric times may shape an interpolated shock but cannot name an
        /// exact CDS observation.
        /// Two tenors resolving to the same curve time must carry the same
        /// shift (it is then applied once); different shifts are an error.
        nodes: Vec<(String, f64)>,
        /// How requested tenors map to curve pillars: one pillar per node
        /// (`Exact`), or a shock curve evaluated at every pillar
        /// (`Interpolate`).
        match_mode: TenorMatchMode,
    },

    /// Parallel relative price shock to a commodity forward curve.
    CommodityCurveParallelPct {
        /// Identifier of the commodity price curve.
        curve_id: CurveId,
        /// Percentage change, such that `5.0` raises prices by five percent.
        pct: f64,
    },

    /// Node-specific relative price shocks to a commodity forward curve.
    CommodityCurveNodePct {
        /// Identifier of the commodity price curve.
        curve_id: CurveId,
        /// Pairs of node label (see [`TenorMatchMode`]) and percentage price change, e.g. `5.0` for +5%.
        nodes: Vec<(String, f64)>,
        /// Policy for requested tenors between curve pillars.
        match_mode: TenorMatchMode,
    },

    /// Parallel shock to a volatility-index curve in absolute index points.
    ///
    /// `points` is in absolute vol-index points (e.g. `+0.5` lifts every knot
    /// of a VIX curve by 0.5 vol points). This is intentionally distinct from
    /// the basis-point semantics used by [`OperationSpec::CurveParallelBp`].
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::VolIndexParallelPts {
    ///     curve_id: "VIX".into(),
    ///     points: 1.0, // +1.0 vol point on every knot
    /// };
    /// ```
    VolIndexParallelPts {
        /// Curve identifier.
        curve_id: CurveId,
        /// Absolute index-point shift.
        points: f64,
    },

    /// Node-specific shock to a volatility-index curve in absolute index points.
    ///
    /// Each `(tenor, points)` entry shifts the matching knot by `points`
    /// absolute vol-index points.
    VolIndexNodePts {
        /// Curve identifier.
        curve_id: CurveId,
        /// Pairs of node label (see [`TenorMatchMode`]) and absolute index points.
        nodes: Vec<(String, f64)>,
        /// How to handle tenors not in the curve.
        match_mode: TenorMatchMode,
    },

    /// Parallel shift to base correlation surface (absolute points).
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::BaseCorrParallelPts {
    ///     surface_id: "CDX_IG".into(),
    ///     points: 0.02, // +0.02 decimal correlation
    /// };
    /// ```
    BaseCorrParallelPts {
        /// Exact source ID with credit-index, maturity and model bindings.
        /// The same qualification applies to a zero shift or empty selection.
        surface_id: CurveId,
        /// Absolute shift in decimal correlation (`0.02` = +0.02).
        points: f64,
    },

    /// Bucket-specific base correlation shifts by detachment.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::BaseCorrBucketPts {
    ///     surface_id: "CDX_IG".into(),
    ///     detachment_bp: Some(vec![300, 700]), // 3% and 7% detachment
    ///     points: 0.02, // +0.02 decimal correlation
    /// };
    /// ```
    BaseCorrBucketPts {
        /// Exact source ID with credit-index, maturity and model bindings.
        /// The same qualification applies to a zero shift or empty selection.
        surface_id: CurveId,
        /// Unique original-pool detachments in whole basis points from 0 through
        /// 10,000, e.g. 700 for 7%. Each must identify an exact curve knot.
        /// Omitting the filter selects all knots and an empty list selects none.
        detachment_bp: Option<Vec<i32>>,
        /// Absolute shift in decimal correlation (`0.02` = +0.02).
        points: f64,
    },

    /// Parallel percent shift to a volatility surface.
    ///
    /// Scale each stored annual sigma on its native grid by `(100 + pct) / 100`.
    /// Elect arbitrage diagnostics separately on the delivered surface.
    ///
    /// `pct` must satisfy `pct >= -100` (`-100%` is accepted and collapses
    /// vols to `0.0`; `pct < -100` fails validation).
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::VolSurfaceParallelPct {
    ///     vol_surface_id: "SPX".into(),
    ///     pct: 10.0, // +10% volatility increase
    /// };
    /// ```
    VolSurfaceParallelPct {
        /// Volatility-surface identifier.
        vol_surface_id: CurveId,
        /// Percentage change in volatility.
        pct: f64,
    },

    /// Scale the Cartesian product of exact expiry and secondary coordinates.
    ///
    /// The native sigma multiplier is the same as for
    /// [`OperationSpec::VolSurfaceParallelPct`]. Omitting a filter selects
    /// its whole axis. An empty list selects no cells. Every supplied
    /// coordinate must resolve uniquely and exactly, even for zero shocks.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_core::market_data::surfaces::VolSurfaceAxis;
    /// use finstack_quant_scenarios::{OperationSpec, VolSurfaceFilter};
    ///
    /// let op = OperationSpec::VolSurfaceBucketPct {
    ///     vol_surface_id: "SPX".into(),
    ///     expiries: Some(vec!["1M".into(), "3M".into()]),
    ///     secondary: Some(VolSurfaceFilter {
    ///         axis: VolSurfaceAxis::Strike,
    ///         values: vec![90.0, 95.0, 100.0],
    ///     }),
    ///     pct: 15.0,
    /// };
    /// ```
    VolSurfaceBucketPct {
        /// Exact volatility-surface identifier.
        vol_surface_id: CurveId,
        /// Native source years (`time:0.25`), ISO date, or unadjusted calendar tenor
        /// from the execution date (`3M`) or explicit origin (`2025-01-31+3M`).
        /// Dated selectors require the surface expiry clock. A bare tenor also
        /// requires the execution date to equal the clock's calibration date.
        expiries: Option<Vec<String>>,
        /// Exact strike or underlying tenor filter in native grid units.
        secondary: Option<VolSurfaceFilter>,
        /// Relative percentage of each selected annual sigma, at least -100.
        pct: f64,
    },

    /// Statement forecast percent change.
    ///
    /// Scale existing nonactual observations. The node must have at least
    /// one such input. Actuals, missing cells and forecast methods are preserved.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::StmtForecastPercent {
    ///     node_id: "Revenue".into(),
    ///     pct: -5.0, // -5% revenue decrease
    /// };
    /// ```
    StmtForecastPercent {
        /// Statement node identifier.
        node_id: NodeId,
        /// Percentage change to apply.
        pct: f64,
    },

    /// Statement forecast value assignment.
    ///
    /// Assign existing nonactual observations using the exact node unit.
    /// Missing and generated cells stay absent from the input series.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::StmtForecastAssign {
    ///     node_id: "Revenue".into(),
    ///     value: 1_000_000.0.into(),
    /// };
    /// ```
    StmtForecastAssign {
        /// Statement node identifier.
        node_id: NodeId,
        /// Finite scalar or exact Money in the node's currency.
        value: AmountOrScalar,
    },

    /// Bind a statement rate node to a market curve for this scenario.
    ///
    /// The rate over the resolved interval is extracted from the curve after the
    /// scenario's market operations and applied to the node, overriding any
    /// static value. The update is one-shot: the binding is not persisted, so a
    /// later scenario that should resynchronize the node carries its own
    /// `RateBinding` operation.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::{OperationSpec, RateBindingSpec};
    /// use finstack_quant_core::math::Compounding;
    ///
    /// let op = OperationSpec::RateBinding {
    ///     binding: RateBindingSpec {
    ///         node_id: "InterestExpense".into(),
    ///         source: finstack_quant_scenarios::RateSource::Discount { curve_id: "USD-OIS".into() },
    ///         start: time::macros::date!(2025 - 01 - 01),
    ///         end: time::macros::date!(2026 - 01 - 01),
    ///         compounding: Compounding::Periodic(std::num::NonZeroU32::MIN),
    ///         day_count: finstack_quant_core::dates::DayCount::Act365F,
    ///         context: Default::default(),
    ///     },
    /// };
    /// ```
    RateBinding {
        /// The rate binding specification to apply.
        binding: RateBindingSpec,
    },

    /// Instrument spread shock by exact attribute match (FI only).
    ///
    /// Requires a qualified settlement Z-spread as for [`OperationSpec::InstrumentSpreadBpByType`].
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    /// use indexmap::IndexMap;
    ///
    /// let mut attrs = IndexMap::new();
    /// attrs.insert("rating".into(), "CCC".into());
    ///
    /// let op = OperationSpec::InstrumentSpreadBpByAttr {
    ///     attrs,
    ///     bp: 50.0,
    /// };
    /// ```
    ///
    /// Matching semantics:
    /// - Only instrument metadata key/value pairs are considered (the `meta` map on
    ///   `Attributes`); tag sets are ignored.
    /// - Attribute keys and values match case-sensitively. Keys must be nonblank.
    /// - AND semantics (all provided pairs must match metadata)
    /// - An empty attribute map is rejected at validation time. Use
    ///   [`OperationSpec::InstrumentSpreadBpByType`] with an explicit list of
    ///   instrument types to apply a broad shock.
    InstrumentSpreadBpByAttr {
        /// Attributes to match. Matching uses AND semantics with
        /// case-sensitive key/value comparison. Empty strings differ from absent values.
        #[serde(deserialize_with = "deserialize_unique_strings")]
        attrs: IndexMap<String, String>,
        /// Basis point shift to apply.
        bp: f64,
    },

    /// Instrument price shock by type.
    ///
    /// `pct >= -100`: exactly -100% is a full write-down; below -100% is
    /// rejected at validation.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    /// use finstack_quant_valuations::pricer::InstrumentType;
    ///
    /// let op = OperationSpec::InstrumentPricePctByType {
    ///     instrument_types: vec![InstrumentType::Bond, InstrumentType::TermLoan],
    ///     pct: -5.0,
    /// };
    /// ```
    InstrumentPricePctByType {
        /// Instrument types to shock; at least one.
        instrument_types: Vec<InstrumentType>,
        /// Percentage price change.
        pct: f64,
    },

    /// Instrument spread shock by type.
    ///
    /// Each selected occurrence must be a Discounting bond carrying an explicit
    /// settlement Z-spread and no conflicting price driver. A missing target or
    /// unsupported selected route fails the application, even at zero bp.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    /// use finstack_quant_valuations::pricer::InstrumentType;
    ///
    /// let op = OperationSpec::InstrumentSpreadBpByType {
    ///     instrument_types: vec![InstrumentType::Bond],
    ///     bp: 100.0,
    /// };
    /// ```
    InstrumentSpreadBpByType {
        /// Instrument types to shock; at least one.
        instrument_types: Vec<InstrumentType>,
        /// Basis point shift to apply.
        bp: f64,
    },

    /// Shift stochastic default copula correlation on exact top-level deals.
    ///
    /// This operation elects the structured-credit stochastic model. A
    /// deterministic revaluation cannot consume it. Each selected deal must
    /// use the selected scalar default copula, even for zero. Sector and matrix
    /// structures cannot feed a scalar model. The complete candidate must
    /// remain in the closed unit interval.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::AssetCorrelationPts {
    ///     instrument_ids: vec!["CLO-A".into()],
    ///     delta_pts: 0.02,
    /// };
    /// ```
    AssetCorrelationPts {
        /// Ordered, nonempty list of distinct top-level deal IDs.
        #[schemars(length(min = 1), extend("uniqueItems" = true))]
        instrument_ids: Vec<String>,
        /// Additive decimal correlation change. A value of 0.01 adds one point.
        delta_pts: f64,
    },

    /// Replace the collateral prepayment, default and recovery assumptions of
    /// every structured-credit deal and structured-credit note in the
    /// instrument inventory.
    ///
    /// Each supplied spec replaces the deal's own; an omitted one is left as
    /// it is. At least one spec and one deal or note are required.
    /// A note is repriced on its deal
    /// with the new assumptions; its identifier and tranche are kept.
    ///
    /// # Example
    /// ```rust
    /// use finstack_quant_cashflows::builder::{DefaultModelSpec, RecoveryModelSpec};
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// let op = OperationSpec::StructuredCreditAssumptions {
    ///     prepayment_spec: None,
    ///     default_spec: Some(DefaultModelSpec::constant_cdr(0.05).unwrap()),
    ///     recovery_spec: Some(RecoveryModelSpec::constant(0.25, 6).unwrap()),
    /// };
    /// assert_eq!(op.kind(), "structured_credit_assumptions");
    /// ```
    StructuredCreditAssumptions {
        /// Replacement prepayment model (annual CPR or PSA curve).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prepayment_spec: Option<finstack_quant_cashflows::builder::PrepaymentModelSpec>,
        /// Replacement default model (annual CDR or SDA curve).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default_spec: Option<finstack_quant_cashflows::builder::DefaultModelSpec>,
        /// Replacement recovery rate and recovery lag.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recovery_spec: Option<finstack_quant_cashflows::builder::RecoveryModelSpec>,
    },

    // Hierarchy-targeted operations (expanded to direct ops at execution time)
    /// Hierarchy-targeted parallel curve shift.
    ///
    /// During [`crate::ScenarioEngine::apply`], the engine resolves
    /// `target` against the market-data hierarchy and expands this into one
    /// [`OperationSpec::CurveParallelBp`] per matched curve. When multiple
    /// hierarchy operations reach the same curve, [`ScenarioSpec::resolution_mode`]
    /// determines whether they accumulate or only the most specific match survives.
    HierarchyCurveParallelBp {
        /// Rate curve family (Discount, Forward, HazardIntensity, ParCDS or Inflation).
        curve_kind: CurveKind,
        /// Hierarchy target to resolve to curves.
        target: HierarchyTarget,
        /// Additive rate shift in basis points.
        bp: f64,
        /// Discount curve for par-CDS hazard-curve recalibration.
        ///
        /// Required when `curve_kind` is `ParCDS` and rejected for every other
        /// kind; propagated to each expanded [`OperationSpec::CurveParallelBp`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discount_curve_id: Option<CurveId>,
    },

    /// Apply a relative price shock to every commodity curve matching the hierarchy target.
    HierarchyCommodityCurveParallelPct {
        /// Predicate identifying the target commodity curves.
        target: HierarchyTarget,
        /// Percentage change, such that `5.0` raises prices by five percent.
        pct: f64,
    },

    /// Hierarchy-targeted vol-surface parallel shift.
    ///
    /// Resolution follows the same hierarchy-expansion rules as
    /// [`OperationSpec::HierarchyCurveParallelBp`], expanding into
    /// [`OperationSpec::VolSurfaceParallelPct`] per matched surface (`pct >= -100`).
    HierarchyVolSurfaceParallelPct {
        /// Hierarchy target to resolve to surfaces.
        target: HierarchyTarget,
        /// Percentage change in volatility.
        pct: f64,
    },

    /// Hierarchy-targeted equity price shift.
    ///
    /// Resolution expands the hierarchy target into one direct equity-price
    /// shock per matched identifier. Percent inputs use percentage points.
    HierarchyEquityPricePct {
        /// Hierarchy target to resolve to equity IDs.
        target: HierarchyTarget,
        /// Percentage price change.
        pct: f64,
    },

    /// Hierarchy-targeted base-correlation parallel shift.
    ///
    /// Resolution expands the hierarchy target into one direct
    /// [`OperationSpec::BaseCorrParallelPts`] per matched surface.
    HierarchyBaseCorrParallelPts {
        /// Hierarchy target to resolve to surfaces.
        target: HierarchyTarget,
        /// Absolute shift in decimal correlation (`0.02` = +0.02).
        points: f64,
    },

    /// Resolve the horizon before market, instrument and statement actions.
    TimeRollForward {
        /// YYYY-MM-DD for exact dates or a positive tenor such as 1M for all other modes.
        period: String,
        /// Continue with shocks after the roll. False requires a sole operation.
        apply_shocks: bool,
        /// Explicit date interpretation and business-day convention.
        roll_mode: TimeRollMode,
        /// Observation, volatility, carry and hazard elections for this roll.
        policy: TimeRollPolicy,
    },
}

impl OperationSpec {
    /// Build one time roll. Validate the request before use with [`Self::validate`].
    ///
    /// # Arguments
    ///
    /// * `period` - Exact YYYY-MM-DD for `exact_date` or a positive calendar tenor such as `1M`.
    /// * `apply_shocks` - Continue to later actions after rolling. False requires a sole operation.
    /// * `roll_mode` - Civil endpoint or tenor adjustment using the selected calendar.
    /// * `policy` - Required fixing, volatility, carry and ordered CDS horizon elections.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_scenarios::{
    ///     OperationSpec, RollFixings, RollVolatility, TimeRollMode, TimeRollPolicy,
    /// };
    /// let policy = TimeRollPolicy {
    ///     fixings: RollFixings::Preserve,
    ///     volatility: RollVolatility::Preserve,
    ///     carry: false,
    ///     hazard_rolls: vec![],
    /// };
    /// let op = OperationSpec::time_roll_forward(
    ///     "1M", true, TimeRollMode::WeekendsOnlyModifiedFollowing, policy.clone(),
    /// );
    /// assert_eq!(op, OperationSpec::TimeRollForward {
    ///     period: "1M".into(),
    ///     apply_shocks: true,
    ///     roll_mode: TimeRollMode::WeekendsOnlyModifiedFollowing,
    ///     policy,
    /// });
    /// ```
    #[must_use]
    pub fn time_roll_forward(
        period: impl Into<String>,
        apply_shocks: bool,
        roll_mode: TimeRollMode,
        policy: TimeRollPolicy,
    ) -> Self {
        Self::TimeRollForward {
            period: period.into(),
            apply_shocks,
            roll_mode,
            policy,
        }
    }

    /// Wire name of this operation: the serde `kind` tag.
    ///
    /// # Returns
    ///
    /// The snake-case variant name, e.g. `"curve_parallel_bp"` for
    /// [`OperationSpec::CurveParallelBp`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_scenarios::OperationSpec;
    ///
    /// use finstack_quant_scenarios::{TimeRollMode, TimeRollPolicy, RollFixings, RollVolatility};
    /// let op = OperationSpec::time_roll_forward("1M", true, TimeRollMode::CalendarDays, TimeRollPolicy {
    ///     fixings: RollFixings::Preserve,
    ///     volatility: RollVolatility::Preserve,
    ///     carry: false,
    ///     hazard_rolls: vec![],
    /// });
    /// assert_eq!(op.kind(), "time_roll_forward");
    /// ```
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MarketFxPct { .. } => "market_fx_pct",
            Self::EquityPricePct { .. } => "equity_price_pct",
            Self::InstrumentPricePctByAttr { .. } => "instrument_price_pct_by_attr",
            Self::HazardReplay { .. } => "hazard_replay",
            Self::CurveParallelBp { .. } => "curve_parallel_bp",
            Self::CurveNodeBp { .. } => "curve_node_bp",
            Self::CommodityCurveParallelPct { .. } => "commodity_curve_parallel_pct",
            Self::CommodityCurveNodePct { .. } => "commodity_curve_node_pct",
            Self::VolIndexParallelPts { .. } => "vol_index_parallel_pts",
            Self::VolIndexNodePts { .. } => "vol_index_node_pts",
            Self::BaseCorrParallelPts { .. } => "base_corr_parallel_pts",
            Self::BaseCorrBucketPts { .. } => "base_corr_bucket_pts",
            Self::VolSurfaceParallelPct { .. } => "vol_surface_parallel_pct",
            Self::VolSurfaceBucketPct { .. } => "vol_surface_bucket_pct",
            Self::StmtForecastPercent { .. } => "stmt_forecast_percent",
            Self::StmtForecastAssign { .. } => "stmt_forecast_assign",
            Self::RateBinding { .. } => "rate_binding",
            Self::InstrumentSpreadBpByAttr { .. } => "instrument_spread_bp_by_attr",
            Self::InstrumentPricePctByType { .. } => "instrument_price_pct_by_type",
            Self::InstrumentSpreadBpByType { .. } => "instrument_spread_bp_by_type",
            Self::AssetCorrelationPts { .. } => "asset_correlation_pts",
            Self::StructuredCreditAssumptions { .. } => "structured_credit_assumptions",
            Self::HierarchyCurveParallelBp { .. } => "hierarchy_curve_parallel_bp",
            Self::HierarchyCommodityCurveParallelPct { .. } => {
                "hierarchy_commodity_curve_parallel_pct"
            }
            Self::HierarchyVolSurfaceParallelPct { .. } => "hierarchy_vol_surface_parallel_pct",
            Self::HierarchyEquityPricePct { .. } => "hierarchy_equity_price_pct",
            Self::HierarchyBaseCorrParallelPts { .. } => "hierarchy_base_corr_parallel_pts",
            Self::TimeRollForward { .. } => "time_roll_forward",
        }
    }

    /// Whether this operation requires or optionally reads instruments during application.
    ///
    /// # Returns
    ///
    /// `true` for instrument-mutating operations (inventory required) and time
    /// rolls (inventory optional, used for carry).
    pub fn requires_instruments(&self) -> bool {
        self.mutates_instruments() || matches!(self, Self::TimeRollForward { .. })
    }

    /// Whether this operation targets the market-data hierarchy and is expanded
    /// into direct operations before application.
    pub(crate) fn is_hierarchy(&self) -> bool {
        matches!(
            self,
            Self::HierarchyCurveParallelBp { .. }
                | Self::HierarchyCommodityCurveParallelPct { .. }
                | Self::HierarchyVolSurfaceParallelPct { .. }
                | Self::HierarchyEquityPricePct { .. }
                | Self::HierarchyBaseCorrParallelPts { .. }
        )
    }

    /// Whether this operation changes the statement model and so waits until
    /// every market operation has applied.
    pub(crate) fn is_statement(&self) -> bool {
        matches!(
            self,
            Self::StmtForecastPercent { .. }
                | Self::StmtForecastAssign { .. }
                | Self::RateBinding { .. }
        )
    }

    /// Whether this operation can replace or mutate portfolio instruments.
    ///
    /// # Returns
    ///
    /// `true` for price, spread, structured-credit correlation and
    /// structured-credit assumption shocks.
    pub fn mutates_instruments(&self) -> bool {
        matches!(
            self,
            Self::InstrumentPricePctByAttr { .. }
                | Self::InstrumentSpreadBpByAttr { .. }
                | Self::InstrumentPricePctByType { .. }
                | Self::InstrumentSpreadBpByType { .. }
                | Self::AssetCorrelationPts { .. }
                | Self::StructuredCreditAssumptions { .. }
        )
    }
}

impl OperationSpec {
    /// Replace every market-data identifier of this operation found in
    /// `bindings`; see [`ScenarioSpec::retarget`] for the identifiers covered.
    pub(crate) fn retarget(&mut self, bindings: &IndexMap<String, String>) {
        let bind = |id: &mut CurveId| {
            if let Some(target) = bindings.get(id.as_str()) {
                *id = CurveId::new(target.as_str());
            }
        };
        match self {
            Self::HazardReplay { curve_id, action } => {
                bind(curve_id);
                match action {
                    HazardAction::RefitOriginal { discount_curve_id }
                    | HazardAction::RecoveryReplay {
                        discount_curve_id, ..
                    } => bind(discount_curve_id),
                    HazardAction::FrozenRecovery { .. } => {}
                }
            }
            Self::CurveParallelBp {
                curve_id,
                discount_curve_id,
                ..
            }
            | Self::CurveNodeBp {
                curve_id,
                discount_curve_id,
                ..
            } => {
                bind(curve_id);
                if let Some(discount) = discount_curve_id {
                    bind(discount);
                }
            }
            Self::HierarchyCurveParallelBp {
                discount_curve_id, ..
            } => {
                if let Some(discount) = discount_curve_id {
                    bind(discount);
                }
            }
            Self::CommodityCurveParallelPct { curve_id, .. }
            | Self::CommodityCurveNodePct { curve_id, .. }
            | Self::VolIndexParallelPts { curve_id, .. }
            | Self::VolIndexNodePts { curve_id, .. } => bind(curve_id),
            Self::BaseCorrParallelPts { surface_id, .. }
            | Self::BaseCorrBucketPts { surface_id, .. } => bind(surface_id),
            Self::VolSurfaceParallelPct { vol_surface_id, .. }
            | Self::VolSurfaceBucketPct { vol_surface_id, .. } => bind(vol_surface_id),
            Self::EquityPricePct { ids, .. } => {
                for id in ids {
                    if let Some(target) = bindings.get(id.as_str()) {
                        id.clone_from(target);
                    }
                }
            }
            Self::RateBinding { binding } => match &mut binding.source {
                RateSource::Discount { curve_id } | RateSource::Projection { curve_id, .. } => {
                    bind(curve_id)
                }
            },
            Self::MarketFxPct { .. }
            | Self::InstrumentPricePctByAttr { .. }
            | Self::StmtForecastPercent { .. }
            | Self::StmtForecastAssign { .. }
            | Self::InstrumentSpreadBpByAttr { .. }
            | Self::InstrumentPricePctByType { .. }
            | Self::InstrumentSpreadBpByType { .. }
            | Self::AssetCorrelationPts { .. }
            | Self::StructuredCreditAssumptions { .. }
            | Self::HierarchyCommodityCurveParallelPct { .. }
            | Self::HierarchyVolSurfaceParallelPct { .. }
            | Self::HierarchyEquityPricePct { .. }
            | Self::HierarchyBaseCorrParallelPts { .. } => {}
            Self::TimeRollForward { policy, .. } => {
                for election in &mut policy.hazard_rolls {
                    bind(&mut election.hazard_id);
                    bind(&mut election.discount_curve_id);
                }
            }
        }
    }
}

/// Expand one parallel basis-point shift into one
/// [`OperationSpec::CurveParallelBp`] per curve identifier.
///
/// # Arguments
///
/// * `curve_kind` - Curve family every generated operation targets.
/// * `curve_ids` - Curve identifiers, one operation each, in the given order.
/// * `bp` - Additive rate shift in basis points (1 bp is 0.0001).
/// * `discount_curve_id` - Discount curve used when re-bootstrapping ParCDS
///   quotes, required for `CurveKind::ParCDS` and rejected for every other
///   kind; copied onto every generated operation.
///
/// # Errors
/// Rejects a commodity curve kind or another invalid operation input.
pub fn parallel_bp_many<I, S>(
    curve_kind: CurveKind,
    curve_ids: I,
    bp: f64,
    discount_curve_id: Option<CurveId>,
) -> crate::error::Result<Vec<OperationSpec>>
where
    I: IntoIterator<Item = S>,
    S: Into<CurveId>,
{
    check_rate_curve_kind(curve_kind)?;
    check_finite(bp, "bp")?;
    curve_ids
        .into_iter()
        .map(|curve_id| {
            let op = OperationSpec::CurveParallelBp {
                curve_kind,
                curve_id: curve_id.into(),
                discount_curve_id: discount_curve_id.clone(),
                bp,
            };
            op.validate()?;
            Ok(op)
        })
        .collect()
}

/// Retain duplicate detection for predicates and template role bindings
/// directly, outside the strict application JSON document loader.
pub(crate) fn deserialize_unique_strings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<IndexMap<String, String>, D::Error> {
    struct UniqueStrings;
    impl<'de> serde::de::Visitor<'de> for UniqueStrings {
        type Value = IndexMap<String, String>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("unique string keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut input: A,
        ) -> Result<Self::Value, A::Error> {
            let mut attrs = IndexMap::new();
            while let Some((key, value)) = input.next_entry::<String, String>()? {
                if attrs.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!("duplicate key '{key}'")));
                }
                attrs.insert(key, value);
            }
            Ok(attrs)
        }
    }
    deserializer.deserialize_map(UniqueStrings)
}
