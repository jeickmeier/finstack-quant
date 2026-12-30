# Static panels · 2026-12-29

S8.4 D010, D012, E083. The scope follows the
[static models](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/regression/static_panel.md)
and [specification tests](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/teststat/panel_dependence_diagnostics.md)
of MacroEconometricModels.jl 2.1.0. Quant 0.11.0 development exposes
`static_panel` for estimation and `panel_test` for five specification tests.
The existing `panel_dependence` on `fixed_effects` supplies Pesaran CD,
pair counts and reasons for missing correlations. These comparisons do
not establish parity with a live Julia installation.

## Direct comparison with published plm results

The [plm vignette](https://cran.r-project.org/web/packages/plm/vignettes/A_plmPackage.html)
reports Swamy–Arora estimates for Grunfeld investment on value and capital
with individual effects. The [Rust test](../static_panel.rs) checks the
intercept, two slopes, three standard errors, both variance components
and the quasi-demeaning fraction to half a unit of the last printed digit.
The comparison uses the published table. A local installation of plm was
unavailable. The table uses normal reference tests, while the Quant linear
fit reports Student-t intervals for the transformed design.

The [input file](../data/static_panel_grunfeld.json) uses rows 1–200 from the
[public-domain statsmodels dataset](https://www.statsmodels.org/stable/datasets/generated/grunfeld.html)
with CSV SHA-256
`6f6ca138e645eeee6ff3e54fe5b9b498f7ddb5c484237d2a8489c524b3c94098`.
These ten companies have twenty annual observations each for 1935–1954.
The original eleven-firm file includes American Steel as its last company.
Assign integer identifiers in first appearance order and retain the original
investment, value and capital in 1947 dollars. The fixture contains only
these observations and labels.

On 2026-12-29 the installed Python extension and Node facade both ran
all five estimators and five diagnostics on these inputs. The labels,
sample counts and test degrees of freedom agreed. The slopes in the joint
entity and year projection differed by less than 2e-15. For the random
fit both hosts returned a value coefficient of 0.10978115223248383.
The modified Wald statistic of 17342172.600175872 has a tail below the
representable range on both hosts. Only the smaller unbalanced example
checks a nonzero tail for this test. The shared host tests also exercise
invalid coverage and a gap without consecutive triples.

## Independent numerical references

Run `Rscript --vanilla finstack-quant/econ/tests/reference/static_panel.R`
offline. R 4.6.1 with base QR fits and dense GLS produced the constants.
The [worksheet](static_panel.R) has SHA-256
`c82b79faeff173e906ae4ce8e1b4fa3f965728c30996d61740bac3201f858861`.
Use 2e-10 absolute error for the unbalanced comparison, allowing for QR
versus SVD and the cancellation in the Hausman covariance difference.
Tail probabilities down to 1.31e-67 use 2e-9 relative error so a rounded
zero fails. These are deterministic comparisons.

- The unbalanced panel has 22 observations in five entities. Regress
  equally weighted means with a constant, then fit the 16 consecutive
  differences through the origin. Each entity in the binding example has
  dates 1, 2 and 4. The three usable differences have predictors 1, 1, 1
  and responses 2, 3, 1. The slope is 2. Base R nested ANOVA gives
  F(2, 5) = 14.84848484848484 for that example. Rust and host fixtures
  exercise both signed 32-bit endpoints as entity labels. The R worksheet
  uses equivalent labels 1, 2 and 3.
- Fit unit effects by indicator regression and divide residual sum of
  squares by the within residual degrees of freedom. Estimate the entity
  variance using the [weighted between regression](https://cran.r-project.org/web/packages/plm/vignettes/B_plmFunction.html)
  and unbalanced trace correction. The worksheet repeats each mean on all
  observed dates and solves the full 22 by 22 covariance system. Mundlak
  adds means of varying regressors to this GLS design. A second sample
  includes a time-invariant predictor and a negative preliminary entity
  variance. The model reports the zero constraint and includes each
  time-invariant term once.
- Explicit indicators for entity, date and a third classification give
  12 indicator columns of rank 10 and 11 residual degrees of freedom after
  fitting one slope. Tests compare the slope and standard error before and
  after recursive singleton removal. Two-way CR1 uses entity and date score
  totals with separate marginal and cell multipliers and all 11 fitted
  degrees of freedom. The implementation projects directly
  with a bounded thin SVD. Its acceleration flag is false. Dense designs
  exceeding workspace or operation limits are rejected.
- Compare the fixed-effects F to nested ANOVA and the two-sided random
  effects LM to the unbalanced score quadratic form. Hausman uses the
  within variance for both coefficient covariances. Singular or indefinite
  contrasts are rejected.
- For the [Wooldridge test](https://doi.org/10.1177/1536867X0300300206),
  regress differenced residuals on one lag through the origin, testing
  −1/2. Ten consecutive triples across four entities give CR1 inference
  against F(1, 3). The [modified Wald test](https://ageconsearch.umn.edu/bitstream/115940/2/sjart_st0004.pdf)
  compares each within mean square with the observation-weighted common
  mean square. Estimate the variance of each mean by the sample variance
  of squared residuals divided by the group size. At least three dates
  and resolved dispersion are required per entity.
