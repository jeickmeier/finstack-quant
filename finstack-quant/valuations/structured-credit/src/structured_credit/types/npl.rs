//! Non-performing (NPL) and re-performing (RPL) loan resolution: a loan that
//! pays nothing until a resolution date, where a share liquidates for gross
//! proceeds net of carry costs (`carry_cost_pct <= proceeds_pct`) and the rest
//! re-performs at a modified coupon (Record 05).

use finstack_quant_core::dates::Date;
use serde::{Deserialize, Serialize};

/// Anchor date convention when an NPL workout is specified by
/// `months_to_resolution` rather than an explicit literal `resolution_date`
/// (Record 05 item 1).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum NplResolutionAnchor {
    /// Measure `months_to_resolution` from the asset's `acquisition_date`
    /// (falling back to deal closing only if the asset carries no acquisition
    /// date).
    #[default]
    Acquisition,
    /// Measure `months_to_resolution` from the deal's `closing_date`.
    Closing,
}

/// Resolution timeline of a non-performing loan.
///
/// The loan pays no interest or principal until its resolution date — either
/// the explicit literal [`Self::resolution_date`] or `months_to_resolution`
/// from [`Self::anchor`]. On that date the share `1 − reperformance_prob` of
/// the balance liquidates: gross proceeds are `proceeds_pct%`, carry costs are
/// `carry_cost_pct%` (`carry_cost_pct <= proceeds_pct`, no silent zero clamp),
/// net recovery is `(proceeds_pct − carry_cost_pct)%`, and net principal
/// shortfall is `(100 − (proceeds_pct − carry_cost_pct))%`. The share
/// `reperformance_prob` re-performs at `modified_rate` (the loan's coupon when
/// `None`) from the following period on.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_structured_credit::structured_credit::LiquidationSpec;
///
/// // Two-year workout: 55% gross proceeds less 5% carry, 20% re-performs at 4%.
/// let spec = LiquidationSpec {
///     months_to_resolution: 24,
///     resolution_date: None,
///     anchor: Default::default(),
///     proceeds_pct: 55.0,
///     carry_cost_pct: 5.0,
///     reperformance_prob: 0.2,
///     modified_rate: Some(0.04),
/// };
/// assert!(spec.validate().is_ok());
/// assert!((spec.net_proceeds_fraction() - 0.5).abs() < 1e-12);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiquidationSpec {
    /// Months from [`Self::anchor`] to the resolution date when
    /// [`Self::resolution_date`] is `None`.
    pub months_to_resolution: u32,
    /// Optional explicit literal resolution date (Record 05 item 1). Takes
    /// precedence over `months_to_resolution` when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub resolution_date: Option<Date>,
    /// Anchor convention for `months_to_resolution` (`acquisition` or `closing`).
    #[serde(default)]
    pub anchor: NplResolutionAnchor,
    /// Gross liquidation proceeds as a percent of the liquidated balance.
    pub proceeds_pct: f64,
    /// Carry costs over the workout (taxes, insurance, legal, servicing
    /// advances) as a percent of the liquidated balance, deducted from the
    /// proceeds. Must not exceed `proceeds_pct` (Record 05 item 5).
    #[serde(default)]
    pub carry_cost_pct: f64,
    /// Share of the balance that re-performs at resolution instead of
    /// liquidating, as a decimal in `[0, 1]`.
    #[serde(default)]
    pub reperformance_prob: f64,
    /// Annual coupon the re-performing share pays as a decimal; `None` keeps
    /// the loan's coupon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_rate: Option<f64>,
}

impl LiquidationSpec {
    /// Gross liquidation proceeds fraction (`proceeds_pct / 100`).
    #[must_use]
    pub fn gross_proceeds_fraction(&self) -> f64 {
        self.proceeds_pct / 100.0
    }

    /// Carry cost fraction (`carry_cost_pct / 100`).
    #[must_use]
    pub fn carry_cost_fraction(&self) -> f64 {
        self.carry_cost_pct / 100.0
    }

    /// Net proceeds of the liquidated balance as a decimal fraction:
    /// `(proceeds_pct − carry_cost_pct) / 100` (validated non-negative; no
    /// silent zero clamp per Record 05 item 5).
    #[must_use]
    pub fn net_proceeds_fraction(&self) -> f64 {
        (self.proceeds_pct - self.carry_cost_pct) / 100.0
    }

    /// Net principal shortfall fraction of the liquidated balance:
    /// `1 − net_proceeds_fraction()`.
    #[must_use]
    pub fn net_shortfall_fraction(&self) -> f64 {
        1.0 - self.net_proceeds_fraction()
    }

    /// Validate the timeline, percentages (`carry_cost_pct <= proceeds_pct`)
    /// and coupon.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when both `resolution_date` is `None` and
    /// `months_to_resolution` is zero, `proceeds_pct` or `carry_cost_pct` is
    /// outside `[0, 100]`, `carry_cost_pct > proceeds_pct`,
    /// `reperformance_prob` is outside `[0, 1]`, or `modified_rate` is not a
    /// finite non-negative decimal.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        if self.resolution_date.is_none() && self.months_to_resolution == 0 {
            return Err(invalid(
                "liquidation requires either an explicit resolution_date or months_to_resolution >= 1"
                    .to_string(),
            ));
        }
        let pct_ok = |value: f64| value.is_finite() && (0.0..=100.0).contains(&value);
        if !pct_ok(self.proceeds_pct) {
            return Err(invalid(format!(
                "liquidation proceeds_pct ({}) must be a percent in [0, 100]",
                self.proceeds_pct
            )));
        }
        if !pct_ok(self.carry_cost_pct) {
            return Err(invalid(format!(
                "liquidation carry_cost_pct ({}) must be a percent in [0, 100]",
                self.carry_cost_pct
            )));
        }
        if self.carry_cost_pct > self.proceeds_pct {
            return Err(invalid(format!(
                "liquidation carry_cost_pct ({}) cannot exceed proceeds_pct ({}) (Record 05 item 5)",
                self.carry_cost_pct, self.proceeds_pct
            )));
        }
        if !self.reperformance_prob.is_finite() || !(0.0..=1.0).contains(&self.reperformance_prob) {
            return Err(invalid(format!(
                "liquidation reperformance_prob ({}) must be a decimal in [0, 1]",
                self.reperformance_prob
            )));
        }
        if let Some(rate) = self.modified_rate
            && (!rate.is_finite() || rate < 0.0)
        {
            return Err(invalid(format!(
                "liquidation modified_rate ({rate}) must be a finite non-negative decimal"
            )));
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for LiquidationSpec {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(remote = "LiquidationSpec")]
        #[serde(deny_unknown_fields)]
        struct Wire {
            months_to_resolution: u32,

            #[serde(default)]
            resolution_date: Option<Date>,

            #[serde(default)]
            anchor: NplResolutionAnchor,

            proceeds_pct: f64,

            #[serde(default)]
            carry_cost_pct: f64,

            #[serde(default)]
            reperformance_prob: f64,

            #[serde(default, skip_serializing_if = "Option::is_none")]
            modified_rate: Option<f64>,
        }
        let value = Wire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}
