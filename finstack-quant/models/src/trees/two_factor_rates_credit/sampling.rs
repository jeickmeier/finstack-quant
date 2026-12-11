//! Transition probabilities, path sampling and conditional discount factors.

use super::tree::{NodeTerms, held_node_terms, usual_band};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::{Error, Result};

use super::*;

impl RatesCreditTree {
    /// Joint movement probabilities from a calibrated node.
    ///
    /// # Arguments
    ///
    /// * `step` - interval start step in `0..config.steps`
    /// * `rate_node` - rate-factor node index in `0..=step`
    /// * `hazard_node` - hazard-factor node index in `0..=step`
    ///
    /// # Errors
    ///
    /// Returns an error when the tree is uncalibrated or any index is outside
    /// the calibrated lattice.
    #[cfg(test)]
    pub(crate) fn transition_probabilities(
        &self,
        step: usize,
        rate_node: usize,
        hazard_node: usize,
    ) -> Result<RatesCreditTransition> {
        if step >= self.config.steps || rate_node > step || hazard_node > step {
            return Err(Error::Validation(format!(
                "rates-credit transition requires step < {} and node indices <= step; \
                 got step={step}, rate_node={rate_node}, hazard_node={hazard_node}",
                self.config.steps
            )));
        }
        let dt = self.calibrated_dt()?;
        let rate = self.rate_at_node(step, rate_node)?;
        let hazard = self.hazard_at_node(step, hazard_node)?;
        let p_rate_up = Self::mean_reverting_up_prob(
            rate,
            self.rate_ref,
            self.config.rate_mean_reversion,
            self.config.rate_vol,
            dt,
        );
        let p_hazard_up = Self::mean_reverting_up_prob(
            hazard,
            self.hazard_ref,
            self.config.hazard_mean_reversion,
            self.config.hazard_vol,
            dt,
        );
        let (up_up, up_down, down_up, down_down) = self.joint_probabilities(p_rate_up, p_hazard_up);
        Ok(RatesCreditTransition {
            up_up,
            up_down,
            down_up,
            down_down,
        })
    }

    /// Sample one deterministic joint factor path into caller-owned storage,
    /// drawing from a dedicated Philox substream.
    ///
    /// Reusing `output` avoids one allocation per path in streamed or blocked
    /// simulations. Existing contents are cleared before the new path is
    /// written.
    ///
    /// # Arguments
    ///
    /// * `seed` - root Philox seed shared by a reproducible simulation run
    /// * `path_index` - unique Philox substream identifier for this logical path
    /// * `antithetic` - when true, mirror every uniform from the same Philox
    ///   substream
    /// * `output` - reusable destination receiving `config.steps + 1` states
    ///
    /// # Errors
    ///
    /// Returns an error when the tree is uncalibrated.
    pub fn sample_path_into(
        &self,
        seed: u64,
        path_index: u64,
        antithetic: bool,
        output: &mut Vec<RatesCreditPathState>,
    ) -> Result<()> {
        self.sample_path_segment_into(
            seed,
            path_index,
            antithetic,
            RatesCreditPathCheckpoint {
                step: 0,
                rate_node: 0,
                hazard_node: 0,
            },
            self.config.steps,
            output,
        )
    }

    /// Resume a deterministic sampled factor path over one inclusive step range.
    ///
    /// The returned states are bit-for-bit identical to elements
    /// `checkpoint.step..=end_step` of the path written by
    /// [`Self::sample_path_into`] for the same `(seed, path_index, antithetic)`.
    /// This supports bounded-memory consumers that checkpoint product state at
    /// time-block boundaries and must not replay the full factor-path prefix.
    ///
    /// # Arguments
    ///
    /// * `seed` - Root Philox seed used for the original path.
    /// * `path_index` - Philox substream identifier used for the original path.
    /// * `antithetic` - Whether each uniform draw is mirrored as `1 - u`.
    /// * `checkpoint` - Factor node indices and first lattice step of the segment.
    /// * `end_step` - Last lattice step to return, inclusive.
    /// * `output` - Reusable destination cleared before the segment is written.
    ///
    /// # Errors
    ///
    /// Returns an error if the tree is uncalibrated, the checkpoint is outside
    /// the calibrated lattice, or `end_step` precedes the checkpoint or exceeds
    /// the calibrated horizon.
    pub fn sample_path_segment_into(
        &self,
        seed: u64,
        path_index: u64,
        antithetic: bool,
        checkpoint: RatesCreditPathCheckpoint,
        end_step: usize,
        output: &mut Vec<RatesCreditPathState>,
    ) -> Result<()> {
        if checkpoint.step > end_step
            || end_step > self.config.steps
            || checkpoint.rate_node > checkpoint.step
            || checkpoint.hazard_node > checkpoint.step
        {
            return Err(Error::Validation(format!(
                "rates-credit path segment requires checkpoint nodes <= step and {} <= end_step <= {}; got checkpoint=({}, {}, {}), end_step={end_step}",
                checkpoint.step,
                self.config.steps,
                checkpoint.step,
                checkpoint.rate_node,
                checkpoint.hazard_node
            )));
        }
        let dt = self.calibrated_dt()?;
        let times = self.time_grid()?;
        let draw_offset = u64::try_from(checkpoint.step).map_err(|_| {
            Error::Validation("rates-credit path checkpoint step exceeds Philox range".to_string())
        })?;
        let mut rng = PhiloxRng::with_stream_u01_offset(seed, path_index, draw_offset);
        let mut uniforms = [0.0_f64; 64];
        let mut rate_node = checkpoint.rate_node;
        let mut hazard_node = checkpoint.hazard_node;
        let rho = self.config.correlation;
        let rate_zero_vol = self.config.rate_vol == 0.0;
        let hazard_zero_vol = self.config.hazard_vol == 0.0;

        output.clear();
        output.reserve(end_step - checkpoint.step + 1);

        let mut step = checkpoint.step;
        while step < end_step {
            let batch = (end_step - step).min(uniforms.len());
            let u_slice = &mut uniforms[..batch];
            rng.fill_u01(u_slice);

            for &u01 in u_slice.iter() {
                let time = times[step];
                let r_lookup = if rate_zero_vol { 0 } else { rate_node };
                let h_lookup = if hazard_zero_vol { 0 } else { hazard_node };
                let rate = match self.rate_terms.get(step, r_lookup) {
                    Some(t) => t,
                    None => self.rate_node_terms(
                        step,
                        self.calibrated_rates[step].value_unchecked(rate_node),
                        dt,
                    ),
                };
                let hazard = match self.hazard_terms.get(step, h_lookup) {
                    Some(t) => t,
                    None => self.hazard_node_terms(
                        step,
                        self.calibrated_hazards[step].value_unchecked(hazard_node),
                        dt,
                    ),
                };
                output.push(RatesCreditPathState {
                    step,
                    time,
                    rate_node,
                    hazard_node,
                    short_rate: rate.level,
                    hazard_rate: hazard.level,
                    discount_to_next: rate.decay_to_next,
                    survival_to_next: hazard.decay_to_next,
                    default_to_next: hazard.complement_to_next,
                });

                let draw = if antithetic { 1.0 - u01 } else { u01 };
                let p_r = rate.up_prob;
                let p_h = hazard.up_prob;
                let a_target = if rho == 0.0 {
                    p_r * p_h
                } else {
                    p_r * p_h + rho * (rate.sqrt_var * hazard.sqrt_var)
                };
                let a_hi = p_r.min(p_h);
                let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
                let up_up = a_target.clamp(a_lo, a_hi);
                let (rate_up, hazard_up) = Self::sampled_moves(
                    RatesCreditTransition {
                        up_up,
                        up_down: p_r - up_up,
                        down_up: p_h - up_up,
                        down_down: 1.0 - p_r - p_h + up_up,
                    },
                    draw,
                );
                rate_node += usize::from(rate_up);
                hazard_node += usize::from(hazard_up);
                step += 1;
            }
        }

        // Terminal step `end_step` (no RNG draw or transition needed).
        let rate = self.cached_rate_terms(end_step, rate_node, dt);
        let hazard = self.cached_hazard_terms(end_step, hazard_node, dt);
        output.push(RatesCreditPathState {
            step: end_step,
            time: times[end_step],
            rate_node,
            hazard_node,
            short_rate: rate.level,
            hazard_rate: hazard.level,
            discount_to_next: rate.decay_to_next,
            survival_to_next: hazard.decay_to_next,
            default_to_next: hazard.complement_to_next,
        });
        Ok(())
    }

    /// One lattice state, with the interval weights a sampled path would carry.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based lattice step, up to and including `config.steps`.
    /// * `rate_node` - Rate-factor node index in `0..=step`.
    /// * `hazard_node` - Hazard-factor node index in `0..=step`.
    ///
    /// # Errors
    ///
    /// Returns an error when the tree is uncalibrated or an index is outside
    /// the calibrated lattice.
    pub fn state_at(
        &self,
        step: usize,
        rate_node: usize,
        hazard_node: usize,
    ) -> Result<RatesCreditPathState> {
        let dt = self.calibrated_dt()?;
        let time = self.time_grid()?[step.min(self.config.steps)];
        let raw_rate = self.rate_at_node(step, rate_node)?;
        let raw_hazard = self.hazard_at_node(step, hazard_node)?;
        let rate = self.rate_node_terms(step, raw_rate, dt);
        let hazard = self.hazard_node_terms(step, raw_hazard, dt);
        Ok(RatesCreditPathState {
            step,
            time,
            rate_node,
            hazard_node,
            short_rate: rate.level,
            hazard_rate: hazard.level,
            discount_to_next: rate.decay_to_next,
            survival_to_next: hazard.decay_to_next,
            default_to_next: hazard.complement_to_next,
        })
    }

    /// Rate nodes of row `step` that sampled paths usually visit.
    ///
    /// A consumer that derives an expensive per-node quantity can tabulate it
    /// over this range, sized about `4√step` nodes, in a [`BandTable`] and
    /// compute the rare node outside it on demand. An uncalibrated tree
    /// returns an empty range.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based lattice step, up to and including `config.steps`.
    pub fn usual_rate_nodes(&self, step: usize) -> std::ops::Range<usize> {
        self.calibrated_rates
            .get(step)
            .map_or(0..0, |&row| usual_band(row, step))
    }

    /// One-step rate terms of a node at short rate `rate` on row `step`.
    pub(super) fn rate_node_terms(&self, step: usize, rate: f64, dt: f64) -> NodeTerms {
        let up_prob = Self::up_prob_from_scale(rate, self.rate_ref, self.rate_prob_scale);
        NodeTerms {
            level: rate,
            up_prob,
            sqrt_var: (up_prob * (1.0 - up_prob)).sqrt(),
            decay_to_next: if step < self.config.steps {
                (-rate * dt).exp()
            } else {
                1.0
            },
            complement_to_next: 0.0,
        }
    }

    /// One-step hazard terms of a node at raw hazard `hazard` on row `step`.
    ///
    /// The up-probability reads the raw factor; survival and default read the
    /// floored hazard.
    pub(super) fn hazard_node_terms(&self, step: usize, hazard: f64, dt: f64) -> NodeTerms {
        let effective = Self::effective_hazard(hazard);
        let exponent = -effective * dt;
        let (decay_to_next, complement_to_next) = if step < self.config.steps {
            (exponent.exp(), -exponent.exp_m1())
        } else {
            (1.0, 0.0)
        };
        let up_prob = Self::up_prob_from_scale(hazard, self.hazard_ref, self.hazard_prob_scale);
        NodeTerms {
            level: effective,
            up_prob,
            sqrt_var: (up_prob * (1.0 - up_prob)).sqrt(),
            decay_to_next,
            complement_to_next,
        }
    }

    #[inline]
    fn cached_rate_terms(&self, step: usize, node: usize, dt: f64) -> NodeTerms {
        let row = self.calibrated_rates[step];
        held_node_terms(&self.rate_terms, row, step, node)
            .unwrap_or_else(|| self.rate_node_terms(step, row.value_unchecked(node), dt))
    }

    #[inline]
    fn cached_hazard_terms(&self, step: usize, node: usize, dt: f64) -> NodeTerms {
        let row = self.calibrated_hazards[step];
        held_node_terms(&self.hazard_terms, row, step, node)
            .unwrap_or_else(|| self.hazard_node_terms(step, row.value_unchecked(node), dt))
    }

    #[inline]
    pub(super) fn sampled_moves(probabilities: RatesCreditTransition, draw: f64) -> (bool, bool) {
        let up_up_cutoff = probabilities.up_up;
        let up_down_cutoff = up_up_cutoff + probabilities.up_down;
        let down_up_cutoff = up_down_cutoff + probabilities.down_up;
        let rate_up = draw < up_down_cutoff;
        let hazard_cutoff = if rate_up {
            up_up_cutoff
        } else {
            down_up_cutoff
        };
        let hazard_up = draw < hazard_cutoff;
        (rate_up, hazard_up)
    }

    /// Couple the two marginal up-probabilities into joint cell probabilities.
    ///
    /// The joint law of two Bernoullis has exactly one degree of freedom once
    /// the marginals are fixed, so it is built from the single joint-up
    /// probability
    ///
    /// ```text
    /// a = P(up, up) = p_r·p_h + ρ·√(var_r·var_h)
    /// ```
    ///
    /// and the remaining three cells follow by **subtraction**:
    ///
    /// ```text
    /// p_ud = p_r − a,  p_du = p_h − a,  p_dd = 1 − p_r − p_h + a
    /// ```
    ///
    /// Deriving them this way makes both marginals exact by construction —
    /// `p_uu + p_ud = p_r` and `p_uu + p_du = p_h` hold identically — which is
    /// what keeps the forward Arrow-Debreu recursion and the backward
    /// induction exact duals, so the calibrated tree still reprices both input
    /// curves. The previous formulation clamped all four cells independently
    /// and renormalised, which silently perturbed the marginals (and hence the
    /// curve repricing) whenever a cell hit the clamp.
    ///
    /// `a` is confined to the Fréchet interval
    /// `[max(0, p_r + p_h − 1), min(p_r, p_h)]` purely as a numerical guard:
    /// [`Self::validate_correlation_feasibility`] has already proved at
    /// calibration time that the configured `ρ` is attainable at every node,
    /// so in a calibrated tree the clamp only absorbs rounding, and a target
    /// further outside is asserted against in debug builds.
    ///
    /// Rounding can invert the interval. With a marginal saturated at exactly
    /// 1 the two bounds are the same number in exact arithmetic, but
    /// `1 + p − 1` can round one ulp above `p`. The upper bound wins, since it
    /// keeps `p_ud` and `p_du` non-negative.
    #[cfg(test)]
    #[inline]
    pub(super) fn joint_probabilities(&self, p_r: f64, p_h: f64) -> (f64, f64, f64, f64) {
        let a_target = if self.config.correlation == 0.0 {
            p_r * p_h
        } else {
            let var_r = p_r * (1.0 - p_r);
            let var_h = p_h * (1.0 - p_h);
            p_r * p_h + self.config.correlation * (var_r * var_h).sqrt()
        };

        let a_hi = p_r.min(p_h);
        let a_lo = (p_r + p_h - 1.0).max(0.0).min(a_hi);
        debug_assert!(
            a_target >= a_lo - 1e-9 && a_target <= a_hi + 1e-9,
            "calibration must have rejected an infeasible correlation before \
             pricing: p_r={p_r}, p_h={p_h}, a={a_target}, bounds=[{a_lo}, {a_hi}]"
        );
        let a = a_target.clamp(a_lo, a_hi);

        // Marginals are exact by construction.
        (a, p_r - a, p_h - a, 1.0 - p_r - p_h + a)
    }

    /// Tree-conditional risk-free discount factors `P(t_n → t_m | rate node)`.
    ///
    /// For each rate node `i` at `reset_step`, returns the conditional
    /// zero-coupon price to `payment_step` implied by backward induction on
    /// the **rate-marginal** lattice using the **raw calibrated rates** —
    /// no OAS shift, no survival, no positive floor. The rate marginal is
    /// Markov on its own binomial lattice because the joint transition
    /// probabilities are built from the marginals by Fréchet coupling
    /// (`p_uu + p_ud = p_r` identically), so conditioning on the rate node
    /// alone is exact.
    ///
    /// This is the **forward-derivation operator** for node-dependent
    /// floating coupons: the simply-compounded node forward over the
    /// schedule accrual fraction τ is `(1/P − 1)/τ`. It is deliberately a
    /// *different* operator from the pricing-measure folding in
    /// [`Self::price_with_node_coupons`] (which applies OAS, survival, and
    /// the correlated joint transitions): node forwards are a property of
    /// the calibrated risk-free lattice and must not move with the OAS.
    ///
    /// # Arguments
    ///
    /// * `reset_step` - slice at which the forward is observed
    /// * `payment_step` - slice at which the notional would be repaid
    ///
    /// # Returns
    ///
    /// `P[i]` for `i in 0..=reset_step`, each in `(0, ∞)`; higher rate
    /// nodes produce smaller discount factors.
    ///
    /// # Errors
    ///
    /// Returns an error when the tree is uncalibrated or the steps are not
    /// strictly ordered within the lattice.
    pub fn conditional_discount_factors(
        &self,
        reset_step: usize,
        payment_step: usize,
    ) -> Result<Vec<f64>> {
        let steps = self.config.steps;
        let dt = self.calibrated_dt()?;
        if reset_step >= payment_step || payment_step > steps {
            return Err(Error::Validation(format!(
                "conditional discounting requires reset_step < payment_step <= steps, \
                 got reset_step={reset_step}, payment_step={payment_step}, steps={steps}"
            )));
        }
        // Backward induction on the rate marginal: value 1 at payment_step,
        // discount with the raw calibrated node rate, transition with the
        // same mean-reversion-aware probability pricing uses.
        let mut values = vec![1.0; payment_step + 1];
        let mut next = vec![0.0; payment_step + 1];
        let rate_scale = self.rate_prob_scale;
        for k in (reset_step..payment_step).rev() {
            let row = self.calibrated_rates[k];
            for (i, slot) in next[..=k].iter_mut().enumerate() {
                let r = row.value_unchecked(i);
                let p_up = Self::up_prob_from_scale(r, self.rate_ref, rate_scale);
                let df = (-r * dt).exp();
                *slot = df * (p_up * values[i + 1] + (1.0 - p_up) * values[i]);
            }
            std::mem::swap(&mut values, &mut next);
        }
        values.truncate(reset_step + 1);
        Ok(values)
    }
}
