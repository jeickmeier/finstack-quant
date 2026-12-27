"""The base class of the ``obj.plot`` chart helpers.

Examples:
--------
>>> from finstack_quant.core.market_data import DiscountCurve
>>> from finstack_quant.reporting.plots._accessor import _ObjectPlots
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> isinstance(curve.plot, _ObjectPlots)
True
"""

from __future__ import annotations

from typing import Any


class _ObjectPlots:
    """Charts bound to one engine object. Calling the helper draws the main chart, if there is one."""

    __slots__ = ("_obj",)

    def __init__(self, obj: Any) -> None:
        self._obj = obj
