"""Write ``fra_strip.json``: projection factors implied by two consecutive FRA quotes.

Run from the repository root::

    uv run --no-sync python goldens/data/calibration/generate_fra_strip.py

Factors are linear in time from one on the base date to the end of the first FRA,
because no quote fixes the factor at its start. Each FRA then sets the ratio of its
two factors. Discounting plays no part. The script imports nothing from the engine.
"""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parent / "fra_strip.json"

BASE = date(2025, 1, 1)
FRAS = [
    ("FRA-3X6", date(2025, 4, 1), date(2025, 7, 1), 0.047),
    ("FRA-6X9", date(2025, 7, 1), date(2025, 10, 1), 0.048),
]


def growth(start: date, end: date, rate: float) -> float:
    """Simple ACT/360 growth over one FRA."""
    return 1 + rate * (end - start).days / 360


def factors() -> list[tuple[date, float]]:
    """Projection factors at the first start and at each end date."""
    _, start, end, rate = FRAS[0]
    share = (start - BASE).days / (end - BASE).days
    # 1 + share * (x - 1) = x * growth, for the factor x at the first end date.
    factor = (1 - share) / (growth(start, end, rate) - share)
    rows = [(start, 1 + share * (factor - 1)), (end, factor)]
    for _, start, end, rate in FRAS[1:]:
        factor /= growth(start, end, rate)
        rows.append((end, factor))
    return rows


def envelope() -> dict[str, Any]:
    """Calibration request: a given discount curve and the FRA strip."""
    return {
        "schema": "finstack_quant.calibration/1",
        "plan": {
            "id": "fra-strip",
            "quote_sets": {"fras": [name for name, *_ in FRAS]},
            "steps": [
                {
                    "id": "USD-SOFR-3M",
                    "quote_set": "fras",
                    "kind": "forward",
                    "curve_id": "USD-SOFR-3M",
                    "currency": "USD",
                    "base_date": BASE.isoformat(),
                    "index_tenor": {"count": 3, "unit": "months"},
                    "discount_curve_id": "USD-OIS",
                    "interpolation": "linear",
                    "conventions": {},
                }
            ],
            "settings": {},
        },
        "market_data": [
            {
                "kind": "rate_quote",
                "type": "fra",
                "id": name,
                "index": "USD-SOFR-3M",
                "start": {"date": start.isoformat()},
                "end": {"date": end.isoformat()},
                "rate": rate,
            }
            for name, start, end, rate in FRAS
        ],
        "prior_market": [
            {
                "kind": "discount_curve",
                "id": "USD-OIS",
                "base": BASE.isoformat(),
                "day_count": "act_365f",
                "interp_style": "log_linear",
                "extrapolation": "extend",
                "knot_points": [[0.0, 1.0], [1.0, 0.95], [5.0, 0.80]],
            }
        ],
    }


def main() -> None:
    """Write the fixture."""
    fixture = {
        "meta": {
            "source": "generate_fra_strip.py in this directory: the closed form for a strip of two FRAs.",
            "units": "Projection factor, one on the base date.",
            "tolerance": "Absolute 5e-8: the solver stops at 1e-8 of value per unit notional, about four times that in a quarterly rate.",
        },
        "inputs": {"envelope": envelope(), "curve_id": "USD-SOFR-3M"},
        "expected": {
            "factors": [{"date": day.isoformat(), "factor": factor} for day, factor in factors()],
            "tolerance": 5e-8,
        },
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
