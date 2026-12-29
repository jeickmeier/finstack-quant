# STATEMENTS-ANALYTICS-CREDIT-19: Recovery waterfall by legal entity

**Decision status:** Accepted 2026-12-29.
**Implementation status:** Implemented.
**Validation status:** Checked against amounts worked out by hand.

## Decision

1. `recovery_waterfall` sizes the claims from the model and leaves the distribution to [`entity_recovery`](../models-and-valuations-credit/06-recovery-and-lgd.md). There is one set of payment rules.
2. Without a `group` the borrower is one company that owns the enterprise value and pays its tranches by payment-class rank.
3. A `group` states the entities, collateral pools, liens, obligors and intercompany loans. Every tranche must appear in it, and its ranks replace the payment-class ranks.
4. An enterprise value cannot be split between entities by the engine. Each case of a group therefore states the value of every entity and pool, and an EBITDA multiple is refused.
5. The administrative cost is the same fraction of each entity's value, pools included. It is paid from the entity's own assets, not from pledged collateral. Cash sits in the one entity the group names.
6. Claims, values and cash are rounded to the minor unit, so recoveries and residual equity add up to the distributable value exactly.
7. Attachment points and creation multiples describe the consolidated debt and do not change with a group.

## Worked example

The operating company owns a plant worth 200, pledged to a revolver of 100 and a term loan of 300, and 40 of other assets with 50 of cash. The holding company has 100, guarantees the term loan up to 60 and owes a 200 bond alone. Costs are 5%.

The plant pays 50 and 150. The operating company has 90 less 12 of costs for the two deficiencies: 19.50 and 58.50. The holding company has 95 for the guarantee of 60 and the bond: 21.92 and 73.08. The revolver recovers 69.50, the term loan 230.42 and the bond 73.08.
