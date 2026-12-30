"""Composable Matplotlib charts for ad hoc analysis of Finstack results.

A market curve, cashflow schedule, ``Performance`` or ``ValuationResult`` draws
itself, as in ``curve.plot()``: see :mod:`~finstack_quant.reporting.accessors`.
The functions here compare independent marks, histories, fits and tests.

Each call draws into one axes and returns it. Omit ``ax`` for a new figure.
Empty panels receive Finstack's cobalt theme. Drawing on an existing series
keeps the panel's color cycle. No global Matplotlib settings are changed.
Install the ``plots`` or ``notebooks`` extra to draw charts.

Amount axes carry thousands separators and never an offset or exponent.
Charts of cash flows, balances, values, P&L and losses read amounts from one
million in millions ("USD m") and from one billion in billions ("USD bn"),
with the scale in the axis label; repricing and metric charts keep whole
units. Only tick and label text change: the plotted data stay in currency
units, so overlays such as ``ax.axvline(value.amount)`` use the original
amounts. An overlay or shared axis keeps the first chart's scale, and a
label the caller set before plotting keeps whole units. A ``unit=``
argument names values entered in another unit and keeps them unscaled.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant import econ
>>> from finstack_quant import reporting
>>> fit = econ.linear(
...     [[1], [2], [3], [4]], [2, 3, 6, 7], {"names": ["x"], "intercept": True, "covariance": "hc1", "level": 0.95}
... )
>>> left, right = Figure().subplots(1, 2)
>>> fit.plot(ax=left) is left
True
>>> fit.plot.residuals(ax=right) is right
True
"""

from ._credit_derivatives import cds_legs
from ._econometrics import forecast_fan
from ._fixed_income import spread_duration
from ._instruments import metric_comparison
from ._metrics import metric_history
from ._private_markets import fund_multiples, property_coverage
from ._regression import coefficients, metric_tests
from ._scenarios import scenario_comparison
from ._valuation import cs01

__all__ = [
    "cds_legs",
    "coefficients",
    "cs01",
    "forecast_fan",
    "fund_multiples",
    "metric_comparison",
    "metric_history",
    "metric_tests",
    "property_coverage",
    "scenario_comparison",
    "spread_duration",
]
