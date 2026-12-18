//! Callable issuer policies trained on separate independent base streams and replayed in contractual order.

use super::FittedHullWhite;
use crate::capture::{CapturedCashflow, PricingEvent};
use crate::monte_carlo::pricer::lsq::{extract_upper_triangular_and_rhs, reduce_thin_qr_in_place};
use crate::rates::hw1f::config::Hw1fMcConfig;
use crate::rates::hw1f::exercise::ExerciseBoundaryPayoff;
use crate::rates::hw1f::mc::{
    Hw1fPaths, build_event_aligned_grid, check_run_storage, money_estimate_from_pairs,
};
use finstack_quant_core::Error;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::money::Money;
use nalgebra::{DMatrix, DVector};

/// Generic HW1F LSMC pricer for callable rate exotics.
pub struct Hw1fLsmcPricer {
    /// Dated, curve-fitted Hull–White dynamics shared by training and pricing.
    pub model: FittedHullWhite,
    /// Independent training streams, additional to the pricing streams in `config.num_paths`.
    pub training_groups: usize,
    /// Minimum admitted smallest-to-largest scaled singular-value ratio, strictly between zero and one.
    pub rank_tolerance: f64,
    /// Maximum iterations of the continuation design's singular value decomposition.
    pub svd_iterations: usize,
    /// Event (coupon/observation) times driving the payoff, strictly increasing.
    pub event_times: Vec<f64>,
    /// Positive terminal time in model years, at or after all payoff events.
    pub terminal_time: f64,
    /// Explicit additional sampling times in model years, without payoff dispatch.
    pub sampling_times: Vec<f64>,
    /// Exercise times — must be a subset of `event_times`.
    ///
    /// The at-exercise call amounts themselves live on the payoff
    /// ([`ExerciseBoundaryPayoff::intrinsic_at`]); the harness never scales
    /// or prices the call independently.
    pub exercise_times: Vec<f64>,
    /// Runtime Monte Carlo configuration.
    pub config: Hw1fMcConfig,
    /// Currency for the returned PV estimate.
    pub currency: Currency,
}

#[derive(Clone, Copy, Default)]
struct Snapshot {
    basis_start: usize,
    basis_len: usize,
    common_state: bool,
    call: f64,
    bank: f64,
    retained_pv: f64,
}

impl Snapshot {
    #[inline]
    fn basis<'a>(&self, basis_data: &'a [f64]) -> &'a [f64] {
        &basis_data[self.basis_start..self.basis_start + self.basis_len]
    }
}

struct Policy {
    coefficients: Vec<f64>,
    scales: Vec<f64>,
    response_scale: f64,
}

impl Policy {
    fn fit(
        rows: &[&[f64]],
        response: &[f64],
        groups: usize,
        common: bool,
        tolerance: f64,
        iterations: usize,
        scratch: &mut Vec<f64>,
    ) -> Result<Self> {
        let width = rows.first().map_or(0, |row| row.len());
        if width == 0 || groups < width.max(2) || (width == 1) != common {
            return Err(Error::Validation(format!(
                "insufficient eligible training groups or invalid decision basis: {groups} groups for {width} columns"
            )));
        }
        let mut scales = vec![0.0_f64; width];
        for row in rows {
            if row.len() != width
                || row[0].to_bits() != 1.0_f64.to_bits()
                || !row.iter().all(|v| v.is_finite())
            {
                return Err(Error::Validation("invalid issuer decision basis".into()));
            }
            for (scale, value) in scales.iter_mut().zip(*row) {
                *scale = scale.max(value.abs());
            }
        }
        if scales.contains(&0.0) || !response.iter().all(|v| v.is_finite()) {
            return Err(Error::Validation(
                "zero basis column or non-finite issuer response".into(),
            ));
        }
        let response_scale = response.iter().fold(0.0_f64, |scale, y| scale.max(y.abs()));
        let m = rows.len();
        let coefficients = if common {
            let sum: f64 = response.iter().sum();
            let mean = if response_scale == 0.0 {
                0.0
            } else {
                sum / (m as f64 * response_scale)
            };
            vec![mean]
        } else if m <= width {
            let ys = DVector::from_iterator(
                m,
                response.iter().map(|y| {
                    if response_scale == 0.0 {
                        0.0
                    } else {
                        y / response_scale
                    }
                }),
            );
            let design = DMatrix::from_fn(m, width, |i, j| rows[i][j] / scales[j]);
            let svd = design
                .try_svd(true, true, f64::EPSILON, iterations)
                .ok_or_else(|| {
                    Error::Validation("issuer continuation SVD failed to converge".into())
                })?;
            let singular = &svd.singular_values;
            if !singular.iter().all(|s| s.is_finite())
                || singular[0] <= 0.0
                || singular[width - 1] / singular[0] <= tolerance
            {
                return Err(Error::Validation(
                    "rank-deficient issuer continuation design".into(),
                ));
            }
            svd.solve(&ys, 0.0)
                .map_err(|e| Error::Validation(e.into()))?
                .as_slice()
                .to_vec()
        } else {
            // Chan's thin in-place Householder QR on column-major [X | y], then width×width SVD.
            scratch.resize(m * (width + 1), 0.0);
            let (cols_buf, rhs_buf) = scratch.split_at_mut(m * width);
            for (j, col) in cols_buf.chunks_exact_mut(m).enumerate() {
                let inv_scale = 1.0 / scales[j];
                for (dst, row) in col.iter_mut().zip(rows.iter()) {
                    *dst = row[j] * inv_scale;
                }
            }
            if response_scale == 0.0 {
                rhs_buf.fill(0.0);
            } else {
                let inv_resp = 1.0 / response_scale;
                for (dst, &y) in rhs_buf.iter_mut().zip(response.iter()) {
                    *dst = y * inv_resp;
                }
            }
            reduce_thin_qr_in_place(scratch, m, width)?;
            let (r_mat, qt_y) = extract_upper_triangular_and_rhs(scratch, m, width)?;
            let svd = r_mat
                .try_svd(true, true, f64::EPSILON, iterations)
                .ok_or_else(|| {
                    Error::Validation("issuer continuation SVD failed to converge".into())
                })?;
            let singular = &svd.singular_values;
            if !singular.iter().all(|s| s.is_finite())
                || singular[0] <= 0.0
                || singular[width - 1] / singular[0] <= tolerance
            {
                return Err(Error::Validation(
                    "rank-deficient issuer continuation design".into(),
                ));
            }
            svd.solve(&qt_y, 0.0)
                .map_err(|e| Error::Validation(e.into()))?
                .as_slice()
                .to_vec()
        };
        if !coefficients.iter().all(|c| c.is_finite()) {
            return Err(Error::Validation(
                "non-finite issuer continuation coefficients".into(),
            ));
        }
        Ok(Self {
            coefficients,
            scales,
            response_scale,
        })
    }

    fn continuation(&self, state: &Snapshot, basis_data: &[f64]) -> Result<f64> {
        let basis = state.basis(basis_data);
        if basis.len() != self.scales.len()
            || basis[0].to_bits() != 1.0_f64.to_bits()
            || state.common_state != (self.scales.len() == 1)
        {
            return Err(Error::Validation(
                "inconsistent issuer decision basis on replay".into(),
            ));
        }
        let estimate = self.response_scale
            * basis
                .iter()
                .zip(&self.scales)
                .zip(&self.coefficients)
                .map(|((x, s), c)| (x / s) * c)
                .sum::<f64>();
        if !estimate.is_finite() {
            return Err(Error::Validation(
                "non-finite issuer continuation prediction".into(),
            ));
        }
        Ok(estimate)
    }
    fn exercise(&self, state: &Snapshot, basis_data: &[f64]) -> Result<bool> {
        Ok(state.call < self.continuation(state, basis_data)?)
    }
}

impl Hw1fLsmcPricer {
    /// Fit each issuer decision on training groups and price the frozen decisions on independent groups.
    /// Both sample counts in the returned estimate describe pricing only.
    /// Additional training uses `training_groups` with the same pairing configuration.
    ///
    /// # Arguments
    ///
    /// * `payoff_factory` - Constructs the initial contractual payoff state for each simulated path.
    /// * `capture` - Optional diagnostics on the held-out valuation streams. Simulated
    ///   states continue through the final knot for retained-cash valuation, while
    ///   economic events stop when the issuer exercises its call.
    pub fn price<F, P>(
        &self,
        payoff_factory: F,
        capture: Option<crate::capture::PathRequest>,
    ) -> Result<crate::monte_carlo::results::MonteCarloResult>
    where
        F: Fn() -> P + Sync,
        P: ExerciseBoundaryPayoff + 'static,
    {
        let _capture_scope = crate::capture::enter_direct_price(capture);
        self.validate_inputs()?;

        let overflow = || Error::Validation("issuer path allocation overflows".into());
        let config = Hw1fMcConfig {
            num_paths: self
                .training_groups
                .checked_add(self.config.num_paths)
                .ok_or_else(overflow)?,
            oos_lsmc: false,
            ..self.config
        };
        let split = config.split();
        let n_paths = config
            .num_paths
            .checked_mul(split.multiplicity)
            .ok_or_else(overflow)?;
        let training_legs = self.training_groups * split.multiplicity;
        let n_ex = self.exercise_times.len();
        let count = training_legs.checked_mul(n_ex).ok_or_else(overflow)?;
        let fixed_bytes = count as u128 * (size_of::<Snapshot>() + size_of::<f64>()) as u128
            + n_paths as u128 * size_of::<f64>() as u128
            + self.event_times.len() as u128 * size_of::<Option<usize>>() as u128
            + n_ex as u128 * (size_of::<usize>() + size_of::<Policy>()) as u128
            + training_legs as u128 * (size_of::<&[f64]>() + size_of::<f64>()) as u128;
        let allocated = check_run_storage(
            &config,
            self.terminal_time,
            self.event_times.len(),
            self.sampling_times.len(),
            fixed_bytes,
        )?;
        let (grid, event_step_indices, exercise_event_indices) = build_grid_with_exercise_map(
            &self.event_times,
            &self.exercise_times,
            self.terminal_time,
            &self.sampling_times,
        )?;
        let mut recorder = super::mc::rate_recorder(
            &Hw1fMcConfig {
                oos_lsmc: false,
                ..self.config
            },
            self.currency,
            &grid,
            "hull_white_issuer",
            self.training_groups,
            capture,
        )?;
        let mut event_exercise = vec![None; event_step_indices.len()];
        for (ex, event) in exercise_event_indices.into_iter().enumerate() {
            event_exercise[event] = Some(ex);
        }
        let mut snapshots = Vec::new();
        snapshots.try_reserve_exact(count).map_err(|_| overflow())?;
        snapshots.resize(count, Snapshot::default());
        let max_basis =
            ((MAX_WORKSPACE_BYTES as u128 - allocated) / size_of::<f64>() as u128) as usize;
        let mut basis_data = Vec::new();
        basis_data
            .try_reserve_exact((count * 4).min(max_basis))
            .map_err(|_| overflow())?;
        let mut full = vec![0.0; n_paths];
        let mut retained = vec![0.0; count];

        let driver = Hw1fPaths {
            model: &self.model,
            grid: &grid,
            event_step_indices: &event_step_indices,
            config: &config,
        };
        // Train first, then stream the held-out legs through the frozen policy.
        // Each Philox stream is evaluated once, always in its original order.
        driver.simulate(
            &payoff_factory,
            0..self.training_groups,
            None,
            |p, event, payoff: &P, r, bank, _| {
                if let Some(ex) = event_exercise[event]
                    && !payoff.is_path_inactive()
                {
                    let call = payoff.intrinsic_at(ex, r, self.currency)?;
                    let basis = payoff.continuation_basis(ex, self.exercise_times[ex], r);
                    if call.currency() != self.currency
                        || !call.amount().is_finite()
                        || !bank.is_finite()
                        || bank <= 0.0
                        || basis.is_empty()
                        || !basis.iter().all(|v| v.is_finite())
                    {
                        return Err(Error::Validation(format!(
                            "invalid issuer snapshot at decision {ex}"
                        )));
                    }
                    let basis_start = basis_data.len();
                    let basis_len = basis.len();
                    let needed = basis_start.checked_add(basis_len).ok_or_else(overflow)?;
                    if needed > max_basis {
                        return Err(Error::Validation(
                            "issuer continuation basis exceeds the workspace budget".into(),
                        ));
                    }
                    if needed > basis_data.capacity() {
                        let next = needed.max(basis_data.capacity() * 2).min(max_basis);
                        basis_data
                            .try_reserve_exact(next - basis_start)
                            .map_err(|_| overflow())?;
                    }
                    basis_data.extend_from_slice(&basis);
                    snapshots[p * n_ex + ex] = Snapshot {
                        basis_start,
                        basis_len,
                        common_state: payoff.common_decision_state(ex),
                        call: call.amount(),
                        bank,
                        retained_pv: 0.0,
                    };
                }
                Ok(false)
            },
            |p, payoff: &P| {
                let value = payoff.value(self.currency)?;
                if value.currency() != self.currency {
                    return Err(Error::Validation("invalid issuer cash currency".into()));
                }
                full[p] = value.amount();
                for ex in 0..n_ex {
                    let after = payoff.value_after(ex, self.currency)?;
                    let kept = full[p] - after.amount();
                    if !kept.is_finite() || after.currency() != self.currency {
                        return Err(Error::Validation("invalid retained cash".into()));
                    }
                    retained[p * n_ex + ex] = kept;
                }
                Ok(full[p])
            },
        )?;
        for (snapshot, kept) in snapshots.iter_mut().zip(retained) {
            snapshot.retained_pv = kept;
        }
        let mut policies = Vec::with_capacity(n_ex);
        let mut rows: Vec<&[f64]> = Vec::with_capacity(training_legs);
        let mut response: Vec<f64> = Vec::with_capacity(training_legs);
        let mut qr_scratch = Vec::new();
        for ex in (0..n_ex).rev() {
            let mut groups = 0;
            let mut last_group = None;
            rows.clear();
            response.clear();
            let mut common = None;
            for (p, pv) in full[..training_legs].iter().enumerate() {
                let s = &snapshots[p * n_ex + ex];
                if s.basis_len == 0 {
                    continue;
                }
                if common.is_some_and(|declared| declared != s.common_state) {
                    return Err(Error::Validation(
                        "inconsistent common-state declaration".into(),
                    ));
                }
                common = Some(s.common_state);
                let group = p / split.multiplicity;
                if last_group != Some(group) {
                    groups += 1;
                    last_group = Some(group);
                }
                rows.push(s.basis(&basis_data));
                response.push((pv - s.retained_pv) * s.bank);
            }
            let width = rows.first().map_or(0, |row| row.len());
            let scratch = rows.len() as u128 * (width as u128 + 1);
            let policy_slots = 2 * n_ex as u128 * width as u128;
            let svd_slots = 8 * width as u128 * width as u128;
            if basis_data.capacity() as u128
                + scratch.max(qr_scratch.capacity() as u128)
                + svd_slots
                + policy_slots
                > max_basis as u128
            {
                return Err(Error::Validation(
                    "issuer regression exceeds the workspace budget".into(),
                ));
            }
            if scratch > qr_scratch.capacity() as u128 {
                qr_scratch
                    .try_reserve_exact(scratch as usize - qr_scratch.len())
                    .map_err(|_| overflow())?;
            }
            let policy = Policy::fit(
                &rows,
                &response,
                groups,
                common.unwrap_or(false),
                self.rank_tolerance,
                self.svd_iterations,
                &mut qr_scratch,
            )
            .map_err(|e| {
                Error::Validation(format!(
                    "issuer decision {ex} at time {}: {e}",
                    self.exercise_times[ex]
                ))
            })?;
            for (p, pv) in full[..training_legs].iter_mut().enumerate() {
                let s = &snapshots[p * n_ex + ex];
                if s.basis_len > 0 && policy.exercise(s, &basis_data)? {
                    *pv = s.retained_pv + s.call / s.bank;
                }
            }
            policies.push(policy);
        }
        let called = std::cell::Cell::new(None);
        driver.simulate(
            &payoff_factory,
            self.training_groups..config.num_paths,
            recorder.as_mut(),
            |_, event, payoff: &P, rate, bank, trace| {
                if payoff.is_path_inactive() {
                    return Ok(false);
                }
                let Some(ex) = event_exercise[event] else {
                    return Ok(false);
                };
                let call = payoff.intrinsic_at(ex, rate, self.currency)?;
                let basis = payoff.continuation_basis(ex, self.exercise_times[ex], rate);
                if call.currency() != self.currency
                    || !call.amount().is_finite()
                    || basis.is_empty()
                    || !basis.iter().all(|v| v.is_finite())
                {
                    return Err(Error::Validation(format!(
                        "invalid issuer snapshot at decision {ex}"
                    )));
                }
                let state = Snapshot {
                    basis_start: 0,
                    basis_len: basis.len(),
                    common_state: payoff.common_decision_state(ex),
                    call: call.amount(),
                    bank,
                    retained_pv: 0.0,
                };
                let continuation = policies[n_ex - 1 - ex].continuation(&state, &basis)?;
                let exercise = state.call < continuation;
                if exercise {
                    called.set(Some((ex, state.call / bank)));
                }
                if let Some(leg) = trace {
                    let step = event_step_indices[event];
                    let time = grid.time(step);
                    leg.write(bank, |path| {
                        path.event(
                            if exercise { "call" } else { "continue" },
                            PricingEvent {
                                step,
                                time,
                                value: Some(continuation.min(state.call)),
                                continuation: Some(continuation),
                                exercise: Some(state.call),
                                ..Default::default()
                            },
                        )?;
                        if exercise {
                            path.outcome("call_time", time)?;
                            path.set_settlement(state.call);
                            path.cashflow(
                                "call",
                                CapturedCashflow {
                                    step,
                                    time,
                                    payment_time: Some(time),
                                    payment_date: payoff.exercise_date(ex),
                                    discount_factor: path.discount_factor(),
                                    amount: call,
                                    component: String::new(),
                                },
                            )?;
                        }
                        Ok(())
                    });
                }
                Ok(exercise)
            },
            |p, payoff: &P| {
                let value = payoff.value(self.currency)?;
                if value.currency() != self.currency {
                    return Err(Error::Validation("invalid issuer cash currency".into()));
                }
                let pv = issuer_path_pv(
                    value,
                    called.take(),
                    (0..n_ex).map(|ex| payoff.value_after(ex, self.currency)),
                )?;
                full[p] = pv;
                Ok(pv)
            },
        )?;
        let estimate =
            money_estimate_from_pairs(&full[training_legs..], split, 1.0, self.currency)?;
        Ok(super::mc::rate_result(
            estimate,
            &self.config,
            &grid,
            recorder,
            capture.is_some(),
        ))
    }

    fn validate_inputs(&self) -> Result<()> {
        if self.event_times.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Hw1fLsmcPricer requires at least one event time".into(),
            ));
        }
        if self.exercise_times.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Hw1fLsmcPricer requires at least one exercise time".into(),
            ));
        }
        if !self.rank_tolerance.is_finite()
            || self.rank_tolerance <= 0.0
            || self.rank_tolerance >= 1.0
            || self.svd_iterations == 0
            || self.training_groups < 2
            || self.config.num_paths < 2
        {
            return Err(Error::Validation("issuer policy requires positive SVD controls and at least two independent training and pricing groups".into()));
        }
        for schedule in [&self.event_times, &self.exercise_times] {
            if !schedule.iter().all(|t| t.is_finite() && *t > 0.0)
                || schedule.windows(2).any(|pair| pair[1] <= pair[0])
            {
                return Err(Error::Validation("issuer event and exercise times must be positive, finite and strictly increasing".into()));
            }
        }
        Ok(())
    }
}

// Select the held-out path settlement after checking every exercise split.
// A call replaces only the cashflows strictly after that decision.
fn issuer_path_pv(
    value: Money,
    selected: Option<(usize, f64)>,
    after: impl Iterator<Item = Result<Money>>,
) -> Result<f64> {
    let mut pv = value.amount();
    for (ex, amount_after) in after.enumerate() {
        let after = amount_after?;
        let kept = value.amount() - after.amount();
        if !kept.is_finite() || after.currency() != value.currency() {
            return Err(Error::Validation("invalid retained cash".into()));
        }
        if let Some((at, amount)) = selected
            && ex == at
        {
            pv = kept + amount;
        }
    }
    Ok(pv)
}

/// Return type of [`build_grid_with_exercise_map`]: `(grid, event_step_indices, exercise_event_indices)`.
type GridWithExerciseMap = (TimeGrid, Vec<usize>, Vec<usize>);

/// Build grid + map each exercise time to its position within
/// `event_step_indices` (i.e., the index of the event that coincides with
/// the exercise date).
fn build_grid_with_exercise_map(
    event_times: &[f64],
    exercise_times: &[f64],
    maturity: f64,
    sampling_times: &[f64],
) -> Result<GridWithExerciseMap> {
    let (grid, event_step_indices) =
        build_event_aligned_grid(event_times, maturity, sampling_times)?;
    let mut exercise_event_indices = Vec::with_capacity(exercise_times.len());
    for &t in exercise_times {
        let pos = event_times
            .iter()
            .position(|&e| e.total_cmp(&t).is_eq())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "exercise time {t} not in event_times"
                ))
            })?;
        exercise_event_indices.push(pos);
    }
    Ok((grid, event_step_indices, exercise_event_indices))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_issuer_decisions_fail_and_common_state_uses_conditional_mean() {
        let rows: Vec<&[f64]> = vec![&[1.0], &[1.0]];
        let mut scratch = Vec::new();
        assert!(Policy::fit(&rows, &[0.0, 30.0], 1, true, 1e-12, 1000, &mut scratch).is_err());
        let policy = Policy::fit(&rows, &[0.0, 30.0], 2, true, 1e-12, 1000, &mut scratch)
            .expect("conditional mean");
        let basis_data = [1.0];
        let state = Snapshot {
            basis_start: 0,
            basis_len: 1,
            common_state: true,
            call: 10.0,
            bank: 1.0,
            retained_pv: 0.0,
        };
        assert!(policy.exercise(&state, &basis_data).unwrap());
        let rows: Vec<&[f64]> = vec![&[1.0, 2.0], &[1.0, 2.0]];
        assert!(Policy::fit(&rows, &[10.0, 20.0], 2, false, 1e-12, 1000, &mut scratch).is_err());
    }

    // The production callable range accrual settles all its coupons on
    // redemption. Its end-to-end tests live in valuations-exotics. Exercise
    // the driver's intermediate-cash contract with fixed path inputs here.
    #[test]
    fn issuer_path_preserves_a_coupon_paid_before_exercise() {
        // Independently discounted USD 50,000 at year 1 and USD 1,000,000
        // at year 2, with a par call at 1.5 years. Flat continuous rates
        // are -2% and 3%. Allow 1e-8 USD for decimal/binary64 conversion.
        let full = Money::from_model_value(1_091_820.841_193_726, Currency::USD).unwrap();
        let redemption = Money::from_model_value(1_040_810.774_192_388_2, Currency::USD).unwrap();
        let pv = issuer_path_pv(
            full,
            Some((0, 1_030_454.533_953_517)),
            [Ok(redemption)].into_iter(),
        )
        .unwrap();
        assert!((pv - 1_081_464.600_954_854_9).abs() < 1e-8);
        let full = Money::from_model_value(990_286.810_261_674_1, Currency::USD).unwrap();
        let redemption = Money::from_model_value(941_764.533_584_248_7, Currency::USD).unwrap();
        let pv = issuer_path_pv(full, None, [Ok(redemption)].into_iter()).unwrap();
        assert!((pv - 990_286.810_261_674_1).abs() < 1e-8);
        let wrong_currency = Money::from((1_i64, Currency::EUR));
        assert!(issuer_path_pv(full, None, [Ok(wrong_currency)].into_iter()).is_err());
    }

    #[derive(Debug, Clone)]
    struct TwoCouponCallablePayoff {
        coupon_1: f64,
        coupon_2: f64,
        notional: f64,
        calls: [f64; 2],
        event_idx: usize,
        bank_c1: f64,
        bank_c2: f64,
        bank_mat: f64,
    }

    impl crate::monte_carlo::traits::Payoff for TwoCouponCallablePayoff {
        fn on_event(
            &mut self,
            s: &mut crate::monte_carlo::traits::PathState,
        ) -> finstack_quant_core::Result<()> {
            let bank = s
                .get_key(crate::monte_carlo::traits::StateKey::BankAccount)
                .unwrap_or(1.0);
            match self.event_idx {
                0 => self.bank_c1 = bank,
                2 => self.bank_c2 = bank,
                4 => self.bank_mat = bank,
                _ => {}
            }
            self.event_idx += 1;
            Ok(())
        }

        fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
            Money::from_model_value(
                self.coupon_1 / self.bank_c1
                    + self.coupon_2 / self.bank_c2
                    + self.notional / self.bank_mat,
                ccy,
            )
        }

        fn reset(&mut self) {
            self.event_idx = 0;
            self.bank_c1 = 1.0;
            self.bank_c2 = 1.0;
            self.bank_mat = 1.0;
        }
    }

    impl ExerciseBoundaryPayoff for TwoCouponCallablePayoff {
        fn intrinsic_at(
            &self,
            exercise_idx: usize,
            _short_rate: f64,
            ccy: Currency,
        ) -> finstack_quant_core::Result<Money> {
            Money::from_model_value(self.calls[exercise_idx], ccy)
        }

        fn continuation_basis(&self, _ex: usize, _t: f64, r: f64) -> Vec<f64> {
            crate::rates::hw1f::exercise::ShortRateBasis::new(2)
                .expect("valid basis")
                .row(r)
        }

        fn value_after(
            &self,
            exercise_idx: usize,
            ccy: Currency,
        ) -> finstack_quant_core::Result<Money> {
            let pv_after = match exercise_idx {
                0 => self.coupon_2 / self.bank_c2 + self.notional / self.bank_mat,
                1 => self.notional / self.bank_mat,
                _ => 0.0,
            };
            Money::from_model_value(pv_after, ccy)
        }
    }

    #[test]
    fn training_backward_induction_preserves_nonzero_retained_pv() {
        let run = |df_10y: f64, coupon_1: f64, coupon_2: f64, calls: [f64; 2]| -> f64 {
            let pricer = Hw1fLsmcPricer {
                model: crate::rates::hw1f::fitted::test_model(0.05, 0.0005, df_10y),
                training_groups: 400,
                rank_tolerance: 1e-12,
                svd_iterations: 1000,
                terminal_time: 3.0,
                sampling_times: Vec::new(),
                event_times: vec![1.0, 1.5, 2.0, 2.5, 3.0],
                exercise_times: vec![1.5, 2.5],
                config: Hw1fMcConfig {
                    num_paths: 400,
                    ..Default::default()
                },
                currency: Currency::USD,
            };
            pricer
                .price(
                    || TwoCouponCallablePayoff {
                        coupon_1,
                        coupon_2,
                        notional: 1_000_000.0,
                        calls,
                        event_idx: 0,
                        bank_c1: 1.0,
                        bank_c2: 1.0,
                        bank_mat: 1.0,
                    },
                    None,
                )
                .expect("LSMC pricing succeeds")
                .estimate
                .mean
                .amount()
        };

        // Case 1 (-2% rate): calls at first exercise t=1.5; coupon_1 at t=1.0 survives.
        // Analytic zero-vol PV = 50_000*exp(0.02) + 1_000_000*exp(0.03).
        let pv_call_first = run(
            1.221_402_758_160_169_9,
            50_000.0,
            50_000.0,
            [1_000_000.0, 1_000_000.0],
        );
        assert!(
            (pv_call_first - 1_081_464.600_954_854_9).abs() < 1_000.0,
            "first-call PV {pv_call_first}"
        );

        // Case 2 (+3% rate, large pre-call coupon_1=200k): must subtract retained_pv
        // from regression response so coupon_1 does not trigger a spurious call.
        // Analytic zero-vol PV = 200_000*exp(-0.03) + 30_000*exp(-0.06) + 1_000_000*exp(-0.09).
        let pv_no_call = run(
            0.740_818_220_681_717_9,
            200_000.0,
            30_000.0,
            [1_000_000.0, 1_000_000.0],
        );
        assert!(
            (pv_no_call - 1_136_273.227_988_457_3).abs() < 1_000.0,
            "no-call PV {pv_no_call}"
        );

        // Case 3 (+1% rate, lower second call 980k): calls at t=2.5 (ex=1) updating
        // *pv = s.retained_pv + s.call/s.bank, then continues at t=1.5 (ex=0)
        // because continuation (~980.2k) < 1_000_000.
        // Analytic zero-vol PV = 40_000*exp(-0.01) + 10_000*exp(-0.02) + 980_000*exp(-0.025).
        let pv_second_call = run(
            0.904_837_418_035_959_5,
            40_000.0,
            10_000.0,
            [1_000_000.0, 980_000.0],
        );
        assert!(
            (pv_second_call - 1_005_207.693_870_800_2).abs() < 1_000.0,
            "second-call PV {pv_second_call}"
        );
    }
}
