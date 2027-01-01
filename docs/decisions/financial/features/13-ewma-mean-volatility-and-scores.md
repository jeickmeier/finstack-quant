# FEATURES-013: Pandas-span EWMA mean, biased centered volatility and scores

**Decision status:** Accepted 2026-11-17. Amended 2026-12-27: the ceiling of the score is recorded, and `ewma_corr` is added.

**Implementation status:** [Production code](../../../../finstack-quant/core/src/math/stats/online.rs). The centered state retains low terms in span updates and scales covariance and dispersion separately. Only complete observations advance the applicable clock.

**Validation status:** [Controls](../../../../finstack-quant/features/tests/data/ewma_contract.json) cover first scores, paired gaps, finite-history weights and extreme spans. See [verification and limits](README.md#verification).

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See [scope and source ledger](README.md).

## Accepted decision

1. Require a finite span ≥ 1 and use α = 2 / (span + 1). Advance on finite observations only. The first finite observation initializes and emits the mean. Missing observations yield missing and leave the state unchanged.
2. Use centered, unannualized EWMA variance with recurrence v_new = (1−α) × (v_old + α × (x−m_old)²), with zero initial variance and the previous mean m_old. Return missing volatility and z-score until the second finite observation. Then emit volatility as the square root of variance and score against the updated mean and volatility. A mature state with genuinely zero dispersion gives zero volatility and zero score, including at span 1.
3. Use checked arithmetic for state and score. Preserve representable results at extreme scales and fail the call on numerical error under [FEATURES-002](02-parameters-missing-and-failure.md).
4. The mean and variance include the current observation, so the score cannot pass √((1 − α)/α) in size: 1.58 at span 6. Say so wherever the operation is documented, and point to `rolling_robust_zscore` ([record 006](06-rolling-aggregates.md)) for flagging a single bad print.
5. `ewma_corr` of a pairwise request keeps the mean and deviation of each side and the correlation between them. Only a row with both values advances it, and only such a row gets a result. With r = √(1−α), each side splits its new deviation into c = r·σ_old/σ_new and s = r·√α·(x − m_old)/σ_new, both zero while the side is constant, and ρ_new = c_x·c_y·ρ_old + s_x·s_y. Keeping ρ rather than a covariance keeps the units out of it: at scales of 1e200 or 1e−200 a covariance is not representable. Each side is held in units of a power of two that follows its size, and its mean to twice the working precision, so neither tiny values nor a high level change the result. A side that has been constant gives missing. The result equals pandas `ewm(span, adjust=False).corr` on the complete pairs.
6. `ewma_corr` gives its first result after `min_periods` pairs, by default the span rounded up. Two pairs always give 1 or −1. For two unrelated series at span 60 the average size of the result is 1.00 at pair 2, 0.36 at pair 10 and 0.14 at pair 60, against 0.10 in the long run. `ewma_vol` and `ewma_zscore` still start at the second observation.
7. The means are removed, which the RiskMetrics formula does not do. A RiskMetrics decay of 0.94 is span 32.3. The forecast of a correlation is `econ.dcc`.

For [1, missing, 3, 5] at span 3, the means are [1, missing, 2, 3.5] and the volatilities are [missing, missing, 1, √2.75].

## Historical audit

The following observations and evidence describe the earlier audit. The current implementation and validation status appear above.

**Earlier implementation assessment.** The centered recurrence and finite-observation clock are implemented. Initial score availability and checked extreme-scale arithmetic require reconciliation.

**Earlier validation.** Exact arithmetic checked a gapped recurrence. Rust fixtures were inspected. Extreme scales and native/WASM reproducibility still require qualification.

## Observed scope and actual selection

`EwmaMean`, `EwmaVol` and `EwmaZscore` share one state recurrence. Required finite `span>=1` gives `alpha=2/(span+1)`, `b=1-alpha`. Span counts finite observations; it is not RiskMetrics lambda or elapsed time. The documented input is a return series, but the numeric kernel accepts any finite scalar units. No annualization, warm-up count or unbiased-variance option is exposed.

## Ordered state computation

1. The first finite observation initializes mean m=x, standard deviation s=0, mature=false. Mean emits x; volatility emits None; z-score emits 0.
2. For each subsequent finite x, calculate the new mean as `m+alpha*(x-m)` when the difference is finite; otherwise use `b*m+alpha*x` to avoid an overflowing difference.
3. Update standard deviation using `libm::hypot(sqrt(b)*s, sqrt(b)*sqrt(alpha)*x - sqrt(b)*sqrt(alpha)*m)`. Algebraically this corresponds to centered biased variance `v_new=b*v_old+b*alpha*(x-m_old)^2`, while the implemented SD form avoids directly squaring large observations. Both terms use the *old* mean/state. Mark mature=true.
4. Reject nonfinite mean or standard-deviation state immediately. Project the updated state: mean is m_new; volatility is s_new when mature; z-score is `(x-m_new)/s_new` for positive s_new, otherwise 0. A nonfinite projected z-score is caught by final output validation.
5. Missing/nonfinite input emits None without updating or decaying state. Repeated equal finite observations mature volatility to 0. Span=1 gives alpha=1, mean=current and subsequent volatility=0.

The source identifies this as pandas `adjust=False`, `ignore_na=True`, biased centered variance. The claimed correspondence is documentary intent; it was not checked against a live external library. EWMA outputs include the current observation in the state, so z-score is not a forecast error relative to the preceding state.

## Rationale and alternatives

Documented reasons for `libm::hypot` are avoiding square overflow/underflow and reducing platform-dependent native/WASM rounding. A fixed routine alone does not establish broad bit identity; [reproducibility invariants](../../../../INVARIANTS.md#21-reproducibility-tiers) explicitly limit per-target and cross-target claims. Proposed alternatives include unbiased EW variance, zero-mean RiskMetrics variance or calendar-time weighting; they are not active variants.

## Evidence

- Owning [EWMA source](../../../../finstack-quant/features/src/timeseries.rs): `ewma_alpha`, `EwmaState::{first,update,vol,zscore}`, `ewma_scan`.
- Inspected [transform tests](../../../../finstack-quant/features/tests/features/transforms.rs): [1,3,5], span=3 gives means [1,2,3.5], SD [None,1,sqrt(2.75)], and same-state z-score identity, at 1e-12 tolerance.
- Inspected [audit regressions](../../../../finstack-quant/features/tests/features/audit_regressions.rs): missing rows, initial versus mature zero volatility, span=1 and scale sweeps. `ewma_vol_is_bit_identical_across_build_targets` pins one five-point vector to bits documented as captured from WASM; a single-target fixture assertion is not a two-target run or independent financial oracle.

No native/WASM comparison was executed.

See the [baseline review](README.md#baseline-review) and [Features register](../FOLLOW_UPS.md#features).
