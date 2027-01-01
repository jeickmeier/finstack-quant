# CURVE-FIT-007: Joint fits: one problem for the fitted cohorts, shared terms, and one residual scale per cohort

**Decision status:** Accepted 2026-12-13 — joint fits, shared terms and one residual scale per cohort. The owner confirmed note N12 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built, and the rules this record adds where that note is silent: items 3, 5, 6 and 9 below. A failed constrained solve is, like a rejected pivot, the outcome of every fitted cohort ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)). The owner confirmed local support for comparisons on 2027-01-01 (item 5).

**Implementation status:** Observed for `Cohort::Joint` with `per_cohort` and `shared` terms, under squared and Huber loss. The [joint fit](../../../../finstack-quant/curve_fit/src/fit.rs) also applies order constraints, reference mixes and the frozen scale under constraints (N10 and N13, CURVE-FIT-009).

**Validation status:** See the [2027-01-01 qualification record](qualification.md) for current evidence and limits.

**Audit date / revision:** Initial audit 2026-12-13. Reviewed 2027-01-01 against the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for joint fits and shared terms

1. Under the `joint` cohort mode every declared cohort that has rows and at least two distinct `x` and passes the knot check of item 2 is fitted in one problem with one coefficient vector. A term of scope `per_cohort` has one block of coefficients per cohort. A term of scope `shared` has one block for all.
2. A cohort with no rows, or with fewer than two distinct `x`, does not enter the problem. It is reported as `no_data` or `unidentified` (`distinct_x`), and its rows contribute to nothing, the shared terms included. A cohort whose rows support fewer than three candidate knots is left out the same way, with the check `knots` ([CURVE-FIT-010](10-support-based-knots.md)). The other cohorts are fitted as if those rows were not in the table (note N12).
3. The fitted cohorts have one matrix and one stop test. A zero scaled diagonal or a rejected pivot makes every one of them `unidentified` (`pivot`), and an exhausted iteration budget makes every one of them `not_converged`. Each reports the iteration count and the smallest pivot of the one solve.
4. Each cohort's weights are rescaled by the spec's weight scheme on that cohort's rows, as in an independent fit ([CURVE-FIT-003](03-observation-weights.md)).
5. A shared categorical term is prepared once, on the rows of every fitted cohort. Its levels are those any fitted cohort holds, its shares are shares of the fitting weights of all of them together, and its effects sum to zero over that pooled mix. `unseen` then refers to a level no fitted cohort holds. Every fitted cohort is predicted and published with the same effects. A comparison requires local observations of every level named on a side, even at zero share in a mix. A shared effect can therefore be served where a comparison naming that level would be skipped (CURVE-FIT-009, item 3).
6. A shared spline has one set of knot values. Each cohort is still evaluated on the range of its own training `x` ([CURVE-FIT-001](01-natural-cubic-spline-and-curvature-penalty.md)), so two cohorts are one curve where their ranges overlap and flat beyond their own ends.
7. The penalty of a shared term enters the problem once, not once per cohort. A hyperparameter that weights it is one scalar; a value per cohort is a validation error. `shared` under the `independent` or `pooled` mode is a validation error.
8. Under the Huber loss each cohort has its own residual scale and threshold, from its own residuals and observation weights, re-estimated and frozen as in [CURVE-FIT-004](04-huber-scale-threshold-and-reweighting.md). The stop test is one test over the whole coefficient vector.
9. The effective degrees of freedom of the problem are split by who owns each coefficient. A cohort's `degrees_of_freedom` is the part on its own coefficients; `shared_degrees_of_freedom`, on the diagnostics and on the published curve, is the part on the coefficients of shared terms. The parts add up to the trace. The number is zero when no term is shared and absent for a fit that is not joint or did not converge.

## Scope and actual selection

`fit` under `Cohort::Joint`. The `independent` and `pooled` modes do not pass through a joint problem: each cohort is a problem of one cohort, solved by the same code, and the numbers they produced before this record did not change (the crate's calibration table, its four earlier reference fixtures and the cross-host golden all still hold, the golden to the last bit).

Prediction, tabulation, publishing and serving are unchanged. Each fitted cohort keeps its own prepared terms and its own copy of its coefficients, a shared term's among them, so a published cohort is served without the others.

## Ordered computation

1. Check the spec and the table. Group the rows by cohort.
2. For each declared cohort, summarize its weights. Apply the admission checks of item 2. Compute fitting weights only for admitted cohorts.
3. Prepare each shared categorical term on the rows of every cohort that is left, in declared cohort order and then row order, with each row's fitting weight ([CURVE-FIT-002](02-categorical-sum-to-zero-coding.md)).
4. Prepare each cohort's terms: its own spline range, its own categorical terms, and a copy of each shared term's state.
5. Lay out the coefficient vector:

   ```text
   [ cohort 1: its per_cohort terms, in term order ]
   [ cohort 2: its per_cohort terms, in term order ]
     ...
   [ the shared terms, in term order ]
   ```

   Each cohort keeps the position in this vector of each coefficient its rows reach.
6. Store the design as one dense block per cohort: a row holds an entry for each coefficient the cohort reaches and nothing for the others. Assemble `H'W Omega H` and `H'W Omega z` block by block. Sum a block's products in row order into a matrix and a vector of the block's own, over the coefficients the cohort reaches; then add those sums to the positions of the cohort's coefficients, the blocks in the order the cohorts are declared. An entry that more than one cohort reaches, which is an entry of a shared coefficient, is therefore the sum of the cohorts' own sums.
7. Assemble the penalty from each cohort's own penalty at its positions, skipping the rows of a shared term for every cohort but the first.
8. Scale, order and factor the system as [CURVE-FIT-005](05-penalized-solve-and-identifiability.md) does for one cohort. Under squared loss this is the fit.
9. Under the Huber loss run the loop of CURVE-FIT-004 with `sigma` and `delta` indexed by cohort:

   ```text
   theta   = solve(omega = 1)
   sigma_c = scale(residuals of cohort c)

   for k = 1 .. max_iterations:
       r       = z - H theta
       delta_c = max(floor, multiple * sigma_c)
       omega_i = min(1, delta_c(i) / |r_i|)        # each row by its cohort
       theta'  = solve(omega)
       if k <= burn_in:
           sigma_c = scale(residuals of cohort c at theta')
       else if change(theta, theta') <= tolerance:
           stop: converged
       theta = theta'
   ```

10. With constraints, apply the constrained phase of CURVE-FIT-009. Under Huber loss retain each cohort’s frozen scale and the common solve budget. Compute the diagonal of `(H'W~H + P)^-1 H'W~H` by one solve per coefficient, all of them taken together ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), and sum it by owner: one sum per cohort and one for the shared coefficients.
11. Give each cohort its coefficients from its positions, and tabulate it ([CURVE-FIT-006](06-tabulation-node-merge-and-serving.md)).

With one cohort and no shared term the layout is that cohort's own vector, the scatter of step 6 is the identity, and every sum runs in the order it ran in before, which is why the independent results are unchanged to the bit.

Until 2026-12-13 step 6 scattered each row's products to the joint matrix one by one, so an entry of a shared coefficient was one running sum over the rows of every cohort. Summing a block on its own first keeps the inner loop on a matrix of the block's size. An entry that one cohort alone reaches is summed as before, to the bit; an entry of a shared coefficient is the same sum added in another order, and its last digits moved. What that moved is under Measurements.

## Rationale and alternatives

**Why a thin cohort is left out before the solve.** A cohort with one distinct `x` cannot carry its own spline, and the first identifiability check sees that from the rows alone. Leaving it out costs the other cohorts nothing. Its rows are also kept out of the shared terms: a cohort that is not fitted is not published, and letting it move the shared effects of cohorts that are would make their published curves depend on rows no published cohort explains. The alternative, keeping such rows for shared terms only, was not implemented.

**Why a rejected pivot fails every fitted cohort.** After the solve starts there is one matrix. A small pivot says some direction of the whole coefficient vector is not identified; with shared terms it need not belong to one cohort. Naming a culprit, dropping it and solving again would be a second algorithm with its own rules, and it is not proposed. The consequence is stated under Limitations: with no shared term a joint fit can lose cohorts an independent fit would have kept.

**Why the scale stays per cohort.** The specification requires it: one rating's dispersion must not set another's threshold. A shared term couples the cohorts' coefficients, not their noise.

**Why the shares of a shared term use the fitting weights.** The objective weighs each row by its fitting weight. Centring the effects on the same weights makes the base curves the weighted-average level of the rows the term was fitted on, as in CURVE-FIT-002. Under the effective-sample-size scheme each cohort's weights are first rescaled on that cohort's rows, so a cohort's part of the pooled mix is its effective sample size, not its raw weight sum.

**Why the degrees of freedom are split.** A cohort's summary must not count a shared coefficient that every other cohort's summary would count too, and dropping the shared part would leave numbers that do not add up to the trace. The diagonal of `(H'W~H + P)^-1 H'W~H` does not depend on the scaling or the elimination order, and a change of coordinates inside one term's block leaves that block's sum unchanged. It is the per-coefficient number `mgcv` reports as `edf` ([Wood 2017](../../../REFERENCES.md#wood-2017-generalized-additive-models)).

Alternatives not implemented: a sparse factorization (see the cost table), a separate stop test per cohort inside one joint loop, and a scale pooled over cohorts.

## Measurements

**When a tolerance bounds the difference between two fits (2027-01-01).** With every term `per_cohort` and no constraints, the problem is block diagonal. In exact arithmetic the two Huber fits follow the same sequence in each cohort until one stops. Let `m` and `n` be the earlier and later stopping steps for that cohort. Let `B_m` be the largest absolute coefficient at step `m` in the vector used by the earlier stop test (the whole vector if joint, the cohort alone if independent). Write `Δ_k = theta_k - theta_(k-1)` for the cohort's step. Assume a single `0 <= rho < 1` bounds every successive step ratio from the earlier stopping step through the later one, so `||Δ_(k+1)||∞ <= rho ||Δ_k||∞` for `m <= k < n`. Summing the geometric tail gives

```text
||theta_n - theta_m||∞ <= rho / (1 - rho) * ||Δ_m||∞
                        <= rho / (1 - rho) * tolerance * B_m
```

The multiplier exceeds one only for `rho > 0.5`. There is no universal multiple. Observed iteration counts cannot establish uniform contraction, and this argument excludes floating-point differences between solves. The current [Huber regression](../../../../finstack-quant/curve_fit/tests/curve_fit/joint.rs) checks the two fits against fixed independent NumPy optima. It uses no rate estimated from either fit.

**Historical estimate (2026-12-13).** The original check estimated the slowest rate from the number of extra independent solves when tightening the tolerance a millionfold, adding one solve for the position of the stopping step. It scaled the comparison by the final joint magnitude. The following observations remain descriptive only.

On the test's data (three cohorts of 32 rows, five knots, outliers in each, `burn_in` 3, tolerance 1e-9): the independent fits take 23, 12 and 13 reweighted solves and the joint fit 21; at tolerances of 1e-6 and 1e-12 the independent counts are 14, 8, 8 and 33, 16, 18. The slowest cohort gives `rho` 0.501 and a multiple of 1.005. The three cohorts differ from their independent fits by 0.69, 0.06 and 0.22 of that estimate.

The specification’s statement that the multiple is above one applied to that estimate. The conditional inequality above supersedes the earlier generalization.

**Cost of a joint fit (2026-12-13 implementation).** The crate's [bench report](../../../../finstack-quant/curve_fit/benches/README.md) fits cohorts of 500 rows with an eight-knot spline per cohort and one four-level effect, shared in the joint fit: `8 * cohorts + 3` coefficients in one dense system, against one system of eleven per cohort.

| Cohorts | Joint coefficients | Independent, squared | Joint, squared | Independent, Huber | Joint, Huber |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5 | 43 | 0.24 ms | 0.26 ms | 0.94 ms | 1.2 ms |
| 20 | 163 | 1.4 ms | 1.6 ms | 3.9 ms | 8.7 ms |
| 40 | 323 | 2.1 ms | 6.1 ms | 6.9 ms | 25 ms |

Timed on 2026-12-13 on a loaded machine, after the cost changes of that day (the block sums of step 6, the degrees of freedom taken together, the scale by selection and the cohort lookup); the numbers are a record, not a threshold. Before those changes, and after the solve moved to core's pivoted factorization ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), the joint fits had read 0.50, 4.4 and 19 ms under squared loss and 1.9, 13 and 49 ms under the Huber loss; with the crate's own elimination loop before that, the joint Huber fits had read 25 ms and 128 ms. Doubling the coefficient count from 163 to 323 multiplies the joint time by 3.9 under squared loss and 2.9 under the Huber loss, between the square and the cube of the count. At 323 coefficients one factorization takes 1.2 ms and one assembly 0.5 ms, and the degrees of freedom, taken once at the end, take 2.7 ms where they had taken 12.5 ms: just under half of the squared-loss fit and 4 percent of the Huber fit, of which eleven factorizations are now the larger part. The specification puts a joint fit at hundreds of coefficients and calls a dense factorization comfortable there; at 323 a robust joint fit takes about a twentieth of a second, three times the independent fits of the same rows.

**What the block sums moved (2026-12-13).** Eight fits of the joint-fit tests were recorded before and after the change: joint and independent, under squared and Huber loss, with every term `per_cohort` and with a shared one. The four with no shared term are the same to the last digit. Those with a shared term moved by at most `1.0e-15` relative in their predicted values. In the cross-host golden, whose joint and constrained cases share a term, the predicted values and the nodes moved by at most `5.1e-15` relative, the shared effects by at most `3.0e-14` absolute, and the Huber scale and threshold by `9.8e-14` relative: the scale is a median of residuals a hundredth the size of the fitted values they are differences of. No outcome changed. The multipliers of the constrained case are in [CURVE-FIT-008](08-constrained-minimum-and-solver-choice.md).

## Limitations and failure behavior

- One cohort the data cannot identify past the first check makes every fitted cohort `unidentified`. With every term `per_cohort`, an independent fit of the same rows reports only that cohort. The joint fit does not fall back to it.
- One cohort that converges slowly holds every cohort to its count of solves, and a budget it exhausts leaves every cohort `not_converged`.
- The stop test divides by the largest coefficient of all cohorts. A cohort whose coefficients are small beside another's is held to a looser absolute tolerance than it would be alone.
- A cohort that is left out contributes nothing to a shared term and is not predicted, even when the spec's only cohort-specific need is a level.
- The parts of the degrees of freedom are diagonal sums of a matrix that is not symmetric. They add up to the trace, and an unpenalized coefficient contributes exactly one, but a part is not itself the trace of a projection and is not bounded by its coefficient count in general.
- The system is dense, and its cost grows faster than the square of the total coefficient count (see the cost table).
- The pivot threshold of [CURVE-FIT-005](05-penalized-solve-and-identifiability.md) was calibrated on designs of one cohort and up to sixty coefficients. With no shared term or constraints the joint system at given weights consists of those blocks side by side. Its smallest pivot is the smallest of theirs. With a shared term the matrix is larger and coupled, one pivot decides every fitted cohort, and the [twelve-cohort study](joint-evidence.md) covers one such dependence pattern.
- Row order matters within a cohort, as in an independent fit. How the rows of different cohorts interleave does not: they are summed cohort by cohort.
- A published joint fit that converged must carry `shared_degrees_of_freedom`, and no other published fit may; the loader rejects both mismatches.

## Evidence

### 2027-01-01 review

The [joint reference study](joint-evidence.md) uses all 84 measured observations of R’s `CO2` data. Four cohorts share a five-knot spline. R’s mgcv basis, median absolute deviations and independent BFGS solution of the frozen Huber score give shared trace contributions of 4.7414654743 under squared loss and 4.6239340150 under Huber loss. The controls also cover twelve off-sample values, the four local contributions, scales and thresholds.

In the 85-column, twelve-cohort design, ridge `1e-9` leaves the smallest pivot below `1e-10`. At `6e-9` the smallest pivot is about `1.43e-10` and the smallest eigenvalue about `7.14e-11`. Only the pivot governs admission. The study reports current cost and memory separately because core now checks and solves each trace column individually. The [shared currency control](host-evidence.md) separates the pooled effect from eligibility for a local comparison.

### December 2026 evidence

Checks executed on 2026-12-13: the crate's unit, joint-fit, contract and reference tests pass. One reference fixture covers a joint fit with a shared term; see Evidence for what it is independent of.

- Owning [layout](../../../../finstack-quant/curve_fit/src/index.rs): `CoefficientIndex::new`, `penalty`. Owning [driver](../../../../finstack-quant/curve_fit/src/fit.rs): `fit`, `admit`, `fit_problem`, `shared_levels`. Row blocks in the [system](../../../../finstack-quant/curve_fit/src/solve/system.rs): `Block`, `normal_equations`, `Solution::degrees_of_freedom`. The [loop](../../../../finstack-quant/curve_fit/src/solve/irls.rs): `solve_problem`.
- Unit tests in the system and the loop, executed: two blocks that share a coefficient solve as the stacked dense rows do, and the trace splits by owner with an unpenalized coefficient contributing one; an entry two blocks reach holds the sum of the blocks' own sums, which differs in its last digit from one running sum over the rows; two blocks with nothing in common keep the scale, threshold and estimate each has alone, at a hundredfold difference in dispersion.
- [Joint-fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/joint.rs), executed: with no shared term a joint fit equals the independent fits to 1e-11 relative under squared loss, with the smallest pivot the smallest of the cohorts' own; under the Huber loss it is within the derived multiple of the tolerance, reports one count of solves and each cohort's own scale; a cohort with one distinct `x` and a cohort with no rows are left out and the rest equal, to the bit, the joint fit of their rows alone, with a level only the left-out cohort holds unseen; a shared effect is published identically by every cohort and sums to zero over the pooled fitting weights under the effective-sample-size scheme; a shared spline equals the pooled fit where ranges overlap and is flat beyond each cohort's own range; an exhausted budget and both kinds of pivot failure are the outcome of every fitted cohort, while the independent fit of the same rows loses only one; and the fit does not depend on how the cohorts' rows interleave.
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `joint_fit.json`, executed: for two cohorts with a spline each and one shared effect, the fitted values, effects, base curves and the three parts of the degrees of freedom equal a direct solve of the constrained system in R at 1e-8 relative, with a level seen in one cohort only served in the other; under the Huber loss the scales, thresholds, effects and curves equal a second implementation of the loop with one scale per cohort at 1e-7, which the generator checks against a BFGS minimization of the objective at the frozen thresholds. As for CURVE-FIT-004, the loop in R follows this record and is not independent evidence for the per-cohort scale rule; the direct solve and the minimizer are independent of the crate's layout, scatter and elimination.
- [Contract tests](../../../../finstack-quant/curve_fit/tests/curve_fit/contracts.rs) and [spec tests](../../../../finstack-quant/curve_fit/tests/curve_fit/spec.rs), executed: the published number round-trips and is rejected when missing from a joint fit or present on another; `shared` outside a joint fit and a per-cohort weight on a shared term are validation errors.

Outside the December checks: real data; a joint fit of more than three cohorts against a reference; a shared spline against a reference other than the crate's own pooled fit; and where the pivot threshold cuts for a joint matrix with a shared term.

## Follow-up tracking

See the [qualification record](qualification.md) for the evidence by item and the [follow-up register](../FOLLOW_UPS.md) for current counts.
