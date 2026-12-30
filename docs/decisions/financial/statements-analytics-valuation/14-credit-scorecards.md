# STATEMENTS-ANALYTICS-VALUATION-14: Configurable credit-scorecard thresholds and partial-evidence aggregation

- **Decision status:** Accepted for the full credit-scorecard contract (2026-11-15).
- **Implementation status:** Implemented on 2026-12-29 with versioned templates, factor groups, analyst scores, two-way matrices and notch adjustments (see [Implemented contract](#implemented-contract-2026-12-29)).
- **Validation status:** Hand-worked examples of every rule are tested. No calibration to defaults, and no comparison with a published agency grid, has been made.
- **Audit date/source revision:** 2026-11-05; `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- **Scope:** [Inventory](README.md); [source coverage](coverage.json).

## Accepted decision for credit-scorecard bands and coverage

1. Require an explicit target period and a verified evaluation run and input snapshot. Label forecast periods as forecasts. Apply a named internal policy, retaining its version and the identity, source and provenance of the immutable selected rating-scale snapshot. [Core ratings and explicit scorecard scales](../core-conventions/019-credit-ratings.md#accepted-decision-generic-ratings-and-explicit-scorecard-scales).
2. Require unique metrics, typed formula units, an explicit scoreable domain and a direction of higher or lower is better. Order the metric bands and reject gaps and overlaps except at common endpoints. An exact shared endpoint belongs to the better band. A value outside the declared domain is unavailable with a reason.
3. Use finite nonnegative relative weights, with at least one positive weight. Zero weight disables a metric. Require every positive-weight metric by default. A caller may explicitly elect partial coverage and specify the minimum usable share of configured weight. If incomplete evidence meets the elected minimum, renormalize the usable weights and mark the result partial. For each metric, report its value or exclusion reason, points, configured weight and effective weight.
4. Withhold the grade when evidence is insufficient or the run fails. Classify eligible scores using the selected scale, and compare its grade to any minimum in that scale's order. Equality passes. A required minimum gate needs a valid complete grade. A partial grade is advisory.

For example, a metric with 60% of configured weight contributes 80 points and the metric carrying the other 40% is missing. The default result is incomplete with 60% coverage. An explicitly elected 60% threshold permits an advisory score of 80 and its corresponding grade. A required minimum gate remains incomplete.

## Implemented contract (2026-12-29)

A `ScorecardTemplate` is JSON with a name, source, edition and date. `ScorecardConfig` applies it to one borrower: the period, the analyst's grades, notch adjustments and an optional minimum grade. The result is an internal score and says so; it is never an agency rating.

1. **Run.** The results must come from the supplied model and name its source snapshot, by the same check as statement covenants. The report marks a forecast period.
2. **Factors.** A factor is a formula with declared units, a direction and inclusive bands, or a grade the analyst enters with a rationale. Units are inferred from the model and must match. Bands must touch in the scale's order. A shared end gets the better grade. A formula without a value, a formula that fails, a value outside the bands and an absent analyst grade are all missing evidence, each with its reason.
3. **Weighted aggregation.** A factor's weight is its share of its group times the group's share. The score is `sum(weight × score) / sum(weight with evidence)`, classified on the template's scale.
4. **Matrix aggregation.** Exactly two groups give a row and a column, each graded as a scorecard of its own on its own scale. Every pair of grades needs a cell. There is no total score.
5. **Coverage.** All weight needs evidence unless the template elects a smaller share. A matrix needs that share in each group. A partial grade is advisory and never passes or fails the minimum. Zero weight turns a factor off.
6. **Notches.** One notch is one level of the final scale. An entry beyond its own rule is an error. The sum is capped at the template's total, then at the ends of the scale. The report shows the entries and the notches applied.

`internal_scorecard_template` is an example of our own. It crosses business risk (three analyst factors) with financial risk (debt to EBITDA and interest coverage) on a seven-level scale. Its numbers are not calibrated. No agency's published grid is shipped: those are the agencies' property, and a caller who is licensed to use one can enter it as a template.

Worked example, in the tests: grades Strong, Fair and Strong at weights 40%, 30% and 30% score `85 × 70% + 50 × 30% = 74.5`, Strong. Debt of 1,600 on EBITDA of 400 is 4.0x, and EBITDA over interest of 100 is 4.0x: both Fair. Strong by Fair is a 2, and one notch down for liquidity makes it a 3.

A borrower with negative EBITDA falls outside the leverage bands of the bundled template and gets no grade. A policy that wants the worst grade there must say so with a wider band.

## Audited choice, domain and selection

[The scorecard extension](../../../../finstack-quant/statements-analytics/src/extensions/scorecards/mod.rs) evaluates user formulas, assigns rating-bucket points and weights them. In the cited audit revision, the default target was the latest actual period, otherwise the final model period. An explicit target had to exist. The default scale was `sp`. The embedded registry at `finstack-quant/core/data/rating_scales/rating_scales.v2.json` supplied S&P and Moody's data at that revision. The historical module introduction also mentioned Fitch, which had no registry entry.

Weights must be finite and nonnegative. A positive configured total must lie in `[.01,100]`; all-zero weight configuration survives this range check but cannot yield usable weighted evidence. Metric threshold ranges are not comprehensively validated for ordering, finiteness, overlap or unknown rating names during configuration.

## Audited algorithm and controls

1. Compile/evaluate each metric formula with current values and capital-structure context; history includes only period IDs before the target. No monetary-unit metadata enters this formula-scoring context.
2. Nonfinite or unmatched metric values are excluded with warnings; formula failures, including unresolved inputs, are collected as errors and also contribute no score. Match thresholds in registry best-to-worst rating order, using inclusive lower and upper bounds. A shared boundary belongs to the better rating, regardless of input threshold ordering.
3. Convert the matched rating to registry points. S&P ranges from AAA=100 to D=0; Moody's from Aaa=100 to C=2. These are software data values, not empirically calibrated default probabilities.
4. Compute `sum(weight×score)/sum(usable_weight)`, excluding unavailable metrics and renormalizing the remaining weights. A denominator strictly below floating-point epsilon is unavailable. Partial-evidence and weight-coverage information is reported.
5. Map aggregate score to the first best-to-worst rating whose registry minimum is met; otherwise use the worst rating. The inspected data uses S&P AAA minimum 95 and Moody's C minimum `.01`, among its full thresholds. A configured minimum-rating comparison uses the same order; unknown minimum rating produces a warning/nonpassing minimum check rather than validating that rating up front.
6. Extension diagnostics may mark the result Failed while a partial aggregate rating remains populated. A caller reading only the rating string can miss formula errors and evidence loss.

## Audited limits, alternatives and evidence

This is a configurable ordinal scoring scheme, not an implementation of an agency's published issuer methodology, ratings opinion, probability-of-default model or regulatory mapping. Renormalization allows remaining metrics to determine a full-range score after exclusions. Threshold overlaps/gaps and units are caller policy. Registry points/thresholds are material data dependencies beyond the 32-file Rust manifest.

Colocated boundary tests confirm best-bucket tie handling, unmatched exclusion and sub-epsilon weight behavior; [extension integration cases](../../../../finstack-quant/statements-analytics/tests/statements_analytics/extensions_scorecards.rs) are additional located evidence. No external agency calibration or out-of-sample validation was established. Missing-evidence floors, calibrated logistic/PD models and explicit agency methods are unimplemented alternatives.

The Core 019 reconciliation removed the embedded registry and default score and scale. The live extension resolves a caller-supplied scale once and retains an immutable snapshot. It checks threshold and minimum-rating labels against the selected scale and rejects repeated threshold labels. The current module documentation describes caller-supplied scales. [Core 019 implementation status](../core-conventions/019-credit-ratings.md) · [Live scorecard extension](../../../../finstack-quant/statements-analytics/src/extensions/scorecards/mod.rs).

## Follow-up tracking

Outstanding decisions, implementation reconciliation and qualification work are tracked in the [scoped follow-up register](../FOLLOW_UPS.md#statements-analytics-valuation-comparisons-and-templates).
