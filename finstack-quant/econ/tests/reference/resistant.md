# Resistant fits and conditional quantile inference · 2026-12-29

Quant 0.11.0 development, D023/E108 and D025/E114, against the API scope
of MacroEconometricModels.jl 2.1.0 at
`6df1a43128650bef96b84d5391a6262bd93b30b9`.

## Controls specified before implementation

Use the intercept median of 0, 1, 3, 5, 100 (3, summed check loss 52) for
the Powell example. Exercise both solution paths and check nonunique fits by
loss and gap, without imposing a tie break. Compare Gaussian-kernel and
Hall–Sheather iid uncertainty to independent R calculations on fixed inputs.
Check seeded pairs reproducibility and reject infeasible bands. Use symmetric
data −4, −3, −2, −1, 1, 2, 3, 4 to fix the bisquare intercept by symmetry.
Exercise an asymmetric outlier, zero scale and unconverged fits. Compare M,
S and MM at matching cutoffs, with independent score sandwich values. Use
absolute tolerance 1e−6 on iterative results for a 1e−9 relative stopping
criterion, 1e−10 on direct analytic results. Preserve all input orders.

## Inputs and independent checks

Run `Rscript --vanilla finstack-quant/econ/tests/reference/resistant.R`
from the repository root. [The offline calculation](resistant.R) uses
R 4.6.1, MASS 7.3-65 and literal synthetic data. [Rust tests](../resistant.rs)
call the production entry points on complete rows. They also consume
[the saved quantreg 6.1 fit](../../../../goldens/data/econ/quantile.json) from [quantile.R](../../../../goldens/data/econ/quantile.R).
There are three quantiles of the same 13-row model with two slopes, both
with and without a constant. The stored fit uses Barrodale–Roberts and
summed check loss. The reference package was unavailable for fresh
execution. No additional production dependency was introduced.

### D023 and E108 · Quantile fit

`quantile_inference` (JS `quantileInference`) uses flat observation-major
predictors. A requested constant leads each probability's coefficient
vector. Quantile-specific fitted values and residuals follow the original
rows. The default-free solver selection covers the existing interior-point
or order-statistic solution and iteratively reweighted least squares.
The latter smooths the absolute value inside a shrinking interval, then
checks the unsmoothed objective against the certified solver. Its reported
gap adds the absolute loss difference to the certifying solver's gap by
the triangle inequality. The feasibility value refers to the certificate.
At the median of 0, 1, 4, 5 every point of [1, 4] attains loss 4.

- [Hall–Sheather bandwidth](https://rdrr.io/cran/quantreg/man/bandwidth.rq.html)
  uses the 95% normal critical value and type-7 empirical residual
  quantiles at τ ± h under iid errors. The 21-point uniform grid −10
  through 10 yields h = 0.3521514054364378 and median standard error
  2.1821789023599236. Reject a band outside (0, 1) or zero spacing.
- [Powell inference](https://rdrr.io/cran/quantreg/man/summary.rq.html)
  uses a Gaussian kernel with supplied standard deviation in response
  units. The derivative weights are the residual kernel densities.
  The middle matrix is τ(1 − τ)XᵀX. Two independent groups give
  median intercept and slope 3 and 3, loss 59 and slope error
  3.6606815011931. Analytic inference is marginal per quantile.
- Pairs reuse the existing PCG64 stream-zero bootstrap. Each draw
  resamples observations or whole clusters with replacement and fits
  all probabilities together. Failures exclude the entire draw and
  retain the existing suppression and warning rules. Tests exercise
  independent draws with seed 2 and 20 replicates to verify replay.
  Two identical clusters at seed 11 give point intervals at 1, 3 and
  5 for all eight draws and a small-cluster warning. Replacing all
  responses with 3 gives zero loss without any reweighting updates.
  There is no inference about Monte Carlo accuracy from this sample.
- Invalid iteration controls, exhausted iterations, nonpositive
  bandwidth and work over the configured limit produce errors.

### D025 and E114 · Robust fits

`resistant` uses the same sample layout. Huber and bisquare starts
use ordinary least squares, with median absolute residual about zero
divided by Φ⁻¹(0.75). The independent R check solves the score directly
using MASS ψ and ψ′ and the full quantile constant. MASS's standard
`rlm` rounds the scale divisor to 0.6745. [Bisquare tuning](https://cloud.r-project.org/web/packages/robustbase/vignettes/psi_functions.pdf)
is 1.54764 for S and 4.685 for efficient refinement. Huber uses 1.345.

[Fast-S and MM](https://cran.r-project.org/web/packages/robustbase/robustbase.pdf)
use seeded PCG64 on stream zero. For each start partially shuffle
the row indices to choose a uniform subset of size equal to the number
of coefficients without replacement. Skip singular subsets. Solve the
normalized bisquare scale equation with mean loss 0.5. After two updates
per start, refine the smallest-scale candidate to convergence. This
search can select a local minimum. MM retains that scale during the
second refinement. Independent rows and conditionally symmetric errors
support the empirical sandwich with scores r·w and derivative ψ′. A
zero scale, nonpositive score derivative matrix or failure to converge
is an error.

For the bisquare host example, symmetry fixes the intercept at zero.
Adding a ninth point 100 gives these independent roots. S uses direct
one-dimensional minimization of scale and MM solves a fixed-scale
score. Replicating the sample with a location shift of 2 in a second
group checks the MM slope, shared scale and off-diagonal covariance.

| Criterion | Intercept | Scale | Sandwich standard error |
| --- | ---: | ---: | ---: |
| Huber | 0.6640470133 | 3.9497220121 | 1.1973212770 |
| Bisquare | 0 | 4.4478066555 | 1.0200188688 |
| Fast-S | 0 | 3.9357629472 | 4.6241626706 |
| MM | 0 | 3.9357629472 | 1.0359509687 |

Add both 7 and 100 to the symmetric example to separate the S and MM
optima. S retains a zero intercept and assigns zero weight to 7. MM
rescoring at the wider cutoff moves the intercept to 0.7220239701 and
the weight of 7 to 0.8224931387, holding scale at 4.3920578078.

## Reproduction and limits

SHA-256 digests of offline references

| Path | Digest |
| --- | --- |
| `resistant.R` | `3512d896554dc09487746cfe0fbd17f8362ecbcdc09f6f7cef4a4e1c5b3a3a87` |
| `../resistant.rs` | `e0acf8bc6f373bf11683e29d5fc6841faaff62d1504ea0ebdb1252492cf70a71` |
| `quantile.R` | `4b75f42e041702ddc35d1a4818c5eeb2f44c8cead29add9a2415fbc75413b411` |
| `quantile.json` | `a3235ba71379b66586a1b184cdd58368ef40790c784f8393aacdfcfe8e8ddaad` |

The [frozen inventory](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv)
sets the revision. Julia comparison remains open for constructor
defaults, ties, scaling, kernel conventions, S search and random draws.
The next check is to run the public operations with matched samples and
explicit settings in the [pinned environment](../../../../goldens/data/econ/julia/README.md).

## Runtime checks

| Host | Scope and disposition |
| --- | --- |
| Rust | All 12 [integration tests](../resistant.rs) passed for the estimates, ordering, covariance, bootstrap, convergence and resource checks above. |
| Python | [Installed-package checks](../../../../finstack-quant-py/tests/test_econ_empirical.py) passed for the median and bisquare examples and rejected zero probability and zero tolerance. |
| Node | [Facade cases](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs) passed both examples and their invalid inputs in the 198-case Node run. |
| Browser | [Shared page](../../../../finstack-quant-wasm/tests/browser/econ.html) passed the [shared examples in Chrome](2026-12-29-stage8-10.md#host-replay). |

Direct verification on the development Python extension and the public
Node facade used tolerance 1e−9 and limit 500, with 32 starts and seed 7
for Fast-S and MM. Both hosts matched the location table above and each
other at displayed precision. On the asymmetric MM case each returned
intercept 0.7220239699034238 and scale 4.392057807782927. IRLS on the
21-point grid with Hall–Sheather returned median zero and standard error
2.182178902359923 on both hosts. IRLS with the two identical clusters
at seed 11 and level 0.9 returned intervals concentrated at
0.9999999896659068, 3 and 5.000000064296401. All eight draws succeeded
and both hosts warned about the small cluster count. Constant responses
gave three point intervals at 3. These checks exercise the selected
inputs on both runtimes. Browser execution and extension to further
samples remain open.
