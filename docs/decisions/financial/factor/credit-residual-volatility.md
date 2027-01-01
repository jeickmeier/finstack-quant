# FACTOR-015: Issuer residual volatility source cascade

**Decision status:** Accepted 2026-11-17.

**Implementation status:** The source cascade records qualified history, explicit overrides and authorized peer substitutions separately, including measured zero.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Use a caller override first, including explicit zero, then the issuer's own qualified residual history in either `IssuerBeta` or `BucketOnly` mode. Preserve a measured zero from qualified history. Mark residuals mechanically erased by an issuer's own singleton factor as unavailable based on the peel structure. [Variance admission](credit-variance.md).
2. Search qualified peers from the deepest bucket up. Require an explicitly selected minimum of at least two eligible peers. Allow the global pool only when explicitly elected and apply the same minimum. Use the equal-weighted arithmetic mean of eligible historical annualized volatilities. Exclude caller overrides and previously assigned proxies from the pool. Two peers at 10 and 30 bp yield 20 bp annualized volatility and 400 bp² annualized variance.
3. Record the selected source and reason for its selection. For a proxy, identify the bucket or global pool and record the eligible peer count. Fail calibration with issuer and reason when all authorized sources are unavailable.

## Current implementation and evidence

The [peel](../../../../finstack-quant/factor/src/credit/calibration/peel_fit.rs)
identifies a unit loading on an issuer's own singleton factor. The
[volatility resolver](../../../../finstack-quant/factor/src/credit/calibration/statistics.rs)
respects a caller override first, including zero. It collects all qualified
own histories before selecting any peer source. Both issuer modes can
supply observations. Structurally erased histories, overrides and peer
estimates cannot enter the pool. A failed numerical calculation stops
calibration. An unavailable history requires a selected minimum of two or
more peers, first in the deepest eligible bucket and then globally only
with explicit permission.

The [five-peer case](../../../../finstack-quant/factor/tests/factor/credit_holdout.rs)
has annualized historical volatilities of 1.5, 6, 1.2, 0 and 6 bp. The
zero belongs to an identified multi-member fit. The sixth issuer loses
its residual mechanically to a singleton and receives 14.7 / 5 = 2.94 bp.
Its evidence records the global count of five and the singleton reason.
[Policy tests](../../../../finstack-quant/factor/tests/factor/credit_calibration.rs)
separate unit loading permission from residual substitution and check
parent selection, missing permission and insufficient peers.

In the [sovereign substitution study](sovereign-study.md#peer-concentration),
SK's 2019–20 annual volatility before singleton absorption was 42.82 bp.
The seven-member North mean was 15.91 bp and the thirteen-member global
mean was 38.70 bp. One contributor supplied 39.45% of the global sum.
This comparison measures variation displaced by the singleton. Latent
idiosyncratic risk remains unobserved.

## Historical audit

The following observations and test results describe earlier revisions
through December 2026. The current implementation and qualification status
appear above and in the [factor inventory](README.md).

**Historical implementation status:** Source precedence and arithmetic averaging are implemented. Structural history admission, peer eligibility policy, source provenance, and failure on unavailable risk require reconciliation.

**Historical validation status:** The singleton-to-peer regression passed using the existing Factor test binary. Peer minimum, unavailable-source behavior, and held-out proxy accuracy still require qualification.

### Observed choice and rationale

Assign an issuer adder volatility by an explicit override/history/peer/global/default cascade. BucketOnly names can receive their own residual-history volatility; mode alone does not force peer substitution.

### Input domain and conventions

Overrides arrive in annualized decimal-spread volatility and are converted to annualized bp volatility before selection. Historical estimates use the chosen Sample/EWMA estimator on residual changes. Peer proxies average volatilities, not variances, and do not use DTS weights.

### Algorithm stages

1. A historical residual series qualifies only with at least two valid observations and unless every absolute observation is below 1e-12 bp. Compute its annualized variance and square root.
2. Index qualifying historical volatilities under all issuer bucket path prefixes; sort each peer vector.
3. For each issuer choose caller override first, then its own historical volatility.
4. Otherwise search deepest bucket to root for any qualifying peer vector and use its arithmetic mean, tagging BucketPeerProxy with that bucket.
5. If no peer bucket qualifies, use the mean of all qualifying issuer volatilities and tag Default. If none exist anywhere, return 0 with Default.
6. Save the selected volatility/source in issuer rows and its square in idiosyncratic state.

### Selection and controls

An override of zero is authoritative. Peer lists are built from history estimates, so another issuer override does not change a peer proxy. No minimum peer count beyond one is imposed. Degenerate self-peeling residuals fall through to the cascade; a constant nonzero residual qualifies for history even if demeaned sample variance becomes zero.

### Limitations, failures, and fallbacks

Global fallback and no-data zero share the same Default source label. The 1e-12 test is on residual amplitudes, not variance. Averaging volatility is not equivalent to the square root of average variance. The cascade does not attach uncertainty or distinguish effective sample quality within historical estimates.

### Alternatives and tradeoffs

A variance-pooled proxy, robust median, weighted peers, explicit no-data error or caller-required prior would change risk estimates and disclosure. Residual covariance between issuers is not established by assigning scalar volatilities.

### Implementation and evidence

- [src/credit/calibration/statistics.rs](../../../../finstack-quant/factor/src/credit/calibration/statistics.rs) — inspected implementation.
- [src/credit/calibration/calibrator.rs](../../../../finstack-quant/factor/src/credit/calibration/calibrator.rs) — inspected implementation.

[tests/factor/credit_calibration.rs](../../../../finstack-quant/factor/tests/factor/credit_calibration.rs) locates override precedence, deepest/parent/global fallback, BucketOnly history and all-too-short zero cases; [src/credit/calibration/tests.rs](../../../../finstack-quant/factor/src/credit/calibration/tests.rs) locates singleton residual fallback and decimal-vol override conversion. These are branching evidence, not proof of proxy accuracy.
