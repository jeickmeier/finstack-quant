use finstack_quant_core::math::Compounding;
use finstack_quant_core::{Error, Result};

use crate::capture::{TreeNode, TreeRecorder};
use crate::trees::tree_framework::{
    LatticeSpread, LevelResolveScratch, NodeState, TreeValuator, checked_node,
    resolve_level_with_scratch,
};

use super::{ShortRateModel, ShortRateTree};

/// How one run discounts a node. The base rate may use simple compounding,
/// even though the spread must be continuous or periodic.
struct NodeDiscount {
    base: Compounding,
    dt: f64,
    spread: LatticeSpread,
    /// The shift of every node when the spread moves them all alike.
    constant: Option<(f64, f64)>,
}

impl NodeDiscount {
    fn new(base: Compounding, dt: f64, spread: LatticeSpread) -> Result<Self> {
        let constant = if spread.is_constant() {
            // The quoted basis points, free of the round trip through a decimal.
            Some((spread.shift(0.0)?, spread.bp - spread.in_factor * 10_000.0))
        } else {
            None
        };
        Ok(Self {
            base,
            dt,
            spread,
            constant,
        })
    }

    /// Continuous shift of a node's rate for the spread, as a decimal and in
    /// basis points.
    fn shift(&self, continuous_rate: impl FnOnce() -> Result<f64>) -> Result<(f64, f64)> {
        if let Some(shift) = self.constant {
            return Ok(shift);
        }
        let shift = self.spread.shift(continuous_rate()?)?;
        Ok((shift, shift * 10_000.0))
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

    fn terminal_values<V: TreeValuator>(
        &self,
        discount: &NodeDiscount,
        valuator: &V,
        capture: Option<&mut TreeRecorder>,
    ) -> Result<Vec<f64>> {
        let step = self.config.steps;
        let mut retained = capture.filter(|rec| rec.includes(step));
        self.rates[step]
            .iter()
            .enumerate()
            .map(|(index, &rate)| {
                let (_, oas_bp) = discount.shift(|| {
                    discount
                        .base
                        .convert_rate(rate, discount.dt, &Compounding::Continuous)
                })?;
                let claim = valuator.claim_at_maturity(&NodeState {
                    step,
                    oas_bp,
                    interest_rate: Some(rate),
                    ..NodeState::default()
                })?;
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

    /// Backward induction over a lattice whose nodes have `N` branches.
    ///
    /// `node_df` splits a node's discount factor in two and adds the shift in
    /// basis points; `children` lists a node's branches as next-level indices
    /// and probabilities.
    fn roll_back<V: TreeValuator, const N: usize>(
        &self,
        discount: &NodeDiscount,
        valuator: &V,
        node_df: impl Fn(f64) -> Result<(f64, f64, f64)>,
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
                let (df, spread_df, oas_bp) = node_df(rate)?;
                let mut expected = 0.0;
                for (child, probability) in children(step, node) {
                    expected += probability * values[child];
                }
                if retain {
                    discounts.push(df * spread_df);
                }
                let state = NodeState {
                    step,
                    oas_bp,
                    interest_rate: Some(rate),
                    ..NodeState::default()
                };
                let continuation = checked_node(expected * df * spread_df)?;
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
    /// [`NodeState::oas_bp`].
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
        const CONTINUOUS: Compounding = Compounding::Continuous;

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

        let base = self.config.compounding;
        let dt = self.time_steps[1] - self.time_steps[0];
        let discount = NodeDiscount::new(base, dt, spread)?;
        if self.config.model == ShortRateModel::BlackKarasinski {
            let lattice = self.bk_trinomial.as_ref().ok_or_else(|| {
                Error::Internal("Black-Karasinski tree has no calibrated trinomial lattice".into())
            })?;
            let constant_df = match discount.constant {
                Some((shift, _)) => Some(CONTINUOUS.df_from_rate(shift, dt)?),
                None => None,
            };
            let node_df = |rate: f64| {
                let df = base.df_from_rate(rate, dt)?;
                let (shift, oas_bp) = discount.shift(|| CONTINUOUS.rate_from_df(df, dt))?;
                let spread_df = match constant_df {
                    Some(spread_df) => spread_df,
                    None => CONTINUOUS.df_from_rate(shift, dt)?,
                };
                Ok((df, spread_df, oas_bp))
            };
            return self.roll_back(&discount, valuator, node_df, |step, node| {
                lattice.children(step, node)
            });
        }

        // The lattice is calibrated to node discount factors. Apply the spread
        // to the continuous yield implied by that same factor.
        let node_df = |rate: f64| {
            let df = base.df_from_rate(rate, dt)?;
            if let Some((0.0, oas_bp)) = discount.constant {
                return Ok((df, 1.0, oas_bp));
            }
            let continuous = CONTINUOUS.rate_from_df(df, dt)?;
            let (shift, oas_bp) = discount.shift(|| Ok(continuous))?;
            Ok((
                CONTINUOUS.df_from_rate(continuous + shift, dt)?,
                1.0,
                oas_bp,
            ))
        };
        self.roll_back(&discount, valuator, node_df, |_, node| {
            [(node, 0.5), (node + 1, 0.5)]
        })
    }
}
