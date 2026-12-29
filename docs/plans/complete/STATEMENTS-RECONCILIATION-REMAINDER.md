# Statements reconciliation remainder

## Status

**Complete** for the supported capital-structure remediation. The
[Statements capital-structure register](../../decisions/financial/FOLLOW_UPS.md#statements-capital-structure)
has no remaining active items.

Separate principal-effective dates, dated PIK amendments, separate arrears
capitalization, and agreement-specific earned-PIK payoff terms are outside
the supported model. The existing schedule applies its period-close
principal convention; the evaluator does not infer payoff terms.

## Landed

- Capital cash classification accepts company-perspective borrowing
  schedules. A borrower ledger case covers a paid coupon, a fee rebate
  and a principal reduction without reversing the dated principal effect.
- A hedge's `DerivativeSettlement` cash is netted into its signed coupon
  cash (receipt as interest income, payment as interest expense) and is
  rejected on a borrowing. Distress cash is the signed `distress_cash`
  breakdown component, carried into native and reporting-currency totals
  and the `cs.distress_cash.<scope>` reads, outside debt service.

- A full prepayment with earned PIK still awaiting capitalization is
  rejected before the period commits, so later capitalization cannot
  recreate paid-off debt.

## Verification

- `mise run rust-lint-crate -- finstack-quant-statements` passed.
- `mise run rust-test-crate -- finstack-quant-statements` passed all 1,163
  tests, including the payoff guard, hedge settlement classification, signed
  company borrowing cash, and distress reporting outside debt service.
