"""Regenerate the expected values of ``variance_observations.json``.

Run from the repository root::

    uv run --no-sync python goldens/generators/academic/variance_observations_reference.py

The contracts, the market and the rejected terms in the file are its inputs. Realized
variance is the mean of the squared uncentered log returns, annualized at 126. The
live case adds one projected day. Its expected squared return is the variance of a
static option strip plus the squared mean, ``q + (x - q/2)**2``, where ``x`` is the
move since the last close.

The strip integrates ``2 * price / strike**2`` over out-of-the-money Black prices by
trapezoids. Its strikes are the quoted ones, the forward, 64 on each flat-volatility
wing out to a third and three times the quoted range, and 64 on each side of the
forward at one eighth of a standard deviation. The engine uses the same strikes, so
the live case checks the arithmetic and not the choice of mesh.

References:
- Demeterfi, K., Derman, E., Kamal, M. and Zou, J. (1999), "More Than You Ever Wanted
  to Know About Volatility Swaps", Goldman Sachs Quantitative Strategies.
- Black, F. (1976), "The Pricing of Commodity Contracts", *Journal of Financial
  Economics*, 3.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
from itertools import pairwise
import json
import math
from pathlib import Path
from typing import Any

OUT = Path(__file__).resolve().parents[2] / "data/valuations/variance_observations.json"
ANNUAL, STRIKE, NOTIONAL = 126, 0.01, 1e6
CLOSES = (Decimal("1.10"), Decimal("1.11"), Decimal("1.12"))
LIVE_SPOT = 1.115
WING_NODES, CENTER_NODES = 64, 64

getcontext().prec = 50


def normal_cdf(x: float) -> float:
    """Standard normal distribution function."""
    return 0.5 * math.erfc(-x / math.sqrt(2))


def black(spot: float, strike: float, deviation: float, *, call: bool) -> float:
    """Undiscounted Black price at zero carry."""
    d1 = (math.log(spot / strike) + 0.5 * deviation * deviation) / deviation
    d2 = d1 - deviation
    if call:
        return spot * normal_cdf(d1) - strike * normal_cdf(d2)
    return strike * normal_cdf(-d2) - spot * normal_cdf(-d1)


def strip(quoted: list[float], spot: float, volatility: float, years: float) -> float:
    """Total variance replicated by the option strip."""
    deviation = volatility * math.sqrt(years)
    low, high = quoted[0] / 3, quoted[-1] * 3
    strikes = {*quoted, spot}
    strikes |= {low + (quoted[0] - low) / WING_NODES * i for i in range(WING_NODES)}
    strikes |= {quoted[-1] + (high - quoted[-1]) / WING_NODES * (i + 1) for i in range(WING_NODES)}
    for i in range(1, CENTER_NODES + 1):
        strikes |= {
            k for k in (spot * math.exp(-deviation / 8 * i), spot * math.exp(deviation / 8 * i)) if low < k < high
        }

    def integrand(strike: float) -> float:
        if strike == spot:
            price = (black(spot, strike, deviation, call=False) + black(spot, strike, deviation, call=True)) / 2
        else:
            price = black(spot, strike, deviation, call=strike > spot)
        return price / (strike * strike)

    mesh = sorted(strikes)
    values = [integrand(strike) for strike in mesh]
    panels = [(b - a) / 2 * (values[i] + values[i + 1]) for i, (a, b) in enumerate(pairwise(mesh))]
    return 2 / years * math.fsum(panels) * years


def projected(move: float, variation: float) -> float:
    """Expected squared log return of a day that already moved by ``move``."""
    drift = move - variation / 2
    return variation + drift * drift


def main() -> None:
    """Write the fixture."""
    fixture: dict[str, Any] = json.loads(OUT.read_text(encoding="utf-8"))
    first, second = ((b / a).ln() for a, b in pairwise(CLOSES))
    variance = ANNUAL * (first * first + second * second) / 2
    cash = 1_000_000 * (variance - Decimal("0.01"))
    present = Decimal("0.99") * cash
    fixture["source"] = (
        "goldens/generators/academic/variance_observations_reference.py. FX variance decision, EUR/USD close example. The "
        "equity contract uses the same three levels, daily intervals and scaling. Two uncentered log-return squares at "
        "A=126, USD 1 million receive, decimal strike 0.01, payment exactly one ACT/365F year after release at a "
        "contractual factor of 0.99. Signed DV01 is the centered 1 bp zero-rate shock to the one-year payment. "
        "Tolerances allow binary64 input and logarithm rounding, and propagation through the USD notional."
    )
    fixture["expected"] |= {
        "dv01": float(round(present, 12)) * ((math.exp(-1e-4) - math.exp(1e-4)) / 2),
        "variance": float(variance),
        "cash": float(cash),
        "pv": float(round(present, 12)),
    }

    live = fixture["live"]
    surface = live["market"]["surfaces"][0]
    variation = strip(surface["secondary_values"], LIVE_SPOT, surface["vols_row_major"][0], 1 / 365)
    past, move = math.log(1.11 / 1.10), math.log(LIVE_SPOT / 1.11)
    expected = ANNUAL * (past * past + projected(move, variation)) / 2
    pv = NOTIONAL * (expected - STRIKE)
    live["source"] = (
        "At the January 7 release, spot 1.115 versus close 1.11, zero rates and dividends. Black premiums from erfc on "
        "the forward-split strip, refined at an eighth of a one-day standard deviation around the forward, give "
        f"integrated strip variation {variation!r}, within 0.26% of 0.01/365. Project the remaining squared log return "
        "over one day. A held-spot roll uses 1.115 instead of the preloaded 1.12. If the contract starts on January 7, "
        "the single pending interval has zero opening move before close or log(1.115/1.11) after release. Absolute USD "
        "1e-6 allows binary64 Black-price cancellation amplified by the notional."
    )
    live |= {
        "opening_variance": {
            "before_close": ANNUAL * projected(0.0, variation),
            "released": ANNUAL * projected(move, variation),
        },
        "realized": float(ANNUAL * first * first),
        "variance": expected,
        "variance_vega": NOTIONAL / 2,
        "pv": pv,
        "theta": NOTIONAL * (ANNUAL * (past * past + move * move) / 2 - STRIKE) - pv,
    }
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
