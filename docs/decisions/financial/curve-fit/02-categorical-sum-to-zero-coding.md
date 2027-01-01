# CURVE-FIT-002: Weighted sum-to-zero coding of categorical effects

**Decision status:** Accepted 2026-12-13 — weighted sum-to-zero coding of categorical effects and the required `unseen` policy. The owner confirmed note N8 of the [toolkit specification](../../../plans/partial/CURVE-FITTING-TOOLKIT-SPEC.md) as built. The original evidence was synthetic.

**Implementation status:** Implemented for per-cohort and shared terms. Shared terms pool prediction levels and shares across admitted cohorts. Comparison templates require local support for each named level.

**Validation status:** The 2026-12-12 unit and reference checks passed. [Shared-effect controls](host-evidence.md#shared-effects-and-local-eligibility) exercise prediction, serving and comparison eligibility separately. See the [qualification record](qualification.md) for execution status by host.

**Audit date / revision:** First reviewed 2026-12-12. Updated 2027-01-01 against the [source ledger](coverage.json) and [scope inventory](README.md).

## Accepted decision for sum-to-zero coding of categorical effects

The original rules below describe the per-cohort case. For a shared term,
[CURVE-FIT-007](07-joint-fits-and-shared-terms.md) defines its training
rows as the pool of admitted cohorts. The comparison rule is separate.

1. A categorical term adds one effect per level seen in a cohort's training rows. The effects satisfy `sum_l s_l * alpha_l = 0`, with `s_l` the share of level `l` in the cohort's fitting weights.
2. A ridge penalty acts on the effects of every level, `lambda * sum_l alpha_l^2`, the dependent level included.
3. A level the cohort's training rows did not hold has no effect. Under `unseen: "zero"` such a row is predicted from the base curve alone; under `unseen: "error"` it is an error naming the row and the level. The spec must state one of the two.

## Scope and actual selection

Each `Term::Categorical` uses the distinct nonempty levels in its training
rows. A per-cohort share is unchanged in exact arithmetic by multiplying
that cohort's weights by a common factor. For a shared term, [Kish
rescaling](03-observation-weights.md) can change the pooled mix because
the factors can differ across cohorts.

## Ordered computation

1. Sort the levels in the term's training rows lexicographically. Accumulate each level's weight in row order and divide by the total to get its share.
2. Take as the dependent level the one with the largest share, ties going to the lexicographically first.
3. Give every other level a free coefficient `beta_l`. The effects are `alpha = Z beta`: `alpha_l = beta_l` for a free level and `alpha_d = -sum_l (s_l / s_d) * beta_l` for the dependent level. The solver sees no equality constraint.
4. A design row holds, for a free level, a one in that level's column; for the dependent level, `-s_l / s_d` in every free column; for an unseen level under `zero`, zeros.
5. The ridge penalty in the free coefficients is `Z'Z` times the term's hyperparameter.
6. A term with one level in its training rows has no free coefficient, and its one effect is zero.

Each term's effects average to zero over its own weighted training mix. The base curve uses that mix for each term, including the pooled mix for a shared term.

## Rationale and alternatives

Treatment coding, with one level as a baseline of zero, is the usual alternative. It makes the base curve the curve of whichever level is the baseline, so the meaning of the base curve changes with the baseline. Under the weighted constraint the base curve and the effects do not depend on which level is dependent; the [public fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs) permute tied labels to check this independence. The dependent level only changes the conditioning, which is why it is the level with the largest share: no ratio then divides by a thin level's share.

Penalizing every level's effect, and not only the free coefficients, keeps the penalty independent of the dependent level too.

An unweighted constraint, `sum_l alpha_l = 0`, would make the base curve the unweighted average over levels. That was not implemented.

## Limitations and failure behavior

- The shares are those of the training rows. A cohort whose mix changes has a base curve with a different meaning after each fit; comparing base curves across cohorts compares curves at different mixes.
- With no ridge, two categorical terms whose levels are nested or confounded leave the effects unidentified. That is detected by the solve ([CURVE-FIT-005](05-penalized-solve-and-identifiability.md)), which reports the cohort; nothing is repaired.
- Under `unseen: "zero"` a level absent from the term's training rows gives zero offset for that term. The policy is per term, not per level. It does not reach a constraint: one that names a level the cohort did not hold is skipped under either policy ([CURVE-FIT-009](09-comparisons-ladders-and-constrained-fits.md)).

## Implementation and evidence, 2027-01-01

The [categorical state](../../../../finstack-quant/curve_fit/src/terms/categorical.rs)
sums level and total masses with separate exponents. A shared pool can
exceed binary64 range even when every reported cohort total is finite.
Only the ratios need to be represented as shares. `for_cohort` records
which pooled levels the cohort saw. The [design](../../../../finstack-quant/curve_fit/src/design.rs)
uses `level_index` for prediction and `local_index` for each named level
in a comparison, including a zero-share entry in a mix. This corrects
comparisons that previously borrowed support from a different cohort.

The [public regression](../../../../finstack-quant/curve_fit/tests/curve_fit/constraints.rs)
gives A only USD observations at 80 bp. BBB identifies a shared EUR
premium of 20 bp. A/EUR is therefore predicted and served at 100 bp, while
the EUR ladder and the A mix naming EUR are skipped under either unseen
policy. BBB/EUR remains eligible. The [joint controls](joint-evidence.md)
also check the allocation of shared effects. The owner's
[USD ladder](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
compares USD levels over adjacent cohorts' overlapping ranges.

## Historical evidence

- Owning [categorical](../../../../finstack-quant/curve_fit/src/terms/categorical.rs): `CategoricalState::prepare`, `row`, `ridge`, `expand`.
- Unit tests in the same file, executed: levels are sorted and shares sum to one; a tie for the largest share goes to the first level; weighted effects sum to zero for any free coefficients; the ridge is the sum of squared effects over every level; a single level has no free coefficient and an effect of zero; fitted effects do not depend on which level is dependent (a least-squares solve built in the test).
- [Reference fixture](../../../../goldens/data/curve_fit/README.md) `categorical_fit.json`, executed: fitted values, the base curve and the level effects equal a direct solve of the Karush-Kuhn-Tucker system in R at 1e-8 relative. The reference carries the constraint with a Lagrange multiplier and never forms `Z`.
- [Fit tests](../../../../finstack-quant/curve_fit/tests/curve_fit/fit.rs) and [error tests](../../../../finstack-quant/curve_fit/tests/curve_fit/errors.rs), executed: effects sum to zero over the weighted mix; a single-level term has an effect of zero; an unseen level under `error` names the row.

The original reference covered a single cohort.
