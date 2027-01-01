# Group 2 · Generalized credit scorecard engine and multi-stage pipelines

30 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 1: Valuation and forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md)
· [Group 3: Notching and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md)
· [Group 4: Structured and CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)
· [Group 5: Portfolio and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
· [Group 6: Leveraged credit and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)

## Objective

Extend `CreditScorecardExtension` in
[`scorecards/template.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/template.rs),
[`scorecards/extension.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/extension.rs)
and
[`scorecards/report.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/report.rs)
so callers can express the full structural richness of modern corporate,
banking and reinsurance rating methodologies — continuous interpolation,
conditional sign-flip rules, scoped weight redistribution, sub-sector variants,
ceilings/ranges, multi-period stress deltas and multi-stage DAG pipelines —
with **zero** embedded proprietary agency grids.

Re-affirms
[credit scorecards ADR 14](../../decisions/financial/statements-analytics-valuation/14-credit-scorecards.md):
[`internal_corporate.v1.json`](../../../finstack-quant/statements-analytics/data/scorecards/internal_corporate.v1.json)
remains Finstack's only bundled illustrative template.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| Interpolation & open bounds | `BandMode::{Discrete, LinearInterpolated}` | `BandMode.*` | `"discrete" \| "linear_interpolated"` |
| Conditional overrides | `FactorOverride`, `OverrideOutcome` | `FactorOverride` | `overrides: FactorOverride[]` |
| Missing-weight scope | `MissingWeightPolicy::{WithinGroup, Global}` | `MissingWeightPolicy.*` | `"within_group" \| "global"` |
| Sub-sector variants | `ScorecardTemplate::variants`, `ScorecardConfig::variant` | `variants`, `variant` | `variants`, `variant` |
| Ceilings, floors, ranges | `RatingConstraint::{Ceiling, Floor}`, `indicative_range_half_width` | `RatingConstraint.*` | `constraints`, `indicativeRangeHalfWidth` |
| Multi-period runner | `CreditScorecardExtension::execute_periods` | `execute_periods` | `executePeriods` |
| Stress-delta check | `analysis::scorecard_stress_delta` | `statements_analytics.scorecard_stress_delta` | `statements_analytics.scorecardStressDelta` |
| Multi-stage DAG pipeline | `ScorecardAggregation::Pipeline` | `ScorecardAggregation.pipeline` | `kind: "pipeline"` |
| Opt-in FI taxonomies | `statements/data/taxonomy/{banking,insurance}.json` | taxonomy loader `"banking"`, `"insurance"` | taxonomy loader `"banking"`, `"insurance"` |

All names above are proposals. Every inbound wire struct uses
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## G2.1 · Continuous piecewise-linear interpolation and open-ended outer clamps

### Gap

Today [`extension.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/extension.rs)
maps every quantitative factor to its band's discrete midpoint score, and
[`template.rs`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/template.rs)
rejects open-ended bounds. In
[`internal_corporate.v1.json`](../../../finstack-quant/statements-analytics/data/scorecards/internal_corporate.v1.json),
leverage of `25x` (above `20.0`) or coverage of `1500x` (above `1000.0`) is
dropped as **missing evidence** instead of clamping to the worst or best end.

### Specification

Extend `FactorScoring::Metric` while reusing the contiguous `[min_score, upper_score]`
intervals already defined by `ScorecardScale` in
[`rating_scales.rs`](../../../finstack-quant/core/src/rating_scales.rs) (no
duplicate scale schema):

- **`band_mode: BandMode`** (`Discrete` default or `LinearInterpolated`).
- **Optional open-ended outer bounds:** allow `low: Option<f64>` on the lowest
  numeric band and `high: Option<f64>` on the highest numeric band. Interior
  boundaries must remain exact and touching.
- **Explicit extreme endpoints:** `best_endpoint: Option<f64>` and
  `worst_endpoint: Option<f64>` required for open-ended bands in
  `LinearInterpolated` mode; values beyond an endpoint clamp to the top
  (`100.0`) or bottom (`0.0`) of the scale's score interval rather than
  becoming missing evidence.
- **Linear interpolation rule:** for a value `x` inside band `[low, high]`
  whose scale score interval is `[s_low, s_high]`:
  - `LowerIsBetter`: `low -> s_high`, `high -> s_low`;
  - `HigherIsBetter`: `low -> s_low`, `high -> s_high`.
- Qualitative (`Analyst`) factors continue to map to their grade's midpoint
  `RatingLevel::get_score()`.

### Worked reference pin

Scale interval for band `Fair` is `[60.0, 75.0]`, direction `LowerIsBetter`,
band bounds `[2.0, 4.0]`. At `x = 2.5`:

$$
s = 75.0 + \frac{2.5 - 2.0}{4.0 - 2.0}(60.0 - 75.0) = 71.250000.
$$

Values `x > 4.0` when `Fair` is the worst open-ended band clamp to `60.0` (or
scale minimum `0.0` for the bottom band) with `clamped: true` metadata.

## G2.2 · Conditional / sign-flip overrides and scoped weight redistribution

### Gap

In corporate and FI methodologies, negative `Debt / EBITDA` or negative
equity yields the **worst** score (not missing), and `RCF / Net Debt` depends
on two signs: net cash (`Net Debt < 0`) with positive RCF gives the **best**
score, while net cash with non-positive RCF gives the **worst** score. Encoding
magic sentinels inside the formula corrupts `ScorecardFactorResult.value`.
Additionally, `Weighted` aggregation currently redistributes missing-factor
weight **globally** across all groups.

### Specification

1. **`overrides: Vec<FactorOverride>`** on `FactorScoring::Metric`:
   - `condition: String`: boolean DSL expression evaluated via the existing
     [`statements/src/dsl`](../../../finstack-quant/statements/src/dsl/mod.rs)
     engine with no look-ahead (using the same `EvaluationContext`).
   - `outcome: OverrideOutcome`: either `Rating(String)` (resolved on group's
     scale) or `Score(f64)` (finite in `[0, 100]`).
   - `reason: String`: non-blank explanation stored in
     `ScorecardFactorResult::reason`.
   - Evaluated strictly in declaration order **before** band lookup; the first
     matching override wins while preserving the unmodified numeric `value`
     when computable.
2. **`missing_weight_policy: MissingWeightPolicy`** on `ScorecardTemplate`
   (overridable per `ScorecardGroup`):
   - `WithinGroup`: normalize remaining evidence weights inside the group first
     so the group keeps its template weight (unless the entire group lacks
     evidence);
   - `Global`: normalize across all scored factors in the template.

### Worked reference pin

Group A (weight `0.5`): factor A1 (weight `0.5`, score `80.0`), factor A2
(weight `0.5`, missing). Group B (weight `0.5`): factor B1 (weight `1.0`,
score `40.0`):

- `WithinGroup`: Group A score `= 80.0`, Group B score `= 40.0`, total
  `= 0.5 * 80.0 + 0.5 * 40.0 = 60.000000`.
- `Global`: total `= (0.25 * 80.0 + 0.50 * 40.0) / (0.25 + 0.50) = 53.333333`.

## G2.3 · Sub-sector variants, ceilings/floors, ranges and stress-delta scoring

### Specification

1. **Sub-sector variant routing:** Add optional
   `variants: IndexMap<String, ScorecardVariant>` on `ScorecardTemplate` and
   `variant: Option<String>` on `ScorecardConfig`. A variant may override
   factor formulas (e.g. 2-year rolling mean vs. LTM to smooth cyclical ad
   spend), band thresholds, weights or overrides while keeping one template
   identity and edition. Reject unknown variant names.
2. **Hard ceilings, floors and indicative ranges:**
   - `constraints: Vec<RatingConstraint>` (`Ceiling` or `Floor`) with `label`,
     `reference_rating`, `max_offset_notches: i32` (for example sovereign cap
     `+2` notches) and `rationale`. Evaluated after notch adjustments and
     recorded with `binding: bool` in `ScorecardReport`.
   - `indicative_range_half_width: Option<u32>` (for example `1` emits a
     3-notch `[best, worst]` range clamped to scale endpoints).
3. **Multi-period and stress-delta evaluation:**
   - `execute_periods(model, results, periods)` evaluates historical and
     forecast periods side by side and emits a `ScorecardPeriodSeries` with
     `to_table()` (`period`, `forecast`, `rating`, `anchor_rating`, `score`,
     `coverage`, `status`).
   - `scorecard_stress_delta(model, base_results, shocked_results, config, alert_threshold_notches)`
     computes `base_rating`, `stressed_rating`, signed `delta_notches` and
     `breached: bool` (`|delta_notches| >= alert_threshold_notches`, positive
     downward migration convention explicitly labeled).

## G2.4 · Composable multi-stage DAG scorecard pipeline

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Gap

Financial-institution methodologies chain sovereign/macro profiles, factor-level
2D lookups, asymmetric downward-only overlays and weak-link override caps that
cannot be expressed with a single `Weighted` sum or 2-group `Matrix`.

### Specification

Add `ScorecardAggregation::Pipeline { stages: Vec<PipelineStage>, final_stage: String }`,
validated at `ScorecardConfig::validate()` to be a strict acyclic DAG with
deterministic topological evaluation. Each `PipelineStage` has a unique `id`,
`rating_scale`, `rounding: StageRounding` (`Continuous` | `RoundToNearestNotch`)
and `rule: StageRule`:

- **`WeightedComposite { inputs: Vec<StageWeightInput>, missing_weight_policy }`:**
  supports both fixed weights and **exposure-weighted multi-geography
  composites** (EAD, RWA or revenue node/map inputs normalized to sum to 1).
- **`MatrixLookup { rows: String, columns: String, grades: IndexMap<String, IndexMap<String, String>> }`:**
  crosses any two upstream stages (or a metric factor bucket against an upstream
  macro/operating-environment stage).
- **`AsymmetricOverlay { base: String, overlay: String, distance_weights: Vec<(i32, f64)> }`:**
  blends `overlay` into `base` **only when `overlay` is worse than `base`**
  using the caller-supplied notch-distance weight schedule; zero upward pull.
- **`WeakLinkCap { members: Vec<String>, trigger_rating: String, cap_rating: String }`:**
  caps the stage output at `cap_rating` whenever any member scores at or worse
  than `trigger_rating`, regardless of member weights.

Every stage emits its intermediate score, grade, rounding delta and active cap
in `ScorecardReport::stage_results` with `to_stages_table()`.

### Worked reference pin (synthetic illustrative DAG)

1. `macro_profile`: exposure-weighted `0.60 * CountryA (score 80) + 0.40 * CountryB (score 50) = 68.0`.
2. `financial_profile`: `WeightedComposite` of `solvency (0.65, score 70)` and
   `liquidity (0.35, score 60)` `= 66.5`.
3. `asymmetric_overlay`: if `overlay (40)` is 2 notches worse than `base (66.5)`
   with weight `0.20` → `0.80 * 66.5 + 0.20 * 40.0 = 61.2`. If `overlay (90)`
   is better than `base` → unchanged `66.5`.
4. `weak_link_cap`: if any member `<= 25.0`, output clamped to `<= 35.0`.

## G2.5 · Opt-in non-corporate statement taxonomies (`banking`, `insurance`)

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Specification

Add two opt-in taxonomies alongside
[`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json)
(identity-only derivations, never auto-merged into corporate models):

- **`finstack-quant/statements/data/taxonomy/banking.json`:** `rwa`,
  `tangible_common_equity`, `tangible_banking_assets`, `hqla`,
  `less_stable_funds`, `problem_loans`, `gross_loans`, `net_interest_income`,
  `pre_provision_income`, `deferred_tax_assets`, `common_equity_tier_1`,
  `mda_buffer`.
- **`finstack-quant/statements/data/taxonomy/insurance.json`:**
  `net_loss_reserves`, `gross_premiums_written`, `net_premiums_earned`,
  `combined_ratio_losses`, `contractual_service_margin`,
  `catastrophe_loss_1in250`, `shareholders_equity_ex_aoci`,
  `return_on_capital_5y`.

## Binding, schema and verification checklist

- Update JSON schemas for `ScorecardTemplate`, `ScorecardConfig`,
  `ScorecardReport` and new stage/override/constraint wire types.
- Run `mise run gen-write && mise run gen-check` and update
  [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 bindings (`.pyi` stubs) and WASM exports/JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-statements`
  - `mise run rust-lint-crate -- finstack-quant-statements-analytics`
  - `mise run rust-test-crate -- finstack-quant-statements`
  - `mise run rust-test-crate -- finstack-quant-statements-analytics`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
