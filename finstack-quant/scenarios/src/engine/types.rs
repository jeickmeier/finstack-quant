//! Execution context and scenario application report types.

use crate::spec::CurveKind;
use crate::warning::Warning;
use finstack_quant_core::contract::ContractError;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::types::{CurveId, PriceId};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentEnvelope;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use finstack_quant_valuations::recalibration::RecalibrationProvider;
use indexmap::IndexMap;

/// Execution context for scenario application.
///
/// Pins the mutable state a scenario can touch — market data, optional
/// statement models and instruments — together with the valuation date.
///
/// # Examples
/// ```
/// use finstack_quant_scenarios::ExecutionContext;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_statements::types::FinancialModelSpec;
/// use time::macros::date;
///
/// let mut market = MarketContext::new();
/// let plan = finstack_quant_core::dates::build_periods("2025Q1..Q1", None).expect("valid periods");
/// let mut model = FinancialModelSpec::new("demo", plan);
/// let as_of = date!(2025 - 01 - 01);
/// let ctx = ExecutionContext {
///     market: &mut market,
///     model: Some(&mut model),
///     instruments: None,
///     calendar: None,
///     as_of,
/// };
///
/// assert_eq!(ctx.as_of, as_of);
/// ```
pub struct ExecutionContext<'a> {
    /// Market data context (curves, surfaces, FX, etc.).
    pub market: &'a mut finstack_quant_core::market_data::context::MarketContext,

    /// Optional financial statements model.
    ///
    /// Statement forecast operations and rate bindings require this to be
    /// `Some`; market-only scenarios can pass `None`.
    pub model: Option<&'a mut FinancialModelSpec>,

    /// Optional vector of instruments for price/spread shocks and carry calculations.
    pub instruments: Option<&'a mut Vec<Box<dyn Instrument>>>,

    /// Optional holiday calendar for calendar-aware tenor calculations.
    pub calendar: Option<&'a dyn finstack_quant_core::dates::HolidayCalendar>,

    /// Valuation date operations reference.
    pub as_of: finstack_quant_core::dates::Date,
}

/// Read-only ParCDS delivery settings threaded through effect generation.
pub(crate) struct HazardApplyEnv<'a> {
    /// Quote-recalibration service shared by this immutable scenario batch.
    pub provider: &'a dyn RecalibrationProvider,
    /// Dependency snapshots against which each current hazard recipe was calibrated.
    pub source_markets: Option<
        &'a IndexMap<
            CurveId,
            std::sync::Arc<finstack_quant_core::market_data::context::MarketContext>,
        >,
    >,
}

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
    /// Wire kind of the target and, for a curve, its curve-family label, as
    /// used by the report's table projections.
    fn table_kind(&self) -> finstack_quant_core::Result<(&'static str, Option<String>)> {
        Ok(match self {
            Self::Curve { curve_kind, .. } => (
                "curve",
                Some(finstack_quant_core::wire::serde_label(curve_kind)?),
            ),
            Self::VolatilityIndex { .. } => ("volatility_index", None),
            Self::BaseCorrelation { .. } => ("base_correlation", None),
            Self::VolSurface { .. } => ("vol_surface", None),
            Self::EquityPrice { .. } => ("equity_price", None),
            Self::Fx { .. } => ("fx", None),
        })
    }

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
    pub(super) fn record_market_target(&mut self, target: ScenarioMarketTarget) {
        if !self.market_targets.contains(&target) {
            self.market_targets.push(target);
        }
    }

    pub(super) fn record_instrument_indices(&mut self, indices: impl IntoIterator<Item = usize>) {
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
        /// Surface grid expiries the shock was restricted to, in years, after
        /// snapping the requested tenors to the grid. Absent when every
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

/// Report from time roll-forward operation.
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::RollForwardReport;
/// use indexmap::IndexMap;
/// use time::macros::date;
///
/// let report = RollForwardReport {
///     old_date: date!(2025 - 01 - 01),
///     new_date: date!(2025 - 02 - 01),
///     days: 31,
///     instrument_carry: vec![],
///     total_carry: IndexMap::new(),
///     failed_instruments: vec![],
/// };
/// assert_eq!(report.days, 31);
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct RollForwardReport {
    /// Original as-of date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub old_date: finstack_quant_core::dates::Date,

    /// New as-of date after roll.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub new_date: finstack_quant_core::dates::Date,

    /// Calendar days between `old_date` and `new_date`.
    ///
    /// Always a calendar-day span, including under
    /// [`TimeRollMode::BusinessDays`](crate::TimeRollMode::BusinessDays):
    /// the target date is business-day adjusted, but the span back to
    /// `old_date` is still calendar days. Downstream ACT/365F annualization
    /// depends on this.
    #[serde(with = "finstack_quant_core::wire::signed_count")]
    #[schemars(with = "i32")]
    pub days: i64,

    /// Carry of each instrument over the roll, as `(instrument id, amount)`
    /// in input order, when instruments were supplied.
    ///
    /// One amount per instrument, in that instrument's PV currency:
    /// `PV(new_date) - PV(old_date) + period cash`, the valuations theta over
    /// the same window. Cash paid in another currency is converted at its
    /// payment-date FX rate. An instrument whose last payment falls inside
    /// the roll is valued at that date. The roll records crossed coupon
    /// fixings with existing observations taking priority, where theta keeps
    /// the opening projection; that is the one input in which the two differ.
    pub instrument_carry: Vec<(String, finstack_quant_core::money::Money)>,

    /// Sum of `instrument_carry` per PV currency, with no cross-currency
    /// conversion.
    pub total_carry: IndexMap<Currency, finstack_quant_core::money::Money>,
    /// Instruments whose carry calculation failed but did not abort the roll.
    pub failed_instruments: Vec<(String, String)>,
}

/// Report describing what happened during [`crate::ScenarioEngine::apply`].
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::ApplicationReport;
///
/// let report = ApplicationReport {
///     operations_applied: 3,
///     user_operations: 1,
///     expanded_operations: 3,
///     changes: Default::default(),
///     applied_shocks: vec![],
///     warnings: vec![],
///     meta: None,
///     time_roll: None,
/// };
///
/// assert_eq!(report.operations_applied, 3);
/// assert_eq!(report.user_operations, 1);
/// assert_eq!(report.expanded_operations, 3);
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplicationReport {
    /// Number of effects successfully applied to the execution context.
    ///
    /// One user-level operation can produce zero, one, or many effects after
    /// hierarchy expansion and target resolution. This low-level effect count
    /// is therefore not an operation-coverage ratio; inspect `changes` and
    /// `warnings` to determine which targets changed or were skipped.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub operations_applied: usize,
    /// Number of user-provided `OperationSpec` entries in the scenario
    /// (before hierarchy expansion and deduplication).
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub user_operations: usize,
    /// Number of direct (non-hierarchy) operations produced after hierarchy
    /// expansion and resolution-mode deduplication. No-match expansion and
    /// deduplication can make this smaller than `user_operations`. Because
    /// `operations_applied` counts effects rather than operations, the two
    /// counters are not directly comparable.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub expanded_operations: usize,

    /// Authoritative metadata describing the state changed by applied effects.
    pub changes: ScenarioChangeManifest,

    /// Size of every market and instrument shock applied, in application
    /// order: one entry per accepted effect, so the entries reconcile with
    /// [`changes`](Self::changes) (every market target named there appears
    /// here at least once, and the instrument indices here union to
    /// `changes.changed_instrument_indices`).
    ///
    /// Statement-forecast operations, rate bindings and the time roll are not
    /// listed. Empty when the scenario applied no market or instrument shock,
    /// and on reports deserialized from JSON written before this field
    /// existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied_shocks: Vec<AppliedShock>,

    /// Structured warnings generated during application (non-fatal).
    pub warnings: Vec<Warning>,

    /// Audit stamp describing the numeric mode, rounding context, and FX
    /// policy under which the scenario was applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<finstack_quant_core::config::ResultsMeta>,

    /// Roll-forward report from the Phase 0 `TimeRollForward` operation,
    /// when the scenario contained one. Carries the per-instrument carry
    /// decomposition and the new valuation date; instruments whose valuation
    /// failed during the roll are also surfaced as
    /// [`Warning::TimeRollInstrumentFailed`] entries in `warnings`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_roll: Option<RollForwardReport>,
}

impl ApplicationReport {
    /// Number of nonfatal warnings emitted while applying the scenario.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.warnings.len()
    }

    /// Project one summary row of operation counts and change flags.
    ///
    /// Counts are signed 64-bit integers, capped at `i64::MAX`. The row
    /// records applied effects, user and expanded operations, warnings,
    /// the as-of and all-dirty flags, and the number of applied shocks.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let count = |name, n| {
            TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(n).unwrap_or(i64::MAX)]),
            )
        };
        let boolean = |name, value| TableColumn::new(name, TableColumnData::Boolean(vec![value]));
        let columns = vec![
            count("operations_applied", self.operations_applied),
            count("user_operations", self.user_operations),
            count("expanded_operations", self.expanded_operations),
            count("warning_count", self.warning_count()),
            boolean("as_of_changed", self.changes.as_of_changed),
            boolean("all_dirty", self.changes.all_dirty),
            count("shock_count", self.applied_shocks.len()),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project changed market targets in change-manifest order.
    ///
    /// Columns contain the target's wire kind, display identifier, and
    /// curve kind where applicable. All columns are nullable strings.
    ///
    /// # Errors
    ///
    /// Returns an error if a curve-kind label cannot be encoded or the
    /// projected columns fail table-envelope validation.
    pub fn to_changes_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let targets = &self.changes.market_targets;
        let mut kinds = Vec::with_capacity(targets.len());
        let mut ids = Vec::with_capacity(targets.len());
        let mut curve_kinds = Vec::with_capacity(targets.len());
        for target in targets {
            let (kind, curve_kind) = target.table_kind()?;
            kinds.push(Some(kind.to_owned()));
            ids.push(Some(target.id_label()));
            curve_kinds.push(curve_kind);
        }
        let columns = vec![
            TableColumn::new("kind", TableColumnData::NullableString(kinds)),
            TableColumn::new("id", TableColumnData::NullableString(ids)),
            TableColumn::new("curve_kind", TableColumnData::NullableString(curve_kinds)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project the applied shocks, one row per delivered size, in application order.
    ///
    /// A node shock rebuilt in one step ([`ShockMagnitude::Nodes`]) gives one
    /// row per requested node, and an instrument shock one row per changed
    /// inventory index; every other shock gives one row.
    ///
    /// Columns:
    /// - `shock_index` - zero-based position of the shock in
    ///   [`Self::applied_shocks`], shared by the rows it produced;
    /// - `scope` - `"market"` or `"instruments"`;
    /// - `target_kind`, `target_id`, `curve_kind` - the market target's wire
    ///   kind, identifier and curve family (null where not applicable);
    /// - `instrument_index` - zero-based inventory index for an instrument
    ///   shock, null for a market shock;
    /// - `shape` - the [`ShockMagnitude`] kind (`uniform`, `key_rate`, `nodes`,
    ///   `vol_bucket`, `detachment_bucket`);
    /// - `time_years` - knot time of a key-rate bump on the curve's own time
    ///   axis, null otherwise;
    /// - `tenor` - requested node tenor of a `nodes` shock, null otherwise;
    /// - `value` and `unit` - the delivered size and its unit (`bp`,
    ///   `percent`, `absolute`);
    /// - `level_before`, `level_after` - stored scalar level around a scalar
    ///   price shock, null otherwise.
    ///
    /// # Errors
    ///
    /// Returns an error if a label cannot be encoded, an inventory index
    /// exceeds `u32::MAX`, or the projected columns fail table-envelope
    /// validation.
    pub fn to_shocks_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let label = finstack_quant_core::wire::serde_label;
        let index = |value: usize| {
            u32::try_from(value).map_err(|_| {
                finstack_quant_core::Error::Validation("shock index exceeds u32::MAX".into())
            })
        };
        let mut shock_index = Vec::new();
        let mut scope = Vec::new();
        let mut target_kind = Vec::new();
        let mut target_id = Vec::new();
        let mut curve_kind = Vec::new();
        let mut instrument_index = Vec::new();
        let mut shape = Vec::new();
        let mut time_years = Vec::new();
        let mut tenor = Vec::new();
        let mut value = Vec::new();
        let mut unit = Vec::new();
        let mut level_before = Vec::new();
        let mut level_after = Vec::new();
        /// One delivered size: key-rate knot time, node tenor and value.
        struct Size {
            time_years: Option<f64>,
            tenor: Option<String>,
            value: f64,
        }
        /// One row target: market kind and curve family, or an inventory index.
        struct Target {
            scope: &'static str,
            kind: Option<String>,
            curve_kind: Option<String>,
            instrument_index: Option<u32>,
        }
        let size = |time_years, tenor, value| Size {
            time_years,
            tenor,
            value,
        };
        for (position, shock) in self.applied_shocks.iter().enumerate() {
            let (shock_shape, sizes) = match &shock.shock {
                ShockMagnitude::Uniform { value, .. } => {
                    ("uniform", vec![size(None, None, *value)])
                }
                ShockMagnitude::KeyRate {
                    time_years, value, ..
                } => ("key_rate", vec![size(Some(*time_years), None, *value)]),
                ShockMagnitude::Nodes { nodes, .. } => (
                    "nodes",
                    nodes
                        .iter()
                        .map(|node| size(None, Some(node.tenor.clone()), node.value))
                        .collect(),
                ),
                ShockMagnitude::VolBucket { value, .. } => {
                    ("vol_bucket", vec![size(None, None, *value)])
                }
                ShockMagnitude::DetachmentBucket { value, .. } => {
                    ("detachment_bucket", vec![size(None, None, *value)])
                }
            };
            let shock_unit = match &shock.shock {
                ShockMagnitude::Uniform { unit, .. }
                | ShockMagnitude::KeyRate { unit, .. }
                | ShockMagnitude::Nodes { unit, .. }
                | ShockMagnitude::VolBucket { unit, .. }
                | ShockMagnitude::DetachmentBucket { unit, .. } => label(unit)?,
            };
            let (id, targets) = match &shock.applies_to {
                AppliedShockTarget::Market { target } => {
                    let (kind, family) = target.table_kind()?;
                    (
                        Some(target.id_label()),
                        vec![Target {
                            scope: "market",
                            kind: Some(kind.to_owned()),
                            curve_kind: family,
                            instrument_index: None,
                        }],
                    )
                }
                AppliedShockTarget::Instruments { indices } => (
                    None,
                    indices
                        .iter()
                        .map(|&i| {
                            Ok(Target {
                                scope: "instruments",
                                kind: None,
                                curve_kind: None,
                                instrument_index: Some(index(i)?),
                            })
                        })
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?,
                ),
            };
            for target in &targets {
                for row in &sizes {
                    shock_index.push(index(position)?);
                    scope.push(target.scope.to_owned());
                    target_kind.push(target.kind.clone());
                    target_id.push(id.clone());
                    curve_kind.push(target.curve_kind.clone());
                    instrument_index.push(target.instrument_index);
                    shape.push(shock_shape.to_owned());
                    time_years.push(row.time_years);
                    tenor.push(row.tenor.clone());
                    value.push(row.value);
                    unit.push(shock_unit.clone());
                    level_before.push(shock.level_change.map(|level| level.before));
                    level_after.push(shock.level_change.map(|level| level.after));
                }
            }
        }
        let columns = vec![
            TableColumn::new("shock_index", TableColumnData::UInt32(shock_index)),
            TableColumn::new("scope", TableColumnData::String(scope)),
            TableColumn::new("target_kind", TableColumnData::NullableString(target_kind)),
            TableColumn::new("target_id", TableColumnData::NullableString(target_id)),
            TableColumn::new("curve_kind", TableColumnData::NullableString(curve_kind)),
            TableColumn::new(
                "instrument_index",
                TableColumnData::NullableUInt32(instrument_index),
            ),
            TableColumn::new("shape", TableColumnData::String(shape)),
            TableColumn::new("time_years", TableColumnData::NullableFloat64(time_years)),
            TableColumn::new("tenor", TableColumnData::NullableString(tenor)),
            TableColumn::new("value", TableColumnData::Float64(value)),
            TableColumn::new("unit", TableColumnData::String(unit)),
            TableColumn::new(
                "level_before",
                TableColumnData::NullableFloat64(level_before),
            ),
            TableColumn::new("level_after", TableColumnData::NullableFloat64(level_after)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project time-roll carry, one row per instrument.
    ///
    /// Rows follow the stored instrument order. The `amount` column contains
    /// the instrument's carry in its PV currency, named by `currency`.
    /// A report without a time roll has no rows and retains its schema.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_carry_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut ids = Vec::new();
        let mut amounts = Vec::new();
        let mut currencies = Vec::new();
        if let Some(roll) = &self.time_roll {
            for (instrument_id, money) in &roll.instrument_carry {
                ids.push(instrument_id.clone());
                amounts.push(money.amount());
                currencies.push(money.currency().to_string());
            }
        }
        let columns = vec![
            TableColumn::new("instrument_id", TableColumnData::String(ids)),
            TableColumn::new("amount", TableColumnData::Float64(amounts)),
            TableColumn::new("currency", TableColumnData::String(currencies)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project the nonfatal warnings, one row per warning, in emission order.
    ///
    /// Columns: `kind` (the warning's wire tag, see [`Warning::kind`]),
    /// `target` (the identifier it is about, see [`Warning::target`]; null
    /// when it names no single object) and `message` (its display text).
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_warnings_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let warnings = &self.warnings;
        let columns = vec![
            TableColumn::new(
                "kind",
                TableColumnData::String(warnings.iter().map(|w| w.kind().to_owned()).collect()),
            ),
            TableColumn::new(
                "target",
                TableColumnData::NullableString(
                    warnings
                        .iter()
                        .map(|w| w.target().map(str::to_owned))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "message",
                TableColumnData::String(warnings.iter().map(ToString::to_string).collect()),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// The valuation date that holds after this scenario.
    ///
    /// A `TimeRollForward` operation rebases the market, so a re-valuation of the
    /// shocked market must use [`RollForwardReport::new_date`]; a scenario without
    /// a roll leaves the valuation date alone.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date the scenario was applied at, returned unchanged
    ///   when the scenario contained no time roll.
    #[must_use]
    pub fn effective_as_of(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::dates::Date {
        self.time_roll.as_ref().map_or(as_of, |roll| roll.new_date)
    }
}

/// Encode an instrument inventory as canonical envelopes, in input order.
///
/// This is the encoding [`ApplicationEnvelope::from_contexts`] uses for its
/// `instruments` field; host bindings call it to return shocked copies without
/// serializing the whole envelope.
///
/// # Arguments
///
/// * `inventory` - Instruments to encode, typically the shocked copies left in
///   [`ExecutionContext::instruments`] after [`crate::ScenarioEngine::apply`].
///
/// # Errors
///
/// Returns a serialization error naming the instrument when an instrument does
/// not support its canonical JSON serializer (custom instruments).
pub fn instrument_envelopes(
    inventory: &[Box<dyn Instrument>],
) -> serde_json::Result<Vec<InstrumentEnvelope>> {
    inventory
        .iter()
        .map(|instrument| {
            instrument_json_of(instrument.as_ref())
                .map(InstrumentEnvelope::new)
                .ok_or_else(|| {
                    <serde_json::Error as serde::ser::Error>::custom(format!(
                        "Instrument '{}' does not support canonical serialization",
                        instrument.id()
                    ))
                })
        })
        .collect()
}

/// JSON envelope returned after applying a scenario to market data and,
/// optionally, a financial model. Load a persisted envelope with
/// [`ApplicationResult::from_json`] to validate the nested model.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplicationEnvelope {
    /// Mutated market context.
    pub market: serde_json::Value,
    /// Mutated financial model in declaration order, when a model was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<FinancialModelSpec>,
    /// Mutated instruments in input order, encoded as canonical envelopes.
    /// Absent when no inventory was supplied; an empty inventory stays empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruments: Option<Vec<InstrumentEnvelope>>,
    /// Canonical application counters, change manifest, warnings and policy stamp.
    pub report: ApplicationReport,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplicationEnvelopeWire<'a> {
    market: serde_json::Value,
    // Leave the original bytes available to the strict model loader.
    #[serde(borrow)]
    model: Option<&'a serde_json::value::RawValue>,
    instruments: Option<Vec<InstrumentEnvelope>>,
    report: ApplicationReport,
}

fn decode_application_model(
    model: Option<&serde_json::value::RawValue>,
) -> Result<Option<FinancialModelSpec>, ContractError> {
    model
        .map(|model| FinancialModelSpec::from_json(model.get()))
        .transpose()
}

impl<'de> serde::Deserialize<'de> for ApplicationEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire: ApplicationEnvelopeWire<'_> = serde::Deserialize::deserialize(deserializer)?;
        let model = decode_application_model(wire.model).map_err(serde::de::Error::custom)?;
        Ok(Self {
            market: wire.market,
            model,
            instruments: wire.instruments,
            report: wire.report,
        })
    }
}

/// Owned, typed outcome of applying a scenario to its input contexts.
///
/// This result holds live instrument objects, including custom implementations.
/// Use [`ApplicationEnvelope`] to serialize a result whose instruments support
/// canonical encoding.
pub struct ApplicationResult {
    /// Mutated market context.
    pub market: MarketContext,
    /// Validated financial model, if supplied with the scenario.
    pub model: Option<FinancialModelSpec>,
    /// Mutated instrument inventory in input order, if supplied.
    pub instruments: Option<Vec<Box<dyn Instrument>>>,
    /// Application counters, changes, warnings, and policy stamp.
    pub report: ApplicationReport,
}

/// Failure reconstructing runtime state from an application envelope.
#[derive(Debug, thiserror::Error)]
pub enum ApplicationEnvelopeError {
    /// The envelope or its market context failed to decode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An instrument envelope could not be materialized.
    #[error(transparent)]
    Instrument(#[from] finstack_quant_core::Error),
    /// The statement model failed strict contract validation.
    #[error(transparent)]
    Model(#[from] ContractError),
}

impl ApplicationEnvelope {
    /// Build an envelope from a report and mutated contexts.
    ///
    /// # Errors
    ///
    /// Returns a serialization error if the market cannot be encoded as JSON
    /// or an instrument does not support canonical serialization.
    ///
    /// # Arguments
    ///
    /// * `report` - Application report whose counters, warnings, and change
    ///   manifest are copied into the envelope.
    /// * `market` - Mutated market context.
    /// * `model` - Optional mutated statement model when present.
    /// * `instruments` - Optional mutated inventory in input order. Every
    ///   instrument must support its canonical JSON serializer; unsupported
    ///   custom instruments return a serialization error.
    pub fn from_contexts(
        report: ApplicationReport,
        market: &MarketContext,
        model: Option<&FinancialModelSpec>,
        instruments: Option<&[Box<dyn Instrument>]>,
    ) -> serde_json::Result<Self> {
        Ok(Self {
            market: serde_json::to_value(market)?,
            model: model.cloned(),
            instruments: instruments.map(instrument_envelopes).transpose()?,
            report,
        })
    }
}

impl ApplicationResult {
    /// Load the market, validated model, and inventory from scenario result JSON.
    ///
    /// An omitted inventory stays absent, and an explicitly empty inventory
    /// stays present. Instruments and model nodes retain their original order.
    ///
    /// # Arguments
    ///
    /// * `json` - Canonical scenario application envelope, with optional model
    ///   and instrument inventory objects and the resulting market and report.
    ///
    /// # Errors
    ///
    /// Returns [`ApplicationEnvelopeError`] when the envelope or market is
    /// malformed, an instrument cannot be materialized, or the model fails
    /// strict contract validation.
    pub fn from_json(json: &str) -> Result<Self, ApplicationEnvelopeError> {
        let wire: ApplicationEnvelopeWire<'_> = serde_json::from_str(json)?;
        let instruments = wire
            .instruments
            .map(|items| {
                items
                    .into_iter()
                    .map(InstrumentEnvelope::into_boxed)
                    .collect::<finstack_quant_core::Result<Vec<_>>>()
            })
            .transpose()?;
        let market = serde_json::from_value(wire.market)?;
        let model = decode_application_model(wire.model)?;
        Ok(Self {
            market,
            model,
            instruments,
            report: wire.report,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn effective_as_of_is_the_rolled_date_only_when_the_scenario_rolled() {
        let requested = time::macros::date!(2025 - 01 - 01);
        let mut report = ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: vec![],
            warnings: vec![],
            meta: None,
            time_roll: None,
        };
        assert_eq!(report.effective_as_of(requested), requested);
        report.time_roll = Some(RollForwardReport {
            old_date: requested,
            new_date: time::macros::date!(2025 - 02 - 03),
            days: 33,
            instrument_carry: vec![],
            total_carry: indexmap::IndexMap::new(),
            failed_instruments: vec![],
        });
        assert_eq!(
            report.effective_as_of(requested),
            time::macros::date!(2025 - 02 - 03)
        );
    }

    use super::*;

    #[test]
    fn application_envelope_preserves_inventory_presence() {
        for inventory in [None, Some(&[][..])] {
            let report = ApplicationReport {
                operations_applied: 0,
                user_operations: 0,
                expanded_operations: 0,
                changes: Default::default(),
                applied_shocks: vec![],
                warnings: vec![],
                meta: None,
                time_roll: None,
            };
            let envelope =
                ApplicationEnvelope::from_contexts(report, &MarketContext::new(), None, inventory)
                    .expect("serializable context");
            let json = serde_json::to_string(&envelope).expect("serializable envelope");
            let state = ApplicationResult::from_json(&json).expect("valid context");
            assert_eq!(
                state.instruments.as_ref().map(Vec::len),
                inventory.map(<[_]>::len)
            );
            assert!(state.model.is_none());
        }
    }

    #[test]
    fn application_envelope_preserves_the_statement_contract_error() {
        let report = ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: vec![],
            warnings: vec![],
            meta: None,
            time_roll: None,
        };
        let envelope =
            ApplicationEnvelope::from_contexts(report, &MarketContext::new(), None, None)
                .expect("serializable context");
        let mut document = serde_json::to_value(envelope).expect("serializable envelope");
        document["model"] = serde_json::json!({});
        let json = document.to_string();

        assert!(matches!(
            ApplicationResult::from_json(&json),
            Err(ApplicationEnvelopeError::Model(ContractError::Report(report)))
                if report.diagnostics.iter().any(|diagnostic| {
                    diagnostic.code == "contract/version-missing"
                        && diagnostic.pointer.as_deref() == Some("/schema_version")
                })
        ));
        let error = serde_json::from_str::<ApplicationEnvelope>(&json)
            .expect_err("the envelope decoder also validates its model");
        assert!(
            error.to_string().contains("missing contract version"),
            "{error}"
        );
    }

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
