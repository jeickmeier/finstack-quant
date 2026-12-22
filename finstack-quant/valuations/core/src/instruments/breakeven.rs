//! Breakeven metric configuration wire types.

use crate::metrics::{MetricId, MetricUnit};

/// Which valuation parameter to solve the breakeven for.
///
/// # Result units
///
/// The breakeven metric is a bare `f64` whose unit depends on the target. Read
/// the per-variant docs before interpreting a value:
///
/// | Target             | Sensitivity     | Result unit          |
/// |--------------------|-----------------|----------------------|
/// | `ZSpread`          | CS01            | basis points         |
/// | `Ytm`              | DV01            | basis points         |
/// | `Oas`              | CS01            | basis points         |
/// | `ImpliedVol`       | Vega            | vol points (1 = 1%)  |
/// | `BaseCorrelation`  | Correlation01   | correlation points   |
/// | `Price`            | Delta           | underlying points    |
/// | `Fx`               | FX01            | relative percent     |
/// | `VolIndex`         | DeltaVol        | index points         |
/// | `Wacc`             | DCF WACC01      | basis points         |
/// | `DiscountRate`     | property rate01 | basis points         |
/// | `Nav`              | NAV01           | relative percent     |
/// | `BasketMark`       | BasketMarkShock | relative percent     |
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BreakevenTarget {
    /// Z-spread breakeven, in **basis points** (sensitivity: CS01).
    ZSpread,
    /// Yield-to-maturity breakeven, in **basis points** (sensitivity: DV01).
    Ytm,
    /// Implied volatility breakeven, in **vol points** where 1.0 = 1% absolute
    /// vol (sensitivity: Vega).
    ImpliedVol,
    /// Base correlation breakeven, in **correlation points** (sensitivity:
    /// Correlation01).
    ///
    /// Only [`BreakevenMode::Linear`] is supported. Base-correlation skew is
    /// strongly non-linear, so a first-order breakeven here is a coarser
    /// approximation than for spread or yield targets.
    BaseCorrelation,
    /// OAS breakeven, in **basis points** (sensitivity: CS01).
    ///
    /// Note that under [`BreakevenMode::Iterative`] the solve applies a
    /// parallel discount-curve shift. For an instrument with embedded
    /// optionality that is a duration-space answer, not a true OAS shift,
    /// because OAS is defined relative to the option model.
    Oas,
    /// Absolute move in the spot or forward price underlying the position's
    /// signed delta. One point is one quote unit. Linear only.
    Price,
    /// Relative move in the instrument's FX quote, in percent (1 = +1%).
    /// FX01 follows the quoted spot or forward when supplied. Linear only.
    Fx,
    /// Absolute move in the volatility index future, in index points per
    /// the contract's DeltaVol. Linear only.
    VolIndex,
    /// Move in a DCF's embedded weighted average cost of capital, in bp.
    /// Linear only.
    Wacc,
    /// Move in the property's embedded discount rate, in bp. Linear only.
    DiscountRate,
    /// Common relative change in fund distributions, proceeds and residual
    /// NAV, in percent (1 = +1%). Linear only.
    Nav,
    /// Common relative change in prepared basket marks at fixed weights,
    /// in percent (1 = +1%). Linear only.
    BasketMark,
}

impl BreakevenTarget {
    /// Returns the sensitivity [`MetricId`] used to compute the linear breakeven.
    pub fn sensitivity_metric(&self) -> MetricId {
        match self {
            Self::ZSpread | Self::Oas => MetricId::Cs01,
            Self::Ytm => MetricId::Dv01,
            Self::ImpliedVol => MetricId::Vega,
            Self::BaseCorrelation => MetricId::Correlation01,
            Self::Price => MetricId::Delta,
            Self::Fx => MetricId::Fx01,
            Self::VolIndex => MetricId::DeltaVol,
            Self::Wacc => MetricId::custom("dcf::wacc01"),
            Self::DiscountRate => MetricId::custom("real_estate::discount_rate01"),
            Self::Nav => MetricId::Nav01,
            Self::BasketMark => MetricId::BasketMarkShock,
        }
    }

    pub(crate) fn unit(self) -> MetricUnit {
        match self {
            Self::ZSpread | Self::Oas | Self::Ytm | Self::Wacc | Self::DiscountRate => {
                MetricUnit::BasisPoints
            }
            Self::Price => MetricUnit::PricePoints,
            Self::VolIndex => MetricUnit::IndexPoints,
            Self::ImpliedVol | Self::BaseCorrelation | Self::Fx | Self::Nav | Self::BasketMark => {
                MetricUnit::Percent
            }
        }
    }
}

/// Linear (first-order) or iterative (full-reprice root-find) solve mode.
///
/// # Why the two modes disagree
///
/// The gap between them is usually **not** dominated by convexity. `Linear`
/// divides by the sensitivity measured at `as_of`, whereas `Iterative`
/// reprices at the horizon date, where the instrument has less remaining time
/// and therefore a different sensitivity. On a 5Y bond over a 6M horizon the
/// two differ by several percent even though convexity over the ~9bp solved
/// shift contributes only a fraction of that. The gap grows with horizon
/// length, not just with curvature.
///
/// `Iterative` is the more accurate answer where it is supported; `Linear` is
/// the fast approximation and the default.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BreakevenMode {
    /// `-(carry_total) / sensitivity`, using the sensitivity at `as_of`.
    ///
    /// Fast, first-order: ignores both convexity and the change in sensitivity
    /// over the horizon.
    #[default]
    Linear,
    /// Brent root-find with a full reprice at the horizon date.
    ///
    /// Captures convexity *and* the horizon change in sensitivity. Not
    /// supported for targets documented as linear only, or for credit-curve
    /// instruments under `ZSpread`/`Oas`. Fails when the shift does not move
    /// the price, for example a quoted futures price or an authored volatility.
    Iterative,
}

/// Configuration for the breakeven calculator.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct BreakevenConfig {
    /// Which valuation parameter to solve for.
    pub target: BreakevenTarget,
    /// Solve mode.
    pub mode: BreakevenMode,
}
