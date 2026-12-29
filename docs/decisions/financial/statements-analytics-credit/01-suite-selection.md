# STATEMENTS-ANALYTICS-CREDIT-01: Mapping-driven check selection and pass semantics

- Decision status: **Accepted for the full mapped check-suite contract (2026-11-15)**.
- Implementation status: **Partially reconciled.** Required retained earnings coverage no longer accepts cash dividends in place of declarations. See the [analytics closeout](../../../plans/complete/STATEMENTS-ANALYTICS-REMAINDER.md) for the supported scope; further qualification is not scheduled.
- Validation status: **Existing evidence mapped. Independent qualification pending**.
- Audit date: 2026-11-05.
- Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision for mapped check suites and coverage

1. A full three-statement pass requires balance-sheet articulation, cash reconciliation and retained-earnings reconciliation. Select supplemental PPE, CapEx, dividends, interest and working-capital checks explicitly and require complete mappings for selected checks. A scoped review lists the omitted checks. [Balance-sheet articulation](../statements-contracts/10-balance-sheet-articulation.md#accepted-decision-for-balance-sheet-articulation) · [Cash reconciliation](../statements-contracts/11-cash-reconciliation.md#accepted-decision-for-cash-roll-forward-and-component-reconciliation) · [Retained earnings](../statements-contracts/12-retained-earnings-reconciliation.md#accepted-decision-for-retained-earnings-reconciliation).
2. A credit-underwriting suite requires mapped leverage and coverage checks. Elect FCF, liquidity, growth, tax and trend checks explicitly. Label the actual tested series, such as trends in debt or EBITDA levels. Specify screening thresholds explicitly, with their source, units and reporting cadence.
3. Preserve caller thresholds in the LBO suite. Run checks in declared order with unique check IDs. Validate every selected input, including cash and burn. A shared node appears once in the validity sweep. Reject duplicate or overlapping roles within an identity.
4. Use verified statement results and declare the required checks and periods. Report evaluated and unavailable comparisons with reasons. Missing required inputs make the check incomplete. With no applicable comparisons, the verdict is unevaluated. A required gate needs a complete pass. Text and HTML use the same typed coverage and verdict. [Numerical comparisons and check suites](../statements-contracts/14-comparison-and-suite-policy.md#accepted-decision-for-numerical-comparisons-and-check-suites).

For example, with a warning ceiling of 6× and an error ceiling of 10×, leverage of 7× produces a warning in both underwriting and LBO suites. The live LBO factory overrides the warning ceiling to 8×, so it currently suppresses that warning. [LBO suite construction](../../../../finstack-quant/statements-analytics/src/analysis/checks/suites.rs).

**Amendment (2026-12-12, approved by owner).** The suites no longer take a map of node names. `ThreeStatementMapping` and `CreditMapping` are replaced by `ThreeStatementPolicy` (the two dated openings and the comparison policy) and `CreditPolicy` (the leverage and coverage warning thresholds and the comparison policy); the suite factories take the model and read standard `corporate` taxonomy items from it by id. The accepted decision above is unchanged; three points of how it is met change:

- **Selection.** Every check of a suite is always registered. A core check (balance-sheet articulation, the cash and retained-earnings roll-forwards, leverage and coverage) whose items the model lacks, or whose dated opening the policy does not state, reports `incomplete` with a warning coverage finding that names the missing ids, and makes the suite incomplete, so a required gate refuses (point 4: missing required inputs make the check incomplete). Any other check that cannot run reports `unevaluated` with one informational finding that says why, and does not change the suite verdict. This is how a scoped review lists the checks it omits (point 1): the caller no longer elects a supplemental check by mapping its nodes.
- **Inputs.** Balance-sheet articulation compares `total_assets` with `total_liabilities` plus `total_equity`, not caller-listed components. The growth and non-finite sweeps cover each standard item the model defines once, so a shared node cannot repeat (point 3). Interest expense reconciles against the interest the model's capital structure earned in the period (paid in cash or in kind, plus the change in interest earned and unpaid); a model with no capital structure leaves the check unevaluated.
- **Unchanged.** The thresholds, the check order and identifiers, the trend targets and the LBO factory's `[0, 8]` leverage warning override described below are as audited.

The sections below record the audit at the source revision above and name the removed types; read them with this amendment.

## Audited choice and rationale

Typed node mappings assemble three-statement, credit-underwriting and LBO check suites. This records the implemented selection and thresholds. Comments describe a broad mechanical plausibility screen; the precise ranges are library policy choices, not demonstrated credit or accounting acceptance criteria.

## Audited scope and input domain

A `ThreeStatementMapping` names required cash, retained-earnings and net-income nodes plus asset/liability/equity collections and optional reconciliation inputs. `CreditMapping` names debt, EBITDA, interest and optional FCF/cash/burn nodes and thresholds. Unknown serialized fields are rejected. The check context supplies ordered model periods and computed values.

## Audited algorithm

1. Three-statement construction always adds balance-sheet articulation and retained-earnings roll-forward from the statements crate. It adds cash reconciliation only with total cash flow; depreciation only with PPE, depreciation and capex; capex only with at least one addition component; dividends only with both cash-flow and equity nodes; interest only with a direct capital-structure interest node or debt-balance inputs; working capital only with a CF movement and at least one component; tax only with tax and pretax income.
2. The suite adds growth checks for every `all_nodes()` entry, with bounds −0.50 to +1.00, and a non-finite sweep over those entries. The mapped list is not deduplicated. Required-value checks cover cash, retained earnings and net income rather than every mapped optional input.
3. Credit selection always adds debt/TTM-EBITDA leverage and EBITDA/current-interest coverage; default leverage warning/error ranges are [0,6]/[0,10], coverage floors 1.5/1.0. Optional FCF uses two/four consecutive negative observations. Optional cash plus burn enables 12/6-month runway thresholds.
4. Credit trend checks target the EBITDA level as increasing-is-good and debt level as decreasing-is-good. They do not compute trend in leverage or coverage ratios, despite the suite's descriptive wording. The non-finite sweep covers debt, EBITDA, interest and optional FCF, excluding cash and burn.
5. The LBO suite merges both check groups and overrides the credit warning leverage range to [0,8], including a caller-specified warning range. Each check's `passed` flag generally means no Error-severity finding; Info and Warning findings can coexist with a pass.

## Audited selection and controls

The presence of mapping inputs controls registration, not whether sufficient observations exist at execution. Per-check implementations decide skips, units and tolerance. Core check-runner policy and accounting identities are owned by the statements-contracts scope.

## Audited conventions

Growth bands are decimal period changes, leverage/coverage are ratios, runway is months, FCF thresholds are observation counts. Renderer text and HTML preserve report values and severity; numeric formatting and escaping do not recompute financial results.

## Audited limitations, failure and fallback

Registered checks can execute no comparisons and still pass. There is no per-check evaluated/skipped completeness count in these implementations. Optional cash/burn non-finite inputs can evade the credit suite's dedicated non-finite sweep. Mapping duplicates can repeat plausibility findings. Defaults do not vary by sector, period cadence or accounting jurisdiction.

## Audited alternatives and tradeoffs

An explicit coverage/completeness result would distinguish evaluated passes from skips; broader required-data checks would be stricter but require optional-input policy. Ratio-trend checks and level-trend checks answer different credit questions. Keeping caller LBO overrides versus imposing a canonical band is an API policy choice.

## Evidence

[suites.rs](../../../../finstack-quant/statements-analytics/src/analysis/checks/suites.rs) and [policy.rs](../../../../finstack-quant/statements-analytics/src/analysis/checks/policy.rs) (`mappings.rs` at the audited revision) own selection. [suite_tests.rs](../../../../finstack-quant/statements-analytics/tests/checks/suite_tests.rs) locates registration, skipped-check and LBO merge tests, and [mapped_borrower.rs](../../../../finstack-quant/statements-analytics/tests/statements_analytics/mapped_borrower.rs) runs both suites on statements imported through a source mapping; [renderer_tests.rs](../../../../finstack-quant/statements-analytics/tests/checks/renderer_tests.rs) covers presentation. These are integration/contract evidence, not empirical validation of thresholds. Shared runner ownership: [statements checks](../../../../finstack-quant/statements/src/checks).

## Follow-up tracking

Outstanding decisions, implementation reconciliation and qualification work are tracked in the [scoped follow-up register](../FOLLOW_UPS.md#statements-analytics-credit-checks-and-impairment).
