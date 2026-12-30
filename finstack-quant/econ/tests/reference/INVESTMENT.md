# Verification of the Juniper investment research workflow

This is an engineering record for the [31 remediation slices](../../../../docs/plans/complete/ECON-INVESTMENT-RESEARCH-REMEDIATION.md).
It covers the investment expansion on the working tree based on `9e8236fafb`.
The sample is synthetic. Keep economically meaningful estimates available
when their uncertainty is unsupported. An unavailable estimate or test carries
a reason. Do not use these results for underwriting or allocation until a
separate holdout study has qualified that use.

## 01 · Controls and provenance

The pre-change Rust exports have SHA-256 digests
`a1f2495fa37b085b06bfdbd3df4482835cdf57d58a71187d6a370a18505bfaca`
(compact) and `c34fa2e4b81ad7218456b9181216a9fe15b46138d8fc02ff7d2031f27ceddc5a`
(expanded). They identify the measurements below and are not required
to run any new test. The [study guide](../../examples/investment/README.md)
includes the exact reproduction commands. Model assumptions, numerical
thresholds, independent reference scripts, fixed seeds and positive controls
are in the [eight method records](../../../../docs/decisions/financial/econ/README.md#investment-research-expansion).
The development measurements used macOS arm64, Rust 1.97.1, CPython 3.14.8,
Node 24.14.0 and R 4.6.1. Wall time was affected by concurrent builds.

The tested source fingerprint relative to `9e8236fafb` was
`a423f3b346e631869ecf52f6a44e4867ea92517b389c1b82f8cdbc76dd777931`.
This hashes the 248 changed and new non-Markdown files present at verification.
The old `src/forecast/nowcast.rs` was removed when the module was split.

```sh
{ git diff --name-only --diff-filter=d HEAD; git ls-files --others --exclude-standard; } |
  LC_ALL=C sort -u | grep -vE '\.md$' | xargs shasum -a 256 | shasum -a 256
```

## Regression controls

| Slices and review IDs | Reproducer and acceptance evidence |
| --- | --- |
| 02 · Q14 | [Kalman](../../../../goldens/data/econ/kalman.R) compares the two identical states with loadings 16,777,216 and −16,777,215 to one state. The update now uses the reported variance 1.01 and both posterior means are 1/1.01. The old update returned zero. |
| 03 · Q01, B02 | [Dynamic regression](switching.R) recovers variance 10¹² for alternating ±10⁶ from both starting values. Previously a start of 1 gave 168,488,392. An unbounded fit is rejected. In the fitted host example, observation variance 21.50208896628, process variance zero and ten iterations agree across hosts. The fixed example remains separate. |
| 04, 24 · Q02, S06 | The one-date seed-6 control previously covered zero in 316/2,000 draws. Now no interval is issued on that unsupported design. [Supported OLS and IV](projection.R) use separate 2,000-trial Rust designs. Joint coverage was 95.4% and 95.5%, with all eight checks in the prespecified envelope. Both functions use `ProjectionFit` and share the IV solve with ordinary IV. |
| 05, 30 · B01, S07 | [Python conversion](../../../../finstack-quant-py/src/bindings/econ/input.rs) rejects nested active masks before list conversion, including rows subject to imputation. All-false masks and explicit missing values remain valid. [WASM serialization](../../../../finstack-quant-wasm/tests/facade/econ_serialization.test.mjs) checks caller keys, plain records and numerical failures. |
| 06 · B04 | [Expected calls](../data/investment/investment_cases.py) come from the dated study inputs. Keeping only 18 of 60 original calls previously passed. Both hosts now check identities and reject reduction by method, duplicates, stale IDs, wrong cutoffs, swapped scenarios and a missing rotation. |
| 07 · Q05 | [Hazard reference](survival.R) retains distinct default probabilities 0.1028345 and 0.5971655 after adding 10⁷ to the predictor. Earlier both became 0.35. Raw slope penalties and unpenalized intercepts are preserved. |
| 08 · Q15 | [GJR](../../../../goldens/data/econ/volatility.py) improves the feasible 24-return log likelihood from 88.80721 to 89.50118 and gives next variance about 5.06907 × 10⁻⁵. Recheck accepted margins in [DCC](correlation.R). |
| 09, 10 · Q03, S01 | [Seed 7](signal_audit.py) had 26 and 76 false rejections out of 512 at one and twelve months with the old rule. Automatic calendar Parzen estimates with a Student reference gave 17 and 18. In the [independent qualification](signal_evaluation.R), all 64 null checks on 2,000 trials per design met the simultaneous envelope. The 12-date study reports descriptive results only. |
| 11 · Q10 | [Return controls](returns.R) retain 22 predictions on the nonzero constant series and withhold relative R². Exact market trackers lose their spurious event significance while resolved perturbations still have inference. |
| 12, 13 · S02, Q08 | The [calibration controls](calibration.py) preserve ties and decisions from cents to dollars on the same dated sample. The earlier spurious p = 0.02 becomes p = 1 for the tied model set. Alignment and depth verification run independently of cohort scoring. |
| 14 · Q09 | [Penalized regression](regularization.R) checks training-fold preprocessing and stationarity. Predicting from the saved model with two representations of 0.3 now averages 0.5, previously 0.75. |
| 15, 16 · Q04, B03 | [Dense REML](hierarchical.R) gives a singleton offset near 0.02461 and a competing solution near 1.21556. Live and published mixed fits both support prediction after serialization. Altered weights fail validation. |
| 17 · Q11 | [Dynamic GMM](dynamic_panel.R) retains the identified 0.3125 coefficient while withholding its one-issuer error. Other identified terms keep their errors. Both weightings are compared with literal deletion. |
| 18, 19 · C01, S04 | With only debt in the equation, Juniper mixed and asymmetric baseline estimates stay at $8.746m and $10.344m when macro data are removed. Required missing drivers still block dependent equations. [Asymmetric lag selection](structural_change.R) remains shared with the full response report. |
| 20 · Q06 | [Borrower grades](migration.R) reconcile shared origin and endpoint dates. An observed default followed by grade A is rejected. Consistent overlapping and unpublished endpoints are separate controls. |
| 21, 22 · Q17, Q07 | The September 29 cutoff excludes the Q3 close. The [timing check](../../examples/investment/timing.rs) delays grade, exposure and market releases and changes post-cutoff observations. The [facility reference](facility.R) preserves borrower default after refinancing. [Independent replay](../data/investment/investment.py) reconstructs hazards and grade matrix products at each step. |
| 23 · S05 | [Issuer deletions](../../src/survival/evaluation.rs) agree with literal re-estimation for repeated issuers and ties. Censored deletions refit weights and report unavailable uncertainty when work exceeds the bound. |
| 25, 26, 27 · S03, Q12, C02 | In [factor replay](factors.R), reducing the EM budget from 80 to 24 leaves the point intact. The 19 comparable failures among 50 dates now prevent covariance and dependent simulations. The requested previous cutoff 20320 has reconciling revisions, news and refitting or an explicit reason. |
| 28 · Q13 | [Switching regression](../../src/switching/regime.rs) checks the weighted within-state design. A state containing 50 observations at x = 0 no longer reports an arbitrary slope. A supported design remains invariant to column reordering. |
| 29 · Q16 | [Bayesian VAR](bayesian.R) with scalar posterior df 4, seeds 1 and 2 and 2,048 draws retains means through step three. Steps four to six have no published mean and retain predictive quantiles. Rotation selects the first investable month by verified depth. |

## Measured work

The [Rust benchmarks](../../benches/econ/research.rs) use
`mise run rust-bench-crate -- finstack-quant-econ econ --filter research/`.
All eight controls passed. The largest cost increase was panel projection,
which now refits the conditional design after deleting each date in turn.
The implementation bounds this work before resampling. The local Criterion
baseline has no verified revision, and other builds were active during
the first run. A second run used the same code with the workspace gate
paused. Treat the comparisons as leads for profiling.

| Operation | First run in µs | First run vs local baseline | Repeat in µs |
| --- | ---: | ---: | ---: |
| Penalized regression | 72.30 | +121% | 50.15 |
| Event study | 15.21 | +45% | 17.09 |
| Mixed effects | 159.87 | +25% | 227.81 |
| Competing risks | 129.74 | +127% | 119.37 |
| Panel projection | 134.82 | +1,051% | 114.56 |
| Dynamic factor | 2,400.20 | +77% | 2,068.40 |
| Dynamic regression | 296.56 | −9% | 316.34 |
| Bayesian VAR | 816.43 | −13% | 919.58 |

### Study and binding measurements

- On the original expanded selection input, the 2,604 dynamic equations,
  5,208 forecast rows and source IDs were preserved. Removing 13,020
  duplicated fields and grouping evidence by model reduced compact JSON
  from 15,413,143 to 13,907,051 bytes (9.77%). Median time for three
  development Python calls moved from 0.632 to 0.692 seconds. The change
  establishes a payload reduction only.
- Each expanded issuer study now computes 48 distinct benchmark windows
  instead of 10,060. Descriptive results, dated outcomes, ties and
  exclusions matched on the archived input. After a warmup, five calls per
  benchmark gave median Python times of 28.49 ms for credit, 29.75 ms for
  equities and 0.81 ms for rotation. Python allocations measured separately
  with `tracemalloc` peaked at 6,119,020, 6,113,477 and 200,824 bytes
  respectively. This excludes native allocations.
- For 500, 1,000, 2,000 and 4,000 complete borrowers the delete-issuer
  scoring medians were 3.36, 11.54, 32.99 and 125.77 ms before and 0.66,
  1.29, 2.61 and 5.36 ms after. Use one row each at horizon 1, a default
  every seventh issuer starting at zero and score `(i mod 32 + 1)/100`.
  Two warmups preceded seven timed calls with garbage collection disabled.
  AUC and its error matched exactly. Brier errors differed by at most
  2.5 × 10⁻¹⁵.
- The fitted dynamic-regression example averaged 5.98 then 4.02 ms per
  Python call over 50 repetitions. The optimizer and filter both changed.
  A current factor report is built once, with none discarded on historical
  attempts. One 80-iteration replay measured 0.913 s versus 0.918–1.036 s
  before. Neither measurement isolates a change in solver speed.
- The [Node benchmark](../../../../finstack-quant-wasm/benchmarks/econ.mjs)
  used 256 retained Bayesian draws. Median time moved from 3.68 to 3.56 ms
  and WASM memory growth from 196,608 to 65,536 bytes. Factor reports moved
  from 5.39 to 3.54 ms with no observed growth. The keyed quarterly replay
  took 1.43 s before and 2.23, 2.14 and 1.38 s on repeated runs after.
  Serialized outputs changed from 114,257 to 114,292 bytes for Bayesian
  draws, stayed at 1,702 bytes for factors and fell from 20,598,243 to
  20,588,543 bytes for quarterly replay. Replay memory growth changed from
  99,942,400 to 99,680,256 bytes. The code and build load changed together.
  Do not attribute those timings solely to serialization.

## 31 · What the replay establishes

Both panels share the same September 29 information set. The compact
study has 12 eligible borrowers. The 240-issuer study has 205 eligible
borrowers and one censored observation at four quarters. The 12-name
sector comparison remains separate. The two fitted populations give
different results, including different stress responses. The simulations
cannot establish the direction or magnitude of real credit effects.

Juniper's Q4 dynamic forecast is USD 6.165 million, compared with USD 12
million for the seasonal forecast. The four-quarter borrower default
probability through Q2 2026 moves from 5.745% to 5.619% under stress in
the compact fit and from 2.121% to 2.166% in the expanded fit. The first
quarter uses the same known Q1 FCF under both scenarios. The reversal
across samples is a reason to validate the fitted relationship on real
issuers before assigning it any underwriting weight.

Use the [operation inventory](../data/investment/investment_methods.json) for registered
input and output examples. Use [the separate case manifest](../data/investment/investment_cases.json)
for the end-to-end study. The compact and expanded exports contain
132 and 1,683 calls across 19 operations respectively. The independent
credit check covers 112 and 1,656 issuer, scenario and horizon combinations
at absolute tolerance 10⁻¹¹. Cross-host replay requires matching field
sets, dates, missing values, counts, iterations and reasons. Continuous
values use `1e-10 + 1e-8 × abs(reference)`.

### Verification runs

- The scoped Rust runs passed 545 regular and six slow Econ tests. Rust
  documentation and scoped lint passed. Schema regeneration and the
  workspace generated-file check passed.
- The focused checks passed 1,166 Python tests and 75 Node tests. The
  public facades matched on 228 calls across all 103 Econ operations.
  Both hosts rejected all six corruptions for each replay size. Repeated
  Rust exports matched byte for byte.
- Python passed 412 documentation examples using the noninteractive Agg
  backend after a plotting worker exited on the default backend. The
  README plot emitted the expected warning about interactive display.
  WASM passed 407 documentation examples.
- The workspace gate passed in stages. It ran 18,700 Rust tests, skipped
  207 by profile, and passed 1,529 Node tests. Nextest flagged a process
  leak on the passing rough Heston test in Models. Its isolated rerun
  passed without the flag. After updating the plot test for short samples,
  all 8,408 Python tests passed. The quarterly attribution notebook now
  reads the frozen dynamic equation from the tagged evidence. All 128
  notebooks passed on rerun.

### Limits on use

Before business use freeze the estimators, horizons, samples and decision
criteria. Validate on unseen issuers and later real observations, including
original publication dates, exits, ratings and investable security returns.
Measure point errors, availability, interval coverage, default calibration,
discrimination, and selection and rotation returns after realistic delays.
Report performance by cohort, horizon and censoring status separately.
