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

/// An instrument's payments and exercise rights at each node of a lattice.
///
/// The valuator states the claim and the lattice takes the decision: at one
/// node with [`NodeClaim::value`], or across a whole level with
/// [`resolve_level`], which corrects the exercise kink between nodes.
pub trait TreeValuator: Send + Sync {
    /// The claim at a terminal node (maturity).
    ///
    /// An unconditional payoff is the claim's `cashflow`; a right that can
    /// still be exercised at maturity is its `floor` or `cap`.
    ///
    /// # Arguments
    ///
    /// * `state` - Terminal step, time, index and original spread quote used
    ///   to place contractual cashflows on the final grid date.
    ///
    /// # Errors
    ///
    /// Propagates the valuator's node-valuation failure.
    fn claim_at_maturity(&self, state: &NodeState) -> Result<NodeClaim>;

    /// The claim at an intermediate node, given the discounted expected
    /// continuation value from child nodes.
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
    ) -> Result<NodeClaim>;
}

/// How often an issuer calls over one exercise interval, as a yearly rate that
/// moves continuously with the held value.
///
/// With `x` the held value less the call price, the continuously compounded
/// call rate is
///
/// ```text
/// b(x) = base * 2^(min(x, 0) / discount_halving)
/// rate = b(x) + (max(x, 0) / premium_scale)^2
/// ```
///
/// A premium shrinks as the issuer calls, so above the call price the chance of
/// a call solves `dx/dt = -rate * x` exactly over `exposure`. The claim's value
/// then never falls as its held value rises. Below the call price `b(x)` is
/// held at its value for the node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CallRate {
    /// Continuously compounded calls per year when the held value equals the
    /// call price; nonnegative.
    pub base: f64,
    /// Premium over the call price, in value units, that adds a rate of one per
    /// year. Twice the premium adds four times the rate. Positive.
    pub premium_scale: f64,
    /// Discount to the call price, in value units, that halves `base`. Positive.
    pub discount_halving: f64,
    /// Years of call exposure this one decision covers; nonnegative.
    pub exposure: f64,
}

impl CallRate {
    /// Chance that the claim is still outstanding after `exposure`.
    fn uncalled(&self, premium: f64) -> f64 {
        let base = self.base * (premium.min(0.0) / self.discount_halving).exp2();
        let decay = (-base * self.exposure).exp();
        let elapsed = if base > 0.0 {
            -(-2.0 * base * self.exposure).exp_m1() / (2.0 * base)
        } else {
            self.exposure
        };
        let scaled = premium.max(0.0) / self.premium_scale;
        decay / (1.0 + 2.0 * scaled * scaled * elapsed).sqrt()
    }

    fn is_valid(&self) -> bool {
        self.base.is_finite()
            && self.base >= 0.0
            && self.premium_scale.is_finite()
            && self.premium_scale > 0.0
            && self.discount_halving.is_finite()
            && self.discount_halving > 0.0
            && self.exposure.is_finite()
            && self.exposure >= 0.0
    }
}

/// How an issuer uses a call right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CallExercise {
    /// Call with certainty once the held value exceeds the call price by more
    /// than `friction`.
    Threshold {
        /// Excess over the call price, in value units, required before the
        /// issuer calls; zero for a frictionless call.
        friction: f64,
    },
    /// Call with a chance that rises continuously with the held value.
    Rate(CallRate),
}

/// An issuer's right to redeem a claim at a fixed price.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CallCap {
    /// Redemption price in the claim's value units.
    pub price: f64,
    /// Rule deciding whether the issuer calls at this node.
    pub exercise: CallExercise,
}

impl CallCap {
    /// Chance that the issuer calls at this node: zero or one under
    /// [`CallExercise::Threshold`], in between under [`CallExercise::Rate`].
    ///
    /// # Arguments
    ///
    /// * `held` - Claim value if it is not called, after any holder put and
    ///   excluding payments made at the node, in the units of `price`.
    #[must_use]
    pub fn call_probability(&self, held: f64) -> f64 {
        match self.exercise {
            CallExercise::Threshold { friction } => {
                f64::from(u8::from(held > self.price + friction))
            }
            CallExercise::Rate(rate) => 1.0 - rate.uncalled(held - self.price),
        }
    }

    /// Claim value once the issuer's decision is taken at this node alone.
    fn redeem(&self, held: f64) -> f64 {
        match self.exercise {
            CallExercise::Threshold { friction } => {
                if held > self.price + friction {
                    self.price
                } else {
                    held
                }
            }
            CallExercise::Rate(rate) => {
                let premium = held - self.price;
                self.price + rate.uncalled(premium) * premium
            }
        }
    }

    fn check(&self) -> Result<()> {
        match self.exercise {
            CallExercise::Threshold { friction } => {
                checked_node(self.price + friction)?;
            }
            CallExercise::Rate(rate) => {
                checked_node(self.price)?;
                if !rate.is_valid() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "tree call rate needs a finite nonnegative base and exposure and \
                         positive finite scales, got {rate:?}"
                    )));
                }
            }
        }
        Ok(())
    }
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
    /// Issuer's call right: the claim is redeemed at the cap price when, or as
    /// often as, the cap's exercise rule says.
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
    #[inline]
    #[must_use]
    pub fn value(&self) -> f64 {
        self.decision().1 + self.cashflow
    }

    fn check(&self) -> Result<()> {
        checked_node(self.hold)?;
        checked_node(self.cashflow)?;
        if let Some(recovery) = self.recovery {
            checked_node(recovery)?;
        }
        if let Some(floor) = self.floor {
            checked_node(floor)?;
        }
        if let Some(cap) = self.cap {
            cap.check()?;
        }
        Ok(())
    }

    /// Validate every callback component before applying pointwise exercise.
    pub(crate) fn checked_value(&self) -> Result<f64> {
        self.check()?;
        checked_node(self.value())
    }

    /// Claim value after any holder put and before the issuer's decision.
    #[inline]
    pub(crate) fn held(&self) -> f64 {
        self.floor.map_or(self.hold, |floor| self.hold.max(floor))
    }

    /// Pointwise action and claim value before current contractual payments.
    ///
    /// A [`CallExercise::Rate`] call takes no yes-or-no decision: the action
    /// stays "hold" or "put" and the value blends the call price and the held
    /// value by [`CallCap::call_probability`].
    #[inline]
    pub(crate) fn decision(&self) -> (&'static str, f64) {
        let held = self.held();
        let action = if held > self.hold { "put" } else { "hold" };
        let Some(cap) = self.cap else {
            return (action, held);
        };
        let called = matches!(cap.exercise, CallExercise::Threshold { friction } if held > cap.price + friction);
        (if called { "call" } else { action }, cap.redeem(held))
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
    let mut all_threshold = !claims.is_empty();
    for claim in claims {
        claim.check()?;
        let has_floor = claim.floor.is_some();
        let threshold = matches!(
            claim.cap,
            Some(CallCap {
                exercise: CallExercise::Threshold { .. },
                ..
            })
        );
        any_floor |= has_floor;
        all_floor &= has_floor;
        any_cap |= claim.cap.is_some();
        all_threshold &= threshold;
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
        if all_threshold {
            scratch.prices.clear();
            scratch.frictions.clear();
            for claim in claims {
                if let Some(CallCap {
                    price,
                    exercise: CallExercise::Threshold { friction },
                }) = claim.cap
                {
                    scratch.prices.push(price);
                    scratch.frictions.push(friction);
                }
            }
            smoothed_call(values, &scratch.prices, &scratch.frictions);
        } else {
            for (value, claim) in values.iter_mut().zip(claims) {
                if let Some(cap) = claim.cap {
                    *value = cap.redeem(*value);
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
/// [`CallExercise::Threshold`] call, the decision is taken with
/// [`smoothed_max`] or [`smoothed_call`], which correct the exercise kink
/// between adjacent nodes and, for a call with friction, the jump in value at
/// its threshold. A level whose nodes do not share the right, or whose calls
/// follow a [`CallExercise::Rate`], has no boundary to locate and keeps each
/// node's own [`NodeClaim::value`] rule. A level with no exercise right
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
/// A terminal state retains its genuine centered coordinates and original
/// spread quote. Only a departing state has interval rates and factors.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeState {
    /// Time step index (0 to N)
    pub step: usize,
    /// Stored node index within this level.
    pub index: usize,
    /// Model years from the prepared origin.
    pub time: f64,
    /// Centered rate factor, in decimal rate or log-rate units according to the model.
    pub centered: Option<f64>,
    /// Centered hazard factor on a joint lattice, absent on a rates-only lattice.
    pub centered_hazard: Option<f64>,
    /// Original signed spread quote in fractional basis points.
    pub oas_bp: f64,
    /// Compounding convention of the spread quote.
    pub oas_basis: Option<Compounding>,
    /// Applied continuous annual decimal shift, absent at maturity.
    pub shift: Option<f64>,
    /// Compounding convention of the departing base rate.
    pub base_basis: Option<Compounding>,
    /// Unshifted base discount for the departing interval.
    pub base_df: Option<f64>,
    /// Short rate at this node as a decimal annual rate
    pub interest_rate: Option<f64>,
    /// Hazard rate (default intensity) at this node as a decimal annual rate
    pub hazard_rate: Option<f64>,
    /// Discount factor over the interval starting at this node
    pub df: Option<f64>,
}

impl NodeState {
    /// Condition a discounted continuation on survival over the departing interval.
    ///
    /// # Arguments
    ///
    /// * `continuation` - Signed child expectation discounted to this node, before
    ///   default recovery and current payments.
    /// * `dt` - Positive interval length in model years on the intensity clock.
    pub fn survival_weighted(&self, continuation: f64, dt: f64) -> Result<f64> {
        let hazard = self
            .hazard_rate
            .filter(|h| h.is_finite() && *h >= 0.0)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("missing or invalid departing hazard".into())
            })?;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "invalid survival interval".into(),
            ));
        }
        checked_node(continuation)?;
        let integrated = checked_node(hazard * dt)?;
        if continuation == 0.0 || integrated < 700.0 {
            return Ok(continuation * (-integrated).exp());
        }
        // A survival factor below the normal range can still give a material PV.
        Ok(
            finstack_quant_core::math::scale_mul_exp(continuation.abs(), -integrated)?
                .copysign(continuation),
        )
    }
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

/// Continuous decimal rate that a spread quoted on `basis` adds to one node.
///
/// # Arguments
///
/// * `continuous_rate` - The node's continuously compounded decimal annual rate.
/// * `spread` - Decimal annual spread on `basis`, as [`tree_oas_rate`] gives it.
/// * `basis` - Compounding of the spread quote.
///
/// # Errors
///
/// Rejects nonfinite inputs and a spread that takes the periodic rate to minus
/// 100% a period or below.
pub fn tree_oas_shift(continuous_rate: f64, spread: f64, basis: Compounding) -> Result<f64> {
    if basis == Compounding::Simple {
        return Err(finstack_quant_core::Error::Validation(
            "tree OAS requires a continuous or periodic quote basis".into(),
        ));
    }
    basis.continuous_spread_shift(continuous_rate, spread)
}

/// A constant spread over the short rate of a lattice, as quoted.
///
/// The spread is added to each node's short rate on its own compounding, so a
/// periodic quote moves the continuous rate by a slightly different amount at
/// each rate level ([`tree_oas_shift`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LatticeSpread {
    /// Spread in basis points on `compounding`.
    pub bp: f64,
    /// Compounding of the quote; continuous or periodic.
    pub compounding: Compounding,
    /// Part of the spread that a second lattice factor already discounts, as a
    /// continuously compounded decimal rate. The short rate moves by the rest.
    pub in_factor: f64,
}

impl LatticeSpread {
    /// A continuously compounded spread carried by the short rate alone.
    ///
    /// # Arguments
    ///
    /// * `bp` - Spread in basis points, negative or positive.
    #[must_use]
    pub const fn continuous(bp: f64) -> Self {
        Self {
            bp,
            compounding: Compounding::Continuous,
            in_factor: 0.0,
        }
    }

    /// Whether the short rate moves by the same amount at every node.
    #[must_use]
    pub fn is_constant(&self) -> bool {
        self.compounding == Compounding::Continuous || self.bp == 0.0
    }

    /// Continuous decimal rate added to a node's short rate.
    ///
    /// # Arguments
    ///
    /// * `short_rate` - The node's continuously compounded decimal short rate.
    ///
    /// # Errors
    ///
    /// Rejects simple compounding, nonfinite inputs and a spread that takes the
    /// periodic rate to minus 100% a period or below.
    pub fn shift(&self, short_rate: f64) -> Result<f64> {
        let quoted = tree_oas_rate(self.bp, self.compounding)?;
        Ok(tree_oas_shift(short_rate, quoted, self.compounding)? - self.in_factor)
    }
}

/// Evaluate the entire signed discounted expectation before narrowing its scale.
pub(super) fn discounted_expectation<const N: usize>(
    df: f64,
    terms: [(f64, f64); N],
) -> Result<f64> {
    use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
    if !df.is_finite()
        || df <= 0.0
        || terms
            .iter()
            .any(|&(p, v)| !(0.0..=1.0).contains(&p) || !v.is_finite())
        || (terms.iter().map(|t| t.0).sum::<f64>() - 1.0).abs() > 8.0 * f64::EPSILON
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid tree discount, probability or child value".into(),
        ));
    }
    let mut sum = 0.0;
    let mut correction = 0.0;
    let mut exact = false;
    for (p, value) in terms {
        let product = p * value;
        let next = sum + product;
        exact |= (!product.is_normal() && p != 0.0 && value != 0.0) || !next.is_finite();
        correction += p.mul_add(value, -product)
            + if sum.abs() >= product.abs() {
                (sum - next) + product
            } else {
                (product - next) + sum
            };
        sum = next;
    }
    let result = df.mul_add(sum, df * correction);
    if !exact && result.is_normal() {
        return Ok(result);
    }
    scaled_float_sum(
        terms
            .into_iter()
            .flat_map(|(p, v)| ScaledFloat::new(p).mul_exact(ScaledFloat::new(v))),
    )?
    .mul_scaled(ScaledFloat::new(df))
    // Only the complete expectation is rounded to binary64. An extreme
    // lognormal-rate tail can discount even a positive coupon below half
    // a subnormal unit. Such a continuation rounds to zero at the callback
    // boundary, while the separately checked interval DF stays positive.
    .to_f64()
}

/// Arriving trinomial spacing for a constant-noise OU interval.
pub(super) fn ou_spacing(sigma: f64, kappa: f64, dt: f64) -> Result<f64> {
    let dx = crate::rates::hull_white::ou_transition_std_dev(kappa, sigma, dt)? * 3.0_f64.sqrt();
    if !dx.is_finite() || dx <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "invalid OU lattice spacing".into(),
        ));
    }
    Ok(dx)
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

/// Resolve the two strict support distances. Near a shared boundary use
/// (a²-b²)/(a+|b|), with the original inputs before step rounding.
pub(super) fn crr_weights(
    volatility: f64,
    horizon: f64,
    steps: usize,
    carry: Option<(f64, f64)>,
    growth: f64,
) -> Result<(f64, f64, f64)> {
    let dt = horizon / steps as f64;
    let a = volatility * dt.sqrt();
    let b = carry.map_or(growth, |(r, q)| (r - q) * dt);
    let invalid = || {
        finstack_quant_core::Error::Validation(
            "degenerate CRR spacing or net growth outside strict stochastic support".into(),
        )
    };
    if !a.is_finite() || !b.is_finite() || a <= 0.0 {
        return Err(invalid());
    }
    let mut gap = a - b.abs();
    if gap.abs() <= 16.0 * f64::EPSILON * a {
        use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
        let h = rational(horizon)? / rational(steps as f64)?;
        let sigma = rational(volatility)?;
        let drift = match carry {
            Some((r, q)) => (rational(r)? - rational(q)?) * &h,
            None => rational(growth)?,
        };
        let slack = &sigma * &sigma * h - &drift * &drift;
        gap = rational_to_f64(&(slack / (rational(a)? + rational(b.abs())?)))?;
    }
    if gap <= 0.0 {
        return Err(invalid());
    }
    let (minus, plus) = if b < 0.0 { (a - b, gap) } else { (gap, a + b) };
    let log_diff = |x: f64| (-(-x).exp_m1()).ln();
    let normalizer = log_diff(2.0 * a);
    let up = -minus + log_diff(plus) - normalizer;
    let down = log_diff(minus) - normalizer;
    let small = up.min(down);
    if !small.is_finite() || small >= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "unresolved CRR probability".into(),
        ));
    }
    let p = small.exp();
    Ok(if up < down {
        (p, 1.0 - p, small)
    } else {
        (1.0 - p, p, small)
    })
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
        Self::from_growth(volatility, dt, Some((risk_free_rate, dividend_yield)), 0.0)
    }

    /// Build CRR factors using the actual net log growth of this interval.
    ///
    /// # Arguments
    ///
    /// * `volatility` - Positive annualized decimal lognormal volatility.
    /// * `dt` - Positive width in model years fixing the stock spacing.
    /// * `growth` - Dimensionless net log growth including financing, yield and any survival adjustment.
    pub fn crr_step(volatility: f64, dt: f64, growth: f64) -> Result<Self> {
        Self::from_growth(volatility, dt, None, growth)
    }

    fn from_growth(
        volatility: f64,
        dt: f64,
        carry: Option<(f64, f64)>,
        growth: f64,
    ) -> Result<Self> {
        let a = volatility * dt.sqrt();
        let (prob_up, prob_down, _) = crr_weights(volatility, dt, 1, carry, growth)?;
        let up_factor = a.exp();
        let down_factor = (-a).exp();
        if !up_factor.is_finite() || up_factor <= down_factor || prob_up <= 0.0 || prob_down <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(
                "degenerate CRR stock factors or unresolved probability".into(),
            ));
        }
        Ok(Self {
            volatility,
            up_factor,
            down_factor,
            prob_up,
            prob_down,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discounted_expectation_rounds_only_after_discounting() -> Result<()> {
        // The weighted child is half the least positive binary64 unit.
        // Ties-to-even rounds this to zero. Doubling restores one unit
        // exactly if the weighted value has not already been rounded.
        let children = [(0.5, f64::from_bits(1)), (0.5, 0.0)];
        assert_eq!(discounted_expectation(1.0, children)?.to_bits(), 0);
        assert_eq!(discounted_expectation(2.0, children)?.to_bits(), 1);
        Ok(())
    }

    fn claim(hold: f64, floor: Option<f64>, cap: Option<CallCap>, cashflow: f64) -> NodeClaim {
        NodeClaim {
            hold,
            recovery: None,
            floor,
            cap,
            cashflow,
        }
    }

    /// `2 * ln(1 + 0.01 * exp(-r / 2))` at 4%, and at a top node of a lognormal
    /// lattice, where it is smaller than any number can hold.
    #[test]
    fn unresolved_periodic_spread_errors_at_an_extreme_rate() {
        let shift = |rate, spread| tree_oas_shift(rate, spread, Compounding::SEMI_ANNUAL);
        assert!((shift(0.04, 0.02).unwrap() - 0.019_508_517_785_560_85).abs() < 1e-15);
        assert!(shift(1_500.0, 0.02).is_err());
        assert!(shift(1_500.0, -0.1).is_err());
        assert!(shift(1_500.0, f64::NAN).is_err());
        assert!(shift(f64::INFINITY, 0.02).is_err());
        assert!(shift(0.0, -2.0).is_err());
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
                    exercise: CallExercise::Threshold {
                        friction: f64::INFINITY,
                    },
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
            exercise: CallExercise::Threshold { friction: 0.0 },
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
            exercise: CallExercise::Threshold { friction: 0.0 },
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
            exercise: CallExercise::Threshold { friction: 0.5 },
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

    /// Chances from `(base, premium_scale, discount_halving, premium, exposure)`,
    /// evaluated offline from the closed form at 60 digits and confirmed by a
    /// 20,000-step Runge-Kutta integration of `dx/dt = -rate * x`.
    #[test]
    fn call_rate_probability_matches_offline_values() {
        for (base, premium_scale, discount_halving, premium, exposure, expected) in [
            (0.25, 0.5, 4.0, 2.0, 0.25, 0.678_166_131_775_581),
            (0.25, 0.5, 4.0, 0.0, 1.0, 0.221_199_216_928_595_13),
            (0.25, 0.5, 4.0, -6.0, 0.5, 0.043_231_839_897_343_43),
            (0.0, 0.5, 4.0, 1.5, 0.125, 0.445_299_803_774_770_9),
            (2.5, 0.5, 1.0, 40.0, 0.25, 0.987_479_214_200_475_4),
            (0.25, 0.5, 4.0, -90.0, 1.0, 0.000_000_042_146_847_623),
        ] {
            let cap = CallCap {
                price: 100.0,
                exercise: CallExercise::Rate(CallRate {
                    base,
                    premium_scale,
                    discount_halving,
                    exposure,
                }),
            };
            let actual = cap.call_probability(100.0 + premium);
            assert!((actual - expected).abs() < 1e-14, "{actual} vs {expected}");
        }
    }

    /// Below the call price the value can rise faster than the held value,
    /// because a par call also becomes more likely. The steepest slope is the
    /// maximum of `exp(-u) * (1 + u * ln(7.5 / u))`, 1.4606, for the largest
    /// `base * exposure` of 7.5 used here: 0.0292 per 0.02 step.
    #[test]
    fn call_rate_value_is_continuous_and_never_falls_as_the_held_value_rises() {
        for exposure in [0.0, 1.0 / 365.0, 0.25, 3.0] {
            for premium_scale in [0.01, 0.5, 50.0] {
                let cap = Some(CallCap {
                    price: 100.0,
                    exercise: CallExercise::Rate(CallRate {
                        base: 2.5,
                        premium_scale,
                        discount_halving: 1.25,
                        exposure,
                    }),
                });
                let values: Vec<f64> = (0..=4000)
                    .map(|i| claim(60.0 + 0.02 * f64::from(i), None, cap, 0.0).value())
                    .collect();
                for pair in values.windows(2) {
                    let rise = pair[1] - pair[0];
                    assert!(rise > -1e-12, "{exposure} {premium_scale} {rise}");
                    assert!(rise < 0.029_3, "{exposure} {premium_scale} {rise}");
                }
            }
        }
    }

    #[test]
    fn resolve_level_blends_each_rate_call_on_its_own_node() {
        let rate = CallRate {
            base: 0.25,
            premium_scale: 0.5,
            discount_halving: 4.0,
            exposure: 0.25,
        };
        let cap = |exercise| {
            Some(CallCap {
                price: 100.0,
                exercise,
            })
        };
        let claims = [
            claim(102.0, None, cap(CallExercise::Rate(rate)), 1.0),
            claim(99.0, Some(100.0), cap(CallExercise::Rate(rate)), 1.0),
            claim(94.0, None, cap(CallExercise::Rate(rate)), 1.0),
        ];
        let mut values = [0.0; 3];
        resolve_level(&claims, &mut values).unwrap();
        for (value, claim) in values.iter().zip(&claims) {
            assert_eq!(value.to_bits(), claim.value().to_bits());
        }
        // Offline: 100 + 2 * (1 - 0.678166131775581) plus the payment of 1.
        assert!((values[0] - 101.643_667_736_448_84).abs() < 1e-12);
        // The put lifts the claim to the call price, where a call changes nothing.
        assert_eq!(values[1], 101.0);
        assert_eq!(claims[0].decision().0, "hold");
        assert_eq!(claims[1].decision().0, "put");

        for invalid in [
            CallRate { base: -0.1, ..rate },
            CallRate {
                premium_scale: 0.0,
                ..rate
            },
            CallRate {
                discount_halving: f64::NAN,
                ..rate
            },
            CallRate {
                exposure: f64::INFINITY,
                ..rate
            },
        ] {
            let invalid = claim(102.0, None, cap(CallExercise::Rate(invalid)), 0.0);
            assert!(resolve_level(&[invalid], &mut [0.0]).is_err());
        }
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
