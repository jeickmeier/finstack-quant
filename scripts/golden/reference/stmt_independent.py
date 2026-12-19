"""Offline forecast-stream calculator and hand ledgers for the statements tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.stmt_independent``.
The script reads no file, imports nothing from the engine and writes nothing.
``scripts.golden.reference.dcfplots`` imports ``levels`` from this module; importing
it prints nothing.

What this script mirrors rather than checks. The random draws re-implement the
documented seed protocol for forecast streams, version 1: SHA-256 of the bytes
``finstack-canon/c1``, a NUL byte and the compact, key-sorted JSON of the stream
key; the first two big-endian 64-bit words of the digest seed and select the stream
of a PCG-XSL-RR 128/64 generator; pairs of 53-bit uniforms go through Box-Muller.
Because it follows that protocol step for step, a matching number shows the engine
implements the protocol as documented. It cannot catch an error in the protocol
itself. In the repository documentation only two parts were located when this file
was written: the canonical-hash prefix in ``docs/CONTRACTS.md`` and the versioned
stream key on a PCG64 generator in
``docs/decisions/financial/statements-evaluation/07-stochastic-forecast-kernels.md``.
The key's field names, the PCG variant and multiplier, and the Box-Muller step are
taken from the worksheet.

Reproduces (paths under finstack-quant/statements/tests/):

- statements/finance_forecast_regressions.rs:200 to :202  ``x normal levels seed=2**53, 2**53+1, 2**64-1`` (Q4)
- statements/finance_forecast_regressions.rs:326 to :329  ``rounded peer chain`` Q2 levels for ``rho in (-1, 0, 0.6, 1)``
- statements/finance_forecast_regressions.rs:386, :390    ``clipped/override chain`` 3-quarter levels for ``rho=0.6``
- statements/finance_forecast_regressions.rs:548           ``zero correlation`` Q2 level
- statements/finance_forecast_regressions.rs:936 and :937  ``x stream_state`` and ``x stream_id``
- statements/finance_forecast_regressions.rs:939 to :941   ``x normal levels seed=2**53+1``
- statements/finance_forecast_regressions.rs:615           ``x normal levels seed=11``
- statements/finance_forecast_regressions.rs:1106 to :1108 ``three-node chain`` Q2 levels
- statements/finance_forecast_regressions.rs:1133 to :1196 ``unit correlation`` 64-path ``(+1, -1)`` Q2 levels
- statements/finance_forecast_regressions.rs:1278 to :1280 ``a levels``
- statements/finance_forecast_regressions.rs:1320          ``peer shocks`` follower Q2 level
- evaluator/tests/monte_carlo.rs:431                      ``mc path 9`` Q2 failing ``x`` level
- forecast/forecast_tests.rs:584 to :586                   ``revenue levels seed=42``
- integration/money_integration_tests.rs:284 to :286, :335  ``revenue levels seed=42``
- integration/money_integration_tests.rs:336               ``revenue levels seed=99``, first entry
- integration/money_integration_tests.rs:365               ``price lognormal levels``, first two entries
- statements/monte_carlo_capital_structure.rs:235 to :237, :249, :254  ``ebitda levels``
- statements/monte_carlo_capital_structure.rs:591          ``covenant breaches``, first entry
- statements/finance_forecast_regressions.rs:886 to :889, :894 to :897, :902 to :905
  ``moment`` rows: mean, variance, mean tolerance, and variance tolerance (4 Gaussian SE for
  normal and mean-reverting; exact lognormal 4-SE and documented 10% bound for lognormal).
  The pinned third variance is written ``3.3516``; this script prints 3.3515999999999995.
- statements/finance_forecast_regressions.rs:1349          ``holt forecasts``
- statements/finance_temporal_regressions.rs:125 and :133  ``annualized growth``; the pin
  ``0.04060401`` is this script's 0.040604010000000024 rounded
- statements/finance_temporal_regressions.rs:197, :199, :203  ``dated growth``
- statements/monte_carlo_capital_structure.rs:305, :308, :313  ``sweep ledger explicit`` debt,
  interest and coverage
- statements/monte_carlo_capital_structure.rs:257, :260, :265  ``sweep ledger ebitda path``
- statements/monte_carlo_capital_structure.rs:167 to :169  ``debt percentiles``: the middle
  (second forecast quarter) entry of each row; the pins are rounded, the script prints
  6514537.652499999 and 7059682.390000001
- statements/monte_carlo_capital_structure.rs:176 to :178  second-quarter interest
  120069.44444444444 of the ledgers
- statements/monte_carlo_capital_structure.rs:419 and :420  ``floating coupon`` for 91 and 92 days
- finstack-quant-py/tests/test_plots_scenarios.py pins are reproduced by ``dcfplots``.

Conventions, all written into this file:

- ``levels`` returns three steps of an arithmetic walk ``base + drift * i + vol * sum(z)``
  or, with ``log=True``, a geometric one ``base * exp((drift - vol**2 / 2) * i + vol * sum(z))``.
- Sweep ledger: opening debt of 10,000,000 then 9,500,000, interest at 5% ACT/360 for
  90, 91 and 92 days on the balance two entries back, and half of cash after interest
  swept, rounded half-up to cents. Arithmetic is ``decimal`` at the default 28 digits,
  converted to binary64 for printing.
- Debt percentiles are ``statistics.quantiles`` (inclusive, n = 20) cut points 1, 10 and
  19 over 64 paths with run seed 7.
- Floating coupon: USD 10,000,000 times a 3% continuous forward converted to a simple
  rate plus a 4% margin, ACT/360.
- The moment, Holt and growth rows are closed-form expressions with every input
  written inline.

Produced with Python 3.14.8 (standard library only).
"""

from collections.abc import Iterator
from decimal import ROUND_HALF_UP, Decimal
import hashlib
import itertools
import json
import math
import statistics

PCG_MULTIPLIER = 47026247687942121848144207491837523525
STREAM_DOMAIN = "finstack.statements.forecast_stream"
ACCRUAL_DAYS = [90, 91, 92]
MONTE_CARLO_PATHS = 64


def stream_key(node: str, seed: int, run_seed: int | None = None, path: int | None = None) -> tuple[int, int]:
    """Initial state word and stream word: the first sixteen digest bytes of the hashed version 1 key."""
    data = {
        "version": 1,
        "node_id": node,
        "domain": STREAM_DOMAIN,
        "mode": "single_run" if run_seed is None else "monte_carlo_path",
        "seed": str(seed),
        "run_seed": None if run_seed is None else str(run_seed),
        "path": None if path is None else str(path),
    }
    digest = hashlib.sha256(
        b"finstack-canon/c1\0" + json.dumps(data, sort_keys=True, separators=(",", ":")).encode()
    ).digest()
    return int.from_bytes(digest[:8], "big"), int.from_bytes(digest[8:16], "big")


def stream_words(node: str, seed: int, run_seed: int | None = None, path: int | None = None) -> Iterator[int]:
    """Endless 64-bit outputs of PCG-XSL-RR 128/64 for the keyed stream."""
    state_seed, sequence = stream_key(node, seed, run_seed, path)
    increment = 2 * sequence + 1
    state = state_seed + increment
    state = (PCG_MULTIPLIER * state + increment) % 2**128
    while True:
        state = (PCG_MULTIPLIER * state + increment) % 2**128
        high, low = divmod(state, 2**64)
        rotation = high >> 58
        kept, wrapped = divmod(high ^ low, 2**rotation)
        yield wrapped * 2 ** (64 - rotation) + kept


def stream_normals(node: str, seed: int, run_seed: int | None = None, path: int | None = None) -> Iterator[float]:
    """Endless standard normals: Box-Muller pairs from successive 53-bit uniforms of the stream."""
    words = stream_words(node, seed, run_seed, path)
    while True:
        uniform = (next(words) >> 11) / 2**53
        angle = 2 * math.pi * ((next(words) >> 11) / 2**53)
        radius = math.sqrt(-2 * math.log(1 - uniform))
        yield radius * math.cos(angle)
        yield radius * math.sin(angle)


def levels(
    base: float,
    drift: float,
    volatility: float,
    node: str,
    seed: int,
    run_seed: int | None = None,
    path: int | None = None,
    *,
    log: bool = False,
) -> list[float]:
    """Three forecast levels of the keyed stream: arithmetic walk, or geometric when ``log`` is true."""
    draws = list(itertools.islice(stream_normals(node, seed, run_seed, path), 3))
    if log:
        return [
            base * math.exp((drift - volatility * volatility / 2) * step + volatility * sum(draws[:step]))
            for step in range(1, 4)
        ]
    return [base + drift * step + volatility * sum(draws[:step]) for step in range(1, 4)]


def sweep_ledger(cash: list[float]) -> list[list[float]]:
    """Rows of closing debt, interest and debt over interest for three quarters of a 50% cash sweep."""
    debt = [Decimal(10000000), Decimal(9500000)]
    rows = []
    for value, days in zip(cash, ACCRUAL_DAYS, strict=True):
        interest = debt[-2] * Decimal("0.05") * days / 360
        sweep = ((Decimal(str(value)) - interest) / 2).quantize(Decimal(".01"), rounding=ROUND_HALF_UP)
        debt.append(debt[-1] - sweep)
        rows.append([float(debt[-1]), float(interest), float(debt[-1] / interest)])
    return rows


def print_stream_rows() -> None:
    """Print the stream key and every seeded forecast row."""
    state, stream = stream_key("x", 2**53 + 1)
    print(f"x stream_state (seed 2**53+1) = {state!r}")
    print(f"x stream_id (seed 2**53+1) = {stream!r}")
    print(f"x normal levels seed=2**53+1 (base 100, drift 1.5, vol 3) = {levels(100, 1.5, 3, 'x', 2**53 + 1)!r}")
    print(f"x normal levels seed=11 (base 100, drift 0, vol 5) = {levels(100, 0, 5, 'x', 11)!r}")
    revenue = "base 100000, drift 100000, vol 15000"
    print(f"revenue levels seed=42 ({revenue}) = {levels(100000, 100000, 15000, 'revenue', 42)!r}")
    print(f"revenue Q2 seed=99 ({revenue}) = {levels(100000, 100000, 15000, 'revenue', 99)[0]!r}")
    print(f"a levels seed=1 (base 100, drift 0, vol 1) = {levels(100, 0, 1, 'a', 1)!r}")
    price = levels(100000, 11.5, 0.15, "price", 42, log=True)[:2]
    print(f"price lognormal levels Q2..Q3 seed=42 (base 100000, drift 11.5, vol 0.15) = {price!r}")
    ebitda = levels(1000000, 1000000, 300000, "ebitda", 11, 99, 0)
    print(f"ebitda levels seed=11 run_seed=99 path=0 (base 1e6, drift 1e6, vol 3e5) = {ebitda!r}")
    breaches_q1 = sum(
        levels(3000000, -0.18, 0.25, "ebitda", 99, 17, path, log=True)[0] < 2500000 for path in range(MONTE_CARLO_PATHS)
    )
    print(f"covenant breaches of 64 paths below 2500000 in forecast quarter 1 = {breaches_q1!r}")


def print_correlated_and_seed_rows() -> None:
    """Print the 64-bit seed pins, correlated-chain pins and evaluator error pin."""
    for seed in [2**53, 2**53 + 1, 2**64 - 1]:
        q4 = levels(100.0, 0.0, 1.0, "x", seed)[2]
        print(f"x normal Q4 seed={seed} (base 100, drift 0, vol 1) = {q4!r}")
    print(f"zero correlation node Q2 (seed=19, run_seed=7, path=0) = {levels(100.0, 0.0, 1.0, 'node', 19, 7, 0)[0]!r}")
    z_head = next(stream_normals("head", 1, 5, 0))
    z_mid = 0.8 * z_head + math.sqrt(1 - 0.8**2) * next(stream_normals("middle", 2, 5, 0))
    z_tail = -0.5 * z_mid + math.sqrt(1 - 0.5**2) * next(stream_normals("tail", 3, 5, 0))
    print(
        f"three-node chain Q2 (head, middle, tail; run_seed=5, path=0) = "
        f"{[100.0 + z_head, 100.0 + z_mid, 100.0 + z_tail]!r}"
    )
    unit_pairs = [
        (100.0 + z, 100.0 - z) for p in range(MONTE_CARLO_PATHS) for z in [next(stream_normals("peer", 1, 5, p))]
    ]
    print(f"unit correlation Q2 (+/-1, 64 paths, peer seed=1, run_seed=5) = {unit_pairs!r}")
    zp = list(itertools.islice(stream_normals("peer", 42, 7, 0), 3))
    zf_ind = list(itertools.islice(stream_normals("follower", 19, 7, 0), 3))
    zc_ind = list(itertools.islice(stream_normals("child", 23, 7, 0), 3))
    for rho in [-1.0, 0.0, 0.6, 1.0]:
        zf = [rho * a + math.sqrt(1.0 - rho * rho) * b for a, b in zip(zp, zf_ind, strict=True)]
        zc = [0.6 * a + math.sqrt(1.0 - 0.36) * b for a, b in zip(zf, zc_ind, strict=True)]
        lf = [100.0 + sum(zf[: k + 1]) for k in range(3)]
        lc = [100.0 + sum(zc[: k + 1]) for k in range(3)]
        print(f"rounded peer chain Q2 rho={rho} (follower, child) = {(lf[0], lc[0])!r}")
        if rho == 0.6:
            print(f"clipped/override chain rho=0.6 follower Q2..Q4 = {lf!r}")
            print(f"clipped/override chain rho=0.6 child Q2..Q4 = {lc!r}")
    z_peer = next(stream_normals("peer", 1, 5, 0))
    z_fol = 0.7 * z_peer + math.sqrt(1.0 - 0.49) * next(stream_normals("follower", 2, 5, 0))
    print(f"peer shocks follower Q2 (rho=0.7, run_seed=5, path=0) = {100.0 + z_fol!r}")
    mc_fail = 1.0 + 0.5 + next(stream_normals("x", 7, 42, 9))
    print(f"mc path 9 Q2 failing x level (seed=7, run_seed=42) = {mc_fail!r}")


def print_closed_forms() -> None:
    """Print the moment rows, the Holt forecasts and the growth rates."""
    moments = [
        (-44, 48, 0.04 * 48, None),
        (
            80 * math.exp(0.09),
            6400 * math.exp(0.18) * math.expm1(0.12),
            0.10 * (6400 * math.exp(0.18) * math.expm1(0.12)),
            math.exp(4 * 0.12) + 2 * math.exp(3 * 0.12) + 3 * math.exp(2 * 0.12) - 3,
        ),
        (1.76, 2.25 * (1 + 0.36 + 0.1296), 0.04 * (2.25 * (1 + 0.36 + 0.1296)), None),
    ]
    for name, (mean, variance, var_tol, kurt) in zip(["normal", "lognormal", "mean_reverting"], moments, strict=True):
        mean_tol = 4 * math.sqrt(variance / 20000)
        if kurt is None:
            print(f"moment {name} (mean, variance, 4*SE mean, 4*SE var) = {[mean, variance, mean_tol, var_tol]!r}")
        else:
            se4_var = 4 * variance * math.sqrt((kurt - 1) / 20000)
            print(
                f"moment {name} (mean, variance, 4*SE mean, 10% var tol, exact 4*SE var) = "
                f"{[mean, variance, mean_tol, var_tol, se4_var]!r}"
            )
    holt = [14.546875 + 2.1953125 * damping for damping in [0.9, 1.71, 2.439]]
    print(f"holt forecasts (level 14.546875, damped trend 2.1953125) = {holt!r}")
    annual = [(101 / 100) ** 4 - 1, (101 / 100) ** 12 - 1, (101 / 99) ** 2 - 1, (101 / 99) ** 6 - 1]
    print(f"annualized growth (one slot at 4 and 12 a year, two slots at 4 and 12 a year) = {annual!r}")
    dated = [
        (1.001) ** (365 / 2) - 1,
        (100.3 / 100.1) ** (365 / 7) - 1,
        (1.001) ** 365 - 1,
        (100.3 / 100.1) ** 365 - 1,
    ]
    print(f"dated growth (ACT/365F; spans of 2, 7, 1 and 1 days) = {dated!r}")


def print_ledgers() -> None:
    """Print both sweep ledgers, the debt percentiles and the floating coupons."""
    columns = "rows quarters; columns closing debt, interest, debt over interest"
    print(
        f"sweep ledger explicit cash 2200000, 3400000, 4600000 ({columns}) = {sweep_ledger([2200000, 3400000, 4600000])!r}"
    )
    path_ledger = sweep_ledger(levels(1000000, 1000000, 300000, "ebitda", 11, 99, 0))
    print(f"sweep ledger ebitda path seed=11 run_seed=99 path=0 ({columns}) = {path_ledger!r}")
    second_quarter_debt = [
        sweep_ledger(levels(1000000, 1000000, 300000, "ebitda", 11, 7, path))[1][0] for path in range(MONTE_CARLO_PATHS)
    ]
    percentiles = statistics.quantiles(second_quarter_debt, n=20, method="inclusive")[::9]
    print(f"debt percentiles p5, p50, p95 (second forecast quarter, run_seed=7, 64 paths) = {percentiles!r}")
    for days in [91, 92]:
        coupon = 1e7 * (math.expm1(0.03 * days / 360) + 0.04 * days / 360)
        print(f"floating coupon days={days} (USD) = {coupon!r}")


def main() -> None:
    """Print every row in the order of the original worksheet."""
    print_stream_rows()
    print_correlated_and_seed_rows()
    print_closed_forms()
    print_ledgers()


if __name__ == "__main__":
    main()
