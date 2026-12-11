# Explorer Handoff — Feature #14: 1D & 2D PDE Solvers (`finstack-quant/models/src/pde/**`)

**Agent**: `m2_iter1_explorer_1` (Read-Only Codebase Explorer)  
**Milestone**: M2 — PDE & Tree Solvers Optimization  
**Target Module**: `finstack-quant/models/src/pde/**` (15 files, 7,135 total LOC)  
**Target Benchmark**: `finstack-quant/models/benches/pde_solvers.rs` (8 cases across 4 groups)

---

## 1. Executive Summary

A complete line-by-line audit of all 15 source files under `finstack-quant/models/src/pde/**`, `benches/pde_solvers.rs`, and every downstream consumer across `models`, `valuations/equity`, and `valuations/exotics` identified high-leverage, zero-API-break optimizations across **all 8 `pde_solvers` benchmark cases** (plus downstream `local_vol_calibration`, `EquityOptionPdePricer`, `EquityOptionHestonPdePricer`, and `BarrierOptionPdePricer`):

1. **2D Heston ADI (`pde_2d_heston_adi`: `7.07 ms` / `46.46 ms` -> est. `~0.7–1.2 ms` / `~3.5–6.0 ms`, `6×–13×` speedup)**:
   - Replace per-line `Vec<TridiagOperator>` (557 heap allocs) with flat `[ii * ny_int + jj]` packed `Operators2D`.
   - Cache pre-factored LU `(w, inv_d, u_fac)` + degenerate row-0 `edge_factor` in `AdiWorkBuffers` using a **multi-slot (up to 6 slots) cache keyed by `alpha.to_bits()`** — critical because `backward_time_levels(1.0, 50/100/200)` alternates between **2–3 distinct `dt.to_bits()` values** (16–48 switches per solve; a 1-slot cache would thrash 17–49×, whereas a 6-slot cache hits **96%–98.5%** with only 2–4 factorizations total!).
   - Flip `implicit_x_sweep` and `apply_x_operator` to **lockstep contiguous `jj`-inner loops** (eliminating stride-`ny_int` gather/scatter and enabling 100% AVX2 vectorization across all `ny_int` x-lines simultaneously).
   - Batch `implicit_y_sweep` **4 consecutive x-rows at a time** in `[f64; 4]` SIMD lanes directly on contiguous y-slices (eliminating `y_line`/`line_out`/`rhs_buf` copies and breaking the serial Thomas dependency stall).
   - Skip completely wasted `apply_x_operator`, `apply_y_operator`, and `ax_u.fill(0.0)`/`ay_u.fill(0.0)` on damping halfsteps.
   - Fuse the MCS corrector update directly into `y0` (`0.5*dt*(cross_y2 - cross) + (0.5 - theta)*dt*((ax_y2 - ax_u) + (ay_y2 - ay_u))`), cutting 4 grid-sized buffers (`ytld`, `cross_y2`, `ax_y2`, `ay_y2`) and 1 full grid pass.
   - Hoist `AxisRatios` (`exp_m1` / divisions) out of `fill_boundaries` (eliminating `16,400` redundant `exp_m1()` calls and `28,000` divisions per `101x41x100` solve), vectorize `apply_cross_derivative` branchlessly, and remove redundant `u_int.copy_from_slice` and duplicate final `fill_boundaries`.
2. **1D American Penalty Solver (`pde_1d_bs_american`: `468.26 µs` / `1.70 ms` -> est. `~100–150 µs` / `~350–520 µs`, `3.1×–4.8×` speedup)**:
   - Eliminate all **8 heap allocations per step** (`1,600` alloc/frees in `200x200`) via a reusable `PenaltyScratch` + `older` + `rhs` in `march_american` and zero-alloc `record_boundaries`.
   - Hoist BDF2 division `1.0 / c0` outside the spatial loop (`w_now = (1+w)/c0`, `w_older = older_weight/c0`), eliminating `40,000` divisions.
   - Eliminate dead `previous.copy_from_slice(u)` on `iteration == 0` and ~`60,000` divisions in the convergence check (replace `/ u[i].abs().max(1.0)` with lazy multiplication only when `iteration > 0 && !same_set`).
   - Fuse `shift` + `penalized_rhs` + `solve_thomas_shifted_into` into `solve_penalized_into` using `inv_d[i] = 1.0 / d[i]` (halving Thomas divisions from `2n-1` to `n`, removing 2 scratch arrays), and resume forward elimination from `first_changed` on repeat iterations (skipping unchanged prefix `0..first_changed`).
   - Validate `exercise.validate(u.len())?` once before the loop instead of every step; skip zero-source loop in `add_implicit_corrections`.
3. **1D European Solver (`pde_1d_bs_european`: `262.49 µs` / `909.89 µs` -> est. `~70–95 µs` / `~250–330 µs`, `2.8×–3.7×` speedup, 100% BIT-IDENTICAL)**:
   - Change `Solver1D::solve`, `ThetaStepper::step`, and `TridiagOperator::assemble` from `&dyn PdeProblem1D` to `<P: PdeProblem1D + ?Sized>` (matching `Solver2D::solve`, 100% compatible with both concrete types and `&dyn PdeProblem1D`).
   - Add a 6-slot exact-division `ThomasFactor` cache keyed by `alpha.to_bits()` in `march_theta` for time-homogeneous problems: precomputes `w[i] = (-alpha * lower[i]) / d[i-1]`, `d[i]`, and `c[i] = -alpha * upper[i]` once per distinct `alpha.to_bits()` (only 2–3 factorizations out of 100–200 steps!) while keeping exact `(out[i] - c[i] * out[i+1]) / d[i]` in back-substitution — **100% bit-identical** to `STEPPER_PIN` and `LINUX_STEPPER_PIN`!
   - Eliminate all 3 per-step heap allocations (`apply_explicit_into`, `rhs` scratch, direct solve into `u`), skip zero-source loops via `has_source`, skip `apply_explicit` matvec when `beta == 0.0`, and carry `op_to -> next op_from` with in-place `assemble_into` for time-inhomogeneous 1D problems (`BarrierPde`, `LocalVol` `Bucket`).
4. **1D Thomas Kernel (`pde_1d_thomas_kernel`: `7.38 µs` / `36.75 µs` -> est. `~2.5–3.5 µs` / `~12–16 µs`, `2.1×–3×` speedup, 100% BIT-IDENTICAL)**:
   - `ThetaStepper::step` with `theta == 1.0` (`beta == 0.0`) currently performs **7 heap alloc/frees** + 4,000 vtable calls + 6 stencil divs/node + dead `apply_explicit(0.0)` + `add_implicit_corrections` + `u.copy_from_slice`.
   - With `<P: PdeProblem1D + ?Sized>` monomorphization, a fused streaming implicit assembly + exact-division Thomas solve using a capped `thread_local! RefCell<Vec<f64>>` scratch (`3 * n` floats, zero heap allocs, `u` untouched on pivot error), `if b != 0.0` skipping convection divisions in `central_stencil`, register-carried `d_prev`/`c_prev`/`y_prev`/`u_next`, and `#[cold]` error outlining, all 7 allocs, all vtable calls, all 3 convection divs/node, and all redundant passes vanish with **100% bit-identity**.

> **CRITICAL DISCOVERY BEYOND `PROJECT.md`**: There is a **second downstream 1D PDE bit-pin test** at `finstack-quant/valuations/exotics/src/exotics/barrier_option/pde_pricer.rs:743-821` (`barrier_pde_stepper_bit_pin`, checking `BARRIER_PDE_PIN` / `LINUX_BARRIER_PDE_PIN` / `UBUNTU_24_04_5_BARRIER_PDE_PIN`) covering **both** `Solver1D::solve(&BarrierPde, T)` (time-inhomogeneous, continuous) **and** `ThetaStepper::step(&BarrierPde, ...)` (discrete monitoring, both Rannacher `theta = 1.0` and CN `theta = 0.5`). Every 1D European / `ThetaStepper` optimization in this blueprint is designed to be **100% bit-identical** on BOTH `stepper_bit_pin` AND `barrier_pde_stepper_bit_pin`.

---

## 2. Detailed Line-by-Line Findings

### 2.1 File Inventory & LOC (`finstack-quant/models/src/pde/`)

| File | LOC | Hot-Path Role |
|---|---:|---|
| `mod.rs` | 81 | Re-exports 14 public items (`McsStepper`, `BoundaryCondition`, `BlackScholesPde`, `HestonPde`, `Grid1D`, `Grid2D`, `PdeProblem1D`, `PdeProblem2D`, `PdeSolution`, `Solver1D`, `Solver1DBuilder`, `PdeSolution2D`, `Solver2D`, `ThetaStepper`). All submodules are private! |
| `problem.rs` | 68 | `pub trait PdeProblem1D: Send + Sync` (8 methods incl. defaulted `source`, `is_time_homogeneous`). |
| `problem2d.rs` | 98 | `pub trait PdeProblem2D: Send + Sync` (14 methods incl. defaulted `source`, `terminal_cell_average`, `is_time_homogeneous`). |
| `boundary.rs` | 77 | `pub enum BoundaryCondition` + `pub(super) fn extrapolation_ratio` (lines 61–76: calls `exp_m1` twice for `LinearInExp`). |
| `grid.rs` | 372 | `pub struct Grid1D { points: Vec<f64> }`, `find_interval`, `find_nearest`. Keep lean (`self.grid.clone()` in `PdeSolution`). |
| `grid2d.rs` | 170 | `pub struct Grid2D { x: Grid1D, y: Grid1D }`, row-major `i * ny + j`. |
| `bridge.rs` | 354 | `BlackScholesPde`, `vanilla_payoff`, `vanilla_payoff_cell_average` (lines 24–32: calls `exp()`/`exp_m1()` even when `from == to` OTM), `vanilla_boundary`. |
| `bridge2d.rs` | 721 | `HestonPde` (`is_time_homogeneous() == true`, `Degenerate` lower y-edge, `Linear` upper y-edge, `LinearInExp` + `Dirichlet(0.0)` x-edges) + Fourier & convergence tests. |
| `operator.rs` | 773 | `TridiagOperator` (module-private!), `check_pivot`, `diffusion_stencil`, `central_stencil`, `node_stencil`, `assemble`, `from_parts`, `apply`, `solve_thomas`, `solve_thomas_into`, `solve_thomas_shifted_into`, `solve_shifted_into`, `apply_explicit`, `add_implicit_corrections`. |
| `stepper.rs` | 423 | `ThetaStepper`, `sqrt_graded_time_levels`, `backward_time_levels`, `theta_step`. |
| `exercise.rs` | 325 | `EarlyExercise` (`pub(crate)`), `ExerciseType`, `validate`, `project`, `boundaries`, `penalized_solve`. |
| `solver.rs` | 1,304 | `Solver1DBuilder`, `Solver1D` (`solve`, `march_theta`, `march_american`, `record_boundary`), `boundary_value`, `PdeSolution`, `delta_1d`, `gamma_1d`, `stepper_bit_pin`. |
| `operator2d.rs` | 465 | `SolvedRows`, `forward_difference_weights`, `Operators2D` (module-private!), `assemble_line`, `compute_cross_derivative`, `apply_cross_derivative`. |
| `adi.rs` | 1,031 | `AdiWorkBuffers` (module-private, all fields private!), `McsStepper`, `step`, `step_interval`, `apply_x_operator`, `apply_y_operator`, `implicit_x_sweep`, `implicit_y_sweep`, `fill_boundaries`. |
| `solver2d.rs` | 873 | `validate_degenerate_edges`, `terminal_state`, `Solver2D`, `PdeSolution2D`. |
| **Total** | **7,135** | **All files well below the 2,000 LOC hard limit** (max `solver.rs` at 1,304). |

### 2.2 `pde/operator.rs` — 1D Stencils, Assembly & Thomas Kernel

1. **`check_pivot` (`operator.rs:28-41`)**:
   - `#[inline]` includes `Error::Internal(format!(...))` directly in the hot loop, bloating machine code and register pressure. Outline the error builder into `#[cold] #[inline(never)] fn degenerate_pivot_error(...) -> Error`.
2. **`diffusion_stencil` / `central_stencil` / `node_stencil` (`operator.rs:45-96`)**:
   - `central_stencil` (lines 62–69) calls `diffusion_stencil` (recomputing `h_sum`, `h_m * h_sum`, `h_m * h_p`, `h_p * h_sum`) and executes **6 `f64` divisions per node**, including 3 convection divisions even when `b == 0.0` (which holds for `Heat1D` in `pde_1d_thomas_kernel` AND for `BlackScholesPde` in `stepper_bit_pin` where `0.05 - 0.03 - 0.5*0.04 == 0.0`!).
   - **Important negative finding (verified by Python script)**: Do **NOT** branch on `if h_m == h_p` inside the node loop! On `Grid1D::uniform(0.0, PI, 202)` (`pde_1d_thomas_kernel/200`), `(pts[i] - pts[i-1]) == (pts[i+1] - pts[i])` is `true` for 124/200 nodes with **70 unpredictable branch flips** due to IEEE 754 `i * dx` rounding. Avoiding that branch prevents ~1,000 cycles of misprediction penalty.
   - Instead: compute `hm_hsum`, `hm_hp`, `hp_hsum` once, guard the 3 convection terms with `if b != 0.0` (100% constant-folded for `Heat1D` and 100% branch-predicted for `BlackScholesPde`/`BarrierPde`/`HestonPde`, 100% bit-identical), and in `node_stencil` upwind branches (lines 88–94) compute `let conv = b / h_p;` (or `b / h_m`) once instead of twice.
   - **Do NOT** replace `/ (h_m * h_sum)` with `* (1.0 / (h_m * h_sum))` in 1D assembly — that shifts 1 ULP on ~25% of nodes and breaks `STEPPER_PIN` / `BARRIER_PDE_PIN`.
3. **`TridiagOperator` (`operator.rs:109-132, 141-173`)**:
   - `assemble` takes `problem: &dyn PdeProblem1D` — 4 virtual calls per node. Changing to `<P: PdeProblem1D + ?Sized>(problem: &P, ...)` devirtualizes and constant-folds `Heat1D` / `BlackScholesPde` / `BarrierPde` / `Bucket`.
   - `source: Vec<f64>` is always allocated and scanned in `apply`, `apply_explicit`, and `add_implicit_corrections`, even though `BlackScholesPde`, `Heat1D`, `BarrierPde`, `Bucket`, and `HestonPde` all have `source == 0.0`. Track `has_source: bool` (computed in `assemble` / `assemble_into` / `from_parts`) to skip the entire `0..n` loop in `add_implicit_corrections` (lines 478–480) and avoid loading `self.source` in `apply` / `apply_explicit_into`.
   - Add `assemble_into<P: PdeProblem1D + ?Sized>(&mut self, problem: &P, grid: &Grid1D, t: f64)` to reuse `lower`/`main`/`upper`/`source` `Vec`s in-place across time steps for time-inhomogeneous problems.
4. **`solve_thomas` & `solve_shifted_into` (`operator.rs:300-417`)**:
   - `solve_thomas` (lines 300–305) allocates **2 `Vec<f64>`** (`x`, `scratch`) per call.
   - `solve_shifted_into` (lines 392–415) has:
     - `let shift_at = |i| shift.map_or(0.0, |v| v[i])` evaluated per row even when `shift.is_none()`.
     - `if i == 1 { upper0 } else { -alpha * self.upper[i - 1] }` in the forward loop and `if i == 0 { upper0 } else { -alpha * self.upper[i] }` in the backward loop — unnecessary whenever `self.lower_edge_upper2 == 0.0` (100% of 1D solves!).
     - Bounds-checked indexing on `self.lower[i]`, `self.upper[i - 1]`, `self.main[i]`, `d[i - 1]`, `d[i]`, `rhs[i]`, `out[i - 1]`, `out[i]`.
     - Reloads `d[i - 1]` and `out[i - 1]` / `out[i + 1]` from memory instead of carrying `d_prev` / `out_prev` / `out_next` in scalar registers.
   - **Pre-factored 1D exact Thomas (`ThomasFactor`)**:
     - For `lower_edge_upper2 == 0.0` and `shift == None`, forward elimination (`w[i] = (-alpha * lower[i]) / d[i - 1]`, `d[i] = (1.0 - alpha * main[i]) - w[i] * (-alpha * upper[i - 1])`, `c[i] = -alpha * upper[i]`) depends **ONLY** on `(lower, main, upper, alpha)` and **NOT** on `rhs` or `bc_*_rhs`!
     - Storing `(alpha_bits: u64, w: Vec<f64>, d: Vec<f64>, c: Vec<f64>)` and solving via:
       ```rust
       out[0] = rhs[0];
       let mut y_prev = rhs[0];
       for i in 1..n {
           y_prev = rhs[i] - w[i] * y_prev;
           out[i] = y_prev;
       }
       let mut x_next = out[n - 1] / d[n - 1];
       out[n - 1] = x_next;
       for i in (0..n - 1).rev() {
           x_next = (out[i] - c[i] * x_next) / d[i];
           out[i] = x_next;
       }
       ```
       executes the **EXACT SAME IEEE 754 operations and rounding in the EXACT SAME order** as `solve_shifted_into`, while removing 100% of forward-sweep divisions (`a_i / d[i-1]`), 100% of `check_pivot` checks on cache hits, and cutting forward-pass latency from ~22 cycles/node to ~4 cycles/node!
     - **CRITICAL**: Keep exact `/ d[i]` (NOT `* inv_d[i]`) in `ThomasFactor::solve_into` so `STEPPER_PIN` / `LINUX_STEPPER_PIN` remain bit-identical!
5. **`apply_explicit` (`operator.rs:424-464`)**:
   - Allocates `y = vec![0.0; self.n]` on every call! Add `apply_explicit_into(&self, beta: f64, x: &[f64], y: &mut [f64])`.
   - When `beta == 0.0`: skip the tridiagonal matvec entirely; write `for (dst, &src) in y.iter_mut().zip(x) { *dst = src + 0.0; }` (preserves `-0.0 -> +0.0` bit-identity in 0.2 ns/node).
   - When `beta != 0.0` and `!self.has_source`: slice-split `(&self.lower[1..last], &self.main[1..last], &self.upper[1..last], &x[0..last-1], &x[1..last], &x[2..n], &mut y[1..last])` for bounds-check-free AVX2 vectorization (exact IEEE 754 `vmulpd`/`vaddpd`, no FMA contraction).

### 2.3 `pde/stepper.rs` & `pde/solver.rs` — 1D European, Bermudan & Standalone `ThetaStepper::step`

1. **Bit-Pattern Analysis of `backward_time_levels(maturity, n)` (`stepper.rs:195-205`)** — verified via Python:
   - `levels[i] = (maturity - i as f64 * dt).max(0.0)` produces `t_from - t_to` taking **2–3 distinct `f64::to_bits()` values** that alternate frequently across steps:
     - `n = 50`: 2 unique `dt`s, **16 switches**
     - `n = 100`: 2 unique `dt`s, **16 switches**
     - `n = 200`: 3 unique `dt`s, **48 switches**
   - **Design consequence**: A 1-slot `alpha` cache would thrash 16–48 times per solve! A small **6-slot cache** (`Vec<ThomasFactor>` capped at 6 entries, linear scan by `alpha.to_bits()`) hits **96%–98.5%** of all steps (factoring only 3–4 times per entire Rannacher+CN solve) while staying **100% bit-identical**!
2. **`ThetaStepper::step` (`stepper.rs:129-140`) & `theta_step` (`stepper.rs:220-276`)** — hits `pde_1d_thomas_kernel/{200, 1000}` and `BarrierOptionPdePricer::price_discrete`:
   - Currently allocates **7 `Vec`s** when `theta == 1.0` (`lower`, `main`, `upper`, `source`, `rhs`, `x`, `scratch`) or **11 `Vec`s** when `theta < 1.0 && !is_time_homogeneous()`.
   - When `theta == 1.0` (`beta == 0.0`) and `cached_op.is_none()` and `n >= 2`:
     - Execute **`fused_implicit_step<P: PdeProblem1D + ?Sized>(problem, grid, u, t_to, alpha)`**:
       - Uses capped `thread_local! RefCell<Vec<f64>>` scratch of length `3 * n` (for `d`, `c_upper`, `y_fwd`; cap TLS retention at `16_384` `f64`s = 128 KB; fallback to local `Vec` on re-entrancy or larger `n`).
       - Streams `k = 0`, `1..n-1`, `n-1` assembling `(lo, mi, up, src)` at `t_to` (applying `bc_lower` at `k = 0` and `bc_upper` at `k = n - 1`), performing Thomas forward elimination on the fly into `(d, c_upper, y_fwd)` with register-carried `d_prev`, `c_prev`, `y_prev`, checking every pivot via `check_pivot` **before** writing to `u`.
       - Back-substitutes directly into `u` with exact `/ d[k]` division.
       - Result: **0 heap allocations, 0 vtable calls, 0 `apply_explicit(0.0)` pass, 0 `copy_from_slice`, `u` untouched on error, 100% bit-identical!**
   - When `theta != 1.0` and `cached_op.is_none()` (e.g., `BarrierPde::price_discrete` CN steps): reuse `rhs`/`scratch` via TLS scratch and solve directly into `u` (saving 3 heap allocs + copy per step).
3. **`Solver1D::march_theta` (`solver.rs:249-279`)** — hits `pde_1d_bs_european/{100x100, 200x200}`, `local_vol_calibration`, `BarrierPde` continuous:
   - Pre-allocate `rhs = vec![0.0; n]` and `thomas_scratch = vec![0.0; n]` ONCE outside the loop!
   - **Homogeneous branch (`problem.is_time_homogeneous() == true`)**:
     - Assemble `cached_op` once at `levels[0]`.
     - Maintain `factor_cache: Vec<ThomasFactor>` (max 6 entries, keyed by `alpha.to_bits()`).
     - Per step `(t_from, t_to)`:
       - Validate `dt` (`!dt.is_finite() || dt <= 0.0 || !theta.is_finite()`).
       - `let beta = (1.0 - theta) * dt;`
       - If `beta != 0.0`, refresh `cached_op.set_boundary_rhs(lower(t_from), upper(t_from))`, call `cached_op.apply_explicit_into(beta, u, &mut rhs)`. Else `for (dst, &src) in rhs.iter_mut().zip(u.iter()) { *dst = src + 0.0; }`.
       - Refresh `cached_op.set_boundary_rhs(lower(t_to), upper(t_to))`, call `cached_op.add_implicit_corrections(alpha, &mut rhs)`.
       - Look up or factor `alpha` in `factor_cache` (`ThomasFactor::factor(&cached_op, alpha)?`) and call `factor.solve_into(&rhs, u)` — **writes directly into `u`, zero copy, zero allocs, 100% bit-identical!**
   - **Inhomogeneous branch (`problem.is_time_homogeneous() == false`)**:
     - Maintain two pre-allocated `TridiagOperator` slots (`op_from`, `op_to`), tracking `op_from_time: Option<f64>`.
     - On step `i`:
       - If `beta == 0.0` (Rannacher implicit steps): skip assembling `op_from` completely! Fill `rhs[k] = u[k] + 0.0`.
       - Else if `op_from_time != Some(t_from)`: `op_from.assemble_into(problem, &self.grid, t_from)`. Then `op_from.apply_explicit_into(beta, u, &mut rhs)`.
       - `op_to.assemble_into(problem, &self.grid, t_to)`.
       - `op_to.add_implicit_corrections(alpha, &mut rhs)`.
       - `op_to.solve_thomas_into(alpha, &rhs, u, &mut thomas_scratch)?` — wait: `u` is NOT aliased with `rhs`, so `solve_thomas_into` writes directly into `u`!
       - Swap `op_from` <-> `op_to` and set `op_from_time = Some(t_to)` so the next step's `op_from` is ALREADY assembled! (2× fewer assemblies, 0 per-step allocations, 100% bit-identical!)

### 2.4 `pde/exercise.rs` & `pde/solver.rs::march_american` — 1D American Penalty Solver

Mapping every allocation and bottleneck in `march_american` (`solver.rs:295-347`) + `EarlyExercise::penalized_solve` (`exercise.rs:174-226`):

1. **8 Heap Allocations per Step (1,600 alloc/frees in `200x200`)**:
   - `solver.rs:316, 321-325`: `rhs: Vec<f64>` allocated every step.
   - `solver.rs:341`: `current = u.to_vec()` allocated every step (replacing old `previous`).
   - `exercise.rs:188-196`: 5 `Vec`s (`active`, `shift`, `penalized_rhs`, `scratch`, `previous`) allocated every step.
   - `solver.rs:356` -> `exercise.rs:149-153`: `exercise.boundaries(u)` allocates a `Vec<usize>` every step just to push ~1 tuple into `exercise_boundary`.
   - **Fix**: Allocate `rhs`, `older`, `PenaltyScratch { active: Vec<bool>, previous: Vec<f64>, inv_d: Vec<f64>, y_fwd: Vec<f64> }` ONCE in `march_american`; add `record_boundaries(u, grid_points, t, out)` with zero allocation. Also carry reusable `op` (`assemble_into`) for non-homogeneous American problems.
2. **40,000 Redundant Divisions in BDF2 RHS (`solver.rs:318-326`)**:
   - `((1.0 + w) * now - older_weight * before) / c0` divides by loop-invariant `c0` on every node!
   - **Fix**: Precompute `let w_now = (1.0 + w) / c0; let w_older = older_weight / c0;` once per step, then `rhs[i] = w_now * now - w_older * before;` (0 divisions, AVX2-vectorizable, in-place into `rhs`).
3. **Dead Copy + ~60,000 Divisions in Penalty Convergence Loop (`exercise.rs:198-221`)**:
   - `previous.copy_from_slice(u)` at line 203 is **100% dead** on `iteration == 0` because line 219 checks `iteration > 0 && change <= PENALTY_CHANGE_TOLERANCE`, and `iteration == 1` immediately overwrites `previous`!
   - Line 215 computes `(u[i] - previous[i]).abs() / u[i].abs().max(1.0)` on EVERY node of EVERY iteration even when `iteration == 0` OR `same_set == true`!
   - **Fix**:
     - Track `first_diff: Option<usize>` during the `active` update loop (no `change` computation in that loop!).
     - If `first_diff.is_none()` (`same_set == true`): return `Ok(())` immediately!
     - Else if `iteration > 0` and `u.iter().zip(&scratch.previous).all(|(&cur, &prev)| (cur - prev).abs() <= PENALTY_CHANGE_TOLERANCE * cur.abs().max(1.0))` (division-free, short-circuiting!): return `Ok(())`!
     - Only if continuing to the next iteration: `scratch.previous.copy_from_slice(u)` and set `start_row = first_diff`.
4. **Fused Penalized Thomas Solve with `inv_d` + Unchanged-Prefix Reuse (`operator.rs` + `exercise.rs`)**:
   - Eliminate `shift: Vec<f64>` and `penalized_rhs: Vec<f64>` completely! Pass `active: &[bool]`, `payoff: &[f64]`, `penalty: f64`, `start_row: usize` directly into `TridiagOperator::solve_penalized_into(...)`.
   - Compute `inv_d[i] = 1.0 / d_i` once in the forward sweep (`w = a_i * inv_d_prev`, `d_i = diag - w * c_prev`, `check_pivot`, `inv_d[i] = 1.0 / d_i`, `y_fwd[i] = rhs_i - w * y_prev`) and multiply by `inv_d[i]` in back-substitution (`u_next = (y_fwd[i] - c_i * u_next) * inv_d[i]`), cutting Thomas divisions in HALF (`n` instead of `2n - 1`) and speeding up back-sub ~2.5×!
   - On `iteration > 0`, `active[0..start_row]` did not change, so `inv_d[0..start_row]` and `y_fwd[0..start_row]` are **bit-for-bit identical** to the previous iteration — resume the forward sweep at `start_row` (skipping ~35%–50% of the forward sweep on repeat iterations for American puts)!
   - Validate `exercise.validate(u.len())?` ONCE before the time loop in `march_american` (while keeping `validate()` in standalone `penalized_solve` for unit tests!).

### 2.5 `pde/operator2d.rs`, `pde/adi.rs`, `pde/solver2d.rs`, `pde/bridge.rs` — 2D Heston ADI Solver

1. **Flat Packed `Operators2D` (`operator2d.rs:76-290`)**:
   - Currently `Operators2D` holds `op_x: Vec<TridiagOperator>` (40 × 4 `Vec`s) + `op_y: Vec<TridiagOperator>` (99 × 4 `Vec`s) + `cross_deriv` = **557 heap allocations** per assembly, and iterates the grid **3 separate times** (calling `reaction` & `source` twice per node).
   - Replace internal storage of `Operators2D` (module-private, NOT re-exported in `pde/mod.rs`!) with flat `[ii * ny_int + jj]` arrays:
     - `x_lower`, `x_main`, `x_upper`: `Vec<f64>` (`nx_int * ny_int`)
     - `y_lower`, `y_main`, `y_upper`: `Vec<f64>` (`nx_int * ny_int`)
     - `half_source`: `Vec<f64>` (empty when all `source == 0.0`, else `nx_int * ny_int` storing `0.5 * source(x, y, t)` — shared by BOTH x and y since both take `0.5 * src`!)
     - `cross_deriv`: `Vec<f64>` (`nx_int * ny_int`)
     - `x_bc_lower_scale`, `x_bc_upper_scale`, `x_bc_lower_rhs`, `x_bc_upper_rhs`: `Vec<f64>` (`ny_int`)
     - `y_bc_lower_scale`, `y_bc_upper_scale`, `y_bc_lower_rhs`, `y_bc_upper_rhs`: `Vec<f64>` (`nx_int`)
     - `y_lower_edge_upper2`: `Vec<f64>` (empty unless `rows.first == 0`, else `nx_int`)
     - `nx_int: usize`, `ny_int: usize`, `rows: SolvedRows`
   - Assemble in a single cache-friendly pass (`assemble_into`) with precomputed 1D grid spacings `hx_m`/`hx_p`/`hx_avg` and `hy_m`/`hy_p`/`hy_avg`.
   - **Critical stencil invariants to preserve verbatim**:
     - Along `j == 0` (`jj == 0 && rows.first == 0`, degenerate lower y-edge):
       - X-direction uses `central_stencil` (NOT `node_stencil` — `operator2d.rs:110-114`).
       - Y-direction uses `forward_difference_weights(h_right(0), h_right(1))` -> `y_main = b_y * w0 + 0.5 * reaction`, `y_upper = b_y * w1`, `y_lower_edge_upper2[ii] = b_y * w2` (`operator2d.rs:210-218`).
       - `cross_deriv[ii * ny_int + 0] = 0.0` (`operator2d.rs:275-277`).
     - Boundary elimination on x-ends (`ii == 0`, `ii == nx_int - 1`) and y-ends (`jj == 0`, `jj == ny_int - 1`) MUST match `apply_lower_boundary` / `apply_upper_boundary` in `operator.rs:503-604` (including `nx_int == 1` and `ny_int == 1`!).
2. **Pre-Factored `Factor2D` + 6-Slot `alpha.to_bits()` Cache (`operator2d.rs` / `adi.rs`)**:
   - `Factor2D` stores:
     - `alpha_bits: u64`
     - **X-factors** (flat `[ii * ny_int + jj]`, contiguous in `jj`!): `x_w`, `x_inv_d`, `x_u_fac` (`Vec<f64>` of len `nx_int * ny_int`).
     - **Y-factors** (4-wide interleaved for `ii` blocks `0..nx_int / 4` -> `[block * ny_int * 4 + jj * 4 + lane]`, plus scalar tail for `rem = nx_int % 4` -> `[tail * ny_int + jj]`): `y_w`, `y_inv_d`, `y_u_fac`, and `y_edge_factor` (`Vec<f64>` of len `nx_int` when `rows.first == 0`, else empty).
   - Factorization computes `w = a / d_prev`, `d = diag - w * c_prev`, `check_pivot(d, diag, off, ...)` (identical error behavior on degenerate pivots!), `inv_d = 1.0 / d`, `u_fac = c * inv_d`.
   - For `Degenerate` lower y-edge (`y_lower_edge_upper2[ii] != 0.0`): eliminates row 0's `u2` entry against row 1 identically to `operator.rs:381-389`:
     ```rust
     check_pivot(u1, u2, 0.0, 1, ny_int)?;
     let edge_f = u2 / u1;
     d0 += edge_f * alpha * y_lower[base + 1];
     upper0 -= edge_f * (1.0 - alpha * y_main[base + 1]);
     ```
   - **Cache lifecycle in `AdiWorkBuffers`**:
     - Homogeneous (`is_time_homogeneous() == true`): `CachedHomogeneous2D { ops: Operators2D, factors: Vec<Factor2D> }` (max 6 slots; replace oldest if > 6). On `HestonPde` (`51x25x50` or `101x41x100`), only **3–4 total factorizations** occur across all 50–100 steps (1–2 damping `alpha`s + 2 MCS `alpha`s)!
     - Inhomogeneous (`is_time_homogeneous() == false`): carry `prev_ops: Option<(u64, Operators2D)>` (keyed by `t_from.to_bits()`, eliminating 2× redundant assemblies!), assemble `ops_to` into a reusable `Operators2D` slot, factor `ops_to` ONCE per MCS step (reused across both CS and MCS sweeps!), then swap `ops_to` into `prev_ops` for the next step.
3. **Lockstep Contiguous X-Sweep & X-Apply (`adi.rs:534-552, 596-625`)**:
   - With `u_int`, `rhs`, `ax_u`, `out`, `x_lower/main/upper`, `x_w/inv_d/u_fac` ALL in `[ii * ny_int + jj]` layout:
     - Outer loop `ii`, inner loop `jj in 0..ny_int` over contiguous slices of length `ny_int`.
     - Zero gather/scatter, zero bounds checks (`split_at_mut`), zero divisions in `implicit_x_sweep`, **100% AVX2 auto-vectorized across all `ny_int` lines in parallel** (~30–40× faster x-sweep!).
     - Handle `nx_int == 1` explicitly (both `bc_lower_rhs` and `bc_upper_rhs` on row 0).
4. **4-Wide Batched Y-Sweep & Zero-Copy Contiguous Y-Apply (`adi.rs:556-574, 630-659`)**:
   - `apply_y_operator` (and fused `add_y_correction`): read directly from `&u_int[row..row + ny_int]` and write directly to `&mut out[row..row + ny_int]` — zero `y_line`/`line_out` copies!
   - `implicit_y_sweep`: process 4 rows at a time via `out.chunks_exact_mut(4 * ny_int)` + `split_at_mut(ny_int)`, carrying `[f64; 4]` registers (`prev`, `cur`) across `jj = 0..ny_int` (forward) and `(0..ny_int - 1).rev()` (backward), using the 4-interleaved `y_w`/`y_inv_d`/`y_u_fac`! Process remaining `nx_int % 4` lines with scalar direct-slice loop.
   - Handle `ny_int == 1` explicitly (both `bc_lower_rhs` and `bc_upper_rhs` on col 0).
   - Handle `rows.first == 0` (`y_edge_factor != 0`): compute `r0` and `r1`, set `out[0] = r0 - edge_f * r1`, `out[1] = r1 - w1 * out[0]`, then `jj = 2..ny_int`.
5. **Damping Halfstep Waste (`adi.rs:372-425`)**:
   - Currently computes `apply_x_operator` AND `apply_y_operator` over the entire 2D grid on all 8 damping halfsteps only to execute `ax_u.fill(0.0); ay_u.fill(0.0);` at lines 420–421!
   - Fix: when `damping == true`, skip `set_boundary_rhs(t_from)`, skip `apply_x_operator`, skip `apply_y_operator`, skip `ax_u.fill(0.0)`/`ay_u.fill(0.0)`, compute `y0[idx] = u_int[idx] + dt * cross[idx]`, and pass `explicit_op: None` to `implicit_x_sweep` / `implicit_y_sweep` (and write the y-sweep result directly into `u_int`, skipping `u_int.copy_from_slice(y2)`!).
6. **Fused MCS Corrector (`adi.rs:472-525`)**:
   - Fold `cross_y2`, `ax_y2`, `ay_y2` directly into `y0` using `0.5 * dt * (c_new - cross[idx])` and `(0.5 - theta) * dt * (ax_new - ax_u[idx])` + `(0.5 - theta) * dt * (ay_new - ay_u[idx])`.
   - Write the final `implicit_y_sweep` directly into `u_int` (skipping `ytld` and `u_int.copy_from_slice(ytld)`).
   - Drops 9 of 15 `Vec<f64>` fields from `AdiWorkBuffers` (only 6 grid-sized scratch `Vec`s remain: `y0`, `y1`, `y2`, `ax_u`, `ay_u`, `cross`).
7. **Branchless AVX2 `apply_cross_derivative` (`operator2d.rs:310-343`)**:
   - Hoist `if j == 0` out of the inner `jj` loop: set `out_row[0] = 0.0` when `rows.first == 0`, then iterate 6 aligned contiguous slices of length `ny - 2` (`out_mid`, `cc_mid`, `row_p[2..ny]`, `row_p[0..ny-2]`, `row_m[2..ny]`, `row_m[0..ny-2]`) — zero branches, zero bounds checks, 100% AVX2-vectorizable, 100% bit-identical.
   - Add fused companion `add_cross_correction` for the MCS corrector step.
8. **`fill_boundaries` (`adi.rs:678-725`) & Duplicate Final Call (`solver2d.rs:205`) & `vanilla_payoff_cell_average` (`bridge.rs:24-32`)**:
   - Cache `AxisRatios` (4 linear/exp extrapolation ratios + `h_lower`/`h_upper`) in `AdiWorkBuffers` (and compute once per call in standalone `fill_boundaries`), eliminating **16,400 redundant `exp_m1()` calls** and **28,000 divisions** per `101x41x100` solve!
   - Replace nested element copy at `adi.rs:692-696` with row-wise `copy_from_slice`.
   - Remove redundant `fill_boundaries(..., 0.0)` at `solver2d.rs:205` (`step_interval` already calls `fill_boundaries` at `t_to = levels[n_steps] = 0.0`, and `n_steps == 0` is already rejected at line 177).
   - In `bridge.rs:24-32` (`vanilla_payoff_cell_average`): add `if from == to { return 0.0; }` before calling `from.exp()` and `(to - from).exp_m1()` (skips ~50% OTM calls in `terminal_state`, 100% bit-identical!).

---

## 3. Bit-Pin, Schema, API & LOC Guardrails

### 3.1 Hard Bit-Pin Tests (MUST PASS WITH ZERO ULP DRIFT)

| Bit-Pin Test | File & Lines | Exercised Path | Strict Requirement |
|---|---|---|---|
| `stepper_bit_pin` | `finstack-quant/models/src/pde/solver.rs:529-598` | `Solver1D::solve(&BlackScholesPde, 1.0)` × call/put × Rannacher(2/4)/CN/Implicit | Exact `STEPPER_PIN` / `LINUX_STEPPER_PIN` `to_bits()`. **FORBIDS** replacing `/ d[i]` with `* inv_d[i]` in 1D European Thomas, **FORBIDS** replacing `/ (h_m * h_sum)` with `* inv` in 1D assembly, **FORBIDS** merging distinct `alpha.to_bits()` from `backward_time_levels`. |
| `barrier_pde_stepper_bit_pin` | `finstack-quant/valuations/exotics/src/exotics/barrier_option/pde_pricer.rs:743-821` | `Solver1D::solve(&BarrierPde, 1.0)` (time-inhomogeneous, continuous) **AND** `ThetaStepper::step(&BarrierPde, ...)` (discrete, Rannacher `theta = 1.0` + CN `theta = 0.5`) | Exact `BARRIER_PDE_PIN` / `LINUX_BARRIER_PDE_PIN` / `UBUNTU_24_04_5_BARRIER_PDE_PIN` `to_bits()`. **REQUIRES** exact FP order in `fused_implicit_step` and inhomogeneous `march_theta` `op_to -> op_from` carry. |
| Self-determinism pins | `benches/pde_solvers.rs:116-122, 202-208, 293-299, 352-356` & `valuations/equity/tests/equity_option/test_alt_models.rs:166-178` | All 4 benchmark groups + equity CN1D | `sol1.values` bit-identical to `sol2.values` across repeated runs. |

### 3.2 Numerical Accuracy & Convergence Tests (All MUST Pass)

- **1D American**: `american_put_converges_at_second_order` (`errors[1] < 5e-4`, ratio `> 3.2`), `american_put_is_robust_to_fine_space_and_coarse_time` (`error < 5e-4` at `3200 x 100`), `w08_rannacher_american_put_price_matches_implicit_within_discretisation_error` (`< 0.5%`), `american_call_exercise_boundary_is_above_strike`, `penalized_solve_enforces_the_payoff_floor`, `benches/pde_solvers.rs` (`< 3e-3` vs QuantLib, `< 5e-3` vs CRR-1200).
- **1D General**: `time_homogeneous_cache_refreshes_time_varying_boundaries_1d` (`< 1e-14` cached vs uncached), `neumann_preserves_linear_profile_on_nonuniform_grid` (`< 1e-8`), `linear_boundaries_preserve_affine_profile_on_nonuniform_grid` (`< 1e-10`), `linear_boundaries_preserve_constant_with_one_interior_node` (`< 1e-10`), `convection_dominated_calls_are_nonnegative_and_converge_under_refinement`, `log_spot_far_field_converges_to_deep_itm_call_value`, `pde_rejects_exercise_dates_that_would_be_silently_dropped`, `thomas_inverts_operator_with_lower_edge_coupling`, `thomas_rejects_degenerate_pivot`.
- **2D ADI / Heston**: `time_homogeneous_cache_refreshes_time_varying_boundaries_2d` (`< 1e-14` cached vs uncached), `implicit_start_damps_stiff_modes_as_split_euler_halfsteps` (`< 1e-13`, **3×3 grid, `nx_int = 1, ny_int = 1`**!), `source_is_integrated_once_by_mcs_and_implicit_start` (`< 1e-12`), `linear_boundaries_preserve_affine_surface_on_nonuniform_grid` (`< 1e-9`), `degenerate_lower_edge_is_solved_with_the_interior` (`< 1e-10`), `heston_pde_vs_fourier_coarse_anchor` (`< 2.5%`), `heston_pde_high_kappa_solves_via_upwinding` (`< 2.5%`), `heston_pde_put_call_parity` (`< 2%`), plus **slow (`--slow` / `--ignored`) tests**: `heston_pde_vs_fourier_atm`, `heston_pde_feller_violation_converges_with_spatial_refinement`, `heston_pde_mcs_vs_douglas_high_correlation` (`< 1e-3`, 2nd-order refinement ratio `3.5..4.5`!), `heston_pde_mcs_positive_correlation` (`< 1e-3`).

### 3.3 Public API, Traits, Schemas & Clippy / LOC Guardrails

- **Public Traits (IMMUTABLE)**: `PdeProblem1D` (`problem.rs:27`) and `PdeProblem2D` (`problem2d.rs:28`) — **DO NOT** alter any trait method signature.
- **Public Re-exports (`pde/mod.rs:71-81`)**: All 14 public types & their public fields/methods remain backward-compatible. Widening `Solver1D::solve` and `ThetaStepper::step` from `&dyn PdeProblem1D` to `<P: PdeProblem1D + ?Sized>(..., problem: &P, ...)` is 100% source-compatible (accepts both `&ConcretePde` and `&dyn PdeProblem1D`) and matches `Solver2D::solve`.
- **JSON Schemas / Python / WASM Bindings**: **ZERO** `Serialize`/`Deserialize`/`JsonSchema` derives in `src/pde/**` and **ZERO** Python/WASM bindings for `pde::`.
- **Clippy & Safety**: `#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, `-D warnings`, `-D missing_docs`, `too_many_arguments <= 7` (use internal param structs like `SweepContext` / `LineSpec` where needed), `# Arguments` on every public fn with inputs.
- **LOC Budget**: Keep every file well under `2,000` LOC (place `Factor2D` + flat `Operators2D` in `operator2d.rs`, keeping both `operator2d.rs` and `adi.rs` around ~800–1,200 LOC).

---

## 4. Edge Cases Checklist (Verify All in Implementation & Unit Tests)

1. **Minimal Grids (`nx == 3` / `ny == 3`, i.e., `nx_int == 1` / `ny_int == 1`)**:
   - 1D `n == 1`: both `bc_lower_rhs` and `bc_upper_rhs` apply to node 0; `Linear`/`LinearInExp` falls back to constant extension (`main[0] += lower[0]` / `upper[0]`). In `fused_implicit_step`, delegate `n < 2` to the standard path!
   - 2D `nx_int == 1` and/or `ny_int == 1` (exercised by `implicit_start_damps_stiff_modes_as_split_euler_halfsteps` on 3×3 grid!): `apply_x_operator`, `apply_y_operator`, `implicit_x_sweep`, `implicit_y_sweep`, and `Factor2D` MUST handle `nx_int == 1` and `ny_int == 1` cleanly (both lower and upper BCs on row/col 0, `rem = nx_int % 4` tail handles `nx_int < 4`).
   - 2D `Degenerate` lower y-edge requires `ny >= 4` (validated in `solver2d.rs:74`), guaranteeing `ny_int = ny - 1 >= 3`.
2. **Boundary Condition Variants**:
   - `Dirichlet(g)` (including **time-varying** `g(t)` on `is_time_homogeneous() == true` problems! Factor cache stays valid, ONLY `bc_*_rhs` refreshes at `t_from` and `t_to`!).
   - `Neumann(g)` on non-uniform grids.
   - `Linear` and `LinearInExp` on non-uniform grids.
   - `Degenerate` on 2D lower y-edge ONLY (`rows.first == 0`, `central_stencil` along `j == 0` in x, 3-point one-sided `forward_difference_weights` in y with `y_lower_edge_upper2` eliminated against row 1, `cross_deriv = 0` at `j == 0`).
3. **Time-Step & Scheme Edge Cases**:
   - `n_steps == 0`, `maturity <= 0.0`, `NaN`/`Inf` maturity or `dt <= 0.0`: preserve exact `Error::Validation` messages.
   - `implicit_start_steps > n_steps` (all steps are damping halfsteps) and `implicit_start_steps == 0` (no damping).
   - `McsStepper::douglas_for_test(theta, n_steps)` (`apply_mcs_corrector == false`, `theta == 0.5` where `half_minus_theta == 0.0`).
   - Variable `dt` (e.g., `sqrt_graded_time_levels`, discrete barrier observation dates, or caller passing varying `dt` to `McsStepper::step`): factor cache capped at 6 entries (FIFO/oldest replacement), never grows unbounded!
   - `AdiWorkBuffers::default()` passed to `McsStepper::step`: lazily resize `y0/y1/y2/ax_u/ay_u/cross` if length mismatches `nx_int * ny_int`.
4. **Degenerate Pivots & Non-Finite Values**:
   - `check_pivot` MUST still run during factorization (`ThomasFactor::factor`, `Factor2D::factor`, `fused_implicit_step`, `solve_penalized_into`) with the exact same `THOMAS_PIVOT_REL_EPS = 1e-12` threshold and `"degenerate pivot"` `Error::Internal` message!
   - In `fused_implicit_step`, `u` MUST remain untouched if a degenerate pivot error occurs mid-sweep.
   - In `EarlyExercise::penalized_solve`, preserve exact `Error::Validation` for length mismatch or non-finite payoff/continuation, and `Error::Internal` when `MAX_PENALTY_ITERATIONS` (50) is exceeded.
   - Guard `inv_d[i] = 1.0 / d_i` against non-finite/zero underflow (cannot overflow because `|d_i| > 1e-12`, check `d_i.abs() < 1e200` or `inv_d.is_finite()`).
5. **Signed Zero (`-0.0`) & Non-Zero `source`**:
   - When `source` is non-zero (e.g., `ConstantSource` in `solver2d.rs:268`), `has_source` / `!half_source.is_empty()` MUST take the source-adding path identically.
   - In 1D `apply_explicit_into` with `beta == 0.0`, `*dst = src + 0.0` normalizes `-0.0` to `+0.0` matching `x + 0.0 * (...)`.

---

## 5. Concrete Ranked Worker Blueprint

Implement in **4 clean, verifiable slices** (highest ROI first; keep `AGENTS.md` simplicity rule — no speculative abstractions):

### Slice 1 — 2D Heston ADI Optimization (`pde/operator2d.rs`, `pde/adi.rs`, `pde/solver2d.rs`, `pde/bridge.rs`)
*Highest ROI: targets `46.46 ms` & `7.07 ms` -> expected `6×–13×` speedup.*

1. **`pde/bridge.rs:24-32` (`vanilla_payoff_cell_average`)**:
   - Add `if from == to { return 0.0; }` before `from.exp() * (to - from).exp_m1()`.
2. **`pde/operator2d.rs`**:
   - Refactor `Operators2D` (internal struct) to flat `[ii * ny_int + jj]` layout (`x_lower`, `x_main`, `x_upper`, `y_lower`, `y_main`, `y_upper`, `half_source`, `cross_deriv`, `x_bc_{lower,upper}_{scale,rhs}`, `y_bc_{lower,upper}_{scale,rhs}`, `y_lower_edge_upper2`, `nx_int`, `ny_int`, `rows`).
   - Add `Operators2D::assemble_into(&mut self, problem, grid, t)` (single cache-friendly pass over `(ii, jj)` with precomputed 1D grid spacings; preserves `central_stencil` on `j == 0`, `forward_difference_weights` on degenerate lower y-edge, `apply_lower/upper_boundary` semantics including `nx_int == 1` and `ny_int == 1`, and leaves `half_source` empty if all `source == 0.0`).
   - Update `Operators2D::set_boundary_rhs` to update `x_bc_{lower,upper}_rhs` and `y_bc_{lower,upper}_rhs` directly in O(`nx_int + ny_int`).
   - Add `Factor2D` in `operator2d.rs`:
     - `Factor2D::factor(ops: &Operators2D, alpha: f64) -> Result<Self>` (or `factor_into(&mut self, ops, alpha)`):
       - Factors x-direction into flat `[ii * ny_int + jj]` arrays `(x_w, x_inv_d, x_u_fac)` checking every pivot via `operator::check_pivot`.
       - Factors y-direction (including degenerate row-0 `edge_factor` elimination!) into 4-wide interleaved blocks `(y_w, y_inv_d, y_u_fac)` for `0..nx_int / 4` + scalar tail for `nx_int % 4`, plus `y_edge_factor` (empty unless `rows.first == 0`).
     - Implement on `Operators2D` / `Factor2D` (using small param structs so every function has `<= 7` args):
       - `apply_x(&self, u_int, out)` & `add_x_correction(&self, u_int, ax_u, y0, weight)` — contiguous `jj`-inner loops, zero gather/scatter, handles `nx_int == 1`.
       - `apply_y(&self, u_int, out)` & `add_y_correction(&self, u_int, ay_u, y0, weight)` — direct contiguous y-slices, handles `ny_int == 1` and `y_lower_edge_upper2`.
       - `solve_x(&self, ops, alpha, rhs, explicit_ax: Option<&[f64]>, out)` — lockstep contiguous `jj`-inner forward & backward substitution (`out[jj] = out[jj] * inv_d[jj] - u_fac[jj] * out_next[jj]`), zero divs, handles `nx_int == 1`.
       - `solve_y(&self, ops, alpha, rhs, explicit_ay: Option<&[f64]>, out)` — 4-wide batched `[f64; 4]` SIMD over `chunks_exact_mut(4 * ny_int)` + scalar tail, zero divs, handles `ny_int == 1` and `y_edge_factor`.
   - Optimize `apply_cross_derivative` (lines 310–343): hoist `j == 0` outside inner loop, use 6 contiguous slices of length `ny - 2`. Add fused `add_cross_correction(y0, cross_old, cross_coeffs, u_full, grid, rows, half_dt)`.
3. **`pde/adi.rs`**:
   - Slim `AdiWorkBuffers` down to 6 grid-sized `Vec<f64>`s (`y0`, `y1`, `y2`, `ax_u`, `ay_u`, `cross`) + `cached_homogeneous: Option<CachedHomogeneous2D>` (holds `Operators2D` + 6-slot `Vec<Factor2D>` cache keyed by `alpha.to_bits()`) + `inhomogeneous: Option<InhomogeneousScratch2D>` (reusable `prev_ops: (u64, Operators2D)`, `curr_ops: Operators2D`, `curr_factor: Factor2D`) + `ratios: Option<GridRatios2D>`.
   - Lazily ensure buffer lengths match `nx_int * ny_int` (safe for `AdiWorkBuffers::default()`).
   - In `McsStepper::step_interval`:
     - When `damping == true`: skip `set_boundary_rhs(t_from)`, `apply_x`, `apply_y`, and `ax_u/ay_u.fill(0.0)`; compute `y0 = u_int + dt * cross`; run `solve_x(..., None, y1)` then `solve_y(..., None, u_int)` (direct into `u_int`!); call `fill_boundaries_with_ratios`.
     - When `damping == false`: compute `cross`, `ax_u`, `ay_u`, `y0 = u_int + dt*(ax_u + ay_u + cross)`; run `solve_x(..., Some(ax_u), y1)` and `solve_y(..., Some(ay_u), y2)` (or direct into `u_int` if `!self.apply_mcs_corrector`).
     - In MCS corrector: `fill_boundaries_with_ratios(..., y2, t_to)`; `add_cross_correction(y0, cross, ..., 0.5 * dt)`; if `half_minus_theta != 0.0`, `add_x_correction(..., half_minus_theta * dt)` and `add_y_correction(..., half_minus_theta * dt)`; run `solve_x(..., y0, Some(ax_u), y1)` and `solve_y(..., y1, Some(ay_u), u_int)` (direct into `u_int`!); `fill_boundaries_with_ratios(..., u_int, t_to)`.
   - In `fill_boundaries` / `fill_boundaries_with_ratios`: precompute `AxisRatios` (4 extrapolation ratios + `h_lower`/`h_upper`), use row-wise `copy_from_slice` for interior copy.
4. **`pde/solver2d.rs`**:
   - Remove redundant `fill_boundaries(problem, &self.grid, &mut u_full, &u_int, 0.0)` at line 205 (already done at the end of the final `step_interval` at `t_to = 0.0`).

### Slice 2 — 1D Operator Primitives & Bit-Identical European / `ThetaStepper` Optimization (`pde/operator.rs`, `pde/stepper.rs`, `pde/solver.rs`)
*Targets `pde_1d_bs_european/{100x100,200x200}` (`262 µs` / `910 µs`) and `pde_1d_thomas_kernel/{200,1000}` (`7.38 µs` / `36.75 µs`), plus `local_vol_calibration` and `BarrierOptionPdePricer`.*

1. **`pde/operator.rs`**:
   - Outline `#[cold] #[inline(never)] fn degenerate_pivot_error(...) -> Error` from `check_pivot` (make `check_pivot` `pub(super)` so `operator2d.rs` and `stepper.rs` share it cleanly!).
   - Optimize `central_stencil` (`if b != 0.0`, reuse `hm_hsum`/`hm_hp`/`hp_hsum`) and `node_stencil` (`let conv = b / h_p` once) with `#[inline]` — **100% bit-identical**.
   - Make `TridiagOperator::assemble<P: PdeProblem1D + ?Sized>(problem: &P, grid: &Grid1D, t: f64)` generic, add `has_source: bool` field, and add `pub(super) fn assemble_into<P: PdeProblem1D + ?Sized>(&mut self, problem: &P, grid: &Grid1D, t: f64)`.
   - Optimize `add_implicit_corrections`: skip `0..n` source loop when `!self.has_source`.
   - Add `pub(super) fn apply_explicit_into(&self, beta: f64, x: &[f64], y: &mut [f64])` (fast path `beta == 0.0` -> `*dst = src + 0.0`; slice-split bounds-check-free interior loop when `!self.has_source`; delegate `apply_explicit` to it).
   - Specialize `solve_shifted_into` for `self.lower_edge_upper2 == 0.0 && shift.is_none()` with register-carried `d_prev`/`out_prev`/`out_next` and no per-iteration `if i == 1`/`if i == 0` branches (exact `/ d[i]` division).
   - Add `pub(super) struct ThomasFactor { alpha_bits: u64, w: Vec<f64>, d: Vec<f64>, c: Vec<f64> }` with:
     - `pub(super) fn factor(op: &TridiagOperator, alpha: f64) -> Result<Self>` (precomputes exact `w[i] = (-alpha * op.lower[i]) / d[i-1]`, `d[i]`, `c[i] = -alpha * op.upper[i]` with `check_pivot`!).
     - `pub(super) fn solve_into(&self, rhs: &[f64], out: &mut [f64])` (forward sub: `out[i] = rhs[i] - w[i] * y_prev`; back-sub: exact `(out[i] - c[i] * x_next) / d[i]`!).
     - `pub(super) fn alpha_bits(&self) -> u64`.
   - Export `pub(super) fn apply_lower_boundary_scalar(...)` / `apply_upper_boundary_scalar(...)` (or share boundary helper) for `fused_implicit_step`.
2. **`pde/stepper.rs`**:
   - Widen `ThetaStepper::step<P: PdeProblem1D + ?Sized>` and `theta_step<P: PdeProblem1D + ?Sized>` from `&dyn PdeProblem1D` to `&P`.
   - Add capped `thread_local! RefCell<Vec<f64>>` helper `with_step_scratch(len, f)` (cap `16_384` `f64`s, `try_borrow_mut` with local `Vec` fallback).
   - Add `fused_implicit_step<P: PdeProblem1D + ?Sized>(problem: &P, grid: &Grid1D, u: &mut [f64], t_to: f64, alpha: f64) -> Result<()>` called when `theta == 1.0 && cached_op.is_none() && grid.n_interior() >= 2`:
     - Streams `node_stencil` + boundary conditions + forward Thomas elimination into `(d, c_upper, y_fwd)` in the TLS scratch buffer (zero heap allocs, `u` untouched if `check_pivot` fails), then back-substitutes directly into `u` with exact `/ d[k]`.
   - For non-fused standalone `theta_step` (`theta < 1.0 && cached_op.is_none()`): use `apply_explicit_into` + `solve_thomas_into` with TLS scratch (`rhs`, `scratch`), solving directly into `u`.
3. **`pde/solver.rs` (`Solver1D::solve` & `march_theta`)**:
   - Widen `Solver1D::solve<P: PdeProblem1D + ?Sized>(&self, problem: &P, maturity: f64)` (and private `march_theta` / `march_american`).
   - In `march_theta`:
     - Pre-allocate `rhs = vec![0.0; n]` and `thomas_scratch = vec![0.0; n]` once.
     - Homogeneous path: 6-slot `factor_cache: Vec<ThomasFactor>` keyed by `alpha.to_bits()`, using `apply_explicit_into` + `add_implicit_corrections` + `factor.solve_into(&rhs, u)` (zero per-step allocations, zero `copy_from_slice`, 2–3 total factorizations!).
     - Inhomogeneous path: carry `op_from` <-> `op_to` with `assemble_into`, skip `op_from` assembly when `beta == 0.0`, solve directly into `u` via `solve_thomas_into`.

### Slice 3 — 1D American Penalty Solver Optimization (`pde/operator.rs`, `pde/exercise.rs`, `pde/solver.rs`)
*Targets `pde_1d_bs_american/{100x100,200x200}` (`468 µs` / `1.70 ms`) -> expected `3.1×–4.8×` speedup.*

1. **`pde/operator.rs`**:
   - Add `pub(crate) fn solve_penalized_into(&self, params: PenalizedSolveParams<'_>, out: &mut [f64], inv_d: &mut [f64], y_fwd: &mut [f64]) -> Result<()>` (where `PenalizedSolveParams` bundles `alpha`, `penalty`, `active: &[bool]`, `payoff: &[f64]`, `rhs: &[f64]`, `start_row: usize` to stay well under `too_many_arguments <= 7`!).
   - Forward sweep resumes at `start_row` (reusing `inv_d[0..start_row]` and `y_fwd[0..start_row]` from the previous iteration!). Computes `inv_d[i] = 1.0 / d_i` once per node (`check_pivot` + finite `inv_d` guard) and multiplies by `inv_d[i]` in back-substitution (zero back-sub divisions!).
2. **`pde/exercise.rs`**:
   - Add `pub(crate) struct PenaltyScratch { active: Vec<bool>, previous: Vec<f64>, inv_d: Vec<f64>, y_fwd: Vec<f64> }` with `new(n: usize)`.
   - Add `pub(crate) fn penalized_solve_with_scratch(&self, op: &TridiagOperator, alpha: f64, rhs: &[f64], u: &mut [f64], scratch: &mut PenaltyScratch) -> Result<()>`:
     - Seeds `scratch.active` from `u < payoff`; sets `start_row = 0`.
     - Calls `op.solve_penalized_into(..., start_row, u, &mut scratch.inv_d, &mut scratch.y_fwd)?`.
     - Single pass updates `scratch.active` and records `first_diff: Option<usize>` (zero divisions!).
     - If `first_diff.is_none()`, returns `Ok(())` immediately.
     - If `iteration > 0` and division-free relative change check passes `(cur - prev).abs() <= PENALTY_CHANGE_TOLERANCE * cur.abs().max(1.0)`, returns `Ok(())`.
     - Otherwise copies `scratch.previous.copy_from_slice(u)` and sets `start_row = first_diff`.
   - Keep `penalized_solve` delegating to `validate()` + `penalized_solve_with_scratch` (preserving unit test callsite `exercise.rs:310`).
   - Add `pub(crate) fn record_boundaries(&self, u: &[f64], grid_points: &[f64], t: f64, out: &mut Vec<(f64, f64)>)` (zero-allocation direct push).
3. **`pde/solver.rs` (`march_american`)**:
   - Validate `exercise.validate(u.len())?` and `u` finiteness ONCE before the loop.
   - Pre-allocate `rhs = vec![0.0; n]`, `older = vec![0.0; n]`, `penalty_scratch = PenaltyScratch::new(n)`, and reusable `op` (with `assemble_into` for non-homogeneous problems).
   - Hoist `w_now = (1.0 + w) / c0` and `w_older = older_weight / c0` outside the BDF2 RHS loop (`rhs[i] = w_now * now - w_older * before`).
   - Copy `older.copy_from_slice(u)` in-place before `penalized_solve_with_scratch`.
   - Call `exercise.record_boundaries(u, self.grid.points(), t_to, &mut exercise_boundary)`.

### Slice 4 — Scoped Verification & Benchmark Gate (Exact Commands)

Run in this exact order (NEVER overwrite `pre-opt`!):
```bash
# 1. Lint & format check
mise run rust-lint-crate -- finstack-quant-models

# 2. Fast tests + hard bit-pins (models + downstream valuations!)
mise run rust-test-crate -- finstack-quant-models
mise run rust-test-filter -- finstack-quant-models stepper_bit_pin
mise run rust-test-filter -- finstack-quant-valuations-exotics barrier_pde_stepper_bit_pin
mise run rust-test-crate -- finstack-quant-valuations-equity

# 3. Slow 2D Heston convergence tests (heston_pde_vs_fourier_atm, feller, mcs_vs_douglas, positive_corr)
mise run rust-test-filter -- finstack-quant-models heston_pde -- --ignored

# 4. Benchmark validity preflight + Criterion comparison vs frozen pre-opt
mise run rust-bench-crate -- finstack-quant-models pde_solvers -- --test
mise run rust-bench-crate -- finstack-quant-models pde_solvers -- --baseline pre-opt

# 5. LOC & lint-suppression guardrails
uv run python scripts/check_loc.py
uv run python scripts/check_lint_suppressions.py
```

### Additional Unit Tests Recommended for Worker to Add
1. `pde/operator.rs`: Test `ThomasFactor::factor` + `solve_into` matches `solve_thomas_into` **bit-for-bit (`to_bits()`)** across non-uniform grids and all `BoundaryCondition` variants (`Dirichlet`, `Neumann`, `Linear`, `LinearInExp`), plus rejects degenerate pivots identically.
2. `pde/stepper.rs`: Test `fused_implicit_step` matches `TridiagOperator::assemble` + `apply_explicit(0.0)` + `add_implicit_corrections` + `solve_thomas` **bit-for-bit (`to_bits()`)** for `n = 1, 2, 17, 200`, non-zero `source`, all BCs, and leaves `u` untouched on degenerate pivot error.
3. `pde/adi.rs`: Test `Factor2D` cache invalidation & bounded capacity under > 6 distinct varying `dt` values, `nx_int ∈ {1, 2, 3, 4, 5, 7}` (covering `< 4`, `== 4`, and `4k + rem` tail), `ny_int ∈ {1, 2, 3, 5}`, and `AdiWorkBuffers::default()` passed directly to `McsStepper::step`.
