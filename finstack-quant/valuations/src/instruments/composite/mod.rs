//! Generic cross-asset composite and synthetic instruments.
//!
//! A composite stores self-contained
//! [`InstrumentJson`](crate::instruments::json_loader::InstrumentJson) legs and an
//! immutable resolved-quantity state. Pricing, risk, scenarios, and history
//! use those quantities exactly as stored. Only
//! [`CompositeSpec::initialize`](crate::instruments::composite::CompositeSpec::initialize), [`CompositeSpec::initialize_fixed`](crate::instruments::composite::CompositeSpec::initialize_fixed), or
//! [`CompositeInstrument::rebalance`](crate::instruments::composite::CompositeInstrument::rebalance) may calculate a new state.
//!
//! # Invariants
//!
//! - At least two legs; identifiers are unique within one composite.
//! - The same instrument identifier reused anywhere in the tree must carry an
//!   identical definition (content hash).
//! - Nesting depth is at most 8 (`MAX_COMPOSITE_DEPTH`); the full tree may
//!   contain at most 64 (`MAX_COMPOSITE_LEGS`) nodes.
//! - `capital` is a positive amount in `reporting_currency` and is the return
//!   denominator for one composite unit.
//! - Every resolved quantity is finite and non-zero (`q != 0.0`).
//!
//! # Weighting
//!
//! [`WeightingMethod`] converts each leg's signed `score` into a quantity only
//! at initialization or rebalance:
//!
//! - [`WeightingMethod::FixedQuantity`]: `quantity = score`.
//! - [`WeightingMethod::NotionalWeighted`]: allocate a target gross reporting-currency notional by absolute score, then divide by each
//!   leg's unit notional.
//! - [`WeightingMethod::MetricWeighted`]: scale so each leg's metric contribution tracks its (optionally neutralized) score relative to
//!   an anchor quantity.
//! - [`WeightingMethod::VolatilityWeighted`]: inverse annualized unit-P&L volatility versus an anchor quantity.
//! - [`WeightingMethod::UserDefined`]: one scalar expression per leg, evaluated against reporting-currency value, FX, optional notional,
//!   required metrics, and optional unit-P&L volatility.
//!
//! # History
//!
//! [`history()`](fn@crate::instruments::composite::history) and [`history_from_spec`] walk strictly increasing dated market snapshots.
//! Warmup observations are visible to dynamic weighting but are not emitted.
//! Each output row values the state held *into* that close. A scheduled
//! rebalance is close-effective: the row still reports pre-trade P&L, then the
//! next interval opens at the post-trade value. The principal change is
//! external financing, not investment P&L.
//!
//! Period return is `pnl / capital`. The chained `return_index` starts at
//! `100` on the first output row (`pnl`, cashflows, and period return are
//! then zero).
//!
//! # Conventions
//!
//! - Value, additive risk, cashflows, P&L, and capital are reported in
//!   `reporting_currency`; FX conversion uses the market's required FX matrix
//!   on the valuation or cashflow date.
//! - Primitive exposure reports accept only metrics declared linear and compatible by the producing owners.
//!   Signed quantities and reporting FX apply to each monetary carry or theta
//!   component. The realized calendar horizon must agree across legs and is
//!   reported once as `theta_period_days`. A degenerate carry split on any
//!   leg flags the entire split.
//! - Historical VaR and expected shortfall use the joint P&L distribution of
//!   the resolved book, including FX translation inside each scenario. Supply
//!   market history with the pricing options.
//! - Linear breakeven uses net carry divided by the negative net sensitivity
//!   in the target's quote units. The sensitivity must have a common monetary
//!   basis and a nonzero net exposure. These whole-position measures have no
//!   allocation in the primitive exposure report.
//! - Composite instruments do not emit their own contractual cashflows; history
//!   cashflows are the quantity-scaled primitive cashflows on `(start, end]`.
//!
//! # Examples
//!
//! ```
//! use finstack_quant_core::market_data::context::MarketContext;
//! use finstack_quant_valuations::instruments::Instrument;
//! use finstack_quant_valuations::instruments::composite::CompositeInstrument;
//! use time::macros::date;
//!
//! let composite = CompositeInstrument::example()?;
//! assert_eq!(composite.id(), "COMPOSITE-EXAMPLE");
//!
//! let value = composite.value(&MarketContext::new(), date!(2025 - 01 - 02))?;
//! assert!((value.amount() - 10.0).abs() < 1.0e-9);
//!
//! let primitives = composite.flatten_primitives()?;
//! assert_eq!(primitives.len(), 2);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! # See Also
//!
//! - [`CompositeSpec`] for the unresolved definition and weighting policy
//! - [`CompositeInstrument`] for the priceable resolved state
//! - [`history()`](fn@crate::instruments::composite::history) / [`history_from_spec`] for dated total-return and rebalance history
//! - [`crate::instruments::Instrument`] for generic pricing and metric dispatch
//!
//! # References
//!
//! - DV01-neutral curve trades and duration scaling:
//!   `docs/REFERENCES.md#tuckman-serrat-fixed-income`

mod history;
mod instrument;
mod reporting;
mod spec;
mod spec_support;
#[cfg(test)]
mod tests;

pub use history::{CompositeHistoryRow, history, history_from_spec, history_to_table};
pub use instrument::CompositeInstrument;
pub use reporting::{CompositeRebalanceResult, CompositeTrade};
pub use spec::CompositeSpec;
pub use spec_support::{
    CompositeLegSpec, CompositeMarketObservation, CompositeSettledCashflow, CompositeState,
    MAX_COMPOSITE_DEPTH, MAX_COMPOSITE_LEGS, RebalanceRule, WeightingMethod,
};
pub(crate) use spec_support::{IntervalCashflowContext, cashflows_between, validate_history};
