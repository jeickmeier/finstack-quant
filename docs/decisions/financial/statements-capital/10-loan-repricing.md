# STATEMENTS-CAPITAL-010: Pricing grids and default interest

**Decision status:** Accepted 2026-12-29.
**Implementation status:** Implemented for term loans and deterministic revolvers.
**Validation status:** Checked against coupons worked out by hand on 30/360 loans. The worked example below is ours; no public credit agreement has been reproduced.

## Decision

1. A pricing grid (`pricing_grids`) lists tiers by an inclusive upper threshold on a borrower metric, usually leverage. A metric exactly on a threshold gets that threshold's tier. The last tier has no threshold, so every value has a tier.
2. Tier amounts are basis points over the loan's own margin and commitment fee, not over the previous tier. Leaving and re-entering a tier therefore always gives the same rate.
3. Read the metric at each period close, when the period's statement and `cs.*` values are final. Apply the tier from the first interest period that starts after the close and at least `delivery_days` after its last day. That is the time the borrower has to deliver its compliance certificate. Nothing depends on its own period.
4. Default interest (`default_rate`) adds a margin while a facility has fees, interest or principal due and unpaid at a close. If elected, an enforced covenant breach with the `default` consequence also triggers it. It starts the day after the close and ends the day after the close at which the default is cured. A term loan has one rate per interest period, so there each change waits for the next one. The added margin applies to the whole principal. It is not a separate charge on the overdue amount.
5. A covenant's `rate_increase`, a grid and default interest are separate sources. Their amounts add up, and one can end while the others stay.
6. Only forecast interest is repriced. The last actual close can set the first forecast period's margin; earlier ones change nothing, because actual periods carry the loan's own dated margin steps.
7. A metric without a value stops the evaluation, unless the grid elects the highest tier. Guessing a tier would hide missing data in the interest line.

`CapitalStructureCashflows.pricing_changes` records each change with its facility, source, effective date and level. Both terms work without a waterfall, but only a waterfall leaves arrears.

## Worked example

A USD 10 million loan pays 6% quarterly on 30/360. The grid takes 50 bp off at 3.0x or below, nothing up to 4.0x, and adds 50 bp above. Leverage at the four closes of 2025 is 4.5x, 4.0x, 3.0x and 4.5x.

| Interest period | Rate, certificate at the close | Interest | Rate, certificate after 45 days |
|---|---|---|---|
| 2025Q1 | 6.00% | 150,000 | 6.00% |
| 2025Q2 | 6.50% | 162,500 | 6.00% |
| 2025Q3 | 6.00% | 150,000 | 6.50% |
| 2025Q4 | 5.50% | 137,500 | 6.00% |
| 2026Q1 | 6.50% | 162,500 | 5.50% |

## Limits

- Interest on overdue amounts alone, and a separate default rate per class of claim, are not modeled.
- A certificate always arrives on the last day allowed. Late delivery is not modeled.
- Grids move the margin and the commitment fee, not usage, facility or letter-of-credit fees.

## Alternatives

Applying the tier from the exact delivery date would split a term loan's interest period between two rates. The loan engine keeps one rate per period, and most agreements fix the rate for the period, so the change waits for the next one.

## Evidence

- **Implementation:** [terms](../../../../finstack-quant/statements/src/capital_structure/pricing.rs) and [application](../../../../finstack-quant/statements/src/evaluator/loan_pricing.rs).
- **Tests:** [loan pricing](../../../../finstack-quant/statements/tests/statements/loan_pricing.rs): tier up and down, exact thresholds, delivery delay to the day, commitment fee, actual periods, a missing metric, arrears opened and cured, and all three sources together.
