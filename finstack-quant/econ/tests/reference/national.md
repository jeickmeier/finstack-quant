# National input-output controls · 29 December 2026

The [sector tests](../macro_econ/input_output.rs) and
[balancing and decomposition tests](../macro_econ/balance.rs) use hand
accounts and [fixed base R 4.6.1 results](../../../../goldens/data/econ/io.json). The
[offline worksheet](../../../../goldens/data/econ/io.R) solves independent demand, transposed price,
augmented household and Newton margin systems. Sector checks use 1e−12
times the larger of one and the absolute target. Iterative balancing and
decomposition examples use 1e−9 on that scale, with separate absolute
bounds for the tiny bridge and the signed cancellation case.

## Demand, prices and linkages

Supplier rows and buyer columns give the transaction matrix
`[[20,5],[20,0]]`. Final demand is `[75,30]`, output `[100,50]` and
primary inputs `[60,45]`. Dividing columns by buyer output gives A.
Dividing rows by supplier output gives B. Write L and G for the
inverses of I − A and I − B. The open model treats the demand shock
and the cost experiment independently. Here c is the sum of cost and
tax increments in decimal units and x is baseline output.

| Quantity | Operation | Fixed example |
| --- | --- | --- |
| Output change in table units | L times demand shock [7.8, 0] | [10, 2] |
| Primary input change | Baseline primary input rates times output change | [6, 1.8] |
| Leontief price change | Lᵀ c for c = [0.078, 0] | [0.10, 0.01] |
| Descriptive Ghosh price change | G c | [0.10, 0.04] |
| Ghosh value change in table units | Gᵀ (x ⊙ c) | [10, 0.5] |

The value response equals x ⊙ (Lᵀ c). The descriptive price response
uses the [pinned Julia allocation convention](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/price.jl).
The three-sector reference in the Rust test comes from running
`solve(diag(3) - B, price)` after the price vector definition in
[io.R](../../../../goldens/data/econ/io.R). The result is [0.06280886627906976, 0.00033369670542635592,
0.03655220445736434]. Direct calls to `io_price_model` in Julia 1.13.5
with MacroEconometricModels 2.1.0 reproduced both examples within 1e−12.

The price dual reuses the demand LU factors in transposed triangular
solves. The code checks both price equations and the allocation value
equation against their original systems. In the 33-sector hand case only
the first industry sells 20 to the last, all outputs are 100, and there
are no two-step paths. Both inverses are the identity plus 0.2 in the
upper-right corner. This link crosses the boundary of a 32-column
identity block. Demand of 10 in the last industry requires 2 upstream.
A cost increase of 0.1 in the first industry passes through as 0.02
downstream, while the descriptive allocation response there is zero.

Gross-output concentration divides each output by 150 and sums squared
shares, giving 5/9. Domar weights use total value added of 105. Their
squared sum is 12500/11025, about 1.13378685. This matches
[Julia's Herfindahl field](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/network.jl).
Downstreamness equals the open output multipliers [20/13, 15/13].
Quant uses Ghosh row sums for upstreamness, counts distinct other
trading partners for degree and reports population dispersion across
active sectors. Julia's network statistics use Leontief row sums,
weighted technical-coefficient sums and sample dispersion. The two
Rasmussen forward conventions are selectable as separate result fields.

## Household closure

Quant uses supplied labor income for the income coefficient and divides
explicit household purchases by total labor income. For the three-sector
case, households spend [13, 8, 16] out of 46. The explicit fourth account
in R gives closed output multipliers [2.53887401, 2.94911669, 2.74538765].
Zero purchases leave the open multipliers unchanged. If households
purchase every final sale, the augmented system has no exogenous leakage
and the closed inverse is singular.

[Julia's multiplier routine](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/multipliers.jl)
uses total primary inputs for open income, returning [1, 1, 1] here.
For closure it uses the first primary-input row for compensation and the
shares of all final sales [25, 25, 38] out of 88 for spending. The pinned
run gave [3.10436674, 3.59615193, 3.36620012]. These are separate household
assumptions.

## Balancing and change attribution

RAS permits zero targets to remove positive entries. GRAS preserves
strict signs and can retain offsetting flows on a zero net margin.
The solver checks disconnected support blocks independently, including
signed blocks whose global net imbalances cancel. In nonnegative tables
each target must fit within the combined targets of adjacent margins.
Both checks use 64 machine epsilons at the relevant accounting scale.
A row that can sell only to a column of capacity 1 cannot sell
1.00000000001, even though the error lies below the default stopping
tolerance. A feasible link of 1e−10 survives scaling by row factors
2 and 1/2. These necessary checks leave more complex joint support
constraints to the iterative solve. Exhausting the sweep budget returns
an error.

In fixed-account mode the solver returns the entire repaired national
table, preserving output, final sales and primary inputs. With the two
sectors above and prior rows [1, 1] and [1, 0], the structural zero
forces sales of 20 from the second industry to the first. The remaining
purchase margins pin the first row to [20, 5]. Supplying this table
directly to the national solver gives the same 10 and 2 output changes.

The signed control fixes output at 10 in each of three industries.
Sales of [7, 15, 10.5] to final users and primary inputs [6.5, 17, 9]
require net row totals [3, −5, −0.5] and column totals [3.5, −7, 1].
These five nonzero cells form a tree, so the margins uniquely pin the
rows to [4, −1, 0], [0, −6, 1] and [−0.5, 0, 0]. GRAS returns these
rows and the signed adjustments. The national Leontief solver rejects
negative flows. A separate one-sector case with output 10, final sales
−1 and primary inputs −1 requires intermediate sales of 11 under GRAS.

With unchanged technology and permuted current labels, the two-sector
demand shock contributes [10, 2] additively and [1.10, 1.04] as ratios.
Positive endpoint outputs cannot guarantee valid growth ratios. If each
period swaps supplier and assembler, switching demand alone can leave
one assembler with no sales. The ratio decomposition rejects that path.

A separate two-destination example assigns each destination to its own
supplier and has no intermediate flows. Reallocating final demand from
[60, 40] to [25, 75] keeps total sales at 100. The order destination,
technology, product mix, level and its reverse both attribute [−35, 35]
to destination alone. A direct pinned Julia `sda` run agreed on all four
effects. The [three-sector R fixture](../../../../goldens/data/econ/io.json) separately checks all four
nonzero effects under a label permutation.

In the entry and exit case, one supplier sells 60 to a continuing use and
40 to a retiring use. In the later year the continuing use buys 50 and a
new destination buys 50 from the second supplier. For an absent use there
is no observation of product mix, so both paths hold its composition at
the only observed mix. At every switch each positive destination
retains a complete set of product shares. With fixed aggregate demand of
100 and unchanged technology, the whole change [−50, 50] belongs to
destination, leaving zero product-mix, technology and level effects.

## CRAN comparison · 29 December 2026

`mise run econ-r-test --stage 11 --install` provisions the local project
library. Omit `--install` for an offline replay. The [package study](../../../../goldens/data/econ/stage11_packages.R)
passed eight controls with R 4.6.1 and leontief 0.5. The runner checks
dimensions, finiteness and absolute error at most 1e−12.

In this release `input_requirement` and `output_allocation` divide by
the supplied vector directly. The R help labels it final demand. Passing
75 and 30 produced a first technical coefficient of 0.2666667. Matching
the national definitions requires the independently supplied gross
outputs 100 and 50. Final demand of 75 and 30 enters `equilibrium_output`.
The controls cover both coefficient matrices, the inverse, base output,
the order of 7.8, output multipliers and both dispersion indices. The
inverse has rows (50/39, 5/39) and (10/39, 40/39). Normalized column
sums are 8/7 and 6/7 and normalized row sums are 22/21 and 20/21.
