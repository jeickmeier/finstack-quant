# Statistical identification controls

D067 and D068, E088 and E090, stage 9.7. Scope follows the
[pinned heteroskedastic](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/multivariate/svar_heteroskedastic.md)
and [non-Gaussian](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/multivariate/svar_nongaussian.md)
public descriptions. R controls were prepared offline with base R 4.6.1 in
[separation.R](separation.R). No engine output sets an expectation.

## Fixed controls and conventions

Center fitted innovations once and use the sample size divisor. Apply the
inverse lower Cholesky matrix of the centered second moments. Rows are
dates. Impact and unmixing matrices map between structural and original
units, with directions identified only up to permutation and sign unless
the marginal assumptions distinguish them. Use zero-based indices. The
identity is always the first start. Additional starts use PCG64 stream zero
with seed 97 to generate ordered plane rotations.

- Independent factorial data have x equal to −1 and 1 against each of
  y equal to −2, 0, 0 and 2. They give zero distance covariance, kernel
  discrepancy and empirical CDF discrepancy. Marginal Jarque–Bera statistics
  are 4/3 and 1/3. Mix to rows (2x + y/2, −x + y) for impact columns
  (2, −1) and (1/√2, √2). Nonzero fourth cumulants identify these columns.
  At lag four, the first component reverses and the second repeats.
  Compare impact to 1e−8, exact independence objectives to 1e−11 and
  discrete counts exactly. Permutation tests condition on supplied shocks,
  use exchangeability and include ties and the original observation.
- Two equally sized external regimes cross both signs at absolute values
  (1, 2) and (2, 1), so each pooled variance is 2.5. Profiles are (0.4, 1.6)
  and (1.6, 0.4). Logistic state weights of 1/4 and 3/4 give (0.7, 1.3)
  and its reverse. A centered path of −1 then 1 gives moments 0.6 and −0.6.
  Repeating the regimes eight dates later with orthogonal cross-product signs
  gives Lewis diagonal lag-product covariance 0.36, cross covariance −0.36.
  Compare moments and impact to 1e−10. Conditional on Gaussian components
  and a fixed rotation, log variance ratio differences have variance 4/n
  per regime. The two-regime Wald statistic is 2 log(4)² with one degree
  of freedom. Compare conditional tests to 1e−9. Distinctness uses numerical
  separation, independently of this conditional reference distribution.
- The independent Cartesian product of a = (−2, −1, −1, −1, 0, 0, 1, 4)
  and −a gives 64 centered observations. Each variance is 3 and the
  structural impact √3 I satisfies all population moment restrictions
  exactly. Two-step Lanne–Luoto uses five moments and four parameters.
  The Wald sandwich variance of the first standardized loading is
  0.009939675487822779 by direct differentiation in R. The efficient
  overidentification statistic is zero on one degree of freedom.
  Compare moment estimates to 1e−7 and criteria to 1e−10.
- On these same 64 points, independence gives stationary diagonal
  likelihood solutions. R optimizes the two raw scale parameters separately
  and checks the full Hessian is positive definite. Compare impact,
  negative log likelihood and inverse observed information to 2e−6,
  allowing for numeric gradients and finite-difference curvature.
  Shape inputs are fixed for these controls. Likelihood covariance uses
  shock-major linear forms on whitened coordinates. Optional joint shape
  optimization uses log(df − 2), unconstrained skew shapes, logit mixture
  probabilities and log(scale ratio − 1).

## Methods and limits

[Hyvärinen (1999)](https://doi.org/10.1109/72.761722) motivates symmetric
FastICA. JADE uses all fourth-cumulant slices, SOBI uses symmetrized lag
covariances, and both share Jacobi plane sweeps. Independence estimates
minimize V-statistics with deterministic angular search. The CDF statistic
integrates the squared discrepancy over the empirical joint distribution.
[Pfister et al. (2018)](https://doi.org/10.1111/rssb.12235) describes dHSIC.
The Gaussian count is a Holm-adjusted marginal Jarque–Bera screen.
Nonrejection alone does not identify a Gaussian subspace.

The [Lanne–Luoto estimator](https://doi.org/10.1080/07350015.2019.1629940)
uses all ordered asymmetric moments E(eᵢ³ eⱼ) and unit covariance.
Higher-moment fits additionally support all mixed third or third and
fourth products with targets 1 for paired squares and 0 otherwise.
Stage-eight GMM supplies centered contemporaneous sandwich inference and
the efficient two-step Hansen test. These fits condition on supplied
innovations, assume independent dates for inference and are local estimates.
[Lewis (2021)](https://www.newyorkfed.org/research/staff_reports/sr871.html)
uses autocovariances of second moments. Logistic weights have caller-fixed
center and slope. Regime weights or log-variance paths may also be supplied
directly. Full Bayesian volatility estimation belongs to stage 10.6.
The [svars package](https://www.jstatsoft.org/article/view/v097i05)
was unavailable in the installed R library, so a direct svars comparison remains open.

Jointly estimating Student degrees of freedom on the Cartesian sample
gives a common degree 3.895832692862498, impact 1.842816317656714 and
negative log likelihood 248.3497034448396 by a profile search in R.
Allow 2e−5 on degree where curvature is flat, 2e−6 on impact and loss.
For logistic scores, direct differentiation of each observation gives
OPG variance 0.01070639054305081 and sandwich variance 0.0144559207795289
with tolerance 2e−6. The script never runs inside tests.

## Volatility integration

The two-state Gaussian Markov proxy has four alternating blocks of four
with centers ±3 and within-state variance 0.025. Even the most extreme
within-state variation of 0.2 leaves each observation over 35 standard
deviations away from the opposite state mean. Smoothed probabilities
therefore assign the blocks to states with absolute error below 1e−8.
The corresponding profiles reproduce the hard-regime values.

The GARCH control uses a fixed 16-date proxy with an interior Gaussian
GARCH(1,1) fit in R. The first log variance is −0.8712177356784599 by
the sample second moment, checked to 1e−10. The final log variance is
−0.9010563351875092 by the constrained optimizer, checked to 1e−5
for differences in optimizers. The first R example is a separate
boundary case and is not the interior control.

For [latent log variance](https://shephard.scholars.harvard.edu/sites/g/files/omnuum7741/files/shephard/files/restud98.pdf),
the Gaussian quasi-likelihood uses the exact mean and variance of a log
chi-square with one degree of freedom. The proxy has absolute value 1
then 2 in four-date blocks. With persistence 0.7 and innovation variance
0.4, dense Gaussian conditioning in R yields the fixed targets checked to
1e−9. These integrations use aligned proxy data and conditional inputs.
They do not jointly estimate a structural VAR and the volatility dynamics.

The initial log-variance control 0.08229601882824018 measures the first
diagonal entry before rotation. It is checked on the production moment
matrix. Time-varying smoothing weights within each block produce the
nonzero off-diagonal −0.01657621197133685. Independently, R constructs
the full matrix with `crossprod` on the raw signed innovations and centered
smoothed log variances, dividing by 8 dates and pooled variance 2.5.
Its symmetric eigendecomposition gives 0.08394882678332517 and
−0.08394882678332527. These are the two returned diagonal profiles
after rotation. Both checks retain the 1e−9 absolute tolerance.
