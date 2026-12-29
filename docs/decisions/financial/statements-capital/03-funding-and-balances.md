# STATEMENTS-CAPITAL-003: Funding face, residual scaling and closing debt/accrual

**Decision status:** Accepted for opening principal reconciliation and contractual accrued cash interest (2026-11-15); discount amortization added 2026-12-29.
**Implementation status:** Reconciled (2026-11-17). The debt ledger must open each period on the principal its dated schedule carries in (`scheduled_opening_principal`: the balance strictly before the period start, zero for an instrument funded on the boundary or issued later, the initial notional otherwise). A disagreement beyond half a minor unit is an error naming the instrument, period, currency and both amounts, and debt service is read from the schedule with no rescaling; the `residual_scale_mismatch` warning is removed. Every debt balance closes on the dated schedule on one clock, so newly issued and redrawn debt moves on balance-effective dates like carried debt, whenever its cash settles. Accrued interest is the contractual cash interest earned through the period close and due after it, calculated by `Instrument::earned_cash_interest` using the original cash-coupon basis for bonds and convertibles, and the dated balances, coupon segments and available observations for term loans and scheduled revolvers. A required earning basis or observation that is unavailable fails the calculation. Interest due and unpaid is reported separately as `interest_arrears` (`cs.interest_arrears`) and is no longer added to the accrual. Issue discount and upfront fees on term loans and revolvers are amortized in a third ledger, separate from the principal and the accrual, and reported as `cs.oid_amortization`, `cs.oid_write_off` and `cs.unamortized_oid` (2026-12-29). The sections below the accepted decisions describe the audited implementation.
**Validation status:** Qualified by a ledger that disagrees with its schedule (half, zero, above and a paid-off ledger against a stale raw schedule), an ACT/ACT ISMA bond accrued mid-coupon at two closes and after its payment, a coupon that moves from accrued to arrears on its due date and is cleared when paid, and newly issued and redrawn debt with late and early cash settlement and a capitalization. Discount amortization is qualified against values computed at 40 digits outside the repository's code: a loan with a fee, with a part prepayment and a payoff, and opened a year after issue; a delayed-draw loan with two draws; and a seasoned floating loan with fixings ([contract tests](../../../../finstack-quant/valuations/fixed-income/tests/term_loan/oid_schedule.rs), [statement tests](../../../../finstack-quant/statements/src/capital_structure/tests/oid.rs)).
**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`; [scope and file ledger](README.md).

## Accepted decision for opening principal reconciliation

For active debt carried into a reporting period, require the canonical dated schedule and the stateful debt ledger to agree on opening principal in the same currency at the same opening economic boundary. Calculate debt service from the reconciled dated schedule. If the amounts disagree, fail the calculation with the instrument, reporting period, currency and both opening amounts. This preserves the dated debt-service amounts from the reconciled schedule.

Explicit dated events govern issuance, redraw and retirement. Hedge cashflows follow their own reporting rules. [Dated principal effects](../core-conventions/015-cashflow-semantics.md#accepted-decision-cash-settlement-principal-effects-and-accrual-metadata) · [Hedge cashflow classification](02-cashflow-classification.md).

## Accepted decision for contractual accrued cash interest

Accrued interest is contractual cash interest earned through the period-close snapshot and due after that date. Calculate it from the canonical instrument's contractual earning terms, its dated principal and the complete accrual context those terms require. A missing required term, principal state or accrual input fails the calculation. Use the contractual earning basis for this Statements balance. The bond settlement quote has its own basis. [CASHFLOWS-013 quote contract](../cashflows/13-accrued-interest.md#accepted-decision-original-parent-cash-quotation-and-inclusive-first-ex-dates).

Track interest already due and unpaid as overdue arrears. Keep issue-discount amortization and any effective-interest carrying-value calculation separate from both contractual accrued interest and the principal face ledger.

## Accepted decision for discount and upfront-fee amortization

Added 2026-12-29. Original issue discount and upfront fees reduce what the lender pays in and are earned over the life of the debt. They are a cost of the borrower that is neither contractual interest nor principal.

1. Measure a term loan's unamortized discount as its carrying value funded at face less its carrying value funded net, each at its own effective rate. A single effective rate applied to the net loan also earns or loses when a floating rate resets, and would report that as discount. The difference of the two does not.
2. Discount paid on a draw starts on the draw's date and amortizes against that draw alone. A later draw shares the cash that follows it with the earlier ones in proportion to their carrying values at face, so a large late draw does not speed up the discount of a small early one. A fee paid before the first draw waits for it and belongs to it; a fee paid later on a date without a draw belongs to all the principal then carried. Between schedule dates the balance moves evenly by days. When there is no effective rate, because nothing is drawn the whole draw is withheld, or coupon steps leave an earlier draw without a positive carrying value, spread the discount evenly to maturity.
3. Spread a revolver's upfront fee evenly from issue to maturity. It pays for the commitment, so repaying a drawing writes nothing off.
4. Open the ledger on the contractual unamortized balance at the model's first period. After that, amortize in proportion to the contractual schedule. A waterfall prepayment writes off the share of the remaining discount that it repays of the principal. When the debt ends early, write off the rest.
5. Report amortization, write-off and the closing unamortized balance as separate non-cash amounts. They are not in `interest_expense`, in debt service, or in the cash reconciliation. A model adds them to book interest if it wants them there. Other instruments report the three amounts as absent, not as zero.
6. `oid_eir.include_fees = false` on a loan leaves its upfront fee out, as it does for the loan's effective-rate metrics.

For example, a USD 10 million, 8%, three-year loan with a 2% fee has an effective rate of 8.79%. Of the 200,000 fee, 15,074.91 amortizes in the first quarter. Repaying 2.5 million at the end of the second quarter writes off a quarter of the 169,682.69 then left, 42,420.67.

A commitment that steps down does not accelerate a revolver's fee. The upfront fee of a revolver is not in its projected cashflows, so it is amortized here but does not appear in `cs.fees`.

## Audited inputs and calculation

The audited implementation separates funding face from cash proceeds so withheld OID leaves principal owed intact. It uses stateful zero balances to suppress resurrection of debt already swept. Residual schedule rebuilding supplies interest, with the opening-balance ratio still affecting current cash amounts.

1. A funding row is Notional or RevolvingDraw. If it has an explicit principal delta, only a positive delta establishes funding. Otherwise RevolvingDraw or nonpositive Notional contributes the absolute cash amount. Sum principal by its economic balance date inside `[start,end)`, independently of payment date. Debt funding currency must match the schedule.
2. If there is no funding leg anywhere, opening is zero, and the issue date is in the current period, use nonnegative initial principal as implicit issuance. A funding leg suppresses this inference even when outside the period. Negative implicit initial principal errors.
3. Determine scale `s`: hedges use 1. For zero opening, use 1 if scheduled opening is zero or new funding exists, else 0. For nonzero opening and zero scheduled opening, use 1. Otherwise use `opening/scheduled_opening`. If `abs(s−1)>1e−6`, emit `ResidualScaleMismatch` and a tracing warning **but apply the raw ratio**. The module's claimed `[0,1.10]` clamp is stale prose; there is no such clamp in this branch.
4. Scheduled closing is the absolute latest economic outstanding at/before `end−1`; with no entry it normally falls back to absolute initial principal. The pre-issuance zero fallback requires both a later issue date and a first outstanding entry later than the snapshot.
5. Hedge closing is zero. For nonzero debt opening, use scheduled closing. For zero opening without new funding, remain zero. For zero opening with new funding, use `max(funding + in-period PIK expense − absolute in-period cash repayments,0)`. This last branch uses cash dates for PIK/repayment buckets, whereas the normal branch follows economic principal dates.
6. Debt accrued interest uses the shared full-schedule accrual engine at `end−1`, multiplied by `s`. Hedges report zero. `AccrualConfig::default()` supplies no frequency, so required ACT/ACT ISMA context can be missing. The waterfall also adds current unpaid cash-interest shortfalls to reported accrued interest. Returned funding remains a separate input to waterfall capacity. [Waterfall shortfall reporting](../../../../finstack-quant/statements/src/capital_structure/waterfall/mod.rs).

## Limitations, controls and alternatives

The current path still uses the raw ratio after a mismatch warning. Negative stateful openings can reach this branch. The accepted hard failure awaits implementation.

**Unreproduced date concern:** newly funded zero-opening debt bypasses the dated scheduled closing and recomputes from cash buckets. An economic principal change and its settlement on opposite sides of a period boundary may therefore give a different closing balance or feed inconsistent dated-waterfall capacity. Existing ordinary issuance/PIK cases do not prove all separated-date combinations.

An economic-ledger-only closing path would provide a simpler date contract, but must also preserve prior full paydown/new-draw behavior.

## Evidence

- **Implementation:** [funding, scale and closing branches](../../../../finstack-quant/statements/src/capital_structure/period_flows.rs), `funding_principal` and `calculate_period_flows`; [state funding handoff](../../../../finstack-quant/statements/src/capital_structure/state.rs).
- **Regression evidence:** [issuance/OID/PIK cases](../../../../finstack-quant/statements/src/capital_structure/tests/senior_review_capital.rs), `oid_funding_preserves_loan_face_and_cash_at_boundaries`, `oid_funding_preserves_custom_bond_face_with_separate_cash_dates`, `schedule_without_funding_books_issuance_once_and_does_not_resurrect_paid_debt`, `newly_funded_loan_preserves_contractual_pik_in_its_first_period`. Internal ledger checks; not executed.

Shared accrual mechanics remain owned by the cashflows scope.

## Follow-up tracking

Outstanding decisions, implementation reconciliation and qualification work are tracked in the [scoped follow-up register](../FOLLOW_UPS.md#statements-capital-structure).
