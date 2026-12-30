"""Regenerate the expected values of ``vendor_bond.json``.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/vendor_bond_reference.py

The market and the bond in the file are its inputs. The issuer calls at par on
2025-07-07 in every state of the rate tree: ``docs/vendor-reconciliation/bond.md``
bounds the lowest continuation value above the call price. The callable bond is
therefore par plus one coupon on day 181, and the straight bond pays its two coupons
and par on days 181 and 365, all at 5% continuous ACT/365F. The holder's option value
is the difference.

Reference: Mayle, J. (1993), *Standard Securities Calculation Methods*, vol. 1, SIA,
for the semiannual street yield.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "data/valuations/vendor_bond.json"
FACE, COUPON = Decimal(1_000_000), Decimal(50_000)

getcontext().prec = 60


def discount(days: int) -> Decimal:
    """Discount factor of the flat curve."""
    return (Decimal("-0.05") * days / 365).exp()


def main() -> None:
    """Write the fixture."""
    callable_value = (FACE + COUPON) * discount(181)
    straight = COUPON * discount(181) + (FACE + COUPON) * discount(365)
    # straight = c v + (F + c) v**2 with v = 1 / (1 + y / 2)
    growth = (COUPON + (COUPON**2 + 4 * straight * (FACE + COUPON)).sqrt()) / (2 * straight)
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    fixture["source"] = (
        "60-digit discounted cash flows from goldens/generators/academic/vendor_bond_reference.py for a par call exercised "
        "in all states of the dated BDT tree at zero OAS. See docs/vendor-reconciliation/bond.md."
    )
    fixture["expected"] = {
        "npv": float(callable_value),
        "embedded_option_value": float(callable_value - straight),
        "option_free_ytm": float(2 * (growth - 1)),
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
