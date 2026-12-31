//! Backward induction with node coupons.

use super::super::exercise::ClaimOutcomes;
use super::super::tree_framework::discounted_expectation;
use super::super::tree_framework::{LatticeSpread, NodeState, TreeValuator, checked_node};
use finstack_quant_core::Error;
use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::scaled::{ScaledFloat, ScaledSum};
use std::collections::{BTreeMap, BTreeSet};
type DiscountRows = BTreeMap<(usize, usize), Vec<f64>>;

use super::*;
use crate::capture::{TreeNode, TreeRecorder};

/// Child offsets use the next row's actual width, including one-state axes.
struct Branches([(usize, f64); 4]);

impl Branches {
    fn record(&self, rec: &mut TreeRecorder, step: usize, index: usize) {
        for &(child, p) in self.0.iter().rev() {
            if p > 0.0 {
                rec.edge(step, index, child, p)
            }
        }
    }
    fn value(&self, values: &[f64], df: f64) -> Result<f64> {
        discounted_expectation(df, self.0.map(|(i, p)| (p, values[i])))
    }
}

impl RatesCreditTree {
    fn nodes(&self, k: usize) -> usize {
        self.rate_axis.width(k) * self.hazard_axis.width(k)
    }

    fn branches(&self, k: usize, i: usize, j: usize) -> Result<Branches> {
        let width = self.hazard_axis.width(k + 1);
        let low = i * width + j;
        let high = low + usize::from(self.rate_axis.shift != 0.0) * width;
        let h = usize::from(self.hazard_axis.shift != 0.0);
        let (uu, ud, du, dd) = self.law(k, i, j)?.get_joint();
        Ok(Branches([
            (high + h, uu),
            (high, ud),
            (low + h, du),
            (low, dd),
        ]))
    }

    fn check_work(&self, first: usize, last: usize) -> Result<()> {
        if self.nodes(last) > 4_000_000
            || (first..=last).map(|k| self.nodes(k) as u128).sum::<u128>() > 100_000_000
        {
            return Err(Error::Validation(
                "rates-credit joint rollback exceeds work limit".into(),
            ));
        }
        Ok(())
    }

    /// Capture the prepared tree, omitting departing terms at maturity.
    pub fn capture_topology(&self) -> Result<()> {
        let n = self.config.steps;
        self.calibrated_dt()?;
        let Some(mut rec) = TreeRecorder::new("rates_credit_factors", n, |k| self.nodes(k)) else {
            return Ok(());
        };
        for k in 0..=n {
            if !rec.includes(k) {
                continue;
            }
            self.check_work(k, k)?;
            let width = self.hazard_axis.width(k);
            for index in 0..self.nodes(k) {
                let (i, j) = (index / width, index % width);
                let state = self.state_at(k, i, j)?;
                rec.node(TreeNode {
                    step: k,
                    index,
                    time: state.time,
                    short_rate: state.interval.map(|x| x.short_rate),
                    hazard_rate: state.interval.map(|x| x.hazard_rate),
                    discount_factor: state.interval.map(|x| x.discount_to_next),
                    survival_probability: state.interval.map(|x| x.survival_to_next),
                    ..TreeNode::default()
                });
                if k < n {
                    self.branches(k, i, j)?.record(&mut rec, k, index)
                }
            }
        }
        rec.publish();
        Ok(())
    }

    fn projections(
        &self,
        requests_in: impl IntoIterator<Item = (usize, usize, usize)>,
    ) -> Result<DiscountRows> {
        let mut requests = BTreeMap::<usize, BTreeSet<usize>>::new();
        self.calibrated_dt()?;
        for (fixing, start, end) in requests_in {
            if fixing > start || start >= end || end > self.config.steps {
                return Err(Error::Validation(
                    "term index dates outside the prepared grid".into(),
                ));
            }
            if fixing > 0 && self.rate_axis.shift != 0.0 {
                for target in [start, end] {
                    requests.entry(target).or_default().extend([0, fixing]);
                }
            }
        }
        let mut rows = DiscountRows::new();
        let mut work = 0_u128;
        for (target, fixings) in requests {
            work += (target as u128 + 1) * (target as u128 + 2) / 2;
            if work > 100_000_000 {
                return Err(Error::Validation(
                    "term coupon projection exceeds work limit".into(),
                ));
            }
            self.rate_claim(0, target, |step, values| {
                if fixings.contains(&step) {
                    rows.insert((step, target), values.to_vec());
                }
            })?;
        }
        Ok(rows)
    }

    /// Project an index quote at every fixing node using the achieved origin gross.
    /// The same projection feeds sampled replay and full coupon rollback.
    ///
    /// # Arguments
    ///
    /// * `fixing` - Model step at which the term index becomes known.
    /// * `start` - Index effective step at or after fixing.
    /// * `end` - Index maturity step strictly after start, within the model.
    /// * `accrual` - Positive contractual year fraction from start to end.
    /// * `quote` - Uncomposed market rate in annual decimal units with positive simple gross.
    pub fn term_index_rates(
        &self,
        fixing: usize,
        start: usize,
        end: usize,
        accrual: f64,
        quote: f64,
    ) -> Result<Vec<f64>> {
        let rows = self.projections([(fixing, start, end)])?;
        Self::term_rates(&rows, fixing, start, end, accrual, quote)
    }

    fn term_rates(
        rows: &DiscountRows,
        fixing: usize,
        start: usize,
        end: usize,
        accrual: f64,
        quote: f64,
    ) -> Result<Vec<f64>> {
        if !accrual.is_finite()
            || accrual <= 0.0
            || !quote.is_finite()
            || quote.mul_add(accrual, 1.0) <= 0.0
        {
            return Err(Error::Validation(
                "invalid term quote, gross or index accrual".into(),
            ));
        }
        if fixing == 0 || rows.is_empty() {
            return Ok(vec![quote]);
        }
        let row = |step, target| {
            rows.get(&(step, target))
                .ok_or_else(|| Error::Internal("missing prepared coupon discount".into()))
        };
        let starts = row(fixing, start)?;
        let ends = row(fixing, end)?;
        let origin_start = row(0, start)?[0];
        let origin_end = row(0, end)?[0];
        let product = accrual * quote;
        let log_gross = if product <= -0.5 {
            quote.mul_add(accrual, 1.0).ln()
        } else if product.is_finite() {
            product.ln_1p()
        } else {
            quote.ln() + accrual.ln()
        };
        starts
            .iter()
            .zip(ends)
            .map(|(&a, &b)| {
                let shift = finstack_quant_core::math::stable_log_cross_ratio(
                    a,
                    origin_end,
                    b,
                    origin_start,
                )?;
                checked_node((log_gross + shift).exp_m1() / accrual)
            })
            .collect()
    }

    fn coupon_cash(c: &NodeCoupon, rows: &DiscountRows) -> Result<Vec<f64>> {
        Self::term_rates(
            rows,
            c.reset_step,
            c.index_start,
            c.index_end,
            c.index_accrual,
            c.base_index_rate,
        )?
        .into_iter()
        .map(|index| c.cash(index))
        .collect()
    }

    // One unit claim per distinct payment. A fixing uses the pre-survival
    // expectation so the product applies its first survival exactly once.
    pub(super) fn fold(
        &self,
        coupons: &[NodeCoupon],
        spread: &LatticeSpread,
        dt: f64,
    ) -> Result<Vec<Option<Vec<f64>>>> {
        let mut result: Vec<Option<Vec<f64>>> = vec![None; self.config.steps];
        let mut parents = BTreeSet::new();
        let mut payments = BTreeMap::<usize, Vec<&NodeCoupon>>::new();
        for c in coupons {
            c.validate(self.config.steps)?;
            if !parents.insert(c.parent) {
                return Err(Error::Validation("duplicate folded coupon parent".into()));
            }
            payments.entry(c.payment_step).or_default().push(c);
        }
        let rows = self.projections(
            coupons
                .iter()
                .map(|c| (c.reset_step, c.index_start, c.index_end)),
        )?;
        let mut work = 0_u128;
        for (pay, group) in payments {
            let first = group
                .iter()
                .map(|c| c.reset_step)
                .min()
                .ok_or_else(|| Error::Internal("empty coupon group".into()))?;
            work += (first..=pay).map(|k| self.nodes(k) as u128).sum::<u128>();
            if work > 100_000_000 {
                return Err(Error::Validation(
                    "joint coupon folds exceed work limit".into(),
                ));
            }
            let mut unit = vec![ScaledFloat::new(1.0); self.nodes(pay)];
            let mut next = vec![ScaledFloat::new(0.0); unit.len()];
            let mut scratch = ScaledSum::default();
            for k in (first..pay).rev() {
                let width = self.hazard_axis.width(k);
                let amounts = group
                    .iter()
                    .filter(|c| c.reset_step == k)
                    .map(|c| Self::coupon_cash(c, &rows))
                    .collect::<Result<Vec<_>>>()?;
                for (i, r) in self.calibrated_rates[k].values().enumerate() {
                    let df = Compounding::Continuous.df_from_rate(r + spread.shift(r)?, dt)?;
                    for (j, raw) in self.calibrated_hazards[k].values().enumerate() {
                        let index = i * width + j;
                        let branches = self.branches(k, i, j)?;
                        let hold =
                            scratch
                                .sum(branches.0.into_iter().flat_map(|(child, p)| {
                                    unit[child].mul_exact(ScaledFloat::new(p))
                                }))?
                                .mul_scaled(ScaledFloat::new(df));
                        if !amounts.is_empty() {
                            let row = result[k].get_or_insert_with(|| vec![0.0; self.nodes(k)]);
                            row[index] =
                                scratch
                                    .sum(std::iter::once(ScaledFloat::new(row[index])).chain(
                                        amounts.iter().flat_map(|cash| {
                                            hold.mul_exact(ScaledFloat::new(cash[i]))
                                        }),
                                    ))?
                                    .checked_value()?;
                        }
                        // The fixing interval belongs to the product. Earlier
                        // fixings at this payment need the full alive unit.
                        if k > first {
                            let integrated = Self::effective_hazard(raw) * dt;
                            let survival = if integrated < 700.0 {
                                ScaledFloat::new((-integrated).exp())
                            } else {
                                // Even an underflowed unit may have representable cash.
                                let half = (-0.5 * integrated).exp();
                                if half == 0.0 {
                                    return Err(Error::Computation(
                                        "coupon survival exceeds supported exponent range".into(),
                                    ));
                                }
                                ScaledFloat::new(half).mul_scaled(ScaledFloat::new(half))
                            };
                            next[index] = hold.mul_scaled(survival);
                        }
                    }
                }
                std::mem::swap(&mut unit, &mut next);
            }
        }
        Ok(result)
    }

    /// Value an alive claim and its parent-bound term coupons.
    ///
    /// # Arguments
    /// * `spread` - Original basis-point quote and compounding convention.
    /// * `valuator` - Owner of recovery, settlement and exercise decisions.
    /// * `node_coupons` - Unique full coupons excluded from ordinary due cash.
    pub fn price_with_node_coupons<V: TreeValuator>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<f64> {
        Ok(self
            .roll_back::<V, false>(spread, valuator, node_coupons)?
            .0)
    }

    /// Price as [`Self::price_with_node_coupons`] does and report how and when
    /// the instrument ends.
    ///
    /// The price is the same number. The outcomes follow the decision that
    /// prices each node, and default follows the tree's hazard, so the
    /// valuator must discount for survival over each step. The OAS moves the
    /// outcomes only through those decisions.
    ///
    /// # Arguments
    ///
    /// * `spread` - option-adjusted spread at which the exercise decisions are
    ///   taken, applied as in [`Self::price_with_node_coupons`]
    /// * `valuator` - instrument value function whose
    ///   [`claim_at_node`](TreeValuator::claim_at_node) reports its puts and
    ///   calls; one that reports none only defaults or matures
    /// * `node_coupons` - future floating-coupon increments to fold at
    ///   their reset slices
    ///
    /// # Errors
    ///
    /// Returns an error in the cases of [`Self::price_with_node_coupons`].
    pub fn price_with_outcomes<V: TreeValuator>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<(f64, ClaimOutcomes)> {
        self.roll_back::<V, true>(spread, valuator, node_coupons)
    }

    /// Backward induction. `OUTCOMES` is a compile-time switch, so ordinary
    /// pricing carries none of the work.
    fn roll_back<V: TreeValuator, const OUTCOMES: bool>(
        &self,
        spread: LatticeSpread,
        valuator: &V,
        node_coupons: &[NodeCoupon],
    ) -> Result<(f64, ClaimOutcomes)> {
        let steps = self.config.steps;
        let dt = self.calibrated_dt()?;

        self.check_work(0, steps)?;
        let folded = self.fold(node_coupons, &spread, dt)?;
        let mut values = vec![0.0; self.nodes(steps)];
        let mut next = vec![0.0; values.len()];
        let mut outcomes = if OUTCOMES {
            vec![ClaimOutcomes::matured(); values.len()]
        } else {
            Vec::new()
        };
        let mut trace = TreeRecorder::new("rates_credit", steps, |k| self.nodes(k));
        for (index, value) in values.iter_mut().enumerate() {
            let time = self.calibration_times[steps];
            let claim = valuator.claim_at_maturity(&NodeState {
                step: steps,
                index,
                time,
                centered: Some(
                    self.rate_axis
                        .centered(steps, index / self.hazard_axis.width(steps)),
                ),
                centered_hazard: Some(
                    self.hazard_axis
                        .centered(steps, index % self.hazard_axis.width(steps)),
                ),
                oas_bp: spread.bp,
                oas_basis: Some(spread.compounding),
                ..NodeState::default()
            })?;
            *value = claim.checked_value()?;
            if OUTCOMES {
                outcomes[index] = outcomes[index].exercised(&claim, time)
            }
            if let Some(rec) = trace.as_mut().filter(|r| r.includes(steps)) {
                let mut node = TreeNode {
                    step: steps,
                    index,
                    time,
                    value: Some(*value),
                    ..TreeNode::default()
                };
                node.set_terminal_claim(claim);
                rec.node(node);
            }
        }
        for k in (0..steps).rev() {
            let mut capture = trace.as_mut().filter(|r| r.includes(k));
            let time = self.calibration_times[k];
            let width = self.hazard_axis.width(k);
            for (i, rate) in self.calibrated_rates[k].values().enumerate() {
                let shift = spread.shift(rate)?;
                let df = Compounding::Continuous.df_from_rate(rate + shift, dt)?;
                let base = Compounding::Continuous.df_from_rate(rate, dt)?;
                for (j, raw) in self.calibrated_hazards[k].values().enumerate() {
                    let index = i * width + j;
                    let hazard = Self::effective_hazard(raw);
                    let branches = self.branches(k, i, j)?;
                    let coupon = folded[k].as_ref().map_or(0.0, |row| row[index]);
                    let state = NodeState {
                        step: k,
                        index,
                        time,
                        oas_bp: spread.bp,
                        oas_basis: Some(spread.compounding),
                        centered: Some(self.rate_axis.centered(k, i)),
                        centered_hazard: Some(self.hazard_axis.centered(k, j)),
                        shift: Some(shift),
                        base_basis: Some(Compounding::Continuous),
                        base_df: Some(base),
                        interest_rate: Some(rate),
                        hazard_rate: Some(hazard),
                        df: Some(df),
                    };
                    let continuation = checked_node(branches.value(&values, df)? + coupon)?;
                    let claim = valuator.claim_at_node(&state, continuation, dt)?;
                    next[index] = claim.checked_value()?;
                    if OUTCOMES {
                        let held = ClaimOutcomes::held(
                            branches.0.map(|(child, p)| (p, outcomes[child])),
                            hazard,
                            dt,
                        );
                        outcomes[index] = held.exercised(&claim, time);
                    }
                    if let Some(rec) = capture.as_mut() {
                        let mut node = TreeNode {
                            step: k,
                            index,
                            time,
                            short_rate: Some(rate),
                            hazard_rate: Some(hazard),
                            discount_factor: Some(df),
                            survival_probability: Some((-hazard * dt).exp()),
                            value: Some(next[index]),
                            ..TreeNode::default()
                        };
                        node.set_claim(claim);
                        rec.node(node);
                        branches.record(rec, k, index);
                    }
                }
            }
            std::mem::swap(&mut values, &mut next);
        }
        if let Some(mut rec) = trace {
            rec.set_root(values[0]);
            rec.publish()
        }
        Ok((values[0], outcomes.first().copied().unwrap_or_default()))
    }
}
