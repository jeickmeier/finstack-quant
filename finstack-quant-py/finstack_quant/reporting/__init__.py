"""Notebook charts and styled pandas tables for financial analysis.

An object that can draw itself has a ``plot``: ``curve.plot()`` draws its main
chart and ``curve.plot.discount_factors()`` another one. Tab completion after
``curve.plot.`` lists them, and :mod:`~finstack_quant.reporting.accessors`
documents them. Use a sweep such as PriceProfile to collect valuations by scenario.
Charts comparing independent results are functions in :mod:`~finstack_quant.reporting.plots`.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> left, right = Figure().subplots(1, 2)
>>> curve.plot(ax=left) is left
True
>>> curve.plot.discount_factors(ax=right) is right
True
"""

from . import accessors, credit, plots, tables
from ._sweeps import (
    CdsOptionSmile,
    CdsSpreadCurve,
    EstimateProfile,
    ExecutionCost,
    FuturesCurve,
    FxForwardCurve,
    HorizonSweep,
    McConvergence,
    MetricGrid,
    PikToggle,
    PrepaymentSensitivity,
    PriceProfile,
    PriceSpread,
    PriceYield,
    TrancheLosses,
)

__all__ = [
    "CdsOptionSmile",
    "CdsSpreadCurve",
    "EstimateProfile",
    "ExecutionCost",
    "FuturesCurve",
    "FxForwardCurve",
    "HorizonSweep",
    "McConvergence",
    "MetricGrid",
    "PikToggle",
    "PrepaymentSensitivity",
    "PriceProfile",
    "PriceSpread",
    "PriceYield",
    "TrancheLosses",
    "accessors",
    "credit",
    "plots",
    "tables",
]
