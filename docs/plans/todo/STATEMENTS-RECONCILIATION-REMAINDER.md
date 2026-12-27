# Statements reconciliation remainder

## Status

Open. The [Statements capital-structure register](../../decisions/financial/FOLLOW_UPS.md#statements-capital-structure)
contains the remaining product questions and evidence requirements.

Checked 2026-12-27: all three register entries are open. Each keeps its own
implementation work alongside independent qualification.

## Work

1. **Dated sweep principal effect.** A sweep with `payment_lag_days` is paid
   in the period holding its due date (`waterfall/engine.rs`), and the
   principal reduction takes effect at that period's close. Elect the
   contractual principal-effective date separately from the payment date. Qualify lagged sweeps and arrears
   against independent agreement examples.
2. **PIK amendments and payoff.** Implement effective-dated election
   amendments, separately authorized arrears capitalization, and sourced
   payoff treatment for earned coupons; qualify with agreement examples.
3. **Finish capital cash classification (record 002).**
   - Accept company-perspective borrowing schedules.
     `capital_structure/period_flows.rs` still rejects a borrowing schedule
     that is not in the holder perspective. `SchedulePerspective::Company`
     works only for hedges.
   - Classify hedge net settlement cash. The cashflow contract now has
     `CFKind::DerivativeSettlement`, so this is unblocked. Statements still
     rejects that kind through the "unknown kind" arm of the classification
     match.
   - Carry distress cash into reporting-currency totals and the capital
     reporting scopes. Today `distress_cash` holds native-currency rows per
     period, outside every breakdown and total.
4. **Independent capital cash qualification.** Test company-perspective
   borrowing schedules, hedge settlement cash, distress cash, signed fees and
   dated liabilities against independent borrower, hedge, and distress
   ledgers. Record 002 has its own record examples, but the independent ledger
   reconciliation is pending.
5. **Close the owning records.** Update the capital decisions and follow-up
   register only when the implementation and independent examples satisfy
   the accepted contract.

## Acceptance

- Payment dates and principal-effective dates are distinct and explicit.
- PIK changes and payoff rules are date- and agreement-qualified.
- Company-perspective borrowing schedules are accepted, `DerivativeSettlement`
  rows are classified, and distress cash appears in reporting-currency totals.
- Company, hedge, and distress cash classifications reconcile independently.
- Focused Rust and host tests cover the selected contracts; the relevant
  slice gate passes.
