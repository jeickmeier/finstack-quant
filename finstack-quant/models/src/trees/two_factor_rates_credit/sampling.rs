//! Transition probabilities, path sampling and conditional discount factors.

use super::tree::{NodeTerms, usual_band};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::math::elementary::exp;
use finstack_quant_core::{Error, Result};

use super::*;
use finstack_quant_core::math::probability::CorrelatedBernoulli;

impl RatesCreditTree {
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
            self.root_checkpoint(seed, path_index, antithetic)?,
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
        self.calibrated_dt()?;
        if checkpoint.model != self.model_id
            || checkpoint.seed != seed
            || checkpoint.path != path_index
            || checkpoint.antithetic != antithetic
            || checkpoint.step > end_step
            || end_step > self.config.steps
            || checkpoint.rate_node >= self.rate_axis.width(checkpoint.step)
            || checkpoint.hazard_node >= self.hazard_axis.width(checkpoint.step)
        {
            return Err(Error::Validation(
                "invalid rates-credit path identity, checkpoint or end step".into(),
            ));
        }
        let offset = u64::try_from(checkpoint.step)
            .map_err(|_| Error::Validation("invalid Philox address".into()))?;
        let mut rng = PhiloxRng::with_stream_u01_offset(seed, path_index, offset);
        let mut position = checkpoint;
        let count = end_step - checkpoint.step + 1;
        output
            .try_reserve(count.saturating_sub(output.len()))
            .map_err(|_| Error::Validation("rates-credit path allocation failed".into()))?;
        output.clear();
        let result = (|| -> Result<()> {
            loop {
                let RatesCreditPathCheckpoint {
                    step,
                    rate_node,
                    hazard_node,
                    ..
                } = position;
                let mut state = self.state_at(step, rate_node, hazard_node)?;
                state.checkpoint = Some(position);
                output.push(state);
                if step == end_step {
                    break;
                }
                let u = rng.next_u01()?;
                let draw = if antithetic { 1.0 - u } else { u };
                let (r, h) = self.law(step, rate_node, hazard_node)?.sample(draw)?;
                position.step += 1;
                position.rate_node += usize::from(r);
                position.hazard_node += usize::from(h);
            }
            Ok(())
        })();
        if result.is_err() {
            output.clear()
        }
        result
    }

    /// Bind the root node to the current calibration and a Philox stream.
    ///
    /// # Arguments
    /// * `seed` - Effective 64-bit key.
    /// * `path_index` - Base path identifier shared by the two legs.
    /// * `antithetic` - Select the reflected midpoint grid.
    pub fn root_checkpoint(
        &self,
        seed: u64,
        path_index: u64,
        antithetic: bool,
    ) -> Result<RatesCreditPathCheckpoint> {
        self.calibrated_dt()?;
        Ok(RatesCreditPathCheckpoint {
            step: 0,
            rate_node: 0,
            hazard_node: 0,
            model: self.model_id,
            seed,
            path: path_index,
            antithetic,
        })
    }

    /// One lattice state, with the interval weights a sampled path would carry.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based lattice step, up to and including `config.steps`.
    /// * `rate_node` - Rate index in `0..=step`, zero for a deterministic rate.
    /// * `hazard_node` - Hazard index in `0..=step`, zero for a deterministic intensity.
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
        if step > self.config.steps
            || rate_node >= self.rate_axis.width(step)
            || hazard_node >= self.hazard_axis.width(step)
        {
            return Err(Error::Validation(
                "rates-credit factor state outside prepared grid".into(),
            ));
        }
        let interval = if step == self.config.steps {
            None
        } else {
            let rate = self.rate_terms.get(step, rate_node).unwrap_or_else(|| {
                self.rate_node_terms(
                    step,
                    rate_node,
                    self.calibrated_rates[step].value_unchecked(rate_node),
                    dt,
                )
            });
            let hazard = self.hazard_terms.get(step, hazard_node).unwrap_or_else(|| {
                self.hazard_node_terms(
                    step,
                    hazard_node,
                    self.calibrated_hazards[step].value_unchecked(hazard_node),
                    dt,
                )
            });
            Some(RatesCreditInterval {
                short_rate: rate.level,
                hazard_rate: hazard.level,
                discount_to_next: rate.decay_to_next,
                survival_to_next: hazard.decay_to_next,
                default_to_next: hazard.complement_to_next,
            })
        };
        Ok(RatesCreditPathState {
            step,
            time: self.calibration_times[step],
            rate_node,
            hazard_node,
            rate_factor: self.rate_axis.centered(step, rate_node),
            hazard_factor: self.hazard_axis.centered(step, hazard_node),
            interval,
            checkpoint: None,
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
    pub(super) fn rate_node_terms(
        &self,
        step: usize,
        node: usize,
        rate: f64,
        dt: f64,
    ) -> NodeTerms {
        let up_prob = self.rate_axis.up(step, node);
        NodeTerms {
            level: rate,
            up_prob,
            decay_to_next: exp(-rate * dt),
            complement_to_next: 0.0,
        }
    }

    /// One-step hazard terms of a node at raw hazard `hazard` on row `step`.
    ///
    /// The up-probability reads the raw factor; survival and default read the
    /// floored hazard.
    pub(super) fn hazard_node_terms(
        &self,
        step: usize,
        node: usize,
        hazard: f64,
        dt: f64,
    ) -> NodeTerms {
        let effective = Self::effective_hazard(hazard);
        let exponent = -effective * dt;
        let (decay_to_next, complement_to_next) = (exponent.exp(), -exponent.exp_m1());
        let up_prob = self.hazard_axis.up(step, node);
        NodeTerms {
            level: effective,
            up_prob,
            decay_to_next,
            complement_to_next,
        }
    }

    // Equal centered coordinates across rows have identical stochastic laws.
    // Cache only the central band, evaluating a tail node by the same constructor.
    pub(super) fn law(&self, step: usize, i: usize, j: usize) -> Result<CorrelatedBernoulli> {
        let key = |axis: super::tree::Axis, node: usize| {
            if axis.decrement == 0.0 || axis.shift == 0.0 {
                0
            } else {
                2 * node as isize - step as isize
            }
        };
        let (r, h) = (key(self.rate_axis, i), key(self.hazard_axis, j));
        let build = || {
            CorrelatedBernoulli::new(
                self.rate_axis.up(step, i),
                self.hazard_axis.up(step, j),
                self.config.correlation,
            )
            .map_err(|e| {
                Error::Validation(format!("rates-credit transition ({step},{i},{j}): {e}"))
            })
        };
        let radius = self.cache_radius as isize;
        if r.abs() > radius || h.abs() > radius {
            return build();
        }
        let index = ((r + radius) * (2 * radius + 1) + h + radius) as usize;
        let slot = &self.laws[index];
        if let Some(law) = slot.get() {
            return Ok(law.clone());
        }
        let law = build()?;
        Ok(slot.get_or_init(|| law).clone())
    }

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
    /// ordered within the lattice.
    pub fn conditional_discount_factors(
        &self,
        reset_step: usize,
        payment_step: usize,
    ) -> Result<Vec<f64>> {
        self.rate_claim(reset_step, payment_step, |_, _| {})
    }

    pub(super) fn rate_claim(
        &self,
        reset_step: usize,
        payment_step: usize,
        mut visit: impl FnMut(usize, &[f64]),
    ) -> Result<Vec<f64>> {
        let steps = self.config.steps;
        let dt = self.calibrated_dt()?;
        if reset_step > payment_step || payment_step > steps {
            return Err(Error::Validation(format!(
                "conditional discounting requires reset_step <= payment_step <= steps, \
                 got reset_step={reset_step}, payment_step={payment_step}, steps={steps}"
            )));
        }
        let mut values = vec![1.0; self.rate_axis.width(payment_step)];
        visit(payment_step, &values);
        let mut next = vec![0.0; values.len()];
        for k in (reset_step..payment_step).rev() {
            let row = self.calibrated_rates[k];
            for (i, slot) in next[..row.nodes].iter_mut().enumerate() {
                let r = row.value_unchecked(i);
                let p = self.rate_axis.up(k, i);
                let up = i + usize::from(row.shift != 0.0);
                *slot = super::super::tree_framework::discounted_expectation(
                    exp(-r * dt),
                    [(p, values[up]), (1.0 - p, values[i])],
                )?;
                if *slot <= 0.0 {
                    return Err(Error::Computation(
                        "non-positive conditional discount".into(),
                    ));
                }
            }
            std::mem::swap(&mut values, &mut next);
            visit(k, &values[..row.nodes]);
        }
        values.truncate(self.rate_axis.width(reset_step));
        Ok(values)
    }
}
