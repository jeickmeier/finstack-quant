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

/// Size and shape of one applied shock.
///
/// Sizes are the shock as requested on the (hierarchy-expanded) operation, in
/// that operation's own quote space, with the resolved location where the
/// engine produced one. Delivery adjustments that change how the request
/// reaches the market object — solve-to-par recalibration, first-order hazard
/// shifts, clamping — are reported in [`ApplicationReport::warnings`], not
/// here.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockMagnitude {
    /// One size applied to the whole target: a parallel curve or surface
    /// shift, or the shock to a scalar price, an FX rate or a set of
    /// instruments.
    Uniform {
        /// Shock size in `unit`.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
    /// Triangular key-rate bump centred on one curve knot, emitted once per
    /// moved knot of a discount, forward or inflation curve node shock.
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
    /// Node shocks delivered by rebuilding the curve in one step (par-CDS,
    /// commodity and volatility-index node shocks). Lists the nodes
    /// as requested; the rebuilt curve is not echoed.
    Nodes {
        /// Requested `(tenor, size)` nodes in operation order.
        nodes: Vec<ShockNode>,
        /// Unit of every node `value`.
        unit: ShockUnit,
    },
    /// Volatility-surface bucket shock.
    VolBucket {
        /// Surface grid expiries the shock was restricted to, in years. Each
        /// requested tenor matched a grid expiry exactly. Absent when every
        /// expiry is shocked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expiries_years: Option<Vec<f64>>,
        /// Strikes the shock was restricted to. Absent when every strike is
        /// shocked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        strikes: Option<Vec<f64>>,
        /// Shock size in `unit`.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
    /// Base-correlation shock restricted to detachment points.
    DetachmentBucket {
        /// Detachment points the shock was restricted to, in basis points
        /// (`300` = 3%), as supplied on the operation.
        detachments_bp: Vec<i32>,
        /// Shock size in `unit`.
        value: f64,
        /// Unit of `value`.
        unit: ShockUnit,
    },
}

/// What one applied shock was applied to.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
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
