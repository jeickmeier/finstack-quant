# ECON-014 · Balancing a prior transaction table

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`balance`](../../../../finstack-quant/econ/src/macro_econ/balance.rs).

**Validation status** — Evidence located in [balance tests](../../../../finstack-quant/econ/tests/macro_econ/balance.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#sector-accounts).

## Scope and proposed rationale

Adjust a prior table to known intermediate sales and purchases while
preserving structural zeros. [Biproportional scaling](../../../REFERENCES.md#econ-balance)
uses the prior pattern to distribute changes. It cannot infer a new link
where the prior was zero. A signed table requires the explicit GRAS option.

## Selection and computation

1. Direct row and column targets allow rectangular tables. Omitted column
   labels reuse the row labels. Alternatively, on identical axes supply
   fixed accounts. Row targets then equal output less final demand and
   column targets equal output less value added. The two sets of targets
   must have matching totals to roundoff.
2. In default RAS use nonnegative priors and margins. Scale each row to
   its target and then each column. A zero target may eliminate its flows.
   GRAS preserves signs. For positive mass P and absolute negative mass N
   in a margin with target t, solve `Ps − N/s = t` for a positive factor s.
   Multiply positive cells by s and divide negative cells by s.
3. Check both sets of margins before the first sweep and after every
   complete sweep. Divide each absolute discrepancy by the larger of
   the absolute target and sum of absolute achieved flows. A zero scale
   implies zero discrepancy. The maximum must meet the relative tolerance
   (default `1e-10`) within the sweep limit (default 1,000).

## Limits

Report the balanced matrix, changes from the prior, cumulative factors,
residuals and sweeps. Inconsistent margins, incompatible sign support,
unrepresentable updates and nonconvergence fail. A balanced signed table
may still lie outside the nonnegative [Leontief domain](08-accounts.md).

## Evidence

The tests cover a known independent table, structural zeros, pure negative
margins and a zero net margin with nonzero gross flows. Entry comparisons
use `1e-9 × max(1, |expected|)` in addition to the margin checks.
