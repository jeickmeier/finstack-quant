//! Observations from a bounded range of whole lattice levels.
//!
//! A capture never changes the calibration grid or the rollback horizon. The
//! final displayed level may still have continuation value beyond the window.

use crate::trees::tree_framework::{CallExercise, NodeClaim};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Consecutive levels to retain, limited by both level count and node count.
/// Defaults to at most the first five complete levels and 4,096 nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TreeWindow {
    /// First retained level, counted from zero at the root of the actual grid.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub start_step: usize,
    /// Maximum number of levels including the first, from 1 to 256.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32", range(min = 1, max = 256))]
    pub levels: usize,
    /// Maximum total number of nodes, from 1 to 100,000. A level that
    /// does not fit and every subsequent level are excluded.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32", range(min = 1, max = 100000))]
    pub max_nodes: usize,
}

impl Default for TreeWindow {
    fn default() -> Self {
        Self {
            start_step: 0,
            levels: 5,
            max_nodes: 4096,
        }
    }
}

impl TreeWindow {
    /// Reject out-of-range capture limits before allocating observation buffers.
    pub fn validate(&self) -> Result<()> {
        if u32::try_from(self.start_step).is_err()
            || !(1..=256).contains(&self.levels)
            || !(1..=100_000).contains(&self.max_nodes)
        {
            return Err(Error::Validation(
                "tree capture requires a uint32 start_step, 1..=256 levels and 1..=100000 max_nodes".into()
            ));
        }
        Ok(())
    }
}

/// One state in a pricing lattice. Missing quantities were not computed or
/// do not apply to this model. Values are in the kernel's native price units
/// before scaling by the position and applying scenario adjustments.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TreeNode {
    /// Zero-based actual grid level, with zero denoting the root.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub step: usize,
    /// Zero-based storage index within this level. Along with step it uniquely
    /// identifies a node. Node indices are not ordered by financial value.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub index: usize,
    /// Elapsed model years from the root on the pricing grid.
    pub time: f64,
    /// Underlying quote in its pricing units, ex-dividend on dividend dates.
    pub spot: Option<f64>,
    /// Underlying quote immediately before a discrete dividend.
    pub cum_spot: Option<f64>,
    /// Annualized decimal short rate before any option-adjusted spread.
    pub short_rate: Option<f64>,
    /// Annualized effective decimal default intensity at this state.
    pub hazard_rate: Option<f64>,
    /// Arrow–Debreu price today of one unit payable in this state.
    pub state_price: Option<f64>,
    /// Factor discounting the next level to this node, including any spread.
    pub discount_factor: Option<f64>,
    /// Full one-step factor applied to the expected cash component, including
    /// the risk-free discount and any credit or survival adjustment.
    pub cash_discount_factor: Option<f64>,
    /// Discounted recovery contribution to continuation in native price units.
    pub recovery: Option<f64>,
    /// Conditional probability of surviving the next model interval.
    pub survival_probability: Option<f64>,
    /// Value of holding the instrument before the current exercise decision.
    pub continuation: Option<f64>,
    /// Exercise alternative at this node, in the same units as continuation.
    pub exercise_value: Option<f64>,
    /// Exercise alternative immediately before a discrete dividend.
    pub cum_exercise_value: Option<f64>,
    /// Value delivered on conversion at this node.
    pub conversion_value: Option<f64>,
    /// Redemption value on issuer call, excluding call friction.
    pub call_value: Option<f64>,
    /// Extra amount above call proceeds required for the issuer to call,
    /// in the same price units as `call_value`. This amount is never paid.
    /// Absent when the issuer follows a call rate.
    pub call_friction: Option<f64>,
    /// Chance that an issuer following a call rate calls at this node, in
    /// `[0, 1]`. `raw_value` blends `call_value` and the held value by it.
    pub call_probability: Option<f64>,
    /// Redemption value on holder put.
    pub put_value: Option<f64>,
    /// Pointwise action before any numerical smoothing of the boundary.
    pub decision: Option<String>,
    /// Current contractual payment separate from exercise proceeds.
    pub cashflow: Option<f64>,
    /// Pointwise result including current cashflows before boundary smoothing.
    pub raw_value: Option<f64>,
    /// Actual value propagated to the preceding level after any smoothing.
    /// Absent for a state lattice used only to generate simulation paths.
    pub value: Option<f64>,
    /// Cash component of the node value in a split convertible model.
    pub cash_value: Option<f64>,
}

impl TreeNode {
    /// Record the pointwise hold, put and call decision before level smoothing.
    ///
    /// # Arguments
    ///
    /// * `claim` - Pricer's alternatives and contractual payment in the node's
    ///   price units. A threshold call takes precedence when the holder's
    ///   selected value exceeds the issuer's call price plus friction. A call
    ///   rate records its chance and leaves the decision at "hold" or "put".
    pub fn set_claim(&mut self, claim: NodeClaim) {
        self.continuation = Some(claim.hold);
        self.cashflow = Some(claim.cashflow);
        self.recovery = claim.recovery;
        self.put_value = claim.floor;
        self.call_value = claim.cap.map(|c| c.price);
        self.call_friction = None;
        self.call_probability = None;
        if let Some(cap) = claim.cap {
            match cap.exercise {
                CallExercise::Threshold { friction } => self.call_friction = Some(friction),
                CallExercise::Rate(_) => {
                    self.call_probability = Some(cap.call_probability(claim.held()));
                }
            }
        }
        let (decision, amount) = claim.decision();
        self.decision = Some(decision.to_owned());
        self.exercise_value = (decision != "hold").then_some(amount);
        self.raw_value = Some(amount + claim.cashflow);
    }

    /// Record the final redemption alternative, any exercise and the separate
    /// payments made at maturity. A node without a right simply matures.
    ///
    /// # Arguments
    ///
    /// * `claim` - Exact terminal terms in the kernel's price units. The hold
    ///   value is contractual redemption, excluding coupons and amortization.
    pub fn set_terminal_claim(&mut self, claim: NodeClaim) {
        self.set_claim(claim);
        if claim.floor.is_none() && claim.cap.is_none() {
            self.decision = Some("maturity".into());
        }
    }
}

/// One directed transition on consecutive levels of the retained lattice.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TreeEdge {
    /// Actual model step of the departing node.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub step: usize,
    /// Local node index in the departing level.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub parent: usize,
    /// Local node index in the following level, at `step + 1`.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub child: usize,
    /// Conditional transition probability in [0, 1], before discounting.
    pub probability: f64,
    /// Natural log of the conditional weight when rollback uses log arithmetic.
    /// Use this value to price rare branches even if `probability` rounds to zero.
    pub log_probability: Option<f64>,
}

finstack_quant_core::wire_fields! {
    /// Connected levels observed during the actual pricing run. A node is
    /// identified by its original (step, index) pair even in a non-root window.
    #[derive(Debug, Clone, PartialEq, JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct TreeDataset {
        /// Kernel that ran, which may be embedded in another registered model.
        pub model: String,
        /// Number of intervals in the complete pricing grid, excluding the root.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub total_steps: usize,
        /// First retained level in the original grid, inclusive.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub start_step: usize,
        /// Last retained level in the original grid, inclusive.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub end_step: usize,
        /// True when any levels, including those before the window, are omitted.
        pub truncated: bool,
        /// Kernel result at the root, even when the selected range starts later.
        /// Absent when the lattice supplies states without a valuation rollback.
        pub root_value: Option<f64>,
        /// Multiplier converting the kernel's native units to position units.
        pub quantity: Option<f64>,
        /// ISO currency code of the valuation, when specified by the owner.
        pub currency: Option<String>,
        /// Owner's description of the kernel quote or notional convention.
        pub basis: Option<String>,
        /// Quote offset for margined positions, in the kernel's native units.
        pub reference_price: Option<f64>,
        /// Factor discounting a settlement-date root to the valuation date.
        pub settlement_discount_factor: Option<f64>,
        /// Present value of payments before settlement, in valuation currency.
        /// Add this to the discounted settlement-date position value.
        pub pre_settlement_pv: Option<f64>,
        /// Complete retained levels ordered by (step, index).
        pub nodes: Vec<TreeNode>,
        /// Transitions ordered by (step, parent, child). No edges leave the window.
        pub edges: Vec<TreeEdge>,
    }
    #[serde(remote = "TreeDataset", deny_unknown_fields)]
    struct TreeDatasetWire;
}

finstack_quant_core::checked_wire!(TreeDataset, TreeDatasetWire, TreeDataset::validate);

/// Geometry implied by the kernel, including branches of zero mass.
/// Custom recorders still have to satisfy the common grid and edge checks.
#[derive(Clone, Copy)]
enum Topology {
    Single,
    Binomial,
    Joint,
    BlackKarasinski,
    HullWhite,
    Custom,
}

impl Topology {
    fn for_model(model: &str) -> Self {
        match model {
            "deterministic_discount_curve"
            | "rates_credit_deterministic"
            | "ho_lee_deterministic"
            | "black_derman_toy_deterministic"
            | "black_karasinski_deterministic"
            | "crr_deterministic"
            | "leisen_reimer_deterministic" => Self::Single,
            "leisen_reimer"
            | "crr"
            | "normal_futures"
            | "ho_lee"
            | "black_derman_toy"
            | "defaultable_equity"
            | "tsiveriotis_fernandes" => Self::Binomial,
            "rates_credit" | "rates_credit_factors" => Self::Joint,
            "black_karasinski" => Self::BlackKarasinski,
            "hull_white" => Self::HullWhite,
            _ => Self::Custom,
        }
    }

    fn valid_width(self, step: usize, width: usize, previous: Option<usize>) -> bool {
        if step == 0 {
            return width == 1;
        }
        match self {
            Self::Single => width == 1,
            Self::Binomial => width == step.saturating_add(1),
            // A zero-volatility axis has width one at every level.
            Self::Joint => (0..=2).any(|axes| {
                width == step.saturating_add(1).saturating_pow(axes)
                    && previous.is_none_or(|prev| prev == step.saturating_pow(axes))
            }),
            // BK expands by two until its fixed boundary is reached.
            Self::BlackKarasinski => {
                width >= 3
                    && width % 2 == 1
                    && width / 2 <= step
                    && previous.is_none_or(|prev| {
                        width == prev || (width == prev + 2 && width / 2 == step)
                    })
            }
            // Hull–White chooses the next spacing on each interval. A new
            // level can widen or shrink depending on the calibrated grid.
            Self::HullWhite => {
                width % 2 == 1
                    && (width != 1 || previous.is_none_or(|prev| prev == 1))
                    && (step != 1 && previous != Some(1) || width <= 3)
            }
            Self::Custom => width > 0,
        }
    }

    fn valid_children(
        self,
        parent: &TreeNode,
        width: usize,
        next: usize,
        branches: &[TreeEdge],
    ) -> bool {
        let i = parent.index;
        match self {
            Self::Single => branches.len() == 1,
            Self::Binomial => matches!(branches, [a, b] if a.child == i && b.child == i + 1),
            Self::Joint if next == 1 => matches!(branches, [a] if a.child == 0),
            Self::Joint if next.checked_sub(2) == Some(parent.step) => {
                matches!(branches, [a, b] if a.child == i && b.child == i + 1)
            }
            Self::Joint => {
                // Two independent storage indices each advance by zero or one.
                // Width validation bounds both strides by the node budget.
                let stride = parent.step + 1;
                let low = (i / stride) * (stride + 1) + i % stride;
                branches.iter().map(|edge| edge.child).eq([
                    low,
                    low + 1,
                    low + stride + 1,
                    low + stride + 2,
                ])
            }
            Self::HullWhite if branches.len() == 1 => width == next && branches[0].child == i,
            Self::HullWhite | Self::BlackKarasinski => {
                let [low, middle, high] = branches else {
                    return false;
                };
                if low.child + 1 != middle.child || middle.child + 1 != high.child {
                    return false;
                }
                if matches!(self, Self::BlackKarasinski) {
                    let center = if width == next {
                        i.clamp(1, next - 2)
                    } else {
                        i + 1
                    };
                    return middle.child == center;
                }
                // HW centers are rounded signed indices scaled by one common
                // factor per level. Its sign can reverse the two outer nodes.
                if i == width / 2 {
                    middle.child == next / 2
                } else if i == 0 || i == width - 1 {
                    low.child == 0 || high.child == next - 1
                } else {
                    true
                }
            }
            Self::Custom => true,
        }
    }
}

impl TreeEdge {
    fn valid_weight(&self) -> bool {
        (0.0..=1.0).contains(&self.probability)
            && self.log_probability.is_none_or(|log| {
                // Re-exponentiating the exact log weight can differ by one
                // subnormal unit from the separately rounded linear weight.
                log.is_finite()
                    && log <= 0.0
                    && (log.exp() - self.probability).abs()
                        <= 1e-12 * self.probability + f64::from_bits(1)
            })
    }
}

impl TreeDataset {
    /// Validate the retained grid, finite observations, transition endpoints
    /// and conditional probability mass without revaluing the instrument.
    pub fn validate(&self) -> Result<()> {
        if self.model.trim().is_empty()
            || self.start_step > self.end_step
            || self.end_step > self.total_steps
            || u32::try_from(self.total_steps).is_err()
            || self.truncated != (self.start_step != 0 || self.end_step != self.total_steps)
            || self.nodes.is_empty()
            || self.nodes.len() > 100_000
            || self.end_step - self.start_step >= 256
            || self.edges.len() > 4 * self.nodes.len()
            || self
                .settlement_discount_factor
                .is_some_and(|df| !df.is_finite() || df <= 0.0)
            || [
                self.root_value,
                self.quantity,
                self.reference_price,
                self.pre_settlement_pv,
            ]
            .into_iter()
            .flatten()
            .any(|x| !x.is_finite())
        {
            return Err(Error::Validation(
                "invalid captured tree metadata or size".into(),
            ));
        }
        let topology = Topology::for_model(&self.model);
        let mut widths = Vec::with_capacity(self.end_step - self.start_step + 1);
        let mut remaining = self.nodes.as_slice();
        let mut last_time = 0.0;
        for step in self.start_step..=self.end_step {
            let count = remaining.iter().take_while(|n| n.step == step).count();
            if !topology.valid_width(step, count, widths.last().copied()) {
                return Err(Error::Validation(format!(
                    "invalid captured width at tree step {step}"
                )));
            }
            widths.push(count);
            let (row, rest) = remaining.split_at(count);
            remaining = rest;
            let time = row[0].time;
            if time < last_time || (step == 0 && (time != 0.0 || row[0].value != self.root_value)) {
                return Err(Error::Validation(format!(
                    "invalid captured time or root at tree step {step}"
                )));
            }
            for (index, node) in row.iter().enumerate() {
                if node.index != index || node.time.to_bits() != time.to_bits() || !node.is_valid()
                {
                    return Err(Error::Validation(format!(
                        "invalid or unrepresentable captured tree node ({step}, {index})"
                    )));
                }
            }
            last_time = time;
        }
        if !remaining.is_empty() {
            return Err(Error::Validation(
                "captured tree nodes out of order or outside window".into(),
            ));
        }
        let mut edges = self.edges.as_slice();
        let mut level_branches = 0;
        for parent in self.nodes.iter().take_while(|n| n.step < self.end_step) {
            let level = parent.step - self.start_step;
            let child_width = widths[level + 1];
            let count = edges
                .iter()
                .take_while(|e| e.step == parent.step && e.parent == parent.index)
                .count();
            if parent.index == 0 {
                level_branches = count;
            } else if matches!(topology, Topology::HullWhite) && count != level_branches {
                return Err(Error::Validation(
                    "inconsistent Hull-White noise regime within a level".into(),
                ));
            }
            let (branches, rest) = edges.split_at(count);
            edges = rest;
            let mut last_child = None;
            let mut probability = 0.0;
            for edge in branches {
                if edge.child >= child_width
                    || last_child.is_some_and(|last| last >= edge.child)
                    || !edge.valid_weight()
                    || (self.model == "leisen_reimer"
                        && !edge.probability.is_normal()
                        && edge.log_probability.is_none())
                {
                    return Err(Error::Validation(
                        "invalid or duplicate captured tree transition".into(),
                    ));
                }
                probability += edge.probability;
                last_child = Some(edge.child);
            }
            if !topology.valid_children(parent, widths[level], child_width, branches) {
                return Err(Error::Validation(format!(
                    "invalid {} branches at tree node ({}, {})",
                    self.model, parent.step, parent.index
                )));
            }
            if (probability - 1.0).abs() > 1e-12 {
                return Err(Error::Validation(format!(
                    "invalid transition mass at tree node ({}, {})",
                    parent.step, parent.index
                )));
            }
        }
        if !edges.is_empty() {
            return Err(Error::Validation(
                "captured tree transitions leave window".into(),
            ));
        }
        Ok(())
    }
}

impl TreeNode {
    fn is_valid(&self) -> bool {
        self.time.is_finite()
            && self
                .cash_discount_factor
                .is_none_or(|df| df >= 0.0 && df.is_finite())
            && self
                .call_friction
                .is_none_or(|x| self.call_value.is_some() && x >= 0.0 && x.is_finite())
            && self
                .call_probability
                .is_none_or(|p| self.call_value.is_some() && (0.0..=1.0).contains(&p))
            && self
                .survival_probability
                .is_none_or(|p| (0.0..=1.0).contains(&p))
            && [
                self.spot,
                self.cum_spot,
                self.short_rate,
                self.hazard_rate,
                self.state_price,
                self.discount_factor,
                self.recovery,
                self.continuation,
                self.exercise_value,
                self.cum_exercise_value,
                self.conversion_value,
                self.call_value,
                self.put_value,
                self.cashflow,
                self.raw_value,
                self.value,
                self.cash_value,
            ]
            .into_iter()
            .flatten()
            .all(f64::is_finite)
    }
}

/// Collects rows during rollback using the current request's observation budget.
#[derive(Debug)]
pub struct TreeRecorder {
    data: TreeDataset,
    node_limit: usize,
}

impl TreeRecorder {
    /// Allocate storage for complete requested levels only. Returns `None`
    /// when capture is disabled or the first requested level cannot be retained.
    ///
    /// # Arguments
    ///
    /// * `model` - Actual kernel identifier, independent of its registry key.
    /// * `steps` - Number of intervals in the complete calibrated grid.
    /// * `width` - Returns the number of stored states at a given level,
    ///   including the terminal level. Only requested levels are inspected.
    pub fn new(model: &str, steps: usize, width: impl Fn(usize) -> usize) -> Option<Self> {
        let window = super::tree_window()?;
        let result = Self::for_window(window, model, steps, width);
        if result.is_none() {
            super::publish(super::PricingCapture::failed(format!(
                "tree step {} does not exist or cannot fit a complete level within max_nodes={}",
                window.start_step, window.max_nodes
            )));
        }
        result
    }

    fn for_window(
        window: TreeWindow,
        model: &str,
        steps: usize,
        width: impl Fn(usize) -> usize,
    ) -> Option<Self> {
        window.validate().ok()?;
        let start_step = window.start_step;
        let last = steps.min(start_step.saturating_add(window.levels - 1));
        let mut node_limit = 0;
        let mut end = None;
        for step in start_step..=last {
            let count = width(step);
            if count == 0 || count > window.max_nodes - node_limit {
                break;
            }
            node_limit += count;
            end = Some(step);
        }
        let end_step = end?;
        Some(Self {
            node_limit,
            data: TreeDataset {
                model: model.to_owned(),
                total_steps: steps,
                start_step,
                end_step,
                truncated: start_step > 0 || end_step < steps,
                quantity: None,
                root_value: None,
                currency: None,
                basis: None,
                reference_price: None,
                settlement_discount_factor: None,
                pre_settlement_pv: None,
                nodes: Vec::with_capacity(node_limit),
                edges: Vec::new(),
            },
        })
    }

    /// Check whether a level is inside the budgeted observation range.
    ///
    /// # Arguments
    ///
    /// * `step` - Original zero-based model step, including maturity.
    pub fn includes(&self, step: usize) -> bool {
        (self.data.start_step..=self.data.end_step).contains(&step)
    }

    /// Retain the raw root price independently of the selected window.
    ///
    /// # Arguments
    ///
    /// * `value` - Native kernel price before quantity and scenario adjustments.
    pub fn set_root(&mut self, value: f64) {
        self.data.root_value = Some(value);
    }

    /// Append one node when its level was selected.
    ///
    /// # Arguments
    ///
    /// * `node` - The state and calculation at its original (step, index).
    ///   Each engine emits every retained node exactly once.
    pub fn node(&mut self, node: TreeNode) {
        if self.includes(node.step) && self.data.nodes.len() < self.node_limit {
            if node.step == 0 && node.index == 0 {
                self.data.root_value = node.value;
            }
            self.data.nodes.push(node);
        }
    }

    /// Append one transition when both adjacent levels are retained.
    ///
    /// # Arguments
    ///
    /// * `step` - Original grid index of the departing level.
    /// * `parent` - Local index of the departing state.
    /// * `child` - Local index of the state reached at step + 1.
    /// * `probability` - Transition probability in [0, 1] before discounting.
    pub fn edge(&mut self, step: usize, parent: usize, child: usize, probability: f64) {
        self.edge_with_log(step, parent, child, probability, None);
    }

    pub(crate) fn edge_with_log(
        &mut self,
        step: usize,
        parent: usize,
        child: usize,
        probability: f64,
        log_probability: Option<f64>,
    ) {
        if (self.data.start_step..self.data.end_step).contains(&step)
            && self.data.edges.len() < 4 * self.node_limit
        {
            self.data.edges.push(TreeEdge {
                step,
                parent,
                child,
                probability,
                log_probability,
            });
        }
    }

    fn finish(mut self) -> TreeDataset {
        self.data.nodes.sort_unstable_by_key(|n| (n.step, n.index));
        self.data
            .edges
            .sort_unstable_by_key(|e| (e.step, e.parent, e.child));
        self.data
    }

    /// Publish the sorted observation dataset to the current pricing request.
    pub fn publish(self) {
        super::publish_tree(self.finish());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{CaptureRequest, with_capture};
    use crate::trees::tree_framework::{CallCap, CallRate};

    #[test]
    fn capture_claim_preserves_threshold_and_recovery_separately() {
        let mut node = TreeNode::default();
        // The threshold tie holds. Above it the issuer calls at par.
        // Both quoted raw node values include the unconditional coupon.
        for (hold, decision, raw) in [(101.0, "hold", 103.0), (102.0, "call", 102.0)] {
            let claim = NodeClaim {
                hold,
                recovery: Some(0.75),
                floor: None,
                cap: Some(CallCap {
                    price: 100.0,
                    exercise: CallExercise::Threshold { friction: 1.0 },
                }),
                cashflow: 2.0,
            };
            node.set_claim(claim);
            assert_eq!(node.decision.as_deref(), Some(decision));
            assert_eq!(node.call_value, Some(100.0));
            assert_eq!(node.call_friction, Some(1.0));
            assert_eq!(node.recovery, Some(0.75));
            assert_eq!(node.raw_value, Some(raw));
            assert_eq!(claim.value(), raw);
        }
    }

    #[test]
    fn capture_claim_records_the_chance_of_a_rate_call() {
        let mut node = TreeNode::default();
        node.set_claim(NodeClaim {
            hold: 102.0,
            recovery: None,
            floor: None,
            cap: Some(CallCap {
                price: 100.0,
                exercise: CallExercise::Rate(CallRate {
                    base: 0.25,
                    premium_scale: 0.5,
                    discount_halving: 4.0,
                    exposure: 0.25,
                }),
            }),
            cashflow: 1.0,
        });
        // Offline chance and blended value of the same call-rate case.
        assert!((node.call_probability.unwrap() - 0.678_166_131_775_581).abs() < 1e-14);
        assert!((node.raw_value.unwrap() - 101.643_667_736_448_84).abs() < 1e-12);
        assert_eq!(node.decision.as_deref(), Some("hold"));
        assert_eq!(node.call_value, Some(100.0));
        assert_eq!((node.call_friction, node.exercise_value), (None, None));
        assert!(node.is_valid());
        node.call_probability = Some(1.5);
        assert!(!node.is_valid());
    }

    #[test]
    fn capture_standalone_tree_checks_both_wire_directions() -> Result<()> {
        let mut rec =
            TreeRecorder::for_window(TreeWindow::default(), "normal_futures", 1, |step| step + 1)
                .unwrap();
        rec.node(TreeNode::default());
        for index in 0..=1 {
            rec.node(TreeNode {
                step: 1,
                index,
                time: 1.0,
                ..TreeNode::default()
            });
            rec.edge(0, 0, index, 0.5);
        }
        let data = rec.finish();
        let wire = serde_json::to_value(&data).unwrap();
        assert_eq!(
            serde_json::from_value::<TreeDataset>(wire.clone()).unwrap(),
            data
        );

        let mut empty = wire.clone();
        empty["nodes"] = serde_json::json!([]);
        assert!(serde_json::from_value::<TreeDataset>(empty).is_err());
        let mut missing_branch = wire.clone();
        missing_branch["edges"].as_array_mut().unwrap().pop();
        missing_branch["edges"][0]["probability"] = 1.0.into();
        assert!(serde_json::from_value::<TreeDataset>(missing_branch).is_err());
        let mut wrong_width = wire.clone();
        let mut extra = wrong_width["nodes"][2].clone();
        extra["index"] = 2.into();
        wrong_width["nodes"].as_array_mut().unwrap().push(extra);
        assert!(serde_json::from_value::<TreeDataset>(wrong_width).is_err());
        let mut wrong_log = wire;
        wrong_log["edges"][1]["log_probability"] = (-3.0).into();
        assert!(serde_json::from_value::<TreeDataset>(wrong_log).is_err());

        let mut bad = data;
        bad.nodes[0].recovery = Some(f64::NAN);
        assert!(serde_json::to_value(&bad).is_err());
        bad.nodes[0].recovery = None;
        bad.pre_settlement_pv = Some(f64::INFINITY);
        assert!(serde_json::to_value(&bad).is_err());
        bad.pre_settlement_pv = None;
        bad.settlement_discount_factor = Some(0.0);
        assert!(serde_json::to_value(&bad).is_err());
        Ok(())
    }

    #[test]
    fn capture_window_keeps_whole_rows_and_checked_transitions() -> Result<()> {
        let window = TreeWindow {
            start_step: 2,
            levels: 5,
            max_nodes: 7,
        };
        let mut rec =
            TreeRecorder::for_window(window, "defaultable_equity", 8, |step| step + 1).unwrap();
        for step in (0..=8).rev() {
            for index in 0..=step {
                rec.node(TreeNode {
                    step,
                    index,
                    time: step as f64,
                    ..Default::default()
                });
                rec.edge(step, index, index, 0.6);
                rec.edge(step, index, index + 1, 0.4);
            }
        }
        let mut data = rec.finish();
        data.validate()?;
        assert_eq!((data.start_step, data.end_step), (2, 3));
        assert!(data.truncated);
        assert_eq!(data.nodes.len(), 7);
        assert_eq!(data.edges.len(), 6);
        assert_eq!(
            serde_json::from_str::<TreeDataset>(&serde_json::to_string(&data).unwrap()).unwrap(),
            data
        );
        data.edges[0].probability = 0.2;
        assert!(data.validate().is_err());
        data.edges[0].probability = 0.6;
        data.edges[1].child = 0;
        assert!(data.validate().is_err());
        data.edges[1].child = 2;
        assert!(data.validate().is_err());
        data.edges[1].child = 1;
        data.nodes[1].cum_spot = Some(f64::INFINITY);
        assert!(data.validate().is_err());
        Ok(())
    }

    #[test]
    fn capture_invalid_limits_and_missing_levels() -> Result<()> {
        let default: TreeWindow = serde_json::from_str("{}").unwrap();
        assert_eq!(default, TreeWindow::default());
        for invalid in [
            TreeWindow {
                levels: 0,
                ..default
            },
            TreeWindow {
                levels: 257,
                ..default
            },
            TreeWindow {
                max_nodes: 0,
                ..default
            },
            TreeWindow {
                max_nodes: 100_001,
                ..default
            },
        ] {
            assert!(invalid.validate().is_err());
        }
        for start_step in [1, 6] {
            let request = CaptureRequest {
                tree: Some(TreeWindow {
                    start_step,
                    max_nodes: 1,
                    ..default
                }),
                paths: None,
            };
            let (price, capture) = with_capture(Some(&request), || {
                assert!(TreeRecorder::new("test", 5, |step| step + 1).is_none());
                Ok::<_, Error>(42.0)
            })?;
            assert_eq!(price, 42.0);
            let capture = capture.unwrap();
            assert!(capture.tree.is_none());
            assert!(capture.error.unwrap().contains("max_nodes"));
        }
        Ok(())
    }
}
