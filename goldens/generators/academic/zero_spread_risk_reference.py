"""Regenerate the expected values of ``zero_spread_risk.json``.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/zero_spread_risk_reference.py

The portfolio and the market in the file are its inputs.
A zero-coupon bond without a hazard curve reprices at a z-spread one basis point higher.
The spread compounds continuously, so its CS01 is
``notional * discount * (exp(-0.0001 * years) - 1)``.

Reference: Fabozzi (2012), *The Handbook of Fixed Income Securities*, eighth edition, on the zero-volatility spread.
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "data/portfolio/zero_spread_risk.json"
MOVE = Decimal("0.0001")

getcontext().prec = 50


def main() -> None:
    """Write the fixture."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    fixture["source"] = (
        "50-digit Decimal calculation from goldens/generators/academic/zero_spread_risk_reference.py: the value change of "
        "a one-year zero-coupon bond when its continuous z-spread rises by one basis point. The absolute tolerance of "
        "1e-7 covers the spread solve."
    )
    as_of = dt.date.fromisoformat(fixture["portfolio"]["as_of"])
    one_year = {curve["id"]: Decimal(str(curve["knot_points"][1][1])) for curve in fixture["market"]["curves"]}
    to_usd = {base: Decimal(str(rate)) for base, _, rate in fixture["market"]["fx"]["quotes"]} | {"USD": Decimal(1)}
    expected = {}
    for position in fixture["portfolio"]["positions"]:
        spec = position["instrument_spec"]["spec"]
        years = Decimal((dt.date.fromisoformat(spec["maturity"]) - as_of).days) / 365
        notional = spec["notional"]
        native = Decimal(notional["amount"]) * one_year[spec["discount_curve_id"]] * ((-MOVE * years).exp() - 1)
        expected[position["position_id"]] = {
            "native": float(native),
            "usd": float(native * to_usd[notional["currency"]]),
        }
    fixture["expected"] = expected
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
