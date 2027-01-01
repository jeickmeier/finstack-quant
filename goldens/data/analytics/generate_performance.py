"""Regenerate ``performance.json`` with Python ``decimal`` and ``fractions``.

Run from the repository root::

    uv run --no-sync python goldens/data/analytics/generate_performance.py

The input is a panel of ten years of daily returns for ten funds, 2,520 weekdays. Each
fund moves with a common market return and has its own noise, from ``random.Random`` with
a fixed seed. Returns are decimals rounded to six places, so 0.012345 is 1.2345%.

- Correlation: centered dot products over the product of the centered norms.
- Regression of the last fund on the first three with an intercept: the normal equations,
  solved exactly in rational arithmetic. Alpha is the intercept times 252. Residual
  volatility uses 2,516 degrees of freedom, times the square root of 252, and adjusted
  R squared uses the same degrees of freedom.
- Drawdown of the first fund: wealth over its running maximum, which starts at one, less one.
  Its lowest value is the maximum drawdown.
- Monthly statistics of the first fund: returns compounded by calendar month. A month wins
  above zero and loses below it. The profit factor is total gains over total losses, the
  payoff ratio is the mean win over the mean loss, the CPC index is the win rate times both,
  and the Kelly fraction is the win rate less the loss rate over the payoff ratio.
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
from fractions import Fraction
from itertools import groupby
import json
from pathlib import Path
import platform
import random
from typing import Any

OUT = Path(__file__).resolve().parent / "performance.json"
FUNDS, ROWS, SEED, YEAR = 10, 2520, 20261230, 252
FACTORS = 3

getcontext().prec = 60


def decimal(value: Fraction) -> Decimal:
    """A rational number to 60 digits."""
    return Decimal(value.numerator) / Decimal(value.denominator)


def panel() -> dict[str, Any]:
    """Weekdays from 2015 and the returns that end on each of them."""
    rng = random.Random(SEED)
    days = [dt.date(2015, 1, 2)]
    while len(days) <= ROWS:
        day = days[-1] + dt.timedelta(1)
        while day.weekday() > 4:
            day += dt.timedelta(1)
        days.append(day)
    market = [rng.gauss(0.0004, 0.01) for _ in range(ROWS)]
    series = [[round((0.4 + 0.1 * fund) * move + rng.gauss(0.0, 0.006), 6) for move in market] for fund in range(FUNDS)]
    return {
        "dates": [day.isoformat() for day in days],
        "series": series,
        "kind": "returns",
        "ticker_names": [f"FUND{fund}" for fund in range(FUNDS)],
        "frequency": "daily",
    }


def correlation(series: list[list[Fraction]]) -> list[list[float]]:
    """Pearson correlation of every pair."""
    centered = []
    for values in series:
        mean = sum(values) / len(values)
        centered.append([value - mean for value in values])
    products = [[sum(a * b for a, b in zip(x, y, strict=True)) for y in centered] for x in centered]
    return [
        [
            float(decimal(products[i][j]) / (decimal(products[i][i]) * decimal(products[j][j])).sqrt())
            for j in range(len(series))
        ]
        for i in range(len(series))
    ]


def solve(matrix: list[list[Fraction]], target: list[Fraction]) -> list[Fraction]:
    """Exact Gauss-Jordan elimination of a positive definite system."""
    rows = [[*row, value] for row, value in zip(matrix, target, strict=True)]
    for pivot in range(len(rows)):
        rows[pivot] = [value / rows[pivot][pivot] for value in rows[pivot]]
        for other in range(len(rows)):
            if other != pivot:
                scale = rows[other][pivot]
                rows[other] = [a - scale * b for a, b in zip(rows[other], rows[pivot], strict=True)]
    return [row[-1] for row in rows]


def regression(series: list[list[Fraction]]) -> dict[str, Any]:
    """Ordinary least squares of the last fund on the first ones."""
    y = series[-1]
    design = [[Fraction(1)] * len(y), *series[:FACTORS]]
    cross = [[sum(a * b for a, b in zip(u, v, strict=True)) for v in design] for u in design]
    coefficients = solve(cross, [sum(a * b for a, b in zip(u, y, strict=True)) for u in design])
    mean = sum(y) / len(y)
    total = sum((value - mean) ** 2 for value in y)
    residual = sum(
        (value - sum(c * column[row] for c, column in zip(coefficients, design, strict=True))) ** 2
        for row, value in enumerate(y)
    )
    freedom = len(y) - len(design)
    return {
        "n_obs": len(y),
        "alpha": float(coefficients[0] * YEAR),
        "betas": [float(value) for value in coefficients[1:]],
        "r_squared": float(1 - residual / total),
        "adjusted_r_squared": float(1 - (residual / freedom) / (total / (len(y) - 1))),
        "residual_vol": float(decimal(residual / freedom * YEAR).sqrt()),
    }


def drawdown(returns: list[Decimal]) -> list[float]:
    """Loss from the running peak after every return."""
    wealth = peak = Decimal(1)
    path = []
    for value in returns:
        wealth *= 1 + value
        peak = max(peak, wealth)
        path.append(float(wealth / peak - 1))
    return path


def longest(signs: list[bool]) -> int:
    """Length of the longest run of true values."""
    return max((len(list(run)) for value, run in groupby(signs) if value), default=0)


def monthly(dates: list[str], returns: list[Decimal]) -> dict[str, Any]:
    """Win and loss statistics of calendar-month returns."""
    months = []
    for _, rows in groupby(zip(dates[1:], returns, strict=True), key=lambda row: row[0][:7]):
        wealth = Decimal(1)
        for _, value in rows:
            wealth *= 1 + value
        months.append(wealth - 1)
    wins = [value for value in months if value > 0]
    losses = [value for value in months if value < 0]
    win_rate, loss_rate = Decimal(len(wins)) / len(months), Decimal(len(losses)) / len(months)
    average_win, average_loss = sum(wins) / len(wins), sum(losses) / len(losses)
    payoff, factor = average_win / -average_loss, sum(wins) / -sum(losses)
    return {
        "n_obs": len(months),
        "wins": len(wins),
        "losses": len(losses),
        "consecutive_wins": longest([value > 0 for value in months]),
        "consecutive_losses": longest([value < 0 for value in months]),
        "best": float(max(months)),
        "worst": float(min(months)),
        "win_rate": float(win_rate),
        "avg_return": float(sum(months) / len(months)),
        "avg_win": float(average_win),
        "avg_loss": float(average_loss),
        "payoff_ratio": float(payoff),
        "profit_factor": float(factor),
        "cpc_index": float(win_rate * factor * payoff),
        "kelly_risk_fraction": float(win_rate - loss_rate / payoff),
    }


def main() -> None:
    """Write the fixture."""
    inputs = panel()
    exact = [[Fraction(value) for value in values] for values in inputs["series"]]
    first = [Decimal(value) for value in inputs["series"][0]]
    path = drawdown(first)
    suite = {
        "meta": {
            "suite_id": "performance",
            "description": "Correlation, regression, drawdown and monthly statistics of ten years of daily returns",
            "reference_source": {
                "name": "Python fractions, and decimal at 60 digits",
                "version": f"Python {platform.python_version()}",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/analytics/generate_performance.py",
                "command": "uv run --no-sync python goldens/data/analytics/generate_performance.py",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"absolute": 1e-12}},
        },
        "cases": [
            {
                "id": "daily_funds",
                "panel": inputs,
                "correlation": correlation(exact),
                "regression": regression(exact),
                "drawdown": path,
                "max_drawdown": min(path),
                "monthly": monthly(inputs["dates"], first),
            }
        ],
    }
    OUT.write_text(json.dumps(suite, separators=(",", ":")) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
