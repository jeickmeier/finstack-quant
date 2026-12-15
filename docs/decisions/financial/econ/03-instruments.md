# ECON-003 · Two-stage least squares and tests of excluded instruments

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`iv`, `panel_iv` and `anderson_rubin`](../../../../finstack-quant/econ/src/causal/iv.rs).

**Validation status** — Evidence located in [IV tests](../../../../finstack-quant/econ/tests/causal/iv.rs)
and [Core tail tests](../../../../finstack-quant/core/src/math/special_functions/survival.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#empirical-estimation).

## Scope and proposed rationale

For one endogenous treatment d, include controls X in both stages and add
one or more excluded instruments Z to the first stage. A causal reading
requires instrument validity, including exclusion and conditional
exogeneity. A relevance test alone cannot establish those assumptions.
The [Anderson–Rubin approach](../../../REFERENCES.md#econ-iv) permits a
test at a specified effect even when a weak first stage makes conventional
coefficient intervals unreliable.

## Fit and selection

1. `iv` permits an optional intercept and classical or HC1 covariance.
   `panel_iv` applies the [same fixed effects and retained rows](02-panel.md)
   to all variables, excludes a separate intercept and requires CR0 or CR1
   by entity. Both fits are unweighted.
2. Project d on `[X, Z]` to obtain fitted treatment and residual v. If u
   denotes residuals from projecting d on X alone, the reported partial
   R² is `‖u − v‖² / ‖u‖²`. Using the difference of vectors preserves
   small changes that subtraction of nearly equal sums of squares can lose.
   The first-stage test jointly restricts only the Z coefficients.
3. Fit y on X and fitted treatment. For inference, pair the projected
   coefficient map with structural residuals `y − Xγ − dβ`. Using second
   stage regression residuals directly would omit the correction `−vβ`.
   Rank loss or a numerically negligible projection beyond X prevents a
   structural fit. No first-stage significance threshold selects the model.

## Testing a candidate effect

`anderson_rubin` uses the panel index when present. Regress `y − β₀d` on
`[X, Z]` for the supplied finite null β₀. This path needs an identified
reduced form and positive residual degrees of freedom. It never divides
by the estimated first stage.

For both tests let W be the Wald quadratic form for the q excluded slopes.
Classical inference uses `W/q` against F with q and reduced-form residual
degrees of freedom under homoskedastic Gaussian errors. HC1 and clustered
variants compare W to asymptotic chi-square with q degrees of freedom.
Core evaluates the upper tails directly. Negligible reduced-form residual
variation or singular restriction covariance yields an unavailable test
and a reason. The result concerns one null and supplies no inverted set.

## Evidence

Orthogonal contrasts check a non-diagonal joint restriction, structural
errors, FE absorption and a weak or zero projection using a scaled `1e-10`
tolerance. Core’s R tail values check probability calculations separately
from construction of the statistic.

The [linearmodels 7.0 fixtures](../../../../finstack-quant/econ/tests/golden/iv.json)
cover classical and HC1 cross sections and CR0 and CR1 panel fits with
explicit indicators. The [generator](../../../../finstack-quant/econ/tests/golden/iv_gmm.py)
also computes reduced-form diagnostics for the excluded instruments and
the null-adjusted outcome.
