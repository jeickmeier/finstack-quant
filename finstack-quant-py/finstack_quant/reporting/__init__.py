"""Notebook charts and styled pandas tables for financial analysis.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve
>>> from finstack_quant.reporting import plots
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> left, right = Figure().subplots(1, 2)
>>> plots.yield_curve(curve, ax=left) is left
True
>>> plots.discount_factors(curve, ax=right) is right
True
"""

from . import plots, tables

__all__ = ["plots", "tables"]
