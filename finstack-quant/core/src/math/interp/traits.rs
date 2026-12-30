//! Strategy trait implemented by each interpolation algorithm.

use core::fmt::Debug;

use super::types::ExtrapolationPolicy;

/// Algorithm operations on a validated interpolator’s immutable samples.
pub(crate) trait InterpolationStrategy: Send + Sync + Debug {
    /// Build strategy-specific state from raw knots and values.
    ///
    fn from_raw(
        knots: &[f64],
        values: &[f64],
        extrapolation: ExtrapolationPolicy,
    ) -> crate::Result<Self>
    where
        Self: Sized;

    /// Interpolate at coordinate `x` using the strategy's algorithm.
    ///
    /// # Arguments
    /// * `x` – evaluation point.
    /// * `knots` – knot times (from parent Interpolator).
    /// * `values` – values (from parent Interpolator).
    /// * `extrapolation` – extrapolation policy (from parent Interpolator).
    fn interp(
        &self,
        x: f64,
        knots: &[f64],
        values: &[f64],
        extrapolation: ExtrapolationPolicy,
    ) -> crate::Result<f64>;

    /// First derivative at `x` using the strategy's algorithm.
    ///
    /// # Arguments
    /// * `x` – evaluation point.
    /// * `knots` – knot times (from parent Interpolator).
    /// * `values` – values (from parent Interpolator).
    /// * `extrapolation` – extrapolation policy (from parent Interpolator).
    fn interp_prime(
        &self,
        x: f64,
        knots: &[f64],
        values: &[f64],
        extrapolation: ExtrapolationPolicy,
    ) -> crate::Result<f64>;
}
