# Input-output comparisons · 29 December 2026

Run `mise run econ-julia-test --stage 11` from the workspace root. The
[inventory](inventory_check.jl) verifies the pinned public API before the
[study](io_check.jl) runs. Julia 1.13.5 and
[MacroEconometricModels.jl 2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/io)
use a single Julia thread and one BLAS thread.

The stage run passed 180 numerical comparisons, including checks of
documented differences. The largest absolute error was 1.284e−13 or
less in a two-nest fixed-point log quantity. This run exercises the
external package. Quant tests run separately.

Each counted comparison checks array dimensions and a maximum absolute
error of 1e−12. The equilibrium solver tolerance is 1e−13. Labels,
convergence, file integrity, sparsity, singular closure and the two
frontier distance checks described below are separate assertions.
The targets below were prepared by hand or offline in R 4.6.1.
No economic model is reimplemented in the runner.

## Domestic accounts and balancing · 11.1–11.2

The [asymmetric table](../../../../finstack-quant/econ/tests/macro_econ/input_output.rs) has output
(100, 50), final demand (75, 30) and primary payments (60, 45).
The demand increase (7.8, 0) yields output changes (10, 2) and value-added
changes (6, 1.8). Both price conventions, both coefficient matrices,
the Leontief inverse, downstreamness and the Ghosh-based Rasmussen
indices have independent targets.

The following definitions affect interpretation.

- Julia's concentration is the sum of squared Domar weights, 1.13378685.
  Quant reports that statistic separately from its gross-output
  concentration of 0.55555556. Julia's upstreamness uses Leontief row
  sums (1.41025641, 1.28205128). Quant's Ghosh row sums are
  (1.34615385, 1.53846154). Julia reports row and column sums of the
  technical matrix as degrees and sample multiplier dispersion 0.27196415.
  Quant counts distinct counterparties and reports population dispersion.
  Average propagation lengths use the elementwise ratios of L(L−I) to
  L−I. Here L is the Leontief inverse.
- A fixed B output level of 50 in Julia is a zero change in Quant.
  The requested demand shock (8, 0) raises output by (10, 0). Julia
  retains that request in `dy`. Quant reports implied demand (8, −2).
- In the [three-sector example](../io.R) all primary payments together
  exhaust value added. Julia returns unit income multipliers. Quant's
  labor-only multipliers are (0.48257328, 0.55215904, 0.52978137).
  The Julia closed-output control comes from a four-account R solve
  with the household column (25, 25, 38) divided by 88 and labor
  receipts (15, 13, 18) divided by industry output. The Quant example
  specifies household purchases (13, 8, 16) out of labor income 46.
- For one industry selling 20 to itself and 80 to final users, 40 goes
  to labor, 40 to other primary inputs and five jobs support production.
  Normalized household expenditure in Julia gives closed output 2.5
  and employment 0.125 per demand unit. Spending half of wages in the
  [Quant study](../../../../finstack-quant/econ/tests/reference/national.md) gives 5/3 and 1/12. With only one
  primary row in the two-industry example, closing all income removes
  every leakage. Julia raises a singular matrix exception.
- The four extraction checks remove the one industry's purchases, sales,
  both or half of both. Halving both scales the self-input once and
  leaves 40 of final demand, producing an output loss of 500/9.

The [balancing controls](../../../../finstack-quant/econ/tests/macro_econ/balance.rs) include four unit
cells with target margins (3, 7) and (4, 6). The [R controls](../io.json)
cover asymmetric RAS, signed GRAS, four-factor polar decomposition,
demand and prices. A single industry changing its technical coefficient
from 0.2 to 0.5 and final demand from 80 to 100 gives additive effects
(67.5, 32.5) and multiplicative effects (1.6, 1.25).

## Regions, emissions, value chains and readers · 11.3–11.5

The same two industries now each occupy one region. Demand by destination
has rows (70, 5) and (10, 20). Bilateral sales are 10 and 30.
Production emits 10 kt in each region, giving direct intensities 0.1
and 0.2. Applying those to the Leontief inverse gives multipliers
(0.17948718, 0.21794872). One extra kt per destination for direct
final use gives consumption footprints (15.74358974, 6.25641026).
The demand shock adds 1.4 kt. Combining regions yields 150 output,
105 value added and 22 kt consumption.

In the [three-region chain](../../../../finstack-quant/econ/tests/macro_econ/value_chain.rs) A sells an
input worth 4 to B, which adds 6 and exports a final good worth 10 to C.
C separately produces 2 for its own consumers. A's value passes through B
to a third country, the third decomposition term. B's exports have
domestic final content of 6 and foreign content of 4, the first and
seventh terms. The remaining terms vanish. In a second case A exports
20 for final use and 50 as inputs that B returns to A in finished goods.
Those 50 are returning domestic value for A and foreign content for B.
Pure double counting is zero.

The generic CSV has two lines, `20,5,75` and `20,0,30`, each terminated
with LF. Its SHA-256 was prepared with `shasum -a 256`. A separate
synthetic ICIO CSV adds destination columns, value added and totals.
The study follows the parsed table through trade, a CO₂ impact and
a competitive Cobb–Douglas productivity shock. The first sector's
10% productivity improvement gives log real output growth of
0.09077160, the sector's Domar weight times log(1.1).
These fixtures cover delimited text only. They do not establish
coverage of provider vintages, live acquisition or workbook and archive
extensions.

The [sparse study](../../../../finstack-quant/econ/tests/reference/sparse_io.md) supplies the four-industry
LAPACK reference. Julia's ordinary IO calls reproduce the entire inverse
and unit demand and price responses for D. These are numerical controls
for the forward and transpose paths in Quant. The pinned public Julia
IO calls do not test Quant's sparse LU storage, grouped adjoints or
8,001-sector memory boundary.

The 512-industry test uses Julia's dense table constructor and verifies
that the resulting production network stores its shares sparsely. Each
independent producer has cost weight 1/512. A common log productivity
change has zero curvature. For household elasticity two the first
producer's own curvature is 511/512². Both comparisons call the
directional routine without constructing a full productivity Hessian.

## Equilibrium and aggregation · 11.6–11.7

With one competitive producer, no intermediates and one primary factor,
a 10% productivity increase raises real output 10% at unchanged wages.
Both Newton and damped fixed-point solves also recover the unshocked
benchmark.

For an independent nonlinear comparison, two competitive producers use
only the primary factor. Spending weights start at one half each. A 21%
increase in the first producer's productivity gives normalized prices
(1/1.21, 1). The CES price index is the equal-weight power mean of
these prices of order 1−σ. Real output is its reciprocal. Relative
sector quantities are price to the power −σ times the index to the
power σ−1. This yields log growth of 0.09304003 at σ = 0.5 and
0.09984533 at σ = 2, on opposite sides of the Hulten approximation
0.09531018. Differentiating the log index gives diagonal curvature
(σ−1)/4 and its negative off diagonal. The study checks both the dense
Hessian and curvature in the first-sector direction.

In the original two-industry economy with unit markups and elasticities,
cost and revenue Domar weights equal (100/105, 50/105). Goods-price
incidence is the negative transpose of the Leontief inverse. Wage
incidence under the nominal normalization, productivity curvature,
distance to the efficient frontier and the Harberger approximation
are all zero.

### Joint shocks, nests and factor markets

- A one-good economy with 10% higher productivity, twice the factor
  endowment and twice the markup has output ratio 2.2, wage 0.25
  and profit share 0.5. With two equal producers using separate
  factors, a unit log increase in the first endowment raises log output
  by 0.56185961 at household elasticity two. The [factor-market
  derivation](../../../../finstack-quant/econ/tests/reference/incidence.md) also gives the composite producer's
  response to cheaper intermediate inputs. Its first-order, directional
  second-order and exact effects are 0.25, 0.09375 and 0.28611904.
- The two-factor [joint R solve](../../../../finstack-quant/econ/tests/reference/network_equilibrium.R) supplies
  prices, wages, quantities, real GDP and profits for simultaneous
  productivity, endowment and markup changes. The runner uses fixed log
  changes from industry quantities relative to 100 and 50 and real GDP
  relative to 105. Nominal profit shares divide total profits by 105.
  Only the first two Julia prices refer to traded products in the nested
  model. Its other prices represent internal bundles.
- Explicit payments have factor rows in Julia and sector rows in Quant.
  With two nests, setting Julia's factor elasticities equal to the outer
  elasticities (0.6, 1.4) gives the same CES cost function as treating
  the two factors individually. Intermediate elasticities are 1.8 and
  0.5. Both Newton and fixed-point methods face the same targets.

### Distorted equilibria

With markups of 1.25 the two-industry table has primary costs of
40 and 35 after profits. Explicit payments give cost weights
(1.04347826, 0.54658385) and revenue weights (100/105, 50/105).
Julia's implicit single-factor calibration takes all primary income
as cost. This leaves the original technical shares in the cost system.
Dividing those shares by 1.25 in the revenue equations gives
(0.89113015, 0.42829511). Both conventions have independent controls.

For two equal final goods, one factor and markups (2, 1), a unit log
increase in the first markup gives wage (exp(−1) + 2)/3. Prices are
that wage times exp(1) for A and the wage for B. The exact log output
change is −0.26338252. Julia's finite decomposition combines the direct
markup effect −0.5 with a factor term 0.23661748. Quant's corresponding
local factor derivative is 1/3. They measure different changes.

Eliminating the distortion gives an exact log gain of 0.05889152.
The direct equilibrium call checks this to 1e−12. Both
`bf_misallocation` calls use the package's internal equilibrium
tolerance. Their distance checks use the [Rust solved-output
budget](../../../../finstack-quant/econ/tests/macro_econ/incidence.rs) of 1e−10. The efficient
Harberger loss is log(2)²/8.

One substantive difference remains. At the observed point the package
reports the same curvature matrix as at efficiency on this case, with
diagonal −1/4 and off-diagonal 1/4. Both its full and directional calls
produce curvature −0.12011325 along the log markup vector. Differentiating
the exact output function at the observed wedge gives diagonal −2/9 and
directional curvature −0.10676734, as in Quant. The runner checks the
reported Julia convention explicitly. The observed first-order term
−0.11552453 also reverses sign when the direction changes to removal.
