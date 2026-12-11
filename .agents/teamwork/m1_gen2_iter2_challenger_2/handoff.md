# Milestone M1 (Recovery Gen 2, Iteration 2) — Challenger 2 Handoff

**Agent**: `m1_gen2_iter2_challenger_2` (Independent Performance, Scaling & Baseline Integrity Challenger)  
**Parent Sub-Orchestrator**: `150348c5ee6d22d1f95237607ef88f98` (`sub_orch_m1_mc_gen2`)  
**Completed (UTC)**: `2026-12-07T07:37:23Z`

---

## Verdict

**`APPROVE`**

- **Frozen `pre-opt` Baseline Immutability**: **PASS** — `172/172` dirs, `688/688` files, OS inode `ctime_ns == mtime_ns` (`0/688` mismatches, `<= 2026-12-07T02:39:22.227863Z`), `516/516` `TEST_READY.md` parity (`0` mismatches), `0/172` `sample.json` anomalies, canonical sorted 688-file `sha256sum` = `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`.
- **75-Case Disk Reconciliation & Post-Edit Serial Ordering**: **PASS** — `75/75` IDs matched, `0/450` numeric mismatches against Iter 2 Worker's table, `0/75` `new/sample.json` median anomalies, `150/150` (`75` `new` + `75` `change`) `estimates.json` strictly after latest `.rs` mtime (`2026-12-07T07:08:00.700186Z` on `pricer/lsq.rs`), `0` serial capture window overlaps.
- **Performance, Scaling & Regression Audit**: **PASS** — Overall 75-case geometric mean speedup improved from `1.704×` (Iter 1) to **`1.707×`** (`72/75` improved, **`0` regressions**); LMM forward scaling maintains textbook `O(N²)` → `O(N)` collapse (`10.47×` at `N=80`, doubling ratio `1.98×`, exponent `0.99`); Iter 2's branchless 4-way IEEE-754 `max_abs_or_nonfinite` in `lsq.rs` accelerated all `8/8` LSQ+LSMC benchmarks a further `-4.73%` to `-10.38%` beyond Iter 1 (`lsq_regression/500`: `3.39×`, `scaling_lsq_observations/2000`: `3.12×`, `lsmc_pricer`: `1.68×`); Rayon 2-vCPU efficiency holds at `97.7%` (GBM) and `99.1%` (Heston); all 3 flat/borderline cases (`scaling_exact_gbm_steps/{126,252}`, `mc_simulate_paths/gbm_5000x100`) and `mc_payoffs/range_accrual_252` (`-0.41%` vs `pre-opt`) are confirmed non-regressed via statistical tests and x86-64 disassembly.
- **Iter 1 Challenger 2 Blocker Closure (`ExactMultiGbm` & `ExactGbm` Process-Identity Guard)**: **CLOSED & VERIFIED** — Shared monotonic `NEXT_GBM_PROCESS_ID` (`process/gbm.rs`), backward-compatible defaulted `ProportionalDiffusion::cache_instance_id` (`traits.rs`), guarded `ExactMultiGbm` & `ExactGbm` (`discretization/exact.rs`), zero hot-path overhead verified via x86-64 disassembly, and thorough bit-exact invalidation unit tests.

---

## 1. Frozen `pre-opt` Baseline Immutability Verification

Independently audited all `target/criterion/**/pre-opt/` files directly from disk via an isolated temp-dir Python probe (zero concurrent Criterion runs, zero `--save-baseline pre-opt`):

| Check | Result | Independent Evidence |
|---|---|---|
| `pre-opt` directory count | **PASS (`172 / 172`)** | Exact match across all 11 targets |
| `pre-opt` file count & schema | **PASS (`688 / 688`)** | `172` each of `benchmark.json`, `estimates.json`, `sample.json`, `tukey.json`; `0` missing |
| `mtime <= 2026-12-07T02:39:22.227863Z` | **PASS (`688 / 688`)** | `min = 2026-12-07T01:47:33.749816Z`, `max = 2026-12-07T02:39:22.227863Z` |
| OS inode `ctime_ns == mtime_ns` | **PASS (`688 / 688`, `0` mismatches)** | Kernel-enforced proof zero `pre-opt` files were modified or `touch`ed since M0 freeze |
| Frozen `TEST_READY.md` parity | **PASS (`516 / 516`, `0` mismatches)** | `only_tr = 0`, `only_disk = 0`; all `172` medians + `344` CI bounds match verbatim |
| `pre-opt` `sample.json` median parity | **PASS (`0 / 172` anomalies)** | `statistics.median(time / iter)` matches `estimates.json` within `1e-9` on all 172 cases |
| Canonical 688-file `sha256sum` | **PASS (exact match)** | `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c` (identical to M0/Iter 1/Iter 2) |

---

## 2. Complete 75-Case Disk Reconciliation (`mc_hot_paths`, `mc_scaling`, `mc_extended`)

Parsed every `target/criterion/**/{pre-opt,new}/{estimates.json,benchmark.json,sample.json}` and `change/estimates.json` from disk and verified 1:1 against Section 5 of `m1_gen2_iter2_worker/handoff.md`:

- **Coverage**: **`75 / 75`** exact ID match (`mc_hot_paths`: `13`, `mc_scaling`: `38`, `mc_extended`: `24`).
- **Numeric Cell Parity**: **`0 / 450`** mismatches across all 75 rows × 6 numeric cells (`pre-opt` median, `new` median, speedup, `Δ (%)`, `new` 95% CI lower, `new` 95% CI upper), plus `0` target-label mismatches.
- **`new` Sample Integrity**: **`0 / 75`** anomalies (`statistics.median(time / iter)` matches `new/estimates.json` `median.point_estimate` within `1e-9` and `0 < lo <= med <= hi` on all 75 cases).
- **Strict Post-Edit Ordering (`0 / 150` failures)**:
  - Latest modified `.rs` file across the entire repository (outside `.agents/` and `target/`): **`2026-12-07T07:08:00.700186Z`** (`finstack-quant/models/src/monte_carlo/pricer/lsq.rs`), matching Worker's timestamp to the microsecond.
  - Earliest `new/estimates.json` mtime: **`2026-12-07T07:20:26.475883Z`** (`+12m 25.8s` strictly after final edit).
  - All `75/75` `new/estimates.json` and `75/75` `change/estimates.json` files post-date `07:08:00.700186Z`.
- **Strictly Serial Capture Windows (`0` overlaps)**:
  1. `mc_hot_paths` (`n=13`): `2026-12-07T07:20:26.475883Z .. 07:21:20.575928Z` (`54.10 s`)
  2. `mc_scaling` (`n=38`): `2026-12-07T07:21:23.988183Z .. 07:23:15.556526Z` (`111.57 s`, gap `+3.412 s`)
  3. `mc_extended` (`n=24`): `2026-12-07T07:23:22.249027Z .. 07:24:54.423921Z` (`92.17 s`, gap `+6.693 s`)
- **95% CI Width Distribution (`(hi - lo) / med`)**:
  - `pre-opt` (75 cases): median **`1.99%`**, max **`12.13%`** (`mc_payoffs/cliquet_12m`).
  - `new` (75 cases): median **`2.20%`**, max **`11.36%`** (`mc_processes/cheyette_rough`), `13/75 > 5%`, `4/75 > 8%` (all 4 `> 8%` cases fall inside a transient 43-second VM jitter burst in `mc_extended` from `07:24:06Z` to `07:24:49Z` — see Section 4).

### Aggregate Speedup Summary (Iter 1 vs Iter 2)

| Suite | Cases | Iter 1 Geomean | Iter 2 Geomean | Min | Median | Max |
|---|---:|---:|---:|---:|---:|---:|
| `mc_hot_paths` | 13 | `1.546×` | **`1.5863×`** | `1.0774×` | `1.1373×` | `4.3845×` |
| `mc_scaling` | 38 | `1.975×` | **`1.9795×`** | `0.9951×` | `1.8106×` | `10.4716×` |
| `mc_extended` | 24 | `1.423×` | **`1.4041×`** | `0.9917×` | `1.1834×` | `4.4230×` |
| **All M1** | **75** | **`1.704×`** | **`1.7067×`** | **`0.9917×`** | **`1.2131×`** | **`10.4716×`** |

---

## 3. Asymptotic Scaling, Iter-1-to-Iter-2 Delta & Parallel Efficiency Audit

### 3.1 LMM Forward Scaling — `O(N²)` Collapsed to `O(N)`

| Forwards $N$ | `pre-opt` | Iter 2 `new` | Speedup | `pre` Ratio (`slope`) | `new` Ratio (`slope`) |
|---:|---:|---:|---:|---:|---:|
| 10 | 6.79 µs | 3.55 µs | `1.91×` | — | — |
| 20 | 23.79 µs | 8.06 µs | `2.95×` | `3.51×` (`1.81`) | **`2.27×` (`1.18`)** |
| 40 | 88.80 µs | 15.98 µs | `5.56×` | `3.73×` (`1.90`) | **`1.98×` (`0.99`)** |
| 80 | 331.55 µs | 31.66 µs | **`10.47×`** | `3.73×` (`1.90`) | **`1.98×` (`0.99`)** |

### 3.2 All Other Scaling Curves (Verified Directly from Disk)

| Scaling Family | Points (`N`) | Speedup Range | `pre` Slope(s) | `new` Slope(s) | Assessment |
|---|---|---|---|---|---|
| LMM Steps (`20` fwds) | `8 → 16 → 32` | `2.86× / 2.91× / 2.98×` | `1.00, 0.99` | **`0.98, 0.96`** | Clean `O(M)` |
| Rough Heston Steps | `50 → 100 → 200 → 252` | `2.14× → 3.02× → 3.44× → 4.38×` | `1.80, 1.92, 1.96` | **`1.31, 1.73, 0.92`** | Growing L1/SIMD win (`4.38×` at `252`, up from `3.97×`) |
| Volterra Steps | `64 → 128 → 256` | `2.08× → 2.15× → 2.57×` | `1.86, 2.03` | **`1.81, 1.77`** | Reversed-lag SIMD + stack scratch win |
| Cholesky fBM | `64 → 128` | `2.55× → 2.90×` | `2.05` | **`1.86`** | Row-major contiguous dot product win |
| LSQ Observations (`k=3`) | `100 → 500 → 2000` | `2.79× / 3.34× / 3.12×` | `0.77, 0.87` | **`0.66, 0.92`** | Further improved by Iter 2 branchless `max_abs_or_nonfinite` |
| LSMC Estimators | `1000 → 2500 → 5000` | `1.63× / 1.64× / 1.71×` | `1.02, 1.06` | **`1.01, 1.00`** | Textbook `O(P)`, accelerated from Iter 1's `1.54×–1.59×` |
| MultiGBM Assets | `2 → 5 → 10` | `1.18× / 1.12× / 1.18×` | `0.87, 0.92` | **`0.92, 0.85`** | Zero overhead from `ExactMultiGbm` process-ID guard |
| Heston Paths | `1000 → 4000 → 8000` | `1.14× / 1.15× / 1.14×` | `1.00, 1.00` | **`1.00, 1.02`** | Exact `O(P)` |
| European Paths | `2500 → 10000 → 40000` | `1.20× / 1.18× / 1.17×` | `0.99, 1.00` | **`1.01, 1.00`** | Exact `O(P)` |
| European Steps | `52 → 126 → 252` | `1.17× / 1.16× / 1.10×` | `0.97, 0.94` | **`0.99, 1.01`** | Clean `O(M)` |
| ExactGbm Steps | `52 → 126 → 252 → 504` | `1.01× / 1.00× / 1.00× / 1.01×` | `0.96, 1.00, 1.01` | **`0.98, 1.00, 0.99`** | Untouched control kernel, dead flat |

### 3.3 Iter 2 Branchless `max_abs_or_nonfinite` LSQ/LSMC Win (`8 / 8` Accelerated Beyond Iter 1)

| Benchmark ID | `pre-opt` | Iter 1 `new` | Iter 2 `new` | Iter 2 vs Iter 1 | Iter 2 vs `pre-opt` |
|---|---:|---:|---:|---:|---:|
| `lsq_regression/observations/500` | 23.84 µs | 7.45 µs | **7.04 µs** | **`-5.57%`** | **`3.39×` (`-70.50%`)** |
| `scaling_lsq_observations/100` | 6.73 µs | 2.53 µs | **2.41 µs** | **`-4.73%`** | **`2.79×` (`-64.18%`)** |
| `scaling_lsq_observations/500` | 23.41 µs | 7.44 µs | **7.02 µs** | **`-5.70%`** | **`3.34×` (`-70.02%`)** |
| `scaling_lsq_observations/2000` | 78.09 µs | 27.89 µs | **25.00 µs** | **`-10.38%`** | **`3.12×` (`-67.99%`)** |
| `lsmc_pricer/estimators/5000_physical_paths_10000` | 10.52 ms | 6.74 ms | **6.27 ms** | **`-6.94%`** | **`1.68×` (`-40.37%`)** |
| `scaling_lsmc_estimators/1000_...` | 2.07 ms | 1.34 ms | **1.26 ms** | **`-5.65%`** | **`1.63×` (`-38.77%`)** |
| `scaling_lsmc_estimators/2500_...` | 5.25 ms | 3.39 ms | **3.19 ms** | **`-5.87%`** | **`1.64×` (`-39.18%`)** |
| `scaling_lsmc_estimators/5000_...` | 10.91 ms | 6.86 ms | **6.38 ms** | **`-7.04%`** | **`1.71×` (`-41.53%`)** |

### 3.4 Rayon Parallel Scaling Efficiency (2 vCPUs)

| Workload | `pre-opt` Serial / Parallel | `pre` Speedup (`Eff.`) | Iter 2 `new` Serial / Parallel | Iter 2 Speedup (`Eff.`) |
|---|---|---|---|---|
| **GBM 40k** | `154.21 ms / 76.14 ms` | `2.025×` (`101.3%`) | `127.12 ms / 65.06 ms` | **`1.954×` (`97.7%`)** |
| **Heston 20k** | `264.05 ms / 135.72 ms` | `1.946×` (`97.3%`) | `238.47 ms / 120.36 ms` | **`1.981×` (`99.1%`)** |

---

## 4. Skeptical Regression & `range_accrual_252` Forensic Audit

Scanned all 75 cases for `delta_med > -2.5%` or `change/estimates.json` 95% CI upper bound `> 0%`, plus explicit deep audit of `mc_payoffs/range_accrual_252`. Only **6** cases triggered:

| Case | `pre` Med / Mean | `new` Med / Mean | Criterion `change/med` [95% CI] | Criterion `change/mean` [95% CI] | Exact Perm `p(mean)` / MWU `p` | Verdict |
|---|---|---|---|---|---|---|
| `scaling_exact_gbm_steps/52` | `803.25 / 813.64 ns` | `795.22 / 803.57 ns` | `-1.00% [-2.79%, +1.68%]` | `-1.24% [-5.00%, +2.11%]` | `0.6207` / `0.6305` | Flat/faster control |
| `scaling_exact_gbm_steps/126` | `1.89 / 1.89 µs` | `1.89 / 1.89 µs` | `+0.48% [-0.49%, +0.99%]` | `+0.01% [-0.75%, +0.69%]` | `0.9804` / `0.5288` | **Dead flat** (Iter 1 LTO alignment quirk gone) |
| `scaling_exact_gbm_steps/252` | `3.77 / 3.78 µs` | `3.79 / 3.78 µs` | `+0.49% [-0.86%, +1.23%]` | `-0.18% [-1.34%, +0.77%]` | `0.7587` / `0.5787` | **Dead flat** (`mean` `-0.18%`) |
| `scaling_exact_gbm_steps/504` | `7.59 / 7.63 µs` | `7.54 / 7.67 µs` | `-0.65% [-2.11%, +2.22%]` | `+0.52% [-1.33%, +3.26%]` | `0.7654` / `0.3527` | Flat/faster control |
| `mc_simulate_paths/gbm_5000x100` | `21.04 / 21.93 ms` | `21.22 / 21.85 ms` | `+0.84% [-4.75%, +4.77%]` | **`-0.37% [-7.31%, +5.27%]`** | `0.9091` / `0.6305` | **Pure noise** (`mean` `-0.37%`, heavy overlap) |
| `mc_payoffs/range_accrual_252` | `37.83 / 38.12 ms` | `37.67 / 37.94 ms` | `-0.41% [-2.58%, +0.84%]` | **`-0.46% [-2.83%, +2.87%]`** | `0.8354` / `0.1903` | **No regression** (transient VM jitter — proven below) |

### Deep Forensic Analysis of `mc_payoffs/range_accrual_252` (`-0.41%` vs Iter 1 `-8.66%`)
Because `range_accrual_252` shifted `+9.04%` from Iter 1 (`34.55 ms` `[34.33, 34.82]`) to Iter 2 (`37.67 ms` `[36.94, 38.13]`), we investigated **both** compiled machine code (`objdump -dC` on `target/release/deps/mc_extended-6a751c111f58ca51`) and the chronological `mc_extended` capture timeline:

1. **Disassembly Proof — Zero Codegen Regression from `ExactGbm::prepared_process_id`**:
   - `<McEngine>::run_chunk<PhiloxRng, GbmProcess, ExactGbm, RangeAccrualPayoff>` (`0x26e910`) has the exact same stack frame size (`sub $0x588, %rsp`) as `European::run_chunk` (`0x223290`).
   - `ExactGbm::step_at` is **100% inlined** into the hot step loop (`0x270250..0x2702d6`), and `RangeAccrualPayoff::on_event` is **100% inlined** (`0x270426..0x2704b8`).
   - The new `self.prepared_process_id == Some(process.instance_id())` guard compiles to just **4 L1-hot, 100%-predicted integer instructions** (`cmpl $1, (%rcx); mov 0x30(%rsp), %rax; mov (%rax), %rax; cmp %rax, 0x8(%rcx)`), completely off the floating-point critical path feeding `call exp@GLIBC_2.29`.
   - Direct cross-check on much heavier `ExactGbm::step_at` workloads proves zero systematic cost: `european_pricer/paths/10000` (`2,520,000` `step_at` calls — **5×** more than `range_accrual_252`'s `504,000`) got **`-1.27%` FASTER** (`154.31 ms → 152.35 ms`), and `mc_parallel_scaling/gbm_40000_serial` (`2,080,000` calls — **4.1×** more) got **`-0.55%` FASTER** (`127.82 ms → 127.12 ms`).
2. **Chronological Timeline Proof — Transient 43-Second VM Host-Jitter Burst (`07:24:06Z..07:24:49Z`)**:
   - Inspecting all 24 `mc_extended` benchmarks in exact execution order reveals a localized host-contention / noisy-neighbor burst starting at `07:24:06Z` that simultaneously hit **completely unmodified** Iter 2 workloads by up to `+9%` with severe right-tail spikes and widened CIs:
     - `07:24:06.916Z` `mc_payoffs/range_accrual_252`: `+9.04%` vs Iter 1, raw samples `[35.93, 42.98, 38.19, 37.64, 37.80, 37.34, 37.71, 37.17, 38.13, 36.54] ms` (`max/min = 1.196`, sample #2 spiked to `42.98 ms`; still `-0.41%` vs `pre-opt`).
     - `07:24:12.548Z` `mc_processes/cheyette_rough` (**0 lines modified in Iter 2**): `+5.92%` vs Iter 1, `ciw = 11.36%`, bimodal samples `[10.86, 12.26, 10.60, 9.88, 9.84, 10.12, 10.87, 9.84, 9.72, 11.18] ms`.
     - `07:24:17.189Z` `mc_processes/schwartz_smith` (**0 lines modified in Iter 2**): **`+9.02%`** vs Iter 1 (virtually identical percentage to `range_accrual_252`!), `ciw = 9.43%`, `max/min = 1.535` (sample #1 spiked to `49.80 ms` vs `32.44 ms` min).
     - `07:24:39.502Z` `mc_greeks/finite_diff_gamma_crn`: `+7.49%` vs Iter 1, `ciw = 10.33%`, bimodal `[27.22, 24.72, 24.44, 24.42, 24.55, 24.51, 25.74, 27.20, 27.12, 26.31] ms`.
     - `07:24:49.951Z` `mc_simulate_paths/path_capture_500_of_5000`: `ciw = 10.10%`.
   - **Conclusion**: No code defect or performance regression exists in `range_accrual_252` or `ExactGbm::step_at`. (M5's final full-suite Criterion run will recapture `mc_extended` under fresh quiet conditions.)

---

## 5. Closure Verification of Iter 1 Challenger 2 Blocker (`ExactMultiGbm` & `ExactGbm` Process-Identity Guard)

Directly inspected `process/gbm.rs`, `traits.rs`, `discretization/exact.rs`, repo-wide `git grep ProportionalDiffusion`, and `objdump` of `ExactMultiGbm::step_at` in `mc_scaling`:

1. **Shared Cross-Type Monotonic Identity (`process/gbm.rs:138, 290-325, 381-386, 400-433, 514-519`)**:
   - Single `static NEXT_GBM_PROCESS_ID: AtomicU64 = AtomicU64::new(1);` shared by both `GbmProcess` and `MultiGbmProcess`, making cross-type 1D ID collisions impossible.
   - All fields of `GbmProcess` and `MultiGbmProcess` are private, neither has any `&mut self` mutator or `Deserialize` derive, `GbmProcess::with_drift_schedule(mut self, ...)` refreshes `self.id`, and `DriftSchedule` has zero interior mutability. Sharing `id` on `Clone` is therefore strictly sound.
2. **Backward-Compatible Trait Default (`traits.rs:656-666`)**:
   - `ProportionalDiffusion::cache_instance_id(&self) -> Option<u64> { None }` is strictly backward-compatible, documented, Rust-only (`git grep ProportionalDiffusion` confirms only `GbmProcess` and `MultiGbmProcess` implement it in production), and protects any external/custom `ProportionalDiffusion` implementation by never caching when `None`.
3. **Cache Invalidation & Zero-Overhead Fast Path (`discretization/exact.rs:30-101, 147-166, 261-363`)**:
   - `ExactMultiGbm::prepare` resets `self.prepared = None;` on line 1 before checking `process.cache_instance_id()`, `dim == 0`, `num_steps == 0`, `diffusion` error, or non-finite values — preventing any stale cache survival on failed/empty re-prepare.
   - Both `ExactMultiGbm::step_at` and `ExactMultiGbm::work_size` check `process.cache_instance_id() == Some(prep.process_id)`. Disassembly of `<ExactMultiGbm as Discretization<MultiGbmProcess>>::step_at` (`0x1fcc10` in `mc_scaling`) confirms just 2 instructions (`mov 0x30(%rcx), %r8; cmp 0x48(%rsi), %r8`) + predicted `jne`, and `scaling_multi_gbm_assets/{2,10}` actually sped up `-2.07%` and `-1.45%` vs Iter 1.
   - `ExactGbm` is symmetrically hardened with `prepared_process_id: Option<u64>` (cleared on empty grid, guarded in `step_at`, `ExactGbm::step` untouched).
4. **Unit Test Coverage (`discretization/exact.rs:598-641, 783-915`)**:
   - `exact_gbm_process_swap_reschedule_and_empty_grid_invalidate_cache`: covers swapped `GbmProcess`, cloned + `with_drift_schedule`, `to_bits()` parity vs direct `step`, and empty-grid cache clear.
   - `test_exact_multi_gbm_process_swap_cross_type_and_empty_grid_invalidate_cache`: covers same-`dim` `MultiGbmProcess` swap + `work_size == 15`, cross-type 1D `MultiGbmProcess → GbmProcess` swap + `work_size == 5`, custom `ProportionalDiffusion` with default `None` (`prepared.is_none()`, `work_size == 5`), and empty-grid cache clear (`prepared.is_none()`, `work_size == 15`), all verified bit-for-bit (`to_bits()`).

**Blocker Status**: **100% CLOSED.**

---

## 6. Unchallenged Areas & Cleanliness Confirmation

- **Unchallenged Areas**:
  - Live Criterion benchmark re-execution was intentionally skipped per hard rule (no concurrent timed benchmarks while peer verifiers are active); all timing verification was performed non-destructively from disk Criterion JSONs + raw `sample.json` statistical tests + read-only `objdump` disassembly.
  - Full Rust unit/integration test execution (`rust-test-crate`, `--slow`) and numerical/edge-case fuzzing for Blockers 1, 3, and 4 (`LsmcEngine` `k == 0`, `QeHeston` endpoint bits, `lsq.rs` `max_abs_or_nonfinite` bit-edge cases) are owned by Challenger 1 and Reviewers 1–2.
- **Cleanliness & Read-Only Verification**:
  - Zero repository files modified by Challenger 2 (`git status` / `git diff` completely unchanged: `53` modified files strictly under `finstack-quant/models/src/monte_carlo/**` `+5,174 / -1,176` + untouched M0 bench files).
  - All temporary probe directories created by Challenger 2 via `mktemp -d -- "${TMPDIR:-/tmp}/teamwork_probe.XXXXXX"` (`chmod 700`) were automatically removed on exit via `trap 'rm -rf "$PROBE_DIR"' EXIT`.
