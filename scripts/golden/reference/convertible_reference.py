"""Independent offline reference values for the six convertible-bond pricing-catalogue pins.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.convertible_reference``.
The script reads no file, writes no file and does not import the engine or
QuantLib; every input is a constant below. Each value is printed at full
precision on its own labelled line.

Benchmarks (compared in
``finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs``):

- ``cb_base``: par 1000 + accrued coupon 50 * 90/365 = 1012.3287671232877 USD (tol 1e-7).
- ``cb_zero``: par 1000.0 USD (tol 1e-7).
- ``cb_cp100``: exact continuous-time Black-Scholes benchmark
  ``1050 + Call_BS(1000, 1000, 275/365, r=0, q=0, sigma=0.20) = 1119.169542482098`` USD
  (checked within 0.05 USD lattice-discretization tolerance; cross-checked against
  4000-step plain CRR without terminal smoothing).
- ``cb_zero_cp``: exact continuous-time Black-Scholes benchmark
  ``1000 + Call_BS(...) = 1069.169542482098`` USD (tol 0.05 USD).
- ``cb_trigger`` (1300 instantaneous barrier): converged barrier-aligned
  Crank-Nicolson PDE (`nx >= 800, nt = 800`) = ``1080.980926...`` USD
  (tol 1.50 USD for 200-step lattice barrier alignment; note that production's
  ``PriceTrigger`` models an instantaneous barrier `S >= H` rather than a
  path-dependent 20-of-20 closing window per ``valuator.rs``).
- ``cb_trigger_lo`` (1100 instantaneous barrier): converged barrier-aligned
  Crank-Nicolson PDE (`nx >= 800, nt = 800`) = ``1110.766089...`` USD
  (tol 1.00 USD).

This script intentionally avoids any 200-step lattice coupling, ``/12`` central-node
smoothing, ``/24`` two-node boundary smoothing, or node-by-node crossing tricks.
"""

from decimal import Decimal, getcontext
import math
from statistics import NormalDist

import numpy as np

getcontext().prec = 48

PAR = 1000.0
VOL = 0.20
T_YEARS = 275.0 / 365.0
T_COUPON1 = 91.0 / 275.0 * T_YEARS
COUPON_1 = 50.0 * 181.0 / 365.0
COUPON_2 = 50.0 * 184.0 / 365.0


def bs_atm_call(spot: float = PAR, strike: float = PAR, vol: float = VOL, maturity: float = T_YEARS) -> float:
    """Exact Black-Scholes call option value with zero interest rate and zero dividend yield."""
    std = NormalDist()
    d1 = (math.log(spot / strike) + 0.5 * vol * vol * maturity) / (vol * math.sqrt(maturity))
    d2 = d1 - vol * math.sqrt(maturity)
    return spot * std.cdf(d1) - strike * std.cdf(d2)


def plain_crr_voluntary(steps: int, has_coupons: bool = True) -> float:
    """Plain Cox-Ross-Rubinstein backward roll without smoothing hacks (convergence check)."""
    dt = T_YEARS / steps
    u = math.exp(VOL * math.sqrt(dt))
    d = 1.0 / u
    p = (1.0 - d) / (u - d)
    c1 = COUPON_1 if has_coupons else 0.0
    c2 = COUPON_2 if has_coupons else 0.0
    step_c1 = round(T_COUPON1 / dt)
    j = np.arange(steps + 1)
    spot = PAR * (u ** (2 * j - steps))
    values = np.maximum(PAR, spot) + c2
    for step in range(steps - 1, -1, -1):
        values = p * values[1:] + (1.0 - p) * values[:-1]
        if step == step_c1:
            values = values + c1
        spot = PAR * (u ** (2 * np.arange(step + 1) - step))
        values = np.maximum(values, spot)
    return float(values[0])


def thomas_solve(lower: np.ndarray, diag: np.ndarray, upper: np.ndarray, rhs: np.ndarray) -> np.ndarray:
    """Solve a tridiagonal system Ax = rhs via the Thomas algorithm."""
    n = diag.shape[0]
    c_prime = np.empty(n - 1, dtype=np.float64)
    d_prime = np.empty(n, dtype=np.float64)
    c_prime[0] = upper[0] / diag[0]
    d_prime[0] = rhs[0] / diag[0]
    for i in range(1, n - 1):
        denom = diag[i] - lower[i - 1] * c_prime[i - 1]
        c_prime[i] = upper[i] / denom
        d_prime[i] = (rhs[i] - lower[i - 1] * d_prime[i - 1]) / denom
    d_prime[n - 1] = (rhs[n - 1] - lower[n - 2] * d_prime[n - 2]) / (diag[n - 1] - lower[n - 2] * c_prime[n - 2])
    x = np.empty(n, dtype=np.float64)
    x[n - 1] = d_prime[n - 1]
    for i in range(n - 2, -1, -1):
        x[i] = d_prime[i] - c_prime[i] * x[i + 1]
    return x


def pde_instantaneous_barrier(trigger: float, nx: int = 800, nt: int = 800) -> float:
    """Converged barrier-aligned Crank-Nicolson PDE for continuous instantaneous-trigger conversion.

    Conversion is permitted at maturity and continuously prior to maturity whenever
    ``S >= trigger``, matching the instantaneous barrier approximation documented in
    ``convertible/pricing/valuator.rs`` (independent of any 200-step lattice smoothing).
    """
    x0 = math.log(PAR)
    x_trig = math.log(trigger)
    width = 6.0 * VOL * math.sqrt(T_YEARS)
    x_min = x0 - width
    x_max_target = max(x0 + width, x_trig + 2.0 * VOL * math.sqrt(T_YEARS))
    dx_approx = (x_max_target - x_min) / nx
    k_trig = round((x_trig - x_min) / dx_approx)
    dx = (x_trig - x_min) / k_trig
    grid_n = math.ceil((x_max_target - x_min) / dx)
    x = x_min + np.arange(grid_n + 1) * dx
    spot = np.exp(x)
    dt = T_YEARS / nt
    nt1 = round(T_COUPON1 / dt)

    a = 0.5 * VOL * VOL / (dx * dx) + 0.25 * VOL * VOL / dx
    b = -VOL * VOL / (dx * dx)
    c = 0.5 * VOL * VOL / (dx * dx) - 0.25 * VOL * VOL / dx

    m = grid_n - 1
    lower_a = np.full(m - 1, -0.5 * dt * a, dtype=np.float64)
    diag_a = np.full(m, 1.0 - 0.5 * dt * b, dtype=np.float64)
    upper_a = np.full(m - 1, -0.5 * dt * c, dtype=np.float64)

    values = np.where(spot >= trigger - 1e-12, np.maximum(PAR, spot), PAR) + COUPON_2
    mask = spot >= trigger - 1e-12
    for step in range(nt - 1, -1, -1):
        rem_coupon = COUPON_1 if step < nt1 else 0.0
        v_low = PAR + COUPON_2 + rem_coupon
        v_high = spot[-1]
        rhs = (1.0 + 0.5 * dt * b) * values[1:-1] + 0.5 * dt * a * values[:-2] + 0.5 * dt * c * values[2:]
        rhs[0] += 0.5 * dt * a * v_low
        rhs[-1] += 0.5 * dt * c * v_high
        values[0] = v_low
        values[1:-1] = thomas_solve(lower_a, diag_a, upper_a, rhs)
        values[-1] = v_high
        if step == nt1:
            values += COUPON_1
        values[mask] = np.maximum(values[mask], spot[mask])
    return float(np.interp(x0, x, values))


def main() -> None:
    """Print every independent convertible benchmark and convergence diagnostic."""
    cb_base = Decimal(1000) + Decimal(50) * Decimal(90) / Decimal(365)
    cb_zero = Decimal(1000)
    call_bs = bs_atm_call()
    cb_cp100_bs = 1050.0 + call_bs
    cb_zero_cp_bs = 1000.0 + call_bs
    cb_cp100_crr = plain_crr_voluntary(4000, has_coupons=True)

    print(f"cb_base PV (USD, exact accrued): {cb_base}")
    print(f"cb_zero PV (USD, exact par): {cb_zero}")
    print(f"bs_atm_call (USD): {call_bs:.12f}")
    print(f"cb_cp100 PV (USD, exact Black-Scholes): {cb_cp100_bs:.12f}")
    print(f"cb_zero_cp PV (USD, exact Black-Scholes): {cb_zero_cp_bs:.12f}")
    print(f"cb_cp100 convergence check (4000-step CRR - BS): {cb_cp100_crr - cb_cp100_bs:.8f}")

    for name, trigger in (("cb_trigger", 1300.0), ("cb_trigger_lo", 1100.0)):
        pde_400 = pde_instantaneous_barrier(trigger, nx=400, nt=400)
        pde_800 = pde_instantaneous_barrier(trigger, nx=800, nt=800)
        print(f"{name} PV, instantaneous trigger {int(trigger)} (USD, CN-PDE 800x800): {pde_800:.12f}")
        print(f"{name} PDE convergence delta (800 - 400): {pde_800 - pde_400:.8f}")


if __name__ == "__main__":
    main()
