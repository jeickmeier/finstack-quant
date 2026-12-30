# Conditional volatility · 2026-12-29

Quant 0.11.0 development, Stage 10.5, D091, D092, D094 and E092.
The frozen reference is MacroEconometricModels.jl 2.1.0 revision
`6df1a43128650bef96b84d5391a6262bd93b30b9`. The inventory sets scope.

## Controls specified before implementation

Use the hand example with h = 2, residual 3, intercept 0.2, shock
loading 0.1 and lagged variance loading 0.7. Expected forecasts are
2.5 and 2.2. Check zero news (1.6), negative news (2.5), integrated
boundaries, invalid initial variance, failed fits and lag alignment.
Check fixed recursions and unit-variance densities with independent R
references and the existing saved arch suite. Direct tolerance is 1e−9
on ordinary cases, 1e−6 for optimizer estimates and 1e−4 for numerical
curvature. Simulation checks use predeclared bounds or replay.

## Scope and methods

The univariate part of E092 covers the three documentation rows above.
The `conditional_variance` entry point accepts either fixed dynamics or a
joint conditional maximum likelihood fit. Dated observations advance one
model step each. The first supplied variance and component level are fixed,
and the first return contributes to the likelihood. Earlier missing squares
use that initial variance. Signed effects use symmetry and power effects
use the corresponding unit-innovation moment. News replaces only the last
residual. All output variances use squared input units.

* D091 uses [Bollerslev's GARCH recursion](https://public.econ.duke.edu/~boller/Published_Papers/joe_86.pdf).
  ARCH has no variance lags. Each loading array starts at lag one. Stationary
  linear models require persistence below one. IGARCH uses beta = 1 − alpha.
  Student shocks have variance one for nu > 2. The generalized-error density
  has exponent s and scale sqrt(Gamma(1/s) / Gamma(3/s)).
* D092 follows the [tsgarch model equations](https://cran.r-project.org/web/packages/tsgarch/vignettes/garch_models.pdf).
  GJR adds gamma to the negative-shock coefficient. EGARCH uses alpha on
  centered absolute standardized shocks and gamma on signed shocks.
  APARCH raises volatility and asymmetrically transformed residuals to
  delta. Its persistence uses the full absolute moment under the chosen
  density. Component GARCH separates permanent and transitory variances,
  with permanent persistence above the transitory persistence.
* D094 uses the [arch FIGARCH expansion](https://arch.readthedocs.io/en/stable/univariate/generated/arch.univariate.FIGARCH.html)
  and the [Bollerslev–Mikkelsen log variance convention](https://www.imes.boj.or.jp/research/papers/japanese/06-J-13.pdf#page=27).
  The FIGARCH intercept is divided by 1 − beta in the ARCH expansion.
  FIEGARCH applies (1 − L)^(−d) to the lagged shock function and applies
  the AR recurrence to log variance centered about omega. Truncation counts
  shock lags in both cases. There is no weight renormalization. Estimating
  these models requires at least three and two lags respectively.

Linear forecasts integrate missing innovations recursively. Exponential
models accumulate the shock impulse responses and integrate their
exponentials. Gaussian and Laplace moments are analytic. Divergent moments
yield null from the affected horizon onward. Other finite moments and
nonquadratic APARCH use seeded independent PCG64 streams. One-step
forecasts are deterministic. The APARCH two-step check uses 8192 paths,
seed 42 and absolute tolerance 0.02 around the direct Gaussian integral.
This bound is conservative for the conditional scale in the worksheet.

## Inference and evidence

The estimator minimizes mean negative conditional log likelihood using
the shared bounded-iteration BFGS routine. Free positive parameters
use logarithms, interval parameters use logits and remaining joint
restrictions are enforced during likelihood evaluation. Invalid starts
and likelihood failures surface as errors. Bidirectional admissible
coefficient probes check whether the final objective can be improved.
Observed information uses central second differences of individual
log likelihoods with step 0.0001 on transformed coordinates. Jacobians
restore the original units. The sandwich uses the sum of per-observation
score outer products, without a degrees-of-freedom adjustment. Near a
boundary or with inadequate curvature the fit can omit inference with
a warning. The [Hansen–Nyblom statistics](https://users.ssc.wisc.edu/~behansen/papers/jpm_92.pdf#page=5)
use cumulative centered score paths and uncentered score information.
These are statistics only. Their limiting law is nonstandard. The
[Engle–Ng sign and size bias test](https://rdrr.io/cran/tstests/f/inst/doc/tstest_introduction.Rmd)
uses the existing joint LM test with one lag on standardized innovations.

Run `Rscript --vanilla tests/reference/conditional_variance.R` from the Econ
crate for the independent worksheet. R 4.6.1 and jsonlite 2.0.0 were used.
The worksheet reads the existing 400-return arch fixture, generates the
separate 400-return component sample and prints reference values. Tests
consume fixed inputs and fixed numerical expectations only.

* Hand recursions use absolute tolerance 1e−12. Fixed R paths, density
  log likelihoods and quadrature forecasts use 1e−9. Independent fractional
  controls use generalized binomial coefficients and polynomial convolution.
* `volatility.py` and `volatility.json` supply four matched arch 9.0.0
  and SciPy SLSQP references with fixed initial variance, fitted constant
  mean and unit-variance shocks. EGARCH uses distribution-specific
  centering. Compare maximized likelihood within 1e−6, parameters and
  selected variances within 1e−4, and Student shape within 1e−3 as in
  the existing volatility controls at this parameter scale.
* The R Gaussian ARCH fit uses analytic scores and L-BFGS-B. Compare
  estimates, log likelihood and both covariance matrices within 1e−6.
  Stability statistics and the auxiliary regression use 1e−4. The other
  R fits use BFGS directly in natural units, a 1e−6 derivative increment,
  relative stopping tolerance 1e−14 and a positive Hessian check. These
  cover estimated generalized-error shape, GJR, APARCH, FIGARCH and
  FIEGARCH with fixed mean 0.13. Separate zero-mean IGARCH and component
  controls use R seed 66, first permanent and total variance one.
  Compare likelihood within 1e−6 and the joint dynamic coefficients
  within 1e−4 given their conditioning.
* Coverage is for the matched conventions above. No Julia runtime
  comparison is claimed. Finite truncation, nonlinear Monte Carlo error
  and local likelihood maxima remain material modeling choices.
  GARCH-MIDAS and multivariate models have separate evidence.

### Reference fingerprints

SHA-256 digests of the independent inputs and worksheet follow.

| File | SHA-256 |
| --- | --- |
| `volatility.json` | `d1493c4e49594482edcc11b261e245c186c4769ac9afaf47b7f8a23e7265a4a8` |
| `conditional_variance.R` | `ff8b98d5b71183aa552e715350d062b45d7c481796a08ceceebea64894a1aeb3` |
| `conditional_variance_returns.txt` | `1177ca63e454b63e4b42ffe57094a16d708be17784d935056d5744cee0115cba` |
