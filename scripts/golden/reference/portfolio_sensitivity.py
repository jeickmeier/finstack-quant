"""Offline reference values for the portfolio benchmark preflight checks.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.portfolio_sensitivity``.
The script reads no file, writes no file and does not import the engine,
NumPy or QuantLib; every input is a constant below. Arithmetic is IEEE double
and each value is printed with ``repr`` on its own labelled line.

Reproduces, under ``finstack-quant/portfolio/benches/``:

- ``support/trace.rs:114`` variance swap PV 312.323778081422 (tolerance 1e-6;
  the script prints 312.32377808142206).
- ``parallel_thresholds.rs:56-61`` historical VaR, expected shortfall and the
  first position's tail share for 400, 500 and 600 positions.
- ``sensitivity_simulation.rs:497-499`` parametric risk totals and first
  factor terms. The script prints 9950951737.655294 for the 1,024 position,
  24 factor total where the bench literal is 9950951737.655296 (one unit in
  the last place apart).
- ``sensitivity_simulation.rs:161,163,208,210`` P&L of USD 9,700 at one year
  for continuous rate moves of -2 bp and +2 bp (tolerance 1e-8).
- ``sensitivity_simulation.rs:259,303`` central 1 bp rate delta of USD 9,700
  at one year (tolerance 1e-8).
- ``sensitivity_simulation.rs:393,406,433`` +10 bp stress P&L: first position
  and the 256 and 1,024 position totals (tolerance 1e-7 on the totals).
- ``sensitivity_simulation.rs:452`` factor-model variance for 256 and 1,024
  positions.
- ``finstack-quant/portfolio/tests/portfolio/repricing_engine.rs`` (lines 214,
  243-247, 281, 290-294, 443-447, 563, 583-587) and ``delta_engine.rs``
  (lines 42, 170, 211): the USD 100,000 deposit (PV USD 97,000 — ten times the
  USD 10,000 deposit / USD 9,700 PV in ``sensitivity_simulation.rs``) at 1 bp
  and 5 bp bump widths, and the EUR/JPY triangulated FX forward under
  ``USD/EUR`` 1% relative shifts.
- ``finstack-quant/portfolio/tests/portfolio/aggregation_metrics.rs`` (lines
  584-602): 1-lot and -3-lot embedded-option vega for ``EUR-CALLABLE`` on a
  100-step Hull-White lattice (`kappa = 0.03`, flat 0% EUR discount curve,
  ``EUR/USD = 1.25``).

Tool versions the numbers were produced with: Python 3.14.8 standard library
only (``math``, ``statistics.NormalDist``), macOS arm64.

Conventions and hard-coded choices, none read from an instrument:

- Variance swap: 733 days on ACT/365F, discount factor
  ``0.96 - 0.045 * (T - 1)``, spot 150, dividend yield 2% continuous, flat 25%
  Black-76 volatility, variance strike 0.0625, variance notional 100,000. The
  replication integrand is the out-of-the-money option price over strike
  squared on the 11 quoted strikes with the trapezoid rule, plus 64 trapezoids
  in each wing (one third of the lowest strike up to it, the highest strike up
  to three times it), less the usual forward correction at the highest quoted
  strike at or below the forward. The wing ranges, the 64 trapezoids and the
  half-put, half-call blend at the split strike mirror the benchmark's
  pricer; none of them is shown to be converged.
- Historical risk: 4,000 scenarios; the portfolio P&L of ``n`` positions is
  the closed-form sum of ``1000 * sin(0.013 * s - 0.007 * i)`` over positions
  ``i``. VaR is the 200th worst scenario (index 199 after an ascending sort)
  and expected shortfall the mean of the 200 worst. The 5% tail count of 200
  is a constant here.
- Parametric risk: factor variance 0.04, exposure of factor ``f`` equal to
  ``n * (100 + (n - 1) * 0.005 - 0.5 * f)``.
- Rate moves: continuous compounding, one-year cash of USD 9,700 (from the
  USD 10,000 bench deposit) and USD 97,000 (from the USD 100,000
  ``CountedDeposit`` test fixture); the stress portfolio repeats (discount
  factor, years) pairs (0.97, 1), (0.8, 5), (0.6, 10) on USD 10,000 each.
- Triangulated FX forward: EUR 100 against JPY 165 at spot EUR/USD = 1.10 and
  USD/JPY = 150, shifted by ±1% and ±2% relative moves on ``USD/EUR``.

One quantity of the worksheet is not carried over: it printed
``222610776.7484875 + 2 * PV`` beside the variance swap values, and the
literal in that expression has no stated source.
"""

from collections.abc import Callable
from datetime import date
from itertools import pairwise
from math import exp, expm1, floor, fsum, log, sin, sinh, sqrt
from statistics import NormalDist

YEARS = 733 / 365
DISCOUNT_FACTOR = 0.96 - 0.045 * (YEARS - 1)
FORWARD = 150 * exp(-0.02 * YEARS) / DISCOUNT_FACTOR
QUOTED_STRIKES = [50, 75, 100, 120, 140, 160, 180, 200, 240, 300, 400]
TOTAL_DEVIATION = 0.25 * sqrt(YEARS)
WING_TRAPEZOIDS = 64
VARIANCE_STRIKE = 0.0625
VARIANCE_NOTIONAL = 1e5
SCENARIOS = 4000
TAIL_SCENARIOS = 200
SPLIT_STRIKE = max(strike for strike in QUOTED_STRIKES if strike <= FORWARD)


def strip_value(strike: float, put_weight: float) -> float:
    """Undiscounted option value over strike squared; ``put_weight`` 1 is a put, 0 a call."""
    moneyness = log(FORWARD / strike) / TOTAL_DEVIATION + TOTAL_DEVIATION / 2
    cdf = NormalDist().cdf
    call = FORWARD * cdf(moneyness) - strike * cdf(moneyness - TOTAL_DEVIATION)
    return (call + put_weight * (strike - FORWARD)) / strike**2


def put_wing_weight(_strike: float) -> float:
    """Put weight for the low-strike wing: all put."""
    return 1


def call_wing_weight(_strike: float) -> float:
    """Put weight for the high-strike wing: all call."""
    return 0


def quoted_weight(strike: float) -> float:
    """Put weight on the quoted strikes: put below the split strike, half at it, call above."""
    if strike < SPLIT_STRIKE:
        return 1
    if strike == SPLIT_STRIKE:
        return 0.5
    return 0


def wing_grid(low: float, high: float) -> list[float]:
    """The 65 equally spaced strikes from ``low`` to ``high``."""
    return [low + step * (high - low) / WING_TRAPEZOIDS for step in range(WING_TRAPEZOIDS + 1)]


def trapezoid(strikes: list[float], weight: Callable[[float], float]) -> float:
    """Trapezoid-rule integral of ``strip_value`` over ``strikes``."""
    return sum(
        (strip_value(low, weight(low)) + strip_value(high, weight(high))) * (high - low) / 2
        for low, high in pairwise(strikes)
    )


def print_variance_swap() -> None:
    """Print the variance swap inputs, fair variance and PV."""
    fair_variance = (
        2
        / YEARS
        * (
            trapezoid(wing_grid(QUOTED_STRIKES[0] / 3, QUOTED_STRIKES[0]), put_wing_weight)
            + trapezoid(wing_grid(QUOTED_STRIKES[-1], QUOTED_STRIKES[-1] * 3), call_wing_weight)
            + trapezoid(QUOTED_STRIKES, quoted_weight)
            - (FORWARD / SPLIT_STRIKE - 1 - log(FORWARD / SPLIT_STRIKE))
        )
    )
    present_value = (fair_variance - VARIANCE_STRIKE) * VARIANCE_NOTIONAL * DISCOUNT_FACTOR
    print(f"variance swap discount factor at 733 days: {DISCOUNT_FACTOR!r}")
    print(f"variance swap forward price: {FORWARD!r}")
    print(f"variance swap split strike: {SPLIT_STRIKE!r}")
    print(f"variance swap fair variance (annualised, decimal): {fair_variance!r}")
    print(f"variance swap PV (USD): {present_value!r}")


def print_historical_risk() -> None:
    """Print historical VaR, expected shortfall and the first position's tail share."""
    for positions in [400, 500, 600]:
        ranked = sorted(
            (1000 * sin(0.013 * scenario - 0.0035 * (positions - 1)) * sin(positions * 0.0035) / sin(0.0035), scenario)
            for scenario in range(SCENARIOS)
        )
        tail = ranked[:TAIL_SCENARIOS]
        print(f"historical risk, {positions} positions, 200th worst P&L (VaR, USD): {ranked[199][0]!r}")
        print(f"historical risk, {positions} positions, 200th worst scenario index: {ranked[199][1]!r}")
        print(f"historical risk, {positions} positions, 201st worst P&L (USD): {ranked[200][0]!r}")
        print(f"historical risk, {positions} positions, 201st worst scenario index: {ranked[200][1]!r}")
        shortfall = fsum(pnl for pnl, _ in tail) / 200
        first_position = fsum(1000 * sin(0.013 * scenario) for _, scenario in tail) / 200
        print(f"historical risk, {positions} positions, expected shortfall (USD): {shortfall!r}")
        print(f"historical risk, {positions} positions, first position tail mean (USD): {first_position!r}")


def print_parametric_risk() -> None:
    """Print the parametric factor risk totals and first factor terms."""
    for positions, factors in [(256, 24), (1024, 24), (1024, 64)]:
        risks = [0.04 * (positions * (100 + (positions - 1) * 0.005 - factor * 0.5)) ** 2 for factor in range(factors)]
        print(f"parametric risk, {positions} positions, {factors} factors, total (USD squared): {fsum(risks)!r}")
        print(f"parametric risk, {positions} positions, {factors} factors, first factor (USD squared): {risks[0]!r}")


def print_rate_moves() -> None:
    """Print the USD 9,700 one-year rate controls and the stress portfolio totals."""
    print(f"USD 9,700 one-year central delta per 1 bp (USD): {-9700 * sinh(0.0001)!r}")
    for basis_points in [-2, 2, 10]:
        print(f"USD 9,700 one-year P&L for {basis_points:+d} bp (USD): {9700 * expm1(-basis_points * 0.0001)!r}")
    for positions in [256, 1024]:
        cash = [(0.97, 1), (0.8, 5), (0.6, 10)] * (positions // 3 + 1)
        stress = fsum(10000 * discount * expm1(-0.001 * years) for discount, years in cash[:positions])
        variance = 0.04 * fsum(-10000 * discount * sinh(years * 0.0001) for discount, years in cash[:positions]) ** 2
        print(f"stress portfolio, {positions} positions, +10 bp P&L (USD): {stress!r}")
        print(f"stress portfolio, {positions} positions, factor variance (USD squared): {variance!r}")


def print_test_rate_and_fx_moves() -> None:
    """Print the USD 97,000 (100k notional) test pins and the EUR/JPY triangulated FX cross."""
    print(f"USD 97,000 (100k notional) central 1 bp delta (USD): {-97000 * sinh(0.0001)!r}")
    for basis_points in [-2, -1, 0, 1, 2]:
        print(
            f"USD 97,000 (100k notional) grid P&L at {basis_points:+d} bp (USD): {97000 * expm1(-basis_points * 0.0001)!r}"
        )
    print(f"USD 97,000 (100k notional) central 5 bp delta per bp (USD): {-97000 * sinh(0.0005) / 5!r}")
    for basis_points in [-10, -5, 0, 5, 10]:
        print(
            f"USD 97,000 (100k notional) 5 bp grid P&L at {basis_points:+d} bp (USD): {97000 * expm1(-basis_points * 0.0001)!r}"
        )
    for shift_pct in [-2, -1, 0, 1, 2]:
        pnl = 100 * (1.10 / (1 + 0.01 * shift_pct) - 1.10)
        print(f"EUR/JPY 100 forward P&L at {shift_pct:+d}% USD/EUR (USD): {pnl!r}")
    fx_delta = 100 * (1.10 / 1.01 - 1.10 / 0.99) / 2
    print(f"EUR/JPY 100 forward central 1% USD/EUR delta (USD): {fx_delta!r}")


def _round_half_away(value: float) -> int:
    """Round half away from zero to match Rust ``f64::round``."""
    return floor(value + 0.5) if value >= 0.0 else -floor(-value + 0.5)


def _smoothed_call_inplace(values: list[float], exercise_price: float) -> None:
    """Apply piecewise-linear kink smoothing to ``min(value, exercise_price)``."""
    diffs: list[float] = []
    for val in values:
        diff = val - exercise_price
        diffs.append(0.0 if abs(diff) <= 1e-12 * max(abs(val), abs(exercise_price)) else diff)
    count = len(diffs)
    corrections = [0.0] * count
    for lo in range(count - 1):
        left, right = diffs[lo], diffs[lo + 1]
        if (left > 0.0 and right <= 0.0) or (left <= 0.0 and right > 0.0):
            theta = abs(left) / (abs(left) + abs(right))
            this_rise = abs(right - left)
            if right > 0.0:
                beyond = (diffs[lo + 2] - right) if lo + 2 < count else None
                from_pos = 1.0 - theta
            else:
                beyond = (diffs[lo - 1] - left) if lo >= 1 else None
                from_pos = theta
            beyond_rise = this_rise if beyond is None else max(beyond, 0.0)
            left_fade = min(2.0 * theta, 1.0) if lo == 0 else 1.0
            right_fade = min(2.0 * (1.0 - theta), 1.0) if lo + 1 == count - 1 else 1.0
            rise = left_fade * right_fade * ((1.0 - from_pos) * beyond_rise + from_pos * this_rise)
            reach = 0.5 - theta
            excess = 0.5 * rise * reach * reach
            corrections[lo] += (excess if reach > 0.0 else 0.0) - rise * (1.0 - theta) / 24.0
            corrections[lo + 1] += (0.0 if reach > 0.0 else excess) - rise * theta / 24.0
    for idx in range(count):
        values[idx] = min(values[idx], exercise_price) - corrections[idx]


def print_eur_callable_vega() -> None:
    """Print the 1-lot and -3-lot EUR-CALLABLE HW1F embedded-option vega."""
    as_of = date(2024, 1, 1)
    unadj = [
        date(2024, 1, 2),
        date(2024, 7, 2),
        date(2025, 1, 2),
        date(2025, 7, 2),
        date(2026, 1, 2),
        date(2026, 7, 2),
        date(2027, 1, 2),
        date(2027, 7, 2),
        date(2028, 1, 2),
        date(2028, 7, 2),
        date(2029, 1, 2),
    ]
    pays = [
        date(2024, 1, 2),
        date(2024, 7, 2),
        date(2025, 1, 2),
        date(2025, 7, 2),
        date(2026, 1, 2),
        date(2026, 7, 2),
        date(2027, 1, 4),
        date(2027, 7, 2),
        date(2028, 1, 3),
        date(2028, 7, 3),
        date(2029, 1, 2),
    ]
    cashflows: list[tuple[float, float]] = []
    for idx in range(1, len(pays)):
        a0, a1 = unadj[idx - 1], unadj[idx]
        d1 = min(a0.day, 30)
        d2 = 30 if (a1.day == 31 and d1 == 30) else a1.day
        yf = ((a1.year - a0.year) * 360 + (a1.month - a0.month) * 30 + (d2 - d1)) / 360.0
        amt = 1_000_000.0 * 0.05 * yf + (1_000_000.0 if idx == len(pays) - 1 else 0.0)
        cashflows.append(((pays[idx] - as_of).days / 365.0, amt))

    maturity_t = cashflows[-1][0]
    call_t = (date(2026, 1, 2) - as_of).days / 365.0
    anchors = sorted({t for t, _ in cashflows} | {call_t})
    target_dt = maturity_t / 100.0
    grid = [0.0]
    prev = 0.0
    for anchor in anchors:
        substeps = max(1, _round_half_away((anchor - prev) / target_dt))
        for step_idx in range(1, substeps):
            grid.append(prev + (anchor - prev) * step_idx / substeps)
        grid.append(anchor)
        prev = anchor

    n_steps = len(grid) - 1
    dts = [grid[i + 1] - grid[i] for i in range(n_steps)]
    sigma, kappa = 0.02, 0.03
    dxs = [0.0] + [sigma * sqrt(3.0 * dt) for dt in dts]
    dxs[0] = dxs[1]
    widths = [1]
    for step_idx, dt in enumerate(dts):
        scale = (dxs[step_idx] * (1.0 - kappa * dt)) / dxs[step_idx + 1]
        edge = _round_half_away((widths[step_idx] // 2) * scale)
        widths.append(2 * abs(edge) + 3)

    curr_q = [1.0]
    all_branches: list[list[tuple[int, tuple[float, float, float]]]] = []
    all_node_dfs: list[list[float]] = []
    for step_idx in range(n_steps):
        dt_i, dx_c, dx_n = dts[step_idx], dxs[step_idx], dxs[step_idx + 1]
        variance = sigma * sigma * dt_i
        kappa_factor = 1.0 - kappa * dt_i
        width = widths[step_idx]
        j_min = -(width // 2)
        next_j_min = -(widths[step_idx + 1] // 2)
        branches: list[tuple[int, tuple[float, float, float]]] = []
        for idx in range(width):
            j = j_min + idx
            center = _round_half_away(j * (dx_c * kappa_factor / dx_n))
            eta = j * dx_c * kappa_factor - center * dx_n
            a_coeff = (variance + eta * eta) / (dx_n * dx_n)
            b_coeff = eta / dx_n
            probs = (0.5 * (a_coeff + b_coeff), 1.0 - a_coeff, 0.5 * (a_coeff - b_coeff))
            branches.append((center - next_j_min, probs))
        all_branches.append(branches)
        base_dfs = [exp(-((j_min + idx) * dx_c) * dt_i) for idx in range(width)]
        weighted_sum = fsum(q * val for q, val in zip(curr_q, base_dfs))
        alpha_step = log(weighted_sum) / dt_i
        node_dfs = [val * exp(-alpha_step * dt_i) for val in base_dfs]
        all_node_dfs.append(node_dfs)
        next_q = [0.0] * widths[step_idx + 1]
        for idx, (q, df) in enumerate(zip(curr_q, node_dfs)):
            off, (pu, pm, pd) = branches[idx]
            mass = q * df
            next_q[off + 1] += mass * pu
            next_q[off] += mass * pm
            next_q[off - 1] += mass * pd
        curr_q = next_q

    cf_by_step: dict[int, float] = {}
    for t_cf, amt in cashflows:
        nearest = min(range(len(grid)), key=lambda i: abs(grid[i] - t_cf))
        cf_by_step[nearest] = cf_by_step.get(nearest, 0.0) + amt
    call_step = min(range(len(grid)), key=lambda i: abs(grid[i] - call_t))

    v_straight = [cf_by_step.get(n_steps, 0.0)] * widths[n_steps]
    v_callable = [cf_by_step.get(n_steps, 0.0)] * widths[n_steps]
    for step_idx in range(n_steps - 1, -1, -1):
        width = widths[step_idx]
        branches = all_branches[step_idx]
        node_dfs = all_node_dfs[step_idx]
        cf_here = cf_by_step.get(step_idx, 0.0)
        next_straight = [0.0] * width
        next_callable = [0.0] * width
        for idx in range(width):
            off, (pu, pm, pd) = branches[idx]
            df = node_dfs[idx]
            next_straight[idx] = df * (pu * v_straight[off + 1] + pm * v_straight[off] + pd * v_straight[off - 1])
            next_callable[idx] = df * (pu * v_callable[off + 1] + pm * v_callable[off] + pd * v_callable[off - 1])
        if step_idx == call_step:
            _smoothed_call_inplace(next_callable, 1_000_000.0)
        v_straight = [val + cf_here for val in next_straight]
        v_callable = [val + cf_here for val in next_callable]

    option_up = v_callable[0] - v_straight[0]
    option_down = -150_000.0  # deterministic sigma=0 limit: 3Y of 5% coupons forfeited if called
    eur_vega_1lot = (option_up - option_down) / 0.02 * 0.01
    for lots in (1.0, -3.0):
        eur_val = lots * eur_vega_1lot
        usd_val = eur_val * 1.25
        print(f"EUR-CALLABLE {lots:g} lots embedded-option vega (EUR): {eur_val!r}")
        print(f"EUR-CALLABLE {lots:g} lots embedded-option vega (USD): {usd_val!r}")


def main() -> None:
    """Print every reference value, one labelled line each."""
    print_variance_swap()
    print_historical_risk()
    print_parametric_risk()
    print_rate_moves()
    print_test_rate_and_fx_moves()
    print_eur_callable_vega()


if __name__ == "__main__":
    main()
