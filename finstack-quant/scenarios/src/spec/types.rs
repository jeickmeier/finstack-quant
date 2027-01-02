//! Curve kind, tenor-match, time-roll, and rate-binding specification types.

use super::validation::check_id;
#[cfg(doc)]
use crate::OperationSpec;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::types::{CurveId, IndexId};
use finstack_quant_statements::types::NodeId;
use serde::{Deserialize, Serialize};

/// Identifies which family of curve an operation targets.
///
/// These variants map to the market data collections exposed by
/// `finstack_quant_core::market_data::context::MarketContext`.
/// They also determine which quoting and interpolation conventions apply when
/// downstream helpers extract rates or apply node shocks.
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::CurveKind;
///
/// let kind = CurveKind::Discount;
/// assert_eq!(format!("{:?}", kind), "Discount");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CurveKind {
    /// Discount factor curve.
    Discount,
    /// Forward rate curve.
    #[serde(rename = "forward")]
    Forward,
    /// Credit Par CDS curve (bumping spreads)
    #[serde(rename = "par_cds")]
    ParCDS,
    /// Direct additive annual intensity in bp. No CDS conversion or refit.
    HazardIntensity,
    /// Inflation index curve.
    Inflation,
    /// Commodity forward [`PriceCurve`](finstack_quant_core::market_data::term_structures::PriceCurve).
    ///
    /// Price shocks use [`OperationSpec::CommodityCurveParallelPct`] or
    /// [`OperationSpec::CommodityCurveNodePct`].
    Commodity,
}

/// Exact secondary-axis coordinates for a stored annual volatility grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolSurfaceFilter {
    /// Must match the surface, including for an empty selection.
    pub axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis,
    /// Absolute strikes in quoted underlying units or reference tenors in years.
    /// Every value must be a distinct stored coordinate. An empty list selects none.
    pub values: Vec<f64>,
}

/// Strategy for aligning node shocks with the original source grid.
///
/// A node label selects an exact ISO date (`2026-01-15`), a native coordinate
/// (`time:0.25`, signed for rate factors relative to the conditioning
/// reference), or an unadjusted tenor from a named origin
/// (`2025-01-15+1Y`). A tenor alone uses the selected curve's base date and
/// no business-day adjustment, except for a par-CDS quote tenor which uses
/// its calibration rule. A zero tenor is invalid. Use `time:0` to select an
/// actual commodity or volatility-index origin pillar. Discount and forward
/// coordinates are differences on the original source clock from the current
/// conditioning reference. CPI and price coordinates use original source time.
/// No approximate-year alias or nearest-knot matching is performed.
///
/// [`TenorMatchMode::Exact`] requires each requested tenor to coincide with an
/// eligible original pillar and moves only that pillar by the node's size.
/// Repeated targets are invalid, including aliases for the same pillar.
///
/// [`TenorMatchMode::Interpolate`] reads the nodes as a **shock curve in
/// time**: linear in time between adjacent requested tenors, flat before the
/// first and after the last. Every native pillar of the target curve moves by
/// the shock curve's value at that pillar's time, in the coordinate each kind
/// shocks (continuous zero rate for discount and forward curves, annual CPI
/// growth for inflation, par spread quotes for par-CDS, ending intensity
/// parameters for hazard intensity, relative price for
/// commodity, absolute points for volatility index). A pillar exactly at a
/// requested tenor moves by that node's size; a pillar between two requested
/// tenors `t₁ < t < t₂` moves by `s₁ + (s₂ − s₁)(t − t₁)/(t₂ − t₁)`. A single
/// node is therefore a parallel shift, and any steepener, flattener or twist
/// applies as written. Equal-size requests resolving to the same coordinate
/// coalesce. Conflicting sizes are invalid. Between pillars the curve follows its own
/// interpolation of the moved pillars, so a requested tenor that is not a
/// pillar is not guaranteed to move by exactly its size where the shock
/// curve has a kink between two pillars. A requested tenor outside the
/// pillar range emits [`Warning::TenorExtrapolated`](crate::warning::Warning::TenorExtrapolated).
/// An inflation curve's base CPI and a par-CDS curve's origin have no pillar
/// to move.
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::TenorMatchMode;
///
/// let mode = TenorMatchMode::Interpolate;
/// assert_eq!(format!("{:?}", mode), "Interpolate");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TenorMatchMode {
    /// Match exact pillar only (errors if not found).
    Exact,
    /// Move every pillar by a shock curve through the requested nodes.
    Interpolate,
}

/// Explicit civil date or positive tenor plus one final adjustment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeRollMode {
    /// Exact YYYY-MM-DD civil date, unadjusted.
    ExactDate,
    /// Calendar tenor, unadjusted.
    CalendarDays,
    /// Modified Following on weekends only.
    WeekendsOnlyModifiedFollowing,
    /// Following on the required execution calendar.
    Following,
    /// Modified Following on the required execution calendar.
    ModifiedFollowing,
    /// Preceding on the required execution calendar.
    Preceding,
    /// Modified Preceding on the required execution calendar.
    ModifiedPreceding,
}

/// Publication policy for observations crossed during a roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RollFixings {
    /// Keep the opening snapshot and earlier hypothetical observations.
    Preserve,
    /// Realize newly required raw opening projections as labelled model observations.
    Project,
}

/// Treatment of the calibrated numeric expiry axes during a roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RollVolatility {
    /// Keep original calibration clocks. Dated pricing requires an eligible source.
    Preserve,
    /// Hold quoted volatility at each remaining tenor. Re-anchor clocks that
    /// match the opening date, retaining numeric axes, basis and context.
    ConstantTenor,
}

/// Elected horizon CDS refit and its dated survival-equivalence budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HazardRoll {
    /// Exact original hazard curve with its immutable calibration recipe.
    pub hazard_id: CurveId,
    /// Exact discount dependency in the original and conditioned markets.
    pub discount_curve_id: CurveId,
    /// Last inclusive date to qualify, covering all surviving pillars and intended uses.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end_date: finstack_quant_core::dates::Date,
    /// Maximum absolute difference of dimensionless cumulative hazards.
    pub max_abs_error: f64,
    /// Maximum number of civil dates to check, including both endpoints.
    pub max_days: u32,
}

/// Complete policy for an advancing scenario roll.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeRollPolicy {
    /// Treatment of newly released observations.
    pub fixings: RollFixings,
    /// Treatment of volatility expiry clocks.
    pub volatility: RollVolatility,
    /// Measure optional inventory carry before any later shocks.
    pub carry: bool,
    /// Ordered horizon requotes. An empty list leaves conditioned intensities in place.
    pub hazard_rolls: Vec<HazardRoll>,
}

/// Financial source for a statement assumption. A projection identifies both
/// the contractual index and its elected projection evaluator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RateSource {
    /// Discount factors of the named pillar-based or analytic discount source.
    Discount {
        /// Exact discounting source identifier.
        curve_id: CurveId,
    },
    /// The requested index's projection factors.
    Projection {
        /// Exact projection identifier, including a registered overnight role.
        curve_id: CurveId,
        /// Exact contractual index, without a fixing-series prefix.
        index_id: IndexId,
    },
}

impl RateSource {
    /// Exact identifier of the elected evaluator.
    pub fn get_curve_id(&self) -> &CurveId {
        match self {
            Self::Discount { curve_id } | Self::Projection { curve_id, .. } => curve_id,
        }
    }
}

/// Bind an annual decimal rate for one resolved interval to an existing
/// scalar forecast series. Endpoint factors use the source curve clock.
/// Only the output quote uses the requested day count and compounding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateBindingSpec {
    /// Exact scalar statement node to receive the rate.
    pub node_id: NodeId,
    /// Typed factor source and any contractual index association.
    pub source: RateSource,
    /// Resolved start of the accrual interval. No business-day adjustments are applied.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Resolved end of the accrual interval, strictly after start.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
    /// Annual decimal quote convention.
    pub compounding: Compounding,
    /// Convention for the positive output accrual fraction.
    pub day_count: DayCount,
    /// Calendar or coupon context required by the elected output convention.
    #[serde(default)]
    pub context: DayCountContextState,
}

impl RateBindingSpec {
    /// Check identifiers, dates and quote basis without requiring a market.
    ///
    /// # Errors
    ///
    /// Rejects blank or padded identifiers, a missing required calendar or
    /// coupon convention, reversed or equal dates and nonpositive accrual.
    pub fn validate(&self) -> crate::Result<()> {
        check_id(self.node_id.as_str(), "node_id")?;
        check_id(self.source.get_curve_id().as_str(), "curve_id")?;
        if let RateSource::Projection { index_id, .. } = &self.source {
            finstack_quant_core::market_data::fixings::validate_fixing_index_id(index_id.as_str())?;
        }
        self.accrual().map(|_| ())
    }

    pub(crate) fn accrual(&self) -> crate::Result<f64> {
        if self.start >= self.end {
            return Err(crate::Error::Validation(
                "RateBinding start must precede end".into(),
            ));
        }
        let accrual = self
            .day_count
            .year_fraction(self.start, self.end, self.context.to_ctx()?)?;
        if !accrual.is_finite() || accrual <= 0.0 {
            return Err(crate::Error::Validation(
                "RateBinding requires positive output accrual".into(),
            ));
        }
        Ok(accrual)
    }
}

/// Ordered statement inputs. Supply a cutoff explicitly for an active phase.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatementConfig {
    /// All selected observations or those available by the inclusive cutoff date.
    pub cutoff: finstack_quant_statements::evaluator::ObservationCutoff,
    /// Configured assumptions keyed by their own unique node identifiers,
    /// evaluated in list order before any inline statement actions.
    pub bindings: Vec<RateBindingSpec>,
    /// Checks to attach to the single evaluation. Execution errors abort the
    /// transaction, while completed verdicts are part of the statement result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<finstack_quant_statements::checks::CheckSuiteSpec>,
}

impl StatementConfig {
    /// Elect the entire supplied snapshot, with no configured bindings or checks.
    #[must_use]
    pub fn full_snapshot() -> Self {
        Self {
            cutoff: finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
            bindings: Vec::new(),
            checks: None,
        }
    }
}

/// Request-local elections for applying an owned scenario.
#[derive(Debug, Default, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioOptions {
    /// Elect executable replay capture with a caller-attested immutable build ID.
    /// The ID must identify the archived executable, dependency versions,
    /// features, execution settings and data editions. A mutable label
    /// cannot identify these inputs. Replay requires independent attestation.
    /// Omit it for an applied snapshot without the opening inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_build_id: Option<String>,
    /// Required for inline statement actions or configured bindings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statements: Option<StatementConfig>,
    /// Exact calendar registry identifier when calendar adjustment is elected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
}
