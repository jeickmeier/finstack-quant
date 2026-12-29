//! Loan pricing that moves with the forecast: margin grids and default interest.
//!
//! Both sit beside the waterfall and work without one. They are read once a
//! period has closed and change the loan from a later date, so nothing depends on
//! its own period.

use crate::capital_structure::FacilitySelection;
use crate::error::{Error, Result};
use finstack_quant_core::dates::Date;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Margin and commitment fee that follow a metric of the borrower, such as its
/// leverage.
///
/// The metric is read at each period close. The first tier with
/// `metric <= max_threshold` applies, so a metric exactly on a threshold gets
/// that threshold's tier. The new pricing starts with the first interest period
/// that begins after the close and at least `delivery_days` after it, and holds
/// until a later close selects another tier.
///
/// A tier takes effect only on a date in the forecast. Interest of actual periods
/// follows the loan's own terms.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_statements::capital_structure::{
///     FacilitySelection, MissingMetric, PricingGridSpec, PricingTier,
/// };
/// use rust_decimal::Decimal;
///
/// // 50 bp less margin at 3.0x or below, nothing up to 4.0x, 50 bp more above.
/// let tier = |max_threshold, margin_bp: i64| PricingTier {
///     max_threshold,
///     margin_delta_bp: Decimal::from(margin_bp),
///     commitment_fee_delta_bp: Decimal::ZERO,
/// };
/// let grid = PricingGridSpec {
///     facilities: FacilitySelection::AllEligible,
///     metric: "leverage".to_string(),
///     tiers: vec![tier(Some(3.0), -50), tier(Some(4.0), 0), tier(None, 50)],
///     delivery_days: 45,
///     missing_metric: MissingMetric::Error,
/// };
/// grid.validate()?;
/// assert_eq!(grid.tier(4.0).map(|tier| tier.margin_delta_bp), Some(Decimal::ZERO));
/// # Ok::<(), finstack_quant_statements::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PricingGridSpec {
    /// Term loans and deterministic revolvers the grid prices. A facility can be
    /// in one grid only.
    pub facilities: FacilitySelection,
    /// Node or formula, in the units of the thresholds (for example `4.2` for 4.2x
    /// leverage). It may read this period's `cs.*` amounts. A ratio written with
    /// `ratio(...)` has no value for a non-positive denominator; one written with
    /// `/` turns negative and selects the lowest tier.
    pub metric: String,
    /// Tiers in ascending order of `max_threshold`. The last tier has no
    /// threshold and takes every higher value.
    #[schemars(length(min = 1))]
    pub tiers: Vec<PricingTier>,
    /// Calendar days from the last day of the period until the borrower delivers its
    /// compliance certificate. The new tier cannot start earlier.
    #[serde(default)]
    pub delivery_days: u32,
    /// What to do when the metric has no value at a close.
    #[serde(default)]
    pub missing_metric: MissingMetric,
}

/// One tier of a [`PricingGridSpec`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PricingTier {
    /// Highest metric value of the tier, inclusive. `None` on the last tier only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_threshold: Option<f64>,
    /// Change to the margin the loan states, in basis points (`-25` is 0.25% less).
    /// It is measured against the loan's own margin, not the previous tier.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub margin_delta_bp: Decimal,
    /// Change to a revolver's commitment fee on undrawn amounts, in basis points
    /// per annum. The resulting fee is floored at zero. Term loans ignore it.
    #[serde(default, with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub commitment_fee_delta_bp: Decimal,
}

/// Pricing when the metric of a [`PricingGridSpec`] has no value.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MissingMetric {
    /// The evaluation fails and names the grid and the period.
    #[default]
    Error,
    /// The last tier applies, as agreements provide when a borrower delivers no
    /// compliance certificate.
    HighestTier,
}

impl PricingGridSpec {
    /// Validate the grid on its own.
    ///
    /// # Errors
    ///
    /// Returns a build error for an empty metric, no tiers, a last tier with a
    /// threshold, an earlier tier without one, thresholds that are not finite and
    /// strictly ascending, or an empty or repeated facility.
    pub fn validate(&self) -> Result<()> {
        if self.metric.trim().is_empty() {
            return Err(Error::build(
                "PricingGridSpec: `metric` must name a node or formula.",
            ));
        }
        let Some((last, bounded)) = self.tiers.split_last() else {
            return Err(Error::build(
                "PricingGridSpec: `tiers` must list at least one tier.",
            ));
        };
        if last.max_threshold.is_some() {
            return Err(Error::build(
                "PricingGridSpec: the last tier must leave out `max_threshold`, so that every \
                 metric value has a tier.",
            ));
        }
        let mut previous = f64::NEG_INFINITY;
        for tier in bounded {
            match tier.max_threshold {
                Some(threshold) if threshold.is_finite() && threshold > previous => {
                    previous = threshold;
                }
                _ => {
                    return Err(Error::build(
                        "PricingGridSpec: every tier but the last needs a finite \
                         `max_threshold`, in strictly ascending order.",
                    ));
                }
            }
        }
        self.facilities.validate("pricing_grids")
    }

    /// The tier that applies to `metric`: the first whose threshold it does not
    /// exceed. `None` only for a grid without an open last tier, which
    /// [`Self::validate`] rejects.
    ///
    /// # Arguments
    ///
    /// * `metric` - Finite metric value in the units of the thresholds.
    #[must_use]
    pub fn tier(&self, metric: f64) -> Option<&PricingTier> {
        self.tiers.iter().find(|tier| {
            tier.max_threshold
                .is_none_or(|threshold| metric <= threshold)
        })
    }
}

/// Extra margin while a facility is in default.
///
/// A facility is in default at a period close when the waterfall leaves fees,
/// interest or principal of its own due and unpaid, or, if elected, when an
/// uncured covenant breach has the `default` consequence. The margin applies to
/// the whole principal from the next day and ends the day after a close at which
/// the default is cured. On a term loan each change waits for the next interest
/// period. It adds to a pricing grid and to a covenant's rate increase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultRateSpec {
    /// Term loans and deterministic revolvers that charge default interest.
    pub facilities: FacilitySelection,
    /// Extra margin in basis points, positive (`200` is 2%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub margin_step_bp: Decimal,
    /// Whether an uncured breach with the `default` consequence also charges it.
    /// Needs covenants that enforce their consequences on the facility.
    #[serde(default)]
    pub on_covenant_default: bool,
}

impl DefaultRateSpec {
    /// Validate the terms on their own.
    ///
    /// # Errors
    ///
    /// Returns a build error for a margin step that is not positive, or an empty
    /// or repeated facility.
    pub fn validate(&self) -> Result<()> {
        if self.margin_step_bp <= Decimal::ZERO {
            return Err(Error::build(format!(
                "DefaultRateSpec: `margin_step_bp` must be positive, got {}.",
                self.margin_step_bp
            )));
        }
        self.facilities.validate("default_rate")
    }
}

/// What moved a facility's pricing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LoanPricingSource {
    /// A [`PricingGridSpec`] tier.
    PricingGrid,
    /// Default interest under a [`DefaultRateSpec`].
    DefaultInterest,
    /// The `rate_increase` consequence of a covenant breach.
    Covenant,
}

/// Pricing one source sets on a facility from a date, until its next change.
///
/// The amounts of different sources add up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoanPricingChange {
    /// Capital-structure identifier of the facility.
    pub instrument_id: String,
    /// What moved the pricing.
    pub source: LoanPricingSource,
    /// First day of the new pricing.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub effective_date: Date,
    /// Margin this source adds to the loan's own, in basis points. Zero once the
    /// source no longer applies.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub margin_delta_bp: Decimal,
    /// Commitment fee this source adds to a revolver's own, in basis points.
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub commitment_fee_delta_bp: Decimal,
}
