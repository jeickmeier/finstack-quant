//! Validated interpolation state and dispatch.

use super::{
    strategies::{
        CubicHermiteStrategy, LinearStrategy, LogLinearStrategy, MonotoneConvexStrategy,
        PiecewiseQuadraticForwardStrategy,
    },
    traits::InterpolationStrategy,
    types::{ExtrapolationPolicy, InterpStyle},
    validation::{validate_finite_series, validate_knots},
};
use crate::InputError;

/// Immutable scalar interpolator. Only the style, original coordinates, ordinates
/// and boundary rule are serialized. Restoration recomputes all private caches.
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let line = Interpolator::new(
///     InterpStyle::Linear, vec![0., 2.].into(), vec![1., 5.].into(),
///     ExtrapolationPolicy::Error,
/// )?;
/// assert_eq!(line.interp(0.5)?, 2.);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, serde::Serialize)]
pub struct Interpolator {
    #[serde(rename = "style")]
    strategy: Strategy,
    knots: Box<[f64]>,
    values: Box<[f64]>,
    extrapolation: ExtrapolationPolicy,
}

#[derive(Debug, Clone)]
enum Strategy {
    Linear(LinearStrategy),
    LogLinear(LogLinearStrategy),
    MonotoneConvex(MonotoneConvexStrategy),
    CubicHermite(CubicHermiteStrategy),
    PiecewiseQuadraticForward(PiecewiseQuadraticForwardStrategy),
}

impl Strategy {
    fn style(&self) -> InterpStyle {
        match self {
            Self::Linear(_) => InterpStyle::Linear,
            Self::LogLinear(_) => InterpStyle::LogLinear,
            Self::MonotoneConvex(_) => InterpStyle::MonotoneConvex,
            Self::CubicHermite(_) => InterpStyle::CubicHermite,
            Self::PiecewiseQuadraticForward(_) => InterpStyle::PiecewiseQuadraticForward,
        }
    }
}

impl serde::Serialize for Strategy {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.style().serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for Interpolator {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            style: InterpStyle,
            knots: Box<[f64]>,
            values: Box<[f64]>,
            extrapolation: ExtrapolationPolicy,
        }
        let raw = Raw::deserialize(deserializer)?;
        Self::new(raw.style, raw.knots, raw.values, raw.extrapolation)
            .map_err(serde::de::Error::custom)
    }
}

impl Interpolator {
    /// Validate and own the source samples, then prepare the requested algorithm.
    ///
    /// # Arguments
    ///
    /// * `style` - Algorithm to use across the entire domain.
    /// * `knots` - At least two finite coordinates in strictly increasing order.
    /// * `values` - Finite ordinates, one per knot. Log-linear and forward
    ///   methods require strictly positive values.
    /// * `extrapolation` - Behavior strictly outside the supplied coordinates.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid samples or unrepresentable strategy state.
    pub fn new(
        style: InterpStyle,
        knots: Box<[f64]>,
        values: Box<[f64]>,
        extrapolation: ExtrapolationPolicy,
    ) -> crate::Result<Self> {
        if knots.len() != values.len() {
            return Err(InputError::DimensionMismatch.into());
        }
        validate_knots(&knots)?;
        validate_finite_series(&values)?;
        let strategy = match style {
            InterpStyle::Linear => {
                Strategy::Linear(LinearStrategy::from_raw(&knots, &values, extrapolation)?)
            }
            InterpStyle::LogLinear => {
                Strategy::LogLinear(LogLinearStrategy::from_raw(&knots, &values, extrapolation)?)
            }
            InterpStyle::MonotoneConvex => Strategy::MonotoneConvex(
                MonotoneConvexStrategy::from_raw(&knots, &values, extrapolation)?,
            ),
            InterpStyle::CubicHermite => Strategy::CubicHermite(CubicHermiteStrategy::from_raw(
                &knots,
                &values,
                extrapolation,
            )?),
            InterpStyle::PiecewiseQuadraticForward => Strategy::PiecewiseQuadraticForward(
                PiecewiseQuadraticForwardStrategy::from_raw(&knots, &values, extrapolation)?,
            ),
        };
        Ok(Self {
            strategy,
            knots,
            values,
            extrapolation,
        })
    }

    /// Get the interpolation algorithm.
    pub fn style(&self) -> InterpStyle {
        self.strategy.style()
    }

    /// Get the extrapolation policy.
    pub fn extrapolation(&self) -> ExtrapolationPolicy {
        self.extrapolation
    }

    /// Borrow the original ordered coordinates.
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// Borrow the original ordinates in knot order.
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Evaluate the interpolant, preserving the exact ordinate at each knot.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite query coordinate in the same units as the knots.
    ///
    /// # Errors
    ///
    /// Rejects non-finite queries, forbidden extrapolation and range failures.
    #[inline]
    pub fn interp(&self, x: f64) -> crate::Result<f64> {
        match &self.strategy {
            Strategy::Linear(s) => s.interp(x, &self.knots, &self.values, self.extrapolation),
            Strategy::LogLinear(s) => s.interp(x, &self.knots, &self.values, self.extrapolation),
            Strategy::MonotoneConvex(s) => {
                s.interp(x, &self.knots, &self.values, self.extrapolation)
            }
            Strategy::CubicHermite(s) => s.interp(x, &self.knots, &self.values, self.extrapolation),
            Strategy::PiecewiseQuadraticForward(s) => {
                s.interp(x, &self.knots, &self.values, self.extrapolation)
            }
        }
    }

    /// Evaluate the analytic derivative per coordinate unit. At a knot the
    /// derivative is taken from the left, except at the first knot where it
    /// is taken from the right. Endpoint derivatives are always inward.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite query coordinate in the same units as the knots.
    ///
    /// # Errors
    ///
    /// Rejects non-finite queries, forbidden extrapolation and range failures.
    #[inline]
    pub fn interp_prime(&self, x: f64) -> crate::Result<f64> {
        match &self.strategy {
            Strategy::Linear(s) => s.interp_prime(x, &self.knots, &self.values, self.extrapolation),
            Strategy::LogLinear(s) => {
                s.interp_prime(x, &self.knots, &self.values, self.extrapolation)
            }
            Strategy::MonotoneConvex(s) => {
                s.interp_prime(x, &self.knots, &self.values, self.extrapolation)
            }
            Strategy::CubicHermite(s) => {
                s.interp_prime(x, &self.knots, &self.values, self.extrapolation)
            }
            Strategy::PiecewiseQuadraticForward(s) => {
                s.interp_prime(x, &self.knots, &self.values, self.extrapolation)
            }
        }
    }
}
