//! Calibration of the two-factor lattice: Ho-Lee theta fitting, hazard floors,
//! correlation feasibility and variance-retention diagnostics.

use super::tree::{FactorGrid, FactorRow, node_terms_table};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};

use super::*;

impl RatesCreditTree {
    /// Scan one calibrated factor's lattice for conditional-variance loss.
    ///
    /// Visits exactly the `(step, node)` pairs the backward induction visits
    /// (`step in 0..steps`, matching [`Self::scan_correlation_feasibility`] and
    /// `price_with_node_coupons`), evaluating the same per-node marginal
    /// probability pricing uses. Without mean reversion every `p` is exactly ½
    /// and retention is uniformly `1.0`, so the scan is skipped.
    pub(super) fn scan_variance_retention(
        levels: &[FactorRow],
        steps: usize,
        reference: f64,
        kappa: f64,
        sigma: f64,
        dt: f64,
    ) -> VarianceRetention {
        if kappa <= 0.0 || levels.is_empty() {
            return VarianceRetention::default();
        }
        let mut out = VarianceRetention {
            min_retention: 1.0,
            worst_step: 0,
            clamped_nodes: 0,
            total_nodes: 0,
        };
        let scale = Self::prob_scale(kappa, sigma, dt);
        for (step, row) in levels.iter().enumerate().take(steps) {
            for x in row.values() {
                let p = Self::up_prob_from_scale(x, reference, scale);
                let retention = 4.0 * p * (1.0 - p);
                out.total_nodes += 1;
                if p <= 0.0 || p >= 1.0 {
                    out.clamped_nodes += 1;
                }
                if retention < out.min_retention {
                    out.min_retention = retention;
                    out.worst_step = step;
                }
            }
        }
        out
    }

    /// Node hazard actually used by calibration and pricing.
    ///
    /// The additive-normal factor can go negative on a wide lattice; a
    /// negative hazard is not a credit state. Both the forward Arrow-Debreu
    /// recursion and the backward induction pass every node hazard through
    /// this same transform, which is what makes them exact duals and lets the
    /// tree reproduce the survival curve as the valuator sees it.
    #[inline]
    pub(super) fn effective_hazard(raw: f64) -> f64 {
        raw.max(0.0)
    }

    /// Validate explicit conditional calibration targets and return `(dt, T)`.
    pub(super) fn validate_calibration_targets(
        &self,
        targets: &RatesCreditCalibrationTargets,
    ) -> Result<(f64, f64)> {
        let steps = self.config.steps;
        if steps == 0 {
            return Err(Error::Validation(
                "rates-credit tree calibration requires at least one step".to_string(),
            ));
        }
        let expected_len = steps + 1;
        for (name, len) in [
            ("times", targets.times.len()),
            ("discount_factors", targets.discount_factors.len()),
            (
                "survival_probabilities",
                targets.survival_probabilities.len(),
            ),
        ] {
            if len != expected_len {
                return Err(Error::Validation(format!(
                    "rates-credit calibration {name} must contain steps + 1 = \
                     {expected_len} values, got {len}"
                )));
            }
        }

        let origin = targets.times[0];
        if !origin.is_finite() || origin.abs() > 1e-12 {
            return Err(Error::Validation(format!(
                "rates-credit calibration times must start at 0.0, got {origin}"
            )));
        }
        let dt = targets.times[1] - origin;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(format!(
                "rates-credit calibration requires a positive finite first time step, got {dt}"
            )));
        }
        let spacing_tolerance = 1e-12_f64.max(dt.abs() * 1e-10);
        for (step, pair) in targets.times.windows(2).enumerate() {
            let actual_dt = pair[1] - pair[0];
            if !pair[1].is_finite()
                || actual_dt <= 0.0
                || (actual_dt - dt).abs() > spacing_tolerance
            {
                return Err(Error::Validation(format!(
                    "rates-credit calibration requires an evenly spaced, strictly increasing \
                     time grid; interval {step} has width {actual_dt}, expected {dt}"
                )));
            }
        }

        for (name, values) in [
            ("discount_factors", targets.discount_factors.as_slice()),
            (
                "survival_probabilities",
                targets.survival_probabilities.as_slice(),
            ),
        ] {
            if (values[0] - 1.0).abs() > 1e-12 {
                return Err(Error::Validation(format!(
                    "conditional {name} must start at 1.0, got {}",
                    values[0]
                )));
            }
            if let Some((index, value)) = values
                .iter()
                .copied()
                .enumerate()
                .find(|(_, value)| !value.is_finite() || *value <= 0.0)
            {
                return Err(Error::Validation(format!(
                    "rates-credit calibration {name}[{index}] must be positive and finite, \
                     got {value}"
                )));
            }
        }
        for (step, pair) in targets.survival_probabilities.windows(2).enumerate() {
            if pair[1] > pair[0] + 1e-12 || pair[1] > 1.0 + 1e-12 {
                return Err(Error::Validation(format!(
                    "conditional survival probabilities must be non-increasing and at most \
                     1.0; interval {step} moves from {} to {}",
                    pair[0], pair[1]
                )));
            }
        }
        if !targets.recovery_rate.is_finite() || !(0.0..=1.0).contains(&targets.recovery_rate) {
            return Err(Error::Validation(format!(
                "rates-credit recovery_rate must be finite and in [0, 1], got {}",
                targets.recovery_rate
            )));
        }

        for (name, value) in [
            ("rate_vol", self.config.rate_vol),
            ("hazard_vol", self.config.hazard_vol),
            ("rate_mean_reversion", self.config.rate_mean_reversion),
            ("hazard_mean_reversion", self.config.hazard_mean_reversion),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::Validation(format!(
                    "rates-credit {name} must be non-negative and finite, got {value}"
                )));
            }
        }
        if !self.config.correlation.is_finite() || !(-1.0..=1.0).contains(&self.config.correlation)
        {
            return Err(Error::Validation(format!(
                "rates-credit correlation must be finite and in [-1, 1], got {}",
                self.config.correlation
            )));
        }

        for (name, kappa) in [
            ("rate_mean_reversion", self.config.rate_mean_reversion),
            ("hazard_mean_reversion", self.config.hazard_mean_reversion),
        ] {
            if kappa > KAPPA_MAX {
                return Err(Error::Validation(format!(
                    "{name} = {kappa:.4} exceeds the binomial-lattice limit \
                     (KAPPA_MAX = {KAPPA_MAX}). At this speed the conditional variance of \
                     the factor collapses to a fraction of its intended value, which \
                     degrades option-value accuracy for callable bonds and term loans. \
                     Use HullWhiteTree for mean reversion above this threshold."
                )));
            }
        }

        Ok((dt, targets.times[steps]))
    }

    /// Calibrate both factors to explicit conditional targets using
    /// Arrow-Debreu forward induction.
    ///
    /// The rate factor matches `discount_factors`, and the hazard factor
    /// matches `survival_probabilities`. Calibration commits atomically: when
    /// validation or fitting fails, any earlier successful calibration on this
    /// instance remains unchanged.
    ///
    /// # Arguments
    ///
    /// * `targets` - evenly spaced coordinates and conditional discount,
    ///   survival, and recovery inputs measured from the valuation origin
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the grid, targets, recovery, or model
    /// configuration is invalid, or when the requested correlation is not
    /// attainable on the calibrated lattice.
    pub fn calibrate(&mut self, targets: &RatesCreditCalibrationTargets) -> Result<()> {
        let (dt, _) = self.validate_calibration_targets(targets)?;
        let steps = self.config.steps;

        // A failed recalibration must not leave mixed old/new factors.
        let mut candidate = Self::new(self.config.clone());
        candidate.recovery_rate = targets.recovery_rate;
        candidate.calibration_times = targets.times.clone();

        candidate.rate_ref = Self::initial_instantaneous(targets.discount_factors[1], dt);
        candidate.hazard_ref = Self::initial_instantaneous(targets.survival_probabilities[1], dt);

        let rate_vol = candidate.config.rate_vol;
        let rate_kappa = candidate.config.rate_mean_reversion;
        let rate_ref = candidate.rate_ref;
        let rate_scale = Self::prob_scale(rate_kappa, rate_vol, dt);
        candidate.rate_prob_scale = rate_scale;
        let (calibrated_rates, _) = candidate.calibrate_factor_ho_lee(
            FactorGrid {
                steps,
                dt,
                sigma: rate_vol,
                floor_at_zero: false,
            },
            &targets.discount_factors,
            |r| Self::up_prob_from_scale(r, rate_ref, rate_scale),
        )?;
        candidate.calibrated_rates = calibrated_rates;

        let hazard_vol = candidate.config.hazard_vol;
        let hazard_kappa = candidate.config.hazard_mean_reversion;
        let hazard_ref = candidate.hazard_ref;
        let hazard_scale = Self::prob_scale(hazard_kappa, hazard_vol, dt);
        candidate.hazard_prob_scale = hazard_scale;
        let (calibrated_hazards, saturation) = candidate.calibrate_factor_ho_lee(
            FactorGrid {
                steps,
                dt,
                sigma: hazard_vol,
                floor_at_zero: true,
            },
            &targets.survival_probabilities,
            |h| Self::up_prob_from_scale(h, hazard_ref, hazard_scale),
        )?;
        candidate.calibrated_hazards = calibrated_hazards;
        candidate.hazard_floor_saturation = saturation;

        candidate.validate_correlation_feasibility(dt)?;

        candidate.rate_terms = node_terms_table(&candidate.calibrated_rates, |step, rate| {
            candidate.rate_node_terms(step, rate, dt)
        });
        candidate.hazard_terms = node_terms_table(&candidate.calibrated_hazards, |step, hazard| {
            candidate.hazard_node_terms(step, hazard, dt)
        });

        *self = candidate;
        Ok(())
    }

    /// Verify the configured correlation is attainable at every node pair.
    ///
    /// Two Bernoulli marginals admit a correlation only inside their Fréchet
    /// bounds. With both mean reversions zero every marginal is exactly ½ and
    /// the whole range `[-1, 1]` is attainable, so the scan is skipped. Mean
    /// reversion skews the corner nodes' marginals away from ½ and shrinks the
    /// attainable interval sharply: with both speeds at [`KAPPA_MAX`] over a
    /// five-year lattice the feasible `|ρ|` measures about `0.12`
    /// (σ_r = 0.012, σ_λ = 0.05, 40 steps). The exact bound depends on the
    /// volatilities and step count as well — the skew scales like
    /// `κ·(x − x_ref)·√Δt / (2σ)` — so callers should read it from
    /// [`Self::max_feasible_correlation`] rather than assume a fixed number.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the offending step and node pair,
    /// their marginal probabilities, and the largest `|ρ|` feasible across the
    /// whole lattice.
    pub(super) fn validate_correlation_feasibility(&self, dt: f64) -> Result<()> {
        let rho = self.config.correlation;
        if rho == 0.0 {
            return Ok(());
        }
        // Without mean reversion every marginal is ½ and any |ρ| ≤ 1 is
        // attainable, so there is nothing to scan.
        if self.config.rate_mean_reversion == 0.0 && self.config.hazard_mean_reversion == 0.0 {
            return Ok(());
        }

        let (lattice_lo, lattice_hi, worst) = self.scan_correlation_feasibility(dt, Some(rho));
        let Some((step, i, j, p_r, p_h, node_lo, node_hi)) = worst else {
            return Ok(());
        };
        let max_feasible_abs = lattice_lo.abs().min(lattice_hi.abs()).max(0.0);
        Err(Error::Validation(format!(
            "rate_credit_correlation = {rho:.4} is not attainable on this lattice. \
             At step {step}, rate node {i} / hazard node {j}, the marginal \
             up-probabilities are p_r = {p_r:.4} and p_h = {p_h:.4}, whose Fréchet \
             bounds admit only ρ ∈ [{node_lo:.4}, {node_hi:.4}]. Across the whole \
             lattice the attainable interval is [{lattice_lo:.4}, {lattice_hi:.4}], \
             so the largest usable |ρ| is {max_feasible_abs:.4}. Mean reversion is \
             what narrows this: it skews the corner nodes' marginals away from ½. \
             Reduce |ρ|, or reduce the mean-reversion speeds \
             (rate κ = {kappa_r}, hazard κ = {kappa_h}).",
            kappa_r = self.config.rate_mean_reversion,
            kappa_h = self.config.hazard_mean_reversion,
        )))
    }

    /// Non-degenerate minimum and maximum marginal up-probabilities in a row.
    ///
    /// Degenerate marginals carry no correlation and therefore impose no
    /// Fréchet constraint. The returned indices preserve a useful diagnostic
    /// node when an extrema pair rejects the requested correlation.
    pub(super) fn marginal_probability_extrema(
        row: FactorRow,
        reference: f64,
        kappa: f64,
        sigma: f64,
        dt: f64,
    ) -> Option<((usize, f64), (usize, f64))> {
        let scale = Self::prob_scale(kappa, sigma, dt);
        let mut minimum: Option<(usize, f64)> = None;
        let mut maximum: Option<(usize, f64)> = None;
        for (index, level) in row.values().enumerate() {
            let probability = Self::up_prob_from_scale(level, reference, scale);
            if probability <= 0.0 || probability >= 1.0 {
                continue;
            }
            if minimum.is_none_or(|(_, current)| probability < current) {
                minimum = Some((index, probability));
            }
            if maximum.is_none_or(|(_, current)| probability > current) {
                maximum = Some((index, probability));
            }
        }
        minimum.zip(maximum)
    }

    /// Lattice-wide Fréchet-admissible correlation interval.
    ///
    /// For Bernoulli marginals, the upper correlation bound decreases with
    /// the absolute distance between their logits, so a cross-extrema pair is
    /// binding. The lower bound is least negative at either the joint minima
    /// or the joint maxima. Checking all four combinations of the two
    /// marginal extrema is therefore exactly equivalent to the Cartesian
    /// node-pair scan, while reducing a `steps`-row scan from cubic to
    /// quadratic work.
    ///
    /// Returns the intersection over those binding pairs together with one
    /// pair (if any) at which `probe` falls outside the admissible interval.
    #[allow(clippy::type_complexity)]
    pub(super) fn scan_correlation_feasibility(
        &self,
        dt: f64,
        probe: Option<f64>,
    ) -> (f64, f64, Option<(usize, usize, usize, f64, f64, f64, f64)>) {
        let mut lattice_lo = -1.0_f64;
        let mut lattice_hi = 1.0_f64;
        let mut worst = None;

        for step in 0..self.config.steps {
            let Some((rate_min, rate_max)) = Self::marginal_probability_extrema(
                self.calibrated_rates[step],
                self.rate_ref,
                self.config.rate_mean_reversion,
                self.config.rate_vol,
                dt,
            ) else {
                continue;
            };
            let Some((hazard_min, hazard_max)) = Self::marginal_probability_extrema(
                self.calibrated_hazards[step],
                self.hazard_ref,
                self.config.hazard_mean_reversion,
                self.config.hazard_vol,
                dt,
            ) else {
                continue;
            };

            for (i, p_r) in [rate_min, rate_max] {
                for (j, p_h) in [hazard_min, hazard_max] {
                    let Some((node_lo, node_hi)) = Self::node_correlation_range(p_r, p_h) else {
                        continue;
                    };
                    lattice_lo = lattice_lo.max(node_lo);
                    lattice_hi = lattice_hi.min(node_hi);
                    if probe.is_some_and(|rho| rho < node_lo || rho > node_hi) {
                        worst.get_or_insert((step, i, j, p_r, p_h, node_lo, node_hi));
                    }
                }
            }
        }
        (lattice_lo, lattice_hi, worst)
    }

    /// Fréchet-admissible correlation interval for two Bernoulli marginals.
    ///
    /// With `±1` coding the joint law is pinned by the single joint-up
    /// probability `a = P(up, up)`, which must satisfy
    /// `max(0, p_r + p_h − 1) ≤ a ≤ min(p_r, p_h)`, and the realized
    /// correlation is `ρ = (a − p_r·p_h) / √(var_r·var_h)`. Mapping the bounds
    /// on `a` through that relation gives the attainable `ρ` interval.
    ///
    /// Returns `None` when either marginal is degenerate (`p = 0` or `1`):
    /// that factor does not move at the node, so no correlation is
    /// expressible and the joint is the independent product.
    #[inline]
    pub(super) fn node_correlation_range(p_r: f64, p_h: f64) -> Option<(f64, f64)> {
        let var_r = p_r * (1.0 - p_r);
        let var_h = p_h * (1.0 - p_h);
        let denom = (var_r * var_h).sqrt();
        if denom.is_nan() || denom <= 0.0 {
            return None;
        }
        let a_lo = (p_r + p_h - 1.0).max(0.0);
        let a_hi = p_r.min(p_h);
        Some(((a_lo - p_r * p_h) / denom, (a_hi - p_r * p_h) / denom))
    }

    /// Initial instantaneous factor implied by the first target interval:
    /// `−ln(target(Δt))/Δt`.
    pub(super) fn initial_instantaneous(target_dt: f64, dt: f64) -> f64 {
        -target_dt.ln() / dt
    }

    /// Precomputed probability slope `-kappa * sqrt(dt) / (2 * sigma)`.
    #[inline]
    pub(super) fn prob_scale(kappa: f64, sigma: f64, dt: f64) -> f64 {
        if kappa <= 0.0 || dt <= 0.0 {
            0.0
        } else {
            -kappa * dt.sqrt() / (2.0 * sigma.max(1e-12))
        }
    }

    /// Evaluate moment-matched up-probability using a precomputed [`Self::prob_scale`].
    #[inline]
    pub(super) fn up_prob_from_scale(x: f64, x_ref: f64, scale: f64) -> f64 {
        if scale == 0.0 {
            0.5
        } else {
            (0.5 + (x - x_ref) * scale).clamp(0.0, 1.0)
        }
    }

    /// Moment-matched up-probability for a mean-reverting factor on the additive
    /// normal lattice.
    ///
    /// For κ beyond [`KAPPA_MAX`] the variance degradation becomes material; use
    /// [`HullWhiteTree`] instead.
    ///
    /// [`HullWhiteTree`]: crate::trees::hull_white_tree::HullWhiteTree
    #[cfg(test)]
    #[inline]
    pub(super) fn mean_reverting_up_prob(
        x: f64,
        x_ref: f64,
        kappa: f64,
        sigma: f64,
        dt: f64,
    ) -> f64 {
        Self::up_prob_from_scale(x, x_ref, Self::prob_scale(kappa, sigma, dt))
    }

    /// Weighted sum `Σ_j q[j] * exp(-max_or_raw(row_j + shift) * dt)` using
    /// 16-node re-anchored geometric `exp` recurrence.
    #[inline]
    fn geometric_weighted_df_sum(
        state_prices: &[f64],
        row: FactorRow,
        theta: f64,
        dt: f64,
        step_df: f64,
        floor_at_zero: bool,
    ) -> f64 {
        const REANCHOR_STRIDE: usize = 16;
        let use_geom = row.shift * dt <= 1.0 && step_df.is_finite() && step_df > 0.0;
        let base_shifted = row.base + theta;

        if !floor_at_zero {
            let mut sum = 0.0;
            if use_geom {
                let mut df = 0.0;
                for (j, &q) in state_prices.iter().enumerate() {
                    if j.is_multiple_of(REANCHOR_STRIDE) {
                        df = (-(base_shifted + j as f64 * row.shift) * dt).exp();
                    } else {
                        df *= step_df;
                    }
                    sum += q * df;
                }
            } else {
                for (j, &q) in state_prices.iter().enumerate() {
                    sum += q * (-(base_shifted + j as f64 * row.shift) * dt).exp();
                }
            }
            return sum;
        }

        // Floored at zero: since `row.shift >= 0`, nodes with `base_shifted + j * shift <= 0`
        // form a contiguous prefix whose effective hazard is 0 (exp(0) == 1).
        let mut sum = 0.0;
        let mut pos_count = 0_usize;
        let mut df = 0.0;
        for (j, &q) in state_prices.iter().enumerate() {
            let val = base_shifted + j as f64 * row.shift;
            if val <= 0.0 {
                sum += q;
            } else if use_geom {
                if pos_count.is_multiple_of(REANCHOR_STRIDE) {
                    df = (-val * dt).exp();
                } else {
                    df *= step_df;
                }
                pos_count += 1;
                sum += q * df;
            } else {
                sum += q * (-val * dt).exp();
            }
        }
        sum
    }

    /// Ho-Lee style calibration for a single factor.
    pub(super) fn calibrate_factor_ho_lee(
        &self,
        grid: FactorGrid,
        targets: &[f64],
        up_prob_fn: impl Fn(f64) -> f64,
    ) -> Result<(Vec<FactorRow>, HazardFloorSaturation)> {
        const REANCHOR_STRIDE: usize = 16;
        let FactorGrid {
            steps,
            dt,
            sigma,
            floor_at_zero,
        } = grid;
        let mut rates = Vec::with_capacity(steps + 1);
        let sqrt_dt = dt.sqrt();
        let one_move = sigma * sqrt_dt;
        let node_shift = 2.0 * one_move;
        let step_df = (-node_shift * dt).exp();
        let use_geom = node_shift * dt <= 1.0 && step_df.is_finite() && step_df > 0.0;

        // Initial rate: r0 = -ln(target(dt)) / dt.
        let r0 = Self::initial_instantaneous(targets[1], dt);
        let initial = if floor_at_zero {
            Self::effective_hazard(r0)
        } else {
            r0
        };
        rates.push(FactorRow {
            base: initial,
            shift: node_shift,
            nodes: 1,
        });

        let mut curr_q = vec![0.0_f64; steps + 1];
        let mut next_q = vec![0.0_f64; steps + 1];
        curr_q[0] = 1.0;
        let mut saturation = HazardFloorSaturation::default();

        for step in 0..steps {
            let next_nodes = step + 2;
            next_q[..next_nodes].fill(0.0);
            let current_row = rates[step];
            let next_rates_base = FactorRow {
                base: current_row.value_unchecked(0) - one_move,
                shift: node_shift,
                nodes: next_nodes,
            };

            let mut df_i = 0.0;
            let mut pos_count = 0_usize;
            for i in 0..current_row.nodes {
                let current_rate = current_row.value_unchecked(i);
                let q = curr_q[i];
                let df = if floor_at_zero && current_rate <= 0.0 {
                    1.0
                } else if use_geom {
                    if pos_count.is_multiple_of(REANCHOR_STRIDE) {
                        df_i = (-current_rate * dt).exp();
                    } else {
                        df_i *= step_df;
                    }
                    pos_count += 1;
                    df_i
                } else {
                    (-current_rate * dt).exp()
                };
                let p_up = up_prob_fn(current_rate);
                let q_df = q * df;
                next_q[i + 1] += q_df * p_up;
                next_q[i] += q_df * (1.0 - p_up);
            }

            let next_slice = &next_q[..next_nodes];
            let next_target_index = step + 2;
            let theta = if next_target_index <= steps {
                let p_target = targets[next_target_index];
                if !floor_at_zero {
                    let p_model_base = Self::geometric_weighted_df_sum(
                        next_slice,
                        next_rates_base,
                        0.0,
                        dt,
                        step_df,
                        false,
                    );
                    if p_model_base > 0.0 && p_target > 0.0 {
                        -(p_target / p_model_base).ln() / dt
                    } else {
                        0.0
                    }
                } else {
                    Self::solve_floored_theta(
                        next_slice,
                        next_rates_base,
                        dt,
                        p_target,
                        step + 1,
                        &mut saturation,
                    )
                }
            } else {
                0.0
            };

            let next_rates = FactorRow {
                base: next_rates_base.base + theta,
                ..next_rates_base
            };
            if floor_at_zero {
                Self::record_floor_saturation(next_rates, next_slice, step + 1, &mut saturation);
            }
            rates.push(next_rates);
            std::mem::swap(&mut curr_q, &mut next_q);
        }

        Ok((rates, saturation))
    }

    /// Solve the per-step hazard shift `θ` against the target survival
    /// probability under the non-negative transform.
    pub(super) fn solve_floored_theta(
        state_prices: &[f64],
        base: FactorRow,
        dt: f64,
        target: f64,
        step: usize,
        saturation: &mut HazardFloorSaturation,
    ) -> f64 {
        let total_mass: f64 = state_prices.iter().sum();
        if target.is_nan() || target <= 0.0 || total_mass <= 0.0 {
            return 0.0;
        }

        let max_base = base.value_unchecked(base.nodes - 1);
        let theta_all_floored = -max_base;
        if target >= total_mass {
            saturation.unreachable_steps += 1;
            saturation.worst_step = step;
            saturation.max_mass_at_floor = 1.0_f64.max(saturation.max_mass_at_floor);
            return theta_all_floored;
        }

        let step_df = (-base.shift * dt).exp();

        // Fast path: check closed-form unfloored Ho-Lee theta. When the lowest
        // node remains non-negative, the zero floor is inactive everywhere and
        // the closed-form solution is exact (zero Brent iterations).
        let p_model_base =
            Self::geometric_weighted_df_sum(state_prices, base, 0.0, dt, step_df, false);
        let theta_unfloored = if p_model_base.is_finite() && p_model_base > 0.0 {
            let candidate = -(target / p_model_base).ln() / dt;
            if candidate.is_finite() {
                if base.base + candidate >= 0.0 {
                    return candidate;
                }
                Some(candidate)
            } else {
                None
            }
        } else {
            None
        };

        let survival_at = |theta: f64| -> f64 {
            Self::geometric_weighted_df_sum(state_prices, base, theta, dt, step_df, true)
        };

        // Flooring raises node hazards and lowers survival, so `theta_unfloored`
        // is already an upper bound (survival <= target) when above `lo`.
        let lo = theta_all_floored;
        let mut hi = theta_unfloored
            .filter(|&c| c > lo)
            .unwrap_or_else(|| theta_all_floored.max(0.0) + 1.0);
        let mut guard = 0;
        while survival_at(hi) > target && guard < 200 {
            hi = lo + (hi - lo).max(1.0) * 2.0;
            guard += 1;
        }
        BrentSolver::new(1e-12, 100)
            .and_then(|solver| {
                solver.solve_in_bracket(|theta| Ok(survival_at(theta) - target), lo, hi)
            })
            .unwrap_or(0.5 * (lo + hi))
    }

    /// Record how much state-price mass sits on the zero hazard floor at a
    /// calibrated step.
    pub(super) fn record_floor_saturation(
        rates: FactorRow,
        state_prices: &[f64],
        step: usize,
        saturation: &mut HazardFloorSaturation,
    ) {
        let total: f64 = state_prices.iter().sum();
        if total <= 0.0 {
            return;
        }
        let floored: f64 = rates
            .values()
            .zip(state_prices.iter())
            .filter(|(rate, _)| *rate <= 0.0)
            .map(|(_, q)| *q)
            .sum();
        let share = (floored / total).clamp(0.0, 1.0);
        if share > saturation.max_mass_at_floor {
            saturation.max_mass_at_floor = share;
            saturation.worst_step = step;
        }
    }
}
