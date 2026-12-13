use finstack_quant_core::math::Compounding;
use finstack_quant_core::{Error, Result};

use crate::capture::{TreeNode, TreeRecorder};
use crate::trees::tree_framework::{
    LevelResolveScratch, NodeClaim, NodeState, TreeValuator, checked_node,
    resolve_level_with_scratch, tree_oas_rate,
};

use super::black_karasinski::{BkTrinomialLattice, transition_index, transition_offsets};
use super::{ShortRateModel, ShortRateTree};

/// Quote conversion for one run. The base rate may use simple compounding,
/// even though the spread must be continuous or periodic.
#[derive(Clone, Copy)]
struct NodeDiscount {
    base: Compounding,
    basis: Compounding,
    oas: f64,
    bp: f64,
    dt: f64,
}

impl NodeDiscount {
    fn shift(self, continuous: f64) -> Result<(f64, f64)> {
        if self.basis == Compounding::Continuous || self.oas == 0.0 {
            return Ok((self.oas, self.bp));
        }
        let shift = self.basis.continuous_spread_shift(continuous, self.oas)?;
        Ok((
            shift,
            finstack_quant_core::types::Rate::from_decimal(shift)?.as_bp()?,
        ))
    }

    fn discount(self, rate: f64) -> Result<(f64, f64)> {
        if self.oas == 0.0 {
            return Ok((self.base.df_from_rate(rate, self.dt)?, 0.0));
        }
        // The lattice is calibrated to node discount factors. Apply the
        // spread to the continuous yield implied by that same factor.
        let base_df = self.base.df_from_rate(rate, self.dt)?;
        let c = Compounding::Continuous.rate_from_df(base_df, self.dt)?;
        let (shift, bp) = self.shift(c)?;
        Ok((
            Compounding::Continuous.df_from_rate(c + shift, self.dt)?,
            bp,
        ))
    }
}

impl ShortRateTree {
    fn recorder(&self) -> Option<TreeRecorder> {
        let model = match self.config.model {
            ShortRateModel::HoLee => "ho_lee",
            ShortRateModel::BlackDermanToy => "black_derman_toy",
            ShortRateModel::BlackKarasinski => "black_karasinski",
        };
        TreeRecorder::new(model, self.config.steps, |s| self.rates[s].len())
    }

    fn capture_level(
        &self,
        rec: &mut TreeRecorder,
        step: usize,
        claims: &[NodeClaim],
        values: &[f64],
        discounts: &[f64],
    ) {
        for (index, (&claim, &value)) in claims.iter().zip(values).enumerate() {
            let mut node = TreeNode {
                step,
                index,
                time: self.time_steps[step],
                short_rate: Some(self.rates[step][index]),
                discount_factor: Some(discounts[index]),
                value: Some(value),
                ..TreeNode::default()
            };
            node.set_claim(claim);
            rec.node(node);
        }
    }

    fn terminal_values<V: TreeValuator>(
        &self,
        discount: NodeDiscount,
        valuator: &V,
        capture: Option<&mut TreeRecorder>,
    ) -> Result<Vec<f64>> {
        let step = self.config.steps;
        let mut retained = capture.filter(|rec| rec.includes(step));
        self.rates[step]
            .iter()
            .enumerate()
            .map(|(index, &rate)| {
                let state = NodeState {
                    step,
                    oas_bp: if discount.basis == Compounding::Continuous || discount.oas == 0.0 {
                        discount.bp
                    } else {
                        let c = discount.base.convert_rate(
                            rate,
                            discount.dt,
                            &Compounding::Continuous,
                        )?;
                        discount.shift(c)?.1
                    },
                    interest_rate: Some(rate),
                    ..NodeState::default()
                };
                let claim = valuator.claim_at_maturity(&state)?;
                let value = checked_node(claim.value())?;
                if let Some(rec) = retained.as_mut() {
                    let mut node = TreeNode {
                        step,
                        index,
                        time: self.time_steps[step],
                        short_rate: Some(rate),
                        value: Some(value),
                        ..TreeNode::default()
                    };
                    node.set_terminal_claim(claim);
                    rec.node(node);
                }
                Ok(value)
            })
            .collect()
    }

    /// Backward induction over the Black-Karasinski trinomial lattice.
    fn price_bk_trinomial<V: TreeValuator>(
        &self,
        lattice: &BkTrinomialLattice,
        discount: NodeDiscount,
        valuator: &V,
    ) -> Result<f64> {
        let steps = self.config.steps;
        let j_max = lattice.j_max;
        let dt = discount.dt;
        let mut capture = self.recorder();
        let mut values = self.terminal_values(discount, valuator, capture.as_mut())?;
        let mut discounts = Vec::new();
        let max_width = 2 * steps.min(j_max) + 1;
        let mut scratch: Vec<f64> = Vec::with_capacity(max_width);
        let mut claims: Vec<NodeClaim> = Vec::with_capacity(max_width);
        let mut resolve_scratch = LevelResolveScratch::default();

        let constant_shift_df = (discount.basis == Compounding::Continuous)
            .then(|| Compounding::Continuous.df_from_rate(discount.oas, dt))
            .transpose()?;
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

            let retain = capture.as_ref().is_some_and(|rec| rec.includes(step));
            discounts.clear();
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

                let df = discount.base.df_from_rate(r, dt)?;
                let (spread_df, node_oas_bp) = if let Some(spread_df) = constant_shift_df {
                    (spread_df, discount.bp)
                } else {
                    let c = Compounding::Continuous.rate_from_df(df, dt)?;
                    let (shift, bp) = discount.shift(c)?;
                    (Compounding::Continuous.df_from_rate(shift, dt)?, bp)
                };
                let continuation = checked_node(expected_value * df * spread_df)?;
                if retain {
                    discounts.push(df * spread_df);
                }
                let state = NodeState {
                    step,
                    oas_bp: node_oas_bp,
                    interest_rate: Some(r),
                    df: None,
                    hazard_rate: None,
                };
                claims.push(valuator.claim_at_node(&state, continuation, dt)?);
            }
            scratch.resize(num_nodes, 0.0);
            resolve_level_with_scratch(&claims, &mut scratch[..num_nodes], &mut resolve_scratch)?;
            if let Some(rec) = capture.as_mut().filter(|_| retain) {
                self.capture_level(rec, step, &claims, &scratch, &discounts);
                for parent in 0..num_nodes {
                    let j = parent as i32 - curr_j_max as i32;
                    for (offset, p) in transition_offsets(j, boundary_j_max, lattice.probs_at(j)) {
                        if let Some(child) = transition_index(j, offset, next_j_max) {
                            rec.edge(step, parent, child, p);
                        }
                    }
                }
            }
            std::mem::swap(&mut values, &mut scratch);
        }

        let root = values.first().copied().ok_or_else(|| {
            Error::Internal("Black-Karasinski backward induction produced no root value".into())
        })?;
        if let Some(mut rec) = capture {
            rec.set_root(root);
            rec.publish();
        }
        Ok(root)
    }

    /// Direct backward induction over the Ho-Lee or Black-Derman-Toy binomial
    /// lattice with zero intermediate `Vec<Vec<f64>>` allocations.
    fn price_binomial<V: TreeValuator>(&self, discount: NodeDiscount, valuator: &V) -> Result<f64> {
        let steps = self.config.steps;

        let dt = discount.dt;
        let mut capture = self.recorder();
        let mut values = self.terminal_values(discount, valuator, capture.as_mut())?;
        let mut discounts = Vec::new();
        let mut claims = Vec::with_capacity(steps + 1);
        let mut resolve_scratch = LevelResolveScratch::default();

        for step in (0..steps).rev() {
            let step_rates = &self.rates[step];
            let retain = capture.as_ref().is_some_and(|rec| rec.includes(step));
            discounts.clear();
            claims.clear();
            for (i, &r) in step_rates.iter().enumerate() {
                let (df, node_oas_bp) = discount.discount(r)?;
                if retain {
                    discounts.push(df);
                }
                let continuation = checked_node(df * (0.5 * values[i + 1] + 0.5 * values[i]))?;
                let state = NodeState {
                    step,
                    oas_bp: node_oas_bp,
                    interest_rate: Some(r),
                    df: None,
                    hazard_rate: None,
                };
                claims.push(valuator.claim_at_node(&state, continuation, dt)?);
            }
            values.pop();
            resolve_level_with_scratch(&claims, &mut values, &mut resolve_scratch)?;
            if let Some(rec) = capture.as_mut().filter(|_| retain) {
                self.capture_level(rec, step, &claims, &values, &discounts);
                for parent in 0..=step {
                    rec.edge(step, parent, parent, 0.5);
                    rec.edge(step, parent, parent + 1, 0.5);
                }
            }
        }

        if let Some(mut rec) = capture {
            rec.set_root(values[0]);
            rec.publish();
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
    ///   [`Compounding::Continuous`] applies a continuous annual spread. Simple spread quotes are rejected.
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

        let discount = NodeDiscount {
            oas: tree_oas_rate(oas_bp, oas_compounding)?,
            bp: oas_bp,
            dt: self.time_steps[1] - self.time_steps[0],
            basis: oas_compounding,
            base: self.config.compounding,
        };
        if self.config.model == ShortRateModel::BlackKarasinski {
            let lattice = self.bk_trinomial.as_ref().ok_or_else(|| {
                Error::Internal("Black-Karasinski tree has no calibrated trinomial lattice".into())
            })?;
            return self.price_bk_trinomial(lattice, discount, valuator);
        }

        self.price_binomial(discount, valuator)
    }
}
