# ECON-010 · Macroeconomic transformations and reconstruction

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`transform` and `inverse_transform`](../../../../finstack-quant/econ/src/series/transform.rs).

**Validation status** — Evidence located in [transform tests](../../../../finstack-quant/econ/tests/series/transform.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#series-transformations).

## Scope and proposed rationale

Apply a caller-selected [McCracken–Ng code](../../../REFERENCES.md#econ-transforms)
to one chronologically ordered, finite series. Explicit selection makes
the amount of lost history and the units of the inverse predictable. The
function performs no test of stationarity and cannot detect omitted dates.

## Codes and anchors

Here Δ subtracts the preceding observation. The number of leading values
lost in the forward direction equals the number of original levels required
to initialize the inverse.

| Code | Output at t | Anchors |
|---|---|---|
| 1 | Level x | 0 |
| 2 | Δx | 1 |
| 3 | Δ²x | 2 |
| 4 | Natural log of x | 0 |
| 5 | Δ log x | 1 |
| 6 | Δ² log x | 2 |
| 7 | Δg with `g(t) = x(t)/x(t−1) − 1` in decimal units | 2 |

Forward codes 4–7 require positive levels. Every forward transform requires
enough observations to return at least one value. Supply inverse anchors
oldest first immediately before the reconstructed sample. For codes 5–7
they must be positive. Integrate differences recursively in levels or logs
as appropriate. For code 7 update the previous growth rate by the supplied
difference, then multiply the previous level by one plus the new growth
rate. Returned values exclude the anchors. Invalid codes, incorrect anchor
counts and nonfinite values fail. Codes 4–7 reject nonpositive reconstructed
levels, including exponentiation that underflows to zero.

## Limits and evidence

Round trips can accumulate floating-point error. Inverting a forecast path
gives the level path implied by those values. Nonlinear inversion alone
does not compute a conditional mean in levels. Tests compare definitions
on a geometric path, reconstruct anchored levels and reject overflow.
The geometric examples use `1e-14 × max(1, |expected|)`.
