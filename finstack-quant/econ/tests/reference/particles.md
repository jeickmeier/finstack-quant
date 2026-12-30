# Structural particle checks

The [integration cases](../structural/particles.rs) use consecutive scalar
measurements with independent Gaussian noise. Each calibration supplies
a solved pruned policy. The initial level is the steady state plus the
specified deviation. The first measurement follows the first transition.
The filter uses independent standard normal innovations, the requested
common shock scale and systematic resampling. Missing dates have unit
measurement likelihood.

## Fixed references

The following controls were prepared independently in R 4.6.1 before
running the production tests. The linear case starts from known zero.
The state follows a Gaussian autoregression with slope 0.8 and innovation
standard deviation 0.3. The observation standard deviation is 0.4.
The scalar Kalman recursion gives these reference values.

| Date | Observation | Predicted level | Filtered level | Cumulative log likelihood |
| --- | ---: | ---: | ---: | ---: |
| 1 | 0.2 | 0 | 0.072 | −0.30579135264472745 |
| 2 | Missing | 0.0576 | 0.0576 | −0.30579135264472745 |
| 3 | −0.1 | 0.04608 | −0.029428451619261477 | −0.7044187413174111 |

The filter uses 16,384 draws with seed 1729. The absolute Monte Carlo
allowances are 0.015 for levels and 0.025 for log likelihood. The level
allowance is over four times the largest predictive standard deviation
divided by the square root of the draw count. The density allowance
allows additional variation from two weighted updates. These are
single-seed regression checks. They do not estimate coverage.

A second-order deterministic example starts at one. The transition
has linear coefficient 0.8 and quadratic coefficient 0.1. The first
level is 0.9. For measurement 0.6, R's
`dnorm(0.6, 0.9, 0.4, log = TRUE)` gives −0.2838978013305179.

For exact marginalization, remove process noise and start both policies
at one. Prior masses 0.6 and 0.4 correspond to slopes 0.8 and 0.4.
The middle observation is missing. R's normal density on the two
observed dates gives the following results.

| Slope | Deterministic observed-date means | Log likelihood | Posterior mass |
| --- | --- | ---: | ---: |
| 0.8 | 0.8, 0.512 | −2.3007456026610362 | 0.15697171347193856 |
| 0.4 | 0.4, 0.064 | −0.21434560266103553 | 0.8430282865280614 |

The log of the prior-weighted density is −0.9598815675922757.
The sum of the pointwise smaller prior and posterior masses is
0.5569717134719386. Both chronological and tempered sampling enumerate
the support with four replicas per calibration. A 10% relative ESS
threshold keeps this case free of outer resampling. The absolute
tolerance for deterministic quantities is 1e−12.

## Scope and diagnostics

[SMC²](https://doi.org/10.1111/j.1467-9868.2012.01046.x) maintains
an inner bootstrap filter for every parameter draw. On low state ESS
the optional exchange draws a larger independent filter for the whole
observed prefix and reweights by its likelihood estimate divided by the
old estimate. A low parameter ESS triggers systematic resampling and
one independent Metropolis proposal from the calibration prior before
the next stage. Delayed acceptance compares the zero-innovation
likelihoods first, then removes that ratio in the full acceptance test.
The stochastic two-policy case checks both acceptance stages, two
count increases and seeded replay.

[Tempered SMC](https://www.federalreserve.gov/econres/feds/sequential-monte-carlo-sampling-for-dsge-models.htm)
uses the same finite prior and powers of the full bootstrap likelihood
estimate. The intermediate distributions include filter randomness.
At power one, integration over the filter draws recovers the target
likelihood. The reported evidence is on the natural log scale.
The samplers only assign posterior mass to supplied calibrations.
They do not perform continuous parameter estimation. Inspect ESS
and replicate independently before using evidence for model selection.
