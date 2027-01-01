# FEATURES-017: Centered unit-gross, rank and inverse-risk signal weights

**Decision status:** Accepted 2026-11-17.

**Implementation status:** [Production code](../../../../finstack-quant/features/src/multi.rs). Risk adjustment and centered normalization preserve relative scale before the unit-gross projection.

**Validation status:** [Controls](../../../../finstack-quant/features/tests/features/weight_contract.rs) cover close ratios, extreme risk units and flat signals. See [verification and limits](README.md#verification).

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See [scope and source ledger](README.md).

## Accepted decision

1. Demean eligible signals within each partition and divide each centered signal by their sum of absolute magnitudes. A varying partition targets net zero and gross one. A constant partition, including a singleton, gives zero weights. Preserve missing rows. Rank-derived weights first apply the accepted closed ranks. [Rank convention](15-cross-sectional-ranks-and-normal-scores.md).
2. For inverse-risk weights, divide each eligible signal by aligned positive volatility before demeaning. Zero, absent, or nonfinite volatility makes the row unavailable. Any finite negative volatility fails the call, including at a missing signal. The caller supplies a comparable volatility basis and horizon.
3. Check final net and gross targets with a rounding tolerance. Use a common scale for inverse-risk signals so representable final weights remain available when raw ratios would overflow. Two signals of f64::MAX with volatilities 0.5 and 0.25 have exact weights [−0.5, +0.5].

## Historical audit

The following observations and evidence describe the earlier audit. The current implementation and validation status appear above.

**Earlier implementation assessment.** The three weight compositions are implemented. Stable inverse-risk scaling and final allocation checks require reconciliation.

**Earlier validation.** An exact inverse-risk example checked a representable allocation despite overflowing raw ratios. Rust fixtures were inspected. Extreme ratios and net and gross checks remain pending.

## Observed scope and selection

`LongShortWeights` accepts no parameters. `rank_to_weights` explicitly chains closed cross-sectional ranks into this transform; `risk_scaled_weights` first divides by row-aligned positive volatility. Each exact time partition is normalized independently. These are signal-to-weight helpers, not portfolio optimizers: no holdings, covariance matrix, transaction costs, leverage budget or exposure constraints other than demeaning/gross normalization are inputs.

## Ordered computation

1. For each finite partition, compute scaled centered values `d_i=x_i/a - mean(x/a)` through the shared helper. Let `G=sum(abs(d_i))`, using plain addition.
2. Return `d_i/G` when G>0; otherwise return 0 for each finite row. Missing rows remain None. In exact arithmetic a nonconstant partition has net zero and gross one, with 0.5 positive and negative gross; output checks enforce finiteness, not explicit tolerance bounds on these identities.
3. `rank_to_weights` uses the lowest-tie closed rank from [FEATURES-015](15-cross-sectional-ranks-and-normal-scores.md), then the same centering/normalization. It is not a long-top-bucket/short-bottom-bucket allocation. Constant ranks produce zero weights.
4. `risk_scaled_weights` first validates all lengths and scans every finite volatility for negativity; any negative value fails, even if the paired signal is missing. A finite signal and finite vol>0 produce raw `signal/vol`. Zero, missing or nonfinite vol gives missing; negative infinity is excluded as nonfinite rather than treated as a finite negative volatility. Validate raw ratios for finiteness, then apply LongShortWeights.

Weights are signed dimensionless fractions relative to unit gross, not dollar amounts. Volatility must use common units/horizon for an economically meaningful comparison, but those are caller conventions, not checked metadata. Inverse-risk demeaning can change a signal's raw sign; the resulting weights are not simply proportional to signal/vol.

## Rationale and alternatives

Source documentation specifies the demeaning and gross denominator. Proposed rationale is a neutral research signal allocation. Long-only inverse-volatility weights, covariance risk parity, prior-weight neutrality or equal gross by rank bucket are different methods and are not selected. No fallback rescales overflowing raw risk ratios before division; they cause validation failure even if a theoretically normalized allocation could be representable.

## Evidence

- Owning [long-short kernel](../../../../finstack-quant/features/src/cross_sectional.rs) `long_short_weights`; [compositions](../../../../finstack-quant/features/src/multi.rs) `rank_to_weights`, `risk_scaled_weights`.
- Inspected [transform tests](../../../../finstack-quant/features/tests/features/transforms.rs): hand centered weights, flat-rank zeros and risk-scaled equal groups. Inspected [audit regressions](../../../../finstack-quant/features/tests/features/audit_regressions.rs): scale invariance and rejection of a finite negative volatility. Typical tolerances are 1e-12 absolute in transform tests and 1e-11*max(1,abs(expected)) in audit tests.

See the [baseline review](README.md#baseline-review) and [Features register](../FOLLOW_UPS.md#features).
