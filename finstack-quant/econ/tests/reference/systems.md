# Equation systems · 2026-12-29

S8.2 D007/E115. The Julia 2.1.0 comparison target at
`6df1a43128650bef96b84d5391a6262bd93b30b9` includes SUR and three-stage least
squares. Quant 0.11.0 development uses `systems` with a shared row axis,
explicit regressor columns (including constants) and named equations. The
[public manual](https://api.friedman.jp/MacroEconometricModels.jl/stable/regression/equation_systems/)
is for scope. Its live revision may differ from the pin.

## Fixed checks

Generate independent targets offline with
`Rscript --vanilla finstack-quant/econ/tests/reference/systems.R`. The generator
(R 4.6.1 with Matrix 1.7-5 and nlme 3.1-169) has SHA-256
`2fe901e3c845ffcd10abcafe7427980897f1f7950b87d3b5843cf546e521b25a`.
It directly evaluates dense Kronecker normal equations with a bordered
solve for equality restrictions. The [Rust cases](../systems.rs)
compare finite outputs to fixed constants with 2e-10 absolute tolerance.
This covers roundoff in two distinct factorization paths and a 1e-12
stopping rule for iterated SUR, with no sampling error.

- Eight rows and two equations, two columns each. Pilot fits are
  unrestricted equation-wise OLS or 2SLS. Structural residual products
  use divisor 8. The reported estimation weight and the final error
  covariance are distinct.
- Identical designs reproduce equation-wise OLS. For the first slope,
  centered cross-products are 40.5 and 42 so the coefficient is 27/28.
- Compare single-update SUR, iterated SUR, equal-slope SUR, common
  instruments and distinct instrument blocks. An additional iterated
  fit fixes the slope difference at 0.5 and intercept sum at 7. The
  independent reference needs 103 updates to reach tolerance. Test row alignment,
  singular design or residual covariance, unsupported instruments,
  infeasible restrictions and forced nonconvergence.
- McElroy R² centers each outcome separately. It uses the final structural
  residual covariance, as does the SUR Gaussian log likelihood. The
  projected-design three-stage solve assumes exogeneity of every
  instrument for every equation and orthogonality to other equations’
  first-stage errors. Separate blocks alone cannot guarantee
  consistency if only within-equation orthogonality holds. See
  [Henningsen and Hamann, section 2](https://cran.rstudio.com/web/packages/systemfit/vignettes/systemfit.pdf)
  for the GLS and alternative GMM conventions.
- For the four-row host example each intercept is the mean of the values
  1–4, hence 2.5. With constant outcomes 0.1 and 0.2 on six rows and
  separate first- and second-row indicator regressors, four of five
  nonzero pilot residuals overlap. Whitening subtracts four fifths of
  each outcome at its indicator, giving coefficients 0.02 and 0.04.
  The centered sum of squares is zero.

## Direct checks in R

The seven dense reference solutions also agreed within 2e-10 with
`nlme::gls` for coefficients and coefficient covariance at the last
weight matrix. This checks the GLS solve separately from weight estimation.
The external call takes known row variances and fixed within-row correlation
for the two stacked equations. It eliminates constraints by substitution.
With a fixed unit residual scale, nlme's ML display still applies an extra
N/(N−p) multiplier to coefficient covariance, where N counts stacked
outcomes. The REML display retains the fixed covariance scale. The identical
designs also matched the two ordinary `lm` regressions directly.

## Direct checks in Julia

The [pinned Julia 1.13.5 study](../../../../goldens/data/econ/julia/empirical_check.jl) calls
[estimate_sur](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/systems/sur.jl)
and [estimate_3sls](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/regression/systems/threesls.jl).
Reproduce it with `mise run --tool julia@1.13.5 econ-julia-test --stage 8`.
Both the R worksheet and Julia study ran on 29 December 2026.

For single-update, identical-design, equal-slope and unrestricted iterated
SUR, and both 3SLS designs, all four coefficients, the full 4×4
coefficient covariance and the 2×2 estimation covariance agreed with
the fixed R controls within 2e−10. The supply residuals matched in both
3SLS fits. Julia warned about weak instruments in the common design.
R's `summary(lm(w ~ a + b))$fstatistic` gives 2.98933 on 2 and 5 degrees
of freedom. Agreement on this example does not establish strong
identification.

For one update, Julia retains the pilot covariance in McElroy R² and
the SUR log likelihood. The worksheet and Quant recompute that matrix
from final structural residuals. Both diagnostics agree for identical
designs and unrestricted iterated SUR. The latter took 32 updates in
Julia with an absolute maximum step threshold, compared with 30 for
the relative criterion in R. Both used 1e−12.

| Design | Julia R² | R reference R² | Julia log likelihood | R reference log likelihood |
| --- | ---: | ---: | ---: | ---: |
| Single-update SUR | 0.70558146 | 0.68978149 | −26.48114055 | −26.34197465 |
| Equal slopes | 0.69767377 | 0.68262664 | −26.48114055 | −26.53985072 |
| Common instruments | 0.68295440 | 0.66202841 | — | — |
| Distinct instruments | 0.69516660 | 0.67410253 | — | — |
| Iterated affine SUR | 0.53145222 | 0.60814155 | −26.31718049 | −29.12702256 |

For the affine case, Julia performs 32 unrestricted updates and then
imposes both restrictions once. Its reported covariance of equation
errors still matches the unrestricted R fit. The demand and supply
coefficient pairs are (4.20253545, 1.14220126) and (2.79746455, 0.64220126).
R and Quant impose the restrictions at every step. R reaches
(4.26254424, 1.17475213) and (2.73745576, 0.67475213) after 103 updates.
The demand intercept variance is 0.07046248 in Julia and 0.11379632 in R.
The study reports this difference separately from the six matched fits.

Julia warns and returns first-update coefficients when the unrestricted
iteration budget is one. Quant returns an error. Julia rejects unequal
row counts, a restriction of the wrong width, too few instruments and
a single matrix passed in per-equation mode. Both an orthogonal excluded
instrument and duplicated constant instruments raise `IdentificationError`.

## External replay

Append `--systemfit` to the generator command for coefficient and
covariance comparisons against the [R package](https://cran.r-project.org/web/packages/systemfit/refman/systemfit.html).
Select `methodResidCov = "noDfCor"`, `residCovRestricted = FALSE` and
`method3sls = "GLS"`. The package checks a Euclidean relative change,
while Quant checks the largest absolute step relative to the previous
coefficient infinity norm with a unit floor. Compare converged estimates
at a common tight tolerance. The [R source replay](2026-12-29-stage8-10.md#r-references)
matched the selected coefficients and SUR covariance row. The full
installed-package comparison remains open.
