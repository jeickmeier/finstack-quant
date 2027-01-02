//! Effects the adapters hand to the engine.

use crate::warning::Warning;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::MarketBump;
use finstack_quant_core::market_data::context::CurveStorage;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::money::fx::FxMatrix;
use finstack_quant_core::types::CurveId;
use std::sync::Arc;

/// Market change or warning an adapter produces for one operation, collected
/// before mutation.
///
/// Adapter modules translate a market [`OperationSpec`](crate::OperationSpec) into a
/// `Vec<ScenarioEffect>`; the engine then applies them to the mutable
/// [`ExecutionContext`](crate::ExecutionContext).
pub(crate) enum ScenarioEffect {
    /// Market-data bump applied to the context.
    MarketBump(MarketBump),
    /// Price-scalar percentage bump, qualified by its market collection.
    PriceBump {
        /// Price-scalar identifier.
        id: CurveId,
        /// Checked before-and-after state on one per-share price basis.
        delivery: crate::EquityDelivery,
    },
    /// Structured warning recorded on the application report.
    Warning(Warning),
    /// Replace a curve in the market (discount, forward, hazard, inflation, or vol-index).
    UpdateCurve(CurveStorage),
    /// Publish the native surface validated by the volatility adapter.
    UpdateVolSurface {
        surface: Arc<VolSurface>,
        shock: Box<crate::ShockMagnitude>,
    },
    /// Publish the bumped FX matrix validated by the FX adapter.
    UpdateFx {
        fx: Arc<FxMatrix>,
        base: Currency,
        quote: Currency,
        delivery: crate::FxDelivery,
    },
}

impl std::fmt::Debug for ScenarioEffect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MarketBump(bump) => f.debug_tuple("MarketBump").field(bump).finish(),
            Self::PriceBump { id, delivery } => f
                .debug_struct("PriceBump")
                .field("id", id)
                .field("delivery", delivery)
                .finish(),
            Self::Warning(warning) => f.debug_tuple("Warning").field(warning).finish(),
            Self::UpdateCurve(storage) => f.debug_tuple("UpdateCurve").field(storage).finish(),
            Self::UpdateVolSurface { surface, shock } => f
                .debug_struct("UpdateVolSurface")
                .field("surface", surface)
                .field("shock", shock)
                .finish(),
            Self::UpdateFx {
                base,
                quote,
                delivery,
                ..
            } => f
                .debug_struct("UpdateFx")
                .field("base", base)
                .field("quote", quote)
                .field("delivery", delivery)
                .finish(),
        }
    }
}
