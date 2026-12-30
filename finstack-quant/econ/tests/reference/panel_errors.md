# Panel dependence and transformed instrumental variables

## Controls specified before implementation

Stage 8.4, D010–D012 and E083. Compare small original panels to dense base
R matrix calculations prepared separately from test execution. Require
absolute error at most 2e−10 for coefficients and covariance entries. Check
sample identifiers, counts, rejected designs and ordering exactly.

- Estimate unweighted pooled OLS or absorb entity and optionally time effects.
  Use Driscoll–Kraay with HC0 scaling on date sums of the influence rows and
  a Bartlett or Parzen window at exact integer lags. Check the covariance
  against a dense cross-observation kernel on the date differences.
- For panel-corrected standard errors, estimate contemporaneous residual
  second moments on dates shared by each pair or dates shared by all units.
  Require two observations per estimated moment. The sandwich uses every
  retained observation. Check both rules against dense calendar blocks.
- For feasible Prais–Winsten regress residuals on their own exact lag without
  an intercept, pooled or by unit. Apply one AR correction to all columns,
  including any intercept. Restart at every gap with the stationary scaling.
  Reject unsupported or nonstationary estimates.
- For first-difference 2SLS difference every column over adjacent dates
  only. For error components use within and between instruments. For
  Hausman–Taylor use deviations of every varying regressor and means of
  exogenous regressors, including exogenous invariant variables. Use the
  inverse square root of the one-way random intercept covariance on the
  structural equation and instruments, omitting the common scalar. Compare
  supplied variance ratios to dense projection and exercise feasible
  estimation separately. Report CR1 by entity using structural residuals.
  No inference accounts for estimation of the pilot AR or variance ratio.

[Panel estimation conventions](https://support.sas.com/documentation/onlinedoc/ets/142/panel.pdf),
[Hausman–Taylor instruments](https://mpra.ub.uni-muenchen.de/12245/1/MPRA_paper_12245.pdf)
and [Prais–Winsten options](https://www.quantargo.com/help/r/latest/packages/panelAR/0.1/panelAR)
inform the transformations. The reference environment has base R 4.6.1.

## Reference results

Quant 0.11.0 development, against the method inventory for
MacroEconometricModels.jl 2.1.0, revision
`6df1a43128650bef96b84d5391a6262bd93b30b9`. The cases address the
dependence corrections in D010 and E083 and the panel transformations
in D011. D012 specification tests have a separate owner.

Run `Rscript --vanilla finstack-quant/econ/tests/reference/panel_errors.R`
from the workspace root. The [offline reference](panel_errors.R) uses
explicit dummy columns and observation-by-observation dense matrices.
The [Rust tests](../panel_errors.rs) contain the original data and
fixed reference numbers. The absolute tolerance allows for dense normal
equations in R versus orthogonal projections in Quant, including two
successive projections in the variance pilot. All cases are deterministic.

| Data and method | Slope | Slope variance |
| --- | ---: | ---: |
| Three units on 1, 2, 4, pooled Bartlett 1 | 1.5555555556 | 0.0030923735 |
| Same dates, unit effects, Bartlett 1 | 0.9268292683 | 0.0255092345 |
| Same dates, pooled, complete PCSE | 1.5555555556 | 0.1014136565 |
| Ragged five-date panel, Bartlett 1 | 1.5196850394 | 0.0172896520 |
| Ragged, Parzen 2 | 1.5196850394 | 0.0145384280 |
| Ragged, pairwise PCSE | 1.5196850394 | 0.1006278768 |
| Ragged, complete PCSE | 1.5196850394 | 0.0250206350 |
| Ragged, common AR and pairwise PCSE | 1.6735154826 | 0.0580466178 |
| Second ragged outcome, individual AR and pairwise PCSE | 1.9453629545 | 0.0562298842 |
| Three units on 1, 2, 4, first-difference IV | 1.6153846154 | 0.1257308918 |
| Seventeen rows, Hausman–Taylor, ratio 0.75, slope on d | 1.0980944713 | 0.0238414283 |
| Same rows, error components, ratio 0.75, slope on d | 0.8905184953 | 0.0842625835 |
| Second outcome, estimated ratio 0.6477574953, slope on d | 0.2700707589 | 0.3194548083 |

For the hand check each entity contributes one difference. The changes
in y are 3, 3, 4, in x are 2, 1, 3 and in z are 1, 2, 3. The IV slope is
21/13. For the pooled fit the centered cross products give 14/9 for
the slope and −8/27 for the intercept. These are the two host examples.

The ragged panel has four observations per entity, three shared dates
for every distinct pair and two dates common to all three. It supplies
2, 3 and 2 exact AR pairs. The pooled lag estimate is −0.6260113046.
The first unit's individual estimate exceeds one and must fail. The
second outcome yields stationary coefficients for all three units.
Pairwise residual moments need not form a positive semidefinite matrix.
Quant validates the resulting coefficient covariance and never clips
a negative eigenvalue.

For the level IV cases define P as the projection on entity dummies and
Q as its complement. The dense Hausman–Taylor instrument matrix has
columns 1, v, Qx, Qd, Px. The error-components matrix has columns
1, h, v, Qx, Px, Qz, Pz. In each case the GLS transformation scales
the mean of entity i by 1/√(1 + Tᵢ × variance ratio). Quant spans
the same space with the included exogenous controls and the reported
extra instruments. Clustered covariance uses G/(G−1) × (N−1)/(N−K)
on structural residuals. Wald tests condition on the transformations.
There is no weak-instrument correction to those tests.

## Published plm comparison

The [reported Grunfeld example](https://metricgate.com/docs/driscoll-kraay-standard-errors/)
uses plm and sandwich in R. The [shared public-domain input](static_panel.md)
has twenty annual observations on each of ten firms. Regress investment
on value and capital with entity effects and use Bartlett weights through
lag two. The published slopes are 0.110124 and 0.310065 with respective
standard errors 0.017686 and 0.034820. An independent dense regression
with ten dummies in base R gave 0.1101238041 and 0.3100653413 with HC0
errors 0.0176860327 and 0.0348201469. The test compares all four numbers
to the published table at half the last printed decimal, 5e−7. This
external comparison does not identify the version of plm used there.

## Verification

Base R 4.6.1 reproduced the numbers above. All nine Rust tests in
`panel_errors` passed, including Grunfeld, both overlap modes, common
and unit AR, all three IV estimators, rank checks and invalid inputs.

Manual calls to the editable Python 3.14.9 extension and the Node
24.14.0 web facade agreed with the R targets for the two host examples,
Grunfeld, both ragged overlap rules, common and individual AR, Parzen
lag two, Hausman–Taylor and the supplied and estimated ratio
error-components models. The first-difference slope was 1.6153846154
and the Grunfeld standard errors were 0.0176860327 and 0.0348201469
on each host. Python raised ValueError for conflicting within and
intercept choices and for a false invariance label. Node returned
validation errors for nonstationary AR and failed Hausman–Taylor
identification.

On an Apple M5 Max arm64, the 200-row Grunfeld call averaged 0.165 ms
in Python and 0.407 ms in Node, over 200 calls after 20 warmups per
host. Each development build received the same prepared input object
on every call. Timings include conversion and result construction.
The full development WASM file was 195,584,250 bytes. WASM linear
memory was 12,713,984 bytes before and after the timed calls. This
single run does not bound peak workspace or browser cost. Earlier
[Julia observations](../../../../goldens/data/econ/julia/README.md) cover fixed effects and within IV
only. The new transformations need separate Julia measurements.

The second reference run with `--plm` stopped at package loading because
`plm` was unavailable. With plm 2.6-7, compare the complete-panel
[Beck–Katz](https://rdrr.io/cran/plm/man/vcovBK.html) matrix and ragged
[Driscoll–Kraay](https://rdrr.io/cran/plm/man/vcovSCC.html) matrix at
HC0, and the supported first-difference slope, to the corresponding rows
above. No agreement with that package is inferred from the dense checks.

| File | SHA-256 |
| --- | --- |
| panel_errors.R | `1a871805e316af572e8b099bb24d250a0f540789d79650739bbf6eaab9f9a3a5` |
| ../panel_errors.rs | `8cb33f3927ee022d7c096a577c12969e337572177ad88192d8b8baaa43cb889e` |
| static_panel_grunfeld.json | `c55be55e831940055a633352b8308964ed89efd764b8a889eace47fbbdfc531d` |
