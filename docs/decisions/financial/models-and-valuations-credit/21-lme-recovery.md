# MODELS-AND-VALUATIONS-CREDIT-21: Recoveries before and after a liability management exercise

**Decision status:** Accepted 2026-12-29.
**Implementation status:** Implemented for drop-downs, uptiers, new debt and double dips.
**Validation status:** Checked against amounts worked out by hand. No public exercise has been reproduced.

## Decision

1. An exercise is a list of steps that turn one group of legal entities into another. [`entity_recovery`](06-recovery-and-lgd.md) solves both groups, so the exercise has no payment rules of its own.
2. A drop-down moves assets or whole collateral pools to another entity. Moving a pool releases its liens. An unknown receiving entity becomes a subsidiary of the giver, whose shares then carry any surplus back.
3. An uptier exchanges part of one or more claims into new claims. The new claims share the best rank among the exchanged ones at each pool and entity. Everything at that rank or below moves down by one, including lenders and intercompany loans outside the deal. A guarantee cap is split by participation. A new claim needs an id that no earlier claim had, so that its holders can be traced.
4. New debt states how much of its cash is still there in the default (`cash_kept`). Money already spent is lost to creditors. There is no default value, because the answer often decides who gains.
5. A double dip is new debt borrowed by a new finance entity, guaranteed by the group and lent on to the borrower. The lenders then hold two claims on the same assets.
6. Each claim is compared with what its holders recovered before. Holders of one original claim share its recovery by amount.
7. The amounts are nominal recoveries in a default. A holder who weighs an offer discounts them and uses [record 20](20-liability-management.md).

Whether the documents permit a step, how the exercise changes the chance of default, and litigation risk are outside this calculation.

## Worked example

A borrower has a brand worth 50 pledged to a 100 loan, 30 of other assets and 100 of unsecured notes. The loan recovers 60 and the notes 20.

- **Drop-down.** The brand moves to a new subsidiary, which borrows 20 that is spent. The new lenders take 20 and the other 30 flow back as equity. The loan and the notes now share 60: 30 each.
- **Uptier.** Instead, 60% of the loan exchanges at 90%. The new 54 take the brand and 4 of the other assets. The 40 that stayed and the notes share the last 26: 7.43 and 18.57, against 24 and 20 before.
