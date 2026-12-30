"""Recompute the expected value of ``student_t_upfront.json`` from its inputs.

Run from the repository root::

    uv run --no-sync python goldens/data/calibration/generate_student_t_upfront.py

A tranche that reprices its quote is worth zero with the quoted cash upfront, so
the same trade without that cash is worth the cash discounted from its settlement
date. The script imports nothing from the engine.
"""

from __future__ import annotations

import json
import math
from pathlib import Path

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

OUT = Path(__file__).resolve().parent / "student_t_upfront.json"


def main() -> None:
    """Recompute the expected value and keep the inputs."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    inputs = fixture["inputs"]
    settled, cash = inputs["instrument"]["instrument"]["spec"]["upfront"]
    [curve] = [row for row in inputs["envelope"]["prior_market"] if row["kind"] == "discount_curve"]
    _, (time, factor) = curve["knot_points"]
    base = ql.DateParser.parseISO(curve["base"])
    flat = ql.FlatForward(base, -math.log(factor) / time, ql.Actual365Fixed(), ql.Continuous)
    discount = flat.discount(ql.DateParser.parseISO(settled))
    fixture["expected"] = {"running_pv_usd": float(cash["amount"]) * discount}
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
