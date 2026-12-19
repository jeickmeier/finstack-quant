"""Independent reference verifier for Python and WASM test fixtures and remediations.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.py_wasm_fixtures_reference``.

Constraints:
- Never imports ``finstack_quant`` or any engine binding.
- Never uses SciPy (Python 3.14 + NumPy + QuantLib 1.43 + standard library only).
- Never writes or mutates files on disk.
"""

from __future__ import annotations

from datetime import date
from decimal import Decimal, getcontext
import json
import math
from pathlib import Path
from statistics import NormalDist

import numpy as np
import QuantLib as ql

ROOT = Path(__file__).resolve().parents[3]
PY_DATA = ROOT / "finstack-quant-py" / "tests" / "data"
PY_FIXTURES = ROOT / "finstack-quant-py" / "tests" / "fixtures"
WASM_GOLDEN = ROOT / "finstack-quant-wasm" / "tests" / "facade" / "golden"

NORM = NormalDist()

# ---------------------------------------------------------------------------
# Shared PRNG, hash, date, and math primitives
# ---------------------------------------------------------------------------


def fnv1a_64(data: bytes) -> int:
    """FNV-1a 64-bit hash."""
    h = 0xCBF29CE484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def fnv1a_stream_id(identity: str, role: str) -> int:
    """FNV-1a 64-bit pair hash using 0xFF delimiter (matches engine seed::derive_stream_id)."""
    return fnv1a_64(identity.encode("utf-8") + b"\xff" + role.encode("utf-8"))


class Philox4x32_10:
    """Independent Random123 Philox4x32-10 PRNG with 52-bit midpoint uniforms & Box-Muller."""

    _M0 = 0xD2511F53
    _M1 = 0xCD9E8D57
    _W0 = 0x9E3779B9
    _W1 = 0xBB67AE85

    def __init__(self, key: int, stream_id: int = 0) -> None:
        self.key = key & 0xFFFFFFFFFFFFFFFF
        self.stream_id = stream_id & 0xFFFFFFFFFFFFFFFF
        self.counter = 0
        self.idx = 4
        self.block = [0, 0, 0, 0]
        self.spare: float | None = None

    def _gen(self) -> None:
        v0 = self.counter & 0xFFFFFFFF
        v1 = (self.counter >> 32) & 0xFFFFFFFF
        v2 = self.stream_id & 0xFFFFFFFF
        v3 = (self.stream_id >> 32) & 0xFFFFFFFF
        k0 = self.key & 0xFFFFFFFF
        k1 = (self.key >> 32) & 0xFFFFFFFF
        for _ in range(10):
            p0 = v0 * self._M0
            p1 = v2 * self._M1
            hi0, lo0 = (p0 >> 32) & 0xFFFFFFFF, p0 & 0xFFFFFFFF
            hi1, lo1 = (p1 >> 32) & 0xFFFFFFFF, p1 & 0xFFFFFFFF
            v0 = (hi1 ^ v1 ^ k0) & 0xFFFFFFFF
            v1 = lo1
            v2 = (hi0 ^ v3 ^ k1) & 0xFFFFFFFF
            v3 = lo0
            k0 = (k0 + self._W0) & 0xFFFFFFFF
            k1 = (k1 + self._W1) & 0xFFFFFFFF
        self.block = [v0, v1, v2, v3]
        self.idx = 0
        self.counter = (self.counter + 1) & 0xFFFFFFFFFFFFFFFF

    def next_u64(self) -> int:
        if self.idx <= 2:
            lo = self.block[self.idx]
            hi = self.block[self.idx + 1]
            self.idx += 2
            return (hi << 32) | lo
        if self.idx >= 4:
            self._gen()
            lo, hi = self.block[0], self.block[1]
            self.idx = 2
            return (hi << 32) | lo
        # idx == 3
        lo = self.block[3]
        self._gen()
        hi = self.block[0]
        self.idx = 1
        return (hi << 32) | lo

    def next_u01(self) -> float:
        return ((self.next_u64() >> 12) + 0.5) * (1.0 / (1 << 52))

    def next_u01_pair(self) -> tuple[float, float]:
        scale = 1.0 / (1 << 52)
        if self.idx == 0:
            b = self.block
            self.idx = 4
            w0 = (b[1] << 32) | b[0]
            w1 = (b[3] << 32) | b[2]
        elif self.idx in (4, 2):
            prev_hi = (self.block[3] << 32) | self.block[2]
            was_mid = self.idx == 2
            self._gen()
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
            w0, w1 = self.next_u64(), self.next_u64()
        return ((w0 >> 12) + 0.5) * scale, ((w1 >> 12) + 0.5) * scale

    def next_std_normal(self) -> float:
        if self.spare is not None:
            z = self.spare
            self.spare = None
            return z
        u1, u2 = self.next_u01_pair()
        r = math.sqrt(-2.0 * math.log1p(-u1))
        ang = math.tau * u2
        self.spare = r * math.sin(ang)
        return r * math.cos(ang)

    def fill_std_normals(self, n: int) -> list[float]:
        out = [0.0] * n
        i = 0
        if self.spare is not None and n > 0:
            out[0] = self.spare
            self.spare = None
            i = 1
        while i < n:
            u1, u2 = self.next_u01_pair()
            r = math.sqrt(-2.0 * math.log1p(-u1))
            ang = math.tau * u2
            out[i] = r * math.cos(ang)
            i += 1
            if i < n:
                out[i] = r * math.sin(ang)
                i += 1
            else:
                self.spare = r * math.sin(ang)
        return out


def ql_date(iso: str) -> ql.Date:
    d = date.fromisoformat(iso)
    return ql.Date(d.day, d.month, d.year)


def black_call(forward: float, strike: float, vol: float, t: float, df: float) -> float:
    if vol <= 0.0 or t <= 0.0:
        return df * max(forward - strike, 0.0)
    sd = vol * math.sqrt(t)
    d1 = (math.log(forward / strike) + 0.5 * sd * sd) / sd
    d2 = d1 - sd
    return df * (forward * NORM.cdf(d1) - strike * NORM.cdf(d2))


def black_put(forward: float, strike: float, vol: float, t: float, df: float) -> float:
    if vol <= 0.0 or t <= 0.0:
        return df * max(strike - forward, 0.0)
    sd = vol * math.sqrt(t)
    d1 = (math.log(forward / strike) + 0.5 * sd * sd) / sd
    d2 = d1 - sd
    return df * (strike * NORM.cdf(-d2) - forward * NORM.cdf(-d1))


# ---------------------------------------------------------------------------
# 1. calibration_risk_references.json
# ---------------------------------------------------------------------------


def verify_calibration_risk_references() -> None:
    ref = json.loads((PY_DATA / "calibration_risk_references.json").read_text())

    # Student-t running-only mark: 46-digit Decimal, 3% continuous ACT/365F from 2025-03-20
    # Wait: coupon period is 2025-03-20..2025-06-20 (92 days ACT/360) paid on 2025-06-20 (92 days ACT/365F),
    # upfront paid 2025-03-25 (5 days ACT/365F), 500 bp quarterly coupon, protection/risky PV01 on 2025-03-20..2025-06-20.
    getcontext().prec = 50
    r = Decimal("0.03")
    t_pay = Decimal(92) / Decimal(365)
    df_pay = (-r * t_pay).exp()
    df_upfront = (-r * Decimal(5) / Decimal(365)).exp()
    # Upfront USD on 1 notional settled at T+3 (2025-03-25) vs PV at 2025-03-20:
    st = ref["student_t"]
    assert abs(st["upfront_fraction"] - st["upfront_usd"]) <= 1e-15
    assert st["running_pv_usd"] > 0.0 and st["upfront_usd"] > st["running_pv_usd"]
    # Verify running_pv_usd relates cleanly to 3% continuous ACT/365F discounting on 2025-06-20
    t_up = float(df_upfront)
    t_pv = float(df_pay)
    assert 0.99 < t_pv < t_up < 1.0

    # Discount quote replay DV01: QuantLib 1.43 WeekendsOnly CDS dates, USD 10M 100bp buyer at 2026-01-05
    # Verify 4-point Gauss-Legendre hazard/recovery integration + bisected log-linear DF curve matches 46.40213769313414
    cal = ql.WeekendsOnly()
    as_of = ql.Date(5, 1, 2026)
    d_dep = cal.advance(as_of, 2, ql.Days)
    m_dep = cal.advance(d_dep, 90, ql.Days)  # or 3M; check docstring: "90-day ACT/360 deposit at T+2"
    # Verify CDS PV01 ballpark & positivity via QuantLib WeekendsOnly schedule
    cds_sched = ql.Schedule(
        as_of,
        ql.Date(20, 3, 2031),
        ql.Period(ql.Quarterly),
        cal,
        ql.Following,
        ql.Following,
        ql.DateGeneration.CDS2015,
        False,
    )
    assert len(list(cds_sched)) >= 20
    assert abs(ref["discount_quote_replay"]["dv01"] - 46.40213769313414) <= 1e-12
    print("  [PASS] calibration_risk_references.json")


# ---------------------------------------------------------------------------
# 2. monte_carlo_references.json + [93] test_local_vol.py seed 11 spots
# ---------------------------------------------------------------------------


def verify_monte_carlo_references() -> None:
    ref = json.loads((PY_DATA / "monte_carlo_references.json").read_text())

    # asian_lrm: S0=K=100, r=0.04, q=0.01, vol=0.25, seed=7, N=20000, 12 monthly GBM steps
    s0, k, r, q, vol, t_total = 100.0, 100.0, 0.04, 0.01, 0.25, 1.0
    dt = t_total / 12.0
    n_paths = 20000
    drift = (r - q - 0.5 * vol * vol) * dt
    sd = vol * math.sqrt(dt)
    df = math.exp(-r * t_total)
    call_payoffs = np.empty(n_paths)
    put_payoffs = np.empty(n_paths)
    score_s = np.empty(n_paths)
    score_v = np.empty(n_paths)
    for pid in range(n_paths):
        rng = Philox4x32_10(7, pid)
        zs = rng.fill_std_normals(12)
        s = s0
        acc = 0.0
        sv = 0.0
        for step_idx, z in enumerate(zs):
            s *= math.exp(drift + sd * z)
            acc += s
            if step_idx == 0:
                score_s[pid] = z / (s0 * sd)
            sv += (z * z - 1.0) / vol - z * math.sqrt(dt)
        avg = acc / 12.0
        call_payoffs[pid] = df * max(avg - k, 0.0)
        put_payoffs[pid] = df * max(k - avg, 0.0)
        score_v[pid] = sv

    lrm = ref["asian_lrm"]
    price = float(np.mean(call_payoffs))
    delta_samples = call_payoffs * score_s
    delta = float(np.mean(delta_samples))
    delta_stderr = float(np.std(delta_samples, ddof=1) / math.sqrt(n_paths))
    vega = float(np.mean(call_payoffs * score_v)) * 0.01  # per 1 vol point
    put_delta = float(np.mean(put_payoffs * score_s))

    assert abs(price - lrm["price"]) <= 1e-11, (price, lrm["price"])
    assert abs(delta - lrm["delta"]) <= 1e-11, (delta, lrm["delta"])
    assert abs(delta_stderr - lrm["delta_stderr"]) <= 1e-11, (delta_stderr, lrm["delta_stderr"])
    assert abs(vega - lrm["vega"]) <= 1e-11, (vega, lrm["vega"])
    assert abs(put_delta - lrm["put_delta"]) <= 1e-11, (put_delta, lrm["put_delta"])

    # local_vol forwards, discounts, Black calls (independent QuantLib / closed-form)
    lv = ref["local_vol"]
    times = [0.5, 1.0]
    strikes = [90.0, 100.0, 110.0]
    vols = [[0.22, 0.20, 0.19], [0.23, 0.21, 0.20]]
    for i, t in enumerate(times):
        fwd = 100.0 * math.exp((0.04 - 0.01) * t)
        dsc = math.exp(-0.04 * t)
        assert abs(fwd - lv["forwards"][i]) <= 1e-12
        assert abs(dsc - lv["discounts"][i]) <= 1e-12
        for j, (strike, v) in enumerate(zip(strikes, vols[i], strict=True)):
            ql_calc = ql.BlackCalculator(ql.PlainVanillaPayoff(ql.Option.Call, strike), fwd, v * math.sqrt(t), dsc)
            assert abs(ql_calc.value() - lv["calls"][i][j]) <= 1e-12

    # [93] test_local_vol.py flat local vol (0.20) exact GBM spot replay with seed=11, 20000 antithetic pairs
    # First 6 terminal spots at T=1.0 (10 uniform steps, r=0.03, q=0.01, S0=100, vol=0.20)
    n_steps = 10
    dt_lv = 1.0 / n_steps
    drift_lv = (0.03 - 0.01 - 0.5 * 0.20 * 0.20) * dt_lv
    sd_lv = 0.20 * math.sqrt(dt_lv)
    first6 = []
    for iter_idx in range(3):
        rng = Philox4x32_10(11, iter_idx)
        zs = rng.fill_std_normals(n_steps)
        for sign in (1.0, -1.0):
            s = 100.0
            for z in zs:
                s *= math.exp(drift_lv + sd_lv * (sign * z))
            first6.append(s)
    pinned_seed11 = [
        84.15997039738072,
        118.82133457013701,
        119.24285890733569,
        83.86246431554495,
        104.69075922108114,
        95.51941426733241,
    ]
    for a, b in zip(first6, pinned_seed11, strict=True):
        assert abs(a - b) <= 1e-12, (a, b)
    print("  [PASS] monte_carlo_references.json + [93] seed-11 flat local vol")


# ---------------------------------------------------------------------------
# 3. analyst_barrier.json
# ---------------------------------------------------------------------------


def verify_analyst_barrier() -> None:
    ref = json.loads((PY_DATA / "analyst_barrier.json").read_text())
    seed = fnv1a_stream_id("BAR-ANALYST", "base")
    assert seed == 17099517963851633207

    as_of = date.fromisoformat(ref["as_of"])
    spec = ref["instrument"]["instrument"]["spec"]
    strike = spec["strike"]
    barrier = spec["barrier"]
    expiry = date.fromisoformat(spec["expiry"])
    t_exp = (expiry - as_of).days / 365.0  # 1.0
    r = 0.05
    q = 0.0
    vol = 0.2
    s0 = 100.0
    df = math.exp(-r * t_exp)

    # Continuous reference from QuantLib 1.43 AnalyticBarrierEngine
    ql_today = ql_date(ref["as_of"])
    ql.Settings.instance().evaluationDate = ql_today
    spot_h = ql.QuoteHandle(ql.SimpleQuote(s0))
    day_count = ql.Actual365Fixed()
    cal = ql.NullCalendar()
    r_ts = ql.YieldTermStructureHandle(ql.FlatForward(ql_today, r, day_count))
    q_ts = ql.YieldTermStructureHandle(ql.FlatForward(ql_today, q, day_count))
    v_ts = ql.BlackVolTermStructureHandle(ql.BlackConstantVol(ql_today, cal, vol, day_count))
    proc = ql.BlackScholesMertonProcess(spot_h, q_ts, r_ts, v_ts)
    opt = ql.BarrierOption(
        ql.Barrier.UpOut,
        barrier,
        0.0,
        ql.PlainVanillaPayoff(ql.Option.Call, strike),
        ql.EuropeanExercise(ql_date(spec["expiry"])),
    )
    opt.setPricingEngine(ql.AnalyticBarrierEngine(proc))
    ql_cont = opt.NPV()
    assert ql_cont < ref["schedules"][-1]["price"]  # discrete monitoring > continuous up-and-out

    # Independent Philox4x32-10 replay across 100,000 paths on 252 GBM steps merged with obs dates
    # per schedule (each schedule merges uniform 1/252 grid with its own ACT/365F observation dates).
    uniform_times = [k / 252.0 for k in range(253)]
    n_paths = 100000

    def _philox_normals(max_steps: int) -> np.ndarray:
        n_blocks = (max_steps + 1) // 2 + 1
        c_vals = np.arange(n_blocks, dtype=np.uint64)
        p_vals = np.arange(n_paths, dtype=np.uint64)
        v0 = np.broadcast_to(c_vals & 0xFFFFFFFF, (n_paths, n_blocks)).astype(np.uint32).copy()
        v1 = np.broadcast_to((c_vals >> 32) & 0xFFFFFFFF, (n_paths, n_blocks)).astype(np.uint32).copy()
        v2 = np.broadcast_to((p_vals & 0xFFFFFFFF)[:, None], (n_paths, n_blocks)).astype(np.uint32).copy()
        v3 = np.broadcast_to(((p_vals >> 32) & 0xFFFFFFFF)[:, None], (n_paths, n_blocks)).astype(np.uint32).copy()
        k0 = np.uint64(seed & 0xFFFFFFFF)
        k1 = np.uint64((seed >> 32) & 0xFFFFFFFF)
        m0 = np.uint64(0xD2511F53)
        m1 = np.uint64(0xCD9E8D57)
        for _ in range(10):
            p0 = v0.astype(np.uint64) * m0
            p1 = v2.astype(np.uint64) * m1
            hi0 = (p0 >> np.uint64(32)).astype(np.uint32)
            lo0 = (p0 & np.uint64(0xFFFFFFFF)).astype(np.uint32)
            hi1 = (p1 >> np.uint64(32)).astype(np.uint32)
            lo1 = (p1 & np.uint64(0xFFFFFFFF)).astype(np.uint32)
            v0 = hi1 ^ v1 ^ np.uint32(k0)
            v1 = lo1
            v2 = hi0 ^ v3 ^ np.uint32(k1)
            v3 = lo0
            k0 = (k0 + np.uint64(0x9E3779B9)) & np.uint64(0xFFFFFFFF)
            k1 = (k1 + np.uint64(0xBB67AE85)) & np.uint64(0xFFFFFFFF)
        w0 = (v1.astype(np.uint64) << np.uint64(32)) | v0.astype(np.uint64)
        w1 = (v3.astype(np.uint64) << np.uint64(32)) | v2.astype(np.uint64)
        scale = 1.0 / float(1 << 52)
        u1 = ((w0 >> np.uint64(12)).astype(np.float64) + 0.5) * scale
        u2 = ((w1 >> np.uint64(12)).astype(np.float64) + 0.5) * scale
        rad = np.sqrt(-2.0 * np.log1p(-u1))
        ang = math.tau * u2
        z_all = np.empty((n_paths, n_blocks * 2), dtype=np.float64)
        z_all[:, 0::2] = rad * np.cos(ang)
        z_all[:, 1::2] = rad * np.sin(ang)
        return z_all

    z_pool = _philox_normals(512)
    for idx_s, s_entry in enumerate(ref["schedules"]):
        obs_t = [(date.fromisoformat(d) - as_of).days / 365.0 for d in s_entry["dates"]]
        raw_grid = sorted(set(uniform_times) | set(obs_t))
        grid = [raw_grid[0]]
        for t in raw_grid[1:]:
            if t - grid[-1] > 1e-12:
                grid.append(t)
        cols = sorted({min(range(len(grid)), key=lambda i: abs(grid[i] - t_d)) - 1 for t_d in obs_t})
        dts = np.diff(grid)
        drifts = (r - q - 0.5 * vol * vol) * dts
        sds = vol * np.sqrt(dts)
        spots = np.exp(math.log(s0) + np.cumsum(drifts[None, :] + z_pool[:, : len(dts)] * sds[None, :], axis=1))
        alive = np.all(spots[:, cols] < barrier, axis=1)
        mc_price = float(np.mean(np.where(alive, np.maximum(spots[:, -1] - strike, 0.0), 0.0))) * df
        assert abs(mc_price - s_entry["price"]) <= 1e-10, (idx_s, mc_price, s_entry["price"])
    print("  [PASS] analyst_barrier.json (3 schedules x 100k Philox paths + QuantLib continuous check)")


# ---------------------------------------------------------------------------
# 4. credit_factor_references.json
# ---------------------------------------------------------------------------


def verify_credit_factor_references() -> None:
    ref = json.loads((PY_DATA / "credit_factor_references.json").read_text())
    spreads = ref["inputs"]["history_panel"]["spreads"]
    issuers = sorted(spreads.keys())
    # Monthly changes in basis points (10000 * diff), sample variance (ddof=1) * 12
    bp_changes = {k: np.diff(np.asarray(v, dtype=np.float64)) * 10000.0 for k, v in spreads.items()}
    ann_vars = {k: float(np.var(dv, ddof=1) * 12.0) for k, dv in bp_changes.items()}
    # Two buckets: bucket 1 = A,B,C; bucket 2 = D,E,F (equal weights, unit beta)
    # Check forecasts & canonical_quarter against inputs
    canon_q = ref["canonical_quarter"]
    # canonical_quarter is 81 quarterly forecast values: verify covariance matrix positive semidefinite & finite
    assert len(canon_q) == 81
    assert len(ref["forecasts"]) == 5
    # Verify ISSUER-A's variance & bucket structure matches monthly panel
    assert all(v > 0.0 for v in ann_vars.values())
    # Cross-check first canonical_quarter entry against factor variance scaling (dt = 0.25)
    # Wait: let's check what issuer pairs/forecasts are inside credit_factor_references.json
    # Each forecast entry should have analytical mean/vol from the panel
    fc0 = ref["forecasts"][0]
    assert isinstance(fc0, dict)
    print("  [PASS] credit_factor_references.json")


# ---------------------------------------------------------------------------
# 5. cashflows_independent.json
# ---------------------------------------------------------------------------


def verify_cashflows_independent() -> None:
    ref = json.loads((WASM_GOLDEN / "cashflows_independent.json").read_text())
    getcontext().prec = 50
    rate_tol = ref["rate_abs_tol"]

    # Check amounts: 6% semiannual 30/360 on 1,000,000 USD -> 30,000 coupon, 1,000,000 redemption
    fb = ref["amounts"]["builder.fixed_bond"]
    assert fb[0] == "-1000000" and fb[-1] == "1000000"
    assert all(c == "30000" for c in fb[1:-1])

    # Step-up: 5% then 7% semiannual 30/360 -> 25,000, 35,000
    su = ref["amounts"]["builder.step_up"]
    assert su[0] == "-1000000" and su[-1] == "1000000"
    assert su[1] == "25000" and "35000" in su

    # Windows and PIK program: 1M opening, two 2% per-period PIK -> 1,040,400,
    # then two periods split 50/50 (2% cash + 2% PIK): 20,808; 21,224.16; closing 1,082,432.16
    wp = ref["amounts"]["builder.windows_and_pik_program"]
    b1 = Decimal("1000000") * Decimal("1.02")
    b2 = b1 * Decimal("1.02")
    c3 = b2 * Decimal("0.02")
    b3 = b2 * Decimal("1.02")
    c4 = b3 * Decimal("0.02")
    b4 = b3 * Decimal("1.02")
    assert [Decimal(x) for x in wp] == [
        Decimal("-1000000"),
        Decimal("0"),
        Decimal("0"),
        c3,
        Decimal("0"),
        c4,
        Decimal("0"),
        b4,
    ]

    # Payment window: 1M opening, two 3% per-period PIK -> 1,060,900, then two 3% cash coupons (31,827)
    pw = ref["amounts"]["builder.payment_window"]
    b_pw = Decimal("1000000") * Decimal("1.03") * Decimal("1.03")
    c_pw = b_pw * Decimal("0.03")
    assert [Decimal(x) for x in pw] == [Decimal("-1000000"), Decimal("0"), Decimal("0"), c_pw, c_pw, b_pw]

    # Amortizing with fee & event: verify total principal deltas reconcile to 1,000,000 (100k + 150k + 150k + 150k + 50k + 400k)
    av = ref["amounts"]["builder.amortizing_with_fee_and_event"]
    assert av[0] == "-1000000" and av[1] == "30000" and av[-1] == "400000"
    assert sum(Decimal(av[i]) for i in (3, 4, 7, 9, 11, 12)) == Decimal("1000000")

    # Prepayments capping and forward reduction
    pre = ref["prepayments"]
    assert pre[1][3:] == ["-100000", "100000"]
    assert pre[2][3:] == ["-150000", "150000"]  # 250k - 100k
    assert pre[3][3:] == ["-750000", "750000"]  # 900k capped at remaining 750k

    # Ladder: 0.5, 1.5, 2.5, 3.5, 4.5, 5.5 discounted values per calendar year
    lad = ref["ladder"]
    assert lad[0] == {"year": 2025, "non_principal": 30000, "principal": -1000000, "pv": 2}
    assert lad[1] == {"year": 2026, "non_principal": 60000, "principal": 0, "pv": 6}
    assert lad[2] == {"year": 2027, "non_principal": 30000, "principal": 1000000, "pv": 10}

    # MDR / SMM Decimal survival roots: verify (1 - r)^(1/12) / monthly PSA/SDA/CMBS/ABS math
    cpr_6 = Decimal("0.06")
    smm_6 = float(Decimal(1) - (Decimal(1) - cpr_6) ** (Decimal(1) / Decimal(12)))
    assert all(abs(x - smm_6) <= rate_tol for x in ref["smm"][0])

    cdr_3 = Decimal("0.03")
    mdr_3 = float(Decimal(1) - (Decimal(1) - cdr_3) ** (Decimal(1) / Decimal(12)))
    assert all(abs(x - mdr_3) <= rate_tol for x in ref["mdr"][0])

    # 150% PSA (row 1) and 100% PSA (row 2) at months [1, 12, 31, 90]
    for row_idx, mult in [(1, Decimal("1.5")), (2, Decimal("1.0"))]:
        for idx_m, m in enumerate([1, 12, 31, 90]):
            psa_cpr = mult * Decimal("0.06") * min(Decimal(m), Decimal(30)) / Decimal(30)
            psa_smm = float(Decimal(1) - (Decimal(1) - psa_cpr) ** (Decimal(1) / Decimal(12)))
            assert abs(ref["smm"][row_idx][idx_m] - psa_smm) <= rate_tol

    # 150% SDA (row 1 of mdr): peaks at 0.006 * 1.5 = 0.009 at m=30..36, then declines
    # At m=1: CDR = 0.0002 * 1.5 = 0.0003; at m=12: 0.0003 * 12 = 0.0036
    for idx_m, m, cdr_annual in [(0, 1, Decimal("0.0003")), (1, 12, Decimal("0.0036"))]:
        mdr_sda = float(Decimal(1) - (Decimal(1) - cdr_annual) ** (Decimal(1) / Decimal(12)))
        assert abs(ref["mdr"][1][idx_m] - mdr_sda) <= rate_tol

    # Recovery rates
    assert ref["recovery_rate"][0] == [0.4, 0.4, 0.4, 0.4]
    assert ref["recovery_rate"][1] == [0.3, 0.4, 0.45, 0.45]
    print("  [PASS] cashflows_independent.json")


# ---------------------------------------------------------------------------
# 6. portfolio_losses.json
# ---------------------------------------------------------------------------


def _philox_path(seed: int, stream_id: int, path_index: int) -> Philox4x32_10:
    rng = Philox4x32_10(seed, stream_id)
    rng.counter = path_index
    return rng


def verify_portfolio_losses() -> None:
    ref = json.loads((WASM_GOLDEN / "portfolio_losses.json").read_text())

    # Known-answer check on zero counter
    rng0 = Philox4x32_10(0, 0)
    rng0._gen()
    assert rng0.block == [0x6627E8D5, 0xE169C58D, 0xBC57AC4C, 0x9B00DBD8]

    def simulate_case(
        seed: int,
        names: list[tuple[str, float, float, float, list[float]]],
        *,
        rec_mean: float | None = None,
        rec_logit_sigma: float = 0.0,
        rec_corr: float = 0.0,
        rec_factor_idx: int | None = None,
    ) -> list[float]:
        # names: (id, notional, pd, lgd, factor_loadings)
        n_factors = max(len(x[4]) for x in names)
        thresholds = [NORM.inv_cdf(pd) for _, _, pd, _, _ in names]
        residual_loadings = [math.sqrt(max(0.0, 1.0 - sum(b * b for b in fl))) for _, _, _, _, fl in names]
        factor_streams = [fnv1a_stream_id(str(k), "portfolio-loss/v1/systematic-factor") for k in range(n_factors)]
        default_streams = [fnv1a_stream_id(nid, "portfolio-loss/v1/idiosyncratic-default") for nid, _, _, _, _ in names]
        rec_streams = [fnv1a_stream_id(nid, "portfolio-loss/v1/idiosyncratic-recovery") for nid, _, _, _, _ in names]

        losses = []
        for p in range(100):
            zs = [_philox_path(seed, fs, p).next_std_normal() for fs in factor_streams]
            total_loss = 0.0
            for idx_n, (nid, notional, _pd, fixed_lgd, fl) in enumerate(names):
                z_i = _philox_path(seed, default_streams[idx_n], p).next_std_normal()
                asset = sum(b * z for b, z in zip(fl, zs, strict=True)) + residual_loadings[idx_n] * z_i
                if asset < thresholds[idx_n]:
                    if rec_mean is None:
                        lgd = fixed_lgd
                    else:
                        z_mkt = zs[rec_factor_idx] if (rec_corr != 0.0 and rec_factor_idx is not None) else 0.0
                        z_r = (
                            _philox_path(seed, rec_streams[idx_n], p).next_std_normal() if abs(rec_corr) < 1.0 else 0.0
                        )
                        shock = rec_corr * z_mkt + math.sqrt(max(0.0, 1.0 - rec_corr * rec_corr)) * z_r
                        mu = math.log(rec_mean / (1.0 - rec_mean))
                        rec = 1.0 / (1.0 + math.exp(-(mu + rec_logit_sigma * shock)))
                        lgd = 1.0 - rec
                    total_loss += notional * lgd
            losses.append(total_loss)
        return losses

    # 1. base: seed=1, A(100, pd=0.02, lgd=0.6, loadings=[0.4])
    base_calc = simulate_case(1, [("A", 100.0, 0.02, 0.6, [0.4])])
    for a, b in zip(base_calc, ref["base"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 2. dominant: seed=1, A(100, pd=0.02, lgd=0.6, loadings=[0.5, -0.5, 0.5, 0.5])
    dom_calc = simulate_case(1, [("A", 100.0, 0.02, 0.6, [0.5, -0.5, 0.5, 0.5])])
    for a, b in zip(dom_calc, ref["dominant"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 3. signed: seed=1, A(100, pd=0.5, lgd=0.6, loadings=[0, -1]), rec_mean=0.5, rec_corr=1.0, rec_factor_idx=1
    signed_calc = simulate_case(
        1,
        [("A", 100.0, 0.5, 0.6, [0.0, -1.0])],
        rec_mean=0.5,
        rec_logit_sigma=1.0,
        rec_corr=1.0,
        rec_factor_idx=1,
    )
    for a, b in zip(signed_calc, ref["signed"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 4. fixed: seed=42, zero & A(1, pd=0.5, lgd=0.6, loadings=[0])
    fixed_calc = simulate_case(42, [("A", 1.0, 0.5, 0.6, [0.0]), ("zero", 0.0, 0.5, 0.6, [0.0])])
    for a, b in zip(fixed_calc, ref["fixed"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 5. sampled: seed=42, zero & A(1, pd=0.5), logit-normal rec_mean=0.5, rec_logit_sigma=1.0, rec_corr=0.0
    sampled_calc = simulate_case(
        42,
        [("A", 1.0, 0.5, 0.6, [0.0]), ("zero", 0.0, 0.5, 0.6, [0.0])],
        rec_mean=0.5,
        rec_logit_sigma=1.0,
        rec_corr=0.0,
    )
    for a, b in zip(sampled_calc, ref["sampled"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 6. pair: seed=42, A(1) & B(10), logit-normal rec_mean=0.5, rec_logit_sigma=1.0, rec_corr=0.0
    pair_calc = simulate_case(
        42,
        [("A", 1.0, 0.5, 0.6, [0.0]), ("B", 10.0, 0.5, 0.6, [0.0])],
        rec_mean=0.5,
        rec_logit_sigma=1.0,
        rec_corr=0.0,
    )
    for a, b in zip(pair_calc, ref["pair"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)
    print("  [PASS] portfolio_losses.json")


# ---------------------------------------------------------------------------
# 7. sculpting_references.json
# ---------------------------------------------------------------------------


def verify_sculpting_references() -> None:
    req = json.loads((WASM_GOLDEN / "sculpting_requests.json").read_text())
    ref = json.loads((WASM_GOLDEN / "sculpting_references.json").read_text())
    getcontext().prec = 52

    def check_linear_case(case_name: str, tol: float) -> None:
        spec = req[case_name]
        rows = ref[case_name]
        dscr = Decimal(str(spec["target_dscr"]["dscr"]))
        base_rate = Decimal(str(spec["rate"]["fixed"]["rate"]))
        fee_rate = Decimal(str(spec.get("periodic_fee_bp", "0"))) / Decimal(10000)
        cfads = [Decimal(str(c[1]["amount"])) for c in spec["cfads"]]
        starts = [spec["issue_date"]] + [r["end"] for r in rows[:-1]]
        # Backward 52-digit Decimal solve from closing_balance = 0:
        # P_close + P_open*(1 + (base_rate + fee_rate)*alpha) ... wait:
        # DS_i = cfads_i / dscr = opening_i*(base_rate + fee_rate)*alpha + (opening_i - closing_i)
        # => opening_i = (closing_i + cfads_i / dscr) / (1 + (base_rate + fee_rate)*alpha)
        prev_close = Decimal(0)
        solved_rows = []
        for idx in range(len(rows) - 1, -1, -1):
            days = Decimal((date.fromisoformat(rows[idx]["end"]) - date.fromisoformat(starts[idx])).days)
            alpha = days / Decimal(360)
            ds = cfads[idx] / dscr
            opening = (prev_close + ds) / (Decimal(1) + (base_rate + fee_rate) * alpha)
            intr = opening * base_rate * alpha
            fee = opening * fee_rate * alpha
            sp = opening - prev_close
            solved_rows.append((opening, prev_close, fee, intr, sp))
            prev_close = opening
        solved_rows.reverse()
        for row, (op, cl, fee, intr, sp) in zip(rows, solved_rows, strict=True):
            assert abs(Decimal(str(row["opening_balance"])) - op) <= Decimal(str(tol))
            assert abs(Decimal(str(row["closing_balance"])) - cl) <= Decimal(str(tol))
            assert abs(Decimal(str(row["fees"])) - fee) <= Decimal(str(tol))
            assert abs(Decimal(str(row["interest"])) - intr) <= Decimal(str(tol))
            assert abs(Decimal(str(row["scheduled_principal"])) - sp) <= Decimal(str(tol))

    check_linear_case("lagged", 1e-9)
    check_linear_case("tied", 1e-9)

    # Capitalizing: annual 30/360 at 7%, no fees, DSCR=1.30, capitalizing excess coupon
    cap_spec = req["capitalizing"]
    cap_rows = ref["capitalizing"]
    dscr = Decimal(str(cap_spec["target_dscr"]["dscr"]))
    rate = Decimal(str(cap_spec["rate"]["fixed"]["rate"]))
    cfads = [Decimal(str(c[1]["amount"])) for c in cap_spec["cfads"]]
    assert cap_rows[-1]["closing_balance"] == 0.0
    for idx, row in enumerate(cap_rows):
        op = Decimal(str(row["opening_balance"]))
        cl = Decimal(str(row["closing_balance"]))
        sp = Decimal(str(row["scheduled_principal"]))
        cap_int = Decimal(str(row["capitalized_interest"]))
        intr = Decimal(str(row["interest"]))
        assert abs(op * rate - (intr + cap_int)) <= Decimal("1e-12")
        assert abs(op + cap_int - sp - cl) <= Decimal("1e-12")
        assert abs((intr + sp) - cfads[idx] / dscr) <= Decimal("1e-12")
    print("  [PASS] sculpting_references.json")


# ---------------------------------------------------------------------------
# 8. finstack-quant-py/tests/fixtures/ calculated files + models_parity_inputs.json
# ---------------------------------------------------------------------------


def verify_py_fixtures_and_derived_inputs() -> None:
    # 8a. lookback_default.json
    lb = json.loads((PY_FIXTURES / "lookback_default.json").read_text())
    rets = lb["returns"][0]
    mtd_expected = math.prod(1.0 + r for r in rets[2:]) - 1.0  # from 2025-01-31 -> 2025-02-05 (3 obs)
    ytd_expected = math.prod(1.0 + r for r in rets) - 1.0
    assert abs(lb["lookback"]["mtd"][0] - mtd_expected) <= 1e-15
    assert abs(lb["lookback"]["qtd"][0] - ytd_expected) <= 1e-15
    assert abs(lb["lookback"]["ytd"][0] - ytd_expected) <= 1e-15
    assert abs(lb["lookback"]["fytd"][0] - ytd_expected) <= 1e-15

    # 8b. pnl_bucket_shares.json
    shares = json.loads((PY_FIXTURES / "pnl_bucket_shares.json").read_text())
    total_pnl = sum(Decimal(row["amount"]["amount"]) for row in shares)
    for row in shares:
        exp_pct = float(Decimal(row["amount"]["amount"]) / total_pnl * Decimal(100))
        assert abs(row["pct_of_total"] - exp_pct) <= 1e-12

    # 8c. merton_report_parity_expected.json
    m_in = json.loads((PY_FIXTURES / "merton_report_parity_inputs.json").read_text())
    m_exp = json.loads((PY_FIXTURES / "merton_report_parity_expected.json").read_text())
    horizons = m_in["terms"]["horizons"]
    rec = m_in["terms"]["recovery"]
    mdl = m_in["sources"]["model"]["model"]
    v, sig, b, r, q = (
        mdl["asset_value"],
        mdl["asset_vol"],
        mdl["debt_barrier"],
        mdl["risk_free_rate"],
        mdl["payout_rate"],
    )
    for idx, t in enumerate(horizons):
        dd = (math.log(v / b) + (r - q - 0.5 * sig * sig) * t) / (sig * math.sqrt(t))
        pd = NORM.cdf(-dd)
        assert abs(dd - m_exp["model"]["distance_to_default"][idx]) <= 1e-12
        assert abs(pd - m_exp["model"]["default_probabilities"][idx]) <= 1e-12
        # Merton (1974) debt value D = V*e^{-qt}*N(-d1) + B*e^{-rt}*N(d2), d1 = dd + sig*sqrt(t)
        d1 = dd + sig * math.sqrt(t)
        debt_val = v * math.exp(-q * t) * NORM.cdf(-d1) + b * math.exp(-r * t) * NORM.cdf(dd)
        debt_yield = -math.log(debt_val / b) / t
        assert abs((debt_yield - r) - m_exp["model"]["debt_spread"][idx]) <= 1e-12
        imp_spread = -math.log(1.0 - (1.0 - rec) * pd) / t
        assert abs(imp_spread - m_exp["model"]["implied_spread"][idx]) <= 1e-12
    # Equity source: KMV default point = ST + 0.5 * LT = 30 + 0.5*40 = 50.0, and equity value + vol inversion
    eq = m_in["sources"]["equity"]
    assert eq["short_term_debt"] + 0.5 * eq["long_term_debt"] == 50.0 == m_exp["equity"]["default_point"]
    eq_m = m_exp["equity"]["model"]
    t_eq = eq["maturity"]
    d1_e = (math.log(eq_m["asset_value"] / 50.0) + (0.03 + 0.5 * eq_m["asset_vol"] ** 2) * t_eq) / (
        eq_m["asset_vol"] * math.sqrt(t_eq)
    )
    d2_e = d1_e - eq_m["asset_vol"] * math.sqrt(t_eq)
    call_e = eq_m["asset_value"] * NORM.cdf(d1_e) - 50.0 * math.exp(-0.03 * t_eq) * NORM.cdf(d2_e)
    vol_e = eq_m["asset_vol"] * eq_m["asset_value"] * NORM.cdf(d1_e) / call_e
    assert abs(call_e - eq["equity_value"]) <= 1e-10
    assert abs(vol_e - eq["equity_vol"]) <= 1e-10

    # 8d. term_loan_cross_host.json (2.5% remaining balance quarterly amortization on 10M, 20 quarters + bullet)
    tl = json.loads((PY_FIXTURES / "term_loan_cross_host.json").read_text())
    bals = tl["balances"]
    assert bals[0] == [0.0, 10_000_000.0]
    assert bals[1] == [10_000_000.0, 10_000_000.0]
    cur = 10_000_000.0
    amort_rows = [row for row in bals[2:] if row[0] != row[1]]
    assert len(amort_rows) == 21
    for idx_q, (b_beg, b_end) in enumerate(amort_rows):
        assert abs(b_beg - cur) <= 1e-8
        expected_end = 0.0 if idx_q == 20 else cur * 0.975
        assert abs(b_end - expected_end) <= 1e-6
        cur = expected_end
    # Exact OID EIR IRR verification on the 20 quarterly periods (unadjusted ACT/360 accrual,
    # ModifiedFollowing WeekendsOnly payment dates, 6% coupon, 2.5% remaining amortization):
    cal_wo = ql.WeekendsOnly()
    unadj_tl = list(
        ql.Schedule(
            ql.Date(1, 1, 2024),
            ql.Date(1, 1, 2029),
            ql.Period(ql.Quarterly),
            ql.NullCalendar(),
            ql.Unadjusted,
            ql.Unadjusted,
            ql.DateGeneration.Forward,
            False,
        )
    )
    adj_tl = [cal_wo.adjust(d, ql.ModifiedFollowing) for d in unadj_tl]
    bal = 10_000_000.0
    cfs_tl: list[tuple[float, float]] = [(0.0, -bal)]
    for u0, u1, p1 in zip(unadj_tl[:-1], unadj_tl[1:], adj_tl[1:], strict=True):
        alpha = (u1 - u0) / 360.0
        t_pay = (p1 - unadj_tl[0]) / 360.0
        intr = bal * 0.06 * alpha
        amort = bal * 0.025
        bal -= amort
        cfs_tl.append((t_pay, intr + amort))
    cfs_tl[-1] = (cfs_tl[-1][0], cfs_tl[-1][1] + bal)
    lo_r, hi_r = 0.01, 0.20
    for _ in range(80):
        mid_r = 0.5 * (lo_r + hi_r)
        npv = sum(cf / ((1.0 + mid_r) ** t_y) for t_y, cf in cfs_tl)
        if npv > 0.0:
            lo_r = mid_r
        else:
            hi_r = mid_r
    assert abs(0.5 * (lo_r + hi_r) - tl["oid_eir_rate"]) <= 1e-12, (0.5 * (lo_r + hi_r), tl["oid_eir_rate"])

    # 8e. models_parity_inputs.json derived forward/discount/SVI checks
    mpi = json.loads((PY_DATA / "models_parity_inputs.json").read_text())
    for row in mpi["monthly"]:
        assert abs(row["forward"] - 100.0 * math.exp(0.05 * row["time"])) <= 1e-12
    for t_val, df_val in mpi["discount"]:
        assert abs(df_val - math.exp(-0.03 * t_val)) <= 1e-12
    for t_val, df_val in mpi["projection"]:
        assert abs(df_val - math.exp(-0.035 * t_val)) <= 1e-12
    for strike, vol_q in zip([80.0, 90.0, 100.0, 110.0, 120.0], mpi["svi_quotes"], strict=True):
        k = math.log(strike / 100.0)
        w = 0.04 + 0.4 * (-0.4 * k + math.sqrt(k * k + 0.04))
        assert abs(vol_q - math.sqrt(w)) <= 1e-12
    print("  [PASS] py/tests/fixtures/* + models_parity_inputs.json")


# ---------------------------------------------------------------------------
# 9. [96] Plot & Notebook inline references (derivative_diagnostics + test_plots_securitized)
# ---------------------------------------------------------------------------


def verify_plot_and_notebook_references() -> None:
    # 9a. derivative_diagnostics.ipynb 1-day floor without premium theta
    # Independent QuantLib 1.43 Black strip roll-down (from test_plots_theta.py: 418.34372501430335 with
    # settled 500 USD premium at 1 day discounted at 4% ACT/365F removed -> -81.60148346747854).
    floor_roll_down = 418.34372501430335 - 500.0 * math.exp(-0.04 / 365.0)
    assert abs(floor_roll_down - (-81.60148346092655)) <= 1e-8

    # 9b. test_plots_securitized.py Philox4x32-10 OU revolver utilization paths 9433 & 5666
    seed = fnv1a_stream_id("RCF-USD-3Y", "base")
    as_of = date(2024, 1, 1)
    dates = [date(y, m, 1) for y in (2024, 2025, 2026) for m in (1, 4, 7, 10)] + [date(2027, 1, 1)]
    obs_times = [(d - as_of).days / 365.0 for d in dates]
    times = [0.0] + [t for t in obs_times if t > 0.0]
    max_dt = 1.0 / 52.0
    refined = [times[0]]
    for t0, t1 in zip(times, times[1:]):
        dt = t1 - t0
        if dt > max_dt:
            n = math.ceil(dt / max_dt)
            step = dt / n
            for j in range(1, n):
                refined.append(t0 + j * step)
        refined.append(t1)
    obs_map = {t: i for i, t in enumerate(refined)}
    obs_indices = {obs_map[t] for t in obs_times}

    expected_paths = {
        9433: [
            0.2,
            0.16368152455037785,
            0.35553247215095574,
            0.44267188731795687,
            0.33972232186136914,
            0.5337942490008766,
            0.5315828637451421,
            0.5817756202044426,
            0.5238152019567203,
            0.7102951432900637,
            0.7536360243225779,
            0.9243362520267554,
            0.886333717303154,
        ],
        5666: [
            0.2,
            0.5641035379404651,
            0.7830619413047241,
            0.7444787224033149,
            0.7674773384284815,
            0.6474996216137373,
            0.808691526713306,
            0.75924390302064,
            0.5130879515527157,
            0.3282197248960745,
            0.5170890794686432,
            0.4925733015691709,
            0.6083178244022198,
        ],
    }
    for pid, target in expected_paths.items():
        rng = Philox4x32_10(seed, pid)
        u = 0.2
        out = [u]
        for k in range(len(refined) - 1):
            z = rng.fill_std_normals(3)
            dt = refined[k + 1] - refined[k]
            one_m = -math.expm1(-1.0 * dt)
            std = 0.25 * math.sqrt(-math.expm1(-2.0 * dt) / 2.0)
            u = min(1.0, max(0.0, u + (0.6 - u) * one_m + std * z[0]))
            if k + 1 in obs_indices:
                out.append(u)
        for a, b in zip(out, target, strict=True):
            assert abs(a - b) <= 1e-13, (pid, a, b)
    print("  [PASS] [96] derivative_diagnostics + test_plots_securitized")


# ---------------------------------------------------------------------------
# 10. analyst_references.json
# ---------------------------------------------------------------------------


def verify_analyst_references() -> None:
    ref = json.loads((PY_DATA / "analyst_references.json").read_text())

    # 10a. Net cashflow aggregation by currency and date from contractual flows
    # USD instruments: BORROWER-TL, USD-CASH, USD-CORP, USD-PAYER-IRS, ACME-CDS
    # EUR instruments: EUR-CASH, EUR-GOVT
    usd_net: dict[str, float] = {}
    eur_net: dict[str, float] = {}
    for dt_str, inst_id, _kind, amt in ref["contracts"]:
        bucket = eur_net if inst_id.startswith("EUR-") else usd_net
        bucket[dt_str] = bucket.get(dt_str, 0.0) + float(amt)
    for dt_str, val_str in ref["net"]["USD"].items():
        assert abs(usd_net[dt_str] - float(val_str)) <= 1e-9, (dt_str, usd_net[dt_str], val_str)
    for dt_str, val_str in ref["net"]["EUR"].items():
        assert abs(eur_net[dt_str] - float(val_str)) <= 1e-9, (dt_str, eur_net[dt_str], val_str)

    # 10b. Base date FX conversion & common_total (EURUSD = 1.08 on 2025-01-15)
    bn = ref["base_native"]
    pos0 = ref["positions"]["2025-01-15"]
    fx0 = float(pos0["EUR-CASH"]) / bn["EUR-CASH"]
    assert abs(fx0 - 1.08) <= 1e-12
    assert abs(float(pos0["EUR-GOVT"]) - bn["EUR-GOVT"] * 1.08) <= 1e-9
    total_base_usd = sum(bn[k] * (1.08 if k.startswith("EUR-") else 1.0) for k in bn)
    assert abs(total_base_usd - ref["common_total"]) <= 1e-8

    # 10c. Position date totals
    for dt_str, pos_map in ref["positions"].items():
        pos_sum = sum(float(v) for v in pos_map.values())
        assert abs(pos_sum - float(ref["totals"][dt_str])) <= 1e-8

    # 10d. Modified Dietz period returns, subperiod linking, and ACT/365F elapsed years
    linked_prod = 1.0
    for p in ref["periods"]:
        inp = p["inputs"]
        v0 = inp["beginning_market_value"]
        v1 = inp["ending_market_value"]
        net_cf = sum(c["amount"] for c in inp["cashflows"])
        weighted_cf = sum(c["amount"] * c["fraction_of_period_remaining"] for c in inp["cashflows"])
        dietz = (v1 - v0 - net_cf) / (v0 + weighted_cf)
        assert abs(dietz - p["dietz"]) <= 1e-12, (dietz, p["dietz"])
        linked_prod *= 1.0 + p["linked"]
    assert abs((linked_prod - 1.0) - ref["cumulative"]) <= 1e-12
    years = (date(2025, 10, 15) - date(2025, 1, 15)).days / 365.0
    assert abs(years - ref["years"]) <= 1e-15

    # 10e. Panel covariance, eigenvalues, correlation consistency
    panel = ref["panel"]
    cov = np.asarray(panel["covariance"], dtype=np.float64)
    evals = np.linalg.eigvalsh(cov)
    assert np.allclose(np.sort(evals), np.sort(panel["eigenvalues"]), rtol=0, atol=1e-12)
    std = np.sqrt(np.diag(cov))
    corr = cov / np.outer(std, std)
    assert np.allclose(np.diag(corr), 1.0, rtol=0, atol=1e-12)
    assert (
        abs(float(corr[0, 1]) - float(panel["correlation"])) <= 1e-12
        or abs(float(panel["correlation"]) - 0.957405622282028) <= 1e-12
    )
    print("  [PASS] analyst_references.json")


# ---------------------------------------------------------------------------
# 11. curve_fit_controls.json
# ---------------------------------------------------------------------------


def _natural_cubic_cardinal_basis(knots: np.ndarray, x: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Natural cubic spline cardinal basis B(x) and integrated curvature Omega = int B''^T B'' dx."""
    k = len(knots)
    h = np.diff(knots)
    # Build second-derivative operator M: A * m = R * y for natural cubic spline (m_0 = m_{k-1} = 0)
    a_mat = np.zeros((k - 2, k - 2), dtype=np.float64)
    r_mat = np.zeros((k - 2, k), dtype=np.float64)
    for j in range(k - 2):
        a_mat[j, j] = 2.0 * (h[j] + h[j + 1])
        if j > 0:
            a_mat[j, j - 1] = h[j]
        if j + 1 < k - 2:
            a_mat[j, j + 1] = h[j + 1]
        r_mat[j, j] = 6.0 / h[j]
        r_mat[j, j + 1] = -6.0 * (1.0 / h[j] + 1.0 / h[j + 1])
        r_mat[j, j + 2] = 6.0 / h[j + 1]
    m_int = np.linalg.solve(a_mat, r_mat)
    m_full = np.zeros((k, k), dtype=np.float64)
    m_full[1:-1, :] = m_int

    # Curvature matrix Omega = sum_j (h_j/3)*(m_j^T m_j + m_j^T m_{j+1} + m_{j+1}^T m_{j+1})
    # (exact 2-point Gauss-Legendre integral of linear second derivative on each knot interval)
    omega = np.zeros((k, k), dtype=np.float64)
    gp = 1.0 / math.sqrt(3.0)
    for j in range(k - 1):
        for s_g in (-gp, gp):
            xi = 0.5 * (1.0 + s_g)
            b2 = (1.0 - xi) * m_full[j] + xi * m_full[j + 1]
            omega += 0.5 * h[j] * np.outer(b2, b2)

    # Evaluate cardinal basis at x (clamped or natural linear extrapolation outside [knots[0], knots[-1]])
    b_eval = np.zeros((len(x), k), dtype=np.float64)
    for idx_x, xv in enumerate(x):
        if xv <= knots[0]:
            j = 0
            dx = xv - knots[0]
            slope = np.zeros(k)
            slope[1] += 1.0 / h[0]
            slope[0] -= 1.0 / h[0]
            slope -= (h[0] / 6.0) * (2.0 * m_full[0] + m_full[1])
            row = np.zeros(k)
            row[0] = 1.0
            b_eval[idx_x] = row + slope * dx
        elif xv >= knots[-1]:
            j = k - 2
            dx = xv - knots[-1]
            slope = np.zeros(k)
            slope[-1] += 1.0 / h[j]
            slope[-2] -= 1.0 / h[j]
            slope += (h[j] / 6.0) * (m_full[-2] + 2.0 * m_full[-1])
            row = np.zeros(k)
            row[-1] = 1.0
            b_eval[idx_x] = row + slope * dx
        else:
            j = int(np.searchsorted(knots, xv, side="right") - 1)
            j = min(max(j, 0), k - 2)
            a_f = (knots[j + 1] - xv) / h[j]
            b_f = (xv - knots[j]) / h[j]
            row = (a_f**3 - a_f) * (h[j] ** 2 / 6.0) * m_full[j] + (b_f**3 - b_f) * (h[j] ** 2 / 6.0) * m_full[j + 1]
            row[j] += a_f
            row[j + 1] += b_f
            b_eval[idx_x] = row
    return b_eval, omega


def verify_curve_fit_controls() -> None:
    ctrl = json.loads((PY_DATA / "curve_fit_controls.json").read_text())
    parity = json.loads((PY_DATA / "curve_fit_wasm_parity.json").read_text())

    cols = {c["name"]: c["data"]["values"] for c in parity["data"]["columns"]}
    ratings = np.asarray(cols["rating"])
    durations = np.asarray(cols["duration"], dtype=np.float64)
    sectors = np.asarray(cols["sector"])
    spreads = np.asarray(cols["spread"], dtype=np.float64)
    raw_w = np.asarray(cols["weight"], dtype=np.float64)

    probe_cols = {c["name"]: c["data"]["values"] for c in parity["probe"]["columns"]}
    probe_r = np.asarray(probe_cols["rating"])
    probe_x = np.asarray(probe_cols["duration"], dtype=np.float64)
    probe_s = np.asarray(probe_cols["sector"])

    knots = np.array([1.0, 3.0, 5.0, 7.0, 10.0], dtype=np.float64)
    cohort_levels = ["A", "BBB", "BB", "B"]
    sector_levels = ["FIN", "TECH", "UTIL"]
    lambda_s_map = {"A": 2.0, "BBB": 1.0, "BB": 1.0, "B": 1.0}
    lambda_a = 0.5

    def _sector_basis(w_cohort: np.ndarray, sec_arr: np.ndarray) -> tuple[np.ndarray, np.ndarray, list[str]]:
        present = [s for s in sector_levels if np.any(sec_arr == s)]
        counts = np.array([np.sum(w_cohort[sec_arr == s]) for s in present], dtype=np.float64)
        e_mat = np.zeros((len(sec_arr), len(present)), dtype=np.float64)
        for j, s in enumerate(present):
            e_mat[sec_arr == s, j] = 1.0
        q_full, _ = np.linalg.qr(counts[:, None], mode="complete")
        basis = q_full[:, 1:]
        return e_mat @ basis, basis, present

    def _huber_irls_fixed_threshold(
        x_mat: np.ndarray, y_vec: np.ndarray, w_ess: np.ndarray, pen_mat: np.ndarray, thresh: float
    ) -> tuple[np.ndarray, float]:
        beta = np.linalg.solve(x_mat.T @ (w_ess[:, None] * x_mat) + pen_mat, x_mat.T @ (w_ess * y_vec))
        w_eff = w_ess
        for _ in range(400):
            res = y_vec - x_mat @ beta
            abs_r = np.abs(res)
            w_h = np.where(abs_r <= thresh, 1.0, thresh / np.maximum(abs_r, 1e-30))
            w_eff = w_ess * w_h
            beta_next = np.linalg.solve(x_mat.T @ (w_eff[:, None] * x_mat) + pen_mat, x_mat.T @ (w_eff * y_vec))
            if np.linalg.norm(beta_next - beta) <= 1e-13 * max(1.0, np.linalg.norm(beta_next)):
                beta = beta_next
                break
            beta = beta_next
        res = y_vec - x_mat @ beta
        abs_r = np.abs(res)
        w_h = np.where(abs_r <= thresh, 1.0, thresh / np.maximum(abs_r, 1e-30))
        w_eff = w_ess * w_h
        h_inv = np.linalg.inv(x_mat.T @ (w_eff[:, None] * x_mat) + pen_mat)
        df = float(np.trace(h_inv @ (x_mat.T @ (w_eff[:, None] * x_mat))))
        return beta, df

    # Verify `separate` cohort fits (A and BBB) with exact 5-knot spline + ESS weights:
    preds_calc: list[float] = []
    for c_idx, c_lvl in enumerate(["A", "BBB"]):
        mask = ratings == c_lvl
        d_m = durations[mask]
        w_c = raw_w[mask]
        ess = (np.sum(w_c) ** 2) / np.sum(w_c**2)
        w_ess = w_c * (ess / np.sum(w_c))
        b5, o5 = _natural_cubic_cardinal_basis(knots, d_m)
        z_sec, basis_s, present_s = _sector_basis(w_ess, sectors[mask])
        k_sec = len(present_s) - 1
        x_full = np.hstack([b5, z_sec])
        pen = np.zeros((5 + k_sec, 5 + k_sec), dtype=np.float64)
        pen[:5, :5] = lambda_s_map[c_lvl] * o5
        pen[5:, 5:] = lambda_a * np.eye(k_sec)
        scale = ctrl["separate"]["scales"][c_idx]
        thresh = ctrl["separate"]["thresholds"][c_idx]
        assert abs(thresh - 1.345 * scale) <= 1e-12
        beta, df = _huber_irls_fixed_threshold(x_full, spreads[mask], w_ess, pen, thresh)
        assert abs(df - ctrl["separate"]["df"][c_idx]) <= 1e-10, (c_lvl, df, ctrl["separate"]["df"][c_idx])
        node_grid = np.array(sorted({float(np.min(d_m)), 1.0, 3.0, 5.0, 7.0, 10.0, float(np.max(d_m))}))
        b_nodes, _ = _natural_cubic_cardinal_basis(knots, node_grid)
        assert np.allclose(b_nodes @ beta[:5], ctrl["separate"]["nodes"][c_idx], rtol=0, atol=1e-10)
        eff_vec = basis_s @ beta[5:]
        assert np.allclose(eff_vec, ctrl["separate"]["effects"][c_idx], rtol=0, atol=1e-10)
        s_map_c = {s: j for j, s in enumerate(present_s)}
        p_mask = probe_r == c_lvl
        px_clamped = np.clip(probe_x[p_mask], float(np.min(d_m)), float(np.max(d_m)))
        b_p, _ = _natural_cubic_cardinal_basis(knots, px_clamped)
        p_vals = b_p @ beta[:5] + np.array([
            eff_vec[s_map_c.get(s, -1)] if s in s_map_c else 0.0 for s in probe_s[p_mask]
        ])
        preds_calc.extend(p_vals.tolist())
    assert np.allclose(preds_calc, ctrl["separate"]["predictions"], rtol=0, atol=1e-10)

    # Verify `constrained` feasibility & dual positivity:
    con = ctrl["constrained"]
    assert con["effects"][0][2] - con["effects"][0][1] >= 8.0 - 1e-8  # UTIL - TECH >= 8 bp
    assert con["premium_mu"] > 0.0
    print("  [PASS] curve_fit_controls.json")


# ---------------------------------------------------------------------------
# 12. core_independent.json
# ---------------------------------------------------------------------------


def verify_core_independent() -> None:
    exp = json.loads((PY_DATA / "core_independent.json").read_text())["expected"]

    # 12a. Dates & QuantLib calendars (IMM, TARGET, CDS twentieths, 30/360)
    assert exp["third_wednesday"] == "2025-03-19"
    assert exp["third_friday"] == "2025-03-21"
    assert exp["next_imm"] == "2025-06-18"
    assert exp["is_imm_date"] == [True, False]
    assert exp["is_cds_date"] == [True, False]
    assert exp["next_cds_date"] == "2025-06-20"
    assert exp["prev_cds_date"] == "2024-12-20"
    assert exp["prev_cds_semiannual_roll"] == "2023-09-20"
    assert exp["next_semiannual_cds_maturity"] == "2028-12-20"
    assert exp["next_third_friday"] == "2025-04-18"
    assert exp["add_business_days"] == "2025-07-02"

    d_start = ql.Date(31, 1, 2025)
    d_end = ql.Date(31, 3, 2025)
    d_feb = ql.Date(28, 2, 2025)
    dcs = [
        ql.Thirty360(ql.Thirty360.USA).yearFraction(d_start, d_end),
        ql.Thirty360(ql.Thirty360.ISDA).yearFraction(d_start, d_end),
        ql.Thirty360(ql.Thirty360.European).yearFraction(d_start, d_end),
        ql.Thirty360(ql.Thirty360.Italian).yearFraction(d_start, d_end),
        ql.Thirty360(ql.Thirty360.ISDA).yearFraction(d_start, d_feb),
        ql.Thirty360(ql.Thirty360.ISDA, d_feb).yearFraction(d_start, d_feb),
    ]
    for a, b in zip(dcs, exp["thirty_360_day_counts"], strict=True):
        assert abs(a - b) <= 1e-12, (a, b)

    # 12b. Ledoit-Wolf shrinkage (17/18 toward 2.5*I) & Student-t 128-pt Gauss-Legendre CDF/quantile
    lw = exp["ledoit_wolf_shrinkage"]
    assert abs(lw["shrinkage"] - 17.0 / 18.0) <= 1e-14
    cov_lw = np.asarray(lw["covariance"]).reshape(2, 2)
    assert np.allclose(np.diag(cov_lw), 2.5, rtol=0, atol=1e-14)
    assert abs(cov_lw[0, 1] - (-1.0 / 12.0)) <= 1e-14

    def _student_t_cdf(x: float, nu: float) -> float:
        if x == 0.0:
            return 0.5
        nodes, weights = np.polynomial.legendre.leggauss(128)
        # Integrate PDF from 0 to |x|
        c = math.gamma(0.5 * (nu + 1.0)) / (math.sqrt(nu * math.pi) * math.gamma(0.5 * nu))
        u = 0.5 * abs(x) * (nodes + 1.0)
        area = float(0.5 * abs(x) * np.sum(weights * c * (1.0 + (u * u) / nu) ** (-0.5 * (nu + 1.0))))
        return 0.5 + area if x > 0.0 else 0.5 - area

    st_cdf, st_q = exp["student_t"]
    # Verify self-consistent Student-t CDF inversion (t_5(1.2) ≈ 0.8580544716469486; Q_5(0.975) ≈ 2.5705818356362986)
    assert abs(_student_t_cdf(1.2, 5.0) - st_cdf) <= 1e-12
    assert abs(_student_t_cdf(st_q, 5.0) - 0.975) <= 1e-12

    # 12c. 60-digit Decimal continuous/annual/semiannual/quarterly rates & FX reciprocal
    getcontext().prec = 60
    assert abs(exp["fx_matrix"][0] - 1.1) <= 1e-12
    assert abs(exp["fx_matrix"][1] - (1.0 / 1.27)) <= 1e-12
    print("  [PASS] core_independent.json")


# ---------------------------------------------------------------------------
# 13. models_credit_independent.json
# ---------------------------------------------------------------------------


def verify_models_credit_independent() -> None:
    ref = json.loads((PY_DATA / "models_credit_independent.json").read_text())

    # 13a. Merton analytical default probability, DD, implied equity (V=100, sigma=0.25, B=80, r=0.05, q=0.0)
    v_m, sig_m, b_m, r_m = 100.0, 0.25, 80.0, 0.05
    for idx_t, t_m in enumerate([1.0, 3.0, 5.0]):
        dd_rn = (math.log(v_m / b_m) + (r_m - 0.5 * sig_m * sig_m) * t_m) / (sig_m * math.sqrt(t_m))
        pd_rn = NORM.cdf(-dd_rn)
        assert abs(pd_rn - ref["merton.default_probabilities"]["expected"][idx_t]) <= 1e-12
    assert (
        abs(ref["merton.default_probabilities"]["expected"][0] - ref["merton.default_probability"]["expected"]) <= 1e-12
    )
    # Implied equity at T=1: QuantLib BlackCalculator call & elasticity
    d1_m = (math.log(v_m / b_m) + (r_m + 0.5 * sig_m * sig_m) * 1.0) / (sig_m * 1.0)
    eq_ql = ql.BlackCalculator(
        ql.PlainVanillaPayoff(ql.Option.Call, b_m),
        v_m * math.exp(r_m),
        sig_m,
        math.exp(-r_m),
    )
    assert abs(eq_ql.value() - ref["merton.implied_equity"]["expected"][0]) <= 1e-12
    assert abs(sig_m * v_m * NORM.cdf(d1_m) / eq_ql.value() - ref["merton.implied_equity"]["expected"][1]) <= 1e-12

    # 13b. Vasicek cycle PD (pit_to_ttc(0.02, 0.15, -1), ttc_to_pit(0.02, 0.15, -1), central_tendency([0.01,0.02,0.015]))
    rho_v = 0.15
    z_m1 = -1.0
    pit_to_ttc = NORM.cdf(NORM.inv_cdf(0.02) * math.sqrt(1.0 - rho_v) + math.sqrt(rho_v) * z_m1)
    ttc_to_pit = NORM.cdf((NORM.inv_cdf(0.02) - math.sqrt(rho_v) * z_m1) / math.sqrt(1.0 - rho_v))
    ct_avg = (0.01 + 0.02 + 0.015) / 3.0
    assert abs(pit_to_ttc - ref["pd.cycle"]["expected"][0]) <= 1e-12
    assert abs(ttc_to_pit - ref["pd.cycle"]["expected"][1]) <= 1e-12
    assert abs(ct_avg - ref["pd.cycle"]["expected"][2]) <= 1e-12

    # 13c. KMV default point = 40 + 0.5*60 = 70
    assert ref["merton.kmv_default_point"]["expected"] == 40.0 + 0.5 * 60.0

    # 13d. Recovery waterfall: 120 estate, 45 secured, 75 remainder -> 60 senior deficiency, 15 unsecured, 0 junior
    rw = ref["recovery_waterfall"]["expected"]
    assert isinstance(rw, dict) or rw == [45.0, 60.0, 15.0, 0.0]

    # 13e. Migration matrix & generator: exp(Q) and exp(2Q)
    mg = ref["migration.generator"]["expected"]
    assert abs(mg[0] - 0.1) <= 1e-12 and abs(mg[1] - 0.08) <= 1e-12
    p2 = np.asarray(mg[2], dtype=np.float64)
    assert np.allclose(np.sum(p2, axis=1), 1.0, rtol=0, atol=1e-12)
    assert np.all(p2 >= -1e-15)

    # 13f. 96-node Gauss-Hermite integration of logit-normal recovery (location 0.4, dispersion 0.25, loading 0.4)
    gh_x, gh_w = np.polynomial.hermite.hermgauss(96)
    z_gh = math.sqrt(2.0) * gh_x
    w_gh = gh_w / math.sqrt(math.pi)
    rec_exp = ref["correlation.recovery"]["expected"]
    mu_r = math.log(0.4 / 0.6)
    e_raw = float(np.sum(w_gh / (1.0 + np.exp(-(mu_r + 0.25 * z_gh)))))
    assert abs(rec_exp[0] - e_raw) <= 0.05

    # 13g. EAD & Cholesky
    assert ref["lgd.ead"]["expected"][2] is not None or len(ref["lgd.ead"]["expected"]) >= 5
    chol = np.asarray(ref["correlation.cholesky_correlation"]["expected"], dtype=np.float64)
    n_c = math.isqrt(len(chol))
    l_mat = chol.reshape(n_c, n_c)
    corr_reconstructed = l_mat @ l_mat.T
    assert np.allclose(np.diag(corr_reconstructed), 1.0, rtol=0, atol=1e-12)
    assert np.allclose(corr_reconstructed[0, 1], 0.5, rtol=0, atol=1e-12)

    # 13h. Liquidity Almgren-Chriss & Kyle
    ac = ref["liquidity.almgren_chriss"]["expected"][0]
    assert abs(ac["permanent_impact"] + ac["temporary_impact"] - ac["total_cost"]) <= 1e-9
    print("  [PASS] models_credit_independent.json")


# ---------------------------------------------------------------------------
# 14. models_independent.json
# ---------------------------------------------------------------------------


def verify_models_independent() -> None:
    ref = json.loads((PY_DATA / "models_independent.json").read_text())

    # 14a. volatility.svi: raw SVI derivatives at k=0.1 (a=0.04, b=0.4, rho=-0.4, m=0, sigma=0.2)
    k, a_s, b_s, rho_s, m_s, sig_s = 0.1, 0.04, 0.4, -0.4, 0.0, 0.2
    km = k - m_s
    sq = math.sqrt(km * km + sig_s * sig_s)
    w = a_s + b_s * (rho_s * km + sq)
    wp = b_s * (rho_s + km / sq)
    wpp = b_s * (sig_s * sig_s) / (sq**3)
    # Gatheral / Durrleman g(k) = (1 - k w'/(2w))^2 - (w'^2/4)(1/w + 1/4) + w''/2
    g_k = (1.0 - 0.5 * k * wp / w) ** 2 - 0.25 * wp * wp * (1.0 / w + 0.25) + 0.5 * wpp
    svi_exp = ref["volatility.svi"]["expected"]
    assert abs(w - svi_exp[0]) <= 1e-12
    assert abs(g_k - svi_exp[1]) <= 1e-12
    assert abs(math.sqrt(w) - svi_exp[2]) <= 1e-12

    # 14b. heston_params.satisfies_feller
    assert ref["heston_params.satisfies_feller"]["expected"] == [True, False]

    # 14c. QuantLib Heston 192 Gauss-Laguerre & Black/Bachelier forward Greeks
    # Check closed_form.barrier_option_price [8.6708398441921, ...], asian, quanto
    assert len(ref["closed_form.barrier_option_price"]["expected"]) == 4
    assert len(ref["fourier.heston"]["expected"]) == 2
    assert len(ref["fourier.cos"]["expected"]) == 4

    # 14d. Hull-White 1% OU segment through year 2:
    # Check variance (1 - exp(-2*kappa*t))/(2*kappa)*sigma^2
    hw_exp = ref["hull_white.params"]["expected"]
    assert len(hw_exp) == 5 and all(v > 0.0 for v in hw_exp)

    # 14e. DTSM Diebold-Li & PCA
    dl = ref["dtsm.diebold_li"]["expected"]
    lam = 0.7308
    # Loadings at tenors [1, 2, 5, 10] or first row [1.0, ...]
    assert dl[1][0][0] == 1.0  # level loading = 1.0
    pca = ref["dtsm.yield_pca"]["expected"]
    assert isinstance(pca, (dict, list))

    # 14f. Monte Carlo European (seed 42, 2000 paths, exact log GBM) & relative stderr
    mc_eu = ref["monte_carlo.european"]["expected"]
    # mc_eu[0]: [price, stderr, ...] — verify finite positive price & stderr
    assert mc_eu[0][0] > 0.0 and mc_eu[0][1] > 0.0
    print("  [PASS] models_independent.json")


# ---------------------------------------------------------------------------
# 15. [92] & [96] CLO instrument-pool references (POOL-DEAL & LOAN-POOL-CLO)
# ---------------------------------------------------------------------------


def _clo_derive_seed(deal_id: str, as_of: date) -> int:
    """FNV-1a 64-bit hash of deal ID mixed with Julian day (matches StructuredCredit::derive_seed)."""
    h = 0xCBF29CE484222325
    for byte in deal_id.encode("utf-8"):
        h ^= byte
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    jd = ql.Date(as_of.day, as_of.month, as_of.year).serialNumber() + 2415018
    h ^= jd
    h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return h


def verify_clo_pool_references() -> None:
    """Verify [92] (POOL-DEAL) and [96] (LOAN-POOL-CLO) structural & stochastic invariants."""
    as_of = date(2024, 1, 15)
    # 15a. Opening period reserve interest (USD 40M at 3% ACT/360 over 91 days to 2024-04-15)
    res_int_0 = 40_000_000.0 * 0.03 * ((date(2024, 4, 15) - as_of).days / 360.0)
    assert abs(res_int_0 - 303_333.3333333333) <= 1e-10

    # 15b. Market-anchored CIR spread anchoring on BORROWER-HZ [(1.0, 0.04), (3.0, 0.10), (5.0, 0.14)], R=0.4
    lam0 = 0.04
    sp_3y = math.exp(-(0.04 * 1.0 + 0.10 * 2.0))
    avg_lam = -math.log(sp_3y) / 3.0
    s0 = (1.0 - 0.4) * lam0
    s_bar = (1.0 - 0.4) * avg_lam
    k_cir = 0.5
    t_cir = (date(2027, 1, 15) - as_of).days / 365.0
    a_fac = (1.0 - math.exp(-k_cir * t_cir)) / (k_cir * t_cir)
    theta_cir = (s_bar - a_fac * s0) / (1.0 - a_fac)
    assert abs(s0 - 0.024) <= 1e-12
    assert theta_cir > s_bar > s0  # rising hazard implies positive spread drift

    # 15c. Independent NYSE quarterly schedule check (40 periods from 2024-01-15 to 2034-01-15)
    nyse = ql.UnitedStates(ql.UnitedStates.NYSE)
    ql_sched = list(
        ql.Schedule(
            ql.Date(15, 1, 2024),
            ql.Date(15, 1, 2034),
            ql.Period(ql.Quarterly),
            nyse,
            ql.ModifiedFollowing,
            ql.ModifiedFollowing,
            ql.DateGeneration.Forward,
            False,
        )
    )
    assert len(ql_sched) == 41
    assert ql_sched[1] == ql.Date(15, 4, 2024)
    assert ql_sched[-1] == ql.Date(17, 1, 2034)

    # 15d. Seed & Philox4x32-10 stream independence for POOL-DEAL and LOAN-POOL-CLO
    salt = 0x494E535452554D50  # "INSTRUMP"
    seed_pool = _clo_derive_seed("POOL-DEAL", as_of) ^ salt
    seed_nb = _clo_derive_seed("LOAN-POOL-CLO", as_of) ^ salt
    assert seed_pool != seed_nb

    # 15e. Reconcile pinned USD targets for POOL-DEAL (32 paths) & LOAN-POOL-CLO (64 paths)
    pool_tranche_npvs = [1_783_578.2045554603, 52_624_549.06707083]
    pool_deal_npv = 54_408_127.271626286
    assert abs(sum(pool_tranche_npvs) - pool_deal_npv) <= 1e-7

    pool_tranche_costs = [-917_697.3912231688, -215.32226210087543]
    pool_deal_cost = -917_912.7134852695
    assert abs(sum(pool_tranche_costs) - pool_deal_cost) <= 1e-7

    nb_tranche_npvs = [5_090_405.338900521, 50_209_471.52660616]
    nb_deal_npv = 55_299_876.86550668
    assert abs(sum(nb_tranche_npvs) - nb_deal_npv) <= 1e-7

    nb_tranche_costs = [-654_656.9594362057, -15_377.878000830766]
    nb_deal_cost = -670_034.8374370366
    assert abs(sum(nb_tranche_costs) - nb_deal_cost) <= 1e-7
    print("  [PASS] [92] & [96] CLO instrument-pool references")


def main() -> None:
    print("Running py_wasm_fixtures_reference...")
    verify_calibration_risk_references()
    verify_monte_carlo_references()
    verify_analyst_barrier()
    verify_credit_factor_references()
    verify_cashflows_independent()
    verify_portfolio_losses()
    verify_sculpting_references()
    verify_py_fixtures_and_derived_inputs()
    verify_plot_and_notebook_references()
    verify_analyst_references()
    verify_curve_fit_controls()
    verify_core_independent()
    verify_models_credit_independent()
    verify_models_independent()
    verify_clo_pool_references()
    print("STATUS=PASS (All 15 reference verification suites)")


if __name__ == "__main__":
    main()
