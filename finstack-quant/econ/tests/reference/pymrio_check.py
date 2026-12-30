"""Replay the two-region hand controls in pymrio, independent of Quant.

Run with uv run --no-project --with pymrio==0.8.0 python finstack-quant/econ/tests/reference/pymrio_check.py.
The fixed targets and the treatment of direct emissions are in footprint.md.
"""

from numpy.testing import assert_allclose, assert_array_equal
import pandas as pd
import pymrio

producers = pd.MultiIndex.from_tuples([("A", "goods"), ("B", "services")], names=["region", "sector"])
uses = pd.MultiIndex.from_tuples([("A", "home"), ("B", "home")], names=["region", "category"])
sales = pd.DataFrame([[20.0, 5.0], [20.0, 0.0]], index=producers, columns=producers)
demand = pd.DataFrame([[70.0, 5.0], [10.0, 20.0]], index=producers, columns=uses)
order = pd.DataFrame([[7.8, 0.0], [0.0, 0.0]], index=producers, columns=uses)
production = pd.DataFrame([[10.0, 10.0]], index=["CO2"], columns=producers)

output = pymrio.calc_x(sales, demand)
trade = pymrio.calc_gross_trade(sales, demand)
technology = pymrio.calc_A(sales, output)
requirements = pymrio.calc_L(technology)
intensities = pymrio.calc_S(production, output)
multipliers = pymrio.calc_M(intensities, requirements)

assert_array_equal(output, [[100], [50]])
assert_array_equal(trade.bilat_flows, [[0, 10], [30, 0]])
assert_allclose(technology, [[0.2, 0.1], [0.2, 0]], atol=1e-12, rtol=0)
assert_allclose(intensities, [[0.1, 0.2]], atol=1e-12, rtol=0)
assert_allclose(multipliers, [[0.1794871794871795, 0.21794871794871795]], atol=1e-12, rtol=0)
assert_allclose(pymrio.calc_e(multipliers, demand), [[14.74358974358974, 5.256410256410257]], atol=1e-12, rtol=0)
assert_allclose(pymrio.calc_e(multipliers, order), [[1.4, 0]], atol=1e-12, rtol=0)
