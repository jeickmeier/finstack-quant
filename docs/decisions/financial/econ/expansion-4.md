# Econ expansion 4 · Borrower default, loan exits and rating migration

**Decision status** — The common cutoff is confirmed for Juniper. The
synthetic study verifies timing and arithmetic. Live underwriting requires
independent validation on held-out vintages.

## What the September review knows

For the [linked study](../../../../finstack-quant/econ/examples/investment/README.md)
freeze every predictor, observation and label at the end of September 29,
2025 for the September 30 decision. Apply the publication-day test before
selecting model quarters. The last verified credit close is Q2. Require a
confirmed Q3 opening loan, including a replacement if the earlier loan
ended. Keep borrowers without verified opening exposure in the exclusion
counts. The first projected interval ends in Q3 and the fourth in Q2 2026.
These are risks over four quarterly intervals conditional on the last
verified state. They are not rolling twelve-month probabilities starting
on the decision day.

Use the first disclosed FCF from two quarters before each interval in
units of USD 10 million. For Q3 and Q4 these are Q1 and Q2 FCF. For the
following intervals use the Q3 nowcast and then the frozen scenario path.
Only attach actual outcomes at scoring. Keep Spruce out of estimation.

## Conditional loan exits

The [facility path](../../../../finstack-quant/econ/src/survival/facility.rs)
combines a borrower default hazard with refinancing and prepayment hazards
estimated among borrowers surviving the quarter on open, pre-maturity loans.
Use this ordering only when borrower default ends every active loan.
The conditional exit fit excludes default and contractual payoff intervals.
Keep their earlier exposure rows. The two fits must use the same scenario,
origin, horizon and borrower. Verify the loan age and owner before joining.

For opening facility mass S, borrower hazard d and conditional exit
probabilities r and p, the increments before the final quarter are
S × d, S × (1 − d) × r and S × (1 − d) × p. Carry
S × (1 − d) × (1 − r − p) forward. At contractual maturity allocate
S × d to default and S × (1 − d) to maturity. Keep subsequent incidence
fixed. Rating transitions use the same d independently of earlier loan exits.
Thus an open loan and its borrower have equal first-quarter default risk.
Thereafter the loan's cumulative incidence cannot exceed borrower default.

The [independent R calculation](../../../../finstack-quant/econ/tests/reference/facility.R)
includes the archived BoxCo contradiction and a matrix-product check.
Separate marginal hazard fits remain useful for standalone research but
do not establish a coherent joint path.

## Risk sets and exit curves

Use calendar quarter ordinals and fractional probabilities. A borrower stays
under observation after refinancing. A facility leaves its own risk set on
default, scheduled maturity, prepayment or refinancing. Record a replacement
loan under a new facility key. Specify mutually exclusive first exits and
keep unresolved histories in the data.

[`survival`](../../../../finstack-quant/econ/src/survival/curves.rs) estimates
[Kaplan–Meier survival and Aalen–Johansen cumulative incidence](https://stat.ethz.ch/R-manual/R-devel/library/survival/doc/compete.pdf).
Each spell enters at its first observed age. Include consecutive quarters
through the first exit or last released close. At age t, divide each cause's
exits by the opening risk set to obtain hⱼ(t). Starting from S(0) = 1 and
Fⱼ(0) = 0, update Fⱼ(t) = Fⱼ(t−1) + S(t−1) hⱼ(t) and
S(t) = S(t−1) (1 − Σⱼ hⱼ(t)). Censoring removes a spell after the close.
The estimates assume independent entry and censoring and describe survival
from the first supported age.

[`competing_risks` and `predict_survival`](../../../../finstack-quant/econ/src/survival/hazards.rs)
replace empirical hazards with binary or multinomial logit estimates.
Continued exposure is the reference outcome. Use predictors available
before each interval and optionally log age in quarters. Positive ridge
penalizes raw slopes on the summed likelihood scale. Each declared outcome
needs training support except deterministic maturity. Supply a future
exposure path under each scenario.

Center predictors including log age before estimation. If the original
slope is β and the predictor standard deviation is s, the multinomial
optimization slope is b = sβ and the penalty is λ(b/s)²/2. Binary logit
uses centered predictors in raw units and scales its weighted QR solve.
Subtract the sum of the original slopes times their column means from
each fitted intercept. Check the probabilities and penalized score on the
original rows after this conversion. Reject a fit if a probability changes
by more than 1e−8 or a centered score per row in dispersion units exceeds
1e−6. In the two-group Newton example in the R reference, default hazards
are 0.10283449 and 0.59716551 at λ = 0.01 even when both predictor levels
increase by ten million. Two-quarter cumulative incidence is 0.45904437.

## Borrower grades

[`migration`](../../../../finstack-quant/econ/src/migration/ordered.rs) fits a
[conditional ordered probit](https://www.bankofengland.co.uk/working-paper/2001/stability-of-ratings-transitions)
to surviving borrowers with a released next-quarter grade. Starting grades
enter as equally spaced ordinals from zero (best) to K−1 (worst).
Positive slopes shift probability toward worse grades. The latent error
has unit variance. Ordered cutpoints absorb the intercept. Explicit ridge
penalizes standardized slopes, including starting grade. Returned parameters
use original units.

Both fitting and scoring use one borrower grade per economic quarter.
A released endpoint must agree with a start recorded for that quarter.
Default absorbs all later visible states. Overlapping windows ending in
default are consistent. Endpoints released after the information cutoff
cannot change these checks, the estimation sample or scores. These rules
apply to borrower identity across all of its facilities.

`predict_migration` combines each survivor row with the borrower's
quarterly default hazard and multiplies transition matrices chronologically.
Default occupies column K and absorbs all subsequent mass. The projection
checks the borrower population tag, cutoff, scenario and horizon. Callers
must match the borrower or cohort across both inputs. The hazard path stays
fixed across counterfactual grades. To represent different initial risks,
supply a separate borrower path for each case.

## Evaluation and evidence

`evaluate_survival` uses [inverse censoring weights](https://pubmed.ncbi.nlm.nih.gov/35609902/)
for mature forecasts, treating other exits as controls. Delete-issuer
jackknife estimates refit censoring weights. At more than one billion
row visits (two scans per deletion) or beyond the workspace limit, report
the censored cohort's point scores and withhold uncertainty with a warning.
With complete follow-up, compute all deletions from issuer totals and
one sorted sweep over probability ties. Each concordant pair counts toward
the control's issuer and toward the case's issuer if the two differ.
The literal deletion calculation checks the grouped results in tests.

`evaluate_migration` scores observed mature transitions only. Informative missing grades can bias these
results. The multiclass Brier score sums squared errors across destinations
before averaging rows. Its CR1 uncertainty clusters repeated decisions by
issuer. Downgrade discrimination includes defaults. Both evaluations count
ties as half concordant.

The [survival reference](../../../../finstack-quant/econ/tests/reference/survival.R)
uses R survival 3.8.6 and nnet 7.3.20. Two-quarter default and refinancing
incidence each equal 7/18 in the competing-exit example. With default alone,
10% and 20% hazards imply 28% cumulative default. The
[migration reference](../../../../finstack-quant/econ/tests/reference/migration.R)
uses MASS 7.3.65 and independent matrix products. Rust compares fitted
slopes to R within 2e−6 and hand-computed probabilities within 1e−12.
These synthetic checks cover numerical behavior. Business use requires
out-of-sample calibration on real vintages and unseen obligors.

## Complete follow-up timing

The Python development build took these median times for a one-quarter
default score. Each borrower contributes one observation. Zero-based
borrower i defaults when `i % 7 == 0` and has probability
`(i % 32 + 1) / 100`. The measurement covers the full binding call.
Use two warm-ups and the median of seven calls with Python garbage
collection disabled during timing.

| Borrowers | Repeated deletion (ms) | Grouped deletion (ms) |
| ---: | ---: | ---: |
| 500 | 3.36 | 0.66 |
| 1,000 | 11.54 | 1.29 |
| 2,000 | 32.99 | 2.61 |
| 4,000 | 125.77 | 5.36 |

Concurrent builds affected wall times. The grouped calculation removes
32 million scan visits at 4,000 borrowers. This measurement applies to
complete follow-up. Censored cohorts still require new weights per deletion.
