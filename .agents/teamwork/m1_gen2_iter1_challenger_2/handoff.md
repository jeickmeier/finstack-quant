# Milestone M1 (Recovery Gen 2, Iteration 1) — Challenger 2 Handoff

**Agent**: `m1_gen2_iter1_challenger_2` (Independent Performance, Scaling & Baseline Integrity Challenger)  
**Parent Sub-Orchestrator**: `150348c5ee6d22d1f95237607ef88f98` (`sub_orch_m1_mc_gen2`)  
**Completed (UTC)**: `2026-12-07T06:24:29Z`

---

## Verdict

**`REJECT`**

- **Performance, Scaling, Reconciliation & Baseline Immutability**: **PASS** — Frozen `pre-opt` archive is 100% unmodified at the OS inode level (`172/172` dirs, `688/688` files, `ctime_ns == mtime_ns <= 2026-12-07T02:39:22.227863Z`, `516/516` exact value match against `TEST_READY.md`); all **75/75** M1 Criterion IDs reconcile 1:1 (`0/450` mismatches, `75/75` strictly post-edit, `0` serial window overlaps, `1.86%` median 95% CI width); LMM forward scaling collapsed from `O(N²)` to `O(N)` (`10.41×` at `N=80`); overall 75-case geometric mean speedup is **`1.704×`** (`71/75` improved, **`0` genuine performance regressions**).
- **Blocking Defect (1) — Silent Cross-Process Cache-Staleness Regression in Newly Added `ExactMultiGbm::prepare`/`step_at`**:
  - In `HEAD`, `ExactMultiGbm` (`finstack-quant/models/src/monte_carlo/discretization/exact.rs`) was a stateless unit struct (`pub struct ExactMultiGbm;`).
  - M1 introduced stateful caching (`PreparedMultiGbm`) keyed **only** on `(dim, t.to_bits(), dt.to_bits())`, with **zero process-identity or parameter-fingerprint guard** — unlike all 7 other cached schemes in M1 (`QeHeston`, `QeCir`, `ExactHullWhite1F`, `ExactSchwartzSmith`, `CreditLineDiscretization`, `RoughBergomiEuler`, `CheyetteRoughEuler`), every one of which enforces process-match invalidation and tests it.
  - Reusing a prepared `ExactMultiGbm` across two `MultiGbmProcess` (or any two `P: StochasticProcess + ProportionalDiffusion`) instances sharing the same `dim` and `TimeGrid` (e.g., bumped vols/rates via the public `Discretization::step_at` API) **silently computes transitions with the stale process's drift and volatility**.
  - **Required Fix**: Guard `ExactMultiGbm`'s `PreparedMultiGbm` cache (and `work_size`) with a process-instance identity check (e.g., a backward-compatible defaulted `fn cache_instance_id(&self) -> Option<u64> { None }` on `ProportionalDiffusion`, returning `Some(self.id)` on `MultiGbmProcess` / `GbmProcess` via `AtomicU64`, and leaving `self.prepared = None` when `None`) plus a unit test verifying `prepared.step_at(iv, &proc_b, ...)` matches `direct.step(&proc_b, ...)` bit-for-bit on a same-`dim`, same-grid process with different drift/vol.

---

## 1. Frozen `pre-opt` Baseline Immutability Verification

Independently audited all `target/criterion/**/pre-opt/` artifacts directly from disk via an isolated temp-dir Python probe (zero concurrent Criterion runs, zero `--save-baseline pre-opt`):

| Check | Result | Evidence |
|---|---|---|
| `pre-opt` directory count | **PASS (`172 / 172`)** | Exact match across all 11 targets |
| `pre-opt` file count & schema | **PASS (`688 / 688`)** | `172` each of `benchmark.json`, `estimates.json`, `sample.json`, `tukey.json`; `0` missing |
| `mtime <= 2026-12-07T02:39:23Z` | **PASS (`688 / 688`)** | `min = 2026-12-07T01:47:33.749816Z` (`cos_batch/16`), `max = 2026-12-07T02:39:22.227863Z` (`mc_cholesky_fbm/128`) |
| OS inode `ctime_ns == mtime_ns` | **PASS (`688 / 688`, `0` mismatches)** | `min_ctime = 01:47:33.749816Z`, `max_ctime = 02:39:22.227863Z` — non-forgeable kernel proof no `pre-opt` file was rewritten or `touch`ed since M0 freeze |
| Frozen `TEST_READY.md` parity | **PASS (`516 / 516`, `0` mismatches)** | `only_in_tr = 0`, `only_on_disk = 0`; all `172` medians + `344` CI bounds match frozen `TEST_READY.md` verbatim |
| `pre-opt` `sample.json` median check | **PASS (`0 / 172` anomalies)** | Recomputed `statistics.median(time / iter)` matches `estimates.json` within `1e-9` on all 172 cases |
| Canonical 688-file `sha256sum` digest | **PASS (exact match)** | `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (sorted `<sha256>  <rel_path>\n` over all 688 `pre-opt` JSONs — matches Worker handoff) |
| M0 Auditor ad-hoc digest `b7ff5287...` | **NOTE (formula undocumented in M0)** | `m0_iter2_auditor/handoff.md:250` logged `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00` from an ad-hoc inline Python one-liner over `172 × 3` JSONs + `st_mtime_ns` + `st_size` without persisting the exact delimiter/framing expression. We tested 400+ framing permutations without matching that unpublished framing; however, `ctime_ns == mtime_ns <= 02:39:22.227863Z` (`0/688` inode changes) + `516/516` `TEST_READY.md` parity + `0/172` `sample.json` anomalies provides stronger independent immutability proof than any ad-hoc framing hash. *(Recommendation for M2–M5: standardize on the canonical `sha256sum` command producing `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`.)* |

---

## 2. Complete 75-Case Disk Reconciliation (`mc_hot_paths`, `mc_scaling`, `mc_extended`)

Parsed every `target/criterion/**/{pre-opt,new}/{estimates.json,benchmark.json,sample.json}` and `change/estimates.json` directly from disk and cross-checked 1:1 against Section 4 of `m1_gen2_iter1_worker/handoff.md`:

- **ID & Target Coverage**: **`75 / 75`** exact match (`mc_hot_paths`: `13`, `mc_scaling`: `38`, `mc_extended`: `24`; `0` missing, `0` duplicates).
- **1:1 Cell Parity**: **`0 / 450`** mismatches across all 75 rows × 6 numeric cells (`pre-opt` median, `new` median, speedup, `Δ (%)`, `new` 95% CI lower, `new` 95% CI upper).
- **`new` Sample Integrity**: **`0 / 75`** anomalies (`statistics.median(time / iter)` matches `new/estimates.json` `median.point_estimate` to `< 1e-9`, and `0 < lo <= med <= hi` on every case).
- **Strict Post-Edit Ordering (`post_edit = True` on `75 / 75`)**:
  - Latest modified `.rs` file in `finstack-quant/models/src/monte_carlo/**` (and across the entire repo outside `.agents/`): **`2026-12-07T05:45:45.546673Z`** (`finstack-quant/models/src/monte_carlo/rng/philox.rs`), matching Worker's reported timestamp to the microsecond.
  - Earliest `new/estimates.json` mtime: **`2026-12-07T05:59:38.725210Z`** (`+13m 53s` strictly after final edit).
  - `post_edit` failures across all `75` `new/estimates.json` and `75` `change/estimates.json` files: **`0`**.
- **Strictly Serial Capture Windows (`0` overlaps)**:
  1. `mc_hot_paths` (`n=13`): `2026-12-07T05:59:38.725210Z .. 06:00:33.713344Z` (`54.99 s`)
  2. `mc_scaling` (`n=38`): `2026-12-07T06:00:47.394373Z .. 06:02:40.326860Z` (`112.93 s`, gap `+13.681 s`)
  3. `mc_extended` (`n=24`): `2026-12-07T06:02:58.256207Z .. 06:04:32.007250Z` (`93.75 s`, gap `+17.929 s`)
- **Noise & 95% CI Width Audit (`(hi - lo) / med`)**:
  - `pre-opt` across 75 M1 cases: median **`1.99%`**, max **`12.13%`** (`mc_payoffs/cliquet_12m`).
  - `new` across 75 M1 cases: median **`1.86%`** (cleaner than `pre-opt`), max **`7.71%`** (`scaling_lsmc_estimators/2500_estimators_5000_physical_paths`); only 6/75 exceed 5% and **0/75 exceed 8%**, confirming noise-free serial capture.

### Aggregate Speedup Summary

| Suite | Cases | Geometric Mean | Min | Median | Max |
|---|---:|---:|---:|---:|---:|
| `mc_hot_paths` | 13 | **`1.546×`** | `1.070×` | `1.131×` | `3.974×` |
| `mc_scaling` | 38 | **`1.975×`** | `0.964×` | `1.763×` | `10.408×` |
| `mc_extended` | 24 | **`1.423×`** | `0.971×` | `1.198×` | `4.399×` |
| **All M1** | **75** | **`1.704×`** | **`0.964×`** | **`1.220×`** | **`10.408×`** |

---

## 3. Asymptotic Scaling & Parallel Efficiency Audit

Empirical doubling/step ratios and log-log scaling exponents $\alpha = \ln(t_2/t_1) / \ln(N_2/N_1)$ computed directly from disk medians:

### 3.1 LMM Forward Scaling — `O(N²)` Collapsed to `O(N)`

| Forwards $N$ | `pre-opt` | `new` | Speedup | `pre` Ratio (`slope`) | `new` Ratio (`slope`) |
|---:|---:|---:|---:|---:|---:|
| 10 | 6.79 µs | 3.51 µs | `1.93×` | — | — |
| 20 | 23.79 µs | 7.90 µs | `3.01×` | `3.51×` (`1.81`) | **`2.25×` (`1.17`)** |
| 40 | 88.80 µs | 16.07 µs | `5.53×` | `3.73×` (`1.90`) | **`2.03×` (`1.02`)** |
| 80 | 331.55 µs | 31.85 µs | **`10.41×`** | `3.73×` (`1.90`) | **`1.98×` (`0.99`)** |

**Verified**: Doubling ratios collapsed from `3.73×` (`O(N²)`) to **`1.98×`–`2.03×` (`O(N)`, exponent `0.99`)**; speedup grows linearly with `N` (`1.93× → 3.01× → 5.53× → 10.41×`).

### 3.2 All Other Scaling Curves

| Scaling Family | Points (`N`) | Speedup Range | `pre` Slope(s) | `new` Slope(s) | Assessment |
|---|---|---|---|---|---|
| LMM Steps (`20` fwds) | `8 → 16 → 32` | `3.02× / 3.01× / 2.99×` | `1.00, 0.99` | **`1.01, 1.00`** | Textbook `O(M)` with uniform `3.0×` win |
| Rough Heston Steps | `50 → 100 → 200 → 252` | `2.19× → 2.99× → 3.73× → 3.97×` | `1.80, 1.92, 1.96` | **`1.35, 1.60, 1.69`** | Inherent `O(M²)` Volterra with growing L1/SIMD win |
| Volterra Steps | `64 → 128 → 256` | `1.99× → 2.26× → 2.69×` | `1.86, 2.03` | **`1.67, 1.78`** | Reversed-lag SIMD dot product + stack scratch win |
| Cholesky fBM | `64 → 128` | `2.51× → 2.85×` | `2.05` | **`1.86`** | Row-major contiguous dot product win |
| LSQ Observations (`k=3`) | `100 → 500 → 2000` | `2.66× / 3.15× / 2.80×` | `0.77, 0.87` | **`0.67, 0.95`** | `O(n·k²)` Chan thin QR + stack `3×3` SVD |
| LSMC Estimators | `1000 → 2500 → 5000` | `1.54× / 1.55× / 1.59×` | `1.02, 1.06` | **`1.01, 1.02`** | Clean `O(P)` scaling, ~`1.56×` speedup |
| MultiGBM Assets | `2 → 5 → 10` | `1.16× / 1.17× / 1.16×` | `0.87, 0.92` | **`0.86, 0.93`** | Clean `O(D)` scaling, uniform `~1.16×` speedup |
| Heston Paths | `1000 → 4000 → 8000` | `1.13× / 1.14× / 1.15×` | `1.00, 1.00` | **`0.99, 0.99`** | Exact `O(P)` scaling |
| European Paths | `2500 → 10000 → 40000` | `1.20× / 1.19× / 1.20×` | `0.99, 1.00` | **`1.00, 0.99`** | Exact `O(P)` scaling |
| European Steps | `52 → 126 → 252` | `1.17× / 1.17× / 1.13×` | `0.97, 0.94` | **`0.98, 1.00`** | Clean `O(M)` scaling |
| ExactGbm Steps | `52 → 126 → 252 → 504` | `1.02× / 0.96× / 0.98× / 1.01×` | `0.96, 1.00, 1.01` | **`1.03, 0.98, 0.97`** | Untouched control kernel (`14.94–15.56 ns/step`) |

### 3.3 Rayon Parallel Scaling (2 vCPUs)

| Workload | `pre-opt` Serial / Parallel | `pre` Speedup (`Eff.`) | `new` Serial / Parallel | `new` Speedup (`Eff.`) |
|---|---|---|---|---|
| **GBM 40k** | `154.21 ms / 76.14 ms` | `2.025×` (`101.3%`) | `127.82 ms / 65.40 ms` | **`1.955×` (`97.7%`)** |
| **Heston 20k** | `264.05 ms / 135.72 ms` | `1.946×` (`97.3%`) | `237.55 ms / 119.29 ms` | **`1.991×` (`99.6%`)** |

Both serial and parallel paths improved strongly (`-17.11%/-14.11%` on GBM, `-10.04%/-12.11%` on Heston) with `97.7%`–`99.6%` parallel scaling efficiency preserved on 2 vCPUs.

---

## 4. Skeptical Regression Audit (4 Non-Improved / Borderline Cases + Disassembly)

Scanned all 75 cases for `delta_med > -2.5%` or `change/estimates.json` 95% CI upper bound `> 0%`. Only **5** cases triggered (`scaling_exact_gbm_steps/{52,126,252,504}` + `mc_simulate_paths/gbm_5000x100`):

| Case | `pre` Med / Mean | `new` Med / Mean | Criterion `change/med` [95% CI] | Criterion `change/mean` [95% CI] | Exact Perm `p(mean)` / MWU `p` | Verdict |
|---|---|---|---|---|---|---|
| `scaling_exact_gbm_steps/52` | `803.25 / 813.64 ns` | `785.25 / 795.42 ns` | `-2.24% [-3.89%, +0.47%]` | `-2.24% [-6.17%, +0.48%]` | `0.2609` / `0.1124` | Faster (`15.45 → 15.10 ns/step`) |
| `scaling_exact_gbm_steps/126` | `1.89 / 1.89 µs` | `1.96 / 1.97 µs` | `+3.74% [+1.91%, +6.91%]` | `+4.18% [+2.45%, +5.44%]` | `0.0001` / `0.0007` | **No code regression** (untouched `ExactGbm::step`, `+0.56 ns/step` LTO layout/host jitter) |
| `scaling_exact_gbm_steps/252` | `3.77 / 3.78 µs` | `3.85 / 3.88 µs` | `+2.24% [+0.33%, +5.27%]` | `+2.56% [+0.87%, +4.03%]` | `0.0028` / `0.0032` | **No code regression** (untouched `ExactGbm::step`, `+0.32 ns/step` LTO layout/host jitter) |
| `scaling_exact_gbm_steps/504` | `7.59 / 7.63 µs` | `7.53 / 7.54 µs` | `-0.75% [-2.42%, +0.38%]` | `-1.13% [-2.16%, -0.19%]` | `0.0343` / `0.0696` | Faster (`15.06 → 14.94 ns/step`) |
| `mc_simulate_paths/gbm_5000x100` | `21.04 / 21.93 ms` | `21.68 / 21.77 ms` | `+3.04% [-3.73%, +5.73%]` | **`-0.71% [-7.30%, +4.98%]`** | **`0.8921`** / `0.4057` | **Pure noise** (`mean` improved `-0.71%`, heavy sample overlap `[20.57..27.46]` vs `[20.76..23.57] ms`) |

### Deep Disassembly & Source Forensics
1. **`scaling_exact_gbm_steps/{52,126,252,504}`**:
   - Verified via `git diff` that `ExactGbm` (`discretization/exact.rs:1-135`) and `GbmProcess` (`process/gbm.rs`) have **0 modified lines** in M1.
   - Read-only `objdump` of `mc_scaling::scaling_exact_gbm_steps::{closure#0}::{closure#0}` (`0x1ec740..0x1ec878`) confirms LLVM emits the minimal untouched `ExactGbm::step` loop ending in `call exp@GLIBC_2.29`.
   - The non-monotonic sign flips (`-2.24%`, `+3.74%`, `+2.24%`, `-0.75%`) correspond to `±0.56 ns/step` (`~1.5` CPU cycles) of LTO code-alignment / 1-second host turbo jitter on an unmodified kernel.
2. **`mc_simulate_paths/gbm_5000x100` (Non-Blocking Advisory — Explains Why Gain Was Flat)**:
   - Statistically indistinguishable from zero (`mean` `-0.71%`, exact permutation `p = 0.8921`, Criterion CIs cross 0 cleanly).
   - Read-only `objdump` of `simulate_with_noise<GbmProcess, ExactGbm>::{closure#11}` (`0x3d1520`) in `mc_extended` explains why `heston_2000x52` gained `-11.98%` from `simulate/runner.rs`'s `step_at` wiring while `gbm_5000x100` stayed flat: at `0x3d1bdb`, LLVM did **not** inline `ExactGbm::step_at` into the parallel closure (`call 343700 <ExactGbm::step_at>`, spilling `StepInterval` + 3 stack args + `Result<()>` sret per step), and `values = vec![0.0; 505_000]` (4.04 MB fresh allocation/zeroing across 5,000 tiny 808-byte `par_chunks_mut` chunks) dominates runtime. Not a regression — purely an uncaptured opportunity (optional advisory).

---

## 5. Complexity-vs-Gain Audit & Blocking Cache-Staleness Defect

### 5.1 Complexity-vs-Gain Audit Across Features #9–#13
Audited `git diff` across all 52 modified files (`+4,687 / -1,167` lines, including 15 comprehensive unit tests). Every optimization delivers clear, directly measured Criterion gains with zero dead code or speculative bloat:
- **Feature #9** (`lmm.rs`, `lmm_predictor_corrector.rs`): `1.93×`–`10.41×`, `O(N²) → O(N)`.
- **Feature #10** (`fbm.rs`, `volterra.rs`, `rough_heston.rs`, `rough_bergomi.rs`, `cheyette_rough.rs`): `1.22×`–`3.97×`.
- **Feature #11** (`lsq.rs`, `lsmc/{engine,pricer}.rs`): `1.54×`–`3.20×`.
- **Feature #12** (`qe_common.rs`, `qe_heston.rs`, `qe_cir.rs`, `exact_hw1f.rs`): `1.11×`–`2.21×`.
- **Feature #13** (`traits.rs`, `payoff/*`, `philox.rs`, `engine/*`, `exact.rs`, `schwartz_smith.rs`, `credit_line.rs`, `euler.rs`, `local_vol.rs`, `sobol_bridge.rs`, `path_dependent/pricer.rs`, `greeks/finite_diff.rs`, `simulate/runner.rs`): `1.07×`–`4.40×` (`PathState::reset` confirmed actively used by streaming LRM `4.40×` and CRN replay `1.87×`/`2.33×`; `set_indexed_spots` confirmed used by `MultiGbmProcess` `1.16×`; `#[inline]` on `euler.rs`/`local_vol.rs` yields `1.12×` on `mc_processes/local_vol`).

### 5.2 BLOCKING DEFECT: Cross-Process Cache Staleness in `ExactMultiGbm` (`discretization/exact.rs:246-350`)

- **File & Lines**: `finstack-quant/models/src/monte_carlo/discretization/exact.rs:138-154, 246-350`
- **Defect**: In `HEAD`, `ExactMultiGbm` was a stateless unit struct (`pub struct ExactMultiGbm;`). M1 added `PreparedMultiGbm` caching `(drift_terms, vol_sqrt_dts)` keyed **only** on `prep.dim == process.dim()` and `(interval.t.to_bits(), interval.dt.to_bits())`:
  ```rust
  if let Some(prep) = &self.prepared
      && prep.dim == process.dim()
      && x.len() >= prep.dim
      && z.len() >= prep.dim
      && let Some(&(t_bits, dt_bits)) = prep.intervals.get(interval.index)
      && t_bits == interval.t.to_bits()
      && dt_bits == interval.dt.to_bits()
  ```
- **Failure Scenario (Silent Wrong Financial Results)**:
  1. Caller constructs `let mut disc = ExactMultiGbm::new();`, prepares on `proc_a` (e.g., 3-asset `MultiGbmProcess` with `sigma = 0.20`), and later calls the public trait method `disc.step_at(iv, &proc_b, &mut x, &z, &mut work)` with `proc_b` (3-asset `MultiGbmProcess` with bumped `sigma = 0.40` or bumped `r`/`q`, or a different `P: StochasticProcess + ProportionalDiffusion` type of dimension 3) on the same `TimeGrid`.
  2. `prep.dim == process.dim()` and `(t_bits, dt_bits)` both match, so `ExactMultiGbm::step_at` **silently advances `x` using `proc_a`'s stale drift and volatility** instead of `proc_b`'s.
  3. Similarly, `ExactMultiGbm::work_size(&self, &proc_b)` returns `0` whenever `prep.dim == proc_b.dim()`.
- **Consistency Gap Across M1**: Every other cached scheme in M1 (`QeHeston`, `QeCir`, `ExactHullWhite1F`, `ExactSchwartzSmith`, `CreditLineDiscretization`, `RoughBergomiEuler`, `CheyetteRoughEuler` — **7 / 7**) explicitly enforces process-identity or parameter-fingerprint matching (including refreshing `id` in `HestonProcess::with_drift_schedule`) AND includes a unit test verifying process-change invalidation. `ExactMultiGbm` (`exact.rs:653`) is the sole omission.
- **Concrete Zero-Overhead Fix**:
  1. Add a monotonic `AtomicU64` `id: u64` field to `MultiGbmProcess` (immutable after construction; `0` `&mut self` methods in `process/gbm.rs`; does not derive `Serialize`/`Deserialize`/`JsonSchema`) — and optionally to `GbmProcess` (refreshing `id` in `with_drift_schedule`).
  2. Add a backward-compatible defaulted method on `ProportionalDiffusion` (`traits.rs:653`, Rust-only marker trait not in Python/WASM bindings):
     ```rust
     #[inline]
     fn cache_instance_id(&self) -> Option<u64> {
         None
     }
     ```
     Implement it on `MultiGbmProcess` (returning `Some(self.id)`) and optionally `GbmProcess`.
  3. In `ExactMultiGbm::prepare`, only populate `self.prepared` (recording `process_id: u64`) when `process.cache_instance_id()` returns `Some(id)` (custom external `ProportionalDiffusion` impls safely default to `None` and never suffer stale cross-process caching). Guard both `step_at` and `work_size` with `process.cache_instance_id() == Some(prep.process_id)` (a single `u64` comparison, zero hot-path overhead).
  4. Extend `test_exact_multi_gbm_prepared_step_at_and_fallback` (`exact.rs:653`) to test calling `prepared.step_at(iv, &proc_b, ...)` with a same-`dim`, same-grid `MultiGbmProcess` having different rates/vols and assert bit-exact agreement with `direct.step(&proc_b, ...)`.

---

## 6. Unchallenged Areas & Cleanliness Confirmation

- **Unchallenged Areas**:
  - Live Criterion benchmark re-execution was intentionally skipped per hard rule (no concurrent timed benchmarks while peer verifiers are active); all timing verification was performed non-destructively from disk Criterion JSONs + raw `sample.json` statistical tests + read-only `objdump` disassembly.
  - Full numerical edge-case/bit-pin test execution (`rust-test-crate`, `--slow`, `lmm_extreme`, `lsq` subnormals, `Payoff::value_amount` boundary fuzzing) is owned by Challenger 1 and Reviewers 1–2.
- **Cleanliness & Read-Only Verification**:
  - Zero repository files modified by Challenger 2 (`git status` / `git diff` untouched: `58` modified tracked + `6` untracked M0 bench files = `64` repo files unchanged).
  - All temporary probe directories created by Challenger 2 via `mktemp -d -- /tmp/teamwork_probe.XXXXXX` (`chmod 700`) were automatically removed via `trap 'rm -rf "$PROBE_DIR"' EXIT`.
