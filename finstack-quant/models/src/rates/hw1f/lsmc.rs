//! Callable issuer policies trained on separate independent base streams and replayed in contractual order.

use super::FittedHullWhite;
use crate::capture::{CapturedCashflow, PricingEvent};
use crate::monte_carlo::rng::fbm::dot_product;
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
            for j in 0..width {
                let col_start = j * m;
                let tail_start = col_start + j + 1;
                let col_end = col_start + m;
                let alpha = scratch[col_start + j];
                let tail_sq =
                    dot_product(&scratch[tail_start..col_end], &scratch[tail_start..col_end]);
                let norm_sq = alpha * alpha + tail_sq;
                let (col_j, remaining) = scratch[col_start..].split_at_mut(m);
                let (diag_slot, tail) = col_j[j..m].split_at_mut(1);
                let tau = if norm_sq.is_finite() && norm_sq > 1.0e-200 {
                    if tail_sq == 0.0 {
                        continue;
                    }
                    let norm = norm_sq.sqrt();
                    let beta = if alpha >= 0.0 { -norm } else { norm };
                    let v0 = alpha - beta;
                    let inv_v0 = 1.0 / v0;
                    for v in tail.iter_mut() {
                        *v *= inv_v0;
                    }
                    diag_slot[0] = beta;
                    -v0 / beta
                } else {
                    let mut tail_max = 0.0_f64;
                    for &v in tail.iter() {
                        tail_max = tail_max.max(v.abs());
                    }
                    if tail_max == 0.0 {
                        continue;
                    }
                    let max_abs = alpha.abs().max(tail_max);
                    let s_alpha = alpha / max_abs;
                    let mut s_tail_sq = 0.0_f64;
                    for &v in tail.iter() {
                        let sv = v / max_abs;
                        s_tail_sq += sv * sv;
                    }
                    let s_norm = (s_alpha * s_alpha + s_tail_sq).sqrt();
                    let s_beta = if s_alpha >= 0.0 { -s_norm } else { s_norm };
                    let s_v0 = s_alpha - s_beta;
                    let inv_v0 = 1.0 / (max_abs * s_v0);
                    for v in tail.iter_mut() {
                        *v *= inv_v0;
                    }
                    diag_slot[0] = max_abs * s_beta;
                    -s_v0 / s_beta
                };
                for other in remaining.chunks_exact_mut(m) {
                    let other_j = other[j];
                    let dot = dot_product(tail, &other[j + 1..m]);
                    let scale = tau * (other_j + dot);
                    other[j] = other_j - scale;
                    for (dst, &vi) in other[j + 1..m].iter_mut().zip(tail.iter()) {
                        *dst -= scale * vi;
                    }
                }
            }
            let mut r_mat = DMatrix::<f64>::zeros(width, width);
            for c in 0..width {
                let col = &scratch[c * m..(c + 1) * m];
                for r in 0..=c {
                    r_mat[(r, c)] = col[r];
                }
            }
            let rhs_col = &scratch[width * m..(width + 1) * m];
            let qt_y = DVector::from_iterator(width, rhs_col[..width].iter().copied());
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
                let selected = called.take();
                let mut pv = value.amount();
                for ex in 0..n_ex {
                    let after = payoff.value_after(ex, self.currency)?;
                    let kept = value.amount() - after.amount();
                    if !kept.is_finite() || after.currency() != self.currency {
                        return Err(Error::Validation("invalid retained cash".into()));
                    }
                    if let Some((at, amount)) = selected
                        && ex == at
                    {
                        pv = kept + amount;
                    }
                }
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
    use crate::monte_carlo::traits::Payoff;
    use crate::rates::hw1f::ShortRateBasis;
    use finstack_quant_core::money::Money;

    use crate::monte_carlo::traits::{PathState, StateKey};

    /// Zero-coupon-bond payoff: pays `notional` at maturity (the last event),
    /// discounted pathwise via the bank-account numeraire exposed by the
    /// harness. Callable at par at every exercise date via `intrinsic_at`,
    /// which (per the trait contract) returns the *undiscounted* at-exercise
    /// value.
    #[derive(Debug, Clone)]
    struct ParPayoff {
        notional: f64,
        call_price: f64,
        bank_at_last_event: f64,
    }
    impl Payoff for ParPayoff {
        fn on_event(&mut self, s: &mut PathState) -> finstack_quant_core::Result<()> {
            self.bank_at_last_event = s.get_key(StateKey::BankAccount).unwrap_or(1.0);
            Ok(())
        }
        fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
            Money::new(self.notional / self.bank_at_last_event, ccy)
        }
        fn reset(&mut self) {
            self.bank_at_last_event = 1.0;
        }
    }
    impl ExerciseBoundaryPayoff for ParPayoff {
        fn intrinsic_at(
            &self,
            _i: usize,
            _r: f64,
            ccy: Currency,
        ) -> finstack_quant_core::Result<Money> {
            Money::new(self.call_price, ccy)
        }
        fn continuation_basis(&self, _i: usize, _t: f64, r: f64) -> Vec<f64> {
            ShortRateBasis::new(2).expect("valid basis").row(r)
        }
    }

    fn par_payoff() -> ParPayoff {
        ParPayoff {
            notional: 1_000_000.0,
            call_price: 1_000_000.0,
            bank_at_last_event: 1.0,
        }
    }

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

    /// With θ = r0 the short rate stays near r0 and the at-exercise
    /// continuation (par discounted from maturity) is always *below* par, so
    /// the issuer never calls: the LSMC PV is the pathwise-discounted ZCB
    /// price `notional · E[1/B(2)] ≈ notional · e^{−r0·2}`.
    #[test]
    fn noexercise_equals_discounted_par() {
        let pricer = Hw1fLsmcPricer {
            model: crate::rates::hw1f::fitted::test_model(0.05, 0.001, 0.03),
            training_groups: 1000,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 2.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0, 2.0],
            exercise_times: vec![1.0, 2.0],
            config: Hw1fMcConfig {
                num_paths: 1000,
                ..Default::default()
            },
            currency: Currency::USD,
        };
        let est = pricer.price(par_payoff, None).expect("ok").estimate;
        let expected = 1_000_000.0 * (-0.03_f64 * 2.0).exp();
        assert!(
            (est.mean.amount() - expected).abs() < 0.002 * expected,
            "mean {} should be near discounted par {expected}",
            est.mean.amount()
        );
    }

    #[test]
    fn heldout_single_call_agrees_with_bond_less_issuer_option() {
        let pricer = Hw1fLsmcPricer {
            model: crate::rates::hw1f::fitted::test_model(0.05, 0.02, 0.03),
            training_groups: 4000,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 5.0,
            sampling_times: Vec::new(),
            event_times: vec![2.0, 5.0],
            exercise_times: vec![2.0],
            config: Hw1fMcConfig {
                num_paths: 8000,
                antithetic: true,
                ..Default::default()
            },
            currency: Currency::USD,
        };
        let result = pricer
            .price(
                || ParPayoff {
                    notional: 100.0,
                    call_price: 96.0,
                    bank_at_last_event: 1.0,
                },
                None,
            )
            .expect("single call")
            .estimate;
        assert!(
            (result.mean.amount() - 85.0525230976).abs()
                < 4.0 * result.stderr.expect("sampled HW1F estimate") + 0.01,
            "{} ± {}",
            result.mean.amount(),
            result.stderr.expect("sampled HW1F estimate")
        );
        assert_eq!(result.num_paths, 8000);
        assert_eq!(result.num_simulated_paths, 16000);
        result.validate().expect("pricing legs exclude training");
    }

    /// Coupon-bearing payoff: pays `coupon` at the first event (t=1.0) and
    /// `notional` at the last event (t=2.0); callable at par at t=1.5.
    /// `value_after` excludes the coupon (paid before the exercise date).
    #[derive(Debug, Clone)]
    struct CouponThenBulletPayoff {
        coupon: f64,
        notional: f64,
        event_idx: usize,
        bank_at_coupon: f64,
        bank_at_maturity: f64,
    }
    impl Payoff for CouponThenBulletPayoff {
        fn on_event(&mut self, s: &mut PathState) -> finstack_quant_core::Result<()> {
            let bank = s.get_key(StateKey::BankAccount).unwrap_or(1.0);
            match self.event_idx {
                0 => self.bank_at_coupon = bank,
                2 => self.bank_at_maturity = bank,
                _ => {}
            }
            self.event_idx += 1;
            Ok(())
        }
        fn capture(
            &self,
            state: &PathState,
            currency: Currency,
            path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
        ) -> Result<()> {
            let (component, cash) = match self.event_idx {
                1 => ("coupon", self.coupon),
                3 => ("redemption", self.notional),
                _ => return Ok(()),
            };
            path.cashflow(
                component,
                CapturedCashflow {
                    step: state.step,
                    time: state.time,
                    payment_time: Some(state.time),
                    payment_date: None,
                    discount_factor: path.discount_factor(),
                    amount: Money::from_model_value(cash, currency)?,
                    component: String::new(),
                },
            )
        }
        fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
            Money::new(
                self.coupon / self.bank_at_coupon + self.notional / self.bank_at_maturity,
                ccy,
            )
        }
        fn reset(&mut self) {
            self.event_idx = 0;
            self.bank_at_coupon = 1.0;
            self.bank_at_maturity = 1.0;
        }
    }
    impl ExerciseBoundaryPayoff for CouponThenBulletPayoff {
        fn intrinsic_at(
            &self,
            _i: usize,
            _r: f64,
            ccy: Currency,
        ) -> finstack_quant_core::Result<Money> {
            Money::new(self.notional, ccy)
        }
        fn continuation_basis(&self, _i: usize, _t: f64, r: f64) -> Vec<f64> {
            ShortRateBasis::new(2).expect("valid basis").row(r)
        }
        fn value_after(&self, _i: usize, ccy: Currency) -> finstack_quant_core::Result<Money> {
            Money::new(self.notional / self.bank_at_maturity, ccy)
        }
    }

    fn coupon_payoff() -> CouponThenBulletPayoff {
        CouponThenBulletPayoff {
            coupon: 50_000.0,
            notional: 1_000_000.0,
            event_idx: 0,
            bank_at_coupon: 1.0,
            bank_at_maturity: 1.0,
        }
    }

    fn coupon_pricer(r0: f64) -> Hw1fLsmcPricer {
        Hw1fLsmcPricer {
            model: crate::rates::hw1f::fitted::test_model(0.05, 0.001, r0),
            training_groups: 1000,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 2.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0, 1.5, 2.0],
            exercise_times: vec![1.5],
            config: Hw1fMcConfig {
                num_paths: 1000,
                ..Default::default()
            },
            currency: Currency::USD,
        }
    }

    /// Negative rates make the at-exercise continuation (par discounted at a
    /// negative rate) exceed par, so the issuer always calls at t=1.5. The
    /// coupon paid at t=1.0 — before the call date — must survive the
    /// exercise overwrite: PV = c·e^{0.02·1} + N·e^{0.02·1.5} (always-exercise
    /// analytic bound). The pre-fix harness dropped the coupon on call.
    #[test]
    fn coupon_before_exercise_survives_call() {
        let est = coupon_pricer(-0.02)
            .price(coupon_payoff, None)
            .expect("ok")
            .estimate;
        let expected = 50_000.0 * (0.02_f64).exp() + 1_000_000.0 * (0.03_f64).exp();
        assert!(
            (est.mean.amount() - expected).abs() < 0.002 * expected,
            "mean {} should be near always-exercise bound {expected}",
            est.mean.amount()
        );
    }

    /// Positive rates make the continuation (par discounted) below par, so
    /// the issuer never calls: PV = c·e^{−0.03·1} + N·e^{−0.03·2}
    /// (no-exercise analytic bound).
    #[test]
    fn coupon_payoff_noexercise_equals_analytic() {
        let est = coupon_pricer(0.03)
            .price(coupon_payoff, None)
            .expect("ok")
            .estimate;
        let expected = 50_000.0 * (-0.03_f64).exp() + 1_000_000.0 * (-0.06_f64).exp();
        assert!(
            (est.mean.amount() - expected).abs() < 0.002 * expected,
            "mean {} should be near no-exercise bound {expected}",
            est.mean.amount()
        );
    }

    /// Split-sample (out-of-sample) LSMC should also reach the discounted-par
    /// value on the no-call setup, and report stats over the pricing half only.
    #[test]
    fn pricing_samples_exclude_the_training_groups() {
        let pricer = Hw1fLsmcPricer {
            model: crate::rates::hw1f::fitted::test_model(0.05, 0.001, 0.03),
            training_groups: 1000,
            rank_tolerance: 1e-12,
            svd_iterations: 1000,
            terminal_time: 2.0,
            sampling_times: Vec::new(),
            event_times: vec![1.0, 2.0],
            exercise_times: vec![1.0, 2.0],
            config: Hw1fMcConfig {
                num_paths: 400,
                antithetic: false, // partition by raw stream parity is easiest to verify without anti
                oos_lsmc: true,
                ..Default::default()
            },
            currency: Currency::USD,
        };
        let est = pricer.price(par_payoff, None).expect("ok").estimate;
        let expected = 1_000_000.0 * (-0.03_f64 * 2.0).exp();
        assert!(
            (est.mean.amount() - expected).abs() < 0.005 * expected,
            "mean {} should be near discounted par {expected}",
            est.mean.amount()
        );
        // The pricing half is half the path count: 200 of 400.
        assert_eq!(est.num_paths, 400);
    }

    #[test]
    fn issuer_capture_reports_only_held_out_paths_through_call() {
        use crate::capture::{CaptureRequest, PathRequest, with_capture};
        let pricer = coupon_pricer(-0.02);
        let price = || pricer.price(coupon_payoff, None).map(|r| r.estimate);
        let plain = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(3, 12).with_payoffs()),
            tree: None,
        };
        let (estimate, result) = with_capture(Some(&request), price).unwrap();
        assert_eq!(estimate.mean, plain.mean);
        assert_eq!(estimate.stderr, plain.stderr);
        let dataset = result.unwrap().paths.unwrap();
        assert_eq!(dataset.num_paths_total, 2000);
        assert_eq!(dataset.paths.len(), 3);
        for path in dataset.paths {
            assert_eq!(
                path.outcomes["simulation_path_id"],
                (path.path_id + 2000) as f64
            );
            assert_eq!(path.times.last(), Some(&1.5));
            assert_eq!(path.termination_step, Some(2));
            assert_eq!(path.payoffs.last().copied().flatten(), path.settlement);
            let call = path.events.last().unwrap();
            assert_eq!(call.kind, "call");
            assert!(call.continuation > call.exercise);
            let payment = path.cashflows.last().unwrap();
            assert_eq!(path.cashflows.len(), 2);
            assert_eq!(path.cashflows[0].component, "coupon");
            let pv: f64 = path
                .cashflows
                .iter()
                .map(|flow| flow.amount.amount() * flow.discount_factor.unwrap())
                .sum();
            assert!((path.pv - pv).abs() < 1e-8);
            assert_eq!(payment.component, "call");
            assert_eq!(payment.payment_time, Some(1.5));
            assert_eq!(payment.payment_date, None);
            assert_eq!(
                payment.discount_factor,
                Some(path.states[2 * payment.step + 1].recip())
            );
        }
    }
}
