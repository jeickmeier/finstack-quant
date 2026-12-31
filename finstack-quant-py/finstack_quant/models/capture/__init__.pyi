"""Observe selected trajectories and complete lattice levels from base pricing.

Request capture during pricing. For an instrument, pass
``extras={"capture": {"paths": {"mode": "sample", "count": 10, "seed": "42"}}}``
or ``extras={"capture": {"tree": {"levels": 5}}}``. Sample counts refer to
physical paths. Antithetic legs have separate identifiers. Selection does
not consume pricing draws. Use ``"mode": "all"`` without count and seed to
keep all trajectories. In-memory capture retains at most 100,000 paths and
512,000,000 bytes. To stream a larger run use :func:`with_path_chunks`.

By default the path request includes ``states``, ``cashflows`` and ``events``.
Set all three to False for scalar outcomes only. Set ``payoffs`` to True
for available intermediate payoff snapshots. Tree defaults retain the
first five complete levels, up to 4,096 nodes. Set ``start_step``, ``levels``
and ``max_nodes`` for a different consecutive window.

Examples
--------
>>> from finstack_quant.models.monte_carlo import EuropeanPricer
>>> market = dict(
...     spot=100, strike=100, rate=0.03, dividend_yield=0, volatility=0.2, time_to_expiry=1.0, option_type="call"
... )
>>> grid = {"type": "times", "times": [0.0, 1.0]}
>>> result = EuropeanPricer(8, 1, False, False).price_gbm(market, grid, capture={"mode": "all"}, currency="USD")
>>> result.capture.paths.to_numpy().shape
(8, 2, 1)
"""

from __future__ import annotations

from finstack_quant.models.capture._datasets import (
    PathDataset as PathDataset,
    PricingCapture as PricingCapture,
    TreeDataset as TreeDataset,
    with_path_chunks as with_path_chunks,
)

__all__ = ["PathDataset", "PricingCapture", "TreeDataset", "with_path_chunks"]
