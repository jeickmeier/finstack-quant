# Dynamic panel GMM · 2026-12-29

S8.5 D013 and the AR and Hansen portion of E042. Quant 0.11.0 development
targets [the Julia 2.1.0 dynamic panel workflow](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/regression/dynamic_panel_gmm.md).
The [Rust tests](../system_gmm.rs) exercise `system_gmm` on explicit inputs.

## Matched conventions

- Twelve issuers, five consecutive calendar periods, one predetermined
  outcome lag, no time dummies or common intercept. The lag window 2–4
  admits 1, 2 and 3 lagged levels at dates 3, 4 and 5. Collapse pools the
  same lag across dates. A gap restarts history. Observed zeros count as
  available. Exogenous control instruments are pooled within each equation.
- [Arellano–Bond](https://doi.org/10.2307/2297968) differences use the
  selected first-difference operator D and initial noise covariance DD′.
  [Blundell–Bond](https://doi.org/10.1016/S0304-4076(98)00009-8) adds levels
  at the same dates, instrumented by the previous change. The additional
  moments require mean stationarity and orthogonality to the issuer effect.
  System weighting uses GI, block diagonal with DD′ and identity. The
  auxiliary control case repeats the path (0, 2, 1, 2, 3) across issuers.
- One score per issuer combines all equations. The second weight inverts
  the sum of uncentered first-step score outer products. The optional
  [Windmeijer correction](https://doi.org/10.1016/j.jeconom.2004.02.005)
  differentiates this weight. Serial tests use only differenced residuals,
  with estimation effects from the joint fit. Hansen J uses final moments
  with the second weight and chi-square degrees of freedom equal to the
  retained instrument count less slope count.
- PCA uses uncentered lag columns scaled to unit Euclidean norm. Retain
  the leading right singular vectors with largest absolute entry positive.
  Report loadings in original instrument units. A cutoff through tied
  singular values is rejected. Controls stay outside the projection.

## Reference values

Run `Rscript --vanilla finstack-quant/econ/tests/reference/system_gmm.R`.
The [offline generator](system_gmm.R), R 4.6.1 and Matrix 1.7-5, SHA-256
`c9ab01fb9c33a1ddf0ae8155c96fdfcb666e29c0c1df168c604f66e3215d75e1`,
uses dense normal equations and a centered finite difference of the
second-step coefficient map with step 1e-5. The tests allow 1e-10 absolute
error for roundoff across matrix factorizations and 1e-8 for values
depending on numerical differentiation. Counts and date keys are exact.

| Design | Instruments | Two-step slope | Corrected error | Hansen J |
| --- | ---: | ---: | ---: | ---: |
| Differences | 6 | −0.04725196370 | 0.37856639424 | 5.55222086822 |
| Differences pooled | 3 | −0.00879010489 | 0.20246323342 | 0.03332155624 |
| System, schema and hosts | 9 | 0.27653679186 | 0.24594636224 | 5.75374867829 |
| System pooled | 4 | 0.12677760990 | 0.32390330446 | 1.58540381495 |
| System pooled with PCA | 2 | 0.27757038645 | 0.28140960513 | 0.03528709238 |

For the first system date the difference equation has outcome 4 and
regressor 1. Its level counterpart uses 7 and 3. The resulting residuals
are 3.7234632081391408 and 6.170389624417423. The upper tail from
`pchisq(5.75374867828768632, 8, lower.tail = FALSE)` is 0.6747934811728681.

The six-period control case reuses the [archived plm 2.6-7 comparison](dynamic_panel.R).
Four collapsed difference instruments give slopes 0.4188120801712403
and 0.2637220407707732, with corrected errors 0.7695904150116253 and
0.1401960058443590 from the recorded covariance diagonal.

Append `--pgmm` to the R command for new
[plm comparisons](https://rdrr.io/cran/plm/man/pgmm.html) with individual
effects and explicit G and GI initial weights. For the no-control system,
the extra date-2 level row in plm has no instrument support and contributes
zero under GI. The [pgmm checks](../../../../goldens/data/econ/stage8_packages.R) require an installed
plm package. The [pinned Julia comparison](../../../../goldens/data/econ/julia/empirical.md) matched
difference GMM slopes and errors. Level instruments and Hansen weights differ.
