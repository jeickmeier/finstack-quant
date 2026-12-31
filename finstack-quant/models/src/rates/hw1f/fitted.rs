//! Joint Gaussian Hull–White endpoint and integrated short-rate transitions.

use std::sync::Arc;

use crate::rates::clock::ModelDiscountCurve;
use crate::rates::hull_white::{HullWhiteParams, hw_b};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

/// Hull–White dynamics fitted to a dated discount curve on the ACT/365F clock.
#[derive(Clone)]
pub struct FittedHullWhite {
    params: HullWhiteParams,
    curve: Arc<dyn Discounting>,
    as_of: Date,
}

impl FittedHullWhite {
    /// Fit the centered Gaussian model to the discount curve at the valuation date.
    ///
    /// # Arguments
    ///
    /// * `model` - Mean reversion in inverse years and the short-rate volatility schedule.
    /// * `curve` - Initial discount curve, rebased at the valuation date using its native day count.
    /// * `as_of` - Valuation date and origin of the centered state and log bank account.
    pub fn new(model: HullWhiteParams, curve: Arc<dyn Discounting>, as_of: Date) -> Result<Self> {
        if !model.kappa.is_finite() || model.kappa < 0.0 {
            return Err(Error::Validation(
                "fitted Hull–White mean reversion must be finite and nonnegative".into(),
            ));
        }
        ModelDiscountCurve::new(curve.as_ref(), as_of)?;
        Ok(Self {
            params: model,
            curve,
            as_of,
        })
    }

    /// Include the effective piecewise volatility and mean reversion in a path capture.
    ///
    /// # Arguments
    ///
    /// * `dataset` - Selected trajectories for this model. Segment starts are in
    ///   model years, volatility is absolute annualized and kappa is in inverse years.
    pub fn record_parameters(&self, dataset: &mut crate::capture::PathDataset) {
        dataset.parameters.insert("kappa".into(), self.params.kappa);
        for (i, (&t, &sigma)) in self
            .params
            .get_times()
            .iter()
            .zip(self.params.get_values())
            .enumerate()
        {
            dataset.parameters.insert(format!("vol_time_{i}"), t);
            dataset.parameters.insert(format!("sigma_{i}"), sigma);
        }
    }

    /// Get the model-clock instantaneous forward at time zero in annual decimal rate units.
    pub fn get_initial_rate(&self) -> Result<f64> {
        let curve = ModelDiscountCurve::new(self.curve.as_ref(), self.as_of)?;
        let rate = curve.instantaneous_forward(0.0)?;
        if !rate.is_finite() {
            return Err(Error::Validation(
                "non-finite initial Hull–White forward".into(),
            ));
        }
        Ok(rate)
    }

    /// Prepare independent joint endpoint/integral innovations on consecutive grid intervals.
    ///
    /// # Arguments
    ///
    /// * `grid` - Actual event and observation nodes in ACT/365F years since the valuation date.
    pub fn prepare_grid(&self, grid: &TimeGrid) -> Result<Vec<FittedHullWhiteStep>> {
        self.prepare_steps(grid, |transition, curve, end| {
            let endpoint_shift = transition.shift(curve, end)?;
            Ok(FittedHullWhiteStep {
                transition,
                endpoint_shift,
            })
        })
    }

    pub(super) fn model_curve(&self) -> Result<ModelDiscountCurve<'_>> {
        ModelDiscountCurve::new(self.curve.as_ref(), self.as_of)
    }

    /// A conditional integral needs log discount ratios only. Defer the
    /// instantaneous forward until a consumer asks for an endpoint rate.
    pub(super) fn integrated_steps(&self, grid: &TimeGrid) -> Result<Vec<Transition>> {
        self.prepare_steps(grid, |transition, _, _| Ok(transition))
    }

    fn prepare_steps<T>(
        &self,
        grid: &TimeGrid,
        mut assemble: impl FnMut(Transition, &ModelDiscountCurve<'_>, f64) -> Result<T>,
    ) -> Result<Vec<T>> {
        if grid.get_num_steps() > MAX_WORKSPACE_BYTES / size_of::<T>() {
            return Err(Error::Validation(format!(
                "Hull-White step storage exceeds {MAX_WORKSPACE_BYTES} bytes"
            )));
        }
        let curve = ModelDiscountCurve::new(self.curve.as_ref(), self.as_of)?;
        let kappa = self.params.kappa;
        let mut state_variance = 0.0;
        let mut state_integral_covariance = 0.0;
        let mut steps = Vec::new();
        steps
            .try_reserve_exact(grid.get_num_steps())
            .map_err(|_| Error::Internal("Unable to allocate Hull-White grid steps".into()))?;
        for pair in grid.get_times().windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let decay = (-kappa * (end - start)).exp();
            let b = hw_b(kappa, start, end)?;
            let root = self.interval_root(start, end)?;
            let discount_log = curve.log_ratio(start, end)?;
            // Half the increment in unconditional integrated-state variance,
            // including its covariance with the preceding integrated path.
            let integral_shift = discount_log
                + b * state_integral_covariance
                + 0.5
                    * (b * b * state_variance
                        + root.integral_state.powi(2)
                        + root.integral_independent.powi(2));
            state_integral_covariance = decay * (state_integral_covariance + b * state_variance)
                + root.state * root.integral_state;
            state_variance = decay.powi(2) * state_variance + root.state.powi(2);
            if ![integral_shift, state_integral_covariance, state_variance]
                .iter()
                .all(|v| v.is_finite())
            {
                return Err(Error::Internal(format!(
                    "Hull–White coefficients out of range on [{start}, {end}]"
                )));
            }
            steps.push(assemble(
                Transition {
                    decay,
                    b,
                    root,
                    integral_shift,
                    state_integral_covariance,
                },
                &curve,
                end,
            )?);
        }
        Ok(steps)
    }

    fn interval_root(&self, start: f64, end: f64) -> Result<JointRoot> {
        let times = self.params.get_times();
        let mut index = times.partition_point(|&t| t <= start) - 1;
        let mut left = start;
        let mut root = JointRoot::default();
        while left < end {
            let right = times.get(index + 1).copied().unwrap_or(end).min(end);
            let h = right - left;
            let sigma = self.params.get_values()[index];
            let kappa = self.params.kappa;
            let z = kappa * h;
            let b = hw_b(kappa, left, right)?;
            let variance_time = if z == 0.0 {
                h
            } else {
                -(-2.0 * z).exp_m1() * 0.5 / kappa
            };
            let state = self.params.endpoint_loading(left, right)?;
            let integral_state = if sigma == 0.0 {
                0.0
            } else {
                0.5 * sigma * b * (b / variance_time.sqrt())
            };
            let integral_independent = if z < 0.03 {
                let ratio = 1.0 / 12.0 + z * z * (-1.0 / 120.0 + z * z * (17.0 / 20160.0));
                sigma * h.sqrt() * h * f64::sqrt(ratio)
            } else {
                sigma * h.sqrt() / kappa * (1.0 - (z * 0.5).tanh() / (z * 0.5)).sqrt()
            };
            let old_state = (-z).exp() * root.state;
            let old_integral = b * root.state + root.integral_state;
            let combined_state = old_state.hypot(state);
            if combined_state > 0.0 {
                let u = old_state / combined_state;
                let w = state / combined_state;
                root = JointRoot {
                    state: combined_state,
                    integral_state: u * old_integral + w * integral_state,
                    integral_independent: root
                        .integral_independent
                        .hypot(integral_independent)
                        .hypot(u * integral_state - w * old_integral),
                };
            } else {
                root = JointRoot {
                    state: 0.0,
                    integral_state: 0.0,
                    integral_independent: root.integral_independent.hypot(old_integral),
                };
            }
            if ![root.state, root.integral_state, root.integral_independent]
                .iter()
                .all(|v| v.is_finite())
            {
                return Err(Error::Internal(format!(
                    "Hull–White covariance root out of range on [{left}, {right}]"
                )));
            }
            left = right;
            index += 1;
        }
        Ok(root)
    }
}

#[derive(Debug, Copy, Clone, Default)]
struct JointRoot {
    state: f64,
    integral_state: f64,
    integral_independent: f64,
}

#[derive(Debug, Copy, Clone)]
pub(super) struct Transition {
    decay: f64,
    b: f64,
    root: JointRoot,
    integral_shift: f64,
    state_integral_covariance: f64,
}

impl Transition {
    pub(super) fn shift(&self, curve: &ModelDiscountCurve<'_>, end: f64) -> Result<f64> {
        let shift = curve.instantaneous_forward(end)? + self.state_integral_covariance;
        if !shift.is_finite() {
            return Err(Error::Internal(
                "non-finite Hull-White endpoint shift".into(),
            ));
        }
        Ok(shift)
    }

    pub(super) fn advance(
        &self,
        centered_state: f64,
        z_state: f64,
        z_bank: f64,
    ) -> Result<(f64, f64)> {
        let next = self.decay * centered_state + self.root.state * z_state;
        let log_bank_increment = self.b * centered_state
            + self.integral_shift
            + self.root.integral_state * z_state
            + self.root.integral_independent * z_bank;
        if !next.is_finite() || !log_bank_increment.is_finite() {
            return Err(Error::Internal(
                "non-finite Hull–White path transition".into(),
            ));
        }
        Ok((next, log_bank_increment))
    }
}

/// Prepared Hull–White transition from the preceding to the receiving grid node.
#[derive(Debug, Copy, Clone)]
pub struct FittedHullWhiteStep {
    transition: Transition,
    endpoint_shift: f64,
}

impl FittedHullWhiteStep {
    /// Return the new centered state and increment to the path's log bank account.
    ///
    /// # Arguments
    ///
    /// * `centered_state` - Previous centered short rate in annual decimal units, zero at origin.
    /// * `z_state` - Standard normal innovation for the endpoint.
    /// * `z_bank` - Independent standard normal innovation for the conditional integral.
    pub fn advance(&self, centered_state: f64, z_state: f64, z_bank: f64) -> Result<(f64, f64)> {
        self.transition.advance(centered_state, z_state, z_bank)
    }

    /// Recover the annual decimal short rate at the receiving endpoint.
    ///
    /// # Arguments
    ///
    /// * `centered_state` - Centered rate at the receiving node, as returned by `advance`.
    #[must_use]
    pub fn short_rate(&self, centered_state: f64) -> f64 {
        self.endpoint_shift + centered_state
    }
}

#[cfg(test)]
pub(super) fn test_model(kappa: f64, sigma: f64, df_10y: f64) -> FittedHullWhite {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    let as_of = time::macros::date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("FLAT")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (10.0, df_10y)])
        .build()
        .expect("flat curve");
    FittedHullWhite::new(
        HullWhiteParams::constant(kappa, sigma).expect("valid params"),
        Arc::new(curve),
        as_of,
    )
    .expect("fitted model")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ho_lee_five_year_bank_and_state_have_the_exact_joint_law() {
        let model = test_model(0.0, 0.02, 0.7408182206817179);
        let step = model
            .prepare_grid(&TimeGrid::uniform(5.0, 1).unwrap())
            .unwrap()[0];
        // Offline Cholesky of the endpoint and integral covariance,
        // integrating the Ho-Lee kernels over five years. Check the raw
        // loadings and log bank shift to binary64 precision.
        assert!((step.transition.root.state - 0.0447213595499958).abs() < 1e-14);
        assert!((step.transition.root.integral_state - 0.11180339887498945).abs() < 1e-14);
        assert!((step.transition.root.integral_independent - 0.0645497224367905).abs() < 1e-14);
        assert!((step.transition.integral_shift - 0.15833333333333333).abs() < 1e-14);
        assert!((step.endpoint_shift - 0.035).abs() < 1e-14);
    }

    #[test]
    fn fitted_bus252_uses_conditioned_curves_calendar_at_exact_dates() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::InterpStyle;
        let base = time::macros::date!(2025 - 01 - 06);
        let origin = time::macros::date!(2025 - 01 - 17);
        let end = time::macros::date!(2025 - 02 - 03);
        let curve = DiscountCurve::builder("BRL")
            .base_date(base)
            .day_count(finstack_quant_core::dates::DayCount::Bus252)
            .calendar_id("brbd")
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (1.0, 0.9)])
            .build()
            .unwrap()
            .condition(time::macros::date!(2025 - 01 - 13))
            .unwrap();
        // Eleven Brazilian business days between these dates, independently
        // discounted on the 90% one-year log-linear curve.
        let df = curve.df_between_dates(origin, end).unwrap();
        assert!((df - 0.9954114894008931).abs() < 1e-14);
        let fitted = FittedHullWhite::new(
            HullWhiteParams::constant(0.03, 0.0).unwrap(),
            Arc::new(curve),
            origin,
        )
        .unwrap();
        let grid = TimeGrid::uniform(crate::rates::clock::model_time(origin, end), 1).unwrap();
        let step = fitted.prepare_grid(&grid).unwrap()[0];
        let (state, log_bank) = step.advance(0.0, 1.0, 1.0).unwrap();
        assert_eq!(state, 0.0);
        assert!((log_bank - 0.004599070127920988).abs() < 1e-14);
    }

    #[test]
    fn discount_fit_uses_the_area_under_a_kinked_forward_curve() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::math::interp::InterpStyle;
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("KINK")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (0.25, 0.9925280548191384),
                (0.75, 0.968022449831306),
                (1.0, 0.9607894391523232),
            ])
            .build()
            .unwrap();
        let params =
            HullWhiteParams::piecewise(0.15, vec![0.0, 0.3, 0.8], vec![0.01, 0.02, 0.0]).unwrap();
        let model = FittedHullWhite::new(params, Arc::new(curve), as_of).unwrap();
        let whole = model
            .prepare_grid(&TimeGrid::uniform(1.0, 1).unwrap())
            .unwrap()[0];
        let split = model
            .prepare_grid(&TimeGrid::from_times(vec![0.0, 0.3, 0.8, 1.0]).unwrap())
            .unwrap();
        // Integrate the Gaussian state and area kernels separately on
        // each volatility segment, using 32-point Gauss-Legendre quadrature.
        // The endpoint is an annual decimal rate and the integral is in
        // log-bank units. Allow 1e-13 for curve interpolation and rounding.
        for (step, area, endpoint) in [
            (whole, 0.04003025789410373, 0.03010158667616809),
            (split[0], 0.010000435126379048, 0.050004302714677845),
            (split[1], 0.02401328185487679, 0.030063222219857987),
            (split[2], 0.006016540912847893, 0.03010158667616809),
        ] {
            assert!((step.transition.integral_shift - area).abs() < 1e-13);
            assert!((step.endpoint_shift - endpoint).abs() < 1e-13);
        }
    }
}
