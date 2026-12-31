use finstack_quant_core::math::Compounding;
use finstack_quant_core::{Error, Result};

use crate::capture::{TreeNode, TreeRecorder};
use crate::trees::tree_framework::{
    LatticeSpread, LevelResolveScratch, NodeState, TreeValuator, discounted_expectation,
    resolve_level_with_scratch, tree_oas_rate,
};

use super::{ShortRateModel, ShortRateTree};

/// How one run discounts a node. The base rate may use simple compounding,
/// even though the spread must be continuous or periodic.
struct NodeDiscount {
    base: Compounding,
    dt: f64,
    spread: LatticeSpread,
}

impl NodeDiscount {
    fn factors(&self, rate: f64) -> Result<(f64, f64, f64)> {
        let df = self.base.df_from_rate(rate, self.dt)?;
        if self.spread.bp == 0.0 && self.spread.in_factor == 0.0 {
            return Ok((df, df, 0.0));
        }
        let continuous = self
            .base
            .convert_rate(rate, self.dt, &Compounding::Continuous)?;
        let shift = self.spread.shift(continuous)?;
        let shifted = Compounding::Continuous.df_from_rate(continuous + shift, self.dt)?;
        Ok((df, shifted, shift))
    }
}

impl ShortRateTree {
    fn recorder(&self) -> Option<TreeRecorder> {
        let model = match (self.config.model, self.config.volatility == 0.0) {
            (ShortRateModel::HoLee, false) => "ho_lee",
            (ShortRateModel::BlackDermanToy, false) => "black_derman_toy",
            (ShortRateModel::BlackKarasinski, false) => "black_karasinski",
            (ShortRateModel::HoLee, true) => "ho_lee_deterministic",
            (ShortRateModel::BlackDermanToy, true) => "black_derman_toy_deterministic",
            (ShortRateModel::BlackKarasinski, true) => "black_karasinski_deterministic",
        };
        TreeRecorder::new(model, self.config.steps, |s| self.width(s))
    }

    fn terminal_values<V: TreeValuator>(
        &self,
        discount: &NodeDiscount,
        valuator: &V,
        capture: Option<&mut TreeRecorder>,
    ) -> Result<Vec<f64>> {
        let step = self.config.steps;
        let mut retained = capture.filter(|rec| rec.includes(step));
        (0..self.width(step))
            .map(|index| {
                let claim = valuator.claim_at_maturity(&NodeState {
                    step,
                    index,
                    centered: Some(self.centered_state(step, index)?),
                    time: self.time_steps[step],
                    oas_bp: discount.spread.bp,
                    oas_basis: Some(discount.spread.compounding),
                    ..NodeState::default()
                })?;
                let value = claim.checked_value()?;
                if let Some(rec) = retained.as_mut() {
                    let mut node = TreeNode {
                        step,
                        index,
                        time: self.time_steps[step],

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

    /// Backward induction over a lattice whose nodes have `N` branches.
    ///
    /// `children` lists a node's branches as next-level indices
    /// and probabilities.
    fn roll_back<V: TreeValuator, const N: usize>(
        &self,
        discount: &NodeDiscount,
        valuator: &V,
        children: impl Fn(usize, usize) -> [(usize, f64); N],
    ) -> Result<f64> {
        let mut capture = self.recorder();
        let mut values = self.terminal_values(discount, valuator, capture.as_mut())?;
        let mut discounts = Vec::new();
        let mut claims = Vec::with_capacity(values.len());
        let mut scratch = LevelResolveScratch::default();

        for step in (0..self.config.steps).rev() {
            let retain = capture.as_ref().is_some_and(|rec| rec.includes(step));
            discounts.clear();
            claims.clear();
            for (node, &rate) in self.rates[step].iter().enumerate() {
                let (base_df, df, shift) = discount.factors(rate)?;
                let continuation = discounted_expectation(
                    df,
                    children(step, node).map(|(child, p)| (p, values[child])),
                )?;
                if retain {
                    discounts.push(df);
                }
                let state = NodeState {
                    step,
                    index: node,
                    centered: Some(self.centered_state(step, node)?),
                    centered_hazard: None,
                    time: self.time_steps[step],
                    oas_bp: discount.spread.bp,
                    oas_basis: Some(discount.spread.compounding),
                    shift: Some(shift),
                    base_basis: Some(discount.base),
                    base_df: Some(base_df),
                    df: Some(df),
                    interest_rate: Some(rate),
                    hazard_rate: None,
                };
                claims.push(valuator.claim_at_node(&state, continuation, discount.dt)?);
            }
            values.truncate(claims.len());
            resolve_level_with_scratch(&claims, &mut values, &mut scratch)?;
            if let Some(rec) = capture.as_mut().filter(|_| retain) {
                for (index, &claim) in claims.iter().enumerate() {
                    let mut node = TreeNode {
                        step,
                        index,
                        time: self.time_steps[step],
                        short_rate: Some(self.rates[step][index]),
                        discount_factor: Some(discounts[index]),
                        value: Some(values[index]),
                        ..TreeNode::default()
                    };
                    node.set_claim(claim);
                    rec.node(node);
                    for (child, probability) in children(step, index) {
                        rec.edge(step, index, child, probability);
                    }
                }
            }
        }

        if let Some(mut rec) = capture {
            rec.set_root(values[0]);
            rec.publish();
        }
        Ok(values[0])
    }

    /// Price an instrument by backward induction with an option-adjusted
    /// spread.
    ///
    /// The spread is added to each node's short rate restated on the spread's
    /// own compounding (see [`tree_oas_shift`]), so a semiannual
    /// bond-equivalent OAS discounts each node at `1 + (z + oas) / 2` per half
    /// year. The valuator receives the node's continuous shift as
    /// [`NodeState::shift`].
    ///
    /// [`tree_oas_shift`]: crate::trees::tree_framework::tree_oas_shift
    ///
    /// # Arguments
    ///
    /// * `spread` - Option-adjusted spread, continuous or periodic. Zero basis
    ///   points price on the calibrated curve; simple quotes are rejected.
    /// * `valuator` - Instrument payoff and exercise logic applied at each
    ///   node.
    ///
    /// # Errors
    ///
    /// Returns an error when the tree has not been calibrated, its stored
    /// lattice is inconsistent with its configuration, or the valuator fails.
    #[must_use = "pricing result should not be discarded"]
    pub fn price<V: TreeValuator>(&self, spread: LatticeSpread, valuator: &V) -> Result<f64> {
        if self.rates.is_empty() {
            tracing::debug!("ShortRateTree::price called before calibration (rates is empty)");
            return Err(Error::Internal(
                "short-rate tree must be calibrated before pricing".into(),
            ));
        }
        self.validate_lattice_geometry()?;
        tree_oas_rate(spread.bp, spread.compounding)?;
        if !spread.in_factor.is_finite() {
            return Err(Error::Validation("invalid spread component".into()));
        }
        let discount = NodeDiscount {
            base: self.config.compounding,
            dt: self.dt(),
            spread,
        };
        if self.config.volatility == 0.0 {
            return self.roll_back(&discount, valuator, |_, _| [(0, 1.0)]);
        }
        if let Some(bk) = &self.bk_trinomial {
            return self.roll_back(&discount, valuator, |step, index| bk.children(step, index));
        }
        self.roll_back(&discount, valuator, |_, node| {
            [(node, 0.5), (node + 1, 0.5)]
        })
    }
}
