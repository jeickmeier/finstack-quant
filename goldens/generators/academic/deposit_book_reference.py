"""Regenerate the values of ``book_rollup.json``.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/deposit_book_reference.py

The portfolio and the two market states in the file are its inputs. Each deposit is
worth its maturity payment, principal plus ACT/360 interest, discounted at the flat
continuous ACT/365F rate of its curve. A book holds its own positions and its children.

Reference: ISDA (2006), *2006 ISDA Definitions*, section 4.16(d) and (e), for ACT/365F and ACT/360.
"""

from __future__ import annotations

import datetime as dt
from decimal import Decimal, getcontext
import json
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parents[2] / "data/portfolio/book_rollup.json"
RATE_KEYS = {"USD-OIS": "ois", "USD-SOFR": "sofr"}

getcontext().prec = 50


def deposit(spec: dict[str, Any], as_of: dt.date, rate: Decimal) -> Decimal:
    """Discounted maturity payment."""
    start, maturity = dt.date.fromisoformat(spec["start_date"]), dt.date.fromisoformat(spec["maturity"])
    payment = Decimal(spec["notional"]["amount"]) * (1 + Decimal(spec["fixed_rate"]) * (maturity - start).days / 360)
    return payment * (-rate * (maturity - as_of).days / 365).exp()


def book_total(books: dict[str, Any], book: str, values: dict[str, Decimal]) -> Decimal:
    """Value of a book and everything below it."""
    own = sum((values[key] for key in books[book]["position_ids"]), Decimal(0))
    return own + sum((book_total(books, child, values) for child in books[book]["child_book_ids"]), Decimal(0))


def main() -> None:
    """Write the fixture."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    fixture["source"] = (
        "50-digit Decimal calculation from goldens/generators/academic/deposit_book_reference.py for ACT/360 deposits held "
        "from inception. The maturity cashflows are discounted over 181 ACT/365F days at the stated continuous rates. "
        "USD totals include child books."
    )
    portfolio = fixture["portfolio"]
    as_of = dt.date.fromisoformat(portfolio["as_of"])
    for name in ("opening", "shifted"):
        state = fixture[name]
        values = {}
        for position in portfolio["positions"]:
            spec = position["instrument_spec"]["spec"]
            rate = Decimal(str(state[RATE_KEYS[spec["discount_curve_id"]]]))
            values[position["position_id"]] = deposit(spec, as_of, rate) * position["quantity"]
        state["positions"] = {key: float(value) for key, value in values.items()}
        state["books"] = {book: float(book_total(portfolio["books"], book, values)) for book in portfolio["books"]}
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
