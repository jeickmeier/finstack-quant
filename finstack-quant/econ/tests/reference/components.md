# Gaussian component estimation · 2026-12-29

Stage 10.1 D083, the estimation part of E086. The public comparison
inventory is MacroEconometricModels.jl 2.1.0 at revision
`6df1a43128650bef96b84d5391a6262bd93b30b9`. These controls establish
the stated likelihood and moment conventions independently of that package.

## Statistical contract

`components` estimates the Gaussian linear systems in `linear_states`
by maximizing the prediction-error likelihood. As in Harvey,
*Forecasting, Structural Time Series Models and the Kalman Filter*
(1989), the innovations are one-step forecast errors. Predicted moments
at the first measurement equal the selected prior. Conditional state
and observation forecasts use the fitted parameters. All variances are
in squared units per period. Known predictor rows are supplied for every
sample and forecast date, including dates with missing responses.
A null measurement skips the update and advances state time.

A local level is a random walk. A local linear trend adds the previous
slope to each new level and takes the slope itself as a random walk.
A drifting regression uses one such walk per coefficient. The built-in
models estimate the measurement variance and every strictly positive
starting process variance. Zero process variances remain fixed.
Supplying explicit parameter mappings replaces this automatic selection.

A custom system uses the same dated loadings, prior policy, shock timing
and missing-cell mask as the filter. For each free scalar, one or more
flat row-major entries receive affine functions of that scalar. Covariance
updates also set the transpose. Each entry can be assigned only once.
A single free parameter may also update loadings on forecast rows.
Parameters must have an effect on the observed sample.

The shared BFGS implementation uses at most 300 iterations and 32 free
scalars. The observed scalar count after integrating flat initial effects
must exceed the parameter count. Optimization minimizes average negative
log likelihood on transformed coordinates. A one-sided bound uses squared
distance, a two-sided interval uses squared sine, and an unbounded value
uses a centered affine transform. Invalid systems are infeasible trials.
The cost of each likelihood evaluation counts toward the common work
limit. The full smoother replays the optimum and verifies the likelihood.

The returned scores differentiate average log likelihood in the original
units. Independent centered differences use an initial step of 0.0001
times the parameter scale. At an endpoint, a second-order inward
difference estimates the derivative and only feasible improvement counts
toward the projected score. The largest absolute scaled projected score
must be at most 0.00001. Interior directions require positive curvature
of the loss, with the diagonal-normalized observed information remaining
positive definite after subtracting 0.000001 from every diagonal.
Results describe a local optimum conditional on the chosen starting values
and parameterization. Nonlinear restrictions beyond fixed affine entries
and interval bounds need a different parameterization. No standard errors
or parameter uncertainty in the forecasts are inferred.

## Independent controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/components.R`
from the repository root with base R 4.6.1. The script constructs the
dense joint covariance of measurements, solves the Gaussian likelihood
using an analytic gradient on log variances and conditions future rows
by a Schur complement. This route never calls a state filter or the
Rust estimator. The Rust integration tests use fixed inputs and expected
numbers. The R script runs only when reproducing the reference offline.

For zero-based dates i and j, the unit random walk covariance contribution
is min(i, j). For the trend, the slope innovation at date j contributes
max(i − j − 1, 0) to the level at date i. The initial level and slope have
independent unit variances. In the drifting regression each walk covariance
is multiplied by its own predictor outer product. The trend and regression
samples are the first 40 measurements of two 42-date Gaussian draws from
seed 844, rounded to hundredths. The trend omits observations 7 and 18
from the joint likelihood while retaining the original calendar.

| Model | Contributions | Estimates in parameter order | Total log likelihood |
| --- | ---: | --- | ---: |
| Local level | 14 | 0.72538892, 0.78082929 | −24.23050498 |
| Trend | 38 | 0.25052206, 0.78549522, 0.00842043 | −61.72123763 |
| Drifting intercept and slope | 40 | 0.22161163, 0.43478500, 0.05021502 | −61.37391993 |
| Diffuse constant level | 13 | 4.58686813 | −29.66651313 |
| Stationary correlated system | 14 | 3.40625, 2.36332341 | −26.85394373 |
| Affine observation path | 4 | 2.18 | −4.19925413 |

Integrating out a diffuse constant gives the ordinary sample variance and
a log determinant adjustment of log(n) in the negative twice log likelihood.
For the stationary custom model the transition is 0.5. A common multiplier
scales process variance 0.75, measurement variance 0.5 and contemporaneous
shock covariance 0.25. The process shock enters the following state, giving
unit-scale measurement covariance 1.5 times 0.5 to the absolute lag power.
Generalized least squares identifies the intercept and residual quadratic
form divided by 14 identifies the scale. An independent bivariate case
checks mirrored covariance assignments. A deterministic unit state with
dated affine loadings reduces to a regression with a known intercept.

The bound cases use six alternating measurements, a constant state and
prior variance one. With magnitude 0.25 and a measurement variance floor
of 0.5, the average score at the floor is −0.72115385. For magnitude two
and a ceiling of 0.5, the score at the ceiling is 7.15384615. Both point
out of the feasible interval and give projected scores of zero. A model
with independent white state and observation disturbances can identify
only the sum of their variances, so estimating both must fail. Additional
tests reject missing forecast rows, flat likelihoods, duplicate and
inactive targets, invalid dimensions, invalid priors, impossible bounds
and excessive workspace.

Comparisons use absolute tolerances of 0.00002 in estimated parameters,
forecast moments and numerical scores, and 0.0000001 in total log
likelihood. These allow for the different optimization coordinates and
numerical differentiation. The likelihood is second-order insensitive to
small interior parameter errors. Counts and endpoint assignments are exact.
