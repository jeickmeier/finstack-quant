# Stage 9.4 · Reduced-form VAR analysis · 2026-12-29

Quant 0.11.0 development. Primary inventory rows D054, D055, E011, E053,
E055 and E074, with shared dispatch and catalogue rows D181, D184, E010,
E041 and E067. Scope follows the public multivariate catalogue for
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The numerical reference implementation is separate.

## Comparisons and tolerances declared before the Rust runs

The [offline script](reduced.R) estimates simultaneous equations with R
multivariate QR, using embed to place the most recent lag first. It uses
sample likelihoods including the Gaussian constant, an adjusted
portmanteau with k²(m − p) degrees of freedom, Cholesky-ordered joint
Jarque–Bera and direct companion powers. Compare a two-series VAR(2) with
noncommuting coefficient matrices against these outputs. Form conditional
means and covariance by a Gaussian Schur complement on the entire future
path. Use absolute tolerance 2e-9 for these well-conditioned systems and
2e-12 for the scalar exact cases. Compare the coefficients on the
independently regenerated 1,500-row simulation with the published
[R vars example, p. 35](https://repositorio.enap.gov.br/server/api/core/bitstreams/210d5794-48fe-4167-b1ae-cf10b8ca3cc1/content#page=35)
to 5.1e-9, covering rounding to eight decimal places. R vars is unavailable
locally. The optional package replay uses the same no-constant VAR(1).

For scalar history 1, 1, 0, 0, 1 without a constant, the lag sum of
squares is two and the cross-product is one. The innovation sum of
squares is 1.5, giving ML variance 3/8 and corrected variance 1/2.
Fixing step one at two makes the next mean one. Restricting that next
value to be at least one gives the positive half of a Gaussian error
with variance 3/8. For 8,192 independent proposals use a five-standard-error
band of 256 around the expected 4,096 acceptances, absolute 0.04 for
the conditional mean and 0.03 for its variance. Redundant equalities
should be harmless. Contradictions and exhausted proposals must fail.

For Kilian resampling, compare a seeded 4,096-refit pilot and 4,096
forecast attempts to independent R simulation with 100,000 replications
per stage. Prespecify 0.03 absolute bias, 0.04 point, 0.16 mean and 0.25
endpoint tolerances on a unit-scale series. These allow for two independent
simulation errors, pilot propagation and discrete residual quantiles.
The residual standard deviation is about 1.3 and the pilot slope standard
deviation about 0.2, giving mean and pilot standard errors near 0.021 and
0.003 before propagation. A second production run tests exact seed replay.

## Estimation and randomization conventions

The [existing VAR controls](../series/var.rs) check shared-design OLS,
nested Granger exclusions and common-window lag selection. The
[additional controls](../reduced.rs) use the same estimator. Reported
roots are companion eigenvalues, ordered by decreasing modulus, with the
positive imaginary member first for a complex pair. The long-run matrix
is the inverse of the identity less the sum of the lag matrices. It is
absent for an unstable system. Finite-horizon fixed-parameter predictions
remain available. Residual diagnostics use the stated zero innovation
mean and the ML cross-product divisor, including in models without a
constant. The diagnostic probabilities use asymptotic references.

The [Kilian correction](https://help.eviews.com/content/vimprsp-Impulse_Response_Confidence_Intervals.html)
uses one shared pilot bias for both stages. Shrink the correction in
increments of 0.01 toward any stable raw fit until it preserves stability.
The source fit must be stable. Count unstable refits and retain them
without adjustment for finite-horizon predictions. The forecast step
uses [bootstrap-after-bootstrap prediction](https://search.r-project.org/CRAN/refmans/BootPR/html/BootAfterBootPI.html)
with the final observed lag state. The estimation simulations start with
the first observed lag state. Both stages and future draws sample centered
joint residual rows independently with replacement, without residual
inflation. Singular fits reduce the accepted counts without replacement
attempts. Fewer than two successful draws in either stage is an error.

[Waggoner and Zha (1999)](https://www.saif.sjtu.edu.cn/facultylist/tzha/articles/RESTAT_WZ_1999.pdf)
distinguish exact targets and intervals. Each linear restriction loads
the forecast vector by step then series. For fixed Gaussian parameters,
project shocks onto the equality subspace and use rejection sampling for
the remaining intervals. Means and covariance are analytic under hard
restrictions alone. An active range uses accepted paths and sample
covariance with divisor accepted minus one. The residual is the weighted
mean less its nearest allowed value. At least two accepted proposals are
required for sample moments. A guidance variance, as supported by
conditional_var, is a different model.

PCG64 streams 0, 1, 2 and 3 generate pilot, estimation, future and
conditional Gaussian draws respectively, with caller-supplied unsigned
32-bit seeds. Fit output retains zero-based observation indices. Draws
are in attempted order. The bootstrap and fixed-parameter conditioning
estimates are separate. Work and tensor sizes are checked before allocation.

| Offline reference | SHA-256 |
| --- | --- |
| reduced.R | `d966dcedc27f8cefa6568d39b9f58407e93b2416ff4a1641fff7c86765a4a5cb` |
| reduced.json | `9024a4cc173927e50b29885098a00657eb7921b0d75e554cb27c3d932518260c` |

The [saved inputs and outputs](reduced.json) were generated in R 4.6.1
with jsonlite 2.0.0. Live Julia comparison remains open. The local depot
has no executable or package sources. Compare the same consecutive rows,
lag and deterministic conventions against the pinned v2.1.0 public
interface when available. The joint forecast does not integrate a
Bayesian posterior over coefficient draws.

## Development verification

All nine additional Rust tests passed on 2026-12-29, including exact
seed replay, rank and unit scaling, the independent R controls and the
published coefficient pins. The existing VAR regression suite also
passed. The R fixture reproduced byte for byte on a second generation.

The shared examples in [Python](../../../../finstack-quant-py/tests/test_econ_empirical.py)
and [the Node and browser facade](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs)
use the scalar hard condition and a diagnostic lag that is too short.
The [dated Python workflow](../../../../finstack-quant-py/tests/test_econ_dated.py)
and [dated JS workflow](../../../../finstack-quant-wasm/tests/facade/econ_dated.mjs)
exercise forecasting with the selected order. Browser replay of the
complete simulation controls and release performance qualification remain
separate from the native numerical evidence.

A direct Node replay of the development web package matched the published
VAR(1) coefficients, independent VAR(2) forecasts, likelihoods, diagnostics,
corrected and conditional covariances, and bootstrap controls at the
declared tolerances. The mixed hard and range case accepted 4,068 of
8,192 proposals with seed 4203 and matched the half-normal moments.
The development Python wheel matched the same numerical controls and
accepted the same 4,068 proposals using the same seed.
