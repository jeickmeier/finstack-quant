# Cashflows methodology audit

## Scope and completeness

The [2026-11-05 source inventory](coverage.json) covers 35 Rust files at
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. It classified 30 files with
algorithms and five support files. That count describes the audited revision.
The links below identify the accepted contracts, including later amendments.

## Methodology inventory

Records 001–006 were accepted on 2026-11-08 and 007–016 on 2026-11-09.

| Decision | Implementation |
| --- | --- |
| [001 — contractual periods, calendars and day-count context](01-schedule-periods.md#accepted-decision-contractual-periods-calendars-and-day-count-context) | The period builder retains nominal references, accrual dates, reset dates and payment dates separately. |
| [002 — coupon and payment program compilation](02-program-compilation.md#accepted-decision-coupon-and-payment-program-compilation) | The compiler validates program windows and applies the innermost payment split. A rejected edit leaves the builder unchanged. |
| [003 — dated opening principal, signed cash and atomic event phases](03-principal-and-emission-order.md#accepted-decision-dated-opening-principal-signed-cash-and-atomic-event-phases) | Principal events carry signed cash and dated balance changes. Replay applies same-day changes together. |
| [004 — explicit amortization laws and live-balance installments](04-amortization.md#accepted-decision-explicit-amortization-laws-live-balance-installments-and-monetary-boundaries) | Installments use live balances and contractual payment dates. Unfunded targets fail explicitly. |
| [005 — parent-coupon accrual, exact splits and capitalization](05-coupon-cash-and-pik.md#accepted-decision-parent-coupon-accrual-exact-splits-and-capitalization) | Each parent coupon allocates cash once and capitalizes the residual on its economic end date. |
| [006 — resolved term observations and exact rate controls](06-floating-rate-projection.md#accepted-decision-resolved-term-observations-exact-rate-controls-and-strict-failures) | Term coupons resolve the observed index separately from the projection curve and apply rate controls in order. |
| [007 — overnight blocks, cumulative growth and parent allocation](07-overnight-compounding.md#accepted-decision-resolved-overnight-blocks-cumulative-growth-and-parent-allocation) | An observation shift keeps one conversion factor for the full coupon across paydowns. |
| [008 — parent-bound floating replay and full settlement](08-floating-replay.md#accepted-decision-parent-bound-replay-exact-full-settlement-and-explicit-timing-ownership) | Replay retains parent observations and checks the requested interval against that parent. |
| [009 — explicit fee parents, exact amounts and literal tier selection](09-fees.md#accepted-decision-explicit-fee-parents-exact-amounts-and-literal-tier-selection) | Fees use their own periods, balance bases and explicit tier boundaries. |
| [010 — checked mortality and prepayment assumptions](10-prepayment-and-mortality.md#accepted-decision-checked-monthly-mortality-explicit-model-clocks-and-benchmark-boundaries) | Prepayment models validate monthly mortality, age, lockout, vector tails and depletion. |
| [011 — explicit default targets, strict capacity and recovery authority](11-default-and-recovery-assumptions.md#accepted-decision-explicit-default-targets-strict-capacity-and-one-recovery-authority) | Default targets check available capacity. Recovery uses one source and an explicit lag. |
| [012 — complete schedules, balances and explicit cash views](12-schedule-lifecycle.md#accepted-decision-validated-complete-schedules-explicit-balances-and-separate-cash-views) | Tracked schedules declare opening stock and coverage. Settlement views preserve separate economic dates. |
| [013 — cash-coupon quotation and inclusive first-ex boundaries](13-accrued-interest.md#accepted-decision-original-parent-cash-quotation-and-inclusive-first-ex-dates) | Accrued cash uses the original parent and includes the first ex-coupon date in the ex period. |
| [014 — exact nominal reporting and explicit repayment life](14-aggregation-and-life.md#accepted-decision-exact-nominal-reporting-and-explicit-repayment-life) | Nominal totals retain currency and period boundaries. Repayment life can be unavailable. |
| [015 — product-owned credit valuation and qualified PV reporting](15-credit-adjusted-pv.md#accepted-decision-product-owned-credit-valuation-and-qualified-pv-reporting) | Products own credit cashflow assumptions and valuation. Reporting distinguishes nominal cash from discounted value. |
| [016 — qualified hypothetical fixing materialization](16-fixing-materialization.md#accepted-decision-qualified-hypothetical-fixing-materialization) | Materialized projections preserve hypothetical provenance and reject conflicting observations. |

## Evidence limits

The [Rust builder](../../../../finstack-quant/cashflows/src/builder/) and
[integration tests](../../../../finstack-quant/cashflows/tests/cashflows/) cover
schedule construction, amounts, balance replay and errors. The two shifted
SOFR paydowns in [007](07-overnight-compounding.md) keep the whole-coupon
factor even when individual segments earn more or less than the quoted rate.
The [Python](../../../../finstack-quant-py/tests/test_cashflows_wasm_parity.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/cashflows_parity.test.mjs)
suites exercise shared wire examples. The [step-bond reference](../../../../goldens/data/cashflows/step_bond.json)
covers dated quotation cases.

The prepayment and default records distinguish benchmark formulas from the
library's capacity, depletion and recovery assumptions. Applying them to
a particular pool requires its own collateral terms. Products own exercise,
discounting, waterfall ordering and their economic use of these assumptions.
