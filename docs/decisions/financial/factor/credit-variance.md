# FACTOR-014: Sample and normalized EWMA credit variance estimation

**Decision status:** Accepted 2026-11-17.

**Implementation status:** Sample and EWMA share the aligned change grid, carry their estimation metadata and distinguish missing residual evidence from a measured zero.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Estimate variance from peeled spread changes in bp. Use the working changes directly in Returns mode and first-difference peeled levels once in Levels mode. Annualize by 252, 12 or 4 for daily, monthly or quarterly observations. Preserve the declared peel space in stored factor histories. [Panel and clock](credit-panel.md).
2. Explicitly choose either demeaned sample variance with divisor `n−1`, or a finite-window EWMA second moment around zero with normalized recency weights proportional to `λ^(n−1−t)` and finite `0 < λ < 1`. Use numerically stable arithmetic across the admitted range. Two monthly changes of `+2 bp` produce annualized sample variance of `0 bp²` and annualized EWMA variance of `48 bp²`.
3. Require at least two aligned changes. Fail calibration if a required active factor lacks a qualified estimate. Mark an unavailable issuer residual estimate for the residual source policy and preserve zero when the history qualifies. Record estimator, observation span and count, annualization frequency, and EWMA decay where applicable. [Residual volatility](credit-residual-volatility.md).

## Current implementation and evidence

[Panel preparation](../../../../finstack-quant/factor/src/credit/calibration/panel.rs)
and [variance estimation](../../../../finstack-quant/factor/src/credit/calibration/statistics.rs)
difference peeled levels once and use peeled changes directly. Stored
histories retain the elected peel space. Estimation records span, count,
frequency, estimator and applicable decay. Required factor estimates
need two changes. The [residual policy](credit-residual-volatility.md)
handles unavailable issuer histories. Scaled sums protect the EWMA accumulation of squared changes and
weight mass. The [sample reductions](../../../../finstack-quant/core/src/math/stats/exact.rs)
accumulate exact integer moments on a common power-of-two grid. Only
the requested annual variance or annual volatility is rounded.

With six monthly changes (+1, −1, 0, 0, 0, 0) bp, annual variance is
24/5 bp² and volatility is √(24/5) bp. Rounding 2/5 first raises each
final binary64 result by one step. The [public calibration regression](../../../../finstack-quant/factor/tests/factor/credit_calibration.rs)
obtains the moves from generic and issuer levels with elected unit loading.
The two-level rating and region calibration exposed the same issue.
After correctly rounded covariance rescaling, intermediate rounding
caused the final sample covariance to fail admission at row 3.
Exact annualization of the unchanged factor changes restores a positive
computed pivot of 7.456 × 10⁻¹⁷ without changing the estimator or gate.

For the [canonical model](credit-artifacts.md), two independent rational
calculations used the 23 unchanged binary64 monthly changes per axis.
Writing S for their sum and Q for the sum of their squares gives
12 × (23Q − S²) / (23 × 22). The three approved corrections below apply
to the diagonal, volatility state and standalone diagnostic. The other
six variances are unchanged. Each correction is one binary64 step.

| Axis | Exact annual bp² | Nearest binary64 |
| --- | --- | ---: |
| HY.EU | 18812279684076859128942134533885321545 / 1345178731734334863378652745003708710912 | 0.013984966636977856 |
| IG.APAC | 181073969033073674824487688630303340575 / 14972424144521292392388482726997801304064 | 0.01209383111814477 |
| IG.EU | 1238467030727571833328330553001542917 / 84073670733395928961165796562731794432 | 0.01473073579307422 |

Applying just these nine value substitutions to the prior canonical bytes
changes the domain-separated SHA-256 from
`8aac01e6387848a6387c40ff4bd11cad7b596989b6fa2e245db675e00336a453` to
`cf5aef2a451a4e6e12e3c4649f6808f29eaadcc1ee4881c1999091a3181e1f7b`.
The separate historical quarterly forecast control and the independent
NumPy fit from raw spreads retain their original values and tolerances.

For monthly changes [1, 2, −3, 5, −8, 13] bp, the sample estimate is
3064/5 = 612.8 annual bp². Rational weights for the binary64 value
`λ = 0.999999999999` give 544.000000001036 annual bp², distinguishable
from the uniform second moment of 544. With `λ = 0.5` the weights are
proportional to [1, 2, 4, 8, 16, 32] and the daily estimate annualizes
to 26,708 bp². The [integration controls](../../../../finstack-quant/factor/tests/factor/credit_calibration.rs)
cover both peel spaces, short histories, all three frequencies and a
monthly [0, 2⁻⁵³⁷] bp sample whose annual variance is 6 × 2⁻¹⁰⁷⁴ bp².

The [sovereign study](sovereign-study.md#forecasts-and-serial-dependence)
compares sample and near-one EWMA with independent R estimates. Lag-one
correlation of held-out generic changes ranges from −0.258 to +0.256.
The three 24-month samples limit inference about serial dependence.

## Historical audit

The following observations and test results describe earlier revisions
through December 2026. The current implementation and qualification status
appear above and in the [factor inventory](README.md).

**Historical implementation status:** Both estimators and differencing are implemented. History admission, unavailable estimates, and estimator provenance require reconciliation.

**Historical validation status:** Six EWMA tests and one sample-variance test passed using the existing Factor test binary. Exact arithmetic checked both mean conventions. A fresh build encountered a missing `thiserror_impl` artifact. Near-one decay and the accepted history rules still require qualification.

### Observed choice and rationale

Estimate annualized variance either from demeaned sample changes or a normalized finite-window zero-mean EWMA. Even when betas are fitted on Levels, volatility is estimated on changes of the resulting factor and residual series.

### Input domain and conventions

Statistical observations are bp changes, producing bp² annualized variance. Public calibration supplies complete panels; private helpers filter None observations. Annualization A is 252/12/4, selected by panel frequency. Sample and EWMA both return zero with fewer than two valid observations.

### Algorithm stages

1. In Returns mode, use peeled working series directly. In Levels mode, first-difference both each factor series and each issuer residual.
2. Sample variance is A*sum((r-mean)²)/(n-1), floored at zero.
3. EWMA starts acc=0 and folds oldest to newest: acc=lambda*acc+(1-lambda)*r². Normalize by 1-lambda^n and multiply by A, then floor at zero. This is a zero-mean second-moment estimate, unlike the demeaned Sample method.
4. Store selected factor variances as Sample or Ewma{lambda,variance}; store idiosyncratic state from the assigned annualized residual volatility squared.
5. Stored factor histories retain the original peel space: Returns dates drop the first panel date; Levels histories retain levels/dates even though variance used changes. Missing factor-history values fail assembly rather than being zero-filled.

### Selection and controls

The default is Sample; EWMA requires finite lambda strictly in (0,1). Missing observations inside private EWMA are skipped with no extra calendar-time decay. No GARCH/EGARCH fitting or forward re-estimation is implemented. Covariance strategy may later replace systematic covariance (LedoitWolf) while retaining these variance states as diagnostics.

### Limitations, failures, and fallbacks

Sample and EWMA estimate different mean conventions. Returning zero with insufficient history is a numerical fallback, not established absence of risk. The inspected evidence does not qualify near-one lambda normalization or large values. An artifact history field called values is not uniformly returns; its panel-space metadata is essential.

### Alternatives and tradeoffs

Weighted-demeaned EWMA, an initialized infinite-history recursion, elapsed-time decay and model-based volatility forecasts answer different questions. A minimum-history error would be stricter than a zero fallback. Their adoption requires explicit changes rather than assuming all EWMA variants coincide.

### Implementation and evidence

- [src/credit/calibration/statistics.rs](../../../../finstack-quant/factor/src/credit/calibration/statistics.rs) — inspected implementation.
- [src/credit/calibration/calibrator.rs](../../../../finstack-quant/factor/src/credit/calibration/calibrator.rs) — inspected implementation.
- [src/credit/calibration/assemble.rs](../../../../finstack-quant/factor/src/credit/calibration/assemble.rs) — inspected implementation.
- [src/credit/hierarchy/model.rs](../../../../finstack-quant/factor/src/credit/hierarchy/model.rs) — inspected implementation.

[src/credit/calibration/tests.rs](../../../../finstack-quant/factor/src/credit/calibration/tests.rs) includes inspected hand calculations: sample [0,2] gives variance 2; EWMA lambda 0.5 over [2,1] gives 2; inserting None and multiplying by 12 gives 24; [1,1,3] gives 39/7. [RiskMetrics](../../../REFERENCES.md#jpmorgan1996RiskMetrics) is a general EWMA reference, not evidence that every normalization/mean convention here is identical to a cited production model.
