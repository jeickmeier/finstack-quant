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
| [`binomial_tree.rs`](binomial_tree.rs) | `BinomialTree` (Leisen-Reimer by default, or CRR) with `price_american` and the node-level `price_at_nodes` |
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

Single-factor trees are O(N²) in time and O(N) in memory; the two-factor
lattice is O(N³) in time and O(N²) in memory.

## Binomial trees

`BinomialTree` is a Leisen-Reimer lattice with a built-in vanilla payoff. Odd
step counts use Peizer-Pratt inversion (O(1/N²) convergence). Even counts
invert the binomial tail exactly, so a European price equals Black-Scholes.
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
let tree = BinomialTree::new(201);
assert_eq!(tree.steps, 201);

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

`BinomialTree::new(steps)` records the literal count. Pricing checks that the
count is positive and that the events land on exact lattice nodes.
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
Greeks are finite differences owned by
the instrument pricers, not the lattice.

Vanilla option entry points require positive finite spot and strike.
Cash-dividend pricing keeps `dividend_yield` active: the escrowed
dividend reserve uses `exp(-(r-q)(t_div-t))`, and the stock component evolves
with carry `r-q`. Continuous yield must exclude the separately scheduled cash
payments. This matches the reserve convention in
[QuantLib's escrowed dividend adjustment](https://github.com/lballabio/QuantLib/blob/master/ql/methods/finitedifferences/utilities/escroweddividendadjustment.cpp).

## Short-rate trees

| Model | Dynamics | Vol convention | Negative rates | Mean reversion |
|-------|----------|----------------|----------------|----------------|
| Ho-Lee | `dr = θ(t)dt + σdW` | Normal (rate units) | Yes | Not supported — breaks lattice recombination; use `HullWhiteTree` |
| Black-Derman-Toy | `d(ln r) = θ(t)dt + σdW` | Lognormal (proportional) | No | Not supported (binomial); a non-zero κ is rejected |
| Black-Karasinski | `d(ln r) = [θ(t) − κ·ln r]dt + σdW` | Lognormal (proportional) | No | Required, κ > 0 (trinomial) |

The lattice is chosen by `ShortRateModel`, never by the value of κ.
Calibration uses Arrow-Debreu forward induction to reproduce the input discount
curve exactly at every step. Black-Karasinski is a trinomial
tree in `x = ln r`, reusing the Hull-White trinomial geometry
(spacing `σ√(3dt)`, width cap with edge branch switching, per-node
mean-reverting probabilities) with a Brent solve on the per-step additive shift
in `x`.

```rust
use finstack_quant_models::trees::short_rate_tree::{ShortRateTree, ShortRateTreeConfig};

// Ho-Lee, 100 steps, 80 bp normal vol. Or: ShortRateTreeConfig::bdt(100, 0.20),
// ShortRateTreeConfig::black_karasinski(100, 0.20, 0.03)
let config = ShortRateTreeConfig::ho_lee(100, 0.008);
let mut tree = ShortRateTree::new(config);
tree.calibrate(discount_curve, time_to_maturity)?;

let rate = tree.rate_at_node(10, 3)?;
```

`ShortRateTreeConfig` fields: `steps`, `model` (`ShortRateModel::HoLee`,
`::BlackDermanToy` or `::BlackKarasinski`), `volatility`, `mean_reversion`
(must be `0.0` for Ho-Lee and BDT, positive for Black-Karasinski),
`compounding` (`Compounding::{Continuous, Simple, SEMI_ANNUAL, QUARTERLY,
MONTHLY}` — Bloomberg's lognormal OAS model uses `Simple`), and
`curve_fit_tolerance_bp`. Constructors `ho_lee`, `bdt` and `black_karasinski`
set consistent defaults; `Default` is Ho-Lee with `DEFAULT_NORMAL_VOL = 0.01`.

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

The OAS is an explicit `oas_bp` argument (basis points) of `price`; it shifts
every node's discounting rate and reaches the valuator as `NodeState::oas_bp`.

## Hull-White tree

Two-phase construction: build the lattice in auxiliary x-space where
`x(t) = r(t) − α(t)`, then calibrate `α(t)` by forward induction against the
discount curve.

```text
dr(t) = [θ(t) − κr(t)]dt + σdW(t)
dx(t) = −κx(t)dt + σdW(t)
```

Level spacing is `dx_i = σ√(3·dt_{i-1})`, matching the variance of the step
arriving at level `i`. Mean reversion normally limits the width, but a sharp
drop in volatility or time step can expand the next level. Calibration
checks the extreme child indices, cumulative count of all nodes (at most
10,000,000) and live storage (at most 512,000,000 bytes) before allocating
the node arrays.

For a five-year unit zero-coupon bond with a holder put at year 2.5,
pass the put time to calibration and use its exact step on rollback.

```rust
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_max;
use finstack_quant_models::trees::tree_framework::NodeClaim;

let config = HullWhiteTreeConfig::new(0.03, 0.01, 100);
let tree = HullWhiteTree::calibrate(config, discount_curve, 5.0, &[2.5])?;
let put_step = tree.step_at_time(2.5)?;
let exercise = vec![0.95; tree.num_nodes(put_step)];
let terminal = vec![1.0; tree.num_nodes(tree.num_steps())];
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
a uniform grid. `HullWhiteTreeConfig::with_volatility` supplies a
right-continuous piecewise-constant schedule. Each interior volatility
knot becomes a grid point so no transition straddles a change.

| Parameter | Typical range |
|-----------|---------------|
| `kappa` | 0.01-0.10 |
| `sigma` | 0.005-0.015 (50-150 bp normal) |
| `steps` | 50-200 (cost is O(n²)) |

## Two-factor rates + credit tree

`RatesCreditTree` models the risk-free short rate and the credit hazard rate
jointly. Each factor is independently calibrated by Arrow-Debreu forward
induction — the rate factor to the discount curve (Ho-Lee style θ adjustment),
the hazard factor to the hazard curve's survival probabilities. Correlated
Bernoulli coupling produces four joint probabilities per node with
`cov = ρ√(var_r · var_h)`.

Node hazards pass through `max(raw, 0.0)` in both the forward recursion and the
backward induction, which is what makes them exact duals and lets the lattice
reproduce the survival curve as the valuator sees it.

```rust
use finstack_quant_models::trees::two_factor_rates_credit::{RatesCreditConfig, RatesCreditTree};

let config = RatesCreditConfig {
    steps: 100,
    rate_vol: 0.01,
    hazard_vol: 0.02,
    correlation: 0.3,
    rate_mean_reversion: 0.0,
    hazard_mean_reversion: 0.0,
};
let mut tree = RatesCreditTree::new(config);
tree.calibrate(&conditional_targets)?; // RatesCreditCalibrationTargets
let steps = tree.get_config().steps;
```

Configuration is immutable after construction. `get_config()` returns a shared
reference; construct and calibrate a new tree to change volatility, mean
reversion, correlation, or the number of steps. This keeps sampled paths and
backward induction consistent with the fitted curves.

`RatesCreditConfig::default()` is deterministic in **both** factors
(`rate_vol = hazard_vol = 0.0`). The lattice still reprices the discount and
survival curves exactly; it just carries no diffusion. A stochastic default
would let `..Default::default()` silently price optionality the caller never
asked for. `resolve_rates_credit_config` is the single mapping from an
instrument's pricing overrides to this config.

**Mean-reversion limit.** `calibrate` rejects `rate_mean_reversion` or
`hazard_mean_reversion` above `KAPPA_MAX = 0.15`. Discount-curve repricing
stays exact for any κ, but the fixed-geometry binomial lattice collapses the
conditional variance of the factor as κ grows, degrading option values for
callable bonds and term loans. **The binding quantity is `κ·T`, not `κ`:** at
κ = 0.15 the lattice edge retains at most 44% of its intended variance over 5
years and none beyond `T = 1/κ ≈ 6.7` years, where the up-probability clamps to
0 or 1 and those nodes — degenerate Bernoulli marginals carrying no correlation
— drop the configured correlation entirely. `KAPPA_MAX` is therefore a coarse
guard, not a proof of accuracy: read `rate_variance_retention()`,
`hazard_variance_retention()`, and `hazard_floor_saturation()` after
calibration for what the configured `(κ, σ, T, steps)` actually produced. Use
`HullWhiteTree` when κ·T approaches 1.

Other accessors: `max_feasible_correlation(ttm)`, `rate_at_node`,
`hazard_at_node`, `recovery_rate`, `conditional_discount_factors`, and
`price_with_node_coupons::<V: TreeValuator>`.

## State variables

The short-rate and rates-credit trees pass a `NodeState` to the valuator.
The equity tree handles its own vanilla payoff directly.

| Field | Meaning | Set by |
|-------|---------|--------|
| `step` | Time-step index | `ShortRateTree`, `RatesCreditTree` |
| `oas_bp` | Option-adjusted spread in basis points | `ShortRateTree`, `RatesCreditTree` |
| `interest_rate` | Short rate | `ShortRateTree` and interior nodes of `RatesCreditTree` |
| `hazard_rate` | Default intensity | `RatesCreditTree` interior nodes |
| `df` | Discount factor over the interval starting at the node | `RatesCreditTree` interior nodes |

The optional fields are `Option<f64>`; a tree leaves the ones it does not
model as `None`.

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
4. For CRR evolution, use `EvolutionParams::equity_crr` and `with_drift`
   to check risk-neutral probabilities.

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
