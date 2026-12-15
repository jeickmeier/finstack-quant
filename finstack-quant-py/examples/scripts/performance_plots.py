"""Compare return and drawdown histories on a common date axis."""

from __future__ import annotations

import datetime as dt
import math

import matplotlib.pyplot as plt
import pandas as pd

from finstack_quant.analytics import Performance
from finstack_quant.reporting import plots


def main() -> None:
    idx = pd.bdate_range("2021-01-04", "2024-12-31")

    rets = [0.0005 + 0.003 * math.sin(i / 7.0) for i in range(len(idx))]
    returns = pd.DataFrame({"Global Macro Composite": rets}, index=idx)

    # 2) Compute analytics (you own the config).
    perf = Performance.from_returns(
        returns, initial_date=dt.date(2020, 12, 31), frequency="daily", benchmark_ticker="Global Macro Composite"
    )

    fig, (top, bottom) = plt.subplots(2, 1, sharex=True, figsize=(10, 6), layout="constrained")
    plots.cumulative_returns(perf, ax=top)
    plots.drawdown(perf, ax=bottom)
    fig.savefig("performance.png", dpi=150)


if __name__ == "__main__":
    main()
