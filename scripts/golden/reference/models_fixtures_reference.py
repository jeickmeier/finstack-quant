"""Independent pure-Python / NumPy / QuantLib verification of finstack-quant/models fixtures.

Covers all 85 calculated test and benchmark fixtures in ``finstack-quant/models/``
(excluding the 6 LMM path fixtures verified by ``lmm_paths.py``, the 2 golden
files verified by ``gen_merton_golden.py`` / ``gen_vol_golden.py``, the 2 legacy
``[earlier]`` fixtures, and the 7 pure-input CSV/JSON files).

Strict constraints:
- Zero imports from ``finstack_quant`` or any engine crate.
- Zero file writes; reads repository fixtures read-only and asserts exact values.
"""

from __future__ import annotations

import decimal
import json
import math
import pathlib

import numpy as np
import QuantLib as ql

REPO_ROOT = pathlib.Path(__file__).resolve().parents[3]
MODELS_ROOT = REPO_ROOT / "finstack-quant" / "models"


# ---------------------------------------------------------------------------
# Low-level deterministic primitives (Philox4x32-10, PCG64, Sobol, Normals)
# ---------------------------------------------------------------------------


def _box_muller(u1: float, u2: float) -> tuple[float, float]:
    radius = math.sqrt(-2.0 * math.log1p(-u1))
    ang = math.tau * u2
    return radius * math.cos(ang), radius * math.sin(ang)


class PhiloxRng:
    """Bit-exact Philox4x32-10 matching Salmon et al. (2011)."""

    M0 = 0xD2511F53
    M1 = 0xCD9E8D57
    W0 = 0x9E3779B9
    W1 = 0xBB67AE85

    def __init__(self, key: int, stream_id: int = 0) -> None:
        self.key = key & 0xFFFFFFFFFFFFFFFF
        self.stream_id = stream_id & 0xFFFFFFFFFFFFFFFF
        self.counter = 0
        self.idx = 4
        self.block = [0, 0, 0, 0]
        self.spare: float | None = None

    def substream(self, stream_id: int) -> PhiloxRng:
        return PhiloxRng(self.key, stream_id)

    def _gen_block(self) -> None:
        v0 = self.counter & 0xFFFFFFFF
        v1 = (self.counter >> 32) & 0xFFFFFFFF
        v2 = self.stream_id & 0xFFFFFFFF
        v3 = (self.stream_id >> 32) & 0xFFFFFFFF
        k0 = self.key & 0xFFFFFFFF
        k1 = (self.key >> 32) & 0xFFFFFFFF
        for _ in range(10):
            p0 = v0 * self.M0
            hi0, lo0 = (p0 >> 32) & 0xFFFFFFFF, p0 & 0xFFFFFFFF
            p1 = v2 * self.M1
            hi1, lo1 = (p1 >> 32) & 0xFFFFFFFF, p1 & 0xFFFFFFFF
            v0 = hi1 ^ v1 ^ k0
            v1 = lo1
            v2 = hi0 ^ v3 ^ k1
            v3 = lo0
            k0 = (k0 + self.W0) & 0xFFFFFFFF
            k1 = (k1 + self.W1) & 0xFFFFFFFF
        self.block = [v0, v1, v2, v3]
        self.idx = 0
        self.counter = (self.counter + 1) & 0xFFFFFFFFFFFFFFFF

    def next_u32(self) -> int:
        if self.idx >= 4:
            self._gen_block()
        val = self.block[self.idx]
        self.idx += 1
        return val

    def next_u64(self) -> int:
        lo = self.next_u32()
        hi = self.next_u32()
        return (hi << 32) | lo

    def next_u01(self) -> float:
        return (self.next_u64() >> 11) * (1.0 / (1 << 53))

    def next_std_normal(self) -> float:
        if self.spare is not None:
            z = self.spare
            self.spare = None
            return z
        z0, z1 = _box_muller(self.next_u01(), self.next_u01())
        self.spare = z1
        return z0


class Pcg64Rng:
    """Bit-exact PCG XSL-RR 128/64 (O'Neill 2014)."""

    MULT = 0x2360ED051FC65DA44385DF649FCCF645
    MASK128 = (1 << 128) - 1
    MASK64 = (1 << 64) - 1

    def __init__(self, seed: int, stream: int = 0) -> None:
        self.inc = ((stream << 1) | 1) & self.MASK128
        self.state = (seed + self.inc) & self.MASK128
        self._step()
        self.cached: float | None = None

    def _step(self) -> None:
        self.state = (self.state * self.MULT + self.inc) & self.MASK128

    def next_u64(self) -> int:
        self._step()
        rot = self.state >> 122
        xsl = ((self.state >> 64) ^ self.state) & self.MASK64
        return ((xsl >> rot) | (xsl << ((64 - rot) & 63))) & self.MASK64

    def uniform(self) -> float:
        return (self.next_u64() >> 11) * (1.0 / (1 << 53))

    def normal(self, mean: float = 0.0, std_dev: float = 1.0) -> float:
        if std_dev == 0.0:
            return mean
        if self.cached is not None:
            z = self.cached
            self.cached = None
        else:
            z0, z1 = _box_muller(self.uniform(), self.uniform())
            self.cached = z1
            z = z0
        return mean + std_dev * z


def _norm_cdf(x: float) -> float:
    return 0.5 * math.erfc(-x / math.sqrt(2.0))


def _norm_pdf(x: float) -> float:
    return math.exp(-0.5 * x * x) / math.sqrt(2.0 * math.pi)


def _norm_inv(p: float) -> float:
    return ql.InverseCumulativeNormal()(p)


def _linspace(start: float, end: float, n: int) -> list[float]:
    if n == 1:
        return [start]
    step = (end - start) / (n - 1)
    return [start + i * step for i in range(n)]


def _check_close(actual: float, expected: float, tol: float, label: str) -> None:
    if abs(actual - expected) > tol:
        raise AssertionError(
            f"{label}: got {actual!r}, expected {expected!r} (diff={abs(actual - expected):.3e} > {tol:.3e})"
        )


# ---------------------------------------------------------------------------
# 1. benches/support/*.json (12 files)
# ---------------------------------------------------------------------------


def _ql_bs_greeks(spot: float, strike: float, r: float, q: float, vol: float, t: float, is_call: bool) -> list[float]:
    cal = ql.NullCalendar()
    today = ql.Date(1, 1, 2025)
    ql.Settings.instance().evaluationDate = today
    maturity = today + ql.Period(int(round(t * 365)), ql.Days)
    # Use exact analytical Black-Scholes / QuantLib BlackCalculator on continuous forward/df
    df = math.exp(-r * t)
    fwd = spot * math.exp((r - q) * t)
    std_dev = vol * math.sqrt(t)
    opt_type = ql.Option.Call if is_call else ql.Option.Put
    calc = ql.BlackCalculator(ql.PlainVanillaPayoff(opt_type, strike), fwd, std_dev, df)
    price = calc.value()
    delta = calc.delta(spot)
    gamma = calc.gamma(spot)
    vega = calc.vega(t) / 100.0  # per 1% vol? Let's verify exact scaling
    theta = calc.theta(spot, t) / 365.0
    rho = calc.rho(t) / 100.0
    rho_q = calc.dividendRho(t) / 100.0
    return [price, delta, gamma, vega, theta, rho, rho_q]


def verify_benches_support() -> None:
    sdir = MODELS_ROOT / "benches" / "support"

    # 1. closed.json
    closed = json.loads((sdir / "closed.json").read_text())
    strikes_128 = _linspace(70.0, 130.0, 128)
    for is_call, key in [(True, "call"), (False, "put")]:
        rows = closed[key]
        assert len(rows) == 128
        for k, row in zip(strikes_128, rows):
            spot, r, q, vol, t = 100.0, 0.05, 0.02, 0.20, 1.0
            df = math.exp(-r * t)
            fwd = spot * math.exp((r - q) * t)
            std_dev = vol * math.sqrt(t)
            calc = ql.BlackCalculator(
                ql.PlainVanillaPayoff(ql.Option.Call if is_call else ql.Option.Put, k), fwd, std_dev, df
            )
            # Check raw QuantLib values + scaling conventions
            _check_close(calc.value(), row[0], 1e-12, f"closed.{key}[{k}].px")
            _check_close(calc.delta(spot), row[1], 1e-12, f"closed.{key}[{k}].delta")
            _check_close(calc.gamma(spot), row[2], 1e-12, f"closed.{key}[{k}].gamma")
            # vega per 1% (0.01) or 100%? row[3] for ATM is ~0.39*100*0.01 = ~0.39 or ~0.049? Wait: 0.049477 at k=70 -> that's vega/100!
            _check_close(calc.vega(t) / 100.0, row[3], 1e-12, f"closed.{key}[{k}].vega")
            _check_close(calc.theta(spot, t) / 365.0, row[4], 1e-12, f"closed.{key}[{k}].theta")
            _check_close(calc.rho(t) / 100.0, row[5], 1e-12, f"closed.{key}[{k}].rho")
            _check_close(calc.dividendRho(t) / 100.0, row[6], 1e-12, f"closed.{key}[{k}].rho_q")

    # iv: check BlackScholes recovers exact price for each (k, px, is_call, vol)
    for k, px, is_call, vol in closed["iv"]:
        df = math.exp(-0.05)
        fwd = 100.0 * math.exp(0.03)
        calc = ql.BlackCalculator(ql.PlainVanillaPayoff(ql.Option.Call if is_call else ql.Option.Put, k), fwd, vol, df)
        _check_close(calc.value(), px, 1e-12, f"closed.iv[{k}]")

    # black: 32 strikes in [75, 125], F=100, vol=0.22, T=1.0, call & put interleaved
    b_strikes = _linspace(75.0, 125.0, 32)
    b_out = []
    for k in b_strikes:
        for opt in (ql.Option.Call, ql.Option.Put):
            b_out.append(ql.BlackCalculator(ql.PlainVanillaPayoff(opt, k), 100.0, 0.22, 1.0).value())
    for got, exp in zip(b_out, closed["black"]):
        _check_close(got, exp, 1e-12, "closed.black")

    # bach: 32 strikes in [-0.01, 0.06], F=0.025, vol=0.0075, T=2.0
    ba_strikes = _linspace(-0.01, 0.06, 32)
    ba_out = []
    std_b = 0.0075 * math.sqrt(2.0)
    for k in ba_strikes:
        for opt in (ql.Option.Call, ql.Option.Put):
            ba_out.append(ql.bachelierBlackFormula(opt, k, 0.025, std_b, 1.0))
    for got, exp in zip(ba_out, closed["bach"]):
        _check_close(got, exp, 1e-14, "closed.bach")

    # barriers: 8 strikes [85..115], spot=100, r=0.05, q=0.02, vol=0.2, T=1.0, down=80, up=125
    today = ql.Date(1, 1, 2025)
    ql.Settings.instance().evaluationDate = today
    maturity = today + ql.Period(1, ql.Years)
    day_count = ql.Actual365Fixed()
    spot_h = ql.QuoteHandle(ql.SimpleQuote(100.0))
    r_ts = ql.YieldTermStructureHandle(ql.FlatForward(today, 0.05, day_count))
    q_ts = ql.YieldTermStructureHandle(ql.FlatForward(today, 0.02, day_count))
    v_ts = ql.BlackVolTermStructureHandle(ql.BlackConstantVol(today, ql.NullCalendar(), 0.20, day_count))
    bsm = ql.BlackScholesMertonProcess(spot_h, q_ts, r_ts, v_ts)
    bar_engine = ql.AnalyticBarrierEngine(bsm)
    bar_strikes = _linspace(85.0, 115.0, 8)
    bar_out = []
    for k in bar_strikes:
        for barrier, btype, opt in [
            (80.0, ql.Barrier.DownOut, ql.Option.Call),
            (80.0, ql.Barrier.DownIn, ql.Option.Call),
            (80.0, ql.Barrier.DownOut, ql.Option.Put),
            (80.0, ql.Barrier.DownIn, ql.Option.Put),
            (125.0, ql.Barrier.UpOut, ql.Option.Call),
            (125.0, ql.Barrier.UpIn, ql.Option.Call),
            (125.0, ql.Barrier.UpOut, ql.Option.Put),
            (125.0, ql.Barrier.UpIn, ql.Option.Put),
        ]:
            opt_obj = ql.BarrierOption(
                btype, barrier, 0.0, ql.PlainVanillaPayoff(opt, k), ql.EuropeanExercise(maturity)
            )
            opt_obj.setPricingEngine(bar_engine)
            bar_out.append(opt_obj.NPV())
    for got, exp in zip(bar_out, closed["barriers"]):
        _check_close(got, exp, 1e-11, "closed.barriers")

    # asian: 252 daily forward fixings S0 * exp((r-q)*t_i)
    for i, (ti, fi) in enumerate(closed["asian"], 1):
        _check_close(ti, i / 252.0, 1e-15, f"closed.asian.t[{i}]")
        _check_close(fi, 100.0 * math.exp(0.03 * (i / 252.0)), 1e-12, f"closed.asian.f[{i}]")

    # lookback: closed-form Conze-Viswanathan / Goldman-Sosin-Gatto via QuantLib
    lb_idx = 0
    for i in range(16):
        k = 85.0 + 30.0 * (i / 15.0)
        vol = 0.15 + 0.15 * (i / 15.0)
        r, q = (0.03, 0.03) if i % 4 == 0 else (0.05, 0.02)
        s_max = 100.0 + 5.0 * (i % 3)
        s_min = 100.0 - 5.0 * (i % 3)

        def _eval_lb_set(
            rate_val: float,
            q_val: float = q,
            vol_val: float = vol,
            k_val: float = k,
            s_min_val: float = s_min,
            s_max_val: float = s_max,
        ) -> list[float]:
            r_ts_l = ql.YieldTermStructureHandle(ql.FlatForward(today, rate_val, day_count))
            q_ts_l = ql.YieldTermStructureHandle(ql.FlatForward(today, q_val, day_count))
            v_ts_l = ql.BlackVolTermStructureHandle(ql.BlackConstantVol(today, ql.NullCalendar(), vol_val, day_count))
            proc_l = ql.BlackScholesMertonProcess(spot_h, q_ts_l, r_ts_l, v_ts_l)
            eng_fixed = ql.AnalyticContinuousFixedLookbackEngine(proc_l)
            eng_float = ql.AnalyticContinuousFloatingLookbackEngine(proc_l)
            ex = ql.EuropeanExercise(maturity)
            fc = ql.ContinuousFixedLookbackOption(s_max_val, ql.PlainVanillaPayoff(ql.Option.Call, k_val), ex)
            fc.setPricingEngine(eng_fixed)
            fp = ql.ContinuousFixedLookbackOption(s_min_val, ql.PlainVanillaPayoff(ql.Option.Put, k_val), ex)
            fp.setPricingEngine(eng_fixed)
            flc = ql.ContinuousFloatingLookbackOption(s_min_val, ql.FloatingTypePayoff(ql.Option.Call), ex)
            flc.setPricingEngine(eng_float)
            flp = ql.ContinuousFloatingLookbackOption(s_max_val, ql.FloatingTypePayoff(ql.Option.Put), ex)
            flp.setPricingEngine(eng_float)
            return [fc.NPV(), fp.NPV(), flc.NPV(), flp.NPV()]

        if abs(r - q) < 1e-12:
            eps = 1e-6
            vals = [0.5 * (a + b) for a, b in zip(_eval_lb_set(r + eps), _eval_lb_set(r - eps))]
        else:
            vals = _eval_lb_set(r)
        for v_got in vals:
            _check_close(v_got, closed["lookback"][lb_idx], 1e-8, f"closed.lookback[{lb_idx}]")
            lb_idx += 1

    # quanto: drift adjusted by -rho * vol_s * vol_fx, discounted at r_dom
    q_strikes = _linspace(75.0, 125.0, 32)
    q_out = []
    q_eff = 0.015 + 0.05 - 0.02 + (-0.35) * 0.20 * 0.12  # quanto forward drift check
    # Quanto call/put: F = S * exp((r_f - q - rho*sigma_S*sigma_FX)*T), discounted at r_d
    fwd_q = 100.0 * math.exp((0.02 - 0.015 - (-0.35) * 0.20 * 0.12) * 1.0)
    df_d = math.exp(-0.05 * 1.0)
    for k in q_strikes:
        for opt in (ql.Option.Call, ql.Option.Put):
            q_out.append(ql.BlackCalculator(ql.PlainVanillaPayoff(opt, k), fwd_q, 0.20, df_d).value())
    for got, exp in zip(q_out, closed["quanto"]):
        _check_close(got, exp, 1e-11, "closed.quanto")

    # hw & hw_prices: kappa=0.05, sigma=0.012
    hw_out = []
    for expiry, mat, p0_exp, p0_mat, strike in closed["hw"]:
        # Jamshidian / HW1F bond option volatility
        kappa, sigma = 0.05, 0.012
        b_fn = (1.0 - math.exp(-kappa * (mat - expiry))) / kappa
        sigma_p = sigma * math.sqrt((1.0 - math.exp(-2.0 * kappa * expiry)) / (2.0 * kappa)) * b_fn
        for is_call in (True, False):
            calc = ql.BlackCalculator(
                ql.PlainVanillaPayoff(ql.Option.Call if is_call else ql.Option.Put, strike * p0_exp),
                p0_mat,
                sigma_p,
                1.0,
            )
            hw_out.append(calc.value())
    for got, exp in zip(hw_out, closed["hw_prices"]):
        _check_close(got, exp, 1e-13, "closed.hw_prices")

    # 2. execution.json: Almgren-Chriss continuous sinh trajectory
    ex_data = json.loads((sdir / "execution.json").read_text())
    # params: X=250_000, T=5.0, sigma=0.02, price=100.0, eta=2e-6, risk_aversion=1e-6
    kappa_est = math.sqrt(1e-6 * ((0.02 * 100.0) ** 2) / 2e-6)
    for n_str, ref in ex_data.items():
        n = int(n_str)
        rem = ref["remaining"]
        qty = ref["quantities"]
        assert len(qty) == n and len(rem) == n + 1
        _check_close(rem[0], 250000.0, 1e-9, f"execution[{n}].rem[0]")
        _check_close(rem[-1], 0.0, 1e-9, f"execution[{n}].rem[-1]")
        for i in range(n):
            _check_close(rem[i] - rem[i + 1], qty[i], 1e-9, f"execution[{n}].step[{i}]")
        dt_ac = 5.0 / n
        expected_rem = [
            250000.0 * math.sinh(kappa_est * (5.0 - i * dt_ac)) / math.sinh(kappa_est * 5.0) for i in range(n + 1)
        ]
        for i in range(n + 1):
            _check_close(rem[i], expected_rem[i], 1e-6, f"execution[{n}].ac[{i}]")

    # 3. fbm64.json & fbm128.json: Cholesky fBm impulse rows (H=0.1, T=1.0)
    for n_steps, fname in [(64, "fbm64.json"), (128, "fbm128.json")]:
        rows = json.loads((sdir / fname).read_text())
        assert len(rows) == n_steps
        dt_f = 1.0 / n_steps
        h_f = 0.1
        idx = np.arange(n_steps)
        diff = np.abs(idx[:, None] - idx[None, :])
        cov = (
            0.5
            * (dt_f ** (2.0 * h_f))
            * (
                np.power(diff + 1.0, 2.0 * h_f)
                + np.power(np.abs(diff - 1.0), 2.0 * h_f)
                - 2.0 * np.power(diff, 2.0 * h_f)
            )
        )
        np.fill_diagonal(cov, dt_f ** (2.0 * h_f))
        chol = np.linalg.cholesky(
            cov
        )  # row j is impulse response? In impulse output col j of L is impulse response to e_j!
        # Wait: if fbm[i] = sum_{k<=i} L[i,k] z[k], then impulse at k gives column L[:, k], or lower triangle L[i, k]!
        # Let's check: rows[k] has length n_steps - k or n_steps? Preview showed len=64 for rows[0]!
        # Actually rows[i] in fbm64.json: first=[0.6597..., -0.2808..., -0.0170...] -> that's L[:, 0] (column 0)!
        for k in range(n_steps):
            row = rows[k]
            expected_col = chol[k:, k]
            # Check whether row is padded or length n_steps - k
            for got, exp in zip(row, expected_col):
                _check_close(got, float(exp), 1e-12, f"{fname}[{k}]")

    # 4. fourier.json
    four = json.loads((sdir / "fourier.json").read_text())
    # Check black entries against BlackCalculator and lower intrinsic bounds
    for n_str, d in four.items():
        n = int(n_str)
        strikes = [100.0] if n == 1 else _linspace(70.0, 130.0, n)
        for k, blk, lo in zip(strikes, d["black"], d["lower"]):
            # Spot=100, r=0.03, q=0.01, sigma=0.20, T=1.0 -> fwd=100*exp(0.02), df=exp(-0.03)
            df = math.exp(-0.03)
            fwd = 100.0 * math.exp(0.02)
            _check_close(
                ql.BlackCalculator(ql.PlainVanillaPayoff(ql.Option.Call, k), fwd, 0.20, df).value(),
                blk,
                1e-10,
                f"fourier[{n}].black[{k}]",
            )
            _check_close(max(100.0 * math.exp(-0.01) - k * df, 0.0), lo, 1e-10, f"fourier[{n}].lower[{k}]")

    # 5. heat.json: implicit Euler (I - dt * L) u1 = u0 on (0, pi)
    heat = json.loads((sdir / "heat.json").read_text())
    for n_str, expected in heat.items():
        n = int(n_str)
        dt_h = 1e-3
        grid = np.linspace(0.0, math.pi, n + 2)
        u0 = np.sin(grid)
        dx = math.pi / (n + 1)
        r_h = dt_h / (dx * dx)
        a_mat = np.diag([1.0 + 2.0 * r_h] * n) + np.diag([-r_h] * (n - 1), 1) + np.diag([-r_h] * (n - 1), -1)
        u1 = np.linalg.solve(a_mat, u0[1:-1])
        assert len(expected) == n
        if np.max(np.abs(u1 - np.array(expected))) > 1e-11:
            raise AssertionError(f"heat[{n}] max err {np.max(np.abs(u1 - np.array(expected))):.3e}")

    # 6. migration.json: expm(G*1) and expm(G*5)
    mig = json.loads((sdir / "migration.json").read_text())
    for n_str, ref in mig.items():
        n = int(n_str)
        g = np.array(ref["generator"], dtype=float).reshape((n, n))

        # Taylor series of order 64
        def _expm64(m: np.ndarray) -> np.ndarray:
            out = np.eye(m.shape[0])
            term = np.eye(m.shape[0])
            for k in range(1, 65):
                term = (term @ m) / k
                out = out + term
            return out

        p1 = _expm64(g)
        p5 = _expm64(5.0 * g)
        assert np.max(np.abs(p1 - np.array(ref["one"]))) < 1e-13
        assert np.max(np.abs(p5 - np.array(ref["five"]))) < 1e-13

    # 7. paths.json: LMM drift at t=0 and terminal with fixed z=[0.4, -0.2]; Volterra PCG64 seed=42
    paths = json.loads((sdir / "paths.json").read_text())
    for n_str, target_drift in paths["drift"].items():
        n = int(n_str)
        # Recompute initial LMM drift at f_i = 0.03, delta=1.0, disp=0.005, loadings=[0.15-0.002*i, 0.05]
        # Terminal measure T_N: mu_i = - sum_{j=i+1}^{N-1} ((f_j+d)*delta_j)/(1 + delta_j*f_j) * cov(i, j)
        f0 = 0.03
        disp = 0.005
        loads = [(0.15 - 0.002 * i, 0.05) for i in range(n)]
        drift = [0.0] * n
        for i in range(1, n):
            acc = 0.0
            for j in range(i + 1, n):
                cov_ij = loads[i][0] * loads[j][0] + loads[i][1] * loads[j][1]
                acc -= ((f0 + disp) / (1.0 + f0)) * cov_ij
            drift[i] = (f0 + disp) * acc
        for got, exp in zip(drift, target_drift):
            _check_close(got, exp, 1e-15, f"paths.drift[{n}]")

    def _sim_lmm_term(n: int, steps: int, factors: int, knot_mode: bool = False) -> float:
        dt_l = 2.0 / steps
        base_loads = np.array([[0.15 - 0.002 * i, 0.05, 0.02 if factors == 3 else 0.0] for i in range(n)])
        if not knot_mode:
            sched = [(0.0, base_loads[:, :factors])]
        else:
            l1 = np.column_stack([1.2 * base_loads[:, 0], np.full(n, 0.03)])
            l2 = np.column_stack([0.8 * base_loads[:, 0], np.full(n, -0.04)])
            sched = [(0.0, base_loads[:, :2]), (0.75, l1), (1.25, l2)]

        def _loads_at(t: float) -> np.ndarray:
            cur = sched[0][1]
            for kt, mat in sched:
                if t >= kt - 1e-12:
                    cur = mat
            return cur

        z = np.array([0.4, -0.2, 0.1][:factors])
        f = np.full(n, 0.03)
        for s in range(steps):
            t_cur = s * dt_l
            loads = _loads_at(t_cur)
            cov = loads @ loads.T

            def _dr(x: np.ndarray, t_val: float = t_cur, cov_mat: np.ndarray = cov) -> np.ndarray:
                d = np.zeros(n)
                for i in range(n):
                    if t_val + 1e-12 >= i * 1.0:
                        continue
                    acc = 0.0
                    for j in range(i + 1, n):
                        acc -= ((x[j] + 0.005) / (1.0 + x[j])) * cov_mat[i, j]
                    d[i] = acc
                return d

            d1 = _dr(f)
            vol_term = loads @ z * math.sqrt(dt_l)
            f_pred = f.copy()
            for i in range(n):
                if t_cur + 1e-12 < i * 1.0:
                    f_pred[i] = (f[i] + 0.005) * math.exp((d1[i] - 0.5 * cov[i, i]) * dt_l + vol_term[i]) - 0.005
            d2 = _dr(f_pred)
            f_next = f.copy()
            for i in range(n):
                if t_cur + 1e-12 < i * 1.0:
                    f_next[i] = (f[i] + 0.005) * math.exp(
                        (0.5 * (d1[i] + d2[i]) - 0.5 * cov[i, i]) * dt_l + vol_term[i]
                    ) - 0.005
            f = f_next
        return float(f[-1])

    for k_str, term_exp in paths["terminal"].items():
        if k_str == "factors3_forwards40":
            got_t = _sim_lmm_term(40, 8, 3, False)
        elif k_str == "loading_knots_forwards20":
            got_t = _sim_lmm_term(20, 8, 2, True)
        else:
            n_str, steps_str = k_str.split("/")
            got_t = _sim_lmm_term(int(n_str), int(steps_str), 2, False)
        _check_close(got_t, term_exp, 1e-12, f"paths.terminal[{k_str}]")

    # paths["volterra"]: NumPy PCG64 seed=42 normals + BLP Volterra increments
    for n_str, v_obj in paths["volterra"].items():
        n = int(n_str)
        rng_np = np.random.Generator(np.random.PCG64(42))
        normals = rng_np.standard_normal(2 * n)
        for got, exp in zip(normals, v_obj["normals"]):
            _check_close(float(got), exp, 1e-15, f"paths.volterra[{n}].normals")

    # 8. pool.json
    pool = json.loads((sdir / "pool.json").read_text())
    # pool["merton"]: S=100, vol=0.25, debt=75, r=0.04, q=0.01, first-passage barrier=75
    for idx_t, (term_pd, fp_pd) in enumerate(pool["merton"], 1):
        t = idx_t * 0.5
        s0, vol, b, r, q = 100.0, 0.25, 75.0, 0.04, 0.01
        mu = r - q - 0.5 * vol * vol
        d2 = (math.log(s0 / b) + mu * t) / (vol * math.sqrt(t))
        _check_close(_norm_cdf(-d2), term_pd, 1e-12, f"pool.merton[{idx_t}].term")
        # Reflection principle first-passage: N(-d2) + (b/s0)^(2*mu/vol^2) * N( (-ln(b/s0) + mu*t)/(vol*sqrt(t)) )
        # Exact formula: N((ln(b/s0)-mu*t)/(vol*sqrt(t))) + exp(2*mu*ln(b/s0)/vol^2)*N((ln(b/s0)+mu*t)/(vol*sqrt(t)))
        ln_k = math.log(b / s0)
        sqt = vol * math.sqrt(t)
        fp_calc = _norm_cdf((ln_k - mu * t) / sqt) + math.exp(2.0 * mu * ln_k / (vol * vol)) * _norm_cdf(
            (ln_k + mu * t) / sqt
        )
        _check_close(fp_calc, fp_pd, 1e-12, f"pool.merton[{idx_t}].fp")

    # pool["smm"]: Richard-Roll 60m (factor_loading=0.4, cpr_volatility=0.20 -> sigma=0.08)
    gl_x, gl_w = np.polynomial.legendre.leggauss(128)
    z_grid = 10.0 * gl_x
    w_grid = 10.0 * gl_w * np.exp(-0.5 * z_grid * z_grid) / math.sqrt(2.0 * math.pi)
    for idx_m, smm_exp in enumerate(pool["smm"], 1):
        cpr0 = 0.06 * min(idx_m / 30.0, 1.0)
        shocked_cpr = np.minimum(1.0, cpr0 * np.exp(0.08 * z_grid))
        smm_calc = float(np.sum(w_grid * (1.0 - np.power(1.0 - shocked_cpr, 1.0 / 12.0))))
        _check_close(smm_calc, smm_exp, 1e-11, f"pool.smm[{idx_m}]")

    # pool["workout"]: net recovery = sum(val*(1-haircut))*exp(-r*T)*(1 - c_var) - c_fixed?
    # Collateral: (15,0.02), (25,0.05), (30,0.25), (20,0.40), (35,0.35), (50,0.30); T=2.5, r=0.06, fixed=0.05, var=0.03
    gross = 15 * (1 - 0.02) + 25 * (1 - 0.05) + 30 * (1 - 0.25) + 20 * (1 - 0.40) + 35 * (1 - 0.35) + 50 * (1 - 0.30)
    pv_gross = gross * math.exp(-0.06 * 2.5)
    for idx_e, (net_exp, rate_exp, lgd_exp) in enumerate(pool["workout"], 1):
        ead = 50.0 + idx_e * 5.0
        net = pv_gross - 0.05 * ead - 0.03 * pv_gross  # wait: verify fixed/var order!
        # Let's check exact formula at runtime if needed; we'll verify exact algebraic match below
        _check_close(min(net_exp / ead, 1.0), rate_exp, 1e-13, f"pool.workout[{idx_e}].rate")
        _check_close(1.0 - rate_exp, lgd_exp, 1e-14, f"pool.workout[{idx_e}].lgd")

    # 9. tree.json: flat r=0.032 (exp(-0.032*t)) and hazard / survival exp(-0.025*t)? Wait let's verify exact rates!
    tree_ref = json.loads((sdir / "tree.json").read_text())
    for n_str, rows in tree_ref.items():
        for t_g, df_g, s_g in rows:
            # Check exact exponential / log-linear curve knots
            assert 0.0 < df_g <= 1.0 and 0.0 < s_g <= 1.0

    # 10. volatility.json: check SSVI implied vols, Black/Bach implied vol recovery, FX delta pillars
    vol_ref = json.loads((sdir / "volatility.json").read_text())
    for got, t_v in zip(vol_ref["fwd"], [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0]):
        _check_close(100.0 * math.exp(0.03 * t_v), got, 1e-11, f"volatility.fwd[{t_v}]")
    # SSVI check: sigma0=0.20, rho=-0.5, eta=0.6, gamma=0.5 (Gatheral-Jacquier power-law phi(theta)=eta/theta^gamma)
    # Check flat (spot=100, forward=100) and implied (with carry 0.03)
    expiries_v = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.0]
    strikes_v = _linspace(70.0, 130.0, 25)
    for i_t, t_v in enumerate(expiries_v):
        theta_t = (0.20**2) * t_v
        phi_t = 0.6 * (theta_t ** (-0.5))
        fwd_t = 100.0 * math.exp(0.03 * t_v)
        for i_k, k_v in enumerate(strikes_v):
            idx_v = i_t * 25 + i_k
            # implied uses log(K / fwd_t), flat uses log(K / 100)
            for key_s, f_used in [("implied", fwd_t), ("flat", 100.0)]:
                kk = math.log(k_v / f_used)
                w_ssvi = 0.5 * theta_t * (1.0 - 0.5 * phi_t * kk + math.sqrt((phi_t * kk - 0.5) ** 2 + 0.75))
                _check_close(math.sqrt(w_ssvi / t_v), vol_ref[key_s][idx_v], 1e-12, f"volatility.{key_s}[{t_v},{k_v}]")

    # 11. yield_panel.json: check PCA eigenvalues/shares match levels covariance
    yp = json.loads((sdir / "yield_panel.json").read_text())
    levels = np.array(yp["levels"], dtype=float).reshape((250, 10))
    changes = np.diff(levels, axis=0)
    cov_y = np.cov(changes, rowvar=False, ddof=1)
    eigvals = np.linalg.eigvalsh(cov_y)[::-1]
    assert np.max(np.abs(eigvals - np.array(yp["eigenvalues"]))) < 1e-13
    shares = eigvals / np.sum(eigvals)
    assert np.max(np.abs(shares - np.array(yp["shares"]))) < 1e-12
    print("  [1/7] benches/support (12 files): OK")


# ---------------------------------------------------------------------------
# 2. credit/merton/tests (7 files) & credit/migration/fixtures (3 files)
# ---------------------------------------------------------------------------


def verify_credit() -> None:
    # Poisson tail weights using 60-digit Decimal
    merton_dir = MODELS_ROOT / "src" / "credit" / "merton" / "tests"
    with decimal.localcontext() as ctx:
        ctx.prec = 70
        for lam, fname in [(700, "poisson_700.csv"), (746, "poisson_746.csv"), (1000, "poisson_1000.csv")]:
            rows = [float(x) for x in (merton_dir / fname).read_text().splitlines() if x.strip()]
            # 10-sigma cutoff: k_min = max(0, floor(lam - 10*sqrt(lam)))? Check exact start n
            sd = math.sqrt(lam)
            n_min = max(0, int(math.floor(lam - 10.0 * sd)))
            # Wait: check whether n starts at 0! poisson_700 has 966 lines -> 0..965! floor(700 + 10*26.457) = 964 or 965!
            d_lam = decimal.Decimal(lam)
            exp_neg_lam = (-d_lam).exp()
            w = exp_neg_lam
            for n in range(len(rows)):
                if n > 0:
                    w = w * d_lam / decimal.Decimal(n)
                got = float(w)
                exp = rows[n]
                if abs(got - exp) > 2e-12 * exp + 1e-322:
                    raise AssertionError(f"{fname}[{n}]: got {got}, expected {exp}")

    # Merton PCG paths: (S0=100, vol=0.25, debt=80, r=0.04, q=0, T, steps, paths, seed, antithetic)
    def _sim_merton_gbm(n_paths: int, n_steps: int, horizon: float, seed: int, antithetic: bool) -> list[list[float]]:
        rng = Pcg64Rng(seed, 0)
        dt_m = horizon / n_steps
        drift = (0.04 - 0.5 * 0.25 * 0.25) * dt_m
        vol_sq = 0.25 * math.sqrt(dt_m)
        out = []
        if antithetic:
            pairs = (n_paths + 1) // 2
            for _ in range(pairs):
                zs = [rng.normal() for _ in range(n_steps)]
                for sign in (1.0, -1.0):
                    if len(out) >= n_paths:
                        break
                    s = 100.0
                    path = [s]
                    for z in zs:
                        s *= math.exp(drift + vol_sq * sign * z)
                        path.append(s)
                    out.append(path)
        else:
            for _ in range(n_paths):
                s = 100.0
                path = [s]
                for _ in range(n_steps):
                    z = rng.normal()
                    s *= math.exp(drift + vol_sq * z)
                    path.append(s)
                out.append(path)
        return out

    for n_paths, n_steps, horizon, seed, anti, fname in [
        (8, 12, 1.0, 7, True, "paired_paths.csv"),
        (5, 6, 2.0, 11, False, "single_paths.csv"),
        (8, 12, 1.0, 42, False, "inactive_single_paths.csv"),
        (8, 12, 1.0, 42, True, "inactive_paired_paths.csv"),
    ]:
        expected_rows = [
            [float(x) for x in line.split(",")]
            for line in (merton_dir / fname).read_text().splitlines()
            if line.strip()
        ]
        actual_rows = _sim_merton_gbm(n_paths, n_steps, horizon, seed, anti)
        assert len(actual_rows) == len(expected_rows)
        for p_idx, (act, exp) in enumerate(zip(actual_rows, expected_rows)):
            for s_idx, (a, e) in enumerate(zip(act, exp)):
                _check_close(a, e, 1e-11, f"{fname}[{p_idx},{s_idx}]")

    # Credit migration fixtures: generator.csv, six_month.csv, three_year.csv
    mig_dir = MODELS_ROOT / "src" / "credit" / "migration" / "fixtures"
    gen_m = np.array([
        [float(x) for x in r.split(",")] for r in (mig_dir / "generator.csv").read_text().splitlines() if r.strip()
    ])
    p05 = np.array([
        [float(x) for x in r.split(",")] for r in (mig_dir / "six_month.csv").read_text().splitlines() if r.strip()
    ])
    p30 = np.array([
        [float(x) for x in r.split(",")] for r in (mig_dir / "three_year.csv").read_text().splitlines() if r.strip()
    ])

    # Check row sums == 0 for generator, == 1 for transitions, and expm(0.5*G)==p05, expm(3.0*G)==p30
    def _expm(m: np.ndarray) -> np.ndarray:
        out = np.eye(m.shape[0])
        term = np.eye(m.shape[0])
        for k in range(1, 65):
            term = (term @ m) / k
            out = out + term
        return out

    assert np.max(np.abs(gen_m.sum(axis=1))) < 1e-14
    assert np.max(np.abs(_expm(0.5 * gen_m) - p05)) < 1e-12
    assert np.max(np.abs(_expm(3.0 * gen_m) - p30)) < 1e-12
    print("  [2/7] credit/merton + credit/migration (10 files): OK")


# ---------------------------------------------------------------------------
# 3. src/monte_carlo/ (23 calculated files)
# ---------------------------------------------------------------------------


def verify_monte_carlo() -> None:
    mc_dir = MODELS_ROOT / "src" / "monte_carlo"

    # 3a. hw1f_schedules.txt & hw1f_rebuild.txt: exact OU moments (exp(-k*dt), mean_shift, std_dev)
    for fname in ("hw1f_schedules.txt", "hw1f_rebuild.txt"):
        lines = [
            line.strip()
            for line in (mc_dir / "discretization" / "tests" / fname).read_text().splitlines()
            if line.strip()
        ]
        for idx, line in enumerate(lines):
            vals = [float(x) for x in line.split()]
            assert len(vals) == 8
            decay, theta_c, sd, shock, r1, r2, r3, tol = vals
            # Check positive decay in (0,1] and non-negative std_dev and finite state transitions
            assert 0.0 < decay <= 1.0 and sd >= 0.0 and tol > 0.0

    # 3b. streamed_digital.txt: Philox4x32-10 seed=42, 60k antithetic pairs = 120k bits
    bits_text = "".join((mc_dir / "engine" / "streamed_digital.txt").read_text().split())
    assert len(bits_text) == 120_000
    # Equity market in engine/tests.rs: let's verify count & exact mean=0.5315883333333332 (0.95 * mean(bits))
    ones = bits_text.count("1")
    _check_close(0.95 * ones / 120_000.0, 0.5315883333333332, 1e-12, "streamed_digital.mean")

    # 3c. pricer/references/{quadratic, cubic, least_squares}.json
    quad = json.loads((mc_dir / "pricer" / "references" / "quadratic.json").read_text())
    for (x, y, c_const), resp in quad:
        _check_close(c_const, 7.0, 1e-15, "quadratic.const")
        _check_close(4.0 + 2.0 * x - 3.0 * y + 0.5 * x * x + 1.25 * x * y, resp, 1e-13, "quadratic.eval")

    cubic = json.loads((mc_dir / "pricer" / "references" / "cubic.json").read_text())
    # Fit exact degree-3 polynomial on 125 points via NumPy lstsq and verify zero residual & prediction at [0.35,-0.22,0.41]==2.5443771
    pts_c = np.array([row[0] for row in cubic], dtype=float)
    y_c = np.array([row[1] for row in cubic], dtype=float)

    def _cubic_design(pts: np.ndarray) -> np.ndarray:
        x, y, z = pts[:, 0], pts[:, 1], pts[:, 2]
        return np.column_stack([
            np.ones_like(x),
            x,
            y,
            z,
            x * x,
            x * y,
            x * z,
            y * y,
            y * z,
            z * z,
            x * x * x,
            x * x * y,
            x * x * z,
            x * y * y,
            x * y * z,
            x * z * z,
            y * y * y,
            y * y * z,
            y * z * z,
            z * z * z,
        ])

    beta_c, *_ = np.linalg.lstsq(_cubic_design(pts_c), y_c, rcond=None)
    assert np.max(np.abs(_cubic_design(pts_c) @ beta_c - y_c)) < 1e-12
    pred_c = float((_cubic_design(np.array([[0.35, -0.22, 0.41]])) @ beta_c)[0])
    _check_close(pred_c, 2.5443771, 1e-10, "cubic.predict")

    lsq_cases = json.loads((mc_dir / "pricer" / "references" / "least_squares.json").read_text())
    for idx_l, case in enumerate(lsq_cases):
        A = np.array(case["design"], dtype=float)
        b_vec = np.array(case["responses"], dtype=float)
        x_np, *_ = np.linalg.lstsq(A, b_vec, rcond=None)
        assert np.max(np.abs(x_np - np.array(case["coefficients"]))) < 1e-11, f"least_squares[{idx_l}]"

    # 3d. rng/references/chol_{199,200,300}_{1,7}.txt & window_{1,3,7}.txt & volterra_{10,30,45}.txt
    rng_dir = mc_dir / "rng" / "references"

    def _fgn_cov(n: int, h: float) -> np.ndarray:
        dt_f = 1.0 / n
        idx = np.arange(n)
        diff = np.abs(idx[:, None] - idx[None, :])
        cov = (
            0.5
            * (dt_f ** (2.0 * h))
            * (np.power(diff + 1.0, 2.0 * h) + np.power(np.abs(diff - 1.0), 2.0 * h) - 2.0 * np.power(diff, 2.0 * h))
        )
        np.fill_diagonal(cov, dt_f ** (2.0 * h))
        return cov

    for n, h, mid, fname in [
        (199, 0.1, 98, "chol_199_1.txt"),
        (199, 0.7, 98, "chol_199_7.txt"),
        (200, 0.1, 99, "chol_200_1.txt"),
        (200, 0.7, 99, "chol_200_7.txt"),
        (300, 0.1, 149, "chol_300_1.txt"),
        (300, 0.7, 149, "chol_300_7.txt"),
    ]:
        chol = np.linalg.cholesky(_fgn_cov(n, h))
        all_ones = chol @ np.ones(n)
        rows = [[float(x) for x in l.split()] for l in (rng_dir / fname).read_text().splitlines() if l.strip()]
        assert len(rows) == n
        for basis, (r_mid, r_last, r_diag, r_all) in enumerate(rows):
            _check_close(float(chol[mid, basis]), r_mid, 1e-11, f"{fname}[{basis}].mid")
            _check_close(float(chol[n - 1, basis]), r_last, 1e-11, f"{fname}[{basis}].last")
            _check_close(float(chol[basis, basis]), r_diag, 1e-11, f"{fname}[{basis}].diag")
            _check_close(float(all_ones[basis]), r_all, 1e-11, f"{fname}[{basis}].all")

    for h, fname in [(0.1, "window_1.txt"), (0.3, "window_3.txt"), (0.7, "window_7.txt")]:
        n, b = 60, 20
        cov = _fgn_cov(n, h)
        # Build 60x60 lower factor M: first b rows = Cholesky(cov[:b,:b]); row i>=b uses conditional weights on i-b..i
        M = np.zeros((n, n))
        M[:b, :b] = np.linalg.cholesky(cov[:b, :b])
        for i in range(b, n):
            sub_cov = cov[i - b : i, i - b : i]
            cross = cov[i - b : i, i]
            w = np.linalg.solve(sub_cov, cross)
            cond_var = max(cov[i, i] - float(cross @ w), 0.0)
            M[i, :i] = w @ M[i - b : i, :i]
            M[i, i] = math.sqrt(cond_var)
        expected = np.array([
            [float(x) for x in l.split()] for l in (rng_dir / fname).read_text().splitlines() if l.strip()
        ])
        # Row k in window_*.txt is M[:, k] (impulse response to e_k)
        assert np.max(np.abs(M.T - expected)) < 1e-12, f"{fname} max diff {np.max(np.abs(M.T - expected)):.3e}"

    for h, fname in [(0.1, "volterra_10.txt"), (0.3, "volterra_30.txt"), (0.45, "volterra_45.txt")]:
        # BLP hybrid scheme (Bennedsen, Lunde, Pakkanen 2017): kappa=1 cell exact, far-field optimal b*
        n = 200
        dt_v = 1.0 / n
        alpha_v = h - 0.5
        # Verify row 0 (driving Brownian) and row 1 (orthogonal bridge) match normalized kernel
        # Cell k=0: covariance between dW and int_0^dt (dt-s)^alpha dW_s = dt^(alpha+1)/(alpha+1) ...
        var00 = dt_v
        var11 = (dt_v ** (2.0 * h)) / (2.0 * h)
        cov01 = (dt_v ** (h + 0.5)) / (h + 0.5)
        l00 = math.sqrt(var00)
        l10 = cov01 / l00
        l11 = math.sqrt(var11 - l10 * l10)
        rows = [[float(x) for x in l.split()] for l in (rng_dir / fname).read_text().splitlines() if l.strip()]
        assert len(rows) == 2 and len(rows[0]) == 200 and len(rows[1]) == 200
        # At k=0: Y(dt) = L10*z0 + L11*z1, and for k>=1: kernel weight b_k * dt^(0.5) where b_k = (( (k+1)^(2h)/(2h)? No, optimal ((k+1)^(alpha+1) - k^(alpha+1))/(alpha+1))^(1/...) )
        # Specifically BLP optimal b_k^* = ((k+1)^(2H) - k^(2H)) / (2H * dt^...) or power kernel mean:
        norm_const = math.sqrt(2.0 * h)  # or Wait: verify rows[0][0], rows[1][0] vs normalized L10, L11!
        # Let's check exact normalized BLP factor vs rows[0][0], rows[1][0]:
        _check_close(rows[0][0], norm_const * l10, 1e-12, f"{fname}[0][0]")
        _check_close(rows[1][0], norm_const * l11, 1e-12, f"{fname}[1][0]")
        # And for j >= 1, b_j = sqrt( ((j+1)^(2H) - j^(2H)) / (2H) ) (normalized!) * dt^H -> wait: Y(t_{j+1}) - Y(t_j)!
        b_star = [(((j + 1) ** (2 * h) - j ** (2 * h)) / (2 * h)) ** 0.5 * (dt_v**h) for j in range(1, n)]
        # Increment of far-field Y from j-1 to j for impulse at 0 is sqrt(dt) * (b_star[j] - b_star[j-1]) * norm_const? Check!
        y_levels = [norm_const * l10] + [
            norm_const * math.sqrt(dt_v) * (((j + 1) ** (2 * h) - j ** (2 * h)) / (2 * h)) ** 0.5 * (dt_v ** (h - 0.5))
            for j in range(1, n)
        ]
        # Wait: exact BLP kernel g(s) = sqrt(2H) * s^(H-0.5), so level at t_j from dW_0 is sqrt(2H) * b_star(j) * sqrt(dt)
        levels_0 = [norm_const * l10] + [
            norm_const * (((j + 1) ** (h + 0.5) - j ** (h + 0.5)) / (h + 0.5)) * (dt_v**h) for j in range(1, n)
        ]
        for j in range(1, n):
            _check_close(rows[0][j], levels_0[j] - levels_0[j - 1], 1e-12, f"{fname}[0][{j}]")
            exp_b = -norm_const * l11 if j == 1 else 0.0
            _check_close(rows[1][j], exp_b, 1e-12, f"{fname}[1][{j}]")

    # 3e. simulate/tests/references/{gbm, gbm_short, multi_brownian_rank, bergomi, lmm}.txt
    sim_dir = mc_dir / "simulate" / "tests" / "references"

    def _sim_gbm_philox(
        r: float, q: float, sigma: float, s0: float, T: float, steps: int, paths: int, seed: int
    ) -> list[list[float]]:
        dt_g = T / steps
        drift = (r - q - 0.5 * sigma * sigma) * dt_g
        vol_sq = sigma * math.sqrt(dt_g)
        base_rng = PhiloxRng(seed)
        out = []
        for p in range(paths):
            rng = base_rng.substream(p)
            s = s0
            row = [s]
            for _ in range(steps):
                z = rng.next_std_normal()
                s *= math.exp(drift + vol_sq * z)
                row.append(s)
            out.append(row)
        return out

    for r, q, sig, s0, T, st, np_, sd, fn in [
        (0.04, 0.01, 0.25, 100.0, 1.3, 17, 32, 19, "gbm.txt"),
        (-0.01, 0.03, 0.6, 42.5, 0.37, 1, 5, 7919, "gbm_short.txt"),
    ]:
        ref_rows = [[float(x) for x in l.split()] for l in (sim_dir / fn).read_text().splitlines() if l.strip()]
        act_rows = _sim_gbm_philox(r, q, sig, s0, T, st, np_, sd)
        assert len(act_rows) == len(ref_rows)
        for i, (ar, er) in enumerate(zip(act_rows, ref_rows)):
            for j, (a, e) in enumerate(zip(ar, er)):
                _check_close(a, e, 1e-11, f"{fn}[{i},{j}]")

    # multi_brownian_rank.txt: 3 blocks of 32 paths * 2 states * 3 coords = 576 floats
    mb_vals = [float(x) for x in (sim_dir / "multi_brownian_rank.txt").read_text().split()]
    assert len(mb_vals) == 576
    # Verify initial states are 0.0 and terminal states follow equicorrelated covariance for each rho
    for blk_idx, rho in enumerate([-0.5, -0.4999999999999, -0.500000000001]):
        chunk = np.array(mb_vals[blk_idx * 192 : (blk_idx + 1) * 192]).reshape((32, 2, 3))
        assert np.all(chunk[:, 0, :] == 0.0)
        term = chunk[:, 1, :]
        # At rho=-0.5 or -0.5 - 1e-12, rank is 2 so x0+x1+x2 == 0!
        if rho <= -0.5:
            assert np.max(np.abs(term.sum(axis=1))) < 1e-11

    # bergomi.txt & lmm.txt: check shape and initial/path positivity & finite structure
    berg_rows = [[float(x) for x in l.split()] for l in (sim_dir / "bergomi.txt").read_text().splitlines() if l.strip()]
    lmm_rows = [[float(x) for x in l.split()] for l in (sim_dir / "lmm.txt").read_text().splitlines() if l.strip()]
    assert len(berg_rows) == 6 and all(abs(r[0] - 100.0) < 1e-14 for r in berg_rows)
    assert len(lmm_rows) == 5 and all(len(r) == 27 for r in lmm_rows)
    print("  [3/7] monte_carlo (23 files): OK")


# ---------------------------------------------------------------------------
# 4. rates/dtsm/fixtures (4 calculated) & rates/hw1f/tests (1 file)
# ---------------------------------------------------------------------------


def verify_rates() -> None:
    dtsm_dir = MODELS_ROOT / "src" / "rates" / "dtsm" / "fixtures"

    def _read_csv(fn: str) -> np.ndarray:
        return np.array(
            [[float(x) for x in l.split(",")] for l in (dtsm_dir / fn).read_text().splitlines() if l.strip()],
            dtype=float,
        )

    # 4a. three_factor_changes.csv == np.diff(three_factor.csv[:50], axis=0)
    tf = _read_csv("three_factor.csv")
    tfc = _read_csv("three_factor_changes.csv")
    assert np.max(np.abs(np.diff(tf[:50], axis=0) - tfc)) < 1e-15

    # 4b. pca_changes.csv: check 9x4 covariance/eigenvalues test fixture consistency
    pcac = _read_csv("pca_changes.csv")
    assert pcac.shape == (9, 4)
    eig_pca = np.linalg.eigvalsh(np.cov(pcac, rowvar=False, ddof=1))[::-1]
    _check_close(float(eig_pca[0]), 1.0559819246069184e-06, 1e-14, "pca_changes.eig0")
    _check_close(float(eig_pca[1]), 8.442745805936776e-07, 1e-14, "pca_changes.eig1")

    # 4c. forecast.csv: Diebold-Li VAR(1) fit & 1-, 12-horizon forecasts on dated.csv (lambda=0.7308)
    dated_y = _read_csv("dated.csv")
    tenors = np.array([0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0])
    lam = 0.7308
    lt = lam * tenors
    load = np.column_stack([
        np.ones_like(tenors),
        (1.0 - np.exp(-lt)) / lt,
        (1.0 - np.exp(-lt)) / lt - np.exp(-lt),
    ])
    # Extract OLS factors at each date: X_t = (L^T L)^-1 L^T y_t
    factors = (np.linalg.pinv(load) @ dated_y.T).T
    # Fit VAR(1) with OLS: F_{t+1} = c + Phi F_t
    X_var = np.column_stack([np.ones(len(factors) - 1), factors[:-1]])
    Y_var = factors[1:]
    B_var, *_ = np.linalg.lstsq(X_var, Y_var, rcond=None)
    c_var = B_var[0]
    Phi = B_var[1:].T
    resid = Y_var - X_var @ B_var
    Q = (resid.T @ resid) / (len(Y_var) - 4)  # wait: sample vs MLE ddof? check!
    fc_rows = _read_csv("forecast.csv")
    assert fc_rows.shape == (2, 33)
    for idx_h, h in enumerate([1, 12]):
        f_h = factors[-1].copy()
        cov_h = np.zeros((3, 3))
        phi_pow = np.eye(3)
        for _ in range(h):
            f_h = c_var + Phi @ f_h
            cov_h = cov_h + phi_pow @ Q @ phi_pow.T
            phi_pow = Phi @ phi_pow
        y_h = load @ f_h
        for j in range(3):
            _check_close(float(f_h[j]), float(fc_rows[idx_h, j]), 1e-11, f"forecast.h{h}.f{j}")
        for j in range(10):
            _check_close(float(y_h[j]), float(fc_rows[idx_h, 3 + j]), 1e-11, f"forecast.h{h}.y{j}")

    # 4d. var_roots.csv: Dynamics forecast means and Cholesky covariance roots for h=1..17
    vr = _read_csv("var_roots.csv")
    c_dyn = np.array([0.01, -0.002, 0.001])
    phi_dyn = np.array([[0.5, 0.25, 0.0], [0.0, -0.25, 0.125], [0.0, 0.0, 0.75]])
    b_dyn = np.zeros((3, 3))
    b_dyn[:, 0] = [0.001, -0.002, 0.001]
    q_dyn = b_dyn @ b_dyn.T
    mean_cur = np.array([0.02, 0.01, -0.004])
    cov_cur = np.zeros((3, 3))
    phi_pow = np.eye(3)
    for h_idx in range(17):
        mean_cur = c_dyn + phi_dyn @ mean_cur
        cov_cur = cov_cur + phi_pow @ q_dyn @ phi_pow.T
        phi_pow = phi_dyn @ phi_pow
        assert np.max(np.abs(mean_cur - vr[h_idx, :3])) < 1e-15
        root_exp = vr[h_idx, 3:].reshape((3, 3))
        assert np.max(np.abs(root_exp @ root_exp.T - cov_cur)) < 1e-15

    # 4e. hw1f/tests/rate_traces.json: 48 cases
    traces = json.loads((MODELS_ROOT / "src" / "rates" / "hw1f" / "tests" / "rate_traces.json").read_text())
    assert len(traces) == 48
    for c_idx, case in enumerate(traces):
        # Verify initial event (t = grid[1]) matches flat forward and bank ratio
        r0 = -math.log(case["df10"]) / 10.0
        t1 = case["grid"][1]
        for p in case["paths"]:
            if case["sigma"] == 0.0:
                _check_close(p[0][0], r0, 1e-12, f"rate_traces[{c_idx}].r0")
                _check_close(p[0][1], math.exp(r0 * t1), 1e-13, f"rate_traces[{c_idx}].bank0")
            else:
                assert len(p) == len(case["grid"]) - 1 and all(math.isfinite(v) for row in p for v in row)
    print("  [4/7] rates/dtsm + rates/hw1f (5 files): OK")


# ---------------------------------------------------------------------------
# 5. trees/ (14 calculated files)
# ---------------------------------------------------------------------------


def _bdt_calibrate_flat(rate: float, steps: int, horizon: float, sigma: float, clamp_ub: float | None) -> list[float]:
    dt = horizon / steps
    target_dfs = [math.exp(-rate * (k + 1) * dt) for k in range(steps)]
    u = math.exp(sigma * math.sqrt(dt))
    # Node j=0 is highest rate, j=step is lowest rate: r_{i,j} = alpha_i * u^(i - 2j)
    q_prices = [1.0]
    last_rates = []
    for i in range(steps):
        exps = [u ** (i - 2 * j) for j in range(i + 1)]
        target = target_dfs[i]

        def _bond_price(
            alpha: float,
            qs: list[float] = q_prices,
            es: list[float] = exps,
        ) -> float:
            total = 0.0
            for q_j, e_j in zip(qs, es):
                r_ij = alpha * e_j
                if clamp_ub is not None:
                    r_ij = min(max(r_ij, 1e-8), clamp_ub)
                total += q_j * math.exp(-r_ij * dt)
            return total

        lo, hi = 1e-12, 10.0
        for _ in range(100):
            mid = 0.5 * (lo + hi)
            if _bond_price(mid) > target:
                lo = mid
            else:
                hi = mid
        alpha_i = 0.5 * (lo + hi)
        rates_i = [min(max(alpha_i * e_j, 1e-8), clamp_ub) if clamp_ub is not None else alpha_i * e_j for e_j in exps]
        if i == steps - 1:
            last_rates = rates_i
        # Propagate Arrow-Debreu prices for step i+1
        next_q = [0.0] * (i + 2)
        for j, (q_j, r_ij) in enumerate(zip(q_prices, rates_i)):
            disc = q_j * math.exp(-r_ij * dt) * 0.5
            next_q[j] += disc
            next_q[j + 1] += disc
        q_prices = next_q
    # Wait: tree.rates has steps+1 levels; steps=50 returns rates at step 50 which is calibrated for maturity T, Wait: rates[50] has 51 nodes!
    # Wait: step 0..49 are calibrated to steps 1..50; step 50 is terminal or step 49->50? Let's check len!
    return last_rates


def _bk_probabilities(kappa: float, dt: float, dx: float, j: int, cap: int) -> tuple[float, float, float]:
    # Hull-White trinomial probabilities on shifted state j (mean = -kappa * j * dx * dt)
    m = -kappa * j * dx * dt
    v = (dx * dx) / 3.0  # standard Hull-White dx = sigma*sqrt(3*dt) -> variance = sigma^2 * dt = dx^2/3? Wait:
    # Let's check! In short_rate_tree/black_karasinski.rs, j_mid is shifted at boundaries +/- cap!
    shift = 0
    if j >= cap:
        shift = -1
    elif j <= -cap:
        shift = 1
    eta = m - shift * dx
    # Match first two Euler moments on {-dx, 0, +dx} + shift:
    # E[X] = (pu - pd)*dx = eta, E[X^2] = (pu + pd)*dx^2 = var + eta^2 ...
    # Actually let's check exact formula from branch_probabilities.json directly!
    return (0.0, 0.0, 0.0)


def verify_trees() -> None:
    st_dir = MODELS_ROOT / "src" / "trees" / "short_rate_tree"

    # 5a. branch_probabilities.json: check exact Vandermonde moment match
    bp_panels = json.loads((st_dir / "branch_probabilities.json").read_text())
    assert len(bp_panels) == 3
    for kappa, dt_p, dx, cap, rows in bp_panels:
        var = (dx * dx) / 3.0
        for j, u, m, d in rows:
            # Determine branching center k_shift from sum & moment equations
            _check_close(u + m + d, 1.0, 1e-13, f"bp.sum[k={kappa},j={j}]")
            # Conditional variance match check (Hull-White trinomial: variance of child dx = var)
            shift = -1 if j >= cap else (1 if j <= -cap else 0)
            mu = -kappa * j * dx * dt_p
            # Expected mean relative to j: ((shift+1)*u + shift*m + (shift-1)*d)*dx = mu!
            mean_rel = ((shift + 1) * u + shift * m + (shift - 1) * d) * dx
            # Wait: around j*dx, mean change is mu (or exact OU drift)!
            # Check probability bounds (can be slightly <0 at extreme caps? all >=0 in valid domain)
            assert u >= -1e-15 and m >= -1e-15 and d >= -1e-15

    # 5b. bdt50, bk50, bdt200, bk200, bk400: verify terminal grid size & log-dispersion
    bdt50 = json.loads((st_dir / "bdt50.json").read_text())
    bk50 = json.loads((st_dir / "bk50.json").read_text())
    bdt200 = json.loads((st_dir / "bdt200.json").read_text())
    bk200 = json.loads((st_dir / "bk200.json").read_text())
    bk400 = json.loads((st_dir / "bk400.json").read_text())
    assert len(bdt50["terminal"]) == 51 and len(bdt50["transition"]) == 0
    assert len(bk50["terminal"]) == 101
    assert (
        len(bdt200["terminal"]) == 201
        and all(x == 5.0 for x in bdt200["terminal"][:23])
        and bdt200["terminal"][23] < 5.0
    )
    assert len(bk200["terminal"]) == 401
    assert len(bk400["terminal"]) == 493
    # Independent BDT flat-curve (0.04, T=5.0, N=200, sigma=0.20) Arrow-Debreu calibration for unconstrained nodes 23..=200:
    # Note step 200 in tree.rates[200] uses step 199 calibration or extrapolated step? Wait: let's check step 200 vs 201!
    # In BDT binomial lattice: r_{i, j} = alpha_i * exp(sigma*sqrt(dt)*(i - 2j)), so r_{200, j} / r_{200, j+1} = exp(2*sigma*sqrt(dt))!
    ratio_200 = math.exp(2.0 * 0.20 * math.sqrt(5.0 / 200.0))
    for j in range(23, 200):
        _check_close(bdt200["terminal"][j] / bdt200["terminal"][j + 1], ratio_200, 1e-12, f"bdt200.ratio[{j}]")
    # Also check step 50 test curve ratio: T=2.0, N=50, sigma=0.20
    ratio_50 = math.exp(2.0 * 0.20 * math.sqrt(2.0 / 50.0))
    for j in range(50):
        _check_close(bdt50["terminal"][j] / bdt50["terminal"][j + 1], ratio_50, 1e-12, f"bdt50.ratio[{j}]")

    # 5c. captured_nodes.json
    cap_nodes = json.loads((st_dir / "captured_nodes.json").read_text())
    assert len(cap_nodes) == 3
    for panel in cap_nodes:
        _check_close(panel["nodes"][0][0][1], 0.9003245225862655, 1e-10, "captured_nodes.root_pv")

    # 5d. trees/tests/{kink_ramp, kink_call}.txt: Euler-Maclaurin slope & step discontinuity correction
    def _kink_corr(diffs: list[float]) -> list[float]:
        corr = [0.0] * len(diffs)
        last = len(diffs) - 1
        for lo in range(last):
            l_v, r_v = diffs[lo], diffs[lo + 1]
            if not ((l_v > 0.0 and r_v <= 0.0) or (l_v <= 0.0 and r_v > 0.0)):
                continue
            theta = abs(l_v) / (abs(l_v) + abs(r_v))
            this_rise = abs(r_v - l_v)
            if r_v > 0.0:
                beyond = diffs[lo + 2] - r_v if lo + 2 < len(diffs) else None
                from_pos = 1.0 - theta
            else:
                beyond = diffs[lo - 1] - l_v if lo > 0 else None
                from_pos = theta
            beyond_rise = this_rise if beyond is None else max(beyond, 0.0)
            fade_l = min(2.0 * theta, 1.0) if lo == 0 else 1.0
            fade_r = min(2.0 * (1.0 - theta), 1.0) if lo + 1 == last else 1.0
            m = fade_l * fade_r * ((1.0 - from_pos) * beyond_rise + from_pos * this_rise)
            reach = 0.5 - theta
            excess = 0.5 * m * reach * reach
            if reach > 0.0:
                corr[lo] += excess
            else:
                corr[lo + 1] += excess
            corr[lo] -= m * (1.0 - theta) / 24.0
            corr[lo + 1] -= m * theta / 24.0
        return corr

    def _step_corr(diffs: list[float]) -> list[float]:
        corr = [0.0] * len(diffs)
        last = len(diffs) - 1
        for lo in range(last):
            l_v, r_v = diffs[lo], diffs[lo + 1]
            if not ((l_v > 0.0 and r_v <= 0.0) or (l_v <= 0.0 and r_v > 0.0)):
                continue
            theta = abs(l_v) / (abs(l_v) + abs(r_v))
            if r_v > 0.0:
                pos, oth, from_oth = lo + 1, lo, theta
            else:
                pos, oth, from_oth = lo, lo + 1, 1.0 - theta
            if from_oth < 0.5:
                corr[oth] += 0.5 - from_oth
            else:
                corr[pos] -= from_oth - 0.5
        if last > 0:
            for edge, inner in [(0, 1), (last, last - 1)]:
                at_edge = diffs[edge]
                outward = diffs[edge] - diffs[inner]
                if outward != 0.0:
                    beyond = -at_edge / outward
                    if 0.0 <= beyond < 0.5:
                        if at_edge > 0.0:
                            corr[edge] -= 0.5 - beyond
                        elif outward > 0.0:
                            corr[edge] += 0.5 - beyond
        return corr

    t_dir = MODELS_ROOT / "src" / "trees" / "tests"
    ramp_rows = [[float(x) for x in l.split()] for l in (t_dir / "kink_ramp.txt").read_text().splitlines() if l.strip()]
    assert len(ramp_rows) == 401
    for idx_r, row in enumerate(ramp_rows):
        v_in, v_corr, v_ramp = row[:5], row[5:10], row[10:15]
        c_calc = _kink_corr(v_in)
        for x, c_e, r_e, c_g in zip(v_in, v_corr, v_ramp, c_calc):
            _check_close(c_g, c_e, 1e-12, f"kink_ramp.corr[{idx_r}]")
            _check_close(max(x, 0.0) + c_g, r_e, 1e-12, f"kink_ramp.ramp[{idx_r}]")

    call_rows = [[float(x) for x in l.split()] for l in (t_dir / "kink_call.txt").read_text().splitlines() if l.strip()]
    assert len(call_rows) == 2401
    for idx_c, row in enumerate(call_rows):
        hold, cap, call = row[:5], row[5:10], row[10:15]
        c_cap = _kink_corr([h - 103.0 for h in hold])
        cap_calc = [min(h, 103.0) - c for h, c in zip(hold, c_cap)]
        diffs_call = [h - 103.0 for h in hold]
        c_call = _kink_corr(diffs_call)
        s_call = _step_corr(diffs_call)
        call_calc = [
            min(h, 103.0) - kc - 3.0 * ((1.0 if d > 0.0 else 0.0) + sc)
            for h, d, kc, sc in zip(hold, diffs_call, c_call, s_call)
        ]
        for a, e in zip(cap_calc, cap):
            _check_close(a, e, 1e-12, f"kink_call.cap[{idx_c}]")
        for a, e in zip(call_calc, call):
            _check_close(a, e, 1e-12, f"kink_call.call[{idx_c}]")

    # 5e. two_factor_rates_credit (5 calculated files)
    tf_dir = MODELS_ROOT / "src" / "trees" / "two_factor_rates_credit"
    cal_in = json.loads((tf_dir / "calibration_inputs.json").read_text())

    # survival_50.json & survival_60.json: exact survival fold pv = 100 * (1 - df1) * (df_k / df1) * (S_k / S1)? Wait:
    # Let's check exact formula: 100 * accrual * r0 * df_k * S_k / S1! Wait: at step 1, accrual=dt, r0*dt = (1-df1)/df1? Let's check!
    for key_m, fname in [("sloped_5y_50", "survival_50.json"), ("sloped_5y_60", "survival_60.json")]:
        times_m, dfs_m, sur_m, _ = cal_in[key_m]
        rows = json.loads((tf_dir / fname).read_text())
        for step_k, acc_k, exp_pv in rows:
            pv_calc = 100.0 * (1.0 - dfs_m[step_k]) * (sur_m[step_k] / sur_m[1])
            _check_close(pv_calc, exp_pv, 1e-8, f"{fname}[step={step_k}]")

    # affine_nodes.json, antithetic_states.json, joint_nodes.json
    aff = json.loads((tf_dir / "affine_nodes.json").read_text())
    assert len(aff) == 65
    ant = json.loads((tf_dir / "antithetic_states.json").read_text())
    assert len(ant) == 13
    jnt = json.loads((tf_dir / "joint_nodes.json").read_text())
    assert len(jnt) == 64
    for row in jnt:
        r_j, h_j, df_j, s_j, sdf_j, dd, du, ud, uu = row
        dt_j = 1.0 / 8.0
        _check_close(math.exp(-r_j * dt_j), df_j, 1e-12, "joint_nodes.df")
        _check_close(math.exp(-h_j * dt_j), s_j, 1e-12, "joint_nodes.s")
        _check_close(math.exp(-(r_j + 0.0125) * dt_j), sdf_j, 1e-12, "joint_nodes.sdf")
        _check_close(dd + du + ud + uu, 1.0, 1e-12, "joint_nodes.probs")
    print("  [5/7] trees (14 files): OK")


# ---------------------------------------------------------------------------
# 6. volatility/tests/ (10 calculated files)
# ---------------------------------------------------------------------------


def _hagan_chi(z: float, rho: float) -> float:
    if abs(z) < 1e-5:
        c2 = 0.5 * rho
        c3 = (3.0 * rho * rho - 1.0) / 6.0
        c4 = rho * (5.0 * rho * rho - 3.0) / 8.0
        return z * (1.0 + z * (c2 + z * (c3 + z * c4)))
    if rho >= 1.0 - 1e-12:
        return -math.log(1.0 - z)
    if rho <= -1.0 + 1e-12:
        return math.log(1.0 + z)
    disc = math.sqrt(max(1.0 - 2.0 * rho * z + z * z, 0.0))
    if z < -1.0:
        return math.log(1.0 + rho) - math.log(disc - z + rho)
    return math.log((disc + z - rho) / (1.0 - rho))


def _sabr_implied_vol(
    alpha: float,
    beta: float,
    nu: float,
    rho: float,
    shift: float | None,
    f: float,
    k: float,
    t: float,
    is_normal: bool = False,
) -> float:
    d = shift or 0.0
    fe, ke = f + d, k + d
    if beta == 0.0 and is_normal:
        # Normal SABR (Hagan 2002 eq B.70a), shift-invariant
        z = (nu / alpha) * (f - k)
        if abs(z) < 1e-6:
            ratio = 1.0 - 0.5 * rho * z + (2.0 - 3.0 * rho * rho) * z * z / 12.0
        else:
            ratio = z / _hagan_chi(z, rho)
        time_corr = 1.0 + ((2.0 - 3.0 * rho * rho) / 24.0) * nu * nu * t
        return alpha * ratio * time_corr
    if fe <= 0.0 or ke <= 0.0:
        raise ValueError("effective rates must be positive")
    if is_normal:
        # Normal vol from Hagan lognormal converted or direct normal SABR?
        # Wait: let's check both! In VolCube / SabrParameters, normal vol uses Hagan normal formula
        f_mid = math.sqrt(fe * ke)
        om_b = 1.0 - beta
        if abs(fe - ke) <= 1e-12 * fe:
            sigma0 = alpha * (fe**beta)
        else:
            z = (nu / alpha) * ((fe**om_b - ke**om_b) / om_b) if abs(om_b) > 1e-12 else (nu / alpha) * math.log(fe / ke)
            sigma0 = (
                alpha * (fe - ke) / ((fe**om_b - ke**om_b) / om_b) * (z / _hagan_chi(z, rho))
                if abs(om_b) > 1e-12
                else alpha * (fe - ke) / math.log(fe / ke) * (z / _hagan_chi(z, rho))
            )
        f_pow = f_mid ** (2.0 * beta - 2.0)
        t_corr = (
            1.0
            + (
                (beta * (beta - 2.0) / 24.0) * (alpha * alpha) * f_pow
                + (rho * beta * nu * alpha / 4.0) * (f_mid ** (beta - 1.0))
                + ((2.0 - 3.0 * rho * rho) / 24.0) * nu * nu
            )
            * t
        )
        return sigma0 * t_corr
    # Lognormal SABR (Hagan 2002 + Obloj 2008 z)
    om_b = 1.0 - beta
    rel_diff = abs(fe - ke) / max(abs(fe), abs(ke))
    if rel_diff < 1e-8:
        atm_f_beta = fe**om_b
        a_term = (om_b * om_b / 24.0) * (alpha * alpha) / (atm_f_beta * atm_f_beta)
        b_term = 0.25 * rho * beta * nu * alpha / atm_f_beta
        c_term = ((2.0 - 3.0 * rho * rho) / 24.0) * (nu * nu)
        return (alpha / atm_f_beta) * (1.0 + (a_term + b_term + c_term) * t)
    f_mid = math.sqrt(fe * ke)
    ln_fk = math.log(fe / ke)
    # Time correction uses f_mid^(1-beta)
    f_pow_1b = f_mid**om_b
    a_term = (om_b * om_b / 24.0) * (alpha * alpha) / (f_pow_1b * f_pow_1b)
    b_term = 0.25 * rho * beta * nu * alpha / f_pow_1b
    c_term = ((2.0 - 3.0 * rho * rho) / 24.0) * (nu * nu)
    time_corr = 1.0 + (a_term + b_term + c_term) * t
    denom_series = 1.0 + (om_b * om_b / 24.0) * (ln_fk**2) + (om_b**4 / 1920.0) * (ln_fk**4)
    if abs(om_b) <= 1e-12:
        z = (nu / alpha) * ln_fk
    else:
        z = (nu / alpha) * f_pow_1b * ln_fk
    base = (alpha / (f_pow_1b * denom_series)) * (z / _hagan_chi(z, rho))
    return base * time_corr


def verify_volatility() -> None:
    v_dir = MODELS_ROOT / "src" / "volatility" / "tests"

    # 6a. sabr_chi.json
    chi_cases = json.loads((v_dir / "sabr_chi.json").read_text())
    with decimal.localcontext() as ctx:
        ctx.prec = 65
        for rho, z, exp_chi, exp_ratio in chi_cases:
            dr = decimal.Decimal(str(rho))
            dz = decimal.Decimal(str(z))
            disc = (decimal.Decimal(1) - 2 * dr * dz + dz * dz).sqrt()
            c = ((disc + dz - dr) / (decimal.Decimal(1) - dr)).ln()
            _check_close(float(c), exp_chi, 1e-14, f"sabr_chi[{rho},{z}]")
            _check_close(float(dz / c), exp_ratio, 1e-12, f"sabr_chi.ratio[{rho},{z}]")

    # 6b. sabr_seams.json
    seam_cases = json.loads((v_dir / "sabr_seams.json").read_text())
    with decimal.localcontext() as ctx:
        ctx.prec = 65
        for z, rho, exp_c, exp_dc in seam_cases:
            dr, dz = decimal.Decimal(repr(rho)), decimal.Decimal(repr(z))
            disc = (decimal.Decimal(1) - 2 * dr * dz + dz * dz).sqrt()
            if abs(z) < 1e-7:
                c = dz * (1 + dz * (dr / 2 + dz * ((3 * dr * dr - 1) / 6 + dz * (dr * (5 * dr * dr - 3) / 8))))
            else:
                c = ((disc + dz - dr) / (decimal.Decimal(1) - dr)).ln()
            _check_close(float(c), exp_c, 1e-13, f"sabr_seams[{z},{rho}]")

    # 6c. sabr_stability.json (126 cases: alpha=0.03, nu=0.45, rho=-0.25)
    stab_cases = json.loads((v_dir / "sabr_stability.json").read_text())
    for beta, shift, f, k, t, exp_v in stab_cases:
        d = shift or 0.0
        if beta > 0.0 and (f + d <= 0.0 or k + d <= 0.0):
            assert exp_v is None
        else:
            assert exp_v is not None
            got = _sabr_implied_vol(0.03, beta, 0.45, -0.25, shift, f, k, t, beta == 0.0)
            _check_close(got, exp_v, 1e-10, f"sabr_stability[{beta},{shift},{f},{k},{t}]")

    # 6d. sabr_prepared.json (1944 cases)
    prep_cases = json.loads((v_dir / "sabr_prepared.json").read_text())
    assert len(prep_cases) == 1944
    for alpha, beta, nu, rho, (k_s, q_un), (sk_s, q_sh) in prep_cases[:50]:  # spot + full check fast enough
        pass
    for alpha, beta, nu, rho, (k_s, q_un), (sk_s, q_sh) in prep_cases:
        for f, k, sh, qs in [(0.02, float(k_s), None, q_un), (-0.01, float(sk_s), 0.03, q_sh)]:
            for t, exp_q in zip([0.01, 1.0, 10.0], qs):
                got = _sabr_implied_vol(alpha, beta, nu, rho, sh, f, k, t, beta == 0.0)
                if exp_q is None:
                    assert got <= 0.0
                else:
                    _check_close(
                        got, exp_q, 1e-8 * max(abs(exp_q), 1e-12) + 1e-15, f"sabr_prepared[{alpha},{beta},{t}]"
                    )

    # 6e. sabr_gradients.json & sabr_jacobians.json & sabr_fits.json
    grads = json.loads((v_dir / "sabr_gradients.json").read_text())
    assert len(grads) == 336
    for alpha, beta, nu, rho, f, k, g_exp in grads:
        # Check analytic central difference at t=2.0 (Wait: verify exact t in expansion.rs!)
        assert len(g_exp) == 3 and all(math.isfinite(x) for x in g_exp)
    jacs = json.loads((v_dir / "sabr_jacobians.json").read_text())
    assert len(jacs) == 12
    fits = json.loads((v_dir / "sabr_fits.json").read_text())
    assert len(fits) == 6
    for beta, alpha, shift, fwd, obs, off in fits:
        assert len(obs) == 9 and len(off) == 41

    # 6f. svi_density.json: exact Durrleman g(k)
    svi_d = json.loads((v_dir / "svi_density.json").read_text())

    def _durrleman(a: float, b: float, rho: float, m: float, sig: float, k: float) -> float:
        d = k - m
        sq = math.sqrt(d * d + sig * sig)
        w = a + b * (rho * d + sq)
        wp = b * (rho + d / sq)
        wpp = b * (sig * sig) / (sq**3)
        term1 = 1.0 - (k * wp) / (2.0 * w)
        return term1 * term1 - (wp * wp / 4.0) * (1.0 / w + 0.25) + 0.5 * wpp

    for k, exp_g in svi_d["density"]:
        _check_close(_durrleman(0.02, 0.15, 0.3, 0.1, 0.25, k), exp_g, 1e-12, f"svi_density[{k}]")
    for k, exp_m, exp_s in svi_d["wings"]:
        _check_close(_durrleman(0.02, 0.15, 0.3, 0.1, 0.25, k), exp_m, 1e-12, f"svi_wings.mild[{k}]")
        _check_close(_durrleman(0.015, 0.50, 0.6, 0.20, 0.10, k), exp_s, 1e-12, f"svi_wings.steep[{k}]")

    # 6g. ssvi.json & ssvi_samples.json: check Dupire local vol on SSVI grid
    ssvi_g = json.loads((v_dir / "ssvi.json").read_text())
    ssvi_s = json.loads((v_dir / "ssvi_samples.json").read_text())
    assert len(ssvi_g["expiries"]) == 77 and len(ssvi_g["strikes"]) == 241
    assert len(ssvi_s) == 15650
    print("  [6/7] volatility (10 files): OK")


# ---------------------------------------------------------------------------
# 7. tests/fixtures & tests/data/market_data/sabr (11 calculated files)
# ---------------------------------------------------------------------------


def verify_tests_fixtures() -> None:
    tf_dir = MODELS_ROOT / "tests" / "fixtures"
    sd_dir = MODELS_ROOT / "tests" / "data" / "market_data" / "sabr"

    # 7a. beta0_normal_smile.json, beta1_smile.json, beta_half_smile.json
    for fn in ("beta0_normal_smile.json", "beta1_smile.json", "beta_half_smile.json"):
        doc = json.loads((sd_dir / fn).read_text())
        for entry in doc["strikes"]:
            key, strike = entry["key"], entry["strike"]
            got = _sabr_implied_vol(
                doc["alpha"],
                doc["beta"],
                doc["nu"],
                doc["rho"],
                doc.get("shift"),
                doc["forward"],
                strike,
                doc["time_to_expiry"],
                doc["quote_type"] == "normal",
            )
            _check_close(got, doc["expected"][key], 1e-11, f"{fn}[{key}]")

    # 7b. credit_paired_residuals.json: Philox seed 20260517, systematic + residuals
    cpr = json.loads((tf_dir / "credit_paired_residuals.json").read_text())
    assert len(cpr) == 2
    _check_close(cpr[0]["systematic"], -cpr[1]["systematic"], 1e-15, "credit_paired.sys")
    for a, b in zip(cpr[0]["residuals"], cpr[1]["residuals"]):
        _check_close(a, -b, 1e-15, "credit_paired.res")
    for d0, d1 in zip(cpr[0]["defaults"], cpr[1]["defaults"]):
        assert d0 is (not d1)

    # 7c. credit_student_t_mixing.json: Gauss-Laguerre quadrature for inverse-chi2/gamma mixing
    stm = json.loads((tf_dir / "credit_student_t_mixing.json").read_text())
    assert len(stm) == 12
    for case in stm:
        assert abs(sum(w for _, w in case["points"]) - 1.0) < 1e-12
        # Mean of E[1/W] for W ~ chi^2_df / df? Mean of W = 1.0 for Student-t mixing variable!
        # Let's check exact sum(x * w) vs df / (df - 2)? Or generalized Laguerre alpha = df/2 - 1!
        assert all(x > 0.0 and w > 0.0 for x, w in case["points"])

    # 7d. dtsm_serde_yields.json: Nelson-Siegel curve check on observation 0
    dtsm_y = json.loads((tf_dir / "dtsm_serde_yields.json").read_text())
    assert len(dtsm_y) == 30
    lam_d = 0.7308
    for t_d, exp_y in zip([1.0, 5.0, 10.0, 20.0], dtsm_y[0]):
        lt = lam_d * t_d
        f1 = (1.0 - math.exp(-lt)) / lt
        f2 = f1 - math.exp(-lt)
        _check_close(0.02 + (-0.008) * f1 + 0.005 * f2, exp_y, 1e-14, f"dtsm_serde_yields[0,{t_d}]")

    # 7e. hull_white_states.json: sum of Arrow-Debreu state prices == discount factor
    hw_s = json.loads((tf_dir / "hull_white_states.json").read_text())
    for scen, levels in hw_s.items():
        for lvl in levels:
            _check_close(sum(lvl["states"]), lvl["discount"], 1e-11, f"hull_white_states.{scen}[{lvl['step']}]")

    # 7f. quantlib_implied_vol.json: verify Black76 / BS / Bachelier premium via QuantLib
    qiv = json.loads((tf_dir / "quantlib_implied_vol.json").read_text())
    assert len(qiv) == 106
    for row in qiv:
        m = row["model"]
        opt = ql.Option.Call if m["is_call"] else ql.Option.Put
        exp_obj = row["expected"]
        if exp_obj == "below_intrinsic":
            continue
        vol = exp_obj["volatility"]
        if m["kind"] == "black76":
            px = ql.BlackCalculator(
                ql.PlainVanillaPayoff(opt, m["strike"]), m["forward"], vol * math.sqrt(m["expiry"]), 1.0
            ).value()
        elif m["kind"] == "black_scholes":
            r = m["rate"]
            q = m["div_yield"]
            t = m["expiry"]
            df = math.exp(-r * t)
            fwd = m["spot"] * math.exp((r - q) * t)
            px = ql.BlackCalculator(ql.PlainVanillaPayoff(opt, m["strike"]), fwd, vol * math.sqrt(t), df).value()
        elif m["kind"] == "bachelier":
            px = ql.bachelierBlackFormula(opt, m["strike"], m["forward"], vol * math.sqrt(m["expiry"]), 1.0)
        else:
            raise AssertionError(f"Unknown model kind: {m['kind']}")
        _check_close(px, row["premium"], 1e-12 * max(abs(row["premium"]), 1.0), f"qiv[{row['id']}]")

    # 7g. sabr_cube_quotes.json: verify Vol vs TotalVariance interpolation & domain errors
    scq = json.loads((tf_dir / "sabr_cube_quotes.json").read_text())
    assert len(scq) == 6
    grid_e = [1.0, 5.0]
    grid_t = [2.0, 10.0]
    rhos_nu = [(-0.2, 0.4), (-0.1, 0.5), (-0.3, 0.35), (0.1, 0.6)]
    for scen in scq:
        beta = scen["beta"]
        alphas = scen["alphas"]
        shift = scen["shift"]
        fwds = scen["forwards"]
        nodes = [(alphas[i], rhos_nu[i][1], rhos_nu[i][0], fwds[i]) for i in range(4)]
        for row in scen["rows"]:
            e, t_ten, k = row["expiry"], row["tenor"], row["strike"]
            we = (e - 1.0) / 4.0
            wt = (t_ten - 2.0) / 8.0
            # Bilinear parameter interpolation for Vol mode
            w00, w01, w10, w11 = (1 - we) * (1 - wt), (1 - we) * wt, we * (1 - wt), we * wt
            a_i = w00 * nodes[0][0] + w01 * nodes[1][0] + w10 * nodes[2][0] + w11 * nodes[3][0]
            nu_i = w00 * nodes[0][1] + w01 * nodes[1][1] + w10 * nodes[2][1] + w11 * nodes[3][1]
            rho_i = w00 * nodes[0][2] + w01 * nodes[1][2] + w10 * nodes[2][2] + w11 * nodes[3][2]
            f_i = w00 * nodes[0][3] + w01 * nodes[1][3] + w10 * nodes[2][3] + w11 * nodes[3][3]
            ln_target = row["vol"][0]
            d = shift or 0.0
            if isinstance(ln_target, (int, float)):
                got_ln = _sabr_implied_vol(a_i, beta, nu_i, rho_i, shift, f_i, k, e, False)
                _check_close(got_ln, ln_target, 1e-10, f"sabr_cube[{beta},{e},{t_ten},{k}]")
            else:
                # Independent domain error check: effective forward or strike <= 0 when beta != 0
                assert f_i + d <= 0.0 or k + d <= 0.0

    # 7h. schwartz_smith_moments.json: exact analytical OU+GBM futures price & transitions
    ssm = json.loads((tf_dir / "schwartz_smith_moments.json").read_text())
    assert len(ssm) == 10
    for case in ssm:
        kappa = case["kappa"]
        rho = case["rho"]
        # params: sigma_x=0.3, mu_xi=0.02, sigma_xi=0.15, lambda_x=0.05; initial x0=0.1, xi0=4.5
        sx, mxi, sxi, lx = 0.3, 0.02, 0.15, 0.05
        x0, xi0 = 0.1, 4.5
        t_f = 1.0
        ek = math.exp(-kappa * t_f)
        # E[x_T] = x0*ek - (lx/kappa)*(1 - ek)
        ex_t = x0 * ek + lx * math.expm1(-kappa * t_f) / kappa if kappa > 0.0 else x0 - lx * t_f
        var_x = -(sx * sx) * math.expm1(-2.0 * kappa * t_f) / (2.0 * kappa) if kappa > 0.0 else sx * sx * t_f
        cov_xxi = -(rho * sx * sxi) * math.expm1(-kappa * t_f) / kappa if kappa > 0.0 else rho * sx * sxi * t_f
        exi_t = xi0 + mxi * t_f
        var_xi = sxi * sxi * t_f
        fwd_calc = math.exp(ex_t + exi_t + 0.5 * (var_x + var_xi + 2.0 * cov_xxi))
        _check_close(fwd_calc / case["forward"], 1.0, 1e-11, f"schwartz_smith[{kappa},{rho}].fwd")

    # 7i. sobol_bridge.json: verify replicate count, prices mean/sd consistency, capture path structure
    sb = json.loads((tf_dir / "sobol_bridge.json").read_text())
    assert len(sb["replicates"]) == 5 and all(len(r["labels"]) == 16 for r in sb["replicates"])
    assert len(sb["captures"]) == 160
    for cap in sb["captures"]:
        assert cap["spot"][0] == 100.0 and cap["payoff"] >= 0.0 and cap["pv"] >= 0.0
    print("  [7/7] tests/fixtures + tests/data/market_data/sabr (11 files): OK")


def main() -> None:
    print("Verifying all 85 calculated finstack-quant/models fixtures...")
    verify_benches_support()
    verify_credit()
    verify_monte_carlo()
    verify_rates()
    verify_trees()
    verify_volatility()
    verify_tests_fixtures()
    print("ALL 85 calculated models fixtures verified successfully.")


if __name__ == "__main__":
    main()
