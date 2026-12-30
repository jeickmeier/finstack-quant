# Instrumental variables · 2026-12-29

S8.2 D006/E107/E111. The estimators follow the
[linearmodels k-class convention](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).
The [R 4.6.1 offline reference](instruments.R), run with
`Rscript --vanilla finstack-quant/econ/tests/reference/instruments.R`, SHA-256
`2b861ead02d8549e8be053c34cb17d43375d7ded21615d81dcdc7ece1cc7b6d3`,
uses QR projections, ordinary eigenvalues of dense solved products and
normal equations. [Rust tests](../instruments.rs) allow 2e-10 absolute
error for roundoff across the independent small matrix solves.

- Sixteen independent rows, intercept, two endogenous columns, three
  excluded instruments. The LIML root compares the joint outcome and
  treatment residual blocks from the intercept and full instrument
  regressions. Fuller subtracts alpha divided by 12 residual degrees of
  freedom. The score map holds kappa fixed, with structural residuals and
  divisor 13 for classical variance or 16/13 correction for HC1.
- Classical first-stage tests use F(3,12). The Cragg–Donald minimum
  eigenvalue uses the residual covariance divided by 12 and normalization
  by three excluded instruments. Sargan uses auxiliary 2SLS residuals
  with chi-square(1) reference. Both assume independent homoskedastic
  errors. No universal weak-instrument decision threshold is implied.
- Schema and host checks use three mutually orthogonal balanced sign
  contrasts Z,U,V of length eight. D = 2Z + U, Y = 3 + 2D + V.
  The first-stage F is 24 and the IV coefficients are (3,2).
  Anderson–Rubin F(1,6) is 19.2 at 0 and 4, zero at 2. With t = 2 − b,
  the F statistic is 24t²/(1+t²). R's `qf(.95,1,6)` gives the two
  endpoints as 2 ± √(Fcrit/(24−Fcrit)). HC1 scales the identical squared
  instrument weights into the same Wald statistic with chi-square(1) law.
- A fourth balanced contrast C = ZU enters both stages of the exactly
  identified case. D = 12 + 10C + 2Z + U, Y = 3 − C/2 + 2D + V.
  The single first-stage F is 20 with five residual degrees of freedom
  and partial R² of 0.8. Exact identification gives the LIML root 1.
- In the disconnected example an additional orthogonal control leaves
  five residual degrees of freedom. D = U, Y = Z + 2U + V/4. Under a
  candidate slope b the F statistic is 5 / ((2−b)² + 1/16).
  R's 95% F critical value gives the two exact finite endpoints.
- For the empty analytic case the outcome and treatment each have a
  separate orthogonal instrument and a distinct quarter-size orthogonal
  residual. The F(2,5) statistic is 40 at every candidate slope.
- The panel case uses the existing two-way orthogonal contrasts with a
  pruned singleton in [scalar IV](../causal/iv.rs). Four retained entity
  clusters give CR0 chi-square(1) of 4/9 at candidate 2.
- In the second panel, dropping the singleton leaves a zero first stage.
  The retained rows have entity sign patterns Z = (1,1,−1,−1),
  U = (1,−1,1,−1), V = (1,−1,−1,1), each multiplied by time (−1,0,1).
  D = U and Y = Z + 2U + V/4. The four independent cluster scores imply
  CR0 variance ((2−b)² + 1/16)/4 on the excluded instrument coefficient of
  one, giving chi-square 64 at b = 2 and 64/17 at 1 and 3.

## Verification

The nine Rust cases passed in the scoped development build. The installed
Python extension and Node WASM facade also reproduced the two-treatment
LIML and Fuller roots, Cragg–Donald statistic, Sargan p-value and both
finite boundaries of the disconnected analytic set within 2e-10. The
outer endpoints were absent on both hosts. The pinned Julia comparison
and release-build measurements remain unverified.
