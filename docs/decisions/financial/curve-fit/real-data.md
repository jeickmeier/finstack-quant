# Curve fits on historical market observations

The [reference study](../../../../goldens/data/curve_fit/real_cohorts.md)
uses 41 consecutive closing observations from each of DAX, SMI, CAC and
FTSE in R's EuStockMarkets series. Its eight cases cover
[Huber fitting](04-huber-scale-threshold-and-reweighting.md),
[identification](05-penalized-solve-and-identifiability.md),
[serving](06-tabulation-node-merge-and-serving.md) and
[local knot selection](10-support-based-knots.md). The weights and
controls are experimental inputs. The closes are historical observations.

## Four added sessions

Each market keeps 9, 17, 25 and 33 through session 37. In the next four
sessions candidate 41 reaches the required five observations, including
the midpoint at 37. The first candidate falls one observation short in
both windows. The external fit gives the following values at the common
session 37, in index points.

| Window | DAX | SMI | CAC | FTSE |
| --- | ---: | ---: | ---: | ---: |
| Sessions 1–37 | 5485.50 | 7864.80 | 3954.95 | 5578.08 |
| Sessions 1–41 | 5496.31 | 7786.67 | 3974.94 | 5557.97 |

This measures the combined effect of four new rows, a wider range and a
new coefficient. It does not attribute the move to the knot alone.

## Pivots at the example threshold

The four series share the same observation locations and weights, hence
the same initial matrix. R's independent minimum eigenvalues and
diagonal pivots on that scaled matrix give the following outcomes under
the specified `1e-10` minimum.

| Design | Penalty | Smallest eigenvalue | Smallest pivot | Outcome |
| --- | ---: | ---: | ---: | --- |
| Four supported knots | 100 | 0.462985 | 0.707143 | Converged |
| Five supported knots | 100 | 0.459609 | 0.709522 | Converged |
| Eight fixed knots, two distant | 100 | 0.732632 | 0.925981 | Converged |
| Five supported knots | 1e13 | 1.09627e-10 | 2.53576e-10 | Converged |
| Five supported knots | 1e14 | 1.09624e-11 | 2.53575e-11 | Unidentified, pivot |

The distant knots are at −200 and 241 with observed sessions 1–41.
The comparison includes both sides of the node merge threshold,
the outside node values, interpolation within the range and clamping.
Only the identity transform is supported.

## Burn-in and solve counts

On the five supported knots at penalty 100, the table gives R's scale
in points and the native production count of reweighted solves, including
burn-in, at tolerance `1e-12`, budget 500, multiple 1.345 and floor 0.01.

| Freeze after | DAX scale / solves | SMI scale / solves | CAC scale / solves | FTSE scale / solves |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 59.9911 / 19 | 118.5713 / 11 | 71.3884 / 10 | 68.4009 / 18 |
| 5 | 57.4512 / 19 | 119.3423 / 11 | 71.8649 / 7 | 61.2333 / 22 |
| 20 | 57.4512 / 21 | 119.3421 / 21 | 71.8649 / 21 | 61.2353 / 21 |

On this panel the first five adapting solves have the greatest effect
on the FTSE scale. The similarity between five and twenty adapting
solves here does not establish a universal burn-in or a budget for a
constrained ladder. All four markets cover one historical window. A
production credit universe can have different weights, thin cells,
longer tails and contamination.

## Reproduction

The 2027-01-01 measurements used the worktree based on `54cce58c9851`
with the new reference panel, native arm64 macOS and Rust 1.100.1,
development profile. Read `iterations` from the public fit diagnostics for
each `freeze_*` input. The counts describe work done and do not supply
correctness targets. The [goldens](../../../../goldens/data/curve_fit/real_cohorts.md)
compare scales, knots, pivots, outcomes, nodes and served values with R.
