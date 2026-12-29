# STATEMENTS-CAPITAL-011: Refinancing with new debt

**Decision status:** Accepted 2026-12-29.
**Implementation status:** Implemented for retired term loans, bonds and deterministic revolvers, and for replacement term loans and bonds.
**Validation status:** Checked against amounts worked out by hand on 30/360 loans and bonds. No public refinancing has been reproduced.

## Decision

1. A refinancing names one debt to retire and one instrument that replaces it. The replacement is an ordinary instrument of the capital structure. Its issue date is the refinancing date, and its principal is a maximum. The rule holds no terms of its own, so a new loan's margin, fee and maturity are stated once.
2. The gate reads its metric at the close of the period before. A metric exactly on the limit passes. A period's own leverage depends on its debt, so reading it would make the result depend on itself.
3. A failed gate, or a gate without a value, means no refinancing. The old debt then falls due and the waterfall reports the arrears. No other debt is assumed.
4. A bond is issued at par, because its schedule states no issue price. The issue is the smallest principal whose cash, after its own discount and fees, pays the old principal, unpaid instalments included, the call premium and any new money. The old debt's last interest is paid by the company.
5. At maturity a maximum that is too small is issued in full, and the rest stays a claim on the company's cash. Before maturity it means no refinancing, because a call repays the debt in full or not at all.
6. An earlier refinancing pays the call price of that date on the principal called. Unpaid instalments and one due the same day are owed at par and pay no premium. A soft call premium is owed, because a refinancing is what it protects against. Debt that cannot be called is not refinanced. A call price below par is paid as stated, and the premium is then negative.
7. Refinancing early changes nothing before that date. Coupon dates, resets, instalments and deferred interest stay as the full term sets them, and discount on draws that no longer happen is not expensed.
8. Proceeds pay the new debt's fees and the old debt directly, before the payment order runs. Only new money joins the cash pool.

`CapitalStructureCashflows.refinancings` records each decision with its status, gate value and amounts.

## Worked example

A 9.8 million loan pays 6% quarterly. Its replacement pays an upfront fee of 2%.

| Case | Old principal | Premium | New principal | Fee |
|---|---|---|---|---|
| At maturity | 9,800,000 | 0 | 10,000,000 | 200,000 |
| Six months after issue, callable at 102 | 9,800,000 | 196,000 | 10,200,000 | 204,000 |
| At maturity with 490,000 of new money | 9,800,000 | 0 | 10,500,000 | 210,000 |
| At maturity, maximum of 5,000,000 | 9,800,000 | 0 | 5,000,000 | 100,000 |

In the last case 4,900,000 of the old principal is left to the company.

## Limits

- One rule retires one debt with one replacement. A replacement can itself be refinanced later.
- A revolver or a loan drawn in stages cannot be the replacement, and a replacement's scheduled repayments must be percentages.
- The new debt's price is an input. The model does not decide what the market would lend.

## Alternatives

A separate refinancing date, or terms for the new debt inside the rule, would state the same facts twice and could disagree with the instrument. Reading the gate in the refinancing period itself would need an iterative solution.

## Evidence

- **Implementation:** [terms](../../../../finstack-quant/statements/src/capital_structure/refinancing.rs), [application](../../../../finstack-quant/statements/src/evaluator/refinancing.rs) and [bond redemption](../../../../finstack-quant/valuations/fixed-income/src/bond/redemption.rs).
- **Tests:** [refinancing](../../../../finstack-quant/statements/tests/statements/refinancing.rs): the four cases above, a failed and an unavailable gate, soft calls, an instalment due on the call date, principal in arrears, the fee left on a loan retired in the first period, a date inside an interest period, a bond, a bridge loan that is itself refinanced, simulated paths and rejected rules.
