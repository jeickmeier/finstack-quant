//! Market targets and instruments a scenario changed, and the size of each shock.

#[cfg(doc)]
use crate::ApplicationReport;
use crate::spec::CurveKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::{CurveId, PriceId};

/// A concrete market-data target changed while applying a scenario.
///
/// Targets are recorded from hierarchy-expanded operations together with the
/// effects that were actually accepted by the engine. Consequently, every
/// identifier is a resolved market identifier rather than an unresolved
/// hierarchy path or a best-effort reconstruction of the original spec.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScenarioMarketTarget {
    /// A discount, forward, credit, inflation, or commodity curve.
    Curve {
        /// Curve family used to select the market-data collection.
        curve_kind: CurveKind,
        /// Concrete identifier changed in that collection.
        curve_id: CurveId,
    },
    /// A volatility-index curve.
    VolatilityIndex {
        /// Concrete volatility-index curve identifier.
        curve_id: CurveId,
    },
    /// A base-correlation surface.
    BaseCorrelation {
        /// Concrete base-correlation surface identifier.
        surface_id: CurveId,
    },
    /// A volatility surface.
    VolSurface {
        /// Concrete volatility-surface identifier.
        vol_surface_id: CurveId,
    },
    /// An equity or other scalar price entry.
    EquityPrice {
        /// Concrete `MarketContext::get_price` scalar identifier.
        spot_id: PriceId,
    },
    /// A directed FX pair.
    Fx {
        /// Base currency strengthened or weakened by the operation.
        base: Currency,
        /// Quote currency used for the shocked rate.
        quote: Currency,
    },
}

/// Authoritative change manifest produced while applying a scenario.
///
/// Readers use the manifest to invalidate only the market factors and
/// instruments that actually changed, while `all_dirty` provides a
/// conservative escape hatch for changes that cannot be represented precisely.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ScenarioChangeManifest {
    /// Nodes whose stored inputs differ from their opening state, in first-use order.
    pub statement_nodes: Vec<String>,
    /// Why a complete native reprice is necessary despite known direct targets.
    pub full_reprice_reason: Option<crate::RepriceReason>,
    /// Whether reporting-currency conversion inputs must also be refreshed.
    pub refresh_reporting_fx: bool,
    /// Concrete market-data targets changed by applied effects.
    pub market_targets: Vec<ScenarioMarketTarget>,
    /// Zero-based indices of portfolio instruments mutated in place.
    #[serde(with = "finstack_quant_core::wire::counts")]
    #[schemars(with = "Vec<u32>")]
    pub changed_instrument_indices: Vec<usize>,
    /// Whether the execution context's effective valuation date changed.
    pub as_of_changed: bool,
    /// Whether callers must conservatively treat every dependency as dirty.
    ///
    /// This is set for effective time rolls because date-sensitive values can
    /// change even when no explicit market or instrument target was mutated.
    pub all_dirty: bool,
}

impl ScenarioMarketTarget {
    /// Display identifier of the changed market object.
    ///
    /// # Returns
    ///
    /// The curve, surface or price identifier, or `BASE/QUOTE` for an FX pair.
    #[must_use]
    pub fn id_label(&self) -> String {
        match self {
            Self::Curve { curve_id, .. } | Self::VolatilityIndex { curve_id } => {
                curve_id.as_str().to_string()
            }
            Self::BaseCorrelation { surface_id } => surface_id.as_str().to_string(),
            Self::VolSurface { vol_surface_id } => vol_surface_id.as_str().to_string(),
            Self::EquityPrice { spot_id } => spot_id.as_str().to_string(),
            Self::Fx { base, quote } => format!("{base}/{quote}"),
        }
    }
}

impl ScenarioChangeManifest {
    pub(crate) fn record_market_target(&mut self, target: ScenarioMarketTarget) {
        if !self.market_targets.contains(&target) {
            self.market_targets.push(target);
        }
    }

    pub(crate) fn record_instrument_indices(&mut self, indices: impl IntoIterator<Item = usize>) {
        for index in indices {
            if let Err(position) = self.changed_instrument_indices.binary_search(&index) {
                self.changed_instrument_indices.insert(position, index);
            }
        }
    }
}

/// Unit in which an applied shock's size is expressed.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ShockUnit {
    /// Additive basis points of a rate or spread (`1.0` = 0.0001 in decimal
    /// rate space).
    Bp,
    /// Relative change in percent of the current level (`5.0` = +5%).
    Percent,
    /// Additive change in the target's own quote units: volatility-index
    /// points for a volatility-index curve, decimal correlation for base
    /// correlation and structured-credit correlations (`0.02` = +0.02).
    Absolute,
}

/// One requested curve-node shock, as written on the operation.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockNode {
    /// Tenor label of the node as supplied on the operation (for example `"5Y"`).
    pub tenor: String,
    /// Shock size requested at that tenor, in the enclosing
    /// [`ShockMagnitude::Nodes`] unit.
    pub value: f64,
}

/// One selected stored annual volatility, including quotes that did not move.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolCellChange {
    /// Stored expiry in source years.
    pub expiry_years: f64,
    /// Absolute strike or reference tenor in years, as specified by the source.
    pub secondary_value: f64,
    /// Native annual sigma immediately before the shock.
    pub before: f64,
    /// Native annual sigma read from the admitted replacement.
    pub after: f64,
}

/// One selected native base-correlation knot, in selection order.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DetachmentChange {
    /// Percent of original pool notional, so 700 bp is 7.0.
    pub detachment_pct: f64,
    /// Decimal base correlation immediately before this action.
    pub before: f64,
    /// Decimal base correlation in the admitted candidate.
    pub after: f64,
}

/// Actual native per-share quote transition under a percentage shock.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityDelivery {
    /// Requested relative change, expressed in percent.
    pub value: f64,
    /// Percentage unit of the request.
    pub unit: ShockUnit,
    /// Exact Money or qualified numeric spot before the action.
    pub before: finstack_quant_core::market_data::scalars::MarketScalar,
    /// Admitted post-shock spot on the same share and currency basis.
    pub after: finstack_quant_core::market_data::scalars::MarketScalar,
}

impl EquityDelivery {
    /// Count a changed quote once, using exact stored monetary identity.
    pub(crate) fn changed_effects(&self) -> usize {
        usize::from(self.before != self.after)
    }
}

/// Comparison for a single affected direct cross at the FX reference scope.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FxCrossComparison {
    /// Currency of one unit converted.
    pub from: Currency,
    /// Currency in which that unit is priced.
    pub to: Currency,
    /// Winning supplied or explicitly shocked direct quote.
    pub direct: f64,
    /// Checked pivot-leg comparison or its unavailable outcome.
    pub outcome: FxCrossOutcome,
}

/// Availability of a dimensionless discrepancy at the selected pivot.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum FxCrossOutcome {
    /// Both legs and their finite positive product were available.
    Compared {
        /// Two-leg rate in units of the quote currency per base unit.
        implied: f64,
        /// Absolute difference divided by the larger rate. Values above 1e-8 warn.
        relative_difference: f64,
    },
    /// A pivot leg could not be resolved or its product could not be represented.
    Unavailable {
        /// Failing leg or arithmetic failure from the frozen candidate.
        reason: String,
    },
}

/// FX reference lookup and advisory evidence from one frozen pair shock.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FxDelivery {
    /// Complete frozen source used to resolve this action, excluding cache entries.
    pub before_state: Box<finstack_quant_core::money::fx::FxMatrixState>,
    /// Complete replacement, retaining independent reverse quotes and generated directions.
    pub after_state: Box<finstack_quant_core::money::fx::FxMatrixState>,
    /// Requested relative change in percent.
    pub value: f64,
    /// Percentage unit of the request.
    pub unit: ShockUnit,
    /// Effective date of the reference lookup and all cross comparisons.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    pub on: finstack_quant_core::dates::Date,
    /// Purpose of the reference lookup and both legs.
    pub policy: finstack_quant_core::money::fx::FxConversionPolicy,
    /// Reference rate before the shock, in quote currency per base unit.
    pub before: f64,
    /// Reference rate read from the admitted replacement matrix.
    pub after: f64,
    /// Configured routing currency, absent for a direct-only matrix.
    pub pivot: Option<Currency>,
    /// Directed checks in currency order. Empty when no comparison applies.
    pub comparisons: Vec<FxCrossComparison>,
}

impl FxDelivery {
    /// One ordered pair is one effect across its retained dates and policies.
    pub(crate) fn changed_effects(&self) -> usize {
        usize::from(self.before.to_bits() != self.after.to_bits())
    }
}

/// Selected collateral model specifications on one deal. A missing model
/// was outside the scope of the operation and remains unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollateralModels {
    /// Prepayment model, including any annual CPR assumption.
    pub prepayment: Option<finstack_quant_cashflows::builder::PrepaymentModelSpec>,
    /// Default model, including any annual CDR assumption.
    pub default: Option<finstack_quant_cashflows::builder::DefaultModelSpec>,
    /// Recovery rate and timing model.
    pub recovery: Option<finstack_quant_cashflows::builder::RecoveryModelSpec>,
}

/// One deal or tranche occurrence reached by a collateral model replacement.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollateralChange {
    /// Zero-based position in the inventory.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub root_index: usize,
    /// Identifier of the top-level deal or tranche.
    pub root_id: String,
    /// Identifier of the deal whose collateral models were selected.
    pub deal_id: String,
    /// Selected models immediately before replacement.
    pub before: CollateralModels,
    /// Selected models on the validated replacement.
    pub after: CollateralModels,
}

impl CollateralChange {
    /// Count the selected models that actually changed, once per model.
    #[must_use]
    pub fn changed_effects(&self) -> usize {
        usize::from(self.before.prepayment != self.after.prepayment)
            + usize::from(self.before.default != self.after.default)
            + usize::from(self.before.recovery != self.after.recovery)
    }
}

/// Size and shape of one applied shock.
///
/// Sizes are the shock as requested on the (hierarchy-expanded) operation, in
/// that operation's own quote space, with the resolved location where the
/// engine produced one. The elected hazard action distinguishes original
/// quote refits and frozen recovery from additive shocks.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockMagnitude {
    /// Replacement collateral model specifications, ordered by inventory position.
    CollateralAssumptions {
        /// Selected deals and notes, including unchanged replacements.
        changes: Vec<CollateralChange>,
    },
    /// Equity quote change on its native price basis.
    Equity(EquityDelivery),
    /// Frozen FX pair shock and cross-rate comparison outcomes.
    Fx(FxDelivery),
    /// Refit of original observations or a recovery assignment.
    HazardReplay {
        /// Selected replay basis and any absolute fractional recovery.
        action: crate::HazardAction,
    },
    /// One requested size applied to a whole curve or instrument selection.
    /// Volatility surfaces retain the selected quotes in [`Self::VolBucket`].
    Uniform {
        /// Shock size in `unit`.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
    /// Triangular key-rate bump centred on one curve knot, emitted once per
    /// moved knot of a discount or projection curve node shock.
    KeyRate {
        /// Knot time the bump is centred on, in years on the curve's own time
        /// axis.
        time_years: f64,
        /// Bump size delivered at that knot, in `unit`. Under
        /// `TenorMatchMode::Interpolate` this is the value at the knot's time
        /// of the shock curve through the requested nodes.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
    /// Node shocks delivered in a single rebuild for hazard, CPI, commodity
    /// and volatility-index curves. The action retains both native states.
    Nodes {
        /// Requested `(tenor, size)` nodes in operation order.
        nodes: Vec<ShockNode>,
        /// Unit of every node `value`.
        unit: ShockUnit,
    },
    /// Parallel or filtered annual-sigma scaling on the exact selected source.
    VolBucket {
        /// Resolved source years. Omission selects every row, an empty list selects none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expiries_years: Option<Vec<f64>>,
        /// Exact secondary filter. Omission selects every column.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secondary: Option<crate::VolSurfaceFilter>,
        /// Native meaning of the secondary coordinates, even without a filter.
        axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis,
        /// Quote convention determining the units of annual sigma.
        quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType,
        /// On a flat surface the sole stored cell represents the whole level.
        flat: bool,
        /// Selected quotes in source row-major order. Empty for intentional nonselection.
        cells: Vec<VolCellChange>,
        /// Represented multiplier applied to the selected annual sigmas.
        factor: f64,
        /// Authored relative change in percentage points.
        value: f64,
        /// Relative percentage.
        unit: ShockUnit,
    },
    /// Direct base-correlation change for all uses of one source.
    BaseCorrelation {
        /// Exact credit-index owner in the candidate market.
        index_id: CurveId,
        /// Original roster, weight and hazard-role identity including the index ID.
        exposure_fingerprint: String,
        /// Construction identity of a fitted source. Absent for numeric inputs.
        fit_fingerprint: Option<String>,
        /// Qualified maturities, model fingerprints and original fit quote IDs.
        bindings: Vec<finstack_quant_core::market_data::term_structures::TrancheCorrelationBinding>,
        /// Requested detachments in bp. Null selects all, an empty list none.
        detachments_bp: Option<Vec<i32>>,
        /// Levels for each selected coordinate, including unchanged knots.
        levels: Vec<DetachmentChange>,
        /// Shock size in `unit`.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
}

/// Instrument parameter whose stored value was observed during application.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum InstrumentParameter {
    /// Relative signed-mark adjustment in decimal fraction units.
    PriceDecimal,
    /// Cumulative shift in basis points on an explicit settlement Z-spread.
    SpreadBp,
    /// Decimal default copula correlation.
    DefaultCopula,
}

/// Observed parameter transition at one selected inventory occurrence.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InstrumentOverrideEffect {
    /// Zero-based position of the top-level holding.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub root_index: usize,
    /// Exact identifier at the inventory position.
    pub root_id: String,
    /// Ordered leg identifiers from the root to the selected node, empty at the root.
    pub leg_path: Vec<String>,
    /// Parameter and unit of both observed values.
    pub parameter: InstrumentParameter,
    /// Override immediately before this action, absent for an unset slot.
    pub before: Option<f64>,
    /// Override immediately after this action, absent for an unset slot.
    pub after: Option<f64>,
}

/// What one applied shock was applied to.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "scope", rename_all = "snake_case", deny_unknown_fields)]
pub enum AppliedShockTarget {
    /// A resolved market-data target; the same value the shock contributed to
    /// [`ScenarioChangeManifest::market_targets`].
    Market {
        /// Concrete market-data target that was shocked.
        target: ScenarioMarketTarget,
    },
    /// Instruments of the supplied inventory mutated in place.
    Instruments {
        /// Zero-based inventory indices of the instruments the shock changed,
        /// ascending.
        #[serde(with = "finstack_quant_core::wire::counts")]
        #[schemars(with = "Vec<u32>")]
        indices: Vec<usize>,
        /// Ordered parameter observations, including valid identities.
        overrides: Vec<InstrumentOverrideEffect>,
    },
}

/// Level of a scalar market value immediately before and after a shock.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct LevelChange {
    /// Stored level before the shock, in the scalar's own units (the amount
    /// for a monetary price).
    pub before: f64,
    /// Stored level after the shock, in the same units.
    pub after: f64,
}

/// One shock the engine applied, in application order.
///
/// [`ScenarioChangeManifest`] says *which* targets changed (deduplicated, for
/// cache invalidation); this says *by how much*. A target shocked by several
/// effects has one entry per effect.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppliedShock {
    /// Market target or instruments the shock was applied to.
    pub applies_to: AppliedShockTarget,
    /// Size, unit and shape of the shock.
    pub shock: ShockMagnitude,
    /// Stored level before and after the shock.
    ///
    /// Present only for scalar price targets
    /// ([`ScenarioMarketTarget::EquityPrice`]), where both levels are read
    /// from the market context around the mutation. Absent for FX, curves,
    /// surfaces and instruments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_change: Option<LevelChange>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // schema-rejection-test: equity_price target `price_id`
    fn equity_price_target_uses_typed_spot_id() {
        let target = ScenarioMarketTarget::EquityPrice {
            spot_id: PriceId::new("AAPL-SPOT"),
        };
        let json = serde_json::to_value(&target).expect("serialize");
        assert_eq!(
            json,
            serde_json::json!({"kind": "equity_price", "spot_id": "AAPL-SPOT"})
        );
        let retired = serde_json::json!({"kind": "equity_price", "price_id": "AAPL-SPOT"});
        let err = serde_json::from_value::<ScenarioMarketTarget>(retired)
            .expect_err("retired price_id must be rejected");
        assert!(err.to_string().contains("price_id"), "{err}");
    }
}
