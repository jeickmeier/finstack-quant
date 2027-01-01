"""Regenerate ``host_valuation_references.json`` from contract cashflows.

Run from the repository root::

    uv run --no-sync python goldens/data/valuations/generate_host_valuation_references.py

Each section values one of the ``production_*.json`` contracts, or the CLO that the
host tests build, straight from its terms. The script reads no engine file. Its
``source`` text states the terms, and the function that computes it adds what the
text leaves out. Decimal arithmetic carries 50 digits and rounds once at the end,
except where a section says it uses binary64.

``convertible.cross_gamma_spot_vol`` is a weaker check than the rest. It repeats the
engine's lattice, including its own exercise correction, in 50 digits, so it checks
the arithmetic and not the scheme.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime as dt
from decimal import Decimal, getcontext
from itertools import pairwise
import json
import math
from pathlib import Path
from statistics import NormalDist
from typing import Any

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "host_valuation_references.json"

getcontext().prec = 50
D = Decimal
YEAR = D(365)
SOURCE = (
    "Analytical values of the production_* contracts and host cases from "
    "goldens/data/valuations/generate_host_valuation_references.py. Cash amounts are USD. The host tests retain the "
    "original absolute tolerances for floating point, solver and lattice error."
)


def discount(rate: str, days: int) -> Decimal:
    """Continuous ACT/365F discount factor."""
    return (-D(rate) * days / YEAR).exp()


def bisect(function: Callable[[Decimal], Decimal], low: Decimal, high: Decimal) -> Decimal:
    """Root of a function that decreases from ``low`` to ``high``."""
    for _ in range(120):
        middle = (low + high) / 2
        if function(middle) > 0:
            low = middle
        else:
            high = middle
    return (low + high) / 2


def curve_turn() -> dict[str, Any]:
    """Zero coupon through a seven-day jump in the overnight rate."""

    def factor(day: int) -> Decimal:
        return (-(D("0.03") * day + D("0.02") * max(0, min(day, 107) - 100)) / YEAR).exp()

    return {
        "source": "ACT/365F continuous 3% with an additional 2% on days 100 to 107. A USD 100 zero coupon redeems at day 365.",
        "dates": ["2024-03-27", "2024-06-25", "2024-09-23", "2024-12-27"],
        "knots": [[float(D(day) / YEAR), float(factor(day))] for day in (0, 100, 107, 365)],
        "pv": float(100 * factor(365)),
    }


def reinvestment() -> dict[str, Any]:
    """Undiscounted principal and interest, to a one-quarter and a four-quarter maturity."""
    balance, cash, values = D(10) ** 8, D(0), []
    prepaid = 1 - D("0.64") ** D("0.25")
    for days in (91, 91, 92, 92):
        cash += balance * D("0.07") * days / 360
        values.append(cash + balance)
        cash += balance * prepaid
        balance -= balance * prepaid
    return {
        "source": "USD 100m principal plus 7% ACT/360 interest on quarterly opening balances at 36% annual CPR and zero defaults. Quarter lengths are 91, 91, 92 and 92 days. Discount rate is zero.",
        "pv_by_maturity": {"2024-04-02": float(values[0]), "2025-01-02": float(values[3])},
    }


def hull_white() -> dict[str, Any]:
    """Exercise on 2026-04-01 enters the swap for the rest of the first period only."""
    start = dt.date(2025, 1, 1)
    exercise, first, last = (
        discount("0.04", (day - start).days) for day in (dt.date(2026, 4, 1), dt.date(2027, 1, 1), dt.date(2028, 1, 1))
    )
    net_fixed = D("0.02") - D("0.01")
    first_accrual = D((dt.date(2027, 1, 1) - dt.date(2026, 4, 1)).days) / YEAR
    value = (exercise - first) - net_fixed * first_accrual * first + (first - last) - net_fixed * last
    return {
        "source": "Deterministic limit at exercise on 2026-04-01. Discount the two ACT/365F net coupons at flat 4% from 2025-01-01. Floating spread is 1% against 2% fixed on USD 10m.",
        "pv": float(10_000_000 * value),
    }


def inflation() -> dict[str, Any]:
    """One net payment at maturity."""
    return {
        "source": "USD 1m receiving 10% cumulative inflation against 2% compounded annually for five years, at zero rates.",
        "pv": float(1_000_000 * (D("0.10") - (D("1.02") ** 5 - 1))),
    }


def exercise_kink(hold: list[Decimal], exercise: list[Decimal]) -> list[Decimal]:
    """Node maxima plus the zero-mean Euler-Maclaurin term at the exercise boundary.

    A sum over nodes misses the integral of ``max(f, 0)`` by
    ``m * ((theta - 1/2)**2 / 2 - 1/24)``, where ``f`` crosses zero a fraction
    ``theta`` between two nodes with slope ``m`` per node just past the crossing.
    """
    values = [max(pair) for pair in zip(hold, exercise, strict=True)]
    gain = [e - h for h, e in zip(hold, exercise, strict=True)]
    for i in range(len(gain) - 1):
        left, right = gain[i], gain[i + 1]
        if (left > 0) == (right > 0):
            continue
        theta = abs(left) / (abs(left) + abs(right))
        rise = abs(right - left)
        if right > 0:
            beyond = max(gain[i + 2] - right, D(0)) if i + 2 < len(gain) else rise
            weight = 1 - theta
        else:
            beyond = max(gain[i - 1] - left, D(0)) if i else rise
            weight = theta
        slope = rise * weight + beyond * (1 - weight)
        nearest = i if theta < D("0.5") else i + 1
        values[nearest] += slope * (D("0.5") - theta) ** 2 / 2
        values[i] -= slope * (1 - theta) / 24
        values[i + 1] -= slope * theta / 24
    return values


def convertible() -> dict[str, Any]:
    """Clean call price, and the mixed spot and volatility risk of a zero-coupon convertible."""
    steps, step = 200, D(275) / YEAR / 200

    def value(spot: Decimal, volatility: Decimal) -> Decimal:
        up = (volatility * step.sqrt()).exp()
        chance = (1 - 1 / up) / (up - 1 / up)
        values = [D(1000)] * (steps + 1)
        for level in range(steps, -1, -1):
            if level < steps:
                values = [chance * values[j + 1] + (1 - chance) * values[j] for j in range(level + 1)]
            values = exercise_kink(values, [10 * spot * up ** (2 * j - level) for j in range(level + 1)])
        return values[0]

    corners = [[value(90 * (1 + D(ds) / 100), D("0.4") + D(dv) / 100) for dv in (1, -1)] for ds in (1, -1)]
    return {
        "source": "Clean par call plus 90 days of 5% ACT/365F on USD 1000. For the separate zero-coupon case, 50-digit Decimal CRR with 200 steps, 275 days, voluntary conversion into 10 shares, Euler-Maclaurin exercise correction at each level and zero carry. Mixed USD change per 1% spot and 1 vol point centered at 90 and 40%.",
        "exercise_pv": float(1000 + 1000 * D("0.05") * 90 / YEAR),
        "cross_gamma_spot_vol": float((corners[0][0] - corners[0][1] - corners[1][0] + corners[1][1]) / 4),
    }


def bond() -> dict[str, Any]:
    """Rate risk of a zero coupon, and the street yield moments of a two-payment bond."""
    flows = [(D(2), D("0.25")), (D(102), D("0.75"))]
    price = D(101)

    def grow(rate: Decimal) -> Decimal:
        return 1 + rate / 2

    rate = bisect(lambda y: sum(cash / grow(y) ** (2 * time) for cash, time in flows) - price, D("0.0"), D("0.1"))
    base = grow(rate)
    second = sum(cash * time * (time + D("0.5")) / base ** (2 * time + 2) for cash, time in flows) / price
    return {
        "source": "DV01 is the signed half difference for a one-year USD 100 zero coupon at continuous rates of plus and minus 1 bp. ICMA dirty price 101 settles halfway through the coupon on 2024-05-31. Solve the semiannual yield of payments 2 and 102 at 0.25 and 0.75 years, then take the first two price moments. Duration in years, convexity unscaled (1/P) d²P/dy².",
        "dv01": float(100 * (D("-0.0001").exp() - D("0.0001").exp()) / 2),
        "ytm": float(rate),
        "duration_mac": float(sum(cash * time / base ** (2 * time) for cash, time in flows) / price),
        "convexity": float(second),
    }


def mortgage() -> dict[str, Any]:
    """TBA, interest-only and dollar-roll cash. TBA par is paid at settlement and returned with the coupon.

    The discounted TBA is binary64.
    """
    coupon, accrued = 1000 * D("0.04") / 12, 1000 * D("0.04") * 10 / 360
    receipt = (1000 + 1000 * 0.04 / 12) * math.exp(-0.04 * 57 / 365)
    payment = (1000 + 1000 * 0.04 * 10 / 360) * math.exp(-0.04 * 10 / 365)
    monthly = D("0.045") / 12
    scheduled = monthly / ((1 + monthly) ** 360 - 1)
    prepaid = (1 - scheduled) * (1 - (1 - D("0.002")) ** (D(1) / 12))
    paydown = 100 * (scheduled + prepaid)
    front, back = (D(price) + 100 * D("0.04") * 10 / 360 for price in ("98.5", "98"))
    holding = (back * (1 - paydown / 100) + 100 * D("0.04") / 12 + paydown) / front - 1
    financing = float(holding * 360 / 31)
    return {
        "source": f"TBA receives a full 4% monthly coupon on USD 1000 less ten days accrued. At 4% continuous, discount the receipt and payment over 57 and 10 days. CMO IO receives one month at 1% on USD 60000. FNMA roll uses 4.5% WAC, first-month 100 PSA, {paydown:.14f} paydown per 100, 30/360 coupon carry and a half-point drop over 31 ACT/360 days. Repo is zero. Financing is decimal and specialness is in bp.",
        "tba_pv": float(coupon - accrued),
        "tba_delivery_pv": receipt - payment,
        "cmo_pv": float(D(60000) * D("0.01") / 12),
        "implied_financing_rate": financing,
        "roll_specialness": -financing * 10_000,
    }


def cds() -> dict[str, Any]:
    """Premium paid on each schedule, in binary64."""

    def value(periods: list[tuple[int, int]]) -> float:
        return -sum(10 * days / 360 * math.exp(-0.03 * paid / 365) for days, paid in periods)

    return {
        "source": "Premium payer at zero hazard. USD 10 per annum ACT/360 discounted at continuous 3% ACT/365F from 2025-01-01. Both stubs pay on 2025-10-01 and 2026-04-01. Only short front pays on 2025-04-01.",
        "pv_by_stub": {
            "short_front": value([(90, 90), (183, 273), (182, 455)]),
            "long_front": value([(273, 273), (182, 455)]),
        },
    }


def settlements() -> dict[str, Any]:
    """Two cash settlements, in binary64."""
    variance = 252 / 3 * math.log(1.1) ** 2
    return {
        "source": "The CNY 10m NDF fixes at 7.30 against 7.25 CNY per USD. The variance swap has one 10% overnight jump across three bars, 252 annualization, strike variance 0.04 and USD 1m per variance unit.",
        "ndf": 1e7 * (1 / 7.30 - 1 / 7.25),
        "variance_swap": 1_000_000 * variance - 40_000,
    }


def quanto_range() -> dict[str, Any]:
    """Lognormal interval probability, in binary64."""

    def value(mean: float, volatility: float) -> float:
        normal = NormalDist(mean, volatility)
        standard = NormalDist()
        upper, lower = ((math.log(bound) - normal.mean) / normal.stdev for bound in (1.2, 0.8))
        return 8000 * (standard.cdf(upper) - standard.cdf(lower))

    return {
        "source": "USD 8000 times the lognormal interval probability for spot 100 between 80 and 120 after one year. The log returns have means 0.07 and 0 at 20% and 40% volatility respectively.",
        "pv_20": value(0.07, 0.2),
        "pv_40": value(0.0, 0.4),
    }


def clo() -> dict[str, Any]:
    """Quarter by quarter collateral, coverage and waterfall of ``CLO-TYPED``."""
    calendar = ql.UnitedStates(ql.UnitedStates.NYSE)
    dates = [dt.date(2024 + i // 4, 1 + 3 * (i % 4), 1) for i in range(17)]

    def adjust_date(day: dt.date) -> dt.date:
        paid = calendar.adjust(ql.Date(day.day, day.month, day.year), ql.Following)
        return dt.date(paid.year(), paid.month(), paid.dayOfMonth())

    def years(day: dt.date) -> Decimal:
        return D((day - dt.date(2024, 1, 1)).days) / YEAR

    opening, equity = D(10) ** 8, D(10) ** 7
    survive, stay = D("0.98") ** D("0.25"), D("0.9") ** D("0.25")
    pool, senior, junior = opening, D(60_000_000), D(30_000_000)
    claims: dict[int, tuple[dt.date, Decimal]] = {}
    factors, interest, principal, cushions, distributions, cash_flows = [], [], [], [], [], []
    for quarter in range(1, 17):
        accrual = D((dates[quarter] - dates[quarter - 1]).days) / 360
        pay = adjust_date(dates[quarter])
        defaulted = pool * (1 - survive)
        prepaid = pool * survive * (1 - stay)
        collected = D("0.08") * accrual * (pool - defaulted / 2)
        pool *= survive * stay
        due = dt.date(pay.year + 1, pay.month, pay.day)
        claims[quarter + 4] = (due, D("0.4") * defaulted)
        available = prepaid
        if quarter in claims and claims[quarter][0] <= pay:
            available += claims.pop(quarter)[1]
        pending = sum(amount for _, amount in claims.values())
        factors.append(pool / opening)
        cushions.append((pool + pending + available) / senior - D("1.2"))
        senior_interest = senior * D("0.05") * accrual
        excess = collected - senior_interest - junior * D("0.07") * accrual
        if quarter == 16:
            available += D("0.99") * pool
            redeemed, repaid = senior, available + excess
            distributions.append((repaid - senior - junior) / equity)
        else:
            redeemed = repaid = available
            distributions.append(excess / equity)
        senior -= redeemed
        interest.append(senior_interest)
        principal.append(redeemed)
        cash_flows.append((years(pay), collected + available, repaid))
    for quarter in sorted(claims):
        due_date, amount = claims[quarter]
        release = adjust_date(due_date)
        cash_flows.append((years(release), amount, amount))
        distributions.append(amount / equity)
    return {
        "source": "50-digit Decimal projection of CLO-TYPED. Quarterly 2% annual CDR then 10% annual CPR. OC includes 40% pending recovery claims, uses opening A debt and has a 1.2 trigger. Recoveries with a 12-month lag from each adjusted payment date and prepayments retire A at par. Interest uses ACT/360, mid-period defaults on 8% collateral, and 5% and 7% senior coupons. At the 2028 call, realize 99% of remaining par and cash, repay notes at par and distribute excess to USD 10m equity; pending recovery claims settle on their contractual lagged dates (adjusted NYSE Following) rather than accelerating at call. Cash yields and coverage cushions are decimal fractions. Use QuantLib NYSE Following dates and 4% continuous ACT/365F for PV. WAL in ACT/365F years includes final excess interest and lagged recovery releases distributed to equity.",
        "npv": float(sum(cash * (-D("0.04") * time).exp() for time, cash, _ in cash_flows)),
        "wal": float(sum(time * paid for time, _, paid in cash_flows) / sum(paid for *_, paid in cash_flows)),
        "pool_factor": [float(value) for value in factors],
        "senior_interest_by_period": [float(value) for value in interest],
        "senior_principal_by_period": [float(value) for value in principal],
        "senior_interest": float(sum(interest)),
        "oc_cushion": [float(round(value, 15)) for value in cushions],
        "equity_moic": float(sum(distributions)),
        "equity_cash_on_cash": [float(value) for value in distributions],
    }


def term_loan_outcomes() -> dict[str, Any]:
    """Follow the loan by day from trade date for holder outcomes, and solve origin-anchored buyer OAS.

    A call is decided each morning, before that day's default. A default pays
    nothing and is spread evenly over its day at the hazard rate, so the day
    adds ``(1 - q) / h`` to the expected life. The par call of a loan that
    matures within 730 days combines both yearly chances: ``0.78 * 0.10`` stays.
    """
    holder_days, buyer_days, lag = 365, 356, 9
    hazard = D("0.02")
    survive = (-hazard / YEAR).exp()
    call = 1 - (D("0.78") * D("0.10")) ** (1 / YEAR)
    alive, called, defaulted, call_time, life = D(1), D(0), D(0), D(0), D(0)
    for day in range(holder_days):
        time = D(day) / YEAR
        called += alive * call
        call_time += alive * call * time
        alive *= 1 - call
        defaulted += alive * (1 - survive)
        life += alive * (1 - survive) / hazard
        alive *= survive

    trade, settle = dt.date(2025, 1, 1), dt.date(2025, 1, 10)
    dates = [trade, dt.date(2025, 4, 1), dt.date(2025, 7, 1), dt.date(2025, 10, 1), dt.date(2026, 1, 1)]
    coupons = {(b - settle).days: D(9) * (b - a).days / 360 for a, b in pairwise(dates)}
    origin_dirty_target = (-D("0.05") * lag / YEAR).exp() * (99 + D(9) * lag / 360)

    def excess(spread: Decimal) -> Decimal:
        """Default-free origin PV of the promised cash and the calls, less discounted dirty quote."""
        value, open_loans, accrued_from = -origin_dirty_target, D(1), trade
        for day in range(buyer_days + 1):
            today = settle + dt.timedelta(day)
            factor = (-(D("0.05") + spread) * (day + lag) / YEAR).exp()
            if day in coupons:
                value += open_loans * coupons[day] * factor
                accrued_from = today
            if day == buyer_days:
                return value + open_loans * 100 * factor
            value += open_loans * call * (100 + D(9) * (today - accrued_from).days / 360) * factor
            open_loans *= 1 - call
        raise AssertionError

    measures = {
        "oas": bisect(excess, D(0), D("0.5")),
        "call_probability": called,
        "default_probability": defaulted,
        "maturity_probability": alive,
        "expected_call_time": call_time / called,
        "expected_life": life,
    }
    return {
        "source": "Decimal program that follows the holder loan day by day over 365 days from trade date: a 0.02 hazard rate, a 0.22 yearly chance of a par call and, in the last 730 days, a further 0.9 yearly chance. Chances and the spread are decimals. Times are years of 365 days from trade, 9 days before settlement. The option-adjusted spread is continuously compounded from trade origin over a flat 5% and reproduces the settlement-financed dirty quote from the buyer claim's promised cash and calls, with no default. Figures are rounded to 1e-12.",
        "measures": {name: float(round(value, 12)) for name, value in measures.items()},
    }


SECTIONS = (
    curve_turn,
    reinvestment,
    hull_white,
    inflation,
    convertible,
    bond,
    mortgage,
    cds,
    settlements,
    quanto_range,
    clo,
    term_loan_outcomes,
)


def main() -> None:
    """Write the fixture."""
    fixture = {"source": SOURCE} | {section.__name__: section() for section in SECTIONS}
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
