# ECON-018 · Pooled binary logit

**Decision status** — Draft, acceptance pending.

**Implementation status** — [Rust estimation and prediction](../../../../finstack-quant/econ/src/regression/logit.rs).

**Validation status** — [Constructed cases](../../../../finstack-quant/econ/tests/regression/logit.rs)
and [R references](../../../../finstack-quant/econ/tests/golden/logit.R).

## Estimand and sample

Estimate the probability of outcome one conditional on the supplied predictors.
Every retained row has unit weight. Both outcomes must occur. Supply the training
sample explicitly, using only predictors and outcomes known at the cutoff.
Repeated records for an issuer remain separate observations. Ordinary standard
errors assume independence and a correctly specified conditional mean.

## Computation

With linear predictor z and sign s = 2y − 1, minimize the sum of
log(1 + exp(−sz)) plus half the ridge multiplier times the squared Euclidean
norm of the slopes. Evaluate the logarithm using the absolute margin to avoid
overflow. Estimate a constant only when requested. Its coefficient is always
exempt from the penalty. A change in units or sample size can change the
effective penalty. The caller chooses the multiplier. See the
[method references](../../../REFERENCES.md#econ-logit).

Start at zero and solve for each Fisher scoring increment by least squares.
Whiten each design row by the square root of p(1 − p). For positive ridge,
add one row per slope with the square root of the multiplier in that column.
Halve steps that increase the penalized objective beyond rounding tolerance.
Require each full logit increment to be within 10⁻¹⁰ times one plus the
absolute current logit, and the penalty of the increment to be at most 10⁻²⁰.
Stop with an error after 100 updates.

Without a penalty, reject a material scoring direction that improves at least
one signed margin and worsens none. Also check overlap at convergence.
Construct the score matrix S with rows (y − p)x. At a finite optimum its
column sums vanish. Regress ones on S without a constant and require full
column rank and residuals above 0.5, a numerical margin from zero relative
to the ideal residual of one. A positive residual vector orthogonal to S
rules out a nonzero direction with all score products nonnegative.
Other separated designs can fail on rank or convergence. No automatic penalty
is substituted. Invert the final information through the whitened design's
pseudoinverse for ordinary standard errors. Positive ridge omits those errors.
Both fits report the unpenalized log likelihood.

## Checks and limitations

Compare ordinary fits with R `glm` and `vcov`, and penalized fits with a direct
`nlm` minimization using analytical derivatives. Check coefficients, training
and held-out probabilities, applicable standard errors and log likelihood with
absolute tolerance 10⁻¹⁰ plus relative tolerance 10⁻⁸. Separate cases cover
complete and quasi-complete separation, duplicate predictors under ridge,
extreme units, constant-only prediction and delayed outcome availability.
The model does not estimate entity effects or clustered standard errors.
