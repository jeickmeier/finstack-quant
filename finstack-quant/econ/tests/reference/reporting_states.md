# State and component report controls

The report tests call the production estimators. Their numeric controls below
were prepared independently. The absolute tolerance is 1e-9 for normal
quantiles, filtering and singular vectors, with separate optimization
tolerances for switching regression.

## Local level with a missing date

Use the scalar example in [linear_states.md](linear_states.md). Prior variance
one and observation variance three give gain 1/4 at the reading of four. The
posterior mean is one and the variance is 3/4. A missing date and a forecast
step each add 1/4 to the state variance. The next measurement therefore has
variance 4.25, including its own shock. The missing date contributes zero
to log likelihood. Independent base R controls are
`dnorm(4, 0, 2, log = TRUE)` and `qnorm(c(.16, .84), 1, sqrt(4.25))`.

## Two measurements and two horizons

One unobserved date leaves the initial variance one unchanged. The next
two states have variances two and three. Loadings (1, 2) and independent
measurement variances (3, 4) give predictive variances (5, 12) and (6, 16).
The two-sided 95% Bonferroni family has four cells. Base R gives the first
lower and last upper endpoint with `qnorm(.00625, 1, sqrt(5))` and
`qnorm(.99375, -2, 4)`.

## Two-state regression

Use the independent statsmodels MarkovRegression control and absolute
tolerances in [fit.rs](../fit.rs), test
`gaussian_regimes_match_stationary_markov_regression`. Only the first 24
outcomes enter estimation. Append two holdout dates to check sample
selection. Two intercepts, two variances and two free transition
probabilities give six parameters under stationary initialization. At
log likelihood −67.37583738139641 this gives AIC 146.75167476279282
and BIC 153.81999774488048. Their 2e-8 tolerances follow the factor of
two on the log likelihood.

## One principal component

The three centered rows are −(1, 2), zero and (1, 2). The unique unit
axis with positive largest loading is (1, 2) divided by the square root
of five. The first score is minus the square root of five. Reconstruction
is exact and the residuals are zero.
