use finstack_quant_core::math::Compounding;
use finstack_quant_core::{Error, Result};

use crate::trees::tree_framework::{
    LevelResolveScratch, NodeClaim, NodeState, TreeValuator, resolve_level_with_scratch, tree_df,
    tree_to_continuous,
};

use super::black_karasinski::{BkTrinomialLattice, transition_index, transition_offsets};
use super::{ShortRateModel, ShortRateTree};

impl ShortRateTree {
    /// Backward induction over the Black-Karasinski trinomial lattice.
    fn price_bk_trinomial<V: TreeValuator>(
        &self,
        lattice: &BkTrinomialLattice,
        oas_bp: f64,
        oas_compounding: Compounding,
        valuator: &V,
    ) -> Result<f64> {
        let steps = self.config.steps;
        let dt = self.time_steps[1] - self.time_steps[0];
        let comp = self.config.compounding;
        let oas = oas_bp / 10_000.0;
        let j_max = lattice.j_max;
        let is_cont_oas = oas_compounding == Compounding::Continuous;
        let is_cont_comp = comp == Compounding::Continuous;
        let cont_oas_df = if is_cont_oas { (-oas * dt).exp() } else { 1.0 };

        let mut values: Vec<f64> = Vec::with_capacity(self.rates[steps].len());
        for &r in &self.rates[steps] {
            let node_oas_bp = if is_cont_oas {
                oas_bp
            } else {
                let shift = oas_compounding
                    .continuous_spread_shift(tree_to_continuous(comp, r, dt), oas)?;
                shift * 10_000.0
            };
            let state = NodeState {
                step: steps,
                oas_bp: node_oas_bp,
                interest_rate: Some(r),
                ..NodeState::default()
            };
            values.push(valuator.value_at_maturity(&state)?);
        }

        let max_width = 2 * steps.min(j_max) + 1;
        let mut scratch: Vec<f64> = Vec::with_capacity(max_width);
        let mut claims: Vec<NodeClaim> = Vec::with_capacity(max_width);
        let mut resolve_scratch = LevelResolveScratch::default();

        for step in (0..steps).rev() {
            let curr_j_max = step.min(j_max);
            let next_j_max = (step + 1).min(j_max);
            let num_nodes = 2 * curr_j_max + 1;
            let boundary_j_max = if curr_j_max == next_j_max {
                curr_j_max
            } else {
                usize::MAX
            };
            let step_rates = &self.rates[step];

            claims.clear();
            for (j, &r) in step_rates.iter().enumerate().take(num_nodes) {
                let j_signed = j as i32 - curr_j_max as i32;
                let node_probs = lattice.probs_at(j_signed);

                let expected_value = if boundary_j_max == usize::MAX
                    || (j_signed.unsigned_abs() as usize) < boundary_j_max
                {
                    let (p_up, p_mid, p_down) = node_probs;
                    let center = (j_signed + next_j_max as i32) as usize;
                    p_up * values[center + 1] + p_mid * values[center] + p_down * values[center - 1]
                } else {
                    let mut ev = 0.0;
                    for (offset, probability) in
                        transition_offsets(j_signed, boundary_j_max, node_probs)
                    {
                        if let Some(idx) = transition_index(j_signed, offset, next_j_max)
                            && idx < values.len()
                        {
                            ev += probability * values[idx];
                        }
                    }
                    ev
                };

                let (continuation, node_oas_bp) = if is_cont_oas {
                    let df = if is_cont_comp && dt > 0.0 && r.is_finite() {
                        (-r * dt).exp()
                    } else {
                        tree_df(comp, r, dt)
                    };
                    (expected_value * df * cont_oas_df, oas_bp)
                } else {
                    let oas_shift = oas_compounding
                        .continuous_spread_shift(tree_to_continuous(comp, r, dt), oas)?;
                    (
                        expected_value * tree_df(comp, r, dt) * (-oas_shift * dt).exp(),
                        oas_shift * 10_000.0,
                    )
                };
                let state = NodeState {
                    step,
                    oas_bp: node_oas_bp,
                    interest_rate: Some(r),
                    ..NodeState::default()
                };
                claims.push(valuator.claim_at_node(&state, continuation, dt)?);
            }
            scratch.resize(num_nodes, 0.0);
            resolve_level_with_scratch(&claims, &mut scratch[..num_nodes], &mut resolve_scratch);
            std::mem::swap(&mut values, &mut scratch);
        }

        values.first().copied().ok_or_else(|| {
            Error::Internal("Black-Karasinski backward induction produced no root value".into())
        })
    }

    /// Direct backward induction over the Ho-Lee or Black-Derman-Toy binomial
    /// lattice with zero intermediate `Vec<Vec<f64>>` allocations.
    fn price_binomial<V: TreeValuator>(
        &self,
        oas_bp: f64,
        oas_compounding: Compounding,
        valuator: &V,
    ) -> Result<f64> {
        let steps = self.config.steps;
        let dt = self.time_steps[1] - self.time_steps[0];
        let comp = self.config.compounding;
        let oas = oas_bp / 10_000.0;
        let is_cont_oas = oas_compounding == Compounding::Continuous;
        let is_cont_comp = comp == Compounding::Continuous;
        let is_zero_oas = oas == 0.0;

        let mut values = Vec::with_capacity(steps + 1);
        for &r in &self.rates[steps] {
            let node_oas_bp = if is_cont_oas {
                oas_bp
            } else {
                let shift = oas_compounding
                    .continuous_spread_shift(tree_to_continuous(comp, r, dt), oas)?;
                shift * 10_000.0
            };
            let state = NodeState {
                step: steps,
                oas_bp: node_oas_bp,
                interest_rate: Some(r),
                ..NodeState::default()
            };
            values.push(valuator.value_at_maturity(&state)?);
        }

        let mut claims = Vec::with_capacity(steps + 1);
        let mut resolve_scratch = LevelResolveScratch::default();

        for step in (0..steps).rev() {
            let step_rates = &self.rates[step];
            claims.clear();
            for (i, &r) in step_rates.iter().enumerate() {
                let (df, node_oas_bp) = if is_cont_oas && is_zero_oas {
                    (tree_df(comp, r, dt), oas_bp)
                } else if is_cont_oas && is_cont_comp {
                    // Exact match to `tree_to_continuous` + `exp(-(c + oas)*dt)`:
                    // when `r` is finite, `tree_df(Continuous, r, dt) = exp(-r*dt)`,
                    // and `tree_to_continuous` computes `-ln(df)/dt`.
                    let continuous = tree_to_continuous(comp, r, dt);
                    ((-(continuous + oas) * dt).exp(), oas_bp)
                } else {
                    let continuous = tree_to_continuous(comp, r, dt);
                    let oas_shift = oas_compounding.continuous_spread_shift(continuous, oas)?;
                    let nb = if is_cont_oas {
                        oas_bp
                    } else {
                        oas_shift * 10_000.0
                    };
                    ((-(continuous + oas_shift) * dt).exp(), nb)
                };
                let continuation = df * (0.5 * values[i + 1] + 0.5 * values[i]);
                let state = NodeState {
                    step,
                    oas_bp: node_oas_bp,
                    interest_rate: Some(r),
                    ..NodeState::default()
                };
                claims.push(valuator.claim_at_node(&state, continuation, dt)?);
            }
            values.pop();
            resolve_level_with_scratch(&claims, &mut values, &mut resolve_scratch);
        }

        Ok(values[0])
    }
}

impl ShortRateTree {
    /// Price an instrument by backward induction with an option-adjusted
    /// spread quoted on `oas_compounding`.
    ///
    /// The spread is added to each node's short rate restated on
    /// `oas_compounding` (see [`Compounding::continuous_spread_shift`]), so
    /// a semiannual bond-equivalent OAS discounts each node at
    /// `1 + (z + oas) / 2` per half year. The valuator receives the node's
    /// continuous shift as [`NodeState::oas_bp`].
    ///
    /// # Arguments
    ///
    /// * `oas_bp` - Option-adjusted spread in basis points on
    ///   `oas_compounding`. Zero prices on the calibrated curve.
    /// * `oas_compounding` - Compounding basis of `oas_bp`;
    ///   [`Compounding::Continuous`] applies a continuous annual spread.
    /// * `valuator` - Instrument payoff and exercise logic applied at each
    ///   node.
    ///
    /// # Errors
    ///
    /// Returns an error when the tree has not been calibrated, its stored
    /// lattice is inconsistent with its configuration, or the valuator fails.
    #[must_use = "pricing result should not be discarded"]
    pub fn price<V: TreeValuator>(
        &self,
        oas_bp: f64,
        oas_compounding: Compounding,
        valuator: &V,
    ) -> Result<f64> {
        if self.rates.is_empty() {
            tracing::debug!("ShortRateTree::price called before calibration (rates is empty)");
            return Err(Error::Internal(
                "short-rate tree must be calibrated before pricing".into(),
            ));
        }
        self.validate_lattice_geometry()?;
        let time_to_maturity = self.time_steps.last().copied().ok_or_else(|| {
            Error::Internal("short-rate tree must be calibrated before pricing".into())
        })?;
        if self.config.steps == 0 || !time_to_maturity.is_finite() || time_to_maturity <= 0.0 {
            return Err(Error::Validation(format!(
                "short-rate tree pricing requires steps > 0 and finite positive time_to_maturity \
                 (got steps={}, time_to_maturity={time_to_maturity})",
                self.config.steps
            )));
        }

        if self.config.model == ShortRateModel::BlackKarasinski {
            let lattice = self.bk_trinomial.as_ref().ok_or_else(|| {
                Error::Internal("Black-Karasinski tree has no calibrated trinomial lattice".into())
            })?;
            return self.price_bk_trinomial(lattice, oas_bp, oas_compounding, valuator);
        }

        self.price_binomial(oas_bp, oas_compounding, valuator)
    }
}
