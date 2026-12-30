# Stage 8.8 · 2026-12-29

Development version 0.11.0, scope D026–D030/E096/E109, target
MacroEconometricModels.jl 2.1.0 (6df1a43128650bef96b84d5391a6262bd93b30b9).
Before implementation the following conventions and controls were selected.

* D026 equal-count bins keep ties together. Apply partial regression to
  both axes before binning and add the original means. Use sum-to-zero
  one-way group deviations equivalent to explicit group dummies.
* D027/E096 all four kernels have variance one. Use a fixed standard
  deviation, Silverman's 0.9 rule or Sheather–Jones two-stage direct
  plug-in with a normal reference and exact pair sums including the
  diagonal. Check the density at the origin against kernel height.
* D028 local regression uses a conventional support radius for compact
  kernels. Choose the lowest leave-one-out squared error over specified
  radii when requested, without dropping unsupported rows. LOWESS uses
  tricube distance weights and bisquare residual weights.
* D029 clamped regression splines use the full B-spline basis plus
  optional unpenalized linear controls. Check partition of unity and
  reproduction of 1 + 2x at both endpoints. Use either ridge or a
  second-difference penalty on spline coefficients.
* D030/E109 retain Quant's HC0 and first-order fuzzy conventions.
  Compare full local quadratic fits against independent R weighted
  polynomials and explicitly check positive kernel support. Distinguish
  fixed and plug-in bandwidths, and test the score density separately.
* Absolute tolerance 2e-11 for well-conditioned controls, exact counts,
  masks and failure checks. Statistical and workflow parity with Julia
  remain pending until live comparisons are available.

## Evidence and conventions

The [14 fixed cases](smooth.json) are generated outside tests by
[`smooth.R`](smooth.R) using R 4.6.1 and jsonlite 2.0.0. The
[Rust integration tests](../smooth.rs) use these numbers unchanged.
There are no random draws. The absolute tolerance covers differences
between weighted QR, scaled SVD and the independent penalized normal
equations on these small, full-rank designs. The same tolerance applies
to directly observed coefficients from the external package. Counts, bin
membership, support masks and method flags are exact. Inputs are real
numbers in the units of each supplied vector. Invalid rows are errors.

| Inventory | Quant operation and cases | Independent reference and decisions |
| --- | --- | --- |
| D026 | `binscatter` with one group dimension and a continuous control, ties and an absorbed column | R multivariate `lm` on an intercept, group indicators and controls. Restore the two original means, then bin the adjusted horizontal coordinate by first sorted rank. Omit empty bins. |
| D027, E096 | `density` with fixed radii, Silverman and Sheather–Jones direct plug-in | The density bandwidth always measures component standard deviation. Support radii at bandwidth one are √3, √5 and √6 for uniform, Epanechnikov and triangular kernels. Their normalized heights at zero are 1/(2√3), 3/(4√5) and 1/√6. Check integrated probabilities at −12, 0 and 12 for each shape including Gaussian. R `bw.nrd0`, `dnorm` and `pnorm` supply reference scale and evaluations. |
| D028, E096 | `local_smooth` with constant and linear polynomials, leave-one-out selection and robust LOWESS | R weighted `lm` refits after each omission and R `lowess` with interpolation disabled and two robust passes. Compact regression windows use support radii in x units. Reject an unsupported omission even if another candidate would work. |
| D029, E096 | `spline` with quadratic and cubic bases, ridge and second differences | Compare every reported basis entry with R `splines::bs` including the constant direction. The R generator independently verifies partition of unity. For the quadratic example the three basis rows are (1,0,0,0), (0,½,½,0), (0,0,0,1). The control coefficient is outside both penalties. |
| D030, E109 | `discontinuity` with degrees 2 and 3 for estimation and bias respectively, sharp and fuzzy | Python `rdrobust` 2.1.2 with HC0. Kernel endpoints enter uniform windows only. Cutoff observations enter on the right. Report the conventional jump, its first-order bias correction, and separate joint errors. The earlier [degree-one cases](rd.json) exercise the same inference path. |
| D030, E109 | `density_jump` with ties, trimmed support and local quadratic derivatives | R `ecdf` on all observations, one-sided weighted `lm` derivatives at the cutoff and delete-one estimates with a recomputed CDF. Compare densities, difference, jackknife standard error and normal p-value. Each deletion must retain a full-rank polynomial with positive residual degrees of freedom on each side. |

The density selector uses the Gaussian-derivative direct plug-in variant
of [Sheather and Jones](https://doi.org/10.1111/j.2517-6161.1991.tb01857.x).
It uses the smaller of sample standard deviation and IQR/1.34, falling
back to standard deviation when the IQR is zero. An all-constant sample
requires an explicit bandwidth. The unbinned sixth and fourth derivative
pilots use all ordered observation pairs. The final scale uses the
integrated squared kernel on the variance-one scale. This is distinct from
the solve-the-equation variant available in R.

The cutoff correction follows
[Calonico, Cattaneo and Titiunik](https://mdcattaneo.github.io/papers/Calonico-Cattaneo-Titiunik_2014_ECMA--Supplemental.pdf).
For the diagnostic, [local polynomial CDF derivatives](https://eml.berkeley.edu/~mjansson/Publications/Cattaneo-Jansson-Ma_2020_JASA.pdf)
estimate densities in reciprocal score units. The delete-one error here
uses fixed windows. It does not include uncertainty about their choice.

## Reproducing the cutoff references

Start with the original [17-row score, outcome and receipt sample](rd.json).
For each side a global quartic fits the residual variance and omitted
coefficients. For fuzzy designs the pilot outcome is the outcome less
the estimated global jump ratio times receipt. The R generator evaluates
each candidate with weighted QR on unscaled distances. For a coefficient
map `a` and degree `p`, its variance proxy is the residual variance times
the squared norm of `a`. Its bias proxy is the global coefficient of
degree `p + 1` times the response of `a` to that power. Minimize the sum
of both sides' variances and squared biases. The main fit targets the
intercept, the pilot its highest-order coefficient. Each search uses
64 evenly spaced radii from 1/63 to 64/63 of the greatest cutoff distance.
Both selectors choose strictly supported fits. This fixed-design criterion
differs from the automatic bandwidth selector in `rdrobust`.

For the fixed checks use uniform and Epanechnikov widths (3.5, 4.5).
For the independent selection checks use the triangular widths selected by
R, (3.5, 4.571428571428571) for sharp designs and (2.857142857142857, 4)
for fuzzy designs. The following external calls produced the six stored
estimates and standard errors. Run them in the [rdrobust reference
environment](rd_check.py), after regenerating the JSON with
`Rscript --vanilla finstack-quant/econ/tests/golden/smooth.R`.

```python
import json
import numpy as np
from rdrobust import rdrobust

with open("finstack-quant/econ/tests/golden/smooth.json") as source:
    cases = json.load(source)["cases"]
for case in cases:
    if case["op"] != "discontinuity":
        continue
    s = case["spec"]
    d = None if s["treatment"] is None else np.asarray(s["treatment"])
    m = rdrobust(
        np.asarray(s["y"]),
        np.asarray(s["score"]),
        fuzzy=d,
        c=0,
        h=case["bandwidth"],
        b=case["bias_bandwidth"],
        kernel=s["kernel"],
        p=2,
        q=3,
        vce="hc0",
    )
    print(m.coef.iloc[0, 0], m.se.iloc[0, 0], m.coef.iloc[2, 0], m.se.iloc[2, 0])
```

SHA-256 digests for the independent inputs and references follow.

| File | Digest |
| --- | --- |
| `rd.json` | `6d4e7a6307d956f1cb2ae5b815479133ee865c620b22c255fa9d5572e487c9da` |
| `smooth.R` | `e659be53f5c8de409b02a18fe9240f7bcfc6e6e1a60f5d25a8d073cb66652b4f` |
| `smooth.json` | `6a22e2615a8a9759447ae454777486f2357626721f709e951cdee6a3f775c1b2` |

## Host and scope notes

Host examples use a point mass at zero with a standard Gaussian kernel,
equal-count bins, the affine function 1 + 2x, a jump of five between
parallel lines and a discrete uniform score sample with spacing one and
CDF increments 0.1. All input defaults are explicit except absent
controls, absent group labels, a sharp design when receipts are absent
and plug-in bandwidths when cutoff windows are absent.

On 29 December all eight Rust smoothing integration tests and all eight
earlier RD integration tests passed. The built CPython 3.14.9 extension and the Node 24.14.0
WASM facade both reproduced all 14 cases in `smooth.json` at absolute
tolerance 2e−11. For each case pass its unmodified `spec` to the operation
in `op` (camel case in WASM). For `discontinuity` compare the two automatic
selection flags with `automatic` and the remaining fields with `fit`.
Each of the six host validation cases raised Python `ValueError` and the
WASM `validation` error kind. The checked-in
[Python examples](../../../../finstack-quant-py/tests/test_econ_empirical.py)
and [shared Node and browser examples](../../../../finstack-quant-wasm/tests/facade/econ_empirical.mjs)
cover the smaller analytic inputs and rejections.

The [rendered regression API](https://api.friedman.jp/MacroEconometricModels.jl/stable/api/regression/)
describes density, kernel regression, LOWESS, spline and cutoff estimators.
Quant takes explicit numeric arrays and grids in caller order. It has
no automatic plotting, panel selector syntax or smoothing confidence
bands. The [earlier Julia cutoff study](julia/README.md#regression-discontinuity)
documents the observed differences in the linear design. The
[quadratic controls](julia/empirical.md) cover two kernels, conventional
sharp and fuzzy jumps and sharp bias correction. The nonparametric cases
and the automatic cutoff selector still require that comparison. Browser
replay of the 14 detailed cases, installed release qualification and
performance measurements remain separate from the development checks.
