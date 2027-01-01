"""Independent DV01 of the eight Hull-White (2004) Table 7 tranche fixtures.

Run with ``uv run --no-sync python goldens/generators/academic/hull_white_tranche_reference.py``;
add ``--write`` to store the DV01 values. The published par spreads stay as transcribed.

The paper gives no DV01, so this script computes it from the terms in each fixture. The
pool is 100 equal names under a one-factor Gaussian copula. Given the factor, the number
of defaults is binomial. As CREDIT-18 in ``docs/decisions/financial`` sets out:

- losses are paid at each daily close;
- premium for a day accrues on the balance left by the close before it;
- recovered principal reduces the balance from the top of the pool, without a payment.

DV01 is half the difference between the values after a move of one basis point up and down
in the continuous zero rate, over the time of the discount curve (ACT/360). Default
probabilities stay fixed. The script imports nothing from the engine.
"""

import argparse
from datetime import date, timedelta
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
FIXTURES = ROOT / "goldens/data/pricing/published/cds_tranche"
COMMAND = "uv run --no-sync python goldens/generators/academic/hull_white_tranche_reference.py --write"
RATE_MOVE = 1e-4
NODES, WEIGHTS = np.polynomial.legendre.leggauss(400)
FACTOR = 10.0 * NODES
MASS = 10.0 * WEIGHTS * np.exp(-0.5 * FACTOR**2) / math.sqrt(2 * math.pi)


def actual_actual(start: date, end: date) -> float:
    """ACT/ACT ISDA time: days in each calendar year over the length of that year."""
    total = 0.0
    while start < end:
        year_end = date(start.year + 1, 1, 1)
        stop = min(year_end, end)
        total += (stop - start).days / (year_end - date(start.year, 1, 1)).days
        start = stop
    return total


def default_counts(probability: np.ndarray, correlation: float, names: int) -> np.ndarray:
    """Probability of each number of defaults, one row for each default probability."""
    threshold = np.array([NormalDist().inv_cdf(p) for p in probability])[:, None]
    argument = (threshold - math.sqrt(correlation) * FACTOR) / math.sqrt(2 * (1 - correlation))
    # Each tail is computed directly, so neither loses digits near one.
    log_default = np.log(0.5 * np.vectorize(math.erfc)(-argument))
    log_survival = np.log(0.5 * np.vectorize(math.erfc)(argument))
    return np.stack(
        [
            math.comb(names, count) * np.exp(count * log_default + (names - count) * log_survival) @ MASS
            for count in range(names + 1)
        ],
        axis=1,
    )


def reference(fixture: dict[str, Any]) -> tuple[float, float]:
    """DV01 and par spread in basis points of one fixture's contract."""
    market = fixture["market"]["envelope"]
    curves = {curve["kind"]: curve for curve in market["prior_market"]}
    pool = market["market_data"][0]["composition"]
    trade = fixture["instrument"]["instrument"]["spec"]
    names, recovery = pool["num_constituents"], pool["recovery_rate"]
    attach, detach = trade["attach_pct"] / 100, trade["detach_pct"] / 100
    width = detach - attach
    as_of, maturity = (date.fromisoformat(day) for day in (fixture["metadata"]["valuation_date"], trade["maturity"]))

    hazard = curves["hazard_curve"]["knot_points"][0][1]
    closes = [as_of + timedelta(days=d) for d in range(1, (maturity - as_of).days + 1)]
    probability = np.array([-math.expm1(-hazard * actual_actual(as_of, day)) for day in closes])
    correlation = curves["base_correlation_curve"]["correlations"][0]
    counts = default_counts(probability, correlation, names)
    pool_loss = np.arange(names + 1) * (1 - recovery) / names
    recovered = np.arange(names + 1) * recovery / names
    # Shares of the tranche lost, and repaid from the top of the pool, by each close.
    lost = counts @ np.clip(pool_loss - attach, 0, width) / width
    repaid = counts @ np.clip(recovered - (1 - detach), 0, width) / width

    protection = list(zip(closes, np.diff(lost, prepend=0.0), strict=True))
    balance = 1 - np.concatenate([[0.0], lost + repaid])
    premium = []
    for period in trade["schedule"]["slices"]:
        start, end, payment = (date.fromisoformat(period[key]) for key in ("start", "end", "payment"))
        first = (start - as_of).days - 1
        premium.append((payment, math.fsum(balance[first : first + (end - start).days]) / 360))

    (_, _), (last, factor) = curves["discount_curve"]["knot_points"]
    rate = -math.log(factor) / last

    def value(flows: list[tuple[date, float]], move: float = 0.0) -> float:
        return math.fsum(amount * math.exp(-(rate + move) * (day - as_of).days / 360) for day, amount in flows)

    def bought(move: float) -> float:
        return value(protection, move) - trade["coupon_bp"] / 1e4 * value(premium, move)

    notional = float(trade["notional"]["amount"])
    dv01 = notional * (bought(RATE_MOVE) - bought(-RATE_MOVE)) / 2
    return dv01, 1e4 * value(protection) / value(premium)


def main() -> None:
    """Print, and with ``--write`` store, the DV01 values."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="store the DV01 values in the fixtures")
    write = parser.parse_args().write
    for path in sorted(FIXTURES.glob("hw2004_*.json")):
        fixture = json.loads(path.read_text(encoding="utf-8"))
        dv01, par = reference(fixture)
        published = fixture["expected"]["par_spread"]
        print(f"{path.stem}: dv01 {dv01:.9f}, par spread {par:.4f} (published {published})")
        if write:
            fixture["expected"]["dv01"] = dv01
            fixture["metadata"]["regen_command"] = f"dv01: {COMMAND}; par_spread: transcribed from Table 7"
            path.write_text(json.dumps(fixture, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
