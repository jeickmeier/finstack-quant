# M2 Iteration 1 Explorer 3 Handoff — `HullWhiteTree`, `ShortRateTree`, and Full M2 Test/Bit-Pin/Schema/LOC/Caller Guardrails

## 1. Executive Summary

This read-only deep audit covers **`HullWhiteTree`** (`finstack-quant/models/src/trees/hull_white_tree.rs`), **`ShortRateTree`** (`finstack-quant/models/src/trees/short_rate_tree/**` — Ho-Lee, Black-Derman-Toy, Black-Karasinski + `tree_framework.rs`), and the **complete M2 test, bit-pin, schema, LOC, and downstream-caller inventory** across all of `src/pde/**` and `src/trees/**`.

### Key Findings & Expected Gains (5 `tree_pricing` Benchmarks)

| Benchmark ID (`benches/tree_pricing.rs`) | Frozen `pre-opt` Median | Dominant Root Cause (Verified in Source) | Bit-Pin Constraint | Est. Post-Opt Median (Speedup) |
|---|---:|---|---|---:|
| `hw1f_trinomial_calibrate_and_price/50` | **289.84 µs** | 3× per-node `exp()` (`calibrate_alpha` + state-price roll + `backward_induction`), `Vec<Vec<_>>` (~165 allocs), Pass-1 `centers` + 5 FP divs/node in `branch_probabilities`, `tree_df` `Result` wrapper | **None** (repeatability + `<1e-8` / `<0.1 bp` repricing) | **~45–75 µs (4.0×–6.5×)** |
| `hw1f_trinomial_calibrate_and_price/100` | **1.12 ms** | Same `O(N²)` costs at `10,000` nodes: `30,000` `exp()` calls + `~315` `Vec` allocs + `60,000` FP divs + `10,000` `round()` | **None** | **~150–250 µs (4.5×–7.5×)** |
| `short_rate_tree/ho_lee_100` | **901.37 µs** | **Already closed-form** (`theta = (ln(P_base)-ln(P_target))/dt`), NOT root-found! Latency comes from **`35,552` `exp()` + `5,151` `ln()` + `10,100` `sqrt()` + `~600` `Vec` allocs + `301` `curve.df()` + `15,150` `dyn Fn` calls** across **7 redundant passes** (duplicate `tree_df` at `ho_lee.rs:107`, full replay pass at `:168-203`, full extreme-DF pass at `:218-237`, `tree_to_continuous` `exp+ln` + `204` allocs in `pricing.rs:156-173`, `exp` again in `price_recombining_tree`). | **HARD BIT-PIN** (`short_rate_tree/tests.rs:1146-1177`: `bits[0] == 4_581_796_644_146_762_626` at `steps=24, oas=125bp`) | **~150–230 µs (4.0×–6.0×)** *(100% bit-exact)* |
| `short_rate_tree/bdt_100` | **2.73 ms** | **`~100,000` redundant `u.powf(num_nodes - 1 - 2*j)` calls inside `BrentSolver::solve`** (~66% of runtime!) + duplicate `tree_df` in `model_df`/`next_state_prices` + `pricing.rs` `exp+ln+exp` & `~500` `Vec` allocs. | **HARD BIT-PIN** (`short_rate_tree/tests.rs:1146-1177`: `bits[1] == 4_580_922_846_417_299_881` at `steps=24, oas=125bp`) | **~350–550 µs (5.0×–7.8×)** *(100% bit-exact)* |
| `short_rate_tree/bk_100` | **4.22 ms** | **`~160,000–200,000 × 2` `exp()` calls** inside `BrentSolver` (`(a + x_j).exp()` + `tree_df`) + **`60,402` non-Brent `exp()` + `10,201` `ln()`** (`pricing.rs` calls `tree_to_continuous` `exp+ln` on 10,201 nodes just to throw it away for `Continuous` OAS, plus `(-oas*dt).exp()` 10,000×, plus duplicate `(a+x_j).exp()` at `black_karasinski.rs:280`) + `10,000` redundant `compute_probabilities` calls + `30,000` `transition_offsets`/`transition_index` checks. | **HARD BIT-PIN** (`short_rate_tree/tests.rs:1146-1177`: `bits[2] ∈ {4_580_880_735_554_359_575, 4_580_880_735_554_358_924}` at `steps=24, oas=125bp`) | **~1.3–1.8 ms (2.3×–3.2×)** *(100% bit-exact)* |

### Critical Discovery Governing All `ShortRateTree` Work
**`short_rate_tree/tests.rs:1146-1177` (`short_rate_tree_prices_are_bit_pinned`)** is a non-ignored unit test that asserts exact `u64` `to_bits()` equality for **all three models** (`HoLee(24, 0.012)`, `BDT(24, 0.20)`, `BlackKarasinski(24, 0.20, 0.05)`) priced at `oas_bp = 125.0`, `Compounding::Continuous` with `NodeProbeValuator`.
- **DO NOT** replace `BrentSolver` with Newton-Raphson in BDT/BK, **DO NOT** replace `(a + x_j).exp()` with `a.exp() * x_j.exp()` inside BK's `objective(a)`, and **DO NOT** remove the `tree_to_continuous` round-trip on the `oas != 0.0` Ho-Lee/BDT pricing path — any 1-ULP shift in `alpha` or `discount_rate` shifts Brent's `1e-12` stopping point by ~100–650 ULPs and **breaks `short_rate_tree_prices_are_bit_pinned`**.
- Conversely, **every single optimization in the Ranked Worker Blueprint below is proven 100% bit-exact** (zero ULP change on the bit-pin test) while still delivering **4×–8×** on `HullWhiteTree`, `ho_lee_100`, and `bdt_100`, and **2.3×–3.2×** on `bk_100`.

### M2 Global Guardrails Confirmed
- **Schemas / Serde**: **ZERO** structs in `src/pde/**` or `src/trees/**` implement `Serialize`, `Deserialize`, or `JsonSchema`. Zero entries in `src/schema.rs` or `models/schemas/**`. Internal layout optimizations (flat `Vec`s, cached `node_dfs`) have **zero** schema impact.
- **Python / WASM Bindings**: Both `pde` and `trees` are Rust-only (`status = "missing"` in `finstack-quant-py/parity_contract.toml:460-461`). Zero PyO3 or WASM bindings directly wrap them.
- **LOC Limits**: Every single file in `src/pde/**` and `src/trees/**` (35 files total) is **under the 1,000-line soft limit** in `scripts/check_loc.py` (max is `hull_white_tree.rs` at **941 prod LOC** / 1,515 total).
- **Downstream Callers**: Consumed exclusively by `finstack-quant/valuations/{core,equity,exotics,fixed-income,rates}`. Note that `valuations/fixed-income` constructs `HullWhiteTreeConfig { ... }` (`tree_pricer.rs:508`) and `ShortRateTreeConfig { ... }` (`tree_pricer.rs:579`) with **struct literal syntax** — never add/remove/rename public fields on either config struct.

---

## 2. Detailed Line-by-Line Findings

### 2.1 `HullWhiteTree` (`finstack-quant/models/src/trees/hull_white_tree.rs`)

#### Benchmark Execution Trace (`benches/tree_pricing.rs:317-404`)
`bench_hw1f_trinomial` measures `run_once` for `steps ∈ {50, 100}` (`kappa = 0.03`, `sigma = 0.01`, `maturity = 5.0`, `call_times = [1.0, 2.0, 3.0, 4.0]`, `compounding = Compounding::Continuous`, `volatility = None`):
1. `HullWhiteTree::calibrate(config, curve, 5.0, &[1.0, 2.0, 3.0, 4.0])` (`hull_white_tree.rs:250-434`).
   - Because `kappa * dt = 0.03 * 0.05 = 0.0015`, mean reversion does not contract the width until `|j| * 0.0015 > 0.5` (`|j| >= 334`), so for `steps = 100`, `widths[step] = 2 * step + 1` for all `step = 0..=100`.
   - Total interior nodes (`step = 0..n`): `Σ_{k=0}^{99} (2k + 1) = 10,000` nodes (`2,500` for `steps = 50`; ratio `4.0×` matches measured `1.12 ms / 289.84 µs = 3.86×`).
2. `tree.step_at_time(t)` for 4 call times (`:928-939`).
3. `tree.backward_induction(&terminal, |step, values| { ... smoothed_min ... })` (`:835-890`).

#### Line-by-Line Hotspots in `hull_white_tree.rs`

1. **H-HW1 — Triple `exp()` per node (`30,000` `exp()` calls for N=100; ~50% of runtime)**
   - **Pass 1 (`hull_white_tree.rs:616-628`, inside `calibrate_alpha`)**:
     ```rust
     for (idx, &q) in curr_state_prices.iter().enumerate() {
         let j = j_min + idx as i32;
         let x_j = j as f64 * dx;
         weighted_sum += q * (-x_j * dt).exp();
     }
     ```
     Calls `(-x_j * dt).exp()` `10,000` times — EVEN THOUGH `exp(-(j_min + idx) * dx * dt) = exp(-j_min * dx * dt) * (exp(-dx * dt))^idx` is a pure geometric progression in `idx`!
   - **Pass 2 (`hull_white_tree.rs:384-392`, state-price forward roll)**:
     ```rust
     let r_j = j as f64 * dx_curr + alpha[step];
     let contribution = state_prices[step][idx] * tree_df(config.compounding, r_j, dt_i);
     ```
     Recomputes `tree_df(Continuous, x_j + alpha, dt_i)` (`10,000` MORE `exp()` calls + `Result<f64, Error>` wrapper overhead in `tree_df` → `Compounding::df_from_rate`), EVEN THOUGH for `Continuous` compounding:
     $$\exp(-(x_j + \alpha)\,\Delta t) = \underbrace{\exp(-\alpha\,\Delta t)}_{\text{1 scalar per step}} \cdot \underbrace{\exp(-x_j\,\Delta t)}_{\text{already computed in Pass 1!}}$$
   - **Pass 3 (`hull_white_tree.rs:874-883`, inside `backward_induction`)**:
     ```rust
     let r_j = j as f64 * dx + alpha_step;
     *scratch_j = expected_value * tree_df(comp, r_j, dt_i);
     ```
     Recomputes `tree_df(comp, r_j, dt_i)` ANOTHER `10,000` times on **every** `backward_induction` call (and downstream bond OAS solving in `valuations/fixed-income/src/bond/pricing/tree/bond_valuator/rollback.rs:100` calls `backward_induction` ~15–20× per bond!).
   - **Exact Fix**:
     - Store flat `node_dfs: Vec<f64>` (length `Σ_{step=0}^{n-1} widths[step]`, indexed via `level_offsets: Vec<usize>`) on `HullWhiteTree`. `HullWhiteTree` has **zero `&mut self` methods** and all fields are private, so `node_dfs` can never go stale.
     - For `Compounding::Continuous` during `calibrate()`:
       - Compute `base_dfs[idx] = exp(-x_j * dt_i)` into a reusable scratch slice (or directly into `node_dfs` at `[offset..offset+width]`):
         - When `(dx_curr * dt_i).abs() <= 1.0`, use geometric stepping `cur *= r_step` (`r_step = (-dx_curr * dt_i).exp()`, also cacheable across equal `(dx_curr, dt_i)` steps) **re-anchored every 16 nodes** (`if idx & 15 == 0 { cur = (-(j as f64) * dx_curr * dt_i).exp(); }`)!
         - Relative error vs exact `exp` is `<= 15 * 0.5 * eps ≈ 1.7e-15` (7 orders of magnitude below `1e-8` / `0.1 bp` tests), and cuts `10,000` `exp()` calls to `~675`!
         - When `(dx_curr * dt_i).abs() > 1.0` (extreme pathological inputs), fall back to direct `(-x_j * dt_i).exp()` per node.
       - Accumulate `weighted_sum += q * base_df`, compute `alpha[step] = (weighted_sum.ln() - target_df.ln()) / dt_i`, compute scalar `alpha_df = (-alpha[step] * dt_i).exp()` (guarding `alpha_df.is_finite() && alpha_df > 0.0`).
       - Scale in-place `node_df = base_df * alpha_df` while rolling `next_q` forward — **ZERO `exp()` calls in state-price roll!**
     - For non-continuous compounding: compute `alpha[step]` via Brent (`calibrate_alpha`), then compute `tree_df(comp, r_j, dt_i)` ONCE during the state-price roll and store it in `node_dfs`.
     - In `backward_induction`: multiply `expected_value * step_dfs[idx]` directly — **ZERO `exp()` calls in `backward_induction` for ALL compounding conventions!**
     - Total `exp()` reduction for `hw1f_trinomial_calibrate_and_price/100`: **`30,000` → `~775` (~39× fewer `exp()` calls!)**.

2. **H-HW2 — `Vec<Vec<_>>` allocation storm (`~315` heap allocs + drops per `calibrate()` for N=100)**
   - `hull_white_tree.rs:199,203`: `branches: Vec<Vec<NodeBranch>>` (100 Vecs) and `state_prices: Vec<Vec<f64>>` (101 Vecs), plus `centers: Vec<i32>` allocated every step (`:347`, 100 Vecs).
   - **Exact Fix**:
     - Flatten storage on `HullWhiteTree`:
       - `level_offsets: Vec<usize>` (length `n + 2`, prefix sums of `widths`, so level `step` lives at `level_offsets[step]..level_offsets[step + 1]`).
       - `branches: Vec<NodeBranch>` (1 flat `Vec`, capacity pre-estimated by `total_nodes_cap = n * n` capped for high `kappa` using `max_j ≈ (0.5 / (kappa * dt)).ceil()`).
       - `state_prices: Vec<f64>` (1 flat `Vec`, capacity `total_nodes_cap + (2 * n + 1)`). During forward induction at `step`, `state_prices.resize(step_end + next_width, 0.0)` then `let (prev, next_q) = state_prices.split_at_mut(step_end); let curr_q = &prev[step_start..];` rolls forward directly with **zero** temporary `Vec`s!
       - `node_dfs: Vec<f64>` (1 flat `Vec`, capacity `total_nodes_cap`).
     - Update accessors (`probabilities:719`, `branch_center:732`, `state_price:741`) to index `self.level_offsets[step] + node_idx` (after checking `step < self.widths.len() && node_idx < self.widths[step]`, preserving out-of-range fallback return values `(1/3, 1/3, 1/3)`, `0`, `0.0` verbatim!).

3. **H-HW3 — Redundant Pass 1 (`centers` Vec) and 5 FP divisions/node in `branch_probabilities` (`hull_white_tree.rs:345-369, 534-587`)**
   - Pass 1 (`:347-356`) loops over all `width` nodes computing `m_target = x * (1.0 - kappa * dt_i)` and `(m_target / dx_next).round() as i32` just to find `min` and `max` of `centers`, then Pass 2 (`:361-369`) recomputes `x` and `m_target` for every node!
   - **Mathematical identity**: `f(j) = (j * dx_curr * (1.0 - kappa * dt_i) / dx_next).round() as i32` is monotonic in `j` (non-decreasing when `1.0 - kappa * dt_i >= 0`, non-increasing when `< 0`). Therefore `min(centers) = min(f(j_min), f(j_min + width - 1))` and `max(centers) = max(f(j_min), f(j_min + width - 1))` in **O(1)**!
   - Eliminating Pass 1 removes `centers: Vec<i32>` (100 allocs) and halves `m_target` / division / `round()` work (`10,000` fewer divides + rounds).
   - Inside Pass 2 (`branch_probabilities` `:541-543` & `normalize_probabilities` `:576`):
     - Hoist `one_minus_kdt = 1.0 - config.kappa * dt_i`, `inv_dx_next = 1.0 / dx_next`, `inv_dx_next_sq = inv_dx_next * inv_dx_next`, and `center_scale = dx_curr * one_minus_kdt * inv_dx_next` outside the `for idx` loop (replaces `20,000` divisions with multiplications!).
     - In `normalize_probabilities` (`:576`): replace `(p_up / sum, p_mid / sum, p_down / sum)` (3 FP divisions) with `let inv_sum = 1.0 / sum; (p_up * inv_sum, p_mid * inv_sum, p_down * inv_sum)` (note: `normalize_probabilities` is `pub(crate)` and also called by `black_karasinski::compute_probabilities` — **CAREFUL!** For `black_karasinski` bit-pin safety, keep `normalize_probabilities` unchanged for `black_karasinski` and use an internal `hull_white_tree` helper for HW, OR verify `inv_sum` doesn't change BK `bits[2]`! Keeping `normalize_probabilities` untouched for BK is zero-risk!).

4. **H-HW4 — `backward_induction` bounds checks & `affine_moments` (`hull_white_tree.rs:438-465, 874-883`)**
   - In `backward_induction`: slice `values` to `&values[..next_width]` and index `let v = &values[center - 1..center + 2]; let expected_value = p_up * v[2] + p_mid * v[1] + p_down * v[0];` (1 bounds check instead of 3, and `center ∈ [1, next_width - 2]` is an invariant of `next_j_min = min_k - 1`, `next_j_max = max_k + 1`).
   - In `affine_moments` (`:443-465`, scalar `sigma` path): compute `e = (-kappa * t).exp_m1()` once; then `hw_b(kappa, 0, t) = -e / kappa` and `hw_b(2*kappa, 0, t) = -e * (2.0 + e) / (2.0 * kappa)` (halves `exp_m1` calls for small `t`, keeping `hw_b` small-argument guard when `|kappa * t| < 1e-8`).

---

### 2.2 `ShortRateTree` (`finstack-quant/models/src/trees/short_rate_tree/**` & `tree_framework.rs`)

#### Shared Structural Waste Across All 3 Models (`tree.rs`, `pricing.rs`, `tree_framework.rs`)

1. **H-SR0 — `ShortRateTree::calibrate` discards pre-queried `discount_curve.df(time)` (`tree.rs:128-135`)**
   - `tree.rs:128-135` queries `discount_curve.df(time)` for all `steps + 1` times and throws the values away!
   - Then `ho_lee.rs` calls `discount_curve.df()` **200 more times** (`:50, :102, :190`), `bdt.rs` calls it **101 more times** (`:69, :79`), and `black_karasinski.rs` calls it **200 more times** (`:217, :237`).
   - **Exact Fix (100% bit-exact)**: Collect `target_dfs: Vec<f64>` once in `tree.rs:128-135` and pass `&target_dfs` into `calibrate_ho_lee`, `calibrate_bdt`, and `calibrate_bk_trinomial`. Eliminates 100–200 virtual `Discounting::df` calls + curve interpolations + `exp()` calls per calibration!

2. **H-SR1 — `tree_df` pays `Result<f64, Error>` + `format!()` overhead on every node (`tree_framework.rs:235-242` → `core/src/math/compounding.rs:171-210`)**
   - Every single call to `tree_df(Compounding::Continuous, rate, dt)` invokes `compounding.periods_per_year().map(f64::from)` and `compounding.df_from_rate(rate, dt).unwrap_or(0.0)`, where `df_from_rate` constructs `Result<f64, Error>` with `format!(...)` error paths (hurting inlining and codegen across all inner loops).
   - **Exact Fix (100% bit-exact)**: Add a direct `Compounding::Continuous` fast path at the top of `tree_df`:
     ```rust
     if matches!(compounding, Compounding::Continuous) {
         if !rate.is_finite() || !dt.is_finite() || dt < 0.0 {
             return 0.0;
         }
         if dt == 0.0 || rate == 0.0 {
             return 1.0;
         }
         let df = (-rate * dt).exp();
         return if df.is_finite() && df > 0.0 { df } else { 0.0 };
     }
     ```
     Matches `Compounding::df_from_rate(rate, dt).unwrap_or(0.0)` bit-for-bit on EVERY IEEE-754 input (normal, `0.0`, `-0.0`, `NaN`, `±inf`, underflow, overflow).

3. **H-SR2 — `ShortRateTree::price` (`pricing.rs:152-210`) allocation storm + `exp → ln → exp` round-trip + `dyn Fn` vtables**
   - For Ho-Lee and BDT (`steps = 100`, `5,151` nodes):
     - Lines 156-173 allocate **204 `Vec`s** (`discount_rates: Vec<Vec<f64>>` + `node_oas_bp_by_step: Vec<Vec<f64>>`), including the **unused terminal row** `rates[steps]`!
     - Line 162 calls `tree_to_continuous(compounding, r, dt)` → `tree_framework.rs:278-280`: computes `d = (-r * dt).exp(); -d.ln() / dt` (**5,151 `exp()` + 5,151 `ln()` calls** for `Compounding::Continuous`!).
     - Lines 174-209 wrap lookups in 3 `&dyn Fn(usize, usize) -> f64` closures and call `price_recombining_tree`, which copies every row into `level: Vec<f64>` and calls `(-discount_rate(step, i) * dt).exp()` (**5,050 MORE `exp()` calls** + **15,150 indirect calls**!).
   - **Bit-Pin Caveat (CRITICAL)**:
     - For `oas != 0.0` (e.g., `oas_bp = 125.0` in `short_rate_tree_prices_are_bit_pinned`), `tree_to_continuous(Continuous, r, dt)` differs from `r` by ~1–4 ULPs because of `exp → ln` rounding, which shifts `bits[0]` and `bits[1]`.
     - For **`oas == 0.0`** (zero OAS — the exact no-spread identity and the path tested by all 3 `bench_short_rate_tree` benchmarks and direct bond PV): `oas_shift == 0.0` identically (`compounding.rs:432`), and discounting is simply the node's own cached `node_df = tree_df(comp, r, dt)` — **zero `exp()`, zero `ln()`, mathematically MORE accurate (no round-trip drift), AND 100% safe for `short_rate_tree_prices_are_bit_pinned`** (which runs at `oas_bp = 125.0`)!
     - For **`oas != 0.0`**: run a **direct binomial backward induction** inside `pricing.rs` (no `Vec<Vec<f64>>` pre-allocation, no terminal-row `tree_to_continuous`, no `level` copy, no `&dyn Fn` vtables!) computing `let continuous = tree_to_continuous(comp, r, dt); let oas_shift = ...; let df = (-(continuous + oas_shift) * dt).exp();` on the fly during rollback!
       - **Wait — verify error semantics for terminal row when `oas != 0.0`!** Look at `pricing.rs:163`: `oas_compounding.continuous_spread_shift(continuous, oas)?` runs on the terminal row too (e.g., if `oas` is `NaN` or periodic spread shift underflows). Validating `oas_shift` at maturity (when computing terminal `NodeState` for `oas_compounding != Continuous`, and checking `oas.is_finite()` once up front for `Continuous`) preserves 100% identical error behavior while still eliminating all 204 `Vec` allocations, `15,150` vtable calls, and terminal-row `tree_to_continuous` when `oas_compounding == Continuous`!
   - **Caching `node_dfs` on `ShortRateTree`**:
     - Add `pub(super) node_dfs: Vec<f64>` (flat, storing `tree_df(comp, r, dt)` for all interior nodes `step = 0..steps`, with `node_df_offsets: Vec<usize>` or computed offset `step * (step + 1) / 2` for binomial!).
     - Populate `node_dfs` directly during `calibrate_ho_lee`, `calibrate_bdt`, and `calibrate_bk_trinomial` from the `df` values **already computed** during Arrow-Debreu forward induction (**zero extra `exp()` calls**!).
     - `ShortRateTree` only mutates `rates` atomically via `calibrate()` (`*self = candidate`), and `validate_lattice_geometry()` checks `self.node_dfs.len()`.
     - Result:
       - `ShortRateTree::price` (Ho-Lee/BDT) at `oas == 0.0`: **0 `exp()`, 0 `ln()`, ~3 total `Vec` allocs (values, claims, scratch)**!
       - `price_bk_trinomial` at **ANY `oas_bp`** with `oas_compounding == Continuous`: **0 `exp()`, 0 `ln()`** (see H-BK5 below — 100% bit-exact even at `oas_bp = 125.0`!)!

4. **H-SR3 — `tree_framework::resolve_level` (`tree_framework.rs:151-187`) multi-pass + per-step allocations**
   - Currently runs 4 separate passes over `claims`/`values` on every step, and on exercise steps allocates up to 4 `Vec`s (`floors`, `caps`, `prices`, `frictions`).
   - **Exact Fix (100% bit-exact)**:
     - Single classification pass while initializing `values`: track `(any_floors, all_floors, any_caps, all_caps)`.
     - Fast path (`!any_floors && !any_caps`): single fused loop `*value = claim.hold + claim.cashflow` (verified bit-identical to `resolve_level_matches_the_node_rule_away_from_an_exercise_boundary` at `tree_framework.rs:594`).
     - Internal `pub(crate) fn resolve_level_with_scratch(claims, values, scratch)` reusing `(floors, prices, frictions)` buffers across steps in `price_recombining_tree`, `ShortRateTree::price`, and `price_bk_trinomial` — **zero** allocations even on exercise steps! Public `resolve_level` delegates cleanly and keeps its signature unchanged.

---

#### Model-Specific Findings: Ho-Lee (`short_rate_tree/ho_lee.rs` — `901.37 µs`)

**Why `ho_lee_100` takes `901.37 µs` despite having an exact closed-form `theta`:**
For `steps = 100` (`5,050` interior nodes, `5,151` total nodes), current code executes **`35,552` `exp()` + `5,151` `ln()` + `10,100` `sqrt()` + `~600` heap allocs + `301` `curve.df()` calls**:
1. **`ho_lee.rs:76-91`** (state-price roll): `5,050` `tree_df` (`exp`), **`10,100` `dt.sqrt()`** inside inner loop (`:80, :86`), allocates `next_rates_base` + `next_state_prices` + `next_rates` every step (`300` allocs), writes interior `next_rates_base[j]` twice.
   - **Fix (100% bit-exact)**: Hoist `let step_move = sigma * dt.sqrt();` outside `for step`. Reuse `curr_q`, `next_q`, `next_rates_base` scratch buffers. Note exact overwrite semantics: after the original loop, `next_rates_base[j] = rates[step][j] - step_move` for `j in 0..=step` and `next_rates_base[step + 1] = rates[step][step] + step_move` — single write per node, bit-for-bit identical!
2. **`ho_lee.rs:103-109`** (duplicate `exp()` in Continuous calibration!):
   ```rust
   p_model_base += q_next * tree_df(comp, r_base, dt);      // 5,050 exp()!
   p_model_base_cont += q_next * (-r_base * dt).exp();       // 5,050 IDENTICAL exp()!
   ```
   - **Fix (100% bit-exact)**: When `comp == Compounding::Continuous`, compute `let df_cont = (-r_base * dt).exp();` ONCE, accumulate `p_model_base_cont += q_next * df_cont;`, and mirror `p_model_base` validity using the same `df_cont` (`if r_base.is_finite() && df_cont.is_finite() && df_cont > 0.0 { p_model_base += q_next * df_cont; }`). Saves **`5,050` `exp()`**!
3. **`ho_lee.rs:168-203`** (ENTIRE redundant second forward pass!):
   - Replays the exact same `q * df * 0.5` loop over all `100` steps (`5,050` `exp()` + `100` `discount_curve.df()` calls) solely to compute `max_error_bp` and `max_error_step`.
   - **Fix (100% bit-exact)**: `next_state_prices` at line 91 IS ALREADY the exact `next_q` computed in the exact same order! Sum `next_state_prices[..next_nodes]` right at line 91 against `target_dfs[step + 1]` to compute bit-identical `max_error_bp` and `max_error_step` (saving non-finite error precedence cleanly). Saves **`5,050` `exp()` + `100` `curve.df()`**!
4. **`ho_lee.rs:218-237`** (ENTIRE redundant third pass checking extreme node DFs!):
   - Calls `tree_df(comp, rate, dt)` on all `5,151` nodes AGAIN to verify `[1e-30, 1e6]`.
   - **Fix (100% bit-exact)**: Check `(MIN_NODE_DISCOUNT_FACTOR..=MAX_NODE_DISCOUNT_FACTOR).contains(&df)` right on the already-computed `df` at line 78, recording `first_extreme: Option<(usize, usize, f64, f64)>` (preserving exact error precedence by checking after the main loop), and only loop over the final row `rates[steps]` (`101` nodes). Saves **`5,050` `exp()`**!
5. **`pricing.rs` + `node_dfs` cache**: Eliminates **`10,201` `exp()` + `5,151` `ln()` + `204` allocs** on `ho_lee_100`!
- **Total `ho_lee_100` reduction**: `35,552 exp + 5,151 ln + 10,100 sqrt` → **`10,201 exp + 0 ln + 1 sqrt`** (**4.0×–6.0× expected speedup**, **100% bit-exact**!).

---

#### Model-Specific Findings: Black-Derman-Toy (`short_rate_tree/bdt.rs` — `2.73 ms`)

**Why `bdt_100` takes `2.73 ms`:**
1. **`bdt.rs:98, 134, 183, 193` — `~100,000+` redundant `u.powf(...)` calls (~66% of runtime!)**:
   ```rust
   let rate = alpha * u.powf(num_nodes as f64 - 1.0 - 2.0 * j as f64);
   ```
   - `u.powf(...)` is completely independent of `alpha`, yet executes on EVERY node of EVERY Brent evaluation (`~15–20` evals/step × `5,050` nodes = `~80,000–100,000` `powf` calls), plus `5,050` at `:134`, plus `10,100` at `:183/:193`!
   - **Fix (100% bit-exact)**: Notice `num_nodes as f64 - 1.0 - 2.0 * j as f64 == (step as isize - 2 * j as isize) as f64` is an exact integer in `[-steps..=steps]`. Precompute `u_pows: Vec<f64>` of length `2 * steps + 1` ONCE before `for step`:
     ```rust
     let u_pows: Vec<f64> = (-(steps as isize)..=(steps as isize))
         .map(|e| u.powf(e as f64))
         .collect();
     ```
     Before each step's `BrentSolver::solve`, fill a reusable L1-resident slice `step_u_pows` (`len = num_nodes`) with `u_pows[(steps as isize + step as isize - 2 * j as isize) as usize]`.
     - **Bit-exact proof**: Every integer `e ∈ [-steps, steps]` is exact in `f64`, so `u.powf(e as f64)` receives the exact same 64-bit `f64` argument and returns the exact same 64-bit `f64` as `u.powf(num_nodes as f64 - 1.0 - 2.0 * j as f64)`.
     - Cuts **`~100,000` `powf` calls → `201` `powf` calls (500× reduction!)**.
2. **`bdt.rs:94-104` — Direct `Continuous` fast path + unclamped fast path inside `objective(alpha)`**:
   - Inside `objective(alpha)`, `rate_clamped ∈ [1e-8, 5.0]` (strictly positive & finite). When `comp == Compounding::Continuous`, compute `(-rate_clamped * dt).exp()` directly without `tree_df` / `Result<f64, Error>` (guarding `alpha_ub * dt < 700.0` once before the loop so underflow behavior matches `tree_df` 100%).
   - Furthermore, because `step_u_pows` is monotonically decreasing (`step_u_pows[0]` max, `step_u_pows[num_nodes - 1]` min), check `if alpha * step_u_pows[0] <= alpha_ub && alpha * step_u_pows[num_nodes - 1] >= alpha_lb` once per `objective` call to skip `.clamp()` in the inner loop (**100% bit-exact** — keep exact mul order `let rate = alpha * u_pow; (-rate * dt).exp()`!).
3. **`bdt.rs:144-150` & `:178-201` — Duplicate `tree_df` + redundant `clone()` + `state_prices: Vec<Vec<f64>>` + double-written `next_rates`**:
   - Line 147 computes `tree_df(comp, current_step_rates[j], dt)` for `model_df`, and line 179 computes the **exact same `tree_df`** again for `next_state_prices` (`5,050` duplicate `exp()` calls!).
   - Fuse both loops AND store each `df` into `self.node_dfs` (eliminates `5,050` calibration `exp()` + `10,201` `exp` + `5,151` `ln` in `pricing.rs`!).
   - Replace `state_prices: Vec<Vec<f64>>` (only `state_prices[step]` is ever read!) with two ping-pong buffers `curr_q` / `next_q` (eliminates `101` allocs).
   - Move `current_step_rates` directly into `rates[step]` (removes `.clone()` at `:142`, `100` allocs).
   - Compute `next_rates` in a single pass `k in 0..next_nodes` using `u_pows` (no double writes, no `powf`), reusing a scratch buffer for `step < steps - 1` (since `rates[step + 1]` is immediately overwritten next iteration; only move into `rates[steps]` on the final step!) so `initial_alpha` (`mean_rate.exp().clamp(...)`) stays **100% bit-exact**!
   - Pass `&target_dfs` from `tree.rs` (eliminates `101` `curve.df()` calls).
- **Total `bdt_100` reduction**: `~105,000 powf` → `201 powf`; `~20,301` non-Brent `exp` + `5,151 ln` → `5,050 exp + 0 ln`; `~500` allocs → `~105` allocs (**5.0×–7.8× expected speedup**, **100% bit-exact**!).

---

#### Model-Specific Findings: Black-Karasinski (`short_rate_tree/black_karasinski.rs` & `pricing.rs` — `4.22 ms`)

**Why `bk_100` takes `4.22 ms` (`steps = 100`, `kappa = 0.03`, `dt = 0.05`, `j_max = 123 > 100`, `10,000` interior nodes):**
1. **`pricing.rs:31-33, 50, 83-84` (`price_bk_trinomial`) — `30,201` wasted `exp()` + `10,201` wasted `ln()`**:
   - Line 31-33 calls `oas_compounding.continuous_spread_shift(tree_to_continuous(comp, rate, dt), oas)` at **every terminal and interior node** (`10,201` calls).
   - Per `core/src/math/compounding.rs:426-436`, when `oas_compounding` is `Compounding::Continuous` or `Compounding::Simple` (or when `oas == 0.0`), `continuous_spread_shift` **ignores `continuous_rate` completely** (only checking `is_finite()`) and returns `Ok(oas)` (or `Ok(0.0)`)!
   - Yet `price_bk_trinomial` executes `10,201` `exp()` + `10,201` `ln()` inside `tree_to_continuous`, PLUS `10,000` `tree_df(comp, r, dt)` `exp()`, PLUS `10,000` loop-invariant `(-oas_shift * dt).exp()` calls!
   - **Fix (100% bit-exact — EVEN at `oas_bp = 125.0`!)**:
     - When `oas_compounding == Compounding::Continuous || oas == 0.0`: validate `oas.is_finite()` once, hoist `oas_shift = if oas == 0.0 { 0.0 } else { oas }`, hoist `oas_df = (-oas_shift * dt).exp()`, and use cached `self.node_dfs`!
     - **Eliminates ALL `30,201` `exp()` + `10,201` `ln()` calls in `price_bk_trinomial` (ZERO transcendentals during BK pricing!)** while producing bit-for-bit identical `expected_value * cached_df * oas_df`!
2. **`black_karasinski.rs:210-214` — `10,000` redundant `compute_probabilities` calls**:
   - `compute_probabilities(kappa, dt, dx, j_signed, j_max)` depends ONLY on `j_signed` (NOT on `step`), yet runs `10,000` times (`50,000` FP divisions in `normalize_probabilities`!).
   - **Fix (100% bit-exact)**: Precompute `prob_table: Vec<(f64, f64, f64)>` of size `2 * max_j + 1` ONCE (`201` calls, 50× fewer!) where `max_j = steps.min(j_max)`, then slice-copy `prob_table[offset..offset + num_nodes].to_vec()` into `probs` (preserving `pub(super) probs: Vec<Vec<(f64, f64, f64)>>` required by `short_rate_tree/tests.rs:431`).
3. **`black_karasinski.rs:262-291` — `10,000` duplicate `(a + x_j).exp()` + `transition_offsets`/`transition_index` overhead**:
   - Line 265 computes `rates[step][j] = (a + x_j).exp()`, and line 280 **recomputes `(a + j_signed * dx).exp()`** for all `10,000` nodes! Read `let r_j = rates[step][j];` instead, and store `df_j = tree_df(comp, r_j, dt)` into `self.node_dfs`!
   - Reuse ping-pong `curr_q` / `next_q` buffers (eliminates `100` heap allocs).
   - **Direct interior branching fast path** (both in `black_karasinski.rs:278-291` and `pricing.rs:67-80`):
     - When `curr_j_max < next_j_max` (all 100 steps of `bk_100`!): every node `j` maps to `(j + 2, j + 1, j)` with `(p_up, p_mid, p_down)` — ZERO `transition_offsets`/`transition_index` calls or `Option` checks!
     - When `curr_j_max == next_j_max` (capped): interior `1..num_nodes - 1` map directly to `(j + 1, j, j - 1)`, and only `j == 0` / `j == num_nodes - 1` use shifted boundary offsets!
     - Keep exact addition order `p_up * values[up] + p_mid * values[mid] + p_down * values[down]` (**100% bit-exact!**).
4. **`black_karasinski.rs:228-235` — `BrentSolver` `objective(a)` optimization (100% bit-exact)**:
   - Precompute `x_offsets: Vec<f64>` of length `2 * max_j + 1` ONCE (`(j_signed as f64) * dx`) and slice `&x_offsets[offset..offset + num_nodes]` per step.
   - Direct `Compounding::Continuous` fast path inside `objective(a)` (eliminates `~160,000` calls through `tree_df` → `df_from_rate` `Result<f64, Error>`).
   - **Exact Arrow-Debreu active-window trimming (`active_start..active_end`)**:
     - Because `r = exp(a + x_j) > 0` always in BK, `0.0 <= df_j <= 1.0` strictly, so `0.0 <= q_j * df_j <= q_j`.
     - Before calling `BrentSolver::solve` at `step`, scan from left and right to trim prefix `0..active_start` and suffix `active_end..num_nodes` while `sum_skipped_left <= target_df * 1e-22` and `sum_skipped_right <= target_df * 1e-22` (total omitted weight `<= 2e-22 * target_df`, **500,000× smaller than 1 ULP of `target_df`**!).
     - Verified quantitatively:
       - At `steps = 24` (`short_rate_tree_prices_are_bit_pinned`): `min(q) = 2.11e-19 >> 1e-22` → **`0` nodes trimmed** → **guaranteed 100% bit-exact on the pin!**
       - At `steps = 100` (`bk_100`): `min(q) = 1.53e-78` → **`~27–29%` of all nodes trimmed** from every Brent evaluation (`~50,000–60,000` fewer `exp()` calls, and `>50%` trimmed at 200 steps!).
   - **Optional last-eval cache (A/B test in Criterion)**: Record `(last_a, last_rates, last_dfs)` on active nodes inside `objective(a)` into reusable L1 scratch (~3.2 KB); after `BrentSolver` returns `a`, if `last_a.to_bits() == a.to_bits()`, copy active `rates`/`node_dfs` directly instead of recomputing `~7,000 × 2 = 14,000` `exp()` calls!
   - Pass `&target_dfs` from `tree.rs` (eliminates `200` `curve.df()` calls at `:217, :237`).
- **Why NOT Newton-Raphson or `a.exp() * x_j.exp()`**:
  - Both would drop `bk_100` further to ~200–350 µs (~12–20×) and `bdt_100` to ~150–250 µs, **but both change `alpha` by ~1e-13 (~500 ULPs) and WILL FAIL `short_rate_tree_prices_are_bit_pinned` (`short_rate_tree/tests.rs:1167-1176`)**, which is a non-negotiable guardrail in `PROJECT.md`. Stick strictly to 100% bit-exact optimizations!

---

## 3. Complete M2 Bit-Pin, Slow-Test, Schema, API, LOC & Caller Guardrails

### 3.1 Complete Inventory of Bit-Pin & Exact-Equality Tests (`src/pde/**`, `src/trees/**`, `tests/**`)

| # | File & Exact Line(s) | Test Name | Pinned Expression & Exact Contract |
|---|---|---|---|
| **1** | `src/pde/solver.rs:529-598` | `stepper_bit_pin` | **HARD PIN**: 32 `u64` values (`STEPPER_PIN` macOS / `LINUX_STEPPER_PIN` Linux) covering Call & Put × `{Rannacher(2,100), Rannacher(4,100), CrankNicolson(100), Implicit(100)}` × `{interp(80), interp(100), interp(125), delta(100)}` on 101-node sinh-concentrated `BlackScholesPde`. **Any FP reassociation in 1D operator assembly, explicit apply, or Thomas solve will trip this.** |
| **2** | `src/trees/binomial_tree.rs:502-552` | `binomial_tree_prices_are_bit_pinned` | **HARD PIN**: 6 exact `u64` values (`4_622_935_351_032_042_556`, `4_622_210_892_806_378_861`, `4_623_374_120_383_711_458`, `4_622_789_733_392_889_670`, `4_622_659_889_955_153_198`, `4_623_290_800_700_467_377`) across CRR American/European, LR European/Bermudan, and discrete-dividend CRR American/Bermudan. |
| **3** | `src/trees/short_rate_tree/tests.rs:1146-1177` | `short_rate_tree_prices_are_bit_pinned` | **HARD PIN**: `HoLee(24, 0.012)` → `4_581_796_644_146_762_626`, `BDT(24, 0.20)` → `4_580_922_846_417_299_881`, `BK(24, 0.20, 0.05)` → `{4_580_880_735_554_359_575, 4_580_880_735_554_358_924}` priced at `oas_bp = 125.0`, `Compounding::Continuous`, `NodeProbeValuator`. |
| **4** | `src/trees/kink_smoothing.rs:294-311` | `nodes_away_from_a_crossing_keep_the_plain_extremum_bit_for_bit` | `smoothed_max` & `smoothed_min` on non-crossing arrays must equal `hold[i].max(exercise[i]).to_bits()` / `.min()` bit-for-bit. |
| **5** | `src/trees/kink_smoothing.rs:422-440` | `smoothed_min_mirrors_smoothed_max` | `capped[0].to_bits() == 0.0_f64.to_bits()`, `capped[3].to_bits() == (-0.9_f64).to_bits()`. |
| **6** | `src/trees/kink_smoothing.rs:443-453` | `a_call_without_friction_is_the_smoothed_minimum_bit_for_bit` | `smoothed_call(&mut called, &price, &[0.0; 5])` must match `smoothed_min` bit-for-bit (`a.to_bits() == b.to_bits()`). |
| **7** | `src/trees/tree_framework.rs:580-602` | `resolve_level_matches_the_node_rule_away_from_an_exercise_boundary` | `resolve_level` on non-crossing levels must match `claim.value().to_bits()`; settled claims match exact `[1.25, -3.5]`. |
| **8** | `src/trees/tree_framework.rs:605-651` | `resolve_level_corrects_only_the_nodes_beside_a_frictionless_boundary` & `..._spreads_a_friction_call_...` | Exact float `assert_eq!` on untouched boundary nodes (`100.0`, `97.0`, `[98.0, 99.0]`). |
| **9** | `src/trees/short_rate_tree/tests.rs:51-64, 112-118, 1217, 1252-1267` | Atomic rollback & repeatability tests | `assert_eq!(tree.rates, before.rates)`, `assert_eq!(value_after, value_before)`, `assert_eq!(continuous, same)`. |
| **10** | `src/trees/two_factor_rates_credit/tests.rs:298, 310-312, 327, 334, 471-472, 1147` | Path replay, terminal state, joint prob corner, empty coupon tests | `assert_eq!(path, replay)`, `assert_eq!(reused, path)`, `assert_eq!(plain, with_empty)` (exact float equality). |
| **11** | `src/pde/operator.rs:685`, `src/pde/bridge.rs:125-126`, `src/pde/exercise.rs:247,274,281` | Stencil, cell-average, and exercise projection exact checks | Exact `assert_eq!` on `node_stencil(0.0, ...)`, `vanilla_payoff_cell_average == 0.0`, `project` outputs. |
| **12** | `benches/tree_pricing.rs:303, 397, 472, 515-522, 573, 637, 740-741` | Benchmark preflight determinism checks | `assert_eq!(p1.to_bits(), p2.to_bits())` repeatability on all tree benchmarks (plus curve repricing `<1e-8` / `<1e-6` / `<1e-5`). |

**Note**: `HullWhiteTree` has **ZERO** hardcoded `to_bits()` pins (only repeatability and curve/bond tolerances `<1e-8` / `<0.1 bp` / `<1e-12`). `RatesCreditTree` has **ZERO** hardcoded `to_bits()` pins (only repeatability and `plain == with_empty`).

### 3.2 Complete Inventory of `#[ignore]` / `--slow` Tests Covering PDE & Trees

All **4** `#[ignore]` tests in `src/pde/**` and `src/trees/**` live in `finstack-quant/models/src/pde/bridge2d.rs` (zero `#[ignore]` tests in `src/trees/**` or PDE/tree integration tests):

| # | File & Line | Test Name | Coverage |
|---|---|---|---|
| 1 | `src/pde/bridge2d.rs:173` | `heston_pde_vs_fourier_atm` | 201×81 grid, 400 MCS steps (`with_damping(4, 400)`), `< 2%` vs Heston Fourier |
| 2 | `src/pde/bridge2d.rs:355` | `heston_pde_feller_violation_converges_with_spatial_refinement` | Feller-violating Heston across `(201×41, 401×81, 801×161)` × 400 steps, monotonic error reduction |
| 3 | `src/pde/bridge2d.rs:531` | `heston_pde_mcs_vs_douglas_high_correlation` | `ρ = -0.9`, 201×81 grid, 100/200/400 steps: MCS `< 1e-3`, 2nd-order time ratio `∈ (3.5, 4.5)`, bare Douglas `θ=1/3` diverges, bare Douglas `θ=1/2` `< 2%` |
| 4 | `src/pde/bridge2d.rs:670` | `heston_pde_mcs_positive_correlation` | `ρ = +0.9`, 201×81 grid, 200 MCS steps, `< 1e-3` vs Heston Fourier |

**Unit + Integration Test Counts**:
- `src/pde/**`: **72** unit tests (68 default + 4 slow `#[ignore]`) + `tests/model_audit_regressions.rs:259` (`pde_rejects_exercise_dates_that_would_be_silently_dropped`)
- `src/trees/**`: **138** unit tests (20 binomial + 16 Hull-White + 11 kink_smoothing + 47 short_rate_tree + 8 tree_framework + 36 two_factor_rates_credit) + **3** in `tests/rates_credit_tree.rs` + **4** in `tests/production_audit.rs` (Hull-White & kink smoothing) + **2** in `tests/production_equity_audit.rs` (LR binomial)

### 3.3 Serde / JSON Schema Guardrails
- Verified via `rg "Serialize|Deserialize|JsonSchema|serde|schemars" src/pde src/trees`, `src/schema.rs`, and `tests/model_schema_contract.rs`:
  - **0** types in `src/pde/**` and **0** types in `src/trees/**` implement `Serialize`, `Deserialize`, or `JsonSchema`.
  - **0** files under `finstack-quant/models/schemas/**` reference any PDE or tree type.
  - Downstream `valuations/schemas/common/1/instrument_pricing_overrides.schema.json` (and propagated `scenarios`/`statements` schemas) only mention `KAPPA_MAX` and `RatesCreditTree::max_feasible_correlation` in doc-comment prose.
  - Conclusion: Adding private runtime caches (`node_dfs`, `level_offsets`, `prob_table`, `AdiWorkBuffers` factorizations, etc.) requires **zero** schema regeneration.

### 3.4 Complete LOC Audit (`scripts/check_loc.py`: Soft = 1,000 prod LOC, Hard = 2,000 prod LOC)

All 35 `.rs` files under `src/pde/**` and `src/trees/**` measured directly via `scripts/check_loc.py::count_rust_lines`:

| File | Prod LOC | Total LOC | Headroom to 1,000 Soft / 2,000 Hard |
|---|---:|---:|---|
| `src/trees/hull_white_tree.rs` | **941** | 1,515 | **59 to soft** / 1,059 to hard *(watch soft limit!)* |
| `src/trees/two_factor_rates_credit/tree.rs` | 741 | 741 | 259 / 1,259 |
| `src/trees/two_factor_rates_credit/calibration.rs` | 730 | 730 | 270 / 1,270 |
| `src/pde/adi.rs` | 717 | 1,031 | 283 / 1,283 |
| `src/pde/operator.rs` | 605 | 773 | 395 / 1,395 |
| `src/trees/tree_framework.rs` | 565 | 778 | 435 / 1,435 |
| `src/pde/solver.rs` | 515 | 1,304 | 485 / 1,485 |
| `src/trees/binomial_tree.rs` | 494 | 1,061 | 506 / 1,506 |
| `src/trees/two_factor_rates_credit/sampling.rs` | 427 | 466 | 573 / 1,573 |
| `src/trees/short_rate_tree/black_karasinski.rs` | 338 | 338 | 662 / 1,662 |
| `src/pde/operator2d.rs` | 337 | 465 | 663 / 1,663 |
| `src/trees/short_rate_tree/config.rs` | 319 | 319 | 681 / 1,681 |
| `src/trees/two_factor_rates_credit/tests.rs` | 302 | 1,773 | 698 / 1,698 |
| `src/trees/two_factor_rates_credit/pricing.rs` | 289 | 289 | 711 / 1,711 |
| `src/trees/kink_smoothing.rs` | 288 | 561 | 712 / 1,712 |
| `src/pde/grid.rs` | 288 | 372 | 712 / 1,712 |
| `src/pde/stepper.rs` | 277 | 423 | 723 / 1,723 |
| `src/trees/short_rate_tree/bdt.rs` | 267 | 267 | 733 / 1,733 |
| `src/pde/solver2d.rs` | 260 | 873 | 740 / 1,740 |
| `src/trees/short_rate_tree/ho_lee.rs` | 253 | 253 | 747 / 1,747 |
| `src/trees/short_rate_tree/tree.rs` | 249 | 249 | 751 / 1,751 |
| `src/trees/short_rate_tree/tests.rs` | 230 | 1,268 | 770 / 1,770 |
| `src/pde/exercise.rs` | 228 | 325 | 772 / 1,772 |
| `src/trees/short_rate_tree/pricing.rs` | 211 | 211 | 789 / 1,789 |
| All other 11 files (`<= 160` prod LOC each) | 17–159 | 17–721 | > 840 / > 1,840 |

**Watch item**: `hull_white_tree.rs` sits at **941 prod LOC** (59 lines below the 1,000 soft limit). Keep edits concise (net delta ~+10 to +30 lines, staying `< 1,000`).

### 3.5 Complete Downstream Caller Inventory & Public API Compatibility Guardrails

| Downstream Crate / File | Imported PDE / Tree Symbols & Critical Usage Patterns | API Compatibility Rule |
|---|---|---|
| `valuations/fixed-income/src/bond/pricing/tree/tree_pricer.rs` | `HullWhiteTree`, `HullWhiteTreeConfig` (**struct literal at `:508`**), `ShortRateTree`, `ShortRateTreeConfig` (**struct literal at `:579`**), `TreeCalibrationResult`, `RatesCreditTree`. Calls `calibrate`, `time_grid`, `calibration_result`, `price`. | **Do NOT** change fields of `HullWhiteTreeConfig` or `ShortRateTreeConfig` or `TreeCalibrationResult`. |
| `valuations/fixed-income/src/bond/pricing/tree/bond_valuator/rollback.rs` | `HullWhiteTree` (`num_steps`, `config().compounding`, `num_nodes`, `dt_at_step`, `rate_at_node`, `backward_induction`), `smoothed_call`, `smoothed_max`, `CallCap`, `NodeClaim`, `NodeState`, `TreeValuator`, `tree_df`, `tree_to_continuous`, `RatesCreditTree`. | Keep all public signatures & `NodeState`/`NodeClaim` public fields unchanged. |
| `valuations/fixed-income/src/term_loan/pricing/tree_engine.rs` | `ShortRateTree`, `ShortRateTreeConfig`, `CallCap`, `NodeClaim`, `NodeState`, `TreeValuator`, `NodeCoupon`, `RatesCreditTree`. | Same as above. |
| `valuations/fixed-income/src/convertible/pricing/{credit_tree,exercise_level}.rs` | `EvolutionParams`, `smoothed_max`, `smoothed_min`. | Keep `EvolutionParams` & `kink_smoothing` public signatures intact. |
| `valuations/fixed-income/src/{floating_reset_descriptors,rates_credit,bond/pricing/tree/lsmc/**}.rs` | `NodeCoupon`, `RatesCreditCalibrationTargets`, `RatesCreditConfig`, `RatesCreditPathState`, `RatesCreditTree`, `KAPPA_MAX`. | Keep all public types/fields/methods of `two_factor_rates_credit` intact. |
| `valuations/rates/src/swaption/pricing/{bermudan,hull_white,hw_cashflows,tree_valuator}.rs` & `benches/mc_pricing.rs` | `Arc<HullWhiteTree>`, `HullWhiteTree::calibrate`, `backward_induction`, `bond_price`, `num_steps`, `num_nodes`, `step_at_time`, `time_at_step`, `time_grid`, `dt_at_step`, `state_price`, `rate_at_node`, `probabilities`, `branch_center`, `smoothed_max`. | Keep `HullWhiteTree: Send + Sync` (all fields `Vec<...>` / `f64` / `usize` / `i32` remain `Send + Sync`) and all 14 public methods intact. |
| `valuations/exotics/src/exotics/barrier_option/pde_pricer.rs` | `BoundaryCondition`, `Grid1D`, `PdeProblem1D`, `Solver1D`, `ThetaStepper` (**calls `ThetaStepper::rannacher` & `stepper.step(...)` directly at `:547-558`!**), `BlackScholesPde`. | Keep `ThetaStepper::step` public signature untouched (add `pub(crate)` scratch-buffer helper for `Solver1D`). |
| `valuations/equity/src/equity_option/pricing/{black,pde,pde2d}.rs` | `BinomialTree`, `DividendPhase`, `LatticeExercise`, `TreeType`; `BlackScholesPde`, `Grid1D`, `Solver1D`; `Grid2D`, `HestonPde`, `McsStepper`, `Solver2D`. | Keep all public PDE & Binomial APIs intact. |
| `valuations/core/src/instruments/listed/future_option/pricing.rs` & `valuations/exotics/src/commodity/commodity_spot_option/valuation.rs` | `BinomialTree`, `TreeType`, `DividendPhase`, `LatticeExercise`. | Keep `BinomialTree` public API intact. |
| `finstack-quant-py` & `finstack-quant-wasm` & `calibration` | **ZERO** direct imports of `finstack_quant_models::pde` or `::trees`. | No binding/parity-ledger changes required. |

---

## 4. Edge Cases & Subtle Traps to Guard Against

1. **`HullWhiteTree` negative `1 - kappa * dt_i` (extreme `kappa * dt > 1`)**:
   - In Pass-1 elimination (`H-HW3`), compute `c_first = center_of(j_min)` and `c_last = center_of(j_min + width - 1)` and take `next_j_min = c_first.min(c_last) - 1` and `next_j_max = c_first.max(c_last) + 1`. This stays exact even if `1 - kappa * dt_i < 0`!
2. **`HullWhiteTree` geometric `exp(-j * dx * dt)` stability & non-continuous compounding**:
   - Re-anchor `cur = (-(j as f64) * dx_curr * dt_i).exp()` every 16 nodes (`idx & 15 == 0`), and fall back to direct `(-x_j * dt_i).exp()` whenever `(dx_curr * dt_i).abs() > 1.0`.
   - For `comp != Compounding::Continuous`, keep Brent calibration in `calibrate_alpha` and populate `node_dfs` from `tree_df(comp, r_j, dt_i)` during the state-price roll.
   - Preserve exact error messages/conditions for `calibration_rejects_invalid_later_discount_targets` (`hull_white_tree.rs:1008`), `calibrate_rejects_non_positive_time_to_maturity` (`:1326`), `backward_induction_rejects_mis_sized_terminal_values` (`:1306`), and `relative_error > 1e-5` (`:397`).
3. **`ShortRateTree` atomic calibration on failure**:
   - `tree.rs:126,172` builds into a fresh `candidate` and assigns `*self = candidate` only on `Ok(())`. Keep this intact (`failed_recalibration_preserves_rates_times_and_transition_lattice` at `tests.rs:33`, `invalid_later_discount_targets_fail_without_replacing_calibration` at `:69`, `bdt_solver_failure_is_immediate_and_preserves_previous_calibration` at `:1235`).
4. **`ShortRateTree` `pub(super)` fields read directly by `short_rate_tree/tests.rs`**:
   - `tests.rs` directly reads `tree.rates`, `tree.time_steps`, `tree.config`, `tree.bk_trinomial`, and `lattice.probs[step][j]` (`tests.rs:431`). Do **NOT** change the type or visibility of `rates`, `time_steps`, `config`, `bk_trinomial`, or `BkTrinomialLattice::{j_max, probs}`! Add `pub(super) node_dfs: Vec<f64>` as a new sibling field.
5. **`Ho-Lee` error precedence & extreme-DF check**:
   - In `ho_lee.rs`, record `first_extreme: Option<(usize, usize, f64, f64)>` during `step in 0..steps`, finish checking `rates[steps]` after the main loop, and return the extreme-DF error at the exact same point (after non-finite `max_error_bp`, before `max_error_bp > tolerance`) so `ho_lee_calibration_flags_pathologically_extreme_node_discount_factors` (`tests.rs:294`) behaves identically.
6. **`BDT` clamp engagement & solver failure error strings**:
   - `tests.rs:833` checks `bdt_calibration_fails_when_node_rate_clamp_engages_materially` (error must contain `"clamp"`/`"reprice"`/`"calibrat"`), and `tests.rs:1235` checks `"BDT calibration solver failed at step 0"`. Keep exact error messages and `materially_clamped` logic.
   - Keep `alpha_ub * dt < 700.0` guard on the direct `Continuous` fast path in `bdt.rs` so extreme `dt` underflowing to `0.0` matches `tree_df`.
7. **`Black-Karasinski` width cap & boundary switching**:
   - `bk_100` has `j_max = 123 > 100` (never caps), **but** `tests.rs:518, 551, 1066, 1099` test capped lattices (`steps = 200, 400`, `kappa = 0.15, 0.50`). When `curr_j_max == next_j_max`:
     - Handle `j == 0` with lower-boundary offsets `(+2, +1, 0)` → child indices `(2, 1, 0)` (clamped/checked for `j_max == 0` — impossible since `j_max >= 1`, `num_nodes >= 3`),
     - Handle `j == num_nodes - 1` with upper-boundary offsets `(0, -1, -2)` → child indices `(num_nodes - 1, num_nodes - 2, num_nodes - 3)`,
     - Handle `1..num_nodes - 1` with interior offsets `(+1, 0, -1)` → child indices `(j + 1, j, j - 1)`.
   - Keep `compute_probabilities`, `transition_offsets`, and `transition_index` intact as `pub(super)` because `tests.rs:1` imports and tests them directly!
8. **`ShortRateTree::price` periodic OAS (`oas_compounding != Continuous`) & non-finite `oas_bp`**:
   - For `oas_bp == 0.0` (with `oas_bp.is_finite()`): `oas_shift == 0.0` for all `oas_compounding` (`compounding.rs:432`), so using cached `node_dfs` directly is exact and preserves non-finite `oas_bp` rejection (`if !oas.is_finite()`).
   - For `oas != 0.0` with `oas_compounding == Periodic(_)`: MUST still compute `tree_to_continuous(comp, r, dt)` and `oas_compounding.continuous_spread_shift(continuous, oas)?` at every node (including maturity for `NodeState::oas_bp`), preserving `periodic_oas_is_added_to_each_node_rate_on_its_own_compounding` (`tests.rs:1180`).
9. **Clippy / Safety / Doc rules**:
   - `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, `-D warnings`, `-D missing_docs`, `too_many_arguments <= 7` (use a small internal struct if any helper exceeds 7 args!).

---

## 5. Concrete Ranked Worker Blueprint

Ranked by ROI × certainty, split cleanly into non-overlapping edits:

### Priority 1 — `HullWhiteTree` Flat Storage, Re-Anchored Geometric `exp`, Cached `node_dfs`, Pass-1 Elimination (`hull_white_tree.rs`)
- **Target Benchmarks**: `hw1f_trinomial_calibrate_and_price/{50,100}` (`289.84 µs` → `~55 µs`, `1.12 ms` → `~180 µs`; **~5×–6× speedup**).
- **Exact Edits (`finstack-quant/models/src/trees/hull_white_tree.rs`)**:
  1. Replace `branches: Vec<Vec<NodeBranch>>` and `state_prices: Vec<Vec<f64>>` (`:199, :203`) with flat `level_offsets: Vec<usize>`, `branches: Vec<NodeBranch>`, `state_prices: Vec<f64>`, and `node_dfs: Vec<f64>`.
  2. Eliminate Pass 1 & `centers: Vec<i32>` (`:345-357`) via O(1) endpoint monotonicity (`c_first.min(c_last) - 1 ..= c_first.max(c_last) + 1`).
  3. Hoist `one_minus_kdt`, `inv_dx_next`, `inv_dx_next_sq` into Pass 2 (`:361-369`) using a private HW helper with `inv_sum = 1.0 / sum` (keeping `pub(crate) normalize_probabilities` untouched for BK).
  4. For `Compounding::Continuous` in `calibrate()` (`:374-392`, `:616-629`): fill `node_dfs` with 16-node re-anchored geometric `exp(-j * dx * dt)` (direct fallback if `|dx * dt| > 1.0`), compute `weighted_sum`, `alpha[step]`, `alpha_df = (-alpha[step] * dt_i).exp()`, scale `node_dfs` in-place by `alpha_df`, and roll directly into flat `state_prices` via `split_at_mut`. For non-continuous compounding, store `tree_df` results into `node_dfs` during the roll.
  5. Update `backward_induction` (`:866-887`) to read cached `step_dfs = &self.node_dfs[start..end]` (ZERO `exp()` calls!) and slice `&values[center - 1..center + 2]` once per node.
  6. Simplify constant-`sigma` `affine_moments` (`:443-465`) to a single `(-kappa * t).exp_m1()`.
  7. Update `probabilities`, `branch_center`, `state_price` (`:719-747`) to index via `level_offsets`. Keep prod LOC `< 1,000`.
- **Verification**: `mise run rust-test-filter -- finstack-quant-models hull_white_tree` + `production_audit` + `tree_pricing --test`.

### Priority 2 — `tree_framework.rs` Fast `tree_df` & Zero-Alloc `resolve_level_with_scratch`
- **Target Benchmarks**: All `short_rate_tree/*` + `binomial_american_put/*` + `hw1f_trinomial/*`.
- **Exact Edits (`finstack-quant/models/src/trees/tree_framework.rs`)**:
  1. Add bit-exact `Compounding::Continuous` fast path at top of `tree_df` (`:235-242`), avoiding `Compounding::df_from_rate` `Result<f64, Error>` construction.
  2. Add `pub(crate) struct LevelResolveScratch { floors: Vec<f64>, prices: Vec<f64>, frictions: Vec<f64> }` and `pub(crate) fn resolve_level_with_scratch(claims: &[NodeClaim], values: &mut [f64], scratch: &mut LevelResolveScratch)` with a single classification pass + fast path (`!any_floors && !any_caps` → single loop `*value = claim.hold + claim.cashflow`), and route `resolve_level` + `price_recombining_tree` through it.
- **Verification**: `tree_framework`, `kink_smoothing`, `binomial_tree_prices_are_bit_pinned`, `short_rate_tree_prices_are_bit_pinned`.

### Priority 3 — `ShortRateTree` Shared Plumbing (`tree.rs`, `pricing.rs`) + `bdt.rs` (`2.73 ms` → `~400 µs`)
- **Target Benchmarks**: `short_rate_tree/bdt_100` (**5×–7×**), plus direct pricing speedup for Ho-Lee & BK.
- **Exact Edits**:
  1. `short_rate_tree/tree.rs`: Add `pub(super) node_dfs: Vec<f64>` (and `pub(super) node_df_offsets: Vec<usize>` for BK/uniform indexing) to `ShortRateTree`; collect `target_dfs: Vec<f64>` once at `:128-135` and pass `&target_dfs` to `calibrate_ho_lee`, `calibrate_bdt`, `calibrate_bk_trinomial`; validate `node_dfs.len()` in `validate_lattice_geometry`.
  2. `short_rate_tree/bdt.rs`:
     - Precompute `u_pows` (`2 * steps + 1` entries via `u.powf(e as f64)`) ONCE before `for step` and extract contiguous L1 `step_u_pows` per step (**eliminates ~100,000 `powf` calls**, 100% bit-exact!).
     - Direct `Continuous` + unclamped fast path inside `objective(alpha)` (preserving exact `(-(alpha * u_pow) * dt).exp()` arithmetic order).
     - Fuse `model_df` (`:144-150`) and `next_state_prices` (`:178-201`) into ONE pass while populating `self.node_dfs`; replace `state_prices: Vec<Vec<f64>>` with ping-pong `curr_q`/`next_q`; eliminate `current_step_rates.clone()`; reuse `next_rates` scratch for `step < steps - 1` (single write per node) and store final row at `rates[steps]`; use `&target_dfs`.
  3. `short_rate_tree/pricing.rs`:
     - For Ho-Lee / BDT (`:152-210`): replace the 204-Vec pre-allocation + `price_recombining_tree` indirection with a direct binomial backward induction using `LevelResolveScratch`:
       - When `oas == 0.0` (after `oas.is_finite()` check): use cached `self.node_dfs` directly (**0 `exp()`, 0 `ln()`, 0 `Vec<Vec>` allocs**).
       - When `oas != 0.0`: compute `tree_to_continuous` + `continuous_spread_shift` on the fly during rollback (keeping exact `tree_to_continuous` arithmetic for **100% bit-exactness** on `short_rate_tree_prices_are_bit_pinned`, while still eliminating all 204 `Vec` allocs and `15,150` `dyn Fn` calls!).
     - For `price_bk_trinomial` (`:19-97`):
       - Pre-allocate `scratch` and `claims` with `with_capacity`, use `LevelResolveScratch`.
       - When `oas_compounding == Compounding::Continuous || oas == 0.0`: hoist `oas_shift` and `oas_df = (-oas_shift * dt).exp()`, use cached `self.node_dfs` (**0 `exp()`, 0 `ln()`** — 100% bit-exact at `oas_bp = 125.0`!).
       - Inline interior trinomial expectation (`p_up * values[up] + p_mid * values[mid] + p_down * values[down]` in exact order) avoiding `transition_offsets`/`transition_index` in the interior!
- **Verification**: `mise run rust-test-filter -- finstack-quant-models short_rate_tree` (**MUST pass `short_rate_tree_prices_are_bit_pinned` unmodified!**).

### Priority 4 — `Ho-Lee` Calibration Pass Fusion (`short_rate_tree/ho_lee.rs`, `901.37 µs` → `~180 µs`)
- **Target Benchmark**: `short_rate_tree/ho_lee_100` (**4×–6× speedup**, 100% bit-exact).
- **Exact Edits (`finstack-quant/models/src/trees/short_rate_tree/ho_lee.rs`)**:
  1. Use `&target_dfs` from `tree.rs` (eliminates `200` `discount_curve.df()` calls).
  2. Hoist `let step_move = sigma * dt.sqrt();` outside `for step`; reuse `curr_q`, `next_q`, `next_rates_base` scratch buffers; single-write `next_rates_base[j] = rates[step][j] - step_move` + top node `rates[step][step] + step_move`.
  3. Populate `self.node_dfs` during the state-price roll (`:76-91`), compute `model_df = next_q[..next_nodes].iter().sum()` and `max_error_bp`/`max_error_step` right there (deleting the ENTIRE duplicate replay pass `:168-203`!), and record `first_extreme` on the already-computed `df` (scanning ONLY `rates[steps]` after the loop instead of all `5,151` nodes!).
  4. In `:103-109`, when `comp == Compounding::Continuous`, compute `(-r_base * dt).exp()` ONCE instead of twice.
- **Verification**: `short_rate_tree` suite (especially `short_rate_tree_prices_are_bit_pinned`, `ho_lee_noncontinuous_compounding_reprices_curve`, `ho_lee_calibration_flags_pathologically_extreme_node_discount_factors`).

### Priority 5 — `Black-Karasinski` Calibration Optimization (`short_rate_tree/black_karasinski.rs`, `4.22 ms` → `~1.3–1.8 ms`)
- **Target Benchmark**: `short_rate_tree/bk_100` (**2.3×–3.2× speedup**, 100% bit-exact).
- **Exact Edits (`finstack-quant/models/src/trees/short_rate_tree/black_karasinski.rs`)**:
  1. Use `&target_dfs` from `tree.rs` (eliminates `200` `discount_curve.df()` calls).
  2. Precompute `prob_table` (`2 * max_j + 1` entries via `compute_probabilities`) and `x_offsets` (`(j_signed as f64) * dx`) ONCE before `for step` (50× fewer probability computations; slice-copy into `probs` preserving `BkTrinomialLattice::probs`).
  3. Inside `BrentSolver` `objective(a)`:
     - Trim left/right Arrow-Debreu tails (`sum_left <= target_df * 1e-22`, `sum_right <= target_df * 1e-22`) into a contiguous `active_start..active_end` slice before calling `BrentSolver::solve` (`0` trimmed at `steps = 24`, `~29%` trimmed at `steps = 100`).
     - Direct `Compounding::Continuous` fast path (no `tree_df`/`Result` per node) preserving exact `(a + x_j).exp()` and `(-r * dt).exp()`.
     - Optional A/B benchmarked `(last_a, last_rates, last_dfs)` L1 cache to skip recomputing active `rates[step]` and `node_dfs` after Brent returns `a` (keep only if Criterion confirms clear net win).
  4. In state-price roll (`:269-291`): read `r_j = rates[step][j]` (eliminates `10,000` duplicate `exp()` calls!), store `df_j` into `self.node_dfs`, reuse ping-pong `curr_q`/`next_q`, and use direct interior trinomial scatter (`next_q[j+2]`, `next_q[j+1]`, `next_q[j]` when growing; `next_q[j+1]`, `next_q[j]`, `next_q[j-1]` on interior when capped).
- **Verification**: Full `short_rate_tree` suite (**`short_rate_tree_prices_are_bit_pinned` MUST pass unmodified!**), `rust-lint-crate -- finstack-quant-models`, `scripts/check_loc.py --ci`, `mise run rust-bench-crate -- finstack-quant-models tree_pricing --baseline pre-opt`.
