# Models remediation: status

**Status:** Partial. The original header saying “proposed, not started” is
stale. Accepted model decision records and implementation work exist, but
record reconciliation and independent qualification remain open across model
families.

## Landed or narrowed

- The original audit plan was rebased against accepted records; findings
  already fixed or misdescribed were narrowed or removed.
- Shared solver, analytics, tree, Monte Carlo, credit, and wire work has
  progressed since the plan's 2026-11-18 source snapshot. The old slice states
  and line references are not a current implementation inventory.
- The convertible valuator now uses an exactly aligned lattice for live
  contractual dates. The unused core `map_date_to_step` helper was removed.
  [`AlmgrenChrissModel::from_profile` was removed](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md).

## Remaining work

The [Models remediation remainder](../complete/MODELS-REMEDIATION-REMAINDER.md)
closed the November Blocker and High findings in its scope. Broader
accepted-record reconciliation and independent qualification remain open.
Use the [analytic models](../../decisions/financial/FOLLOW_UPS.md#analytic-models),
[trees and finite differences](../../decisions/financial/FOLLOW_UPS.md#trees-and-finite-differences),
[Monte Carlo](../../decisions/financial/FOLLOW_UPS.md#monte-carlo-models), and
[credit models](../../decisions/financial/FOLLOW_UPS.md#credit-models-and-valuations)
register sections as the current issue list.

## Verification

See the completed remainder for verification of its scoped findings.
