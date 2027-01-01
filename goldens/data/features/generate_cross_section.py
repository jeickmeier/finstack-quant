"""Regenerate ``cross_section.json`` with Python ``fractions``.

Run from the repository root::

    uv run --no-sync python goldens/data/features/generate_cross_section.py

Two dates hold 95 names each. Signals are scores near one in size, and volatilities are
annual decimals from 10% to 60%, both from ``random.Random`` with a fixed seed. The second
date has five names without a signal, five without a volatility and five with zero
volatility. These have no weight and take no part in the date's mean.

A name's score is its signal over its volatility. Its weight is the score less the mean
score of the date, over the sum of the absolute differences.

A robust z-score is the signal less the median signal of the date, over the median absolute
deviation from it, times 0.6744897501960817. The constant is the upper quartile of the
standard normal distribution in binary64. A median of an even count is the mean of the
middle two.

All of it is exact rational arithmetic on the binary64 inputs, rounded once at the end.
"""

from __future__ import annotations

import datetime as dt
from fractions import Fraction
import json
from pathlib import Path
import platform
import random
from statistics import median
from typing import Any

OUT = Path(__file__).resolve().parent / "cross_section.json"
NAMES, SEED = 95, 20261230
NORMAL_QUARTILE = 0.6744897501960817


def weights(signals: list[float | None], volatilities: list[float | None]) -> list[float | None]:
    """Dollar-neutral weights of one date with a gross exposure of one."""
    scores = [
        Fraction(signal) / Fraction(volatility) if signal is not None and volatility else None
        for signal, volatility in zip(signals, volatilities, strict=True)
    ]
    held = [score for score in scores if score is not None]
    mean = sum(held) / len(held)
    gross = sum(abs(score - mean) for score in held)
    return [None if score is None else float((score - mean) / gross) for score in scores]


def robust(signals: list[float | None]) -> list[float | None]:
    """Distance from the median in normal-consistent median absolute deviations."""
    values = [None if signal is None else Fraction(signal) for signal in signals]
    held = [value for value in values if value is not None]
    center = median(held)
    scale = median([abs(value - center) for value in held]) / Fraction(NORMAL_QUARTILE)
    return [None if value is None else float((value - center) / scale) for value in values]


def main() -> None:
    """Write the fixture."""
    rng = random.Random(SEED)
    cases: list[dict[str, Any]] = []
    for day in ("2026-01-05", "2026-01-06"):
        signals: list[float | None] = [round(rng.gauss(0.0, 1.0), 4) for _ in range(NAMES)]
        volatilities: list[float | None] = [round(rng.uniform(0.1, 0.6), 4) for _ in range(NAMES)]
        if cases:
            gaps = rng.sample(range(NAMES), 15)
            for name in gaps[:5]:
                signals[name] = None
            for name in gaps[5:10]:
                volatilities[name] = None
            for name in gaps[10:]:
                volatilities[name] = 0.0
        cases.append({
            "id": day,
            "signals": signals,
            "volatilities": volatilities,
            "weights": weights(signals, volatilities),
            "robust_zscore": robust(signals),
        })
    suite = {
        "meta": {
            "suite_id": "cross_section",
            "description": "Dollar-neutral weights and robust z-scores of 95 names on two dates, the second with missing inputs",
            "reference_source": {"name": "Python fractions", "version": f"Python {platform.python_version()}"},
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/features/generate_cross_section.py",
                "command": "uv run --no-sync python goldens/data/features/generate_cross_section.py",
            },
            "status": "certified",
            "schema_version": 1,
            "extra": {"tolerance": {"weights": 1e-16, "robust_zscore": 1e-14}},
        },
        "cases": cases,
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
