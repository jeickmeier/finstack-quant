"""Offline Philox4x32-10 and OU schedule reference for ``draw_option_cost.rs``.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.revolver_draw_option_reference``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces all 61 cashflow rows (13 principal draw/repayment rows and 48
quarterly ACT/360 interest and fee rows) in:
``finstack-quant/valuations/fixed-income/tests/revolving_credit/draw_option_cost.rs``
(``raw_cashflow_schedule_matches_independent_six_path_fixture``).

Model and conventions:

- Facility ``RCF-EXPECTED`` (scenario ``"base"``), 3 antithetic estimator pairs
  (6 paths) on ``2024-01-15`` to ``2027-01-15`` (ACT/365F model clock, weekly
  refinement ``dt <= 1/52`` over the 12 unadjusted quarterly observation dates).
- Philox4x32-10 seeded with FNV-1a-64(``"RCF-EXPECTED" || 0xff || "base"``),
  consuming 3 standard normals per step per estimator pair via grid-centred
  52-bit uniforms and Box-Muller.
- Exact Ornstein-Uhlenbeck utilization transition (``theta=0.6, kappa=1.0,
  sigma=0.25``) clamped to ``[0, 1]`` from initial utilization ``0.20``
  (USD 10,000,000 drawn of USD 50,000,000 commitment).
- Principal draws occur at period midpoints ``l + (r - l) // 2``. Quarterly
  charges accrue ACT/360 on the time-weighted average drawn/undrawn balance:
  SOFR-3M + 250 bp floating coupon (first period fixed at 4.0%, subsequent
  periods projected from the flat 4.0% continuous ACT/360 forward curve with
  2-day USD Settlement fixing lag), 25 bp commitment fee, 10 bp usage fee,
  and 5 bp facility fee.
"""

from datetime import date, timedelta
from itertools import pairwise
import math

import QuantLib as ql  # type: ignore[import-not-found]

AS_OF = date(2024, 1, 15)
COMMITMENT = 50_000_000.0
INITIAL_UTIL = 0.20
THETA = 0.60
KAPPA = 1.0
SIGMA = 0.25
SPREAD = 0.025
FIRST_FIXING = 0.04
FLAT_FWD_CONT = 0.04
MAX_MC_TIME_STEP = 1.0 / 52.0
US_SETTLEMENT = ql.UnitedStates(ql.UnitedStates.Settlement)


def fnv1a_extend(h: int, data: bytes) -> int:
    """Extend a 64-bit FNV-1a hash with ``data``."""
    for b in data:
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def derive_seed(identity: str, role: str) -> int:
    """Derive 64-bit stream seed matching ``models::monte_carlo::seed::derive_seed``."""
    h = fnv1a_extend(0xCBF29CE484222325, identity.encode())
    h = fnv1a_extend(h, b"\xff")
    return fnv1a_extend(h, role.encode())


def mulhilo(a: int, b: int) -> tuple[int, int]:
    """Return high and low 32-bit halves of unsigned 32x32-bit product."""
    prod = a * b
    return (prod >> 32) & 0xFFFFFFFF, prod & 0xFFFFFFFF


class PhiloxRng:
    """Philox 4x32-10 PRNG with 64-bit key/stream and Box-Muller normals."""

    M0, M1 = 0xD2511F53, 0xCD9E8D57
    W0, W1 = 0x9E3779B9, 0xBB67AE85

    def __init__(self, key: int, stream_id: int) -> None:
        self.key = key
        self.stream_id = stream_id
        self.counter = 0
        self.idx = 4
        self.block = [0, 0, 0, 0]
        self.spare: float | None = None

    def generate_block(self) -> None:
        v0 = self.counter & 0xFFFFFFFF
        v1 = (self.counter >> 32) & 0xFFFFFFFF
        v2 = self.stream_id & 0xFFFFFFFF
        v3 = (self.stream_id >> 32) & 0xFFFFFFFF
        k0 = self.key & 0xFFFFFFFF
        k1 = (self.key >> 32) & 0xFFFFFFFF
        for _ in range(10):
            hi0, lo0 = mulhilo(v0, self.M0)
            hi1, lo1 = mulhilo(v2, self.M1)
            v0 = hi1 ^ v1 ^ k0
            v1 = lo1
            v2 = hi0 ^ v3 ^ k1
            v3 = lo0
            k0 = (k0 + self.W0) & 0xFFFFFFFF
            k1 = (k1 + self.W1) & 0xFFFFFFFF
        self.block = [v0, v1, v2, v3]
        self.idx = 0
        self.counter = (self.counter + 1) & 0xFFFFFFFFFFFFFFFF

    def next_u01_pair(self) -> tuple[float, float]:
        scale = 1.0 / (1 << 52)
        if self.idx == 0:
            b = self.block
            self.idx = 4
            w0 = (b[1] << 32) | b[0]
            w1 = (b[3] << 32) | b[2]
        elif self.idx in (2, 4):
            prev_hi = (self.block[3] << 32) | self.block[2]
            was_mid = self.idx == 2
            self.generate_block()
            b = self.block
            lo = (b[1] << 32) | b[0]
            hi = (b[3] << 32) | b[2]
            if was_mid:
                self.idx = 2
                w0, w1 = prev_hi, lo
            else:
                self.idx = 4
                w0, w1 = lo, hi
        else:
            raise RuntimeError("unexpected odd word index")
        return (((w0 >> 12) + 0.5) * scale, ((w1 >> 12) + 0.5) * scale)

    def fill_std_normals(self, n: int) -> list[float]:
        out = [0.0] * n
        i = 0
        if n > 0 and self.spare is not None:
            out[0] = self.spare
            self.spare = None
            i = 1
        while i < n:
            u1, u2 = self.next_u01_pair()
            r = math.sqrt(-2.0 * math.log1p(-u1))
            ang = 2.0 * math.pi * u2
            z1, z2 = r * math.cos(ang), r * math.sin(ang)
            out[i] = z1
            i += 1
            if i < n:
                out[i] = z2
                i += 1
            else:
                self.spare = z2
        return out


def roll_usny(d: date) -> date:
    """Modified-following roll on US Settlement (USNY) calendar."""
    return US_SETTLEMENT.adjust(ql.Date(d.day, d.month, d.year), ql.ModifiedFollowing).to_date()


def fixing_date_usny(period_start: date) -> date:
    """Two USNY business days prior to ``period_start``."""
    return US_SETTLEMENT.advance(
        ql.Date(period_start.day, period_start.month, period_start.year), -2, ql.Days
    ).to_date()


def forward_index_rate(reset_dt: date) -> float:
    """Simple ACT/360 forward over the 3-month index window from flat 4% simple 3M (0.25Y) curve."""
    q_reset = ql.Date(reset_dt.day, reset_dt.month, reset_dt.year)
    spot = US_SETTLEMENT.advance(q_reset, 2, ql.Days)
    end = US_SETTLEMENT.advance(spot, 3, ql.Months, ql.ModifiedFollowing, False)
    dt = (end.to_date() - spot.to_date()).days / 360.0
    cont_rate = math.log1p(FLAT_FWD_CONT * 0.25) / 0.25
    return math.expm1(cont_rate * dt) / dt


def simulate_average_utilization(obs_dates: list[date]) -> list[float]:
    """Simulate 3 antithetic pairs (6 paths) of OU utilization on the refined weekly grid."""
    obs_times = [(d - AS_OF).days / 365.0 for d in obs_dates]
    times = [0.0]
    for t0, t1 in pairwise(obs_times):
        dt = t1 - t0
        if dt > MAX_MC_TIME_STEP:
            n = math.ceil(dt / MAX_MC_TIME_STEP)
            step = dt / n
            for j in range(1, n):
                times.append(t0 + j * step)
        times.append(t1)
    obs_idx = [min(range(len(times)), key=lambda i: abs(times[i] - t)) for t in obs_times]
    num_steps = len(times) - 1
    seed = derive_seed("RCF-EXPECTED", "base")

    u_paths: list[list[float]] = []
    for stream_id in range(3):
        rng = PhiloxRng(seed, stream_id)
        z: list[float] = []
        for _ in range(num_steps):
            z.extend(rng.fill_std_normals(3))
        for sign in (1.0, -1.0):
            u = INITIAL_UTIL
            u_obs = [u]
            nxt = 1
            for k in range(num_steps):
                dt = times[k + 1] - times[k]
                zu = sign * z[3 * k]
                e = math.exp(-KAPPA * dt)
                sd = SIGMA * math.sqrt((1.0 - e * e) / (2.0 * KAPPA))
                u = min(1.0, max(0.0, THETA + (u - THETA) * e + sd * zu))
                if k + 1 == obs_idx[nxt]:
                    u_obs.append(u)
                    nxt += 1
            u_paths.append(u_obs)
    return [sum(p[k] for p in u_paths) / len(u_paths) for k in range(len(obs_dates))]


def main() -> None:
    """Print all 13 principal rows and 48 quarterly charge rows."""
    q_dates = [date(2024 + (3 * k) // 12, (3 * k) % 12 + 1, 15) for k in range(13)]
    avg_u = simulate_average_utilization(q_dates)
    balances = [u * COMMITMENT for u in avg_u]

    print("-- Principal draw/repayment rows (13) --")
    for k, (l, r) in enumerate(pairwise(q_dates)):
        mid = l + timedelta(days=(r - l).days // 2)
        delta = balances[k + 1] - balances[k]
        print(f"draw {mid.isoformat()}: cash={-delta:.6f} delta={delta:.6f} closing={balances[k + 1]:.6f}")
    mat = q_dates[-1]
    print(f"repay {mat.isoformat()}: cash={balances[-1]:.6f} delta={-balances[-1]:.6f} closing=0.000000")

    print("-- Quarterly ACT/360 charge rows (48) --")
    for k, (l, r) in enumerate(pairwise(q_dates)):
        pay = roll_usny(r)
        reset = fixing_date_usny(l)
        avg_drawn = 0.5 * (balances[k] + balances[k + 1])
        avg_undrawn = COMMITMENT - avg_drawn
        dt360 = (r - l).days / 360.0
        index_rate = FIRST_FIXING if k == 0 else forward_index_rate(reset)
        coupon_rate = index_rate + SPREAD
        interest = avg_drawn * coupon_rate * dt360
        commit = avg_undrawn * 0.0025 * dt360
        usage = avg_drawn * 0.0010 * dt360
        facility = COMMITMENT * 0.0005 * dt360
        print(
            f"{pay.isoformat()} reset={reset.isoformat()} rate={coupon_rate:.14f} "
            f"int={interest:.6f} commit={commit:.6f} usage={usage:.6f} fac={facility:.6f}"
        )


if __name__ == "__main__":
    main()
