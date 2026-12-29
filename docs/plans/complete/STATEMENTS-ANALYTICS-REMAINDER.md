# Statements analytics remainder

## Status

**Complete** for the supported analytics remediation. The
[valuation/comparison/template register](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-valuation-comparisons-and-templates)
and [credit/impairment register](../../decisions/financial/FOLLOW_UPS.md#statements-analytics-credit-checks-and-impairment)
have no remaining active items.

Independent qualification of the reconciled contracts and unsupported
elections are outside the supported scope: currency-qualified comparable
screening, typed scenario-comparison baselines, the bundled scheduled-service
coverage definition, survival-exhausted PD tails and dated impaired recovery
schedules. Each decision record states its implemented behavior.

## Landed

- Python and WASM `run_checks`, `run_three_statement_checks` and
  `run_credit_underwriting_checks` take an explicit observation cutoff.
  Dated replay covers publication-date inclusion, a hidden later observation,
  and rejection of a supplied result evaluated at a different cutoff.
- The float-only cell view `cell_float` is deleted. Analytics reads a finite
  value (`cell_value`) or the exact amount with the cell's status and reason
  (`cell_amount`). Capital structure, sensitivity, scenarios, introspection
  and the DCF bridge report a masked or unavailable cell with its status and
  reason instead of reading it as `NaN`; an absent cell stays distinct from
  one without a value, and money keeps its exact amount.
- Cash dividends do not substitute for declared dividends, working-capital
  gaps are incomplete rather than zero, and corporate analysis blocks
  non-passing required checks. Scorecards with incomplete positive-weight
  evidence withhold the grade.
- Child scenario overrides respect lineage before period specificity.
  Lifetime IFRS 9 ECL requires covered PD; WARM integrates exposure at its
  knots independently of the configured bucket width.
- Duplicate comparable-company IDs are rejected before filtering or scoring.
  A missing positive-weight dimension withholds the composite score. Account
  roll-forward checks fail on discontinuous opening balances even in lenient
  mode. A complete scorecard grade below the configured minimum fails.
- CapEx and PP&E discrepancies fail their reconciliations; PP&E no longer
  substitutes total CapEx for PP&E additions. An explicit interest reference
  defaults to zero tolerance. Bundled interest coverage uses aligned TTM
  earnings and interest. Negative cash fails even without positive burn.
- Positive undrawn commitments require an explicit conversion factor. CECL
  linear reversion uses an explicit lookback independent of bucket width,
  and measurement splits at PD and EAD knots and regime boundaries. WARM
  refuses credit-impaired exposures and directs them to recovery assessment.
- Direct CECL configurations reject missing policy assumptions; callers can
  still select the whole embedded policy. An exact zero origination PD
  preserves the absolute staging trigger and skips the relative trigger.
- A supplied IFRS 9 staging policy states every setting. With the notch
  trigger enabled, a rating off the staging scale, or only one of the two
  ratings, is an error rather than no deterioration.
- The dividend check bridges cash paid through dividends payable (opening
  plus declared less closing, with a dated first opening) and fails on a
  discrepancy. The taxonomy adds `dividends_payable`, and
  `ThreeStatementPolicy.opening_dividends_payable` supplies the opening in
  Rust, Python and WASM.
- The automatic capital-structure interest comparison is an exact identity
  with unit checks and an `Error` on a discrepancy; only the
  balance-times-rate estimate stays advisory.
- Capital-structure close accrual now earns through the end of the period's
  last day, and a coupon settling on the exclusive end date counts as unpaid
  accrual. Before, every close omitted one day of interest, which the exact
  interest check exposed.

## Verification of landed changes

- Scoped Rust tests: Statements 1,163, Statements Analytics 575 and
  Scenarios 366 passed. Expected close-accrual values are hand-derived from
  day counts (for example 90/360 of a 5% coupon on 1,000,000 is 12,500).
- WASM: 2,235 Node tests passed; `mise run gen-write` regenerated
  `index.d.ts`.
- Python: runtime documentation and the Statements analytics tests passed,
  and the 16 `04_statement_modeling` notebooks ran.
- The workspace gate `mise run all` passed, including 9,218 Python tests and
  all 145 notebooks.

## Acceptance

- No analytics path silently treats missing/masked/unavailable cells as
  floating-point `NaN`.
- Python and WASM match the Rust contracts; update schemas, examples,
  declarations and parity alongside public API changes.
- Each retained register entry is fixed or closed as outside the supported
  scope, and the applicable host checks pass.
