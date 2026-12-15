# ECON-008 · National input–output accounts and sector experiments

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`leontief`](../../../../finstack-quant/econ/src/macro_econ/input_output.rs).

**Validation status** — Evidence located in [sector tests](../../../../finstack-quant/econ/tests/macro_econ/input_output.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#sector-accounts).

## Scope and proposed rationale

Use a square [national input–output table](../../../REFERENCES.md#econ-io)
with fixed technical coefficients. Supplier i sells `Z_ij` to purchaser j.
The user supplies a common monetary unit, valuation basis and sector order.
Fixed proportions permit accounting for direct and indirect effects of
specified changes. They omit price-driven substitution and capacity
responses beyond any explicitly fixed outputs.

## Baseline and selection

1. Gross output x equals row sales plus final demand f. Value added equals
   output less intermediate purchases. Derive missing margins and check
   reported balances with relative tolerance `1e-10`. Require nonnegative
   baseline flows. Inactive sectors have zero flows, shocks and multipliers
   and retain unit diagonals in the two inverses.
2. Form `A_ij = Z_ij/x_j` and `B_ij = Z_ij/x_i` on active sectors.
   Obtain `L = (I − A)⁻¹` by LU factorization and
   `G = (I − B)⁻¹ = diag(x)⁻¹ L diag(x)` on that block. Reject a singular
   or nonproductive system and check both inverse residuals against the
   identity. Separately solve `(I − A) x̂ = f` and require each reported
   output to agree within `1e-10 × max(xᵢ, x̂ᵢ)`. An almost closed sector
   can magnify a small accounting discrepancy into an invalid baseline
   even when the linear solve has a small residual. The open output
   multiplier is the column sum of L. Weight
   the same columns by labor payments or jobs per output unit when supplied.
3. Household closure uses household purchases per unit of total labor
   income times sector labor income per unit output as an additional
   coefficient matrix. It applies only to the closed multipliers.

## Independent scenarios

- For final-demand changes solve `(I − A) Δx = Δf`. Fixed output changes
  replace the corresponding equations. Recover implied demand there and
  reject simultaneous demand shocks on those sectors.
- Combine unit primary cost and tax changes as decimal vector c.
  Leontief price changes equal `L′c`. The separately reported `Gc`
  describes Ghosh pass-through under the allocation convention.
- Extraction attenuates specified purchases, sales including final demand,
  or both. A shared link or self-input is attenuated once. For modified
  coefficients A′ and demand f′, solve `(I − A′) Δx = (A − A′) x + f − f′`
  for gross output lost. Form the right-hand side from removed flows,
  preserving small losses and zero effects in disconnected sectors.
  The ratio to aggregate value added
  uses gross loss in its numerator, so it cannot be read as a GDP change.

## Linkages and evidence

Normalize column sums of L and row sums of G or L by their active-sector
means. Average propagation lengths use `(L A L)_ij / (A L)_ij`, excluding
the identity path. An absent value means there is no intermediate path.
Tests cover an asymmetric table, sector permutations, household closure,
mixed demand and fixed outputs, and self-input extraction. The small
accounting examples use `1e-12 × max(1, |expected|)`.
