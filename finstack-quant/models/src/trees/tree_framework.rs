//! Generic tree-based pricing framework for financial instruments.
//!
//! The rate and credit lattices use [`TreeValuator`] for instrument payoffs
//! and share exercise-boundary resolution. Each tree owns its induction.
//!
//! ## Serialization Policy
//!
//! Tree models and their parameter types are **transient runtime structures** and
//! do not implement `Serialize`/`Deserialize`. Tree configurations are created
//! on demand during pricing from market data, and no current use case requires
//! persisting them. If a future requirement emerges, add serde support only to
//! configuration structs (e.g. `EvolutionParams`) and keep runtime engine types
//! (`BinomialTree`, etc.) non-serializable.
//!
//! Core compounding conversions govern calibration and rollback on the same clock.

use crate::trees::kink_smoothing::{smoothed_call, smoothed_max};
use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;

/// Trait for instrument-specific valuation logic on a tree
pub trait TreeValuator: Send + Sync {
    /// Calculate the instrument's value at a terminal node (maturity).
    ///
    /// # Arguments
    ///
    /// * `state` - Terminal step, node rates and any option-adjusted spread from the lattice.
    fn value_at_maturity(&self, state: &NodeState) -> Result<f64>;

    /// Separate terminal exercise alternatives from unconditional payments.
    /// The default treats the entire payoff as an unconditional cashflow.
    /// A maturity right must resolve to the same value as `value_at_maturity`.
    ///
    /// # Arguments
    ///
    /// * `state` - Terminal step, node rates and option-adjusted spread used
    ///   to place contractual cashflows on the final grid date.
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim> {
        Ok(NodeClaim {
            cashflow: self.value_at_maturity(state)?,
            ..NodeClaim::settled(0.0)
        })
    }

    /// Hold-vs-exercise (or other) decision at an intermediate node, given
    /// the discounted expected continuation value from child nodes.
    ///
    /// # Arguments
    ///
    /// * `state` - Typed node state: step index, OAS and the per-node values
    ///   the tree models
    /// * `continuation_value` - Discounted expected value from child nodes
    /// * `dt` - Time step size in years
    fn value_at_node(&self, state: &NodeState, continuation_value: f64, dt: f64) -> Result<f64>;

    /// The node's value split around its exercise decision.
    ///
    /// A valuator with a holder put or an issuer call overrides this so the
    /// lattice can resolve the decision across a whole level with
    /// [`resolve_level`], which corrects the exercise kink between nodes. The
    /// default reports [`Self::value_at_node`] as a claim with no exercise
    /// right, which resolves to that value unchanged.
    ///
    /// An override must keep `claim_at_node(..)?.value()` equal to
    /// `value_at_node(..)?`.
    ///
    /// # Arguments
    ///
    /// * `state` - Typed node state: step index, OAS and the per-node values
    ///   the tree models
    /// * `continuation_value` - Discounted expected value from child nodes
    /// * `dt` - Time step size in years
    ///
    /// # Errors
    ///
    /// Propagates the valuator's node-valuation failure.
    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation_value: f64,
        dt: f64,
    ) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(self.value_at_node(
            state,
            continuation_value,
            dt,
        )?))
    }
}

/// An issuer's right to redeem a claim at a fixed price.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CallCap {
    /// Redemption price in the claim's value units.
    pub price: f64,
    /// Amount by which the hold value must exceed `price` before the issuer
    /// calls, in the same units; zero for a frictionless call.
    pub friction: f64,
}

/// One node's value split around its exercise decision.
///
/// The value is `hold`, raised to `floor` by a holder put, then capped by an
/// issuer call, plus `cashflow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeClaim {
    /// Value of continuing to hold, before any exercise and excluding the
    /// payments made at this node.
    pub hold: f64,
    /// Expected recovery contribution already included in `hold`, discounted
    /// to this node over the next interval. Absent without explicit default.
    pub recovery: Option<f64>,
    /// Holder's exercise value: the claim is worth at least this.
    pub floor: Option<f64>,
    /// Issuer's call right: the claim is redeemed at the cap price once the
    /// held value exceeds it by more than the friction.
    pub cap: Option<CallCap>,
    /// Payments made at this node whatever the exercise decision.
    pub cashflow: f64,
}

impl NodeClaim {
    /// A claim with no exercise right, worth exactly `value`.
    ///
    /// # Arguments
    ///
    /// * `value` - Node value in the instrument's value units.
    #[must_use]
    pub fn settled(value: f64) -> Self {
        Self {
            hold: value,
            recovery: None,
            floor: None,
            cap: None,
            cashflow: 0.0,
        }
    }

    /// The node's value with the exercise decision taken at this node alone.
    #[must_use]
    pub fn value(&self) -> f64 {
        self.decision().1 + self.cashflow
    }

    /// Pointwise action and claim value before current contractual payments.
    pub(crate) fn decision(&self) -> (&'static str, f64) {
        let value = self.floor.map_or(self.hold, |floor| self.hold.max(floor));
        if let Some(cap) = self.cap
            && value > cap.price + cap.friction
        {
            return ("call", cap.price);
        }
        (if value > self.hold { "put" } else { "hold" }, value)
    }
}

/// Reusable scratch buffers for [`resolve_level_with_scratch`].
#[derive(Debug, Default)]
pub(crate) struct LevelResolveScratch {
    floors: Vec<f64>,
    prices: Vec<f64>,
    frictions: Vec<f64>,
}

/// Resolve the exercise decisions of one lattice level using caller-owned scratch
/// buffers (zero heap allocations across steps even on exercise levels).
pub(crate) fn resolve_level_with_scratch(
    claims: &[NodeClaim],
    values: &mut [f64],
    scratch: &mut LevelResolveScratch,
) -> Result<()> {
    if claims.len() != values.len() {
        return Err(finstack_quant_core::Error::Validation(
            "one value slot is required per tree claim".into(),
        ));
    }
    let mut any_floor = false;
    let mut all_floor = !claims.is_empty();
    let mut any_cap = false;
    let mut all_cap = !claims.is_empty();
    for claim in claims {
        checked_node(claim.hold)?;
        checked_node(claim.cashflow)?;
        if let Some(floor) = claim.floor {
            checked_node(floor)?;
        }
        if let Some(cap) = claim.cap {
            checked_node(cap.price + cap.friction)?;
        }
        let has_floor = claim.floor.is_some();
        let has_cap = claim.cap.is_some();
        any_floor |= has_floor;
        all_floor &= has_floor;
        any_cap |= has_cap;
        all_cap &= has_cap;
    }
    if !any_floor && !any_cap {
        for (value, claim) in values.iter_mut().zip(claims) {
            *value = checked_node(claim.hold + claim.cashflow)?;
        }
        return Ok(());
    }

    for (value, claim) in values.iter_mut().zip(claims) {
        *value = claim.hold;
    }
    if any_floor {
        if all_floor {
            scratch.floors.clear();
            scratch.floors.extend(claims.iter().filter_map(|c| c.floor));
            smoothed_max(values, &scratch.floors);
        } else {
            for (value, claim) in values.iter_mut().zip(claims) {
                if let Some(floor) = claim.floor {
                    *value = value.max(floor);
                }
            }
        }
    }
    if any_cap {
        if all_cap {
            scratch.prices.clear();
            scratch.frictions.clear();
            for claim in claims {
                if let Some(cap) = claim.cap {
                    scratch.prices.push(cap.price);
                    scratch.frictions.push(cap.friction);
                }
            }
            smoothed_call(values, &scratch.prices, &scratch.frictions);
        } else {
            for (value, claim) in values.iter_mut().zip(claims) {
                if let Some(cap) = claim.cap
                    && *value > cap.price + cap.friction
                {
                    *value = cap.price;
                }
            }
        }
    }
    for (value, claim) in values.iter_mut().zip(claims) {
        *value = checked_node(*value + claim.cashflow)?;
    }
    Ok(())
}

/// Resolve the exercise decisions of one lattice level.
///
/// When every node of the level carries a put floor, or every node carries a
/// call cap, the decision is taken with [`smoothed_max`] or
/// [`smoothed_call`], which correct the exercise kink between adjacent nodes
/// and, for a call with friction, the jump in value at its threshold. A level
/// whose nodes do not share the right has no boundary to locate and keeps
/// each node's own [`NodeClaim::value`] rule. A level with no exercise right
/// resolves to `hold + cashflow` at every node.
///
/// # Arguments
///
/// * `claims` - The level's claims ordered by state on a uniformly spaced
///   level, in the instrument's value units.
/// * `values` - Receives the resolved node values in the same order and
///   units; must have the same length as `claims`.
///
/// # Errors
///
/// Rejects mismatched lengths and nonfinite claims, exercise thresholds or values.
pub fn resolve_level(claims: &[NodeClaim], values: &mut [f64]) -> Result<()> {
    resolve_level_with_scratch(claims, values, &mut LevelResolveScratch::default())
}

/// State handed to a [`TreeValuator`] at one lattice node.
///
/// The short-rate tree supplies the rate at every node. The rates-credit
/// tree supplies the rate, hazard and discount factor at interior nodes
/// and only the step and spread at maturity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeState {
    /// Time step index (0 to N)
    pub step: usize,
    /// Option-adjusted spread the tree is being priced at, in basis points
    /// (continuously compounded). Zero for trees priced without a spread.
    pub oas_bp: f64,
    /// Short rate at this node as a decimal annual rate
    pub interest_rate: Option<f64>,
    /// Hazard rate (default intensity) at this node as a decimal annual rate
    pub hazard_rate: Option<f64>,
    /// Discount factor over the interval starting at this node
    pub df: Option<f64>,
}

/// Validate a tree OAS quote and convert basis points to an annual decimal spread.
///
/// # Arguments
///
/// * `oas_bp` - Finite signed spread in basis points, including fractional bp.
/// * `basis` - Continuous or periodic spread quote basis. Simple compounding
///   is supported only for the underlying rate.
///
/// # Errors
///
/// Rejects unsupported bases, nonfinite inputs or loss of a nonzero spread.
pub fn tree_oas_rate(oas_bp: f64, basis: Compounding) -> Result<f64> {
    if basis == Compounding::Simple {
        return Err(finstack_quant_core::Error::Validation(
            "tree OAS requires a continuous or periodic quote basis".into(),
        ));
    }
    Ok(finstack_quant_core::types::Rate::from_bp(oas_bp)?.as_decimal())
}

#[inline]
pub(super) fn checked_node(value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(finstack_quant_core::Error::Validation(
            "non-finite node value during tree induction".into(),
        ))
    }
}

/// Multiplicative factors and transition probabilities for a CRR equity step.
#[derive(Debug, Clone)]
pub struct EvolutionParams {
    /// Annualized lognormal volatility as a decimal.
    pub volatility: f64,
    /// Gross multiplicative spot factor on an upward move.
    pub up_factor: f64,
    /// Gross multiplicative spot factor on a downward move.
    pub down_factor: f64,
    /// Risk-neutral upward probability in `[0, 1]`.
    pub prob_up: f64,
    /// Risk-neutral downward probability, equal to `1 - prob_up`.
    pub prob_down: f64,
}

impl EvolutionParams {
    /// Create evolution parameters for a single equity factor (CRR model).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the implied risk-neutral
    /// probability falls outside `[0, 1]` or any factor is non-positive (which
    /// happens for extreme combinations of `vol`, `drift`, `dt`). Release builds
    /// must enforce this — silent arbitrage in lattice probabilities is a
    /// production hazard.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Annualized volatility in decimal units.
    /// * `risk_free_rate` - Continuously compounded annual decimal rate used to compute the risk-neutral drift.
    /// * `dividend_yield` - Continuously compounded annual dividend yield in decimal units.
    /// * `dt` - Positive time-step width in year-fraction units.
    pub fn equity_crr(
        volatility: f64,
        risk_free_rate: f64,
        dividend_yield: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<Self> {
        if !volatility.is_finite()
            || volatility < 0.0
            || !risk_free_rate.is_finite()
            || !dividend_yield.is_finite()
            || !dt.is_finite()
            || dt <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CRR evolution requires finite inputs with volatility >= 0 and dt > 0 \
                 (got vol={volatility}, r={risk_free_rate}, q={dividend_yield}, dt={dt})"
            )));
        }
        let u = (volatility * dt.sqrt()).exp();
        let d = 1.0 / u;
        let spread = u - d;
        // Guard: if vol*sqrt(dt) is so small that u ≈ d (spread underflows to 0),
        // the probability formula produces 0/0 = NaN.  Catch it explicitly
        // before the division so the error message is descriptive.
        if spread < 1e-14 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CRR evolution is degenerate: u ≈ d (spread = {spread:.3e}). \
                 vol·√dt = {:.3e} is too small — increase volatility or time step.",
                volatility * dt.sqrt()
            )));
        }
        let drift = risk_free_rate - dividend_yield;
        let p = ((drift * dt).exp() - d) / spread;

        if !(0.0..=1.0).contains(&p) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CRR probability p={p:.6} out of bounds [0,1] for vol={volatility}, \
                 r={risk_free_rate}, q={dividend_yield}, dt={dt:.3e}"
            )));
        }
        if !(u > 0.0 && d > 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CRR up/down factors must be positive: u={u}, d={d}"
            )));
        }

        Ok(Self {
            volatility,
            up_factor: u,
            down_factor: d,
            prob_up: p,
            prob_down: 1.0 - p,
        })
    }

    /// Recompute the risk-neutral branch probabilities for a different (per-step)
    /// drift, keeping the up/down factors fixed.
    ///
    /// The up/down factors of the CRR lattice depend only on
    /// `volatility` and `dt`, so re-deriving the parameters with a new drift
    /// leaves the node grid unchanged and the lattice recombining; only the
    /// branch probabilities vary. This lets a pricer drive each step's drift
    /// from the same per-step forward rate it uses for discounting, keeping the
    /// tree's stock forward consistent with a non-flat discount curve
    /// (martingale property holds step by step).
    ///
    /// # Arguments
    ///
    /// * `drift` - Net continuously compounded risk-neutral annual drift as a decimal, such as the step's forward rate minus dividend yield.
    /// * `dt` - Finite positive step width in years; the same width used to construct the spatial factors.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the implied
    /// probabilities for the new drift fall outside `[0, 1]` (same checks as
    /// [`EvolutionParams::equity_crr`]).
    pub fn with_drift(&self, drift: f64, dt: f64) -> finstack_quant_core::Result<Self> {
        // Passing the drift as the rate with q = 0 reproduces the same net
        // drift; up/down factors depend only on (volatility, dt) and are identical.
        Self::equity_crr(self.volatility, drift, 0.0, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(hold: f64, floor: Option<f64>, cap: Option<CallCap>, cashflow: f64) -> NodeClaim {
        NodeClaim {
            hold,
            recovery: None,
            floor,
            cap,
            cashflow,
        }
    }

    #[test]
    fn exercise_rights_cannot_mask_invalid_claims() {
        let mut values = [0.0];
        for invalid in [
            claim(f64::NAN, Some(1.0), None, 0.0),
            claim(1.0, Some(f64::NAN), None, 0.0),
            claim(
                2.0,
                None,
                Some(CallCap {
                    price: 1.0,
                    friction: f64::INFINITY,
                }),
                0.0,
            ),
            claim(f64::MAX, None, None, f64::MAX),
        ] {
            assert!(resolve_level(&[invalid], &mut values).is_err());
        }
        assert!(resolve_level(&[], &mut values).is_err());
    }

    #[test]
    fn resolve_level_matches_the_node_rule_away_from_an_exercise_boundary() {
        let cap = Some(CallCap {
            price: 100.0,
            friction: 0.0,
        });
        // Every node is called, then every node is held: no boundary in either level.
        for holds in [[104.0, 103.0, 102.0, 101.0], [99.0, 98.0, 97.0, 96.0]] {
            let claims: Vec<NodeClaim> = holds
                .iter()
                .map(|&hold| claim(hold, Some(90.0), cap, 2.5))
                .collect();
            let mut values = vec![0.0; claims.len()];
            resolve_level(&claims, &mut values).unwrap();
            for (value, claim) in values.iter().zip(&claims) {
                assert_eq!(value.to_bits(), claim.value().to_bits());
            }
        }
        // A claim with no exercise right resolves to its value unchanged.
        let settled = [NodeClaim::settled(1.25), NodeClaim::settled(-3.5)];
        let mut values = [0.0; 2];
        resolve_level(&settled, &mut values).unwrap();
        assert_eq!(values, [1.25, -3.5]);
    }

    #[test]
    fn resolve_level_corrects_only_the_nodes_beside_a_frictionless_boundary() {
        let cap = Some(CallCap {
            price: 100.0,
            friction: 0.0,
        });
        let claims: Vec<NodeClaim> = [103.0, 101.0, 99.0, 97.0]
            .iter()
            .map(|&hold| claim(hold, None, cap, 0.0))
            .collect();
        let mut values = vec![0.0; claims.len()];
        resolve_level(&claims, &mut values).unwrap();
        // The boundary sits midway between nodes 1 and 2 with a rise of 2:
        // each takes back 2 * (1/2) / 24 against the plain minimum.
        assert_eq!(values[0], 100.0);
        assert!((values[1] - (100.0 + 1.0 / 24.0)).abs() < 1e-12);
        assert!((values[2] - (99.0 + 1.0 / 24.0)).abs() < 1e-12);
        assert_eq!(values[3], 97.0);
    }

    #[test]
    fn resolve_level_spreads_a_friction_call_over_the_cell_and_keeps_the_node_rule_for_mixed_rights()
     {
        let frictional = Some(CallCap {
            price: 100.0,
            friction: 0.5,
        });
        let with_friction: Vec<NodeClaim> = [103.0, 100.4, 99.0]
            .iter()
            .map(|&hold| claim(hold, None, frictional, 1.0))
            .collect();
        let mut values = vec![0.0; 3];
        resolve_level(&with_friction, &mut values).unwrap();
        // The threshold 100.5 is crossed just before node 1, so nearly half
        // of that node's cell is called: its value falls from the node rule's
        // 101.4 towards the called 101.0. Node 0 is called and node 2 held.
        assert!((values[0] - 101.0).abs() < 0.01, "{}", values[0]);
        assert!(values[1] > 100.9 && values[1] < 101.2, "{}", values[1]);
        assert_eq!(values[2], 100.0);

        let mixed = [
            claim(95.0, Some(98.0), None, 0.0),
            claim(99.0, None, None, 0.0),
        ];
        let mut values = [0.0; 2];
        resolve_level(&mixed, &mut values).unwrap();
        assert_eq!(values, [98.0, 99.0]);
    }

    /// W-07: equity_crr with vol·√dt underflowing to 0 must return a descriptive
    /// "degenerate" error, not silently NaN-poison the probability.
    #[test]
    fn test_w07_equity_crr_degenerate_vol_sqrt_dt_returns_descriptive_error() {
        // vol so small that vol * sqrt(dt) underflows to 0 in f64
        let epsilon_vol = 5e-162; // * sqrt(0.01) = 5e-163 → underflows
        let dt = 0.01_f64;
        let err = EvolutionParams::equity_crr(epsilon_vol, 0.05, 0.0, dt)
            .expect_err("equity_crr with degenerate vol should fail");
        let msg = err.to_string();
        assert!(
            msg.contains("degenerate"),
            "equity_crr degenerate error must mention 'degenerate', got: {msg}"
        );
    }

    #[test]
    fn crr_evolution_satisfies_probability_invariants() {
        let crr = EvolutionParams::equity_crr(0.2, 0.05, 0.01, 0.25).expect("valid CRR params");
        assert!(crr.up_factor > 1.0);
        assert!(crr.down_factor < 1.0);
        assert!((crr.up_factor * crr.down_factor - 1.0).abs() < 1e-12);
        assert!(crr.prob_up >= 0.0 && crr.prob_up <= 1.0);
        assert!(crr.prob_down >= 0.0 && crr.prob_down <= 1.0);
        assert!((crr.prob_up + crr.prob_down - 1.0).abs() < 1e-12);
    }

    #[test]
    fn evolution_params_crr_rejects_unstable_params() {
        // dt large enough relative to vol that drift kicks p out of [0, 1].
        // Combined with extreme drift, the implied probability falls below zero
        // (or above one) — release builds must surface this rather than silently
        // produce an arbitrage-violating tree.
        let result = EvolutionParams::equity_crr(0.05, 5.0, 0.0, 1.0);
        assert!(
            result.is_err(),
            "CRR with extreme drift/vol/dt must error, not silently corrupt the tree"
        );
    }
}
