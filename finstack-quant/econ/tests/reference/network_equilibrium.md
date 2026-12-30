# D119 · CES production network equilibrium

The model follows the constant-returns production-network setting of
[Baqaee and Farhi](https://doi.org/10.3386/w24007). A representative
household owns factors and receives all profits. Final expenditure stays
fixed at benchmark nominal GDP. Wages and prices start at one. Supplies
are exogenous and factor-specific. Real GDP is fixed nominal spending
divided by the household unit expenditure index.

## Calibration

Use balanced supplier rows, purchaser columns and final sales from the
same vintage. Let gross sales be x and benchmark gross markups be m.
Sector j has cost x[j] / m[j]. Deduct intermediate purchases from that
amount to obtain primary cost excluding profits. Reject negative residual
cost, markups below one, inactive industries and unfunded factors.
Dividing inputs and payments by cost yields each sector's CES weights.
Use a single factor by default. A category split applies the supplied
fractions to each primary cost. Explicit payments are sector rows with
factor columns and must sum to each sector's primary cost.

With explicit adjustment enabled, replace negative transactions or final
sales by zero before deriving margins. Report the original signed values,
seller and any purchaser. If supplied, reported output and primary margins
must still agree with the adjusted flows. Use the balancing operation
separately if a new set of controls is needed.

## Solving and error conventions

The CES unit cost is the weighted power mean of input prices with power
one minus elasticity. At unit elasticity the index is the weighted
geometric mean. For small log deviations the implementation uses
`expm1` and `log1p` to retain accuracy near this limit. For two nests,
aggregate intermediates using their normalized conditional weights, then
combine that bundle with individual factors. Household substitution
acts on final goods with expenditure weights from final sales.

The inner price equation multiplies the normalized cost index by the
markup ratio and divides by the productivity ratio. Sparse Newton uses
the transposed intermediate cost-share system. The alternative fixed
point puts 80 percent weight on the new log prices. The goods-market
solve uses the corresponding untransposed shares divided by current
gross markup. Subsidies from log markup changes are permitted when the
shocked system remains productive. Gross quantities equal sales divided
by prices. Profits equal sales less costs.

Broyden updates the log wages using log factor supply over demand.
Backtracking requires improvement in the largest absolute error.
At each accepted wage vector the history records the inner iterations
and the price, goods and factor residual maxima. Price and factor errors
are in log units. Goods error is relative to each sector's own sales.
A failed solve, nonpositive active equilibrium or exhausted budget
returns an error. The dense input and full share output remain subject
to the workspace limit even when the sparse solves fit.

## Independent controls

Run `Rscript --vanilla finstack-quant/econ/tests/reference/network_equilibrium.R`
from the workspace root. The [offline reference](network_equilibrium.R)
uses R 4.6.1, level-form power means, a dense LAPACK sales solve and one
joint four-dimensional Newton system for the price and wage equations.
Centered numerical derivatives use step 1e-5. Final residuals must be
below 1e-13. The Rust tests call only the public equilibrium operation.
They compare levels to the fixed R outputs within absolute 2e-9, allowing
for exponentiation and scaling by sales above 100, and independently
check that every final error meets the requested 1e-12 tolerance.

In the two-sector example, unit markups give primary costs 60 and 45.
A category split of 80 and 20 percent yields aggregate payments 84 and 21.
With all substitution elasticities equal to one, a log productivity
increase of 0.078 in the first sector gives log prices -0.10 and -0.01
from the two linear cost equations. Gross sales remain 100 and 50.
The tests include elasticities on both sides of one at distance 1e-12.

With one good and no intermediates, 10 percent higher productivity
raises 100 units of real output to 110. Doubling the endowment raises
it to 220 and halves the wage. Doubling the markup then shifts 50 of
the fixed 100 monetary units to profit, leaving real output unchanged.

The nonlinear reference combines sector elasticities 0.6 and 1.4,
household elasticity 1.5, two explicitly paid factors, markups 1.1
and 1.2 and simultaneous log shocks to technology, factor supplies
and markups. Real GDP is 112.1306073169153 in the single-nest case
and 112.260948172036 after introducing intermediate elasticities
1.8 and 0.5. Both price methods must recover the same external controls.
