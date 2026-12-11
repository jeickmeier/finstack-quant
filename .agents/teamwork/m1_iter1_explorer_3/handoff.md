# M1 Explorer 3 Handoff — Feature #13: MC Engine, `ExactMultiGbm`, `Payoff::value_amount`, Sobol Aux & `mc_extended` Hotspots

**Owner Scope**: `finstack-quant/models/src/monte_carlo/**` ONLY (zero edits outside `monte_carlo/`, zero schema/wire/parity breakage, disjoint from Features #9–#12).  
**Frozen Baseline**: `pre-opt` (`TEST_READY.md`, SHA-256 `b7ff5287...`). NEVER run `--save-baseline pre-opt`.

---

## 0. Executive Summary & Measured Targets

All findings below are grounded in verbatim source inspection of `finstack-quant/models/src/monte_carlo/**`, `finstack-quant/core/src/{decimal,money/types,math/time_grid,math/random/pcg,math/stats/online}.rs`, `finstack-quant-py/{parity_contract.toml,tests/test_models_wasm_parity.py,tests/data/models_parity_golden.json}`, and workspace `Cargo.toml`.

### Critical Workspace-Wide Discoveries

1. **`[profile.bench]` has NO LTO and `codegen-units = 16`** (`Cargo.toml:145-170` defines `[profile.release]` with fat LTO, NOT `[profile.bench]`). Meanwhile, `TimeGrid::num_steps()`, `TimeGrid::time(step)`, and `TimeGrid::dt(step)` in `finstack-quant-core` (`core/src/math/time_grid.rs:275-292`) have **no `#[inline]`**. Consequently, every MC engine loop (`run_path_loop`, `simulate_path_with_capture`, `simulate_antithetic_pair`, `simulate/runner.rs`) currently makes **4–5 non-inlined cross-crate calls into `core` on EVERY step of EVERY path** (~10M–20M cross-crate calls per benchmark!), and non-`#[inline]` hot methods (`ExactGbm::step`, `PathState::set_step_time`, `populate_path_state`, `on_event`, `require_finite_state`, `SobolBridge::fill`, `weighted_shock`, `SobolPathStream::fill_std_normals`) suffer cross-CGU/cross-crate call overhead.
2. **`TimeGrid::uniform(1.0, 52)` and `TimeGrid::uniform(1.0, 252)` do NOT have bit-identical `dts[step]`!** (`core/src/math/time_grid.rs:138-146, 262-267`: `times[i] = t_max * (i / N)`, `dts[i] = times[i + 1] - times[i]`). As `times[i]` crosses binary exponent boundaries (`2^-5 .. 2^-1`), `dts[i]` differs from `dts[0]` by ±1..16 ULP on **~85–95% of steps**.
   - **Direct impact on Feature #13**: `ExactSchwartzSmith` (`discretization/schwartz_smith.rs:106-116, 138`) caches only `dt(0)` and checks `c.dt.to_bits() == dt.to_bits()`, causing a **~90% cache miss rate** on `mc_processes/schwartz_smith` (`49.65 ms`, 191 ns/step!), recomputing `exp`, two `exp_m1`, and three `sqrt` on ~90% of steps!
   - **CROSS-FEATURE ALERT FOR FEATURE #12 (`QeHeston`, `QeCir`, `ExactHullWhite1F`)**: Any single-`dt(0)` cache guarded by `dt.to_bits()` suffers the exact same ~90% miss rate on `TimeGrid::uniform(1.0, 52)` and `TimeGrid::uniform(1.0, 252)`! Feature #12 MUST store per-step `Vec<PreparedStep>` indexed in O(1) via `Discretization::step_at` (never a single `dt(0)` slot!).
3. **`simulate/runner.rs:710, 719` calls `scheme.step(...)` instead of `scheme.step_at(...)`**, silently throwing away the `scheme.prepare(process, time_grid)` work done at line 636 for `ExactGbm`, `ExactMultiGbm`, `ExactHullWhite1F`, `ExactSchwartzSmith`, `RoughBergomiEuler`, and `CheyetteRoughEuler`!
4. **`price_with_lrm_greeks_from_payoff` (`mc_greeks/lrm_delta_vega`, `70.88 ms`)** sets `PathCaptureConfig::all().with_payoffs()`, allocating a **34 MB `PathDataset`**, executing **265,000 dead intermediate `payoff.value()` calls** (never read!), allocating **5,000 `spots: Vec<f64>`**, and running **260,000 `ln()` + `sqrt()` calls** to reconstruct the exact standard normal shocks `z` that the engine *already generated*. **CRITICAL GUARDRAIL**: `finstack-quant-py/tests/data/models_parity_golden.json:777-788` pins `LrmGreeks.price.{median, percentile_25, percentile_75, min, max}` (non-null!). Our streaming LRM design keeps a compact `Vec<f64>` of `final_values` (40 KB vs 34 MB) so ALL quantile fields on `LrmGreeks.price` remain **100% bit-identical** while delivering a ~4× speedup!
5. **`finite_diff_delta_crn` (`36.85 ms`) & `finite_diff_gamma_crn` (`54.63 ms`)** re-run the entire Philox + Box-Muller RNG stream 2× (delta) or 3× (gamma) per path for identical CRN shocks. A tiny `RecordingStream` / `ReplayStream` adapter records leg 0's draws and replays them on legs `1..n_states`, eliminating 50–67% of all RNG/Box-Muller work with 100% bit-identity.

### Target Benchmarks & Expected Impact

| Benchmark ID (`pre-opt` median) | Primary Optimizations | Expected Speedup |
|---|---|---|
| `mc_greeks/lrm_delta_vega` (`70.88 ms`) | Streaming LRM (no `PathDataset`, no 265k dead payoffs, no 260k `ln()`) + `TimeGrid` hoist + `Philox` + `value_amount` | **~3.5–4.5×** (`~16–20 ms`) |
| `mc_processes/credit_line` (`47.11 ms`) | `CreditLineDiscretization::prepare`/`step_at` + `set_key` + `TimeGrid` hoist + `Philox` + `value_amount` | **~2.5–3.0×** (`~15–19 ms`) |
| `mc_processes/schwartz_smith` (`49.65 ms`) | Per-step `Vec` in `ExactSchwartzSmith::prepare`/`step_at` (fixes ~90% `dt(0)` cache miss!) + `TimeGrid` hoist + `#[inline]` | **~2.0–2.5×** (`~20–25 ms`) |
| `scaling_multi_gbm_assets/{2,5,10}` (`19.28 / 42.73 / 80.78 ms`) | `ExactMultiGbm::prepare`/`step_at` (`work_size=0`) + `PathState` reuse + `set_indexed_spots` + `TimeGrid` hoist + `Philox` + `value_amount` | **~1.8–2.5×** |
| `mc_greeks/finite_diff_{delta,gamma}_crn` (`36.85 / 54.63 ms`) | `RecordingStream`/`ReplayStream` CRN shock reuse + `TimeGrid` hoist + `Philox` + `value_amount` | **~1.8–2.3×** |
| `european_pricer/paths/10000` (`167.61 ms`), `scaling_european_*`, `mc_parallel_scaling/gbm_*` (`154.21 / 76.14 ms`) | `TimeGrid` slice hoist + `Philox` `next_u01_pair` + `#[inline]` hot methods + `PathState` reuse + `value_amount` | **~1.3–1.6×** |
| `sobol_bridge_price/*` (`6.90 .. 89.06 ms`) | Lazy `PhiloxRng::with_stream` + skip unused `process.metadata()` + `TimeGrid` hoist + `SobolBridge`/`SobolPathStream` `#[inline]` + `Asian::value_amount` | **~1.25–1.5×** |
| `mc_payoffs/{asian_arith,barrier_cont,lookback_cont,autocallable_12q,cliquet_12m,range_accrual_252}` (`16.84..37.83 ms`) | `TimeGrid` hoist + `Philox` (`next_u01` + `next_u01_pair`) + `value_amount` (huge on 95–100% ITM `autocallable`/`cliquet`!) + `#[inline]` | **~1.25–1.6×** |
| `mc_simulate_paths/{gbm_5000x100,heston_2000x52,path_capture_500_of_5000}` (`21.04 / 14.66 / 21.28 ms`) | `runner.rs` `step_at` activation + `TimeGrid` slice hoist + `direct_capture` + `Philox` + `PathState` reuse + `value_amount` | **~1.3–1.8×** |
| `scaling_exact_gbm_steps/{52,126,252,504}` (`0.80..7.59 µs`) | `#[inline]` on `ExactGbm::step` | **~1.2–1.5×** |

---

## 1. Area 1 — MC Engine `PathState` Reuse, `TimeGrid` Hoisting, `#[inline]` & `PhiloxRng`

### 1.1 `PathState` Capacity-Preserving Reset & Bulk Indexed Spots (`finstack-quant/models/src/monte_carlo/traits.rs`)

**Current bottleneck**:
- `run_path_loop` (`engine/simulation.rs:187`), `simulate_path_with_capture` (`engine/simulation.rs:255`), and `simulate_antithetic_pair` (`engine/simulation.rs:369, 385`) construct fresh `PathState::new(0, 0.0)` per path (twice per antithetic pair).
- For `MultiGbmProcess` (`dim = 2..10`) and `LmmProcess` (`dim = 40`), `populate_path_state` calls `state.set_indexed_spot(i, spot)` in a loop, which allocates `Box<PathStateExtras>` (`traits.rs:262-266`) AND spills/grows `SmallVec<[Option<f64>; 4]>` (`4 -> 8 -> 16 -> 32 -> 64`) and `FxHashMap` on **every path**, then drops them on path exit.
- Even for 1D processes, `PathState::new(0, 0.0)` zeroes an 80-byte `fixed: [f64; 10]` array per path and runs drop checks on `Option<Box<PathStateExtras>>`.
- `PathState::set_step_time` (`traits.rs:358`), `set_uniform_random` (`traits.rs:300`), `uniform_random` (`traits.rs:305`), `set_indexed_spot` (`traits.rs:344`), and `StochasticProcess::populate_path_state` (`traits.rs:560`) are missing `#[inline]`.

**Exact edits in `finstack-quant/models/src/monte_carlo/traits.rs`**:
1. Add `#[inline]` to `PathState::set_uniform_random` (L300), `uniform_random` (L305), `set_indexed_spot` (L344), `set_step_time` (L358), and `StochasticProcess::populate_path_state` (L560).
2. Add two `pub(crate)` methods on `impl PathState` (right after `set_indexed_spot` / `set_step_time`, ~L362):
   ```rust
   /// Reset all path-local state for a new path while retaining any heap
   /// capacity already allocated inside `extras`.
   ///
   /// Leaves `fixed` unzeroed because `fixed_set = 0` gates every read of
   /// `self.fixed` (`get_key` checks `self.fixed_set & (1 << idx) != 0`).
   #[inline]
   pub(crate) fn reset(&mut self, step: usize, time: f64) {
       self.step = step;
       self.time = time;
       self.fixed_set = 0;
       self.uniform_random = 0.0;
       if let Some(extras) = self.extras.as_deref_mut() {
           extras.indexed_spots.clear();
           extras.dynamic.clear();
           extras.cashflows.clear();
       }
   }

   /// Populate contiguous multi-asset indexed spots `0..values.len()` in one pass.
   #[inline]
   pub(crate) fn set_indexed_spots(&mut self, values: &[f64]) {
       if values.is_empty() {
           return;
       }
       let indexed_spots = &mut self.extras_mut().indexed_spots;
       if indexed_spots.len() < values.len() {
           indexed_spots.resize(values.len(), None);
       }
       for (slot, &value) in indexed_spots.iter_mut().zip(values) {
           *slot = Some(value);
       }
   }
   ```
3. **Invariant verification**:
   - Every private field of `PathState` (`traits.rs:244-255`): `step`, `time`, `fixed_set`, `uniform_random` are overwritten; `fixed` is private and ONLY read by `get_key` (`traits.rs:290-297`) when `fixed_set & (1 << idx) != 0`; `extras` has `indexed_spots`, `dynamic`, and `cashflows` cleared (all 3 fields of `PathStateExtras`, `traits.rs:233-237`).
   - `get()`, `get_key()`, `spot()`, `variance()`, `uniform_random()`, `cashflows()`, `take_cashflows()`, `drain_cashflows()` all observe 100% identical state to `PathState::new(step, time)`.
   - `set_indexed_spots` preserves any slot `>= values.len()` just like calling `set_indexed_spot(i, v)` in a loop, while doing 1 `extras_mut()` check + at most 1 `resize()` instead of `dim` checks and repeated `4 -> 8 -> 16` reallocations.

### 1.2 Hoist `PathState` into `PathScratch` & `PathBuffers` (`engine/pricing.rs`, `engine/simulation.rs`, `engine/fractional.rs`)

**Exact edits in `finstack-quant/models/src/monte_carlo/engine/pricing.rs`**:
1. Import `PathState` alongside `Discretization, Payoff, RandomStream, StochasticProcess` at line 10.
2. Add fields to `PathScratch<F>` (lines 1146-1158):
   ```rust
   pub(super) path_state: PathState,
   pub(super) path_state_anti: Option<PathState>,
   ```
   Initialize in `PathScratch::new` (lines 1171-1188):
   ```rust
   path_state: PathState::new(0, 0.0),
   path_state_anti: antithetic.then(|| PathState::new(0, 0.0)),
   ```
3. Update `PathScratch::primary(&mut self)` (lines 1192-1202) to include `path_state: &mut self.path_state` in `PathBuffers`.
4. Also in `engine/path_capture.rs:113`: add `#[inline]` to `PathCaptureConfig::should_capture`.

**Exact edits in `finstack-quant/models/src/monte_carlo/engine/simulation.rs`**:
1. Add `pub(crate) path_state: &'a mut PathState` to `PathBuffers<'a>` (lines 44-54).
2. In `run_path_loop` (lines 153-212):
   - Destructure `path_state` from `buffers`.
   - Guard `if !work.is_empty() { work.fill(0.0); }`.
   - Replace `let mut path_state = PathState::new(0, 0.0);` with `path_state.reset(0, 0.0);`.
   - **Hoist `TimeGrid` slices & `needs_uniform` ONCE before the step loop** (eliminates 4 non-inlined cross-crate `TimeGrid` calls/step + 3 bounds checks/step!):
     ```rust
     let times = time_grid.times();
     let dts = time_grid.dts();
     let needs_uniform = payoff.needs_uniform_random();

     path_state.reset(0, 0.0);
     process.populate_path_state(state, path_state);
     if needs_uniform {
         path_state.set_uniform_random(rng.next_u01());
     }
     payoff.on_event(path_state)?;

     for (step, (&dt, window)) in dts.iter().zip(times.windows(2)).enumerate() {
         let t = window[0];
         let next_t = window[1];

         fill_shocks(rng, z, z_raw, step, hook)?;
         disc.step_at(
             StepInterval { index: step, t, dt },
             *process,
             state,
             z,
             work,
         )?;

         path_state.set_step_time(step + 1, next_t);
         process.populate_path_state(state, path_state);
         if needs_uniform {
             path_state.set_uniform_random(rng.next_u01());
         }
         payoff.on_event(path_state)?;
     }

     payoff.value_amount(*currency)
     ```
     *(Note: `TimeGrid` guarantees `times.len() == dts.len() + 1` (`core/src/math/time_grid.rs:252-271`), so `dts.iter().zip(times.windows(2))` visits every `step in 0..num_steps` with exact `(t, next_t, dt)`.)*
3. Apply the **exact same changes** in `simulate_path_with_capture` (lines 221-311):
   - Use `path_state.reset(0, 0.0)` from `buffers`.
   - `if !work.is_empty() { work.fill(0.0); }`.
   - Hoist `let times = self.config.time_grid.times(); let dts = self.config.time_grid.dts(); let needs_uniform = payoff.needs_uniform_random();`.
   - Loop `for (step, (&dt, window)) in dts.iter().zip(times.windows(2)).enumerate()`.
   - Replace `payoff.value(currency)?.amount()` at lines 270, 299, 305 with `payoff.value_amount(currency)?`.
4. Apply the **exact same changes** in `simulate_antithetic_pair` (lines 328-430):
   - Destructure `path_state: path_state_p` and `path_state_anti` from `scratch`.
   - Borrow `let path_state_a = path_state_anti.as_mut().ok_or_else(|| Error::Validation(...))?;`.
   - `if !work.is_empty() { work.fill(0.0); }` and `if !work_anti.is_empty() { work_anti.fill(0.0); }`.
   - `path_state_p.reset(0, 0.0);` and `path_state_a.reset(0, 0.0);`.
   - Hoist `times`, `dts`, and `let needs_uniform = payoff_p.needs_uniform_random();`.
   - Loop `for (step, (&dt, window)) in dts.iter().zip(times.windows(2)).enumerate()`.
   - Replace `payoff_p.value(currency)?.amount()` and `payoff_a.value(currency)?.amount()` (lines 427-428) with `payoff_p.value_amount(currency)?` and `payoff_a.value_amount(currency)?`.
5. Update `finstack-quant/models/src/monte_carlo/engine/fractional.rs:173-179`:
   - Remove `#[cfg(test)]` gate on `use crate::monte_carlo::traits::PathState;` (line 31-32).
   - Construct `let mut path_state = PathState::new(0, 0.0);` and pass `path_state: &mut path_state` inside `PathBuffers`. Public signature of `simulate_path_fractional` stays 100% unchanged!

### 1.3 `PhiloxRng` Lazy Block & Fast Pair Uniforms (`finstack-quant/models/src/monte_carlo/rng/philox.rs`)

**Current bottlenecks**:
1. `PhiloxRng::new` (lines 81-92) and `PhiloxRng::with_stream` (lines 107-118) eagerly execute `rng.generate_block()` (10 Philox rounds) on construction, even when the RNG is a root seed handle only used for `.split()`/`substream()`, or when it is the unused auxiliary uniform stream in `SobolPathStream` (**16,384 wasted 10-round Philox blocks** per `sobol_bridge_price/arithmetic_uniform32_points16384` call!).
2. `PhiloxRng` does not override `RandomStream::next_u01` (`traits.rs:120`, missing `#[inline]`), so every `next_u01()` allocates a 1-element array loop, calls `next_u64()` -> two `next_u32()` -> two `if self.idx >= 4` branches. In `fill_std_normals` (`philox.rs:231-245`), every Box-Muller pair draws 2 uniforms = 4 `u32` words = **exactly 1 Philox block** when `self.idx == 0` or `>= 4`!

**Exact edits in `finstack-quant/models/src/monte_carlo/rng/philox.rs`**:
1. Make `PhiloxRng::new` (L81-92) and `PhiloxRng::with_stream` (L107-118) lazy by removing `rng.generate_block();` and keeping `idx: 4` (which already triggers `generate_block()` lazily on the first draw in `next_u32` / `next_u01` / `next_u01_pair`!):
   ```rust
   #[inline]
   pub fn new(seed: u64) -> Self {
       Self::with_stream(seed, 0)
   }

   #[inline]
   pub fn with_stream(seed: u64, stream_id: u64) -> Self {
       Self {
           key: seed,
           stream_id,
           counter: 0,
           idx: 4, // Lazy: first draw populates block 0.
           block: [0; 4],
           spare_normal: None,
       }
   }
   ```
   *(Keep `with_stream_u01_offset` at L126-140 eager when `word_index != 0` — or leave L137-138 as-is since it needs `block` populated when `word_index == 2`!)*
2. Add private `#[inline] fn next_u01_pair(&mut self) -> (f64, f64)` on `impl PhiloxRng`:
   ```rust
   const INV_2_POW_52: f64 = 1.0 / (1u64 << 52) as f64;

   #[inline]
   fn next_u01_pair(&mut self) -> (f64, f64) {
       if self.idx >= 4 {
           self.generate_block();
       }
       if self.idx == 0 {
           let w0 = (u64::from(self.block[1]) << 32) | u64::from(self.block[0]);
           let w1 = (u64::from(self.block[3]) << 32) | u64::from(self.block[2]);
           self.idx = 4;
           let u1 = ((w0 >> 12) as f64 + 0.5) * Self::INV_2_POW_52;
           let u2 = ((w1 >> 12) as f64 + 0.5) * Self::INV_2_POW_52;
           return (u1, u2);
       }
       (self.next_u01(), self.next_u01())
   }
   ```
3. In `impl RandomStream for PhiloxRng`:
   - Override `#[inline] fn next_u01(&mut self) -> f64`:
     ```rust
     #[inline]
     fn next_u01(&mut self) -> f64 {
         let bits = self.next_u64() >> 12;
         (bits as f64 + 0.5) * Self::INV_2_POW_52
     }
     ```
   - In `fill_std_normals` (L232-233): replace `let u1 = self.next_u01(); let u2 = self.next_u01();` with `let (u1, u2) = self.next_u01_pair();`.
4. **Bit-identity & test check**:
   - `test_philox_matches_random123_reference_vector` (`philox.rs:280`): on first `next_u32()`, `idx == 4` generates block 0 (`counter=0 -> 1`, `idx=0 -> 1`) returning `0x6627_e8d5`, etc. — 100% bit-identical!
   - `test_fill_u01_boundary_words_and_antithetic_mirrors_are_open` (`philox.rs:380`): manually sets `rng.block = [0, 0, u32::MAX, u32::MAX]; rng.idx = 0;` — hits the `self.idx == 0` fast path in `next_u01_pair` identically!
   - `test_philox_reuses_spare_normal_after_odd_request` (`philox.rs:409`): unchanged.
   - `EuropeanPricer::price` (`pricer/european.rs:177`): change `let initial_state = vec![initial_spot];` to `let initial_state = [initial_spot];` (eliminates unnecessary heap alloc per call).

---

## 2. Area 2 — `ExactMultiGbm::prepare`/`step_at` & `ExactGbm` (`discretization/exact.rs`, `process/gbm.rs`)

### 2.1 `ExactGbm::step` `#[inline]` (`finstack-quant/models/src/monte_carlo/discretization/exact.rs:93`)

- Add `#[inline]` to `ExactGbm::step` (L93). Currently `step_at` has `#[inline]` (L74) while `step` does not, preventing cross-crate inlining into `benches/mc_scaling.rs::scaling_exact_gbm_steps` (and hoisting of `dt.sqrt()` / `0.5 * sigma * sigma` / `drift_schedule.is_none()`). 100% bit-identical.

### 2.2 `ExactMultiGbm::prepare` & `step_at` (`finstack-quant/models/src/monte_carlo/discretization/exact.rs:136-240`)

**Current bottleneck**:
- `ExactMultiGbm` is a unit struct (`pub struct ExactMultiGbm;`) with no `prepare()` or `step_at()`.
- On every step of `scaling_multi_gbm_assets/{2,5,10}` (`19.28 / 42.73 / 80.78 ms`), `ExactMultiGbm::step` computes:
  - `process.drift(t, x, drift_vec)` + `process.diffusion(t, x, diff_vec)`
  - `2 * dim` floating-point divisions (`drift_vec[i] / x[i]`, `diff_vec[i] / x[i]`)
  - `dt.sqrt()` + `(mu - 0.5 * sigma * sigma) * dt`
  - `work_size = 5 * dim` (400 bytes zeroed on every path for `dim = 10`).

**Verified workspace-wide unit-struct literal audit**:
A full workspace `rg -n "ExactMultiGbm"` across `finstack-quant/`, `finstack-quant-py/`, `finstack-quant-wasm/`, and `models/README.md` confirmed ONLY TWO call sites use unit-struct syntax `&ExactMultiGbm` (both inside our exclusive write boundary!):
- `finstack-quant/models/src/monte_carlo/simulate/runner.rs:184` -> update to `&ExactMultiGbm::new()`
- `finstack-quant/models/src/monte_carlo/simulate/tests/core.rs:523` -> update to `&ExactMultiGbm::new()`
Every other caller (`exact.rs`, `engine/tests.rs:1714`, `benches/support/fixtures.rs:192`) already uses `ExactMultiGbm::new()`.

**Exact design in `finstack-quant/models/src/monte_carlo/discretization/exact.rs`**:
```rust
#[derive(Debug, Clone)]
struct PreparedMultiGbm {
    dim: usize,
    /// `(t.to_bits(), dt.to_bits())` per grid interval.
    intervals: Vec<(u64, u64)>,
    /// Flat row-major `[step * dim + asset]`: `(mu_i - 0.5 * sigma_i^2) * dt`.
    drift_terms: Vec<f64>,
    /// Flat row-major `[step * dim + asset]`: `sigma_i * sqrt(dt)`.
    vol_sqrt_dts: Vec<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct ExactMultiGbm {
    prepared: Option<PreparedMultiGbm>,
}

impl ExactMultiGbm {
    /// Create a new exact multi-GBM discretization.
    pub fn new() -> Self {
        Self { prepared: None }
    }
}
```
In `impl<P: StochasticProcess + ProportionalDiffusion> Discretization<P> for ExactMultiGbm`:
1. **`prepare(&mut self, process: &P, time_grid: &TimeGrid)`**:
   - Start with `self.prepared = None;` (guarantees empty/invalid preparation clears stale cache).
   - `let dim = process.dim(); let num_steps = time_grid.num_steps();`
   - If `dim == 0 || num_steps == 0`, return.
   - Allocate probe vectors once: `let ones = vec![1.0; dim]; let mut mu = vec![0.0; dim]; let mut sigma = vec![0.0; dim];`.
   - Pre-allocate `intervals` (`num_steps`), `drift_terms` (`num_steps * dim`), `vol_sqrt_dts` (`num_steps * dim`).
   - Loop `for step in 0..num_steps`:
     - `let t = time_grid.time(step); let dt = time_grid.dt(step); let sqrt_dt = dt.sqrt();`
     - `process.drift(t, &ones, &mut mu);`
     - If `process.diffusion(t, &ones, &mut sigma).is_err()`, return (leaves `self.prepared = None`, so `step_at` falls back to `step()` and propagates the exact error).
     - If `!mu.iter().all(|v| v.is_finite()) || !sigma.iter().all(|v| v.is_finite())`, return.
     - Push `(t.to_bits(), dt.to_bits())`; for `i in 0..dim`, push `(mu[i] - 0.5 * sigma[i] * sigma[i]) * dt` and `sigma[i] * sqrt_dt`.
   - Set `self.prepared = Some(PreparedMultiGbm { dim, intervals, drift_terms, vol_sqrt_dts });`.
2. **`#[inline] fn step_at(...)`**:
   ```rust
   #[inline]
   fn step_at(
       &self,
       interval: StepInterval,
       process: &P,
       x: &mut [f64],
       z: &[f64],
       work: &mut [f64],
   ) -> finstack_quant_core::Result<()> {
       if let Some(prep) = &self.prepared
           && prep.dim == process.dim()
           && x.len() >= prep.dim
           && z.len() >= prep.dim
           && let Some(&(t_bits, dt_bits)) = prep.intervals.get(interval.index)
           && t_bits == interval.t.to_bits()
           && dt_bits == interval.dt.to_bits()
       {
           let dim = prep.dim;
           let offset = interval.index * dim;
           let drifts = &prep.drift_terms[offset..offset + dim];
           let vols = &prep.vol_sqrt_dts[offset..offset + dim];
           for i in 0..dim {
               if x[i] == 0.0 {
                   continue;
               }
               x[i] *= (drifts[i] + vols[i] * z[i]).exp();
           }
           return Ok(());
       }
       self.step(process, interval.t, interval.dt, x, z, work)
   }
   ```
3. **`work_size(&self, process: &P) -> usize`**:
   - Return `0` when `self.prepared.as_ref().is_some_and(|p| p.dim == process.dim())`, else `5 * process.dim()`.
   - **Panic-safety guard in `step()`**: Extract the inline body to `fn step_with_work(...)`; in `step()`, if `work.len() < 5 * dim`, allocate a cold local `let mut fallback = vec![0.0; 5 * dim];` and delegate to `step_with_work`. That guarantees `step_at` fallback on a prepared scheme with 0-length `work` NEVER panics!
   - Also keep `step()` ignoring `self.prepared` (just like `ExactGbm::step`), so direct `step()` calls always read `process` live.
4. **Update `MultiGbmProcess::populate_path_state` (`finstack-quant/models/src/monte_carlo/process/gbm.rs:456-463`)**:
   ```rust
   #[inline]
   fn populate_path_state(&self, x: &[f64], state: &mut PathState) {
       if let Some(&spot) = x.first() {
           state.set_key(StateKey::Spot, spot);
       }
       state.set_indexed_spots(x);
   }
   ```
5. **Consistency note (`simulate/tests/core.rs:523`)**:
   `single_factor_correlated_and_internally_correlated_arms_match_the_engine` asserts `simulate_paths(&s).unwrap().values == engine_states(&process, &ExactMultiGbm::new(), ...)`. Because Area 5E updates `simulate/runner.rs:710, 719` to call `scheme.step_at(...)`, BOTH `simulate_paths` and `McEngine` execute the exact same `ExactMultiGbm::step_at` path, preserving **100% bit-identity** (and eliminating the 1-ULP `((r-q)*x)/x` roundoff of unprepared `step()`!).

---

## 3. Area 3 — `Payoff::value_amount`: Eliminating Per-Path `Money` Float↔ASCII Round-Trip

### 3.1 Mathematical Proof of Bit-Identity & Exact Contract Preservation

Trace `Money::from_model_value(x, currency)?.amount()` (`core/src/money/types.rs:342-347, 386-393, 542-544`; `core/src/decimal.rs:264-459`) and `Money::new(x, currency)?.amount()` (`core/src/money/types.rs:309-311, 517-533`):

1. **Zero (`x == 0.0`, including `-0.0`)**:
   - Both `f64_to_decimal_model_value(-0.0)` and `f64_to_decimal(-0.0)` return `Decimal::ZERO` (positive), `Money::from_decimal` keeps `Decimal::ZERO`, and `decimal_to_f64_nearest(Decimal::ZERO)` returns `+0.0` (`0x0000_0000_0000_0000`).
   - Fast path `if amount == 0.0 { return Ok(0.0); }` is **bit-identical** (`-0.0 -> +0.0`).
2. **Normal round-trip band (`1.0e-12 <= |x| <= 1.0e28`)**:
   - `shortest_parts(x)` formats `value.abs()` via Rust's `{:e}`, producing the shortest round-trip decimal $D(x) = \pm c \cdot 10^p$.
   - For any finite binary64, $D(x)$ has at most **17 significant digits** ($\text{frac\_len} \le 16$, $c < 10^{17}$).
   - For $|x| \ge 10^{-12}$, the scientific exponent satisfies $E \ge -12$, so $p = E - \text{frac\_len} \ge -12 - 16 = -28$. Therefore `power >= -Decimal::MAX_SCALE (-28)` holds unconditionally: **zero scale-28 rounding** occurs in `f64_to_decimal_model_value`, and **zero scale overflow** occurs in `f64_to_decimal`.
   - For $|x| \le 10^{28}$, the exact value of $D(x)$ satisfies $|D(x)| \le 10^{28} < 2^{96} - 1 \approx 7.9228 \times 10^{28}$ (`MAX_COEFFICIENT`), and $10^{28} < 2^{128}$, so `decimal_from_parts` ALWAYS succeeds and stores $D(x)$ **exact and unrounded**.
   - `decimal_to_f64_nearest(dec)` converts `dec == D(x)` back to `f64` with exact single-rounding nearest-even (either Clinger exact `f64` division when $|m| \le 2^{53}, s \le 22$, or stdlib `str::parse::<f64>()`). By the defining shortest-round-trip property of Rust's `{:e}`, parsing $D(x)$ with round-to-nearest-even is **mathematically guaranteed to return bit-identical `x`**.
   - Therefore, for ALL `x` with `1e-12 <= |x| <= 1e28`, `Ok(x)` is **100% bit-identical** to BOTH `Money::from_model_value(x, currency)?.amount()` AND `Money::new(x, currency)?.amount()`!
3. **Boundary / Extreme / Non-Finite (`0.0 < |x| < 1e-12`, `|x| > 1e28`, `NaN`, `±inf`)**:
   - Note: for `NaN`, `(1e-12..=1e28).contains(&NaN)` is `false`; for `±inf`, `(1e-12..=1e28).contains(&+inf)` is `false`.
   - Delegates directly to `Money::from_model_value(amount, currency)?.amount()` (for model-value payoffs) or `Money::new(amount, currency)?.amount()` (for strict payoffs `Digital` and `AutocallablePayoff`).
   - Preserves **100%** of tiny half-even rounding below `1e-28` / zeroing below `0.5e-28`, exact `Decimal::MAX` (`7.9228e28`) overflow boundary, and exact `InputError::{NonFiniteValue, ConversionOverflow}` variants!

### 3.2 Public Trait & Parity Verification

- **Parity**: `finstack-quant-py/parity_contract.toml:506-508` explicitly marks the `Payoff` trait as Rust-only (`# Rust-only: engine/process/discretization/RNG/payoff graph`). Zero Python/WASM/schema changes!
- **Downstream compatibility**: Adding a **defaulted** method `fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64> { Ok(self.value(currency)?.amount()) }` to `pub trait Payoff` (`traits.rs:842-904`) preserves 100% source compatibility with all 30+ existing `Payoff` impls across `models`, `valuations`, `benches`, and tests.
- **Public API Docs (`scripts/check_public_api_input_docs.py` & `-D missing_docs`)**: Include a full doc comment with `# Arguments` documenting `* \`currency\` - ISO-4217 currency in which the undiscounted payoff is denominated and validated before extracting its scalar \`f64\` amount.` and `# Errors`.

### 3.3 Exact Edits for `Payoff::value_amount`

1. **`finstack-quant/models/src/monte_carlo/traits.rs:869-870`**: Add `#[inline] fn value_amount(&self, currency: Currency) -> finstack_quant_core::Result<f64>` with default `{ Ok(self.value(currency)?.amount()) }` and full `# Arguments` / `# Errors` doc comment.
2. **`finstack-quant/models/src/monte_carlo/payoff/state_check.rs`** (re-export `pub(crate)` from `payoff/mod.rs:20`):
   - Add `#[inline]` to `require_finite_state` (L10).
   - Add `#[inline] pub(crate) fn model_value_amount(amount: f64, currency: Currency) -> finstack_quant_core::Result<f64>` and `#[inline] pub(crate) fn strict_money_amount(amount: f64, currency: Currency) -> finstack_quant_core::Result<f64>` using `SAFE_DECIMAL_ROUNDTRIP_MIN = 1.0e-12` and `SAFE_DECIMAL_ROUNDTRIP_MAX = 1.0e28`.
3. **Override `value_amount` on ALL 10 built-in payoffs** (matching each payoff's exact `Money::from_model_value` vs `Money::new` semantics!):
   - `payoff/vanilla.rs`:
     - `European` (L92): `model_value_amount(self.option_type.intrinsic(self.terminal_spot, self.strike) * self.notional, currency)` + add `#[inline]` to `on_event` (L81) & `value_amount`.
     - `Digital` (L174): **`strict_money_amount`** (L182 uses `Money::new`!) + `#[inline]` on `on_event` (L163) & `value_amount`.
     - `Forward` (L259): `model_value_amount(payoff * self.notional, currency)` + `#[inline]` on `on_event` (L248) & `value_amount`.
   - `payoff/asian.rs`:
     - `Asian` (L415): `model_value_amount(self.option_type.intrinsic(self.compute_average(), self.strike) * self.notional, currency)` + `#[inline]` on `value_amount`.
     - `AsianPair` (L495): `self.arithmetic.value_amount(currency)` (and optionally `pub(crate) fn control_value_amount(&self, currency: Currency) -> Result<f64> { self.geometric.value_amount(currency) }`).
   - `payoff/barrier.rs`:
     - `BarrierOptionPayoff` (L447): extract private `fn raw_amount(&self) -> f64` shared by `value` and `value_amount`, call `model_value_amount(self.raw_amount(), currency)`; add `#[inline]` to `BarrierMonitoring::observes` (L122), `BarrierOptionPayoff::on_event` (L367), `value_amount`.
   - `payoff/lookback.rs`:
     - `Lookback` (L304): `model_value_amount(intrinsic * self.notional, currency)`; add `#[inline]` to `on_event` (L286), `value_amount`; precompute `vol_sq: f64` in `ContinuousExtremum` (L24-46, `self.vol_sq * dt`).
     - `FloatingStrikeLookback` (L481): `model_value_amount(payoff * self.notional, currency)`; add `#[inline]` to `on_event` (L458), `value_amount`.
   - `payoff/autocallable.rs`:
     - `AutocallablePayoff` (L369): **`strict_money_amount`** (L378 uses `Money::new`!) + `#[inline]` on `on_event` (L286), `value_amount`.
   - `payoff/cliquet.rs`:
     - `CliquetCallPayoff` (L249): `model_value_amount(self.compute_return().max(0.0) * self.notional, currency)` + `#[inline]` on `on_event` (L224), `value_amount`; pre-size `reset_spots: Vec::with_capacity(reset_dates.len())` in `new()` (L158).
   - `payoff/range_accrual.rs`:
     - `RangeAccrualPayoff` (L243): `if total_obs == 0 { return Ok(0.0); } model_value_amount(payoff, currency)` + `#[inline]` on `is_in_range` (L205), `on_event` (L211), `value_amount`.
4. **Engine call sites**: `engine/simulation.rs:211, 270, 299, 305, 427, 428` -> `payoff.value_amount(currency)?`.
5. **Bit-pin verification**: `tests/performance/brownian_bridge.rs:398-419` checks `to_bits()` on `captured.payoff_value`, `path.final_value`, and the entire serialized `MonteCarloResult`. Because `Asian::value_amount` is bit-identical to `Asian::value(ccy)?.amount()`, all Brownian bridge bit-pins pass verbatim.

---

## 4. Area 4 — Sobol Auxiliary `PhiloxRng`, `process.metadata()` & `SobolBridge` (`pricer/path_dependent/{pricer,sobol_bridge}.rs`)

**Current bottlenecks**:
1. `pricer.rs:282`: `PhiloxRng::with_stream(seed ^ SOBOL_AUX_DOMAIN_SALT, path_id as u64)` ran 10 Philox rounds eagerly on every path even though `Asian`/`European` never call `fill_u01` -> **eliminated automatically by lazy `PhiloxRng::with_stream` in Area 1.3** (and because `Asian::needs_uniform_random()` inlines to constant `false`, LLVM dead-store-eliminates the unused `aux` field!).
2. `pricer.rs:154-159, 234` (`price_with_sobol`): calls `process.metadata()` TWICE (allocating `BTreeMap<String, f64>`, 4 `String`s, `Vec<String>` twice!) even when `capture_enabled == false`, then discards both in `finalize_captured_result`!
3. `pricer.rs:377` (`price_asian_pair`): passes `Some(&process.metadata())` even though line 346 rejects path capture!
4. `pricer.rs:674` (`run_grid`): allocates `process.metadata()` even when `!self.config.path_capture.enabled`!
5. `pricer.rs:150`: `self.config.engine_config(time_grid.clone())` clones `TimeGrid` (two `Vec<f64>`s) unnecessarily when `engine.config().time_grid` already owns it.
6. `pricer.rs:141, 673, 833`: `let initial_state = vec![initial_spot];` allocates a 1-element `Vec` on the heap instead of `[initial_spot]`.
7. `sobol_bridge.rs:43, 63, 116`: `SobolBridge::fill`, `weighted_shock`, and `SobolPathStream::fill_std_normals` are missing `#[inline]`.

**Exact edits**:
1. **`engine/pricing.rs:670-697`**: Change `finalize_captured_result`'s 4th parameter from `process_params: ProcessParams` to `process_params: Option<ProcessParams>` (only 2 `pub(crate)` callers: `pricing.rs:659` passes `Some(process_params)`, `pricer.rs:230` passes `process_params`). Inside `if capture_enabled`, extract `let process_params = process_params.ok_or_else(|| Error::Internal("missing process metadata for path capture".into()))?;`.
   - Also add a small `pub(crate)` helper `McEngine::price_with_optional_capture(&self, inputs, process_params: Option<ProcessParams>) -> Result<MonteCarloResult>` (used by `price_with_capture` with `Some(process_params)` and `run_grid` with `capture_enabled.then(|| process.metadata())`), so non-capturing `PathDependentPricer::price` / `price_with_paths_and_grid` NEVER allocate `process.metadata()`.
2. **`pricer/path_dependent/pricer.rs`**:
   - Line 141, 673, 833: `[initial_spot]` stack array instead of `vec![initial_spot]`.
   - Line 150: move `time_grid` directly into `engine_config` and pass `&engine.config().time_grid` to `for_each_sobol_path` (zero `TimeGrid` clone!).
   - Lines 154-159, 230-235: compute `let process_params = capture_enabled.then(|| process.metadata());` ONCE, pass `process_params.as_ref()` to `validate_runtime` and `process_params` to `finalize_captured_result`.
   - Line 259 (`for_each_sobol_path`): allocate `z_increments` with capacity `if bridge.is_some() { sobol_dimension } else { 0 }`.
   - Line 377 (`price_asian_pair`): pass `None` instead of `Some(&process.metadata())`.
   - Line 674-688 (`run_grid`): call `engine.price_with_optional_capture(..., self.config.path_capture.enabled.then(|| process.metadata()))`.
   - **DO NOT** alter `overall.update(discounted_value)` at line 200 or `weighted_shock` arithmetic (`sobol_bridge.rs:63-78`): `tests/performance/brownian_bridge.rs` bit-pins the entire `MonteCarloResult` and every captured increment!
3. **`pricer/path_dependent/sobol_bridge.rs`**:
   - Add `#[inline]` to `SobolBridge::fill` (L43), `weighted_shock` (L63), `SobolPathStream::new` (L96), `fill_u01` (L112), and `fill_std_normals` (L116).

---

## 5. Area 5 — High-ROI `mc_extended` Hotspots

### 5A. Streaming `price_with_lrm_greeks_from_payoff` (`pricer/path_dependent/pricer.rs:755-927`)

**Baseline**: `mc_greeks/lrm_delta_vega` = **70.88 ms** (5,000 paths × 52 steps — ~4× slower than plain GBM!).

**Exact streaming design (100% preserving `models_parity_golden.json` quantiles AND `require_lrm_capture_fits`)**:
1. Keep ALL existing validations at lines 767-824 verbatim (including `self.require_lrm_capture_fits(num_steps)?;`, uniform grid check, positive spot/vol/df checks, `supports_lrm_greeks()`, no Sobol/antithetic/drift_schedule).
2. Build `engine_config` with `antithetic = false` and `path_capture = PathCaptureConfig::new()` (no `PathDataset`, no `with_payoffs()`!), validate with `engine.validate_runtime(process, &[initial_spot], discount_factor, None)?`, `McEngine::validate_scheme_pairing(process, &disc)?`, `engine.validate_payoff_schedule(payoff)?`, and `let (disc, _) = engine.prepare_run(process, &disc)?;`.
3. Precompute grid invariants ONCE outside the path loop:
   - `let times = engine.config().time_grid.times();`
   - `let dts = engine.config().time_grid.dts();`
   - `let sqrt_dts: Vec<f64> = dts.iter().map(|&dt| dt.sqrt()).collect();`
   - `let inv_vol = 1.0 / vol;`
   - `let delta_score_mult = 1.0 / (initial_spot * vol * sqrt_dts[0]);`
4. Partition `0..self.config.num_paths` using `parallel_path_chunks(self.config.num_paths, self.config.chunk_size)` (expose `parallel_path_chunks` as `pub(crate)` in `engine/pricing.rs:84`, and `apply_captured_path_statistics_from_values(estimate: Estimate, values: &mut [f64]) -> Result<Estimate>` in `captured_path_stats.rs`!).
5. Per chunk (serial or Rayon `into_par_iter()` when `self.config.use_parallel` on `#[cfg(not(target_arch = "wasm32"))]`), allocate ONE chunk-local `payoff_local = payoff.clone()`, `mut path_state = PathState::new(0, 0.0)`, `price_stats = OnlineStats::new()`, `delta_stats = OnlineStats::new()`, `vega_stats = OnlineStats::new()`, and `final_values = Vec::with_capacity(range.len())`:
   - For each `path_id in range`:
     - `let mut path_rng = rng.substream(path_id as u64);`
     - `let mut state = [initial_spot];`
     - `let mut z = [0.0];`
     - `payoff_local.reset();`
     - `path_state.reset(0, 0.0);`
     - `process.populate_path_state(&state, &mut path_state);`
     - `if needs_uniform { path_state.set_uniform_random(path_rng.next_u01()); }`
     - `payoff_local.on_event(&mut path_state)?;`
     - `let mut first_shock = 0.0; let mut vega_score = 0.0;`
     - `for (step, ((&dt, &sqrt_dt), window)) in dts.iter().zip(&sqrt_dts).zip(times.windows(2)).enumerate()`:
       - `path_rng.fill_std_normals(&mut z)?;`
       - `let shock = z[0];`
       - `if step == 0 { first_shock = shock; }`
       - `vega_score += (shock * shock - 1.0) * inv_vol - sqrt_dt * shock;`
       - `disc.step_at(StepInterval { index: step, t: window[0], dt }, process, &mut state, &z, &mut [])?;`
       - `path_state.set_step_time(step + 1, window[1]);`
       - `process.populate_path_state(&state, &mut path_state);`
       - `if needs_uniform { path_state.set_uniform_random(path_rng.next_u01()); }`
       - `payoff_local.on_event(&mut path_state)?;`
     - `let undiscounted = payoff_local.value_amount(currency)?;`
     - `let discounted = undiscounted * discount_factor;`
     - Reject non-finite `discounted` with the same `Error::Validation` message as `validate_discounted_payoff`.
     - `price_stats.update(discounted)?;`
     - `delta_stats.update(discounted * (first_shock * delta_score_mult))?;`
     - `vega_stats.update(discounted * vega_score * 0.01)?;`
     - `final_values.push(discounted);`
6. Merge chunks in deterministic chunk order:
   - `combined_price.merge(&chunk_price)?`, `combined_delta.merge(&chunk_delta)?`, `combined_vega.merge(&chunk_vega)?`.
   - Extend `all_final_values.extend(chunk_values)`.
   - Compute `price_est = Estimate::from_stats(&combined_price)?.with_num_simulated_paths(combined_price.get_count())`, apply `apply_captured_path_statistics_from_values(price_est, &mut all_final_values)?` so `median`, `percentile_25`, `percentile_75`, `min`, `max` are **100% bit-identical** to `models_parity_golden.json`!
   - Wrap `MoneyEstimate::from_estimate(price_est, currency)?`, `Estimate::from_stats(&combined_delta)?`, `Estimate::from_stats(&combined_vega)?`.
7. **Precision & Parity Verification**:
   - `price.mean`, `price.stderr`, `price.ci_95`, `price.{median,p25,p75,min,max}`: **100% BIT-IDENTICAL** to before AND `greeks.price.mean.amount().to_bits() == plain(spot, vol).to_bits()` (`tests.rs:603-607`)!
   - `delta`, `vega`: exact shock `z` directly avoids `exp`+`ln` roundtrip (~1e-14 error vs `5e-13` in `seeded_gbm_asian_prices_and_scores_match_independent_reference` at `tests.rs:1068` and `1e-9` in `test_models_wasm_parity.py:61`!).
   - Serial ≡ parallel **100% bit-identical**!

### 5B. `CreditLineDiscretization::prepare`/`step_at` & `CreditLineProcess::populate_path_state` (`discretization/credit_line.rs`, `process/credit_line.rs`)

**Baseline**: `mc_processes/credit_line` = **47.11 ms** (2,000 paths × 52 steps = 453 ns/step).

**Exact edits**:
1. **`finstack-quant/models/src/monte_carlo/process/credit_line.rs:409-420`**:
   Replace string-keyed `state.set(state_keys::SPOT, ...)`, `state.set(state_keys::SHORT_RATE, ...)`, `state.set("credit_spread", ...)` with O(1) indexed `state.set_key(StateKey::Spot, x[0])`, `state.set_key(StateKey::ShortRate, x[1])`, `state.set_key(StateKey::CreditSpread, x[2])` and add `#[inline]`.
2. **`finstack-quant/models/src/monte_carlo/discretization/credit_line.rs`**:
   - Add private `PreparedCreditLine` (`fingerprint: CreditLineFingerprint`, `steps: Vec<PreparedCreditLineStep>`) to `CreditLineDiscretization` (initialize `prepared: None` in `new()`).
   - `PreparedCreditLineStep` stores per grid step:
     - `t_bits: u64`, `dt_bits: u64`
     - Utilization OU constants (`util_exp_kappa_dt`, `util_std` — matching `ou_exact_step` lines 73-78 bit-for-bit!)
     - `PreparedRateStep`: `Fixed`, `Floating { exp_kappa_dt, theta_contribution, std_dev }` (matching lines 193-201 bit-for-bit!), or `DeterministicForward { rate }` (matching lines 210-213 bit-for-bit!)
     - Credit spread CIR QE constants: `cir_exp_kappa_dt = (-cir.kappa * dt).exp()`, `cir_one_minus_exp = -(-cir.kappa * dt).exp_m1()`, `cir_integrated_decay`, `cir_sqrt_integrated_decay`, `cir_immigration = cir.theta * cir_one_minus_exp` (matching `qe_common::qe_conditional_moments_with_exp` + `qe_regime_with_exp` bit-for-bit, then calling `QeRegime::sample(z_corr[2])` — **ZERO edits to `qe_common.rs`**, avoiding any conflict with Feature #12!).
   - `CreditLineFingerprint` stores `util.{kappa, sigma}`, `cir.{kappa, theta, sigma}`, `time_offset`, and rate variant/parameters as `u64` bits so `matches_process(process)` guarantees 100% cache safety if a prepared `CreditLineDiscretization` is ever stepped with a different `CreditLineProcess`.
   - Implement `prepare(&mut self, process: &CreditLineProcess, time_grid: &TimeGrid)` (clears `self.prepared = None` first; clears and returns on empty grid or `sigma_variance` error so fallback propagates the error).
   - Implement `#[inline] fn step_at(...)`: on fingerprint + `(index, t_bits, dt_bits)` match and `x.len() == 3 && z.len() == 3`, compute correlated shocks into stack `[0.0_f64; 3]` (if `cholesky_factor.is_some()`), apply precomputed OU + rate + CIR QE steps with **zero `exp`/`exp_m1` calls** (only `sqrt` inside CIR QE Case A!). Fall back to `self.step(...)` on any mismatch.
   - Keep `step()` and `step_with_rate_shock()` public signatures and behavior 100% unchanged (so `valuations/fixed-income/src/revolving_credit/pricing/path_generator.rs` is unaffected).

### 5C. `ExactSchwartzSmith` Per-Step `Vec` + `step_at` (`discretization/schwartz_smith.rs`, `process/schwartz_smith.rs`)

**Baseline**: `mc_processes/schwartz_smith` = **49.65 ms** (caused by ~90% cache miss rate on `TimeGrid::uniform(1.0, 52)` because `ExactSchwartzSmith` cached only `dt(0)`!).

**Exact edits**:
1. **`finstack-quant/models/src/monte_carlo/discretization/schwartz_smith.rs`**:
   - Replace `prepared: Option<SsStepConstants>` with `prepared: Option<PreparedSchwartzSmith>`:
     ```rust
     #[derive(Debug, Clone)]
     struct PreparedSchwartzSmith {
         params_bits: [u64; 6], // [kappa, sigma_x, lambda_x, mu_y, sigma_y, rho_xy]
         steps: Vec<SsPreparedStep>,
     }

     #[derive(Debug, Clone, Copy)]
     struct SsPreparedStep {
         dt_bits: u64,
         exp_kappa_dt: f64,
         lambda_shift: f64,       // lambda_x * one_minus_exp_over_kappa
         x_std: f64,
         y_drift: f64,            // mu_y * dt
         y_std: f64,              // sigma_y * sqrt_dt
         transition_rho: f64,
         independent_weight: f64,
     }
     ```
   - In `prepare(&mut self, process: &SchwartzSmithProcess, time_grid: &TimeGrid)`: clear `self.prepared = None;`; if `time_grid.num_steps() == 0`, return; build `steps` for every `step in 0..time_grid.num_steps()` using `SsStepConstants::compute(..., time_grid.dt(step))` (exact same formulas -> **100% bit-identical** to `step()`!).
   - Implement `#[inline] fn step_at(...)`: verify `params_bits` matches and `steps.get(interval.index)` has `c.dt_bits == interval.dt.to_bits()`, then:
     ```rust
     let x_mean = x[0] * c.exp_kappa_dt - c.lambda_shift;
     x[0] = x_mean + c.x_std * z[0];
     let y_shock = c.transition_rho * z[0] + c.independent_weight * z[1];
     x[1] = x[1] + c.y_drift + c.y_std * y_shock;
     return Ok(());
     ```
   - Add `#[inline]` to `ExactSchwartzSmith::step` (computes inline directly, or checks `steps.first()` if desired; inline compute is clean and cache-bug-proof!).
2. **`finstack-quant/models/src/monte_carlo/process/schwartz_smith.rs:297`**: Add `#[inline]` to `SchwartzSmithProcess::populate_path_state`.

### 5D. CRN Shock Replay in `finite_diff.rs` (`finstack-quant/models/src/monte_carlo/greeks/finite_diff.rs`)

**Baseline**: `mc_greeks/finite_diff_delta_crn` = **36.85 ms**, `mc_greeks/finite_diff_gamma_crn` = **54.63 ms**.

**Exact design**:
1. Add two tiny private `RandomStream` adapters inside `greeks/finite_diff.rs`:
   - `RecordingStream<'a, R>`: wraps `&'a mut R` + `&'a mut Vec<f64>` (`normals`) + `&'a mut Vec<f64>` (`uniforms`). `fill_std_normals` delegates to `inner` and `normals.extend_from_slice(out)`; `fill_u01` delegates to `inner` and `uniforms.extend_from_slice(out)`.
   - `ReplayStream<'a>`: borrows `&'a [f64]` (`normals`) + `&'a [f64]` (`uniforms`) with `n_cursor`/`u_cursor`. `fill_std_normals` copies slice via `.get(start..end).ok_or_else(|| Error::Internal(...))?`; `fill_u01` copies via `.get(start..end)` (zero panics/unwraps!).
2. Replace `paired_per_path_payoffs` (lines 128-205) with a streaming `paired_stencil_stats<R, P, D, F, const K: usize>(inputs, initial_states: &[[f64; 1]; K], combine: impl Fn([f64; K]) -> f64) -> Result<(f64, f64)>`:
   - Reuses a single `recorded_normals: Vec<f64>` (pre-sized to `num_steps * num_factors`) and `recorded_uniforms: Vec<f64>` (pre-sized to `if payoff.needs_uniform_random() { num_steps + 1 } else { 0 }`) across ALL paths (zero per-path heap allocs!).
   - On each `path_id in 0..cfg.num_paths`:
     - `recorded_normals.clear(); recorded_uniforms.clear();`
     - Leg `0`: simulates with `RecordingStream` on `rng.split(path_id as u64)?`.
     - Legs `1..K`: simulate with `ReplayStream` (ZERO RNG/Box-Muller work!).
     - Immediately feeds `combine(leg_values)` into `OnlineStats::update` (eliminates `Vec<Vec<f64>>` allocation too!).
   - **100% bit-identical** for both plain and antithetic CRN, both `finite_diff_delta_from_inputs` (`K=2`) and `finite_diff_gamma_from_inputs` (`K=3`), and payoffs with `needs_uniform_random() == true` (e.g. continuous barriers/lookbacks)!

### 5E. `simulate/runner.rs` `step_at` Activation & `TimeGrid` Slice Hoisting (`simulate/runner.rs`, `simulate/tests/core.rs`)

**Baseline**: `mc_simulate_paths/gbm_5000x100` = **21.04 ms**, `heston_2000x52` = **14.66 ms**.

**Exact edits in `finstack-quant/models/src/monte_carlo/simulate/runner.rs`**:
1. Line 37: import `StepInterval` from `crate::monte_carlo::traits`.
2. Line 184: change `&ExactMultiGbm` -> `&ExactMultiGbm::new()`.
3. Before the `fill` closure (~line 647): hoist slices once:
   ```rust
   let times = time_grid.times();
   let dts = time_grid.dts();
   let capture_times = capture_grid.times();
   let direct_capture = integration_grid.is_none();
   ```
4. Inside `fill` (lines 686-727):
   - Guard `if !s.work.is_empty() { s.work.fill(0.0); }` and (when antithetic) `if !s.work_anti.is_empty() { s.work_anti.fill(0.0); }`.
   - Loop `for (step, (&dt, window)) in dts.iter().zip(times.windows(2)).enumerate()` with `let (t, next_t) = (window[0], window[1]);` and `let interval = StepInterval { index: step, t, dt };`.
   - **Replace lines 710 & 719**: call `scheme.step_at(interval, process, &mut s.state, &s.z, &mut s.work)?;` and `scheme.step_at(interval, process, &mut s.state_anti, &s.z, &mut s.work_anti)?;`!
   - Replace lines 711-713: `let capture = if direct_capture { Some(step + 1) } else { (next_t.to_bits() == capture_times[next_capture].to_bits()).then_some(next_capture) };` (eliminates cross-crate `TimeGrid::time` calls and unnecessary bit compares when no hidden local-vol tenor knots were inserted!).
5. Update `simulate/tests/core.rs:523`: `&ExactMultiGbm` -> `&ExactMultiGbm::new()`.

### 5F. Low-Complexity `#[inline]` Hygiene on Remaining `mc_extended` Processes/Discretizations
- `discretization/euler.rs:56, 108`: add `#[inline]` to `EulerMaruyama::step` and `LogEuler::step` (do NOT turn `LogEuler` into a stateful struct; `dt.sqrt()` is ~2 ns vs `LocalVolSurface::value` in M3 Feature #18).
- `process/local_vol.rs:167, 172`: add `#[inline]` to `LocalVolProcess::drift` and `LocalVolProcess::diffusion`.
- `process/cir.rs:168`: add `#[inline]` to `CirProcess::populate_path_state`.
- `process/ou.rs:338`: add `#[inline]` to `HullWhite1FProcess::populate_path_state` (let's verify exact line — yes, `rg` reported line 338!).

---

## 6. Complete File-by-File Edit Manifest (Strictly Inside `finstack-quant/models/src/monte_carlo/**`)

| # | File | Changes | Production LOC Impact |
|---|---|---|---|
| 1 | `traits.rs` | `PathState::{reset, set_indexed_spots}`, `Payoff::value_amount` (with full `# Arguments` doc), `#[inline]` on `PathState`/`StochasticProcess` hot accessors | ~905 -> ~955 (< 2,000) |
| 2 | `rng/philox.rs` | Lazy `new`/`with_stream` (`idx: 4`), `next_u01_pair`, override `#[inline] next_u01` | ~258 -> ~278 (< 2,000) |
| 3 | `engine/pricing.rs` | `PathScratch::{path_state, path_state_anti}`, `finalize_captured_result` `Option<ProcessParams>`, `price_with_optional_capture`, `pub(crate) parallel_path_chunks` | ~1,232 -> ~1,260 (< 2,000) |
| 4 | `engine/simulation.rs` | `PathBuffers::path_state`, `path_state.reset(0, 0.0)`, hoist `times`/`dts`/`needs_uniform`, `payoff.value_amount`, skip empty `work.fill` | ~431 -> ~445 (< 2,000) |
| 5 | `engine/fractional.rs` | Pass local `PathState` into `PathBuffers` (signature unchanged) | ~180 -> ~182 (< 2,000) |
| 6 | `engine/path_capture.rs` | `#[inline]` on `should_capture` | unchanged |
| 7 | `captured_path_stats.rs` | Expose `pub(crate) fn apply_captured_path_statistics_from_values(estimate, &mut [f64])` shared by `apply_captured_path_statistics` & streaming LRM | ~33 -> ~42 (< 2,000) |
| 8 | `discretization/exact.rs` | `#[inline]` on `ExactGbm::step`; `PreparedMultiGbm` + `ExactMultiGbm::{prepare, step_at, work_size}` + non-panicking `step` fallback | ~241 -> ~335 (< 2,000) |
| 9 | `discretization/euler.rs` | `#[inline]` on `EulerMaruyama::step`, `LogEuler::step` | unchanged |
| 10 | `discretization/schwartz_smith.rs` | Per-step `Vec<SsPreparedStep>` + process fingerprint + `step_at` + `#[inline]` | ~150 -> ~200 (< 2,000) |
| 11 | `discretization/credit_line.rs` | `PreparedCreditLine` (`Vec<PreparedCreditLineStep>` + fingerprint) + `prepare`/`step_at` (zero `qe_common.rs` edits) | ~250 -> ~390 (< 2,000) |
| 12 | `process/gbm.rs` | `MultiGbmProcess::populate_path_state` uses `set_indexed_spots` + `#[inline]` | unchanged |
| 13 | `process/credit_line.rs` | `CreditLineProcess::populate_path_state` uses `set_key` (`Spot`, `ShortRate`, `CreditSpread`) + `#[inline]` | unchanged |
| 14 | `process/schwartz_smith.rs` | `#[inline]` on `populate_path_state` | unchanged |
| 15 | `process/local_vol.rs` | `#[inline]` on `drift`, `diffusion` | unchanged |
| 16 | `process/cir.rs`, `process/ou.rs` | `#[inline]` on `populate_path_state` | unchanged |
| 17 | `payoff/{mod,state_check,vanilla,asian,barrier,lookback,autocallable,cliquet,range_accrual}.rs` | `model_value_amount` / `strict_money_amount` helpers + `value_amount` overrides on all 10 built-in payoffs + `#[inline]` on `on_event`/`require_finite_state`/`observes` + `vol_sq` in `ContinuousExtremum` | +~120 total across 10 small files |
| 18 | `pricer/european.rs` | Stack `[initial_spot]` | unchanged |
| 19 | `pricer/path_dependent/{pricer,sobol_bridge}.rs` | Skip unused `process.metadata()`, avoid `TimeGrid` clone, stack `[initial_spot]`, streaming `price_with_lrm_greeks_from_payoff` (preserving exact quantiles & cap error), `#[inline]` on `SobolBridge`/`SobolPathStream` | ~952 -> ~970 (< 2,000) |
| 20 | `greeks/finite_diff.rs` | `RecordingStream`/`ReplayStream` CRN shock reuse + streaming `paired_stencil_stats` | ~349 -> ~425 (< 2,000) |
| 21 | `simulate/{runner,tests/core}.rs` | Activate `scheme.step_at`, hoist `times`/`dts`/`direct_capture`, `&ExactMultiGbm::new()` | ~765 -> ~775 (< 2,000) |

**Disjointness check**: ZERO overlap with Feature #9 (`process/lmm.rs`, `discretization/lmm_predictor_corrector.rs`), Feature #10 (`discretization/{rough_heston,rough_bergomi,cheyette_rough}.rs`, `rng/{volterra,fbm}.rs`), Feature #11 (`pricer/lsq.rs`, `pricer/lsmc/*`), or Feature #12 (`discretization/{qe_common,qe_heston,qe_cir,exact_hw1f}.rs`). *(Optional follow-up after merge: `process/lmm.rs:395-397` can also call `state.set_indexed_spots(&x[..n])`, and `credit_line.rs` can reuse Feature #12's `qe_common` prepared helper if desired.)*

---

## 7. Required New Unit Tests & Verification Plan

### New Unit Tests to Add (inside `#[cfg(test)]` of modified files)
1. **`traits.rs`**: `path_state_reset_clears_fixed_indexed_dynamic_and_cashflows_while_retaining_capacity` — verify `reset(0, 0.0)` clears all fixed keys, indexed spots, dynamic keys, cashflows, and `uniform_random`, leaves zero stale leaks, and retains `extras` allocation capacity across resets.
2. **`payoff/vanilla.rs` (or `payoff/state_check.rs`)**: `value_amount_helpers_match_money_bit_for_bit_across_domain_and_boundaries` — test `model_value_amount` vs `Money::from_model_value(x, USD).map(|m| m.amount())` and `strict_money_amount` vs `Money::new(x, USD).map(|m| m.amount())` for `0.0`, `-0.0`, `1e-30`, `5e-29`, `6e-29`, `1e-28`, `1e-13`, `1e-12`, `1e-12_f64.next_up()`, `0.1`, `0.1 + 0.2`, `1e28`, `1e28_f64.next_down()`, `1e28_f64.next_up()`, `7.9228e28`, `8e28`, `NaN`, `+inf`, `-inf`, and 10,000 PRNG-generated finite `f64`s (checking exact `.to_bits()` on `Ok` and exact `Err` variant match on `Err`!).
3. **`discretization/exact.rs`**: `exact_multi_gbm_prepared_step_at_matches_exact_gbm_and_falls_back_safely` — test uniform & non-uniform grids, zero absorbing state, subnormal positive state, empty-grid `prepare` clearing cache, and off-grid `step_at` fallback with 0-length `work` buffer (must NOT panic!).
4. **`discretization/schwartz_smith.rs`**: `exact_schwartz_smith_prepared_step_at_matches_step_bit_for_bit_on_52_step_uniform_and_changed_process` — verify `TimeGrid::uniform(1.0, 52)` hits cache on all 52 steps bit-identically, and switching to a different `SchwartzSmithProcess` invalidates cleanly.
5. **`discretization/credit_line.rs`**: `credit_line_prepared_step_at_matches_direct_step_bit_for_bit` — cover all 3 `InterestRateSpec` variants (`Fixed`, `Floating` with time-dependent theta, `DeterministicForward`), with and without correlation, and process-change cache invalidation.
6. **`greeks/finite_diff.rs`**: verify CRN delta and gamma match direct two/three-pass evaluation bit-for-bit for BOTH plain and antithetic AND continuous barrier (`needs_uniform_random() == true`)!
7. **`pricer/path_dependent/tests.rs`**: verify streaming `price_with_lrm_greeks_from_payoff` populates `price.{median, percentile_25, percentile_75, min, max}` identically to `price_with_capture`, and serial ≡ parallel bit-identity!

### Scoped Verification Commands (for Worker — NEVER run `cargo test`/`cargo clippy` directly)
1. Lint & doc checks:
   - `mise run rust-lint-crate -- finstack-quant-models`
   - `uv run python scripts/check_lint_suppressions.py`
   - `uv run python scripts/check_loc.py --ci`
   - `uv run python scripts/check_public_api_input_docs.py -p finstack-quant-models`
2. Unit & integration tests (including frozen performance bit-pins):
   - `mise run rust-test-crate -- finstack-quant-models`
   - `mise run rust-test-filter -- finstack-quant-models brownian_bridge`
   - `mise run rust-test-filter -- finstack-quant-models seeded_gbm_asian`
   - `mise run rust-test-filter -- finstack-quant-models single_factor_correlated`
   - `mise run rust-test-filter -- finstack-quant-models test_serial_vs_parallel`
   - `mise run rust-test-filter -- finstack-quant-models test_philox`
   - `mise run rust-test-filter -- finstack-quant-models model_schema_contract`
3. Criterion before/after comparison (strictly serial, one target at a time, NEVER `--save-baseline pre-opt`):
   - `mise run rust-bench-crate -- finstack-quant-models mc_hot_paths --baseline pre-opt`
   - `mise run rust-bench-crate -- finstack-quant-models mc_scaling --baseline pre-opt`
   - `mise run rust-bench-crate -- finstack-quant-models mc_extended --baseline pre-opt`
4. Revert rule (`PROJECT.md` Hard Guardrail): if any isolated micro-change fails to show measurable improvement or regresses any control benchmark, revert that micro-change cleanly.
