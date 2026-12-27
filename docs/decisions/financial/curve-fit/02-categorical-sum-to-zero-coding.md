# CURVE-FIT-002: Weighted sum-to-zero coding of categorical effects

**Decision status:** Accepted 2026-12-13 — weighted sum-to-zero coding of categorical effects and the required `unseen` policy. The owner confirmed note N8 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built. Acceptance is of the rule as built; the evidence is synthetic and its limits are below.

**Implementation status:** Observed. A term of a joint fit that is shared across cohorts uses this coding on the rows of every fitted cohort together; which rows those are, and what the shares then mean, is in [CURVE-FIT-007](07-joint-fits-and-shared-terms.md).

**Validation status:** Checks executed on 2026-12-12: the crate's unit tests and the reference fixture pass. See Evidence.

**Audit date / revision:** 2026-12-12, at the commit that last changed the [source ledger](coverage.json). See [scope and source ledger](README.md).

## Accepted decision for sum-to-zero coding of categorical effects

1. A categorical term adds one effect per level seen in a cohort's training rows. The effects satisfy `sum_l s_l * alpha_l = 0`, with `s_l` the share of level `l` in the cohort's fitting weights.
2. A ridge penalty acts on the effects of every level, `lambda * sum_l alpha_l^2`, the dependent level included.
3. A level the cohort's training rows did not hold has no effect. Under `unseen: "zero"` such a row is predicted from the base curve alone; under `unseen: "error"` it is an error naming the row and the level. The spec must state one of the two.

## Scope and actual selection

Each `Term::Categorical` of the spec, prepared separately for each cohort from that cohort's rows. The levels are the distinct values of the term's column; an empty string is rejected with the rest of the table. The shares use the weights the cohort is fitted with ([CURVE-FIT-003](03-observation-weights.md)); a share is a ratio, so the weight scheme does not change it.

## Ordered computation

1. Sort the levels seen in the cohort lexicographically. Accumulate each level's weight in row order and divide by the total to get its share.
2. Take as the dependent level the one with the largest share, ties going to the lexicographically first.
3. Give every other level a free coefficient `beta_l`. The effects are `alpha = Z beta`: `alpha_l = beta_l` for a free level and `alpha_d = -sum_l (s_l / s_d) * beta_l` for the dependent level. The solver sees no equality constraint.
4. A design row holds, for a free level, a one in that level's column; for the dependent level, `-s_l / s_d` in every free column; for an unseen level under `zero`, zeros.
5. The ridge penalty in the free coefficients is `Z'Z` times the term's hyperparameter.
6. A term with one level in a cohort has no free coefficient, and its one effect is zero.

Because the effects average to zero over the cohort's weighted mix, the base curve is the cohort's weighted-average level at each `x`, and each effect is an offset from it.

## Rationale and alternatives

Treatment coding, with one level as a baseline of zero, is the usual alternative. It makes the base curve the curve of whichever level is the baseline, so the meaning of the base curve changes with the baseline. Under the weighted constraint the base curve and the effects do not depend on which level is dependent; a unit test fits the same data with each level dependent in turn and compares the effects. The dependent level only changes the conditioning, which is why it is the level with the largest share: no ratio then divides by a thin level's share.

Penalizing every level's effect, and not only the free coefficients, keeps the penalty independent of the dependent level too.

An unweighted constraint, `sum_l alpha_l = 0`, would make the base curve the unweighted average over levels. That was not implemented.

## Limitations and failure behavior

- The shares are those of the training rows. A cohort whose mix changes has a base curve with a different meaning after each fit; comparing base curves across cohorts compares curves at different mixes.
- With no ridge, two categorical terms whose levels are nested or confounded leave the effects unidentified. That is detected by the solve ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), which reports the cohort; nothing is repaired.
- Under `unseen: "zero"` a level missing from one cohort silently predicts that cohort's average. The policy is per term, not per level. It does not reach a constraint: one that names a level the cohort did not hold is skipped under either policy ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)).

## Evidence

- Owning [categorical](../../../../finstack-quant/curve_fit/src/terms/categorical.rs): `CategoricalState::prepare`, `row`, `ridge`, `expand`.
- Unit tests in the same file, executed: levels are sorted and shares sum to one; a tie for the largest share goes to the first level; weighted effects sum to zero for any free coefficients; the ridge is the sum of squared effects over every level; a single level has no free coefficient and an effect of zero; fitted effects do not depend on which level is dependent (a least-squares solve built in the test).
- [Reference fixture](../../../../finstack-quant/curve_fit/tests/data/reference/README.md) `categorical_fit.json`, executed: fitted values, the base curve and the level effects equal a direct solve of the Karush-Kuhn-Tucker system in R at 1e-8 relative. The reference carries the constraint with a Lagrange multiplier and never forms `Z`.
- [Fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs) and [error tests](../../../../finstack-quant/curve_fit/tests/curve_fit/errors.rs), executed: effects sum to zero over the weighted mix; a single-level term has an effect of zero; an unseen level under `error` names the row.

Not shown here: shared terms, whose evidence is in [CURVE-FIT-007](07-joint-fits-and-shared-terms.md).

## Follow-up tracking

Pending choices and qualification work are in the [curve-fit follow-ups](../FOLLOW_UPS.md#curve-fit).
