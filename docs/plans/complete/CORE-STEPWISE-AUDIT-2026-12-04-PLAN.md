# Core stepwise quant audit remediation & `statrs` production removal plan

**Audit date:** 2026-12-04
**Re-baselined:** 2026-12-09 (against `HEAD` `b00cc182fa`)
**Status:** 1 of 9 slices landed (**Slice 9** in PR #197, `fa32e0fb6a`); **8 slices remaining** (Slices 1–8).
**Scope:** All eight findings (2 Blocker, 6 High) from the 2026-12-04 `finstack-quant/core` and bindings stepwise quant audit, plus full removal of `statrs` from production dependencies across `finstack-quant-core` and `finstack-quant-models` (and host verification across `finstack-quant-py` and `finstack-quant-wasm`).

## Summary and slice map

Slices 1–5 form the `statrs` removal and special-functions/distributions track (resolving Blocker Step 4a and High Steps 4b–4c while eliminating all six production `statrs` call sites across the workspace). Slices 6–8 are independent and can execute in parallel with Slices 1–5. Slice 9 already landed in PR #197 (`fa32e0fb6a`) and is retained below for audit traceability.

| Slice | Resolves | Severity / Scope | Depends on | Status (`b00cc182fa`) |
|---|---|---|---|---|
| 1 | Step 4a — `erf`, `norm_cdf`, `norm_cdf_with_params`, `log_norm_cdf` discontinuities; `ln_gamma` → `libm` | Blocker + `statrs` removal (1/5) | — | Open |
| 2 | Owned checked `erf_inv`, `erfc_inv`, and `standard_normal_inv_cdf` off `statrs` | `statrs` removal (2/5) | Slice 1 | Open |
| 3 | Step 4b — high-`df` `student_t_cdf` / `student_t_inv_cdf` & `OnlineStats::get_ci_half_width`; shared checked `beta_quantile` for `BetaRecovery::quantile` off `statrs` | High + `statrs` removal (3/5) | Slices 1, 2 | Open |
| 4 | Step 4c — `poisson_inverse_cdf` cancellation & unbounded CPU hang (`statrs` → shared Stirling incomplete gamma) | High + `statrs` removal (4/5) | Slices 1, 2 | Partially narrowed (PR #197) / Open |
| 5 | Drop `statrs` from production manifests (`core`, `models`), clean test oracles and docs | `statrs` removal (5/5) | Slices 1–4 | Open |
| 6 | Step 3a & Step 3b — `HazardCurve::bump_in_place` conditioned-curve coordinates, expired-knot mutation/rejection, and flat/sparse key-rate handling | Blocker + High | — | Open |
| 7 | Step 1 — `Schedule` fixing dates from unadjusted period starts (weekend lag-0 fixings, 1-bd late `ModifiedFollowing`/`Preceding`) | High | — | Open |
| 8 | Step 2 — `cashflow::npv` and `f64_to_decimal` non-monotonic `ConversionOverflow` cliff below `~4.19e-13` | High | — | Open |
| 9 | Step 5 — `ols` scaling before centering (slope/RSE precision loss and false rank-deficiency rejection) | High | — | **Landed** (`fa32e0fb6a`, PR #197) |

## Decisions needed before starting

Three open slices touch behavior currently codified in accepted decision records, and Slice 5 has a test-oracle choice; confirm preferred options before coding those slices:

1. **Slice 6 (Step 3b — `HazardCurve` triangular key-rate model):** Amend [CORE-MARKET-05 #4](../../decisions/financial/core-market/hazard-quotes-and-risk.md#L97-L105) to apply additive shocks via a continuous `PiecewiseLinearAdjustment` intensity overlay (recommended — fixes Steps 3a and 3b uniformly with `DiscountCurve`/`ForwardCurve`/`ParametricCurve` and supports key-rate ladders on `HazardCurve::flat`), **or** retain piecewise-constant parameter bumping and fail closed whenever a `TriangularKeyRate` target bucket does not match an exact live knot (matching `InflationCurve`/`PriceCurve`).
2. **Slice 7 (Step 1 — `Schedule` fixing dates):** Amend [CORE-CONVENTIONS-008 #10](../../decisions/financial/core-conventions/008-schedule-generation.md#L139-L146) to adjust `window[0]` with the schedule's business-day convention and calendar before subtracting `fixing_lag` (and require a calendar whenever `fixing_lag_business_days.is_some()`), **or** introduce an explicit reset business-day convention field separate from payment convention.
3. **Slice 8 (Step 2 — `cashflow::npv` / binary64 model-factor admission):** Amend [CORE-CONVENTIONS-012](../../decisions/financial/core-conventions/012-money-decimal-precision.md) #4/#7 and [CORE-CONVENTIONS-016](../../decisions/financial/core-conventions/016-discounting.md) #6 so `Money::checked_mul_f64` (or `cashflow::npv` specifically) multiplies `(amount.mantissa(), amount.scale())` by `shortest_parts(df)` in `BigInt` with a single half-even round at the greatest fitting scale in `0..=28` (rejecting overflow and nonzero product underflow `< 0.5e-28`), **or** add a checked nonzero-preserving scale-28 factor adapter used by `cashflow::npv` only while leaving `Money::new(f64)` strict.
4. **Slice 5 (Test-only `statrs` references):** Replace the four `#[cfg(test)]` oracle call sites in `core` with independently verified high-precision golden tables and remove `statrs` from `Cargo.lock` completely (recommended), **or** keep `statrs` in `finstack-quant/core/Cargo.toml` `[dev-dependencies]` only.

## Verification for every slice

1. Add failing regression tests encoding each slice's counterexample or independent high-precision oracle before implementing.
2. Keep all financial and numerical computation in Rust; update affected doc comments, Python `.pyi` stubs, WASM JSDoc, parity ledger, and schemas when signatures or documented contracts change (`mise run gen-write`).
3. During iteration run scoped checks: `mise run rust-lint-crate -- <package>`, `mise run rust-test-crate -- <package>` (or `rust-test-filter`), `mise run python-build` + `mise run python-test-file -- <file>`, and `mise run wasm-test` when host-observable behavior changes. Run `mise run slice-gate` before each commit.
4. After the final slice lands, run `mise run all` and `mise run all-audit` once across the workspace.

---

## 1. Replace `erf`, `norm_cdf_unchecked`, and `ln_gamma` with `libm`

**Depends on** no earlier slice. **Resolves** `[Blocker] Step 4a` and `statrs` production removal (1/5).

- Promote `libm = "0.2.16"` (already in `Cargo.lock` and declared individually in `features`, `models`, and `portfolio`) to `[workspace.dependencies]` in [Cargo.toml](../../../Cargo.toml#L80-L93) and add `libm = { workspace = true }` to [finstack-quant/core/Cargo.toml](../../../finstack-quant/core/Cargo.toml#L13-L40).
- In [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs):
  - `erf(x)` ([L56](../../../finstack-quant/core/src/math/special_functions/normal.rs#L56)) delegates to `libm::erf(x)` (retaining NaN rejection and `±∞ -> ±1.0`).
  - `ln_gamma(x)` ([L85-L87](../../../finstack-quant/core/src/math/special_functions/normal.rs#L85-L87)) delegates to `libm::lgamma(x)` (retaining exact `0.0` at `1.0` and `2.0`, positive recurrence `libm::lgamma(1.0 + x) - x.ln()` on `(0, 0.5)`, and finite-range checks).
  - `norm_cdf_unchecked(x)` ([L163-L164](../../../finstack-quant/core/src/math/special_functions/normal.rs#L163-L164)) computes `0.5 * libm::erfc(-x * std::f64::consts::FRAC_1_SQRT_2)`. (Note: `static STANDARD_NORMAL` was already removed in `78616dd138`.)
- Audit downstream tests and comments that previously tolerated `statrs` `erfc` drift:
  - [finstack-quant/models/tests/vol_models_quantlib_tests.rs](../../../finstack-quant/models/tests/vol_models_quantlib_tests.rs#L37)
  - [finstack-quant/models/tests/golden/README.md](../../../finstack-quant/models/tests/golden/README.md#L50)
  - [finstack-quant/models/tests/golden/data/gen_vol_golden.py](../../../finstack-quant/models/tests/golden/data/gen_vol_golden.py#L69)
  - [finstack-quant/calibration/src/lmm.rs](../../../finstack-quant/calibration/src/lmm.rs#L628)
- **Rust** — [finstack-quant/core/Cargo.toml](../../../finstack-quant/core/Cargo.toml) · [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs)
- **Python** — [finstack-quant-py/src/bindings/core/math/special_functions.rs](../../../finstack-quant-py/src/bindings/core/math/special_functions.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/math.rs](../../../finstack-quant-wasm/src/api/core/math.rs)

**Acceptance.** Assert strict monotonicity `norm_cdf(x1) <= norm_cdf(x2)` across adjacent doubles at `±1/√2` and all 26 former `statrs` knot boundaries; assert central finite-difference Black-Scholes Gamma across `d1 = 1/√2` (`S = 100, r = 0.05, q = 0, σ = 0.20, T = 1.0, K = 93.106950`, true Gamma `0.0155348280`) at `h = 1e-4` agrees within `1e-3` relative (previously `+1,590%`); assert `log_norm_cdf` jump across `-10.0` is `< 1e-14`; assert `ln_gamma` matches high-precision references across `[1e-10, 1e300]`. Verify Rust, Python, and WASM agreement.

---

## 2. Owned checked `erf_inv`, `erfc_inv`, and `standard_normal_inv_cdf`

**Depends on** Slice 1. **Resolves** `statrs` production removal (2/5) and unblocks [MODELS-REMEDIATION-PLAN.md](../partial/MODELS-REMEDIATION-PLAN.md) Slice 1b #8 (`convert_atm_volatility` in [convert.rs](../../../finstack-quant/models/src/volatility/convert.rs#L110-L234), `MODELS-ANALYTIC-22 d13–15`) without `statrs`.

- Implement checked `erf_inv(y)` (`y ∈ [-1, 1]`) and `erfc_inv(p)` (`p ∈ [0, 2]`) in [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs) using a rational minimax approximation (Wichura AS 241 / Giles) followed by one Halley refinement step against `libm::erf` / `libm::erfc` (`<= 2 ULP` across the full representable domain, including far tails down to `f64::MIN_POSITIVE`).
- Rewrite `standard_normal_inv_cdf(p)` ([normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs#L455-L477)) via `-SQRT_2 * erfc_inv(2.0 * p)` for `p <= 0.5` and `SQRT_2 * erfc_inv(2.0 * (1.0 - p))` (or `erf_inv(2.0 * p - 1.0)` near `0.5`), preserving exact endpoints (`0.0 -> -∞`, `1.0 -> +∞`, `0.5 -> 0.0`), `Error::Validation` outside `[0, 1]` or NaN, and `Error::Internal` on unrepresentable interiors.
- Export checked Rust `erf_inv` and `erfc_inv` from [finstack-quant/core/src/math/special_functions/mod.rs](../../../finstack-quant/core/src/math/special_functions/mod.rs) (Rust-only unless host exposure is requested) for `models/src/volatility/convert.rs`.
- Remove all remaining `statrs` imports (`use statrs::distribution::Normal;` and `ContinuousCDF`) from [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs#L3).
- **Rust** — [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs) · [finstack-quant/core/src/math/special_functions/mod.rs](../../../finstack-quant/core/src/math/special_functions/mod.rs)
- **Python** — [finstack-quant-py/src/bindings/core/math/special_functions.rs](../../../finstack-quant-py/src/bindings/core/math/special_functions.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/math.rs](../../../finstack-quant-wasm/src/api/core/math.rs)

**Acceptance.** Assert `<= 2 ULP` quantile accuracy and `< 2e-15` CDF–quantile round-trip error across central (`[1e-6, 1 - 1e-6]`), near-median (`0.5 ± 1e-12`), and far-tail (`p = 1e-300`, `p = 1 - f64::EPSILON / 2.0`) grids against 50-digit references. Verify exact boundary handling and parity across Rust, Python (`standard_normal_inv_cdf`), and WASM (`standardNormalInvCdf`).

---

## 3. High-`df` `student_t_cdf` / `student_t_inv_cdf` and checked Rust `beta_quantile` (`BetaRecovery::quantile` off `statrs`)

**Depends on** Slices 1 and 2. **Resolves** `[High] Step 4b`, `statrs` production removal (3/5), and the [CORE-NUMERICS-12 accepted beta-quantile amendment](../../decisions/financial/core-numerics/distribution-functions.md#accepted-amendment-checked-rust-beta-quantile) (`CREDIT-06`).

- Extract the bounded modified-Lentz incomplete-beta continued fraction and AS 64/AS 109 inverse-beta kernel from [finstack-quant/core/src/math/special_functions/student_t.rs](../../../finstack-quant/core/src/math/special_functions/student_t.rs#L227-L404) into a shared internal beta module supporting arbitrary finite positive `(alpha, beta)`:
  - Compute `ln_beta(alpha, beta)` stably using `libm::lgamma` and Stirling asymptotics for large shapes so `a + b` avoids naive cancellation.
  - Widen the `.clamp(0.0001, 0.9999)` initial seed clamp in `inverse_beta` ([student_t.rs](../../../finstack-quant/core/src/math/special_functions/student_t.rs#L338)) to `(f64::MIN_POSITIVE, 1.0 - f64::EPSILON)`.
  - Expose one checked Rust entry point `beta_quantile(p, alpha, beta) -> Result<f64>` in [finstack-quant/core/src/math/special_functions/mod.rs](../../../finstack-quant/core/src/math/special_functions/mod.rs) (Rust-only per the amendment; no new Python/WASM beta API) enforcing exact `0.0 -> 0.0`, `1.0 -> 1.0`, strict interior `0.0 < x < 1.0`, and `<= 1e-8` absolute log-tail residual against `ln(p)` (lower) or `ln1p(-p)` (upper).
- In [finstack-quant/core/src/math/special_functions/student_t.rs](../../../finstack-quant/core/src/math/special_functions/student_t.rs#L78-L188), for large `df` (e.g., `df >= 1e5`), switch `student_t_inv_cdf` and `student_t_cdf` to the Hill (1970, ACM Alg. 395/396) / Cornish-Fisher `1/df` asymptotic expansion around Slice 1's `norm_cdf` and Slice 2's `standard_normal_inv_cdf`, achieving `< 1e-15` accuracy up to `f64::MAX` and eliminating both the `df >= 1.4e7` Newton overflow and the `|x| > √3, df >= 2.3e7` complement-loss cliff.
- Update `BetaRecovery::quantile` in [finstack-quant/models/src/credit/lgd/seniority.rs](../../../finstack-quant/models/src/credit/lgd/seniority.rs#L246-L260) to call `finstack_quant_core::math::special_functions::beta_quantile(p, self.alpha, self.beta_param)` and remove its `statrs::distribution::Beta` import.
- **Rust** — [finstack-quant/core/src/math/special_functions/student_t.rs](../../../finstack-quant/core/src/math/special_functions/student_t.rs) · [finstack-quant/core/src/math/special_functions/mod.rs](../../../finstack-quant/core/src/math/special_functions/mod.rs) · [finstack-quant/core/src/math/stats/online.rs](../../../finstack-quant/core/src/math/stats/online.rs#L529-L568) · [finstack-quant/models/src/credit/lgd/seniority.rs](../../../finstack-quant/models/src/credit/lgd/seniority.rs#L246-L260)
- **Python** — [finstack-quant-py/src/bindings/core/math/special_functions.rs](../../../finstack-quant-py/src/bindings/core/math/special_functions.rs) · [finstack-quant-py/src/bindings/models/credit/lgd.rs](../../../finstack-quant-py/src/bindings/models/credit/lgd.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/math.rs](../../../finstack-quant-wasm/src/api/core/math.rs) · [finstack-quant-wasm/src/api/models/credit/lgd.rs](../../../finstack-quant-wasm/src/api/models/credit/lgd.rs)

**Acceptance.** Assert `student_t_inv_cdf(0.025, df)` and `student_t_cdf(1.96, df)` succeed and agree with R `qt`/`pt` within `1e-12` across `df ∈ {1e5, 1.4e7, 1.5e7, 3e7, 1e12, 1e18}` (smooth transition across the `1e5` seam within `1e-14`); assert `OnlineStats::get_ci_half_width(0.05)` succeeds for `count = 20_000_000`. Assert `beta_quantile` exact endpoints, invalid-parameter rejection, and `<= 1e-8` log-tail residual across `(2, 2)`, `(0.5, 0.5)`, `(0.2, 5.0)`, `(5.0, 0.2)`, and `(500, 200)`. Verify `student_t_*` and `BetaRecovery.quantile` through Rust, Python, and WASM.

---

## 4. Replace `statrs::distribution::Poisson` in `poisson_inverse_cdf` with shared Stirling incomplete gamma

**Depends on** Slices 1 and 2. **Resolves** `[High] Step 4c`, `CORE-NUMERICS-17 d12–d15`, and `statrs` production removal (4/5).

> **HEAD status note (`b00cc182fa`):** PR #197 (`fa32e0fb6a`) narrowed one near-1 edge case in [poisson.rs](../../../finstack-quant/core/src/math/random/poisson.rs#L53-L96) by routing all `u > 0.5` (including `lambda < 30`) directly to the upper-tail search and adding exact `-(-lambda).exp_m1()` at `count == 0`. However, the `statrs::distribution::Poisson` backend, doubling-from-`1` bracket, `λ >= 1e12` cancellation, and `λ >= 2^53` unbounded hang all remain open. Separately, `78616dd138` refactored [chi_squared.rs](../../../finstack-quant/core/src/math/distributions/chi_squared.rs#L10-L116) to expose `pub const MAX_CHI_SQUARED_DF: f64 = 1e8` and pass `&ShapeCache` into `gamma_log_tail`.

- Extract the Stirling-stabilized, iteration-bounded regularized incomplete-gamma log-tail engine (`ShapeCache`, `gamma_log_tail`, `lower_gamma_series`, `upper_gamma_fraction`, `log_gamma_one_plus`, `log_gamma_prefactor`) from [finstack-quant/core/src/math/distributions/chi_squared.rs](../../../finstack-quant/core/src/math/distributions/chi_squared.rs#L84-L273) into a shared `pub(crate)` module (e.g., `core/src/math/distributions/incomplete_gamma.rs`). Keep `ShapeCache` for `chi_squared_quantile` (fixed `shape`, varying `x`) and provide a direct `gamma_log_tail(shape, x, log_x, lower)` entry point for `poisson_inverse_cdf` (fixed `x = lambda`, varying `shape = k + 1`).
- Rewrite the search in [finstack-quant/core/src/math/random/poisson.rs](../../../finstack-quant/core/src/math/random/poisson.rs#L68-L130) (retaining the exact `count == 0` branch `-(-lambda).exp_m1()` for upper-tail tiny `lambda` and the lower-half `< 30.0` sequential PMF recurrence) to evaluate exact log probabilities `ln P(N <= k) = gamma_log_tail(k + 1, lambda, ln(lambda), false)` and `ln P(N > k) = gamma_log_tail(k + 1, lambda, ln(lambda), true)` directly against `ln(u)` / `ln1p(-u)`.
- Replace doubling-from-`1` bracketing with a Wilson-Hilferty / Cornish-Fisher normal initial estimate `λ + z√λ + (z² - 1)/6` (using Slice 2's `standard_normal_inv_cdf`), expanding geometrically around the estimate when needed.
- Enforce an explicit validated upper domain cap on `lambda` (matching `chi_squared.rs`'s `MAX_CHI_SQUARED_DF = 1e8` interior bound) or switch to Temme's uniform asymptotic expansion above `1e8`, guaranteeing bounded work and eliminating the `λ >= 2^53` hang.
- Remove all `statrs` production imports from [finstack-quant/core/src/math/random/poisson.rs](../../../finstack-quant/core/src/math/random/poisson.rs#L6).
- **Rust** — [finstack-quant/core/src/math/distributions/chi_squared.rs](../../../finstack-quant/core/src/math/distributions/chi_squared.rs) · [finstack-quant/core/src/math/random/poisson.rs](../../../finstack-quant/core/src/math/random/poisson.rs)

**Acceptance.** Assert exact Poisson CDF bracketing `P(N <= k - 1) < u <= P(N <= k)` and strict monotonicity in `u` across `λ ∈ {5e-16, 0.04, 29.9, 30.0, 30.1, 100.0, 1e4, 1e6, 1e8}` including `u = 1 - f64::EPSILON / 2.0`. Assert `poisson_inverse_cdf(1e14, 0.02275)` and `poisson_inverse_cdf(1e16, 0.5)` terminate immediately with either a verified accurate asymptotic quantile or `Error::Validation`, never silently returning corrupted counts or hanging.

---

## 5. Drop `statrs` from production manifests, replace or quarantine test oracles, and clean up docs

**Depends on** Slices 1–4. **Resolves** `statrs` production removal (5/5).

- Remove `statrs = { version = "0.18", default-features = false }` from `[dependencies]` in both [finstack-quant/core/Cargo.toml](../../../finstack-quant/core/Cargo.toml#L29) and [finstack-quant/models/Cargo.toml](../../../finstack-quant/models/Cargo.toml#L20).
- Resolve the four `#[cfg(test)]` oracle call sites in `core` per Decision 4:
  - [finstack-quant/core/src/math/special_functions/tests.rs](../../../finstack-quant/core/src/math/special_functions/tests.rs#L91)
  - [finstack-quant/core/src/math/random/poisson.rs](../../../finstack-quant/core/src/math/random/poisson.rs#L134) (and [L183](../../../finstack-quant/core/src/math/random/poisson.rs#L183))
  - [finstack-quant/core/src/math/distributions/binomial.rs](../../../finstack-quant/core/src/math/distributions/binomial.rs#L258-L259) (and [L295](../../../finstack-quant/core/src/math/distributions/binomial.rs#L295))
  - [finstack-quant/core/src/math/distributions/tests.rs](../../../finstack-quant/core/src/math/distributions/tests.rs#L11) (and [L57, L93](../../../finstack-quant/core/src/math/distributions/tests.rs#L57-L93))
- Update module docs and stale comments that describe `statrs` as the runtime kernel:
  - [Cargo.toml](../../../Cargo.toml#L127)
  - [finstack-quant/core/src/math/special_functions/mod.rs](../../../finstack-quant/core/src/math/special_functions/mod.rs#L5)
  - [finstack-quant/core/src/math/special_functions/normal.rs](../../../finstack-quant/core/src/math/special_functions/normal.rs)
  - [finstack-quant/core/src/math/distributions/mod.rs](../../../finstack-quant/core/src/math/distributions/mod.rs#L21)
  - [finstack-quant/models/src/correlation/copula/gaussian.rs](../../../finstack-quant/models/src/correlation/copula/gaussian.rs#L37-L39)
  - [finstack-quant/valuations/tests/instruments/cds_option/test_implied_vol.rs](../../../finstack-quant/valuations/tests/instruments/cds_option/test_implied_vol.rs#L122)
  - [finstack-quant/valuations/tests/instruments/cds_tranche/expected_loss_tests.rs](../../../finstack-quant/valuations/tests/instruments/cds_tranche/expected_loss_tests.rs#L229)

**Acceptance.** `cargo tree -e normal -i statrs` reports zero packages across the workspace (and if Decision 4 picks golden replacement, `statrs` is completely absent from `Cargo.lock`). `mise run rust-doc` passes with zero stale references.

---

## 6. Fix `HazardCurve::bump_in_place` conditioned-curve coordinates and key-rate `TriangularKeyRate` handling

**Depends on** no earlier slice (governed by Decision 1). **Resolves** `[Blocker] Step 3a` and `[High] Step 3b`.

- **Step 3a (Blocker — conditioned curves):** In [finstack-quant/core/src/market_data/term_structures/hazard_curve/transform.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/transform.rs#L85-L117):
  - Evaluate `BumpType::weight` in live remaining-maturity coordinates `rem = source_t - src.offset` rather than unshifted `source_t` (matching [adjustment.rs](../../../finstack-quant/core/src/market_data/term_structures/common/adjustment.rs#L142-L170) and `with_tenor_hazard_rate_bumps_bp` at [transform.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/transform.rs#L247-L263)).
  - Leave expired knots (`source_t <= src.offset`) untouched (neither bumped nor rejected for `shifted < 0.0`), preserve `iter_source_knots` ([curve.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/curve.rs#L845-L854)) invariants, and handle the all-knots-expired tail case cleanly so downward shocks and key-rate shocks work on curves conditioned past their final knot.
- **Step 3b (High — flat/sparse key-rate grids):** Per Decision 1:
  - *Option A (recommended):* Add a `PiecewiseLinearAdjustment` intensity overlay `Δλ(t)` on `HazardCurve` (matching `DiscountCurve`/`ForwardCurve`/`ParametricCurve`), integrate `∫ (λ_base + Δλ) du` analytically in `integrate_segments` + `PiecewiseLinearAdjustment::integral`, validate `λ_base + Δλ >= 0` across every knot and adjustment breakpoint (left and right limits), persist the overlay in `RawHazardCurve`, and amend [CORE-MARKET-05 #4](../../decisions/financial/core-market/hazard-quotes-and-risk.md#L97-L105).
  - *Option B:* Retain strictly piecewise-constant parameter bumping and reject any `TriangularKeyRate` whose `target_bucket` does not match an exact live positive knot (matching [inflation.rs](../../../finstack-quant/core/src/market_data/term_structures/inflation.rs#L776-L792) and `PriceCurve::apply_bump`), updating `bumps.rs` and `hazard_curve/transform.rs` docs accordingly.
- **Rust** — [finstack-quant/core/src/market_data/term_structures/hazard_curve/transform.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/transform.rs) · [finstack-quant/core/src/market_data/term_structures/hazard_curve/curve.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/curve.rs) · [finstack-quant/core/src/market_data/term_structures/hazard_curve/wire.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/wire.rs) (if Option A)
- **Python** — [finstack-quant-py/src/bindings/core/market_data/curves/hazard.rs](../../../finstack-quant-py/src/bindings/core/market_data/curves/hazard.rs) · [finstack-quant-py/src/bindings/core/market_data/context.rs](../../../finstack-quant-py/src/bindings/core/market_data/context.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/market_hazard.rs](../../../finstack-quant-wasm/src/api/core/market_hazard.rs) · [finstack-quant-wasm/src/api/core/market_context.rs](../../../finstack-quant-wasm/src/api/core/market_context.rs)

**Acceptance.**
- Condition `[(1.0, 0.010), (3.0, 0.015), (5.0, 0.020), (7.0, 0.025), (10.0, 0.030)]` 2Y forward (`offset = 2.0`); apply `BumpSpec::triangular_key_rate_bp(3.0, 5.0, 7.0, 10.0)` and assert the live 5Y knot shifts `+10 bp` while the live 3Y knot is unchanged and expired `source_hazard_rate(1.0)` remains `0.010`.
- Condition `[(1.0, 0.0005), (5.0, 0.020)]` 1Y forward (`offset = 1.0`); apply `BumpSpec::parallel_bp(-10.0)` and assert success with live intensity `0.0190`.
- On `HazardCurve::flat(..., 0.02, 0.40, Act365F)` ([curve.rs](../../../finstack-quant/core/src/market_data/term_structures/hazard_curve/curve.rs#L260-L273)) with key-rate grid `[1Y, 3Y, 5Y, 10Y]`: under Option A assert 10Y survival risk distributes across all four buckets per triangular weights and sums to parallel; under Option B assert off-pillar `[3Y, 5Y, 10Y]` shocks return an explicit error rather than silent zero-support no-ops. Verify through `MarketContext::bump` in Rust, Python, and WASM (plus `mise run gen-write` if wire state changes under Option A).

---

## 7. Adjust period start to contractual reset date before `Schedule` fixing lag

**Depends on** no earlier slice (governed by Decision 2). **Resolves** `[High] Step 1`.

- Amend [CORE-CONVENTIONS-008 #10](../../decisions/financial/core-conventions/008-schedule-generation.md#L139-L146) to align fixing-date derivation with ISDA 2006 §6.2(b) / ISDA 2021 §6.5 and QuantLib `IborCoupon::fixingDate`.
- In `build_payment_and_fixing_dates` ([finstack-quant/core/src/dates/schedule/builder.rs](../../../finstack-quant/core/src/dates/schedule/builder.rs#L436-L477), fixing branch at [L464-L474](../../../finstack-quant/core/src/dates/schedule/builder.rs#L464-L474)), adjust each period start `start` with `adjust(start, conv, cal)?` (or an explicit reset business-day convention if separated under Decision 2) before applying `-lag` business days; when `lag == 0`, return the adjusted business day rather than raw `start`.
- In [finstack-quant/core/src/dates/schedule/spec.rs](../../../finstack-quant/core/src/dates/schedule/spec.rs#L131-L144), require `calendar_id.is_some()` whenever `fixing_lag_business_days.is_some()` (unless `conv == Unadjusted` explicitly permits unadjusted lag-0 dates).
- Update docs and tests in `core/src/dates/schedule/`, `core/tests/dates/schedule.rs`, Python stubs, and WASM JSDoc.
- **Rust** — [finstack-quant/core/src/dates/schedule/builder.rs](../../../finstack-quant/core/src/dates/schedule/builder.rs#L436-L477) · [finstack-quant/core/src/dates/schedule/spec.rs](../../../finstack-quant/core/src/dates/schedule/spec.rs#L131-L144)
- **Python** — [finstack-quant-py/src/bindings/core/dates/schedule.rs](../../../finstack-quant-py/src/bindings/core/dates/schedule.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/schedule.rs](../../../finstack-quant-wasm/src/api/core/schedule.rs)

**Acceptance.**
- Quarterly `"gblo"` `ModifiedFollowing` schedule `2025-03-15` (Sat) to `2025-09-15` with `fixing_lag_business_days(0)` returns `[2025-03-17, 2025-06-16]` (never Sat/Sun).
- Semi-annual EOM `"target2"` `ModifiedFollowing` schedule starting `2025-05-31` (Sat) with `fixing_lag_business_days(2)` returns `2025-05-28` (not `2025-05-29`); Easter Sunday `2024-03-31` returns `2024-03-26` (not `2024-03-27`).
- Verify identical fixing dates across Rust, Python (`Schedule.fixing_dates`), and WASM (`Schedule.fixingDates`).

---

## 8. Remove non-monotonic `~4.19e-13` `ConversionOverflow` cliff in `cashflow::npv` and binary64 model-factor scaling

**Depends on** no earlier slice (governed by Decision 3). **Resolves** `[High] Step 2`.

- Amend [CORE-CONVENTIONS-012](../../decisions/financial/core-conventions/012-money-decimal-precision.md) #4/#7 and [CORE-CONVENTIONS-016](../../decisions/financial/core-conventions/016-discounting.md) #6 to close the `scale > 28` gap for multi-digit `f64` model factors below `1e-12`.
- In [finstack-quant/core/src/decimal.rs](../../../finstack-quant/core/src/decimal.rs#L264-L288) (`f64_to_decimal` / `shortest_parts` at [L403-L450](../../../finstack-quant/core/src/decimal.rs#L403-L450)), [finstack-quant/core/src/money/rounding.rs](../../../finstack-quant/core/src/money/rounding.rs#L155-L157) (`repr_mul_f64`), and [finstack-quant/core/src/cashflow/discounting.rs](../../../finstack-quant/core/src/cashflow/discounting.rs#L237-L240) (`npv`):
  - *Option A (recommended):* Implement `repr_mul_f64` directly from `(amount.mantissa(), amount.scale())` and `shortest_parts(rhs)` in `BigInt` with a single half-even round at the greatest fitting scale in `0..=28` (mirroring `represent_sum` at [rounding.rs](../../../finstack-quant/core/src/money/rounding.rs#L84-L114)), rejecting overflow (`ConversionOverflow`) and nonzero product underflow `< 0.5e-28` (`DecimalUnderflow`) — eliminating both premature factor rejection and double rounding.
  - *Option B:* Add a checked nonzero-preserving scale-28 model-factor converter (`f64_to_decimal_nonzero_factor`, identical to `f64_to_decimal_model_value` at [decimal.rs](../../../finstack-quant/core/src/decimal.rs#L370-L399) except returning `DecimalUnderflow` if a nonzero input rounds to `0` at scale `28`) and invoke it from `cashflow::npv` ([discounting.rs](../../../finstack-quant/core/src/cashflow/discounting.rs#L239)).
- **Rust** — [finstack-quant/core/src/decimal.rs](../../../finstack-quant/core/src/decimal.rs) · [finstack-quant/core/src/money/rounding.rs](../../../finstack-quant/core/src/money/rounding.rs) · [finstack-quant/core/src/cashflow/discounting.rs](../../../finstack-quant/core/src/cashflow/discounting.rs)
- **Python** — [finstack-quant-py/src/bindings/core/money.rs](../../../finstack-quant-py/src/bindings/core/money.rs) · [finstack-quant-py/src/bindings/core/cashflow.rs](../../../finstack-quant-py/src/bindings/core/cashflow.rs)
- **WASM** — [finstack-quant-wasm/src/api/core/money.rs](../../../finstack-quant-wasm/src/api/core/money.rs) · [finstack-quant-wasm/src/api/core/cashflow.rs](../../../finstack-quant-wasm/src/api/core/cashflow.rs)

**Acceptance.** Assert monotone admissibility of `cashflow::npv` across `rT ∈ [0.0, 60.0]` in `0.5` increments (including `rT = 28.0, 28.5, 29.0, 29.5, 30.0`) with relative error vs `npv_amounts` `<= 1e-14`; assert `Money(25_000_000_000_000, VND)` discounted by `exp(-30.0)` succeeds at `~2.33940574221004375 VND`; assert genuinely underflowing nonzero products (`< 0.5e-28`) still fail with `DecimalUnderflow`. Verify `Money::checked_mul_f64` through Rust, Python, and WASM.

---

## 9. ~~Center columns before scaling in `ols`~~ — Landed (PR #197, `fa32e0fb6a`)

**Resolves** `[High] Step 5`. **Status:** Complete on `HEAD`; no remaining work.

- Landed in [finstack-quant/core/src/math/stats/ols.rs](../../../finstack-quant/core/src/math/stats/ols.rs#L58-L102) and [L176-L190](../../../finstack-quant/core/src/math/stats/ols.rs#L176-L190): `scaled_column` shifts one-sided columns by `origin = 0.0_f64.clamp(low, high)` before power-of-two scaling by `frexp_exp(spread)`, subtracts `mean_displacement`, reconstructs `intercept` via `neumaier_sum` over the split `scaled_origin` + `mean_displacement` offsets, and is covered by `centered_fit_preserves_small_differences_at_large_levels` ([ols.rs](../../../finstack-quant/core/src/math/stats/ols.rs#L226-L237)).

---

## Cross-plan coordination

- [MODELS-REMEDIATION-PLAN.md](../partial/MODELS-REMEDIATION-PLAN.md):
  - **Slice 0c (`CORE-NUMERICS-17 d12–d15`):** Poisson migration off `statrs` is owned by Slice 4 above (line 429 updated).
  - **Slice 1b #8 (`convert_atm_volatility`, `MODELS-ANALYTIC-22 d13–15`):** Consumes `core`'s owned checked `erf_inv` / `erfc_inv` from Slice 2 above rather than reintroducing `statrs` in `models` (line 877 updated).
