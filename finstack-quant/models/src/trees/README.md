# models::trees

Lattice pricing for instruments with early exercise or path-dependent state:
equity binomial trees, curve-calibrated short-rate trees, a Hull-White
trinomial tree for Bermudan swaptions, and a two-factor correlated rate/hazard
lattice for credit-risky callables.

Each lattice owns its backward induction. The short-rate and credit trees
use `TreeValuator` to supply the instrument payoff and exercise policy.

## Position in the stack

Depends on `finstack_quant_core` for `MarketContext`, the `Discounting` trait,
`HazardCurve`, `PiecewiseConstantCurve`, and `math::time_grid`, and on
[`models::closed_form`](../closed_form/) — `binomial_tree.rs` uses
`closed_form::d1_d2` to feed the Leisen-Reimer Peizer-Pratt inversion. Consumed by the
instrument pricers listed under
[Usage in the codebase](#usage-in-the-codebase).

Python and WASM reach the lattices through instrument pricers. A tree
capture returns a `TreeDataset` from the pricing run, with node, edge and
event tables. See [the capture module](../capture/tree.rs) for field units.

## Layout

| Path | Contents |
|------|----------|
| [`tree_framework.rs`](tree_framework.rs) | `TreeValuator`, `NodeState`, `tree_oas_rate`, evolution parameters, exercise-boundary resolution |
| [`state_price.rs`](state_price.rs) | Scaled Arrow–Debreu propagation and log discount residuals for one-factor rate trees |
| [`binomial_tree.rs`](binomial_tree.rs) | `BinomialTree` (Leisen-Reimer by default, or CRR) with `price_american` and the node-level `price_at_nodes` |
| [`dividends.rs`](dividends.rs) | Dated payments, ex claims and ACT/365F node placement |
| [`short_rate_tree/`](short_rate_tree/) | `ShortRateTree`: Ho-Lee, Black-Derman-Toy, Black-Karasinski |
| [`hull_white_tree.rs`](hull_white_tree.rs) | `HullWhiteTree`: 1-factor trinomial in auxiliary x-space |
| [`two_factor_rates_credit/`](two_factor_rates_credit/) | `RatesCreditTree`: correlated rate + hazard 2D lattice (`calibration.rs`, `sampling.rs`, `pricing.rs`) |

## The valuator trait

```text
TreeValuator
  ├─ claim_at_maturity(&NodeState)
  └─ claim_at_node(&NodeState, continuation_value, dt)
```

`TreeValuator` owns the instrument: terminal payoff, and the per-node decision
(hold vs. exercise, cap/floor, coupon accrual); it requires `Send + Sync`.
Each tree owns its lattice — state evolution and backward-induction
orchestration — and exposes its own inherent pricing methods; there is no
trait over the trees.

| Tree | Pricing entry point |
|------|-----------------------------|
| `ShortRateTree` | `price(spread, &valuator)` |
| `RatesCreditTree` | `price_with_node_coupons(spread, &valuator, &node_coupons)` |
| `BinomialTree` | `price_american` / `price_at_nodes` (option payoffs built in) |

Calibrated trees price over the horizon they were calibrated to. `spread`
is the option-adjusted spread as a `LatticeSpread`: basis points on a continuous
or periodic compounding. Zero basis points price on the calibrated curve.

`HullWhiteTree` exposes `backward_induction` and `bond_price` accessors
instead, because swaption pricing needs the calibrated tree's internals
directly.

## Model comparison

| Model | Branching | Factors | Calibration target | Primary use |
|-------|-----------|---------|--------------------|-------------|
| `BinomialTree` | Binomial | 1 (equity) | None (parametric) | American / Bermudan equity and commodity options |
| `ShortRateTree` | Binomial (Ho-Lee, BDT) or trinomial (Black-Karasinski) | 1 (short rate) | Discount curve | Callable/putable bonds, term loans, OAS |
| `HullWhiteTree` | Trinomial | 1 (short rate) | Discount curve | Bermudan swaptions, mean reversion beyond the binomial limit |
| `RatesCreditTree` | Binomial × binomial | 2 (rate + hazard) | Discount + hazard curves | Credit-risky bonds and loans with embedded options |

A stochastic equity tree rolls back in O(N²) time with O(N) live values.
Calibrated rate lattices also store fitted rows, so their storage depends
on the sum of the row widths. Joint binary rollback with two active axes
uses O(N³) time and O(N²) live values.

## Binomial trees

`BinomialTree` is a Leisen-Reimer lattice with a built-in vanilla payoff. Odd
step counts use the Peizer-Pratt approximation. Even counts invert a binomial
tail to center the finite tree on the European Black-Scholes target.
Event dates decide the parity: a dividend halfway to expiry needs an even
count. `BinomialTree::crr` builds a Cox-Ross-Rubinstein lattice instead.

```rust
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_models::trees::binomial_tree::{BinomialTree, LatticeExercise};

let params = OptionMarketParams {
    spot: 100.0,
    strike: 100.0,
    rate: 0.05,
    volatility: 0.20,
    time_to_expiry: 1.0,
    dividend_yield: 0.02,
    option_type: OptionType::Put,
};

// Leisen–Reimer takes the specified positive count, odd or even.
let tree = BinomialTree::new(201, 25_000)?;
assert_eq!(tree.steps(), 201);

let american = tree.price_american(&params, &[])?;
let european = tree.price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[])?;
assert!(american >= european - 1e-9); // early exercise never destroys value

use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
let request = CaptureRequest {
    paths: None,
    tree: Some(TreeWindow::default()),
};
let (price, capture) = with_capture(Some(&request), || tree.price_american(&params, &[]))?;
let lattice = capture.and_then(|data| data.tree).expect("priced lattice");
assert_eq!(lattice.total_steps, 201);
assert_eq!(lattice.nodes.len(), 15); // levels 0 through 4
assert_eq!(lattice.root_value, Some(price));
# Ok::<(), finstack_quant_core::Error>(())
```

The retained nodes and edges come from the same rollback as the price.
At level `step`, node `index` has that many up moves. Its outgoing edges
lead to indices `index` and `index + 1` on the next level. A zero-volatility
lattice reports `leisen_reimer_deterministic` with one state per level.
A window starting after the root still reports the original root price.
Its final visible row keeps the actual
continuation and exercise decisions even when later levels are omitted.

`spot` and `exercise_value` are ex-dividend. At a dividend transfer,
`cum_spot` records the underlying before payment. `cum_exercise_value`
is populated when the contract permits pre-dividend exercise. A decision
of `exercise_cum` means this right was optimal. A strict improvement over
continuation triggers exercise, and ties are displayed as `hold`.

For a registered equity or commodity option, `root_value` is the per-unit
premium. The reported `quantity` includes the commodity multiplier. For
listed futures options the state is the futures quote, `quantity` includes
the position sign, contracts and multiplier, and the pre-scenario value is
`(root_value - reference_price) * quantity` with zero reference for
premium-paid positions. Scenario adjustments are reported in valuation
provenance. The normal futures lattice uses additive moves, including
negative prices. Fixed-date cash settlement uses an analytic price and
produces no lattice.

`BinomialTree::new(steps, budget)` takes a positive literal count and
positive node budget. Pricing checks the total node count, including the
terminal level, and requires exact event placement.
The ordinary rollback uses two rows. When a terminal wing exceeds the
direct recurrence's numerical range, the lattice centers each row in log
spot and combines the weighted continuation values in log space.
In that case each edge retains `log_probability`, the log weight before
discounting. A rare branch can contribute to the price even if the linear
probability rounds to zero. For positive child values, use
`exp(log_probability + ln(child_value))` to recover the weighted value.
Live rights, reserve and rollback buffers are limited to 512,000,000 bytes.
`price_american` takes a cash-dividend schedule `&[(time_in_years, amount)]`
(empty for none); `price_at_nodes(&params, exercise, &dividends)` takes
prepared lattice nodes, where `LatticeExercise::Bermudan(&nodes)` lists the
ex-dividend exercise nodes (an empty slice is European).
The instrument pricer owns finite-difference Greeks.

Vanilla pricing requires positive finite spot and strike. With escrowed
cash, volatility applies to the risky component and `dividend_yield` is
the residual continuous yield. The reserve at time t for an ex claim J
at time e is `J exp(-(r-q)(e-t))`. The stock component has carry `r-q`.

Use `price_with_reserve` to declare the spot and expiry phases and include
cash reserved at expiry for later ex dates through the common horizon.
`LatticeExercise::Phased` orders cum rights before ex rights at a transfer.
`price_with_schedule` takes an identified dividend schedule qualified by
the owner. It discounts each gross payment to its ex date before combining
claims and checks exact placement using ACT/365F day counts. Payments may
fall after the reserve horizon.

## Short-rate trees

| Model | Dynamics | Vol convention | Negative rates | Mean reversion |
|-------|----------|----------------|----------------|----------------|
| Ho-Lee | `dr = θ(t)dt + σdW` | Normal (rate units) | Yes | Not supported — breaks lattice recombination; use `HullWhiteTree` |
| Black-Derman-Toy | `d(ln r) = θ(t)dt + σdW` | Lognormal (proportional) | No | Not supported (binomial); a non-zero κ is rejected |
| Black-Karasinski | `d(ln r) = [θ(t) − κ·ln r]dt + σdW` | Lognormal (proportional) | No | Required, κ > 0 (trinomial) |

Select the lattice with `ShortRateModel`. Calibration propagates
Arrow-Debreu prices and independently replays the fitted discounts within
the declared curve error limit. Ho-Lee fits an additive shift. BDT and
Black-Karasinski require strictly decreasing discount targets and fit a
log-rate shift. The Black-Karasinski trinomial spacing is the exact
conditional OU standard deviation times √3. The outer branches switch
inward when the centered mean displacement reaches the width threshold.
Zero volatility gives one state per level.

```rust
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};

// Ho-Lee, 100 steps, 80 bp normal vol. Or: ShortRateTreeConfig::bdt(100, 0.20),
// ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03)
let config = ShortRateTreeConfig::ho_lee(100, 0.008);
let mut tree = ShortRateTree::new(config);
tree.calibrate(discount_curve, time_to_maturity)?;

let rate = tree.rate_at_node(10, 3)?;
```

The `ho_lee`, `bdt` and `black_karasinski` constructors set model-specific
parameters and continuous compounding. Use `with_compounding` for another
supported quote basis. Review `curve_fit_tolerance_bp`, `max_pricing_nodes`
and `max_calibration_work` before calibration.

`calibrate` takes `(&dyn Discounting, time_to_maturity)` and rejects
`steps == 0`, a non-finite/non-positive horizon, or any non-finite/non-positive
curve discount target. All three models enforce `curve_fit_tolerance_bp`.
`price` rolls back over the calibrated horizon; a different horizon requires recalibration.
Ho-Lee and binomial BDT use equal up/down probabilities; the drift lives in
the calibrated node rates.

**Volatility conventions differ by model** and are not interchangeable:
Ho-Lee σ is absolute (50-150 bp, i.e. 0.005-0.015); BDT σ is proportional
(15-30%, i.e. 0.15-0.30). Convert with
`finstack_quant_models::volatility::convert_atm_volatility`.

**Node ordering differs by model.** Ho-Lee: node 0 is the *lowest* rate.
BDT (binomial): node 0 is the *highest* rate (`α·u^(n-1)`).
Black-Karasinski (trinomial): node 0 is the lowest (`j = −j_max`).

The original `LatticeSpread` quote reaches the valuator in `oas_bp` and
`oas_basis`. The locally applied continuous decimal rate shift is `shift`.
The final level has a centered state and no departing rate or discount.

## Hull-White tree

Two-phase construction: build the lattice in auxiliary x-space where
`x(t) = r(t) − α(t)`, then calibrate `α(t)` by forward induction against the
discount curve.

```text
dr(t) = [θ(t) − κr(t)]dt + σdW(t)
dx(t) = −κx(t)dt + σdW(t)
```

For positive volatility the arriving spacing is √3 times the exact
conditional OU standard deviation for that interval. A zero volatility
interval contracts the existing centered states deterministically.
Calibration checks child indices, cumulative node count and live storage
before allocating the node arrays. Only continuous base compounding is
supported.

For a five-year unit zero-coupon bond with a holder put at year 2.5,
pass the put time to calibration and use its exact step on rollback.

```rust
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_max;
use finstack_quant_models::trees::tree_framework::NodeClaim;

let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
let tree = HullWhiteTree::calibrate(config, discount_curve, 5.0, &[2.5])?;
let put_step = tree.step_at_time(2.5)?;
let exercise = vec![0.95; tree.num_nodes(put_step)?];
let terminal = vec![1.0; tree.num_nodes(tree.num_steps())?];
let price = tree.backward_induction(&terminal, |step, continuation, observed| {
    if step == put_step {
        if let Some(nodes) = observed {
            for (node, &hold) in nodes.iter_mut().zip(continuation.iter()) {
                node.set_claim(NodeClaim { floor: Some(0.95), ..NodeClaim::settled(hold) });
            }
        }
        smoothed_max(continuation, &exercise);
    }
    Ok(())
})?;
```

`backward_induction` requires one terminal value per node at the final
level. Its callback updates the discounted continuation values in place,
one complete level at a time. When capture includes the level, the third
argument supplies the matching node rows so the owner can record the
pointwise decision before smoothing. Failed node bond lookups and callback
errors stop rollback. `bond_price` requires a finite maturity at or
after the chosen node and positive finite curve discounts. `step_at_time` requires a finite exact grid
match. With scalar volatility and no mandatory times, `calibrate` builds
a uniform grid. Use `HullWhiteTreeConfig::scheduled` for supplies a
right-continuous piecewise-constant schedule. Each interior volatility
knot becomes a grid point so no transition straddles a change.
Use `calibrate_grid` with the owner's frozen grid to preserve event times
across same-origin risk runs. `backward_induction_with_spread` discounts
once and passes the continuous shifts to the level callback.

| Parameter | Typical range |
|-----------|---------------|
| `kappa` | 0.01-0.10 |
| `sigma` | 0.005-0.015 (50-150 bp normal) |
| `steps` | 50-200 (cost is O(n²)) |

## Two-factor rates + credit tree

`RatesCreditTree` models the risk-free rate and default intensity jointly.
The owner supplies conditional discount factors at all grid dates, local
integrated hazards for each interval and the recovery fraction. The rate
marginal fits the discount factors. The floored hazard marginal fits the
conditional losses. Calibration and rollback use the same floored values.
When both axes are active, the joint Bernoulli probabilities match the
specified conditional innovation correlation.

```rust
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditTree,
};

let targets = RatesCreditCalibrationTargets {
    times: vec![0.0, 0.5, 1.0],
    discount_factors: vec![1.0, 0.98, 0.95],
    integrated_hazards: vec![0.01, 0.02],
    recovery_rate: 0.4,
};
let mut tree = RatesCreditTree::new(RatesCreditConfig {
    steps: 2,
    rate_vol: 0.01,
    hazard_vol: 0.005,
    correlation: Some(0.3),
    ..Default::default()
});
tree.calibrate(&targets)?;
assert_eq!(tree.time_grid()?, targets.times);
# Ok::<(), finstack_quant_core::Error>(())
```

Configuration is immutable after construction. `get_config()` returns a shared
reference; construct and calibrate a new tree to change volatility, mean
reversion, correlation, or the number of steps. This keeps sampled paths and
backward induction consistent with the fitted curves.

`RatesCreditConfig::default()` sets both volatilities to zero and
correlation to `None`. Set the volatilities explicitly for stochastic
pricing. `resolve_rates_credit_config` maps instrument pricing overrides
to these parameters.

A positive volatility activates a centered binary factor. A zero volatility
uses one state per row. Supply correlation only for two active factors.
Calibration checks the extrema of each row against the strict Bernoulli
bounds and exposes both ends of the intersection via `feasible_correlation()`.
The minimum conditional variance retained on an active axis is the smallest
`4p(1-p)` over departing nodes. Calibration rejects unsupported transitions,
insufficient retention and excessive intensity floor mass before publication.

A sampled state carries its centered factor coordinates. `departing()`
returns the interval rates, discount and default terms and fails at maturity.
Use `checkpoint()` to resume the same seed, base path and leg on the same
calibration. Recalibration invalidates old checkpoints.

`NodeCoupon` carries the parent ordinal, fixing, two deposit endpoints,
payment and separate index and coupon accruals. The owner excludes exactly
that cash settlement from ordinary payments. The joint unit claim adds full
coupon cash to continuation before the product applies fixing-period survival.

## State variables

The short-rate and rates-credit trees pass a `NodeState` to the valuator.
The equity tree handles its own vanilla payoff directly.

| Field | Meaning |
|-------|---------|
| `step`, `index`, `time` | Zero-based level and stored node index, model years from origin |
| `centered` | Centered rate factor in decimal or log-rate units |
| `centered_hazard` | Centered hazard factor on the joint lattice |
| `oas_bp`, `oas_basis` | Original spread in basis points and its compounding convention |
| `interest_rate`, `base_basis` | Annual decimal short rate and its quote convention |
| `hazard_rate` | Annual decimal intensity on the joint lattice |
| `base_df` | Unshifted interval discount factor |
| `shift` | Applied annual continuous decimal spread |
| `df` | Shifted interval discount factor used for continuation |

The terminal level retains the centered factors and original spread quote.
Departing rates, factors and shift are absent at maturity.

## Usage in the codebase

| Instrument | Model | Location |
|------------|-------|----------|
| American / Bermudan equity options | `BinomialTree::new` (Leisen-Reimer) | `instruments/equity/equity_option/pricing/black.rs` |
| Commodity options | `BinomialTree::new` (Leisen-Reimer) | `instruments/commodity/commodity_spot_option/types.rs` |
| Callable / putable bonds | `ShortRateTree`, `RatesCreditTree`, `HullWhiteTree` | `instruments/fixed_income/bond/pricing/tree/` |
| Term loans | `ShortRateTree`, `RatesCreditTree` | `instruments/fixed_income/term_loan/pricing/tree_engine.rs` |
| Bermudan swaptions | `HullWhiteTree::calibrate` | `instruments/rates/swaption/` |
| Convertible bonds | CRR binomial `EvolutionParams`: `tree` (default, jump to zero with recovery) or `tsiveriotis_fernandes` (split cash/equity discounting) | [Convertible pricing](../../../valuations/fixed-income/src/convertible/pricing/) |

## Serialization

Tree models and their configuration types are runtime-only and implement
neither `Serialize` nor `Deserialize`. They are constructed on demand during
pricing and are not part of any persistent JSON schema. If persistence is ever
needed (scenario storage, calibration caching), add serde to the configuration
structs (`EvolutionParams`) only and keep the runtime engine
types non-serializable.

## Performance

- Complexity as tabulated above; step-count guidance: 50 for fast estimates,
  100-200 for production, 200+ for high precision.
- `NodeState` is a plain `Copy` struct, so the inner loop does no hashing or
  allocation.
- Parallel Greeks, node-value caching, and SIMD are deliberately deferred to
  keep the engine simple and deterministic.

## Verification

```bash
mise run rust-test-filter -- finstack-quant-models trees::
mise run rust-lint-crate -- finstack-quant-models

# Dedicated lattice benchmark.
mise run rust-bench-crate -- finstack-quant-models tree_pricing
```

## Adding a tree model

1. Declare the module in [`mod.rs`](mod.rs). Give the tree a pricing
   method that owns its lattice geometry, node evolution and discounting.
2. For built-in vanilla exercise, see `BinomialTree::price_at_nodes` in
   [`binomial_tree.rs`](binomial_tree.rs). For instrument-defined payoffs,
   follow [`ShortRateTree::price`](short_rate_tree/pricing.rs). Construct a
   `NodeState` at each node and pass it to the valuator.
3. Keep calibrated node state private. Test calibration against the input
   discount curve and test the actual pricing method with a known payoff.
4. For CRR evolution, use `EvolutionParams::equity_crr` for flat inputs or
   `EvolutionParams::crr_step` with the actual interval net log growth.

## References

- Cox, J., Ross, S. & Rubinstein, M. (1979). "Option Pricing: A Simplified
  Approach." *Journal of Financial Economics*, 7(3), 229-263.
- Ho, T. & Lee, S. (1986). "Term Structure Movements and Pricing Interest Rate
  Contingent Claims." *Journal of Finance*, 41(5), 1011-1029.
- Boyle, P. (1986). "Option Valuation Using a Three-Jump Process."
  *International Options Journal*, 3, 7-12.
- Black, F., Derman, E. & Toy, W. (1990). "A One-Factor Model of Interest Rates
  and Its Application to Treasury Bond Options." *Financial Analysts Journal*,
  46(1), 33-39.
- Black, F. & Karasinski, P. (1991). "Bond and Option Pricing when Short Rates
  are Lognormal." *Financial Analysts Journal*, 47(4), 52-59.
- Hull, J. & White, A. (1994). "Numerical Procedures for Implementing Term
  Structure Models I: Single-Factor Models." *Journal of Derivatives*, 2(1),
  7-16.
- Tsiveriotis, K. & Fernandes, C. (1998). "Valuing Convertible Bonds with
  Credit Risk." *Journal of Fixed Income*, 8(2), 95-102.
- Leisen, D. & Reimer, M. (1996). "Binomial Models for Option Valuation —
  Examining and Improving Convergence." *Applied Mathematical Finance*, 3(4),
  319-346.
- Hull, J. (2018). *Options, Futures, and Other Derivatives* (10th ed.),
  ch. 31.

Full bibliography with stable anchors: [docs/REFERENCES.md](../../../../docs/REFERENCES.md).
