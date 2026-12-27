"""Notebook charts and styled pandas tables for financial analysis.

An object that can draw itself has a ``plot``: ``curve.plot()`` draws its main
chart and ``curve.plot.discount_factors()`` another one. Tab completion after
``curve.plot.`` lists them, and :mod:`~finstack_quant.reporting.accessors`
documents them. Charts of several objects, plain dictionaries or generic
tables are functions in :mod:`~finstack_quant.reporting.plots`.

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

from . import accessors, plots, tables

__all__ = ["accessors", "plots", "tables"]
