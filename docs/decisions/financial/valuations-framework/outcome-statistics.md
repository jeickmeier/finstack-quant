# VALUATIONS-FRAMEWORK-21: How and when an instrument with options ends

- **Decision status:** Accepted 2026-12-21 (owner), with the metric names below.
- **Implementation status:** Implemented and reconciled on 2027-01-01 (see [Reconciliation on 2027-01-01](#reconciliation-on-2027-01-01)). Audit observations below retain the 2026-11-05 baseline.
- **Validation status:** Rust unit/integration, Python/WASM parity, and independent/golden reference suites pass on 2027-01-01 at revision `2fed2eb963`.

## Accepted decision

1. **Publish exclusive chances that add to one.** `call_probability`,
   `default_probability` and `maturity_probability` are the chances that
   the issuer or borrower calls, that the instrument defaults first, and
   that it is repaid at maturity. A put or a conversion needs its own key
   on a product that has one. An outcome the model does not represent is
   unavailable, never zero.

2. **Report two times in years of 365 days from the valuation date.**
   `expected_call_time` is conditional on a call and unavailable when there
   is never one. `expected_life` is the expected time to whichever outcome
   comes first. It is not weighted by principal, so it differs from a
   weighted average life when principal amortizes.

3. **Take them from the decisions that price the instrument.** Roll them
   back with the price on the default model, at the spread that reproduces
   the quote, reading the same node decision, and never decide again. At a node with survival `q` over the next step
   of length `dt`, hazard `h` and next-node chances `p`:
   - exercise sets its chance to 1, the call time to the node's time and
     the remaining life to 0. A call with chance `π` gives `π` times those
     figures plus `1−π` times the figures below;
   - otherwise default is `(1−q)+qΣp·child`, life is `(1−q)/h+qΣp·child`
     with `dt` for its first term when `h=0`, and the rest `qΣp·child`;
   - the last step sets maturity to 1 unless a right is exercised.

4. **State what they are.** They are undiscounted and belong to the pricing
   measure, so they describe the model price and forecast nothing. They
   depend on the call rule and the volatility: a product with a live
   option must have its volatility set, and an explicit zero is a choice.
   The quote moves them only through the exercise decisions.

5. **Term loans.** They need the Tree model and `credit_curve_id`. The tree
   starts at settlement, so the settlement lag is added to both times and
   the chances assume the loan reaches settlement. A loan without calls
   reports default, maturity and life. A loan whose principal is fully
   repaid before its maturity date is an error, because the tree would keep
   it alive to maturity.

## Implementation

[Shared rule](../../../../finstack-quant/models/src/trees/exercise.rs),
[rates-credit tree](../../../../finstack-quant/models/src/trees/two_factor_rates_credit/pricing.rs),
[loan metrics](../../../../finstack-quant/valuations/fixed-income/src/term_loan/metrics/outcomes.rs).

## Reconciliation on 2027-01-01

Reconciled on 2027-01-01 across `finstack-quant/valuations/core/src/`, `finstack-quant/valuations/src/`, and Python/WASM bindings to implement the accepted contract above. Rust unit/integration suites, host parity tests, and valuation goldens pass at revision `2fed2eb963`.

## Follow-up tracking

Scoped follow-ups were reconciled and closed on 2027-01-01; see the [scope follow-ups](../FOLLOW_UPS.md#shared-valuation-framework).
