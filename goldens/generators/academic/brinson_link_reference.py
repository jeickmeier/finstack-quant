"""Regenerate the expected values of ``brinson_link.json``.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/brinson_link_reference.py

The ``periods`` in the file are its inputs. Each period is split into allocation,
selection and interaction. Carino's factors then scale the effects so that they add
up to the compounded active return.

References: Brinson and Fachler (1985), *Measuring Non-US Equity Portfolio Performance*,
Journal of Portfolio Management 11(3). Carino (1999), *Combining Attribution Effects
Over Time*, Journal of Performance Measurement 3(4).
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parents[2] / "data/portfolio/brinson_link.json"
EFFECTS = ("allocation", "selection", "interaction")

getcontext().prec = 65


def smoothing(portfolio: Decimal, benchmark: Decimal) -> Decimal:
    """Ratio of the log return gap to the simple return gap."""
    if portfolio == benchmark:
        return 1 / (1 + portfolio)
    return ((1 + portfolio).ln() - (1 + benchmark).ln()) / (portfolio - benchmark)


def link(periods: list[dict[str, Any]]) -> dict[str, Any]:
    """Compounded returns and linked effects."""
    # A return enters the engine as a binary64 number, so take its exact value.
    rows = [
        [
            (
                Decimal(sector["portfolio_weight"]),
                Decimal(sector["benchmark_weight"]),
                Decimal(sector["portfolio_return"]),
                Decimal(sector["benchmark_return"]),
            )
            for sector in period["sectors"]
        ]
        for period in periods
    ]
    totals = [(sum(wp * rp for wp, _, rp, _ in row), sum(wb * rb for _, wb, _, rb in row)) for row in rows]
    portfolio = benchmark = Decimal(1)
    for period_portfolio, period_benchmark in totals:
        portfolio *= 1 + period_portfolio
        benchmark *= 1 + period_benchmark
    whole = smoothing(portfolio - 1, benchmark - 1)
    linked = [[Decimal(0)] * len(EFFECTS) for _ in rows[0]]
    for row, (period_portfolio, period_benchmark) in zip(rows, totals, strict=True):
        scale = smoothing(period_portfolio, period_benchmark) / whole
        for effects, (wp, wb, rp, rb) in zip(linked, row, strict=True):
            effects[0] += scale * (wp - wb) * (rb - period_benchmark)
            effects[1] += scale * wb * (rp - rb)
            effects[2] += scale * (wp - wb) * (rp - rb)
    return {
        "portfolio_return_compounded": float(portfolio - 1),
        "benchmark_return_compounded": float(benchmark - 1),
        "active_return_compounded": float(portfolio - benchmark),
        "linked_sectors": [
            {
                "sector": sector["sector"],
                **{name: float(value) for name, value in zip(EFFECTS, effects, strict=True)},
                "total": float(sum(effects)),
            }
            for sector, effects in zip(periods[0]["sectors"], linked, strict=True)
        ],
        **{
            f"linked_{name}": float(sum(column))
            for name, column in zip(EFFECTS, zip(*linked, strict=True), strict=True)
        },
    }


def main() -> None:
    """Write the fixture."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    fixture["source"] = (
        "65-digit Decimal calculation from goldens/generators/academic/brinson_link_reference.py: Brinson-Fachler effects "
        "of three sectors over four periods, linked with Carino factors. In the third period both sides earn the same. "
        "The absolute tolerance of 1e-12 covers binary64 rounding of the reported returns."
    )
    fixture["expected"] = link(fixture["periods"])
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
