# Gaussian rank and structural error correction

Stage 9.5 D056–D058, E044, E054, E056. The result, forecast, catalogue
and critical-value controls also contribute to E041, E067, D181, D184 and
M001. Development version 0.11.0, 2026-12-29.
Scope follows the MacroEconometricModels.jl 2.1.0 inventory at revision
`6df1a43128650bef96b84d5391a6262bd93b30b9`.

## Controls declared before implementation

Use the original twelve paired levels in the existing Johansen test, ordered
y then x. With two level lags the common sample contains ten dates and one
lagged difference. The constant is unrestricted in the main control. Fit
rank one conditionally even if the sequential decision differs. Normalize
the leading y coefficient to one. Compare the invariant product, orthogonal
projector, ML residual covariance, restriction likelihood ratios, conditional
Granger test and forecasts with independent dense base R projections.
Exercise all five deterministic cases, ranks zero through two, singular and
conflicting restrictions. Use 2e−10 absolute tolerance for these small
systems to allow dense solves versus scaled SVD, and exact decision and
shape checks.

Order structural shocks permanent first, transitory second. For the two
series, take a positive first coordinate in the adjustment complement.
Use a unit innovation covariance, with a positive-diagonal lower Cholesky
factor on transformed innovations for Gonzalo–Ng. Check both structural
decompositions against external dense calculations and the analytic
zero long-run response of transitory shocks.

[Johansen (1991)](https://doi.org/10.2307/2938278) supplies reduced-rank
Gaussian likelihood. Use the existing MacKinnon–Haug–Michelis five-percent
cutoffs for cases I, III and V. For II and IV use the published
[Osterwald–Lenum (1992)](https://doi.org/10.1111/j.1468-0084.1992.tb00013.x)
five-percent quantiles through eleven trends, as tabulated for
[urca](https://rdrr.io/cran/urca/man/ca.jo.html).
[Gonzalo and Ng (2001)](https://www.columbia.edu/~sn2294/pub/jedc01.pdf)
give the innovation transformation and orthogonalization.

## Independent numerical record

Run `Rscript --vanilla tests/reference/equilibrium.R` from the econ crate.
Base R 4.6.1 evaluated the dense canonical pencil with `solve`, `eigen`,
QR least squares, determinant likelihood ratios and nested `anova` tests.
The offline script SHA-256 is
`f32135c3ab3e66489241c17d551fc6ba26da5fa2316b7fe76e9646716cb451cc`.
The integration tests contain fixed inputs and outputs. They do not run R.

| Case | Terms inside the relation | Terms outside | Trace at rank zero | Largest root statistic |
| --- | --- | --- | ---: | ---: |
| I | None | None | 6.1436612901 | 5.4090288602 |
| II | Constant | None | 10.8437755964 | 7.9838705590 |
| III | None | Constant | 8.6845924155 | 7.9756848109 |
| IV | Trend | Constant | 12.8901370797 | 7.9776497903 |
| V | None | Constant and trend | 12.4835864745 | 7.5776619003 |

Time equals one at the first supplied observation. Case IV uses the date
of the change. A one-period shift in this trend transfers into the free
constant. Each sequential test stops at its first retained null before
restrictions are imposed. Both select rank zero on the twelve-date control.
Fixing case III at rank one produces first and second level forecasts
(8.5326131331, 8.4925649887) and (8.2386375774, 7.0750128873).
Independent direct change recursion and the converted VAR agree to
roundoff. The two alternative normalizations give the same projection,
level product and forecasts.

At full rank direct level VAR estimation gives largest companion modulus
0.8717448719. Replacing the final y by 19 moves it to 1.5729159066,
which withholds forecasts and prevents structural estimation. At rank
zero with one level lag and no deterministic term the driftless forecast
remains at the last supplied level.

The 48-date archive in [correction.R](correction.R) uses urca 1.3-4,
`ca.jo` with `ecdet="none"`, order two and `spec="transitory"`, then
`cajorls` at rank one. The existing `joint_forecast_matches_urca_and_statsmodels`
control records its estimates and the statsmodels 0.15.0 forecast comparison.
The independent R script converts the archived vectors to their projector
and product offline, and separately solves the same sample by dense linear
algebra. Both give projector entry (2,2) 0.7930484704 and product entry
(1,2) 3.8189087306. Tests compare the invariant matrices, lag coefficients,
root modulus and forecasts to these fixed references. The optional
`--urca` run for the twelve-date case needs an installed urca package.
The [urca source replay](../../../../goldens/data/econ/stage9_packages.md) matched both statistics
in all three deterministic cases. The [pinned Julia study](../../../../goldens/data/econ/julia/series.md)
checks a separate quarterly rank-one VECM forecast.

## Restrictions and structural controls

The adjustment and cointegration restrictions specify common column spaces
A and H. Conditioning on innovations orthogonal to A allows correlated
errors. The joint LR test uses rank times the total omitted dimensions as
degrees of freedom. The zero first adjustment row and fixed spread y minus
x give LR 4.6750349711 on two degrees of freedom. Separate weak exogeneity
tests compare each adjustment-row exclusion to the unrestricted rank-one
system. Conditional Granger comparisons release adjustment restrictions
while holding beta fixed. Excluding lagged y changes from the x equation
gives F 0.0403672596. Adding the lagged y level gives F 9.8634622013.
These F probabilities condition on the selected relation.

For the three-series sample at rank two, restrict the spread space to
zero-sum portfolios and the adjustment space to exclude z. Independent
regressions on y minus z and x minus z conditional on the change in z
give a joint LR of 20.9421759794 on four degrees of freedom. The Rust
control supplies different bases and normalizes on x and z, then checks
the invariant level product and projector. A second restricted space
has dependent normalization rows and must fail.

KPSW orders common trends by the first independent long-run response
rows and orthogonalizes the transitory shocks on impact. The independent
two-series control factors the long-run covariance directly. Gonzalo–Ng
first transforms innovations to the ordered adjustment complement and
spread. Its permanent long-run response is (0.9300241688, 0.6839047734)
and the transitory column vanishes. The first forecast variance share for
the permanent shock in y is 0.8265577752. Initial conditions, deterministic
increments and structural contributions are checked separately against R.
Reconstruction uses actual levels on all ten retained dates, numbered
zero through nine. Responses start at impact and variance fractions
at one step, accumulated through the preceding response.

The structural three-series control uses one level lag, case I and
rank one. Seed 42 selects an admissible orthogonal rotation
within each shock block. The long-run zero on the third response to
shock two and the impact zero on the first response to that shock
each identify a different direction. The independent R controls recover
these directions by covariance subtraction. Imposing both is infeasible.
Custom output represents one admissible rotation where directions are
underidentified. Invalid ranks, singular pivots, deficient restriction
bases and excessive horizons are rejected.
