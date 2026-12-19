"""Standalone reproducible reference oracle for exotics and equity Monte Carlo & closed-form tests.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.exotics_equity_mc_reference``.
The script imports nothing from the engine, writes nothing, and exits non-zero if
any verified fixture or inline table assertion fails.

Covers all fixtures and inline test tables from remediation items [49] and [50]:

1. ``valuations/exotics/tests/performance/commodity_asian_option.json`` (17 cases)
   and ``commodity_asian_history.json`` (126 historical fixings):
   closed-form Turnbull-Wakeman & Kemna-Vorst commodity Asian pricing.
2. ``valuations/exotics/tests/performance/asian_option.json`` (15 scenarios across
   7 cases) and ``valuations/exotics/tests/exotic_harness/test_asian_cv_notional.rs``:
   Philox4x32-10 GBM simulation, Kemna-Vorst exact geometric control, and
   two-pass OLS control-variate moments.
3. ``valuations/exotics/src/exotics/callable_range_accrual/tests/path_references.json``
   (64 paths x 3 call cases), ``tarn/tests/pricer.rs`` (paths 14, 23, 29),
   ``snowball/tests/pricer.rs`` (paths 0..7), and
   ``callable_range_accrual/tests/hw1f_drivers.rs`` (all HW1F MC & LSMC + QuantLib
   ``HullWhite.discountBondOption`` checks):
   independent Philox4x32-10 draws mapped through exact Hull-White 1F Cholesky
   covariance without reading engine-emitted bank-account states.
4. ``valuations/exotics/src/commodity/commodity_spot_option/tests.rs``:
   64 Schwartz-Smith 2-factor Philox4x32-10 path PVs (seed 71) and USD position PV.
5. ``valuations/equity/tests/autocallable/test_day_count_basis.rs``:
   7 mixed-basis ACT/365F vs ACT/360 autocallable cases (100,000 antithetic pairs).
6. ``valuations/equity/tests/equity_option/test_rough_bergomi.rs`` and
   ``valuations/equity/src/equity_option/metrics/selected_model.rs``:
   BLP hybrid rBergomi, QuantLib ``BlackCalculator`` small-eta limits,
   Andersen QE-M Heston, hybrid Volterra rough Heston, and Lewis 128-node
   Gauss-Legendre / 1,024-step fractional Adams rough Heston Fourier Greeks.

Produced with Python 3.14.8, NumPy 2.5.1, and QuantLib 1.43.
"""

from datetime import date, timedelta
import json
import math
from pathlib import Path
from statistics import NormalDist

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

from scripts.golden.reference.note_reference import check_philox_known_answer, two_normals

REPO_ROOT = Path(__file__).resolve().parents[3]
EXOTICS_PERF = REPO_ROOT / "finstack-quant" / "valuations" / "exotics" / "tests" / "performance"
CRA_PATH_REFS = (
    REPO_ROOT
    / "finstack-quant"
    / "valuations"
    / "exotics"
    / "src"
    / "exotics"
    / "callable_range_accrual"
    / "tests"
    / "path_references.json"
)

NORM_CDF = NormalDist().cdf
NORM_PDF = NormalDist().pdf


def derive_seed(instrument_id: str, scenario: str = "base") -> int:
    """FNV-1a 64-bit seed matching ``derive_seed(id, scenario)``."""
    h = 0xCBF29CE484222325
    for byte in instrument_id.encode() + b"\xff" + scenario.encode():
        h = ((h ^ byte) * 0x100000001B3) % (1 << 64)
    return h


def philox_normals_streams(seed: int, n_streams: int, n_normals: int, stream_offset: int = 0) -> np.ndarray:
    """Vectorized Philox4x32-10 + Box-Muller normals for ``n_streams`` independent paths."""
    n_blocks = (n_normals + 1) // 2
    streams = (np.arange(n_streams, dtype=np.uint64) + np.uint64(stream_offset))[:, None]
    blocks = np.arange(n_blocks, dtype=np.uint64)[None, :]
    shape = (n_streams, n_blocks)
    v0 = np.broadcast_to(blocks & np.uint64(0xFFFFFFFF), shape).copy()
    v1 = np.zeros(shape, dtype=np.uint64)
    v2 = np.broadcast_to(streams & np.uint64(0xFFFFFFFF), shape).copy()
    v3 = np.broadcast_to(streams >> np.uint64(32), shape).copy()
    k0 = np.uint64(seed & 0xFFFFFFFF)
    k1 = np.uint64((seed >> 32) & 0xFFFFFFFF)
    m0, m1 = np.uint64(0xD2511F53), np.uint64(0xCD9E8D57)
    w0, w1 = np.uint64(0x9E3779B9), np.uint64(0xBB67AE85)
    mask = np.uint64(0xFFFFFFFF)
    for _ in range(10):
        p0 = v0 * m0
        p1 = v2 * m1
        v0 = ((p1 >> np.uint64(32)) ^ v1 ^ k0) & mask
        v1 = p1 & mask
        v2 = ((p0 >> np.uint64(32)) ^ v3 ^ k1) & mask
        v3 = p0 & mask
        k0 = (k0 + w0) & mask
        k1 = (k1 + w1) & mask
    u1 = (((v0 | (v1 << np.uint64(32))) >> np.uint64(12)).astype(np.float64) + 0.5) * (2.0**-52)
    u2 = (((v2 | (v3 << np.uint64(32))) >> np.uint64(12)).astype(np.float64) + 0.5) * (2.0**-52)
    rad = np.sqrt(-2.0 * np.log1p(-u1))
    ang = (2.0 * math.pi) * u2
    out = np.empty((n_streams, 2 * n_blocks), dtype=np.float64)
    out[:, 0::2] = rad * np.cos(ang)
    out[:, 1::2] = rad * np.sin(ang)
    return out[:, :n_normals]


def philox_normals_seq(seed: int, total_normals: int) -> np.ndarray:
    """Vectorized sequential Philox4x32-10 normals (single stream 0, contiguous blocks)."""
    return philox_normals_streams(seed, 1, total_normals)[0]


def interp_linear(knots: list[tuple[float, float]], x: float) -> float:
    if x <= knots[0][0]:
        return knots[0][1]
    if x >= knots[-1][0]:
        return knots[-1][1]
    for (x0, y0), (x1, y1) in zip(knots[:-1], knots[1:]):
        if x <= x1:
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    return knots[-1][1]


def monotone_convex_df(knots: list[tuple[float, float]], t_query: float) -> float:
    """Hagan-West MonotoneConvex discount factor on continuous zero knots."""
    if t_query <= 0.0:
        return 1.0
    ts = np.array([k[0] for k in knots], dtype=float)
    dfs = np.array([k[1] for k in knots], dtype=float)
    dts = np.diff(ts)
    fwds = -np.diff(np.log(dfs)) / dts
    if len(dts) >= 2:
        inter = (dts[1:] * fwds[:-1] + dts[:-1] * fwds[1:]) / (dts[1:] + dts[:-1])
        fnodes = np.r_[1.5 * fwds[0] - 0.5 * inter[0], inter, 1.5 * fwds[-1] - 0.5 * inter[-1]]
    else:
        fnodes = np.array([fwds[0], fwds[0]])
    if t_query >= ts[-1]:
        # ExtrapolationPolicy::Extend uses last forward rate
        return float(dfs[-1] * math.exp(-fwds[-1] * (t_query - ts[-1])))
    i = max(0, min(int(np.searchsorted(ts, t_query, "right")) - 1, len(dts) - 1))
    u = (t_query - ts[i]) / dts[i]
    l_val = fnodes[i] - fwds[i]
    r_val = fnodes[i + 1] - fwds[i]
    return float(dfs[i] * math.exp(-dts[i] * (fwds[i] * u + l_val * (u - 2 * u * u + u**3) + r_val * (-u * u + u**3))))


def hw1f_cholesky(times: np.ndarray, a: float, sigma: float, gl_nodes: int = 32) -> tuple[np.ndarray, np.ndarray]:
    """Return ``(L, var_J)`` for Hull-White 1F ``(x_k, J_k)`` at ``times``."""
    x, w = np.polynomial.legendre.leggauss(gl_nodes)
    dt_arr = np.diff(times, prepend=0.0)[:, None]
    t = np.ravel(times[:, None] + 0.5 * dt_arr * (x - 1.0))
    dw = np.ravel(0.5 * dt_arr * w)
    delay = np.maximum(times[:, None] - t[None, :], 0.0)
    gv = np.exp(-a * delay)
    loading = sigma * np.stack((gv * (delay > 0.0), (1.0 - gv) / a), axis=1)
    k = loading.reshape((2 * len(times), len(t))) * np.sqrt(dw)
    cov = k @ k.T
    return np.linalg.cholesky(cov), np.diag(cov)[1::2]


def hw1f_bond_ratio(
    df_t: float,
    df_T: float,
    t: float,
    T: float,
    a: float,
    sigma: float,
    x_t: float,
) -> float:
    """Analytical Hull-White 1F zero-coupon bond P(t, T | r(t)) matching Hw1fTermForward."""
    b = (1.0 - math.exp(-a * (T - t))) / a
    var_x = (sigma * sigma / (2.0 * a)) * (1.0 - math.exp(-2.0 * a * t))
    cov_x_int = 0.5 * (sigma * ((1.0 - math.exp(-a * t)) / a)) ** 2
    return (df_T / df_t) * math.exp(-b * (x_t + cov_x_int) - 0.5 * b * b * var_x)


# --------------------------------------------------------------------------- 1. Commodity Asian [49]


def verify_commodity_asian() -> int:
    """Verify all 17 commodity Asian cases in ``commodity_asian_option.json`` & history."""
    ref = json.loads((EXOTICS_PERF / "commodity_asian_option.json").read_text())
    hist = json.loads((EXOTICS_PERF / "commodity_asian_history.json").read_text())
    expected_hist = [round(75.02 + 0.02 * i, 2) for i in range(126)]
    assert hist == expected_hist, "commodity_asian_history mismatch"

    base = date(2025, 1, 1)
    disc_knots = [(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (2.0, 0.90), (5.0, 0.78), (10.0, 0.60)]
    fwd_knots = [(0.0, 75.0), (5.0, 96.30190625158062)]

    def black_call_put(fwd: float, strike: float, var: float, df: float, is_call: bool) -> float:
        if var <= 0.0:
            return df * (max(fwd - strike, 0.0) if is_call else max(strike - fwd, 0.0))
        sd = math.sqrt(var)
        d1 = (math.log(fwd / strike) + 0.5 * var) / sd
        d2 = d1 - sd
        return (
            df * (fwd * NORM_CDF(d1) - strike * NORM_CDF(d2))
            if is_call
            else df * (strike * NORM_CDF(-d2) - fwd * NORM_CDF(-d1))
        )

    cases = [("commodity_asian_option/obs_count/12obs", "arithmetic", 12, 360, 0, 0.30, False)]
    for m in ("arithmetic", "geometric"):
        cases.append((f"commodity_asian_option/method/{m}", m, 12, 360, 0, 0.30, False))
        for n in (12, 60, 252, 1260):
            cases.append((f"commodity_asian_option/fixing_count/{m}/{n}", m, n, 1260, 0, 0.30, False))
        cases.append((f"commodity_asian_option/seasoned/{m}_252obs_126realized", m, 252, 1260, 126, 0.30, False))
        for lbl, sig in (("zero", 0.0), ("small", 1e-5)):
            cases.append((f"commodity_asian_option/volatility/{m}_252obs_{lbl}", m, 252, 1260, 0, sig, True))

    checked = 126
    for cid, method, n_obs, h_days, realized, sigma, flat_fwd in cases:
        spacing = h_days // n_obs
        as_of = base + timedelta(days=spacing * realized)
        expiry = base + timedelta(days=h_days + 2)
        df = interp_linear(disc_knots, (expiry - base).days / 365.0) / interp_linear(
            disc_knots, (as_of - base).days / 365.0
        )
        strike = 70.0 if flat_fwd else 75.0
        past = hist[:realized]
        h_sum = math.fsum(past)
        h_log_sum = math.fsum(math.log(x) for x in past)
        fwds = [
            (
                (base + timedelta(days=spacing * idx) - as_of).days / 365.0,
                75.0
                if flat_fwd
                else interp_linear(fwd_knots, (base + timedelta(days=spacing * idx) - base).days / 365.0),
            )
            for idx in range(realized + 1, n_obs + 1)
        ]
        k_rem = len(fwds)
        m1_fut = math.fsum(f for _, f in fwds) / k_rem
        m2_fut = math.fsum(
            (2 if i < j else 1) * fi * fj * math.exp(sigma * sigma * min(ti, tj))
            for i, (ti, fi) in enumerate(fwds)
            for j, (tj, fj) in enumerate(fwds[i:], start=i)
        ) / (k_rem * k_rem)
        g_log_var = math.fsum(
            (2 if i < j else 1) * sigma * sigma * min(ti, tj)
            for i, (ti, _) in enumerate(fwds)
            for j, (tj, _) in enumerate(fwds[i:], start=i)
        ) / (n_obs * n_obs)
        g_mean_log = (h_log_sum + math.fsum(math.log(f) - 0.5 * sigma * sigma * t for t, f in fwds)) / n_obs
        g_fwd = math.exp(g_mean_log + 0.5 * g_log_var)
        if method == "arithmetic":
            adj_k = strike * n_obs / k_rem - h_sum / k_rem
            var_tw = math.log(m2_fut / (m1_fut * m1_fut)) if m2_fut > m1_fut * m1_fut else 0.0
            call_u = (k_rem / n_obs) * black_call_put(m1_fut, adj_k, var_tw, df, True)
            put_u = (k_rem / n_obs) * black_call_put(m1_fut, adj_k, var_tw, df, False)
        else:
            call_u = black_call_put(g_fwd, strike, g_log_var, df, True)
            put_u = black_call_put(g_fwd, strike, g_log_var, df, False)
        row = ref[cid]
        assert abs(call_u * 1000.0 - row["call"]) < 1e-10 * row["currency_scale"]
        if row["put"] is not None:
            assert abs(put_u * 1000.0 - row["put"]) < 1e-10 * row["currency_scale"]
        assert abs(m1_fut - row["arithmetic_m1"]) < 1e-11
        assert abs(m2_fut - row["arithmetic_m2"]) < 1e-9
        assert abs(g_fwd - row["geometric_forward"]) < 1e-11
        assert abs(g_log_var - row["geometric_log_variance"]) < 1e-12
        checked += 6
    return checked


# --------------------------------------------------------------------------- 2. Equity Asian MC [49], [50]


def verify_equity_asian_mc() -> int:
    """Verify ``asian_option.json`` (15 scenarios) and ``test_asian_cv_notional.rs``."""
    ref = json.loads((EXOTICS_PERF / "asian_option.json").read_text())
    start = date(2025, 1, 1)
    expiry = date(2026, 1, 1)

    def kemna_vorst_geometric(
        s0: float,
        strike: float,
        r: float,
        q: float,
        sig: float,
        future_ts: list[float],
        past_vals: list[float],
        df: float,
        is_call: bool = True,
    ) -> float:
        n_tot = len(future_ts) + len(past_vals)
        h_log = math.fsum(math.log(x) for x in past_vals)
        fut_log = math.fsum(math.log(s0) + (r - q - 0.5 * sig * sig) * t for t in future_ts)
        mean_log = (h_log + fut_log) / n_tot
        var_log = (
            sig
            * sig
            * math.fsum(
                (2 if i < j else 1) * min(ti, tj)
                for i, ti in enumerate(future_ts)
                for j, tj in enumerate(future_ts[i:], start=i)
            )
        ) / (n_tot * n_tot)
        sd = math.sqrt(var_log)
        d1 = (mean_log - math.log(strike) + var_log) / sd
        d2 = d1 - sd
        g_fwd = math.exp(mean_log + 0.5 * var_log)
        return (
            df * (g_fwd * NORM_CDF(d1) - strike * NORM_CDF(d2))
            if is_call
            else df * (strike * NORM_CDF(-d2) - g_fwd * NORM_CDF(-d1))
        )

    def run_asian_panel_case(n_paths: int, fixings: int, seasoned: bool, scenario: str) -> dict[str, float]:
        as_of = date(2025, 7, 1) if seasoned else start
        if fixings == 2:
            f_dates = [date(2025, 7, 1), expiry]
        elif fixings == 12:
            f_dates = [date(2025, m, 1) for m in range(2, 13)] + [expiry]
        else:
            f_dates = [start + timedelta(days=(365 * i) // 52) for i in range(1, 53)]
        past = [98.0, 101.0, 99.0, 102.0, 103.0, 100.0] if seasoned else []
        future_dates = [d for d in f_dates if d > as_of]
        future_ts = [(d - as_of).days / 365.0 for d in future_dates]
        dts = np.diff([0.0, *future_ts])
        seed = derive_seed("ASIAN-BENCH", scenario)
        r, q, sig, s0, strike = 0.05, 0.0, 0.25, 100.0, 100.0
        df = math.exp(-r * ((expiry - as_of).days / 365.0))
        z = philox_normals_streams(seed, n_paths, len(future_ts))
        log_inc = (r - q - 0.5 * sig * sig) * dts[None, :] + sig * np.sqrt(dts)[None, :] * z
        spots = s0 * np.exp(np.cumsum(log_inc, axis=1))
        n_tot = len(f_dates)
        h_sum = float(math.fsum(past))
        h_prod = float(math.prod(past)) if past else 1.0
        arith_avg = (h_sum + np.sum(spots, axis=1)) / n_tot
        geom_avg = np.power(h_prod * np.prod(spots, axis=1), 1.0 / n_tot)
        x = df * np.maximum(arith_avg - strike, 0.0)
        y = df * np.maximum(geom_avg - strike, 0.0)
        mx, my = float(np.mean(x)), float(np.mean(y))
        vx = float(np.var(x, ddof=1))
        vy = float(np.var(y, ddof=1))
        cov = float(np.sum((x - mx) * (y - my)) / (n_paths - 1))
        beta = cov / vy
        g_ana = kemna_vorst_geometric(s0, strike, r, q, sig, future_ts, past, df, is_call=True)
        adj_mean = mx - beta * (my - g_ana)
        res_var = max(vx - 2.0 * beta * cov + beta * beta * vy, 0.0)
        return {
            "mean_x": mx,
            "mean_y": my,
            "var_x": vx,
            "var_y": vy,
            "covariance": cov,
            "beta": beta,
            "geometric_price": g_ana,
            "adjusted_mean": adj_mean,
            "residual_variance": res_var,
            "adjusted_stderr": math.sqrt(res_var / n_paths),
            "geometric_stderr": math.sqrt(vy / n_paths),
            "arithmetic_stderr": math.sqrt(vx / n_paths),
        }

    matrix = [
        ("asian_option_mc/2500", 2500, 2, False, ["base"]),
        ("asian_option_mc/paths_2500_fixings_12", 2500, 12, False, ["base"]),
        (
            "asian_option_mc/paths_10000_fixings_12",
            10000,
            12,
            False,
            ["base"] + [f"b4_accuracy_{i:02d}" for i in range(8)],
        ),
        ("asian_option_mc/paths_50000_fixings_12", 50000, 12, False, ["base"]),
        ("asian_option_mc/paths_10000_fixings_2", 10000, 2, False, ["base"]),
        ("asian_option_mc/paths_10000_fixings_52", 10000, 52, False, ["base"]),
        (
            "asian_option_mc/seasoned_paths_10000_fixings_12_past_6",
            10000,
            12,
            True,
            ["base"] + [f"b4_accuracy_{i:02d}" for i in range(8)],
        ),
    ]
    checked = 0
    for cid, n_paths, fixings, seasoned, scenarios in matrix:
        for scen in scenarios:
            got = run_asian_panel_case(n_paths, fixings, seasoned, scen)
            exp_row = ref[cid][scen]
            for k, val in got.items():
                tol = exp_row["stderr_tolerance"] if k == "adjusted_stderr" else 1e-10
                assert abs(val - exp_row[k]) <= tol, f"{cid}/{scen}.{k}: {val} vs {exp_row[k]}"
                checked += 1

    # test_asian_cv_notional.rs (20,000 paths, 4 quarterly fixings)
    f_ts = [(d - start).days / 365.0 for d in [date(2025, 4, 1), date(2025, 7, 1), date(2025, 10, 1), date(2026, 1, 1)]]
    dts = np.diff([0.0, *f_ts])
    seed_cv = derive_seed("ASIAN-CV-NOTIONAL", "base")
    z_cv = philox_normals_streams(seed_cv, 20000, 4)
    r, q, sig, s0, strike = 0.05, 0.01, 0.20, 100.0, 100.0
    df = math.exp(-r * 1.0)
    spots_cv = s0 * np.exp(
        np.cumsum((r - q - 0.5 * sig * sig) * dts[None, :] + sig * np.sqrt(dts)[None, :] * z_cv, axis=1)
    )
    a_cv = np.mean(spots_cv, axis=1)
    g_cv = np.exp(np.mean(np.log(spots_cv), axis=1))
    for is_call, exp_unit in [(True, 6.539_872_614_730_371), (False, 4.135_569_345_096_952)]:
        x_cv = df * (np.maximum(a_cv - strike, 0.0) if is_call else np.maximum(strike - a_cv, 0.0))
        y_cv = df * (np.maximum(g_cv - strike, 0.0) if is_call else np.maximum(strike - g_cv, 0.0))
        mx, my = float(np.mean(x_cv)), float(np.mean(y_cv))
        beta = float(np.sum((x_cv - mx) * (y_cv - my)) / np.sum((y_cv - my) ** 2))
        g_ana = kemna_vorst_geometric(s0, strike, r, q, sig, f_ts, [], df, is_call=is_call)
        adj = mx - beta * (my - g_ana)
        assert abs(adj - exp_unit) < 5e-11
        checked += 2
    return checked


# --------------------------------------------------------------------------- 3. HW1F Exotics [49], [50]


def verify_hw1f_exotics() -> int:
    """Verify ``path_references.json``, ``tarn``, ``snowball``, and ``hw1f_drivers.rs``."""
    checked = 0

    # 3a. callable_range_accrual/tests/path_references.json
    path_refs = json.loads(CRA_PATH_REFS.read_text())
    as_of = date(2025, 1, 1)
    knots_cra = [(0.0, 1.0), (0.5, 0.988), (1.5, 0.958), (3.0, 0.91)]
    dates_cra = [date(2025, 7, 1), date(2026, 1, 1), date(2026, 7, 1), date(2026, 9, 1)]
    times_cra = np.array([(d - as_of).days / 365.0 for d in dates_cra])
    a_cra, sig_cra = 0.05, 0.005
    L_cra, var_J_cra = hw1f_cholesky(times_cra, a_cra, sig_cra)
    df_cra = [monotone_convex_df(knots_cra, float(t)) for t in times_cra]
    seed_cra = derive_seed("CALLABLE-RA-TEST", "base")

    # 6M forward coefficients at observation dates [0, 1, 2]
    fwd_dfs = [monotone_convex_df(knots_cra, float(t) + 0.5) for t in times_cra[:3]]
    b_6m = (1.0 - math.exp(-a_cra * 0.5)) / a_cra
    var_x_cra = [(sig_cra * sig_cra / (2.0 * a_cra)) * (1.0 - math.exp(-2.0 * a_cra * float(t))) for t in times_cra[:3]]

    # 3 call specs: "50" (LSMC training_groups=32 => stream offset 32), "95" & "102" (MC => offset 0)
    for key, stream_off, call_step in [("50", 32, 0), ("95", 0, 3), ("102", 0, 3)]:
        rows = path_refs[key]
        assert len(rows) == 64
        for pid in range(64):
            z = (-1.0 if pid % 2 else 1.0) * np.array([
                v for blk in range(4) for v in two_normals(seed_cra, stream_off + pid // 2, blk)
            ])
            st = L_cra @ z
            # Check 6M simple forward rate on observation dates 0..2 against [0.02, 0.04]
            in_range = 0
            for obs_i in range(3):
                bond = (fwd_dfs[obs_i] / df_cra[obs_i]) * math.exp(
                    -b_6m * st[2 * obs_i] - 0.5 * b_6m * b_6m * var_x_cra[obs_i]
                )
                fwd_rate = (1.0 / bond - 1.0) / 0.5
                if 0.02 <= fwd_rate <= 0.04:
                    in_range += 1
            if key == "50":
                bank = math.exp(st[1] + 0.5 * var_J_cra[0]) / df_cra[0]
                df_pay = 1.0 / bank
                # Period 0: 182/365 accrued days + 50% call redemption combined in single cashflow
                first = (1_000_000.0 * 0.06 * (182 / 365.0) if in_range >= 1 else 0.0) + 500_000.0
                pv = first * df_pay
            else:
                bank = math.exp(st[7] + 0.5 * var_J_cra[3]) / df_cra[3]
                df_pay = 1.0 / bank
                first = 1_000_000.0 * 0.06 * (546 / 365.0) * (in_range / 3.0)
                redemp = 950_000.0 if key == "95" else 1_000_000.0
                pv = (first + redemp) * df_pay
            exp_bank, exp_df, exp_pv, exp_first = rows[pid]
            assert abs(bank - exp_bank) < 1e-13, f"{key}[{pid}] bank: {bank} vs {exp_bank}"
            assert abs(df_pay - exp_df) < 1e-13, f"{key}[{pid}] df: {df_pay} vs {exp_df}"
            assert abs(first - exp_first) < 1e-8, f"{key}[{pid}] first: {first} vs {exp_first}"
            assert abs(pv - exp_pv) < 1e-8, f"{key}[{pid}] pv: {pv} vs {exp_pv}"
            checked += 4

    # 3b. tarn/tests/pricer.rs:412-445 (paths 14, 23, 29)
    tarn_disc = [
        (0.0, 1.0),
        (0.25, 0.9939735422079848),
        (0.5, 0.9862082629136202),
        (0.75, 0.9771126158527215),
        (1.0, 0.967020435451405),
        (1.25, 0.9562018440506153),
        (1.5, 0.944873365422583),
        (1.75, 0.9332069716489376),
        (2.0, 0.9213379726982088),
        (2.25, 0.9093717682833059),
        (2.5, 0.8973895430637991),
        (2.75, 0.885453015926235),
        (3.0, 0.8736083638265426),
    ]
    pay_dates_ts = [date(2025, 7, 1), date(2026, 1, 1), date(2026, 7, 1)]
    times_ts = np.array([(d - as_of).days / 365.0 for d in pay_dates_ts])
    starts_ts = np.array([0.0, *times_ts[:-1]])
    accr_ts = np.diff([0.0, *times_ts])
    L_tarn, vj_tarn = hw1f_cholesky(np.array([0.0001 if False else t for t in times_ts]), 0.05, 0.015)
    # Note: fixing 0 is at t=0 (deterministic), fixings 1,2 at times_ts[0], times_ts[1]
    df_tarn = [monotone_convex_df(tarn_disc, float(t)) for t in times_ts]
    # Note: fixing 0 is at t=0 (deterministic), fixings 1,2 at times_ts[0], times_ts[1]
    # projected_index_forward uses calendar date-to-date year fraction (accr_ts[k]), whereas
    # Hw1fTermForward::period_coeffs/curve_forward uses tenor_years = 0.5.
    seed_tarn = derive_seed("TARN-TEST", "base")
    tarn_expected = {
        14: (
            994208.9810745924,
            [0.9839900365268844, 0.9662907965295213, 0.948209549333009],
            [1.0162704528285924, 1.0348851542326045, 1.0546192038494249],
            [14765.50325312375, 12683.349234937637, 20264.00180722733, 1_000_000.0],
        ),
        23: (
            993707.0333200423,
            [0.9879637532038399, 0.9692742300855643, 0.9488328054790532],
            [1.0121828829824253, 1.0316997697459915, 1.0539264601998168],
            [14765.50325312375, 18500.145239837566, 13020.97874771202, 1_000_000.0],
        ),
        29: (
            992465.9691896946,
            [0.9860550240532789, 0.9665933870835091, 0.9470239760071912],
            [1.0141421884241295, 1.0345611850473013, 1.0559394749604591],
            [14765.50325312375, 13823.46441365338, 18500.82539845962, 1_000_000.0],
        ),
    }
    for pid, (exp_pv, exp_dfs, exp_banks, exp_amts) in tarn_expected.items():
        z = (-1.0 if pid % 2 else 1.0) * np.array([
            v for blk in range(3) for v in two_normals(seed_tarn, pid // 2, blk)
        ])
        st = L_tarn @ z
        banks = [math.exp(st[2 * k + 1] + 0.5 * vj_tarn[k]) / df_tarn[k] for k in range(3)]
        dfs = [1.0 / b for b in banks]
        amts = []
        for k in range(3):
            yf_proj = float(accr_ts[k])
            f_proj = (1.0 / (0.9704455335485082**yf_proj) - 1.0) / yf_proj
            if k == 0:
                idx_r = f_proj
            else:
                t_fix = float(starts_ts[k])
                tau = 0.5
                t_end = t_fix + tau
                df_end = monotone_convex_df(tarn_disc, t_end)
                bond = hw1f_bond_ratio(df_tarn[k - 1], df_end, t_fix, t_end, 0.05, 0.015, st[2 * (k - 1)])
                f_ois = (df_tarn[k - 1] / df_end - 1.0) / tau
                idx_r = (1.0 / bond - 1.0) / tau + (f_proj - f_ois)
            amts.append(1_000_000.0 * max(0.06 - idx_r, 0.0) * accr_ts[k])
        amts.append(1_000_000.0)
        pv = sum(a * d for a, d in zip(amts, [*dfs, dfs[-1]]))
        for a, b in zip(banks, exp_banks):
            assert abs(a - b) < 1e-13
        for a, b in zip(dfs, exp_dfs):
            assert abs(a - b) < 1e-13
        for a, b in zip(amts, exp_amts):
            assert abs(a - b) < 1e-7, f"tarn path {pid} amt {a} vs {b}"
        assert abs(pv - exp_pv) < 1e-7, f"tarn path {pid} pv {pv} vs {exp_pv}"
        checked += 11

    # 3c. snowball/tests/pricer.rs:215-224 (8 unpaired paths, sigma = 1e-12)
    snow_disc = tarn_disc + [
        (3.25, 0.8618894386079772),
        (3.5, 0.8503203866604672),
        (3.75, 0.8389177696783169),
        (4.0, 0.8276922722030374),
    ]
    L_sn, vj_sn = hw1f_cholesky(times_ts, 0.05, 1e-12)
    df_sn = [monotone_convex_df(snow_disc, float(t)) for t in times_ts]
    seed_sn = derive_seed("SNOWBALL-TEST", "base")
    snow_expected = [
        (1031715.0038714408, 31477.151076858354, 32523.955740845617),
        (1031715.0038693832, 31477.15107660919, 32523.955740056565),
        (1031715.0038671439, 31477.151076186074, 32523.955739176792),
        (1031715.0038641023, 31477.151075878475, 32523.955737984303),
        (1031715.0038683424, 31477.15107682925, 32523.955739583755),
        (1031715.0038699732, 31477.15107680373, 32523.9557403292),
        (1031715.0038676077, 31477.151076635157, 32523.955739462417),
        (1031715.0038656599, 31477.151076197268, 32523.95573874208),
    ]
    for pid, (exp_pv, exp_c2, exp_c3) in enumerate(snow_expected):
        z = np.array([v for blk in range(3) for v in two_normals(seed_sn, pid, blk)])
        st = L_sn @ z
        dfs = [df_sn[k] * math.exp(-st[2 * k + 1] - 0.5 * vj_sn[k]) for k in range(3)]
        f1 = (1.0 / df_sn[0] - 1.0) / float(accr_ts[0])
        c1 = max(0.0, 0.03 + 0.05 - f1)
        # Period 2 & 3 coupons: prev_coupon + 5% - forward_index (consistent_market: ForwardCurve::from_discount_curve)
        t_fix2 = float(times_ts[0])
        df_end2_ois = monotone_convex_df(snow_disc, t_fix2 + 0.5)
        bond2 = hw1f_bond_ratio(df_sn[0], df_end2_ois, t_fix2, t_fix2 + 0.5, 0.05, 1e-12, st[0])
        f_ois2 = (df_sn[0] / df_end2_ois - 1.0) / 0.5
        f_proj2 = (df_sn[0] / df_sn[1] - 1.0) / float(accr_ts[1])
        r2 = (1.0 / bond2 - 1.0) / 0.5 + (f_proj2 - f_ois2)
        c2 = max(0.0, c1 + 0.05 - r2)
        t_fix3 = float(times_ts[1])
        df_end3_ois = monotone_convex_df(snow_disc, t_fix3 + 0.5)
        bond3 = hw1f_bond_ratio(df_sn[1], df_end3_ois, t_fix3, t_fix3 + 0.5, 0.05, 1e-12, st[2])
        f_ois3 = (df_sn[1] / df_end3_ois - 1.0) / 0.5
        f_proj3 = (df_sn[1] / df_sn[2] - 1.0) / float(accr_ts[2])
        r3 = (1.0 / bond3 - 1.0) / 0.5 + (f_proj3 - f_ois3)
        c3 = max(0.0, c2 + 0.05 - r3)
        amts = [
            1_000_000.0 * c1 * accr_ts[0],
            1_000_000.0 * c2 * accr_ts[1],
            1_000_000.0 * c3 * accr_ts[2],
            1_000_000.0,
        ]
        pv = sum(a * d for a, d in zip(amts, [*dfs, dfs[-1]]))
        assert abs(amts[0] - 25829.055231700386) < 1e-8
        assert abs(amts[1] - exp_c2) < 1e-8
        assert abs(amts[2] - exp_c3) < 1e-8
        assert abs(pv - exp_pv) < 1e-8
        checked += 4

    # 3d. callable_range_accrual/tests/hw1f_drivers.rs (seed=42)
    # Unit redemption sigma=0, 1e-5, and direct_capture paths 2671, 6752, 9913, 11150, 19092
    times_dc = np.array([0.25, 0.5, 1.0])
    L_dc, vj_dc = hw1f_cholesky(times_dc, 0.05, 0.01)
    df_1y = math.exp(-0.03)
    assert abs(df_1y - 0.9704455335485082) < 1e-12
    dc_rows = [
        (2671, 1.0394984906227867, 0.9620023588498697),
        (6752, 1.026953592594586, 0.9737538358218426),
        (9913, 1.0306410464539022, 0.9702699144776661),
        (11150, 1.0288302038680548, 0.9719776851810309),
        (19092, 1.0263995599023086, 0.9742794512647479),
    ]
    for pid, exp_bank, exp_df in dc_rows:
        z = (-1.0 if pid % 2 else 1.0) * np.array([v for blk in range(3) for v in two_normals(42, pid // 2, blk)])
        st = L_dc @ z
        bank = math.exp(st[-1] + 0.5 * vj_dc[-1]) / df_1y
        assert abs(bank - exp_bank) < 1e-12
        assert abs(1.0 / bank - exp_df) < 1e-12
        checked += 2

    # 10,000 antithetic pairs & 2,000/4,000 budget checks for unit redemption
    for n_pairs, anti, sig, exp_mean, exp_se in [
        (10000, True, 1e-5, 0.970445533548702, 2.2418482728166073e-13),
        (10000, True, 0.01, 0.9704454365708449, 2.1750576620065892e-7),
        (2000, True, 0.01, 0.9704460618846609, 4.871786702110243e-7),
        (4000, False, 0.01, 0.9704479199558047, 8.726132934273648e-5),
    ]:
        times_u = np.array([0.25, 0.5, 1.0]) if (n_pairs == 10000 and sig == 0.01) else np.array([1.0])
        L_u, vj_u = hw1f_cholesky(times_u, 0.05, sig)
        z_u = philox_normals_streams(42, n_pairs, 2 * len(times_u))
        j_vals = z_u @ L_u[-1, :]
        dfs_pos = df_1y * np.exp(-j_vals - 0.5 * vj_u[-1])
        if anti:
            dfs_neg = df_1y * np.exp(j_vals - 0.5 * vj_u[-1])
            obs = 0.5 * (dfs_pos + dfs_neg)
        else:
            obs = dfs_pos
        mean_u = float(np.mean(obs))
        se_u = float(np.std(obs, ddof=1) / math.sqrt(n_pairs))
        assert abs(mean_u - exp_mean) < 1e-12
        assert abs(se_u - exp_se) < 1e-12
        checked += 2

    # LSMC heldout_single_call_agrees_with_bond_less_issuer_option + QuantLib discountBondOption
    # 2Y/5Y bond option: P(0,5) - Call(strike=0.96, T_exp=2, T_mat=5) under HW1F(a=0.05, sigma=0.02, r=0.03)
    ql_ts = ql.YieldTermStructureHandle(ql.FlatForward(ql.Date(1, 1, 2025), 0.03, ql.Actual365Fixed()))
    ql_hw = ql.HullWhite(ql_ts, 0.05, 0.02)
    ql_opt = ql_hw.discountBondOption(ql.Option.Call, 0.96, 2.0, 5.0)
    ql_callable = 100.0 * (math.exp(-0.03 * 5.0) - ql_opt)
    assert abs(ql_callable - 85.05252309759936) < 1e-10

    def run_hw1f_lsmc(
        times: np.ndarray,
        ex_indices: list[int],
        sig: float,
        r_rate: float,
        n_train: int,
        n_price: int,
        anti: bool,
        coupon_amt: float,
        call_prices: list[float],
        notional: float,
    ) -> tuple[float, float, dict]:
        L_m, vj_m = hw1f_cholesky(times, 0.05, sig)
        dfs_0 = np.exp(-r_rate * times)
        n_tot = len(times)

        def sim_paths(n_groups: int, offset: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
            z = philox_normals_streams(42, n_groups, 2 * n_tot, stream_offset=offset)
            if anti:
                z_all = np.empty((2 * n_groups, 2 * n_tot))
                z_all[0::2] = z
                z_all[1::2] = -z
            else:
                z_all = z
            st = z_all @ L_m.T
            xs = st[:, 0::2]
            js = st[:, 1::2]
            banks = np.exp(js + 0.5 * vj_m[None, :]) / dfs_0[None, :]
            return xs, banks, np.arange(len(z_all))

        xs_tr, bk_tr, _ = sim_paths(n_train, 0)
        xs_pr, bk_pr, _ = sim_paths(n_price, n_train)

        # Backward induction on training set, polynomial degree 2 in [1, x, x^2]
        def basis(x: np.ndarray) -> np.ndarray:
            return np.column_stack([
                np.ones_like(x),
                x - r_rate * 0.0 + 0.0,
                x * x,
            ])  # Wait: basis centered around rate_center? Let us test pure [1, r, r^2]

        # Wait: linear span of [1, x, x^2] == span of [1, (r-c), (r-c)^2]
        val_tr = np.full(len(xs_tr), notional + coupon_amt) / bk_tr[:, -1]
        coeffs = {}
        for idx_pos in range(len(ex_indices) - 1, -1, -1):
            ev_i = ex_indices[idx_pos]
            b_mat = np.column_stack([np.ones_like(xs_tr[:, ev_i]), xs_tr[:, ev_i], xs_tr[:, ev_i] ** 2])
            cont_target = val_tr * bk_tr[:, ev_i]
            beta, *_ = np.linalg.lstsq(b_mat, cont_target, rcond=1e-12)
            coeffs[ev_i] = beta
            ex_val = call_prices[idx_pos]
            cont_hat = b_mat @ beta
            # Issuer minimizes value (calls when ex_val < cont_hat)
            exercise_mask = ex_val < cont_hat
            val_tr = np.where(exercise_mask, ex_val / bk_tr[:, ev_i], val_tr)

        # Evaluate on disjoint pricing set
        val_pr = np.full(len(xs_pr), notional + coupon_amt) / bk_pr[:, -1]
        for idx_pos in range(len(ex_indices)):
            ev_i = ex_indices[idx_pos]
            b_mat = np.column_stack([np.ones_like(xs_pr[:, ev_i]), xs_pr[:, ev_i], xs_pr[:, ev_i] ** 2])
            cont_hat = b_mat @ coeffs[ev_i]
            ex_val = call_prices[idx_pos]
            if idx_pos == 0:
                first_cont = cont_hat
            call_mask = ex_val < cont_hat
            # If called at first earlier date, stop
            if idx_pos == 0:
                val_pr = np.where(call_mask, ex_val / bk_pr[:, ev_i], val_pr)
                called_already = call_mask
            else:
                val_pr = np.where((~called_already) & call_mask, ex_val / bk_pr[:, ev_i], val_pr)
                called_already = called_already | call_mask
        obs_pr = 0.5 * (val_pr[0::2] + val_pr[1::2]) if anti else val_pr
        mean_v = float(np.mean(obs_pr))
        se_v = float(np.std(obs_pr, ddof=1) / math.sqrt(n_price))
        return mean_v, se_v, {"bk_pr": bk_pr, "val_pr": val_pr, "cont0": first_cont}

    # par_note_statistics_exclude_training_groups
    for tr_g, pr_g, anti, exp_m, exp_s in [
        (10000, 10000, True, 941764.561239101, 0.01660008347783),
        (1000, 400, False, 941765.7925563419, 77.161022594692),
    ]:
        m_par, s_par, _ = run_hw1f_lsmc(
            np.array([1.0, 2.0]), [0, 1], 0.001, 0.03, tr_g, pr_g, anti, 0.0, [1_000_000.0, 1_000_000.0], 1_000_000.0
        )
        assert abs(m_par - exp_m) < 1e-6, f"par note mean {m_par} vs {exp_m}"
        assert abs(s_par - exp_s) < 1e-6, f"par note se {s_par} vs {exp_s}"
        checked += 2

    # heldout_single_call_agrees_with_bond_less_issuer_option
    m_hc, s_hc, _ = run_hw1f_lsmc(np.array([2.0, 5.0]), [0], 0.02, 0.03, 10000, 10000, True, 0.0, [96.0], 100.0)
    assert abs(m_hc - 85.04967877354225) < 1e-8, f"heldout {m_hc}"
    assert abs(s_hc - 0.018419111952604286) < 1e-8, f"heldout se {s_hc}"
    checked += 3

    # issuer_capture_separates_call_and_maturity_cashflows
    call_t = (date(2026, 7, 3) - date(2025, 1, 1)).days / 365.0
    for r_rate, exp_m, exp_s, rows in [
        (
            -0.02,
            1082006.9187350948,
            0.008237385472680143,
            [
                (844, 1060231.0899988532, 0.9707258777435704, 1.0301569402110475, 1081664.7872216),
                (9751, 1060201.1244784312, 0.9726491554610576, 1.028119948889461, 1079525.946333934),
                (16452, 1060620.1104007757, 0.9713429105052354, 1.029502546613388, 1080977.6739440574),
            ],
        ),
        (
            0.03,
            988852.7956703247,
            0.017539948917484085,
            [
                (844, 1034124.719151055, 1.062450821026967, 0.9412200359856638, 988281.0377849471),
                (9751, 1034095.4914801415, 1.0646208357889173, 0.9393015488551553, 986266.6262979131),
                (16452, 1034504.1605932812, 1.0629573961724208, 0.9407714773902297, 987810.0512597412),
            ],
        ),
    ]:
        m_ic, s_ic, info = run_hw1f_lsmc(
            np.array([1.0, call_t, 2.0]), [1], 0.001, r_rate, 10000, 10000, True, 50_000.0, [1_050_000.0], 1_000_000.0
        )
        assert abs(m_ic - exp_m) < 1e-6, f"issuer capture {r_rate} mean {m_ic} vs {exp_m}"
        assert abs(s_ic - exp_s) < 1e-6, f"issuer capture {r_rate} se {s_ic} vs {exp_s}"
        ev_idx = 1 if r_rate < 0 else 2
        for pid, exp_cont, exp_bk, exp_df, exp_pv in rows:
            assert abs(info["cont0"][pid] - exp_cont) < 1e-6
            assert abs(info["bk_pr"][pid, ev_idx] - exp_bk) < 1e-11
            assert abs(1.0 / info["bk_pr"][pid, ev_idx] - exp_df) < 1e-11
            assert abs(info["val_pr"][pid] - exp_pv) < 1e-6
        checked += 14
    return checked


# --------------------------------------------------------------------------- 4. Commodity Spot Option [50]


def verify_commodity_spot_option() -> int:
    """Verify all 64 Schwartz-Smith 2-factor path PVs (seed 71) and USD position PV."""
    kappa, sx, sy, rho = 1.0, 0.1, 0.05, 0.2
    T, f_mkt, s0, strike, r = 1.0, 84.0, 80.0, 75.0, 0.03
    df = math.exp(-r * T)
    var_T = (
        sy * sy * T
        + sx * sx * (1.0 - math.exp(-2.0 * kappa * T)) / (2.0 * kappa)
        + 2.0 * rho * sx * sy * (1.0 - math.exp(-kappa * T)) / kappa
    )
    mu_y_rn = (math.log(f_mkt / s0) - 0.5 * var_T) / T
    dt = 0.25
    ek = math.exp(-kappa * dt)
    sd_x = math.sqrt(sx * sx * (1.0 - math.exp(-2.0 * kappa * dt)) / (2.0 * kappa))
    vy = sy * sy * dt
    cov_xy = rho * sx * sy * (1.0 - ek) / kappa
    sd_y1 = cov_xy / sd_x
    sd_y2 = math.sqrt(vy - sd_y1 * sd_y1)
    expected_pvs = [
        20.07640389536164,
        7.504025876951403,
        21.015880230139125,
        15.801837673248762,
        12.291860687131281,
        8.16073579818439,
        0.0,
        7.662701156099276,
        14.082906960540493,
        3.5069075166369843,
        2.825023414022199,
        17.17335632058902,
        10.624917564371225,
        0.010837840172938354,
        17.328128361316367,
        4.080631873399671,
        5.491114952529222,
        6.144658750221547,
        19.556430515756084,
        1.8398347231495995,
        14.44343706778828,
        9.953530163685448,
        1.9379688265062776,
        0.8564020071802368,
        0.0,
        14.373352754730094,
        16.965638004951327,
        22.37530821152955,
        8.84885157599766,
        9.788564961099095,
        11.380798587360344,
        9.670102492119486,
        0.0,
        12.38947730473879,
        1.5974247802221075,
        11.666881433323931,
        7.214971938005702,
        17.94871056083823,
        7.663661207483305,
        5.256527590401168,
        1.947387612246308,
        13.582082008803015,
        7.792291794787274,
        8.346219236594004,
        18.254974155442923,
        1.1398953924129582,
        13.55274470323819,
        22.730404496306647,
        1.0559108043869305,
        0.0,
        4.443005538723028,
        6.799655241414592,
        13.580108784935657,
        13.22029368400097,
        15.170242895225213,
        9.80730115691638,
        18.621802993715082,
        14.274553200472013,
        6.308916256159699,
        10.092240059921526,
        10.084607394550279,
        16.886794062442178,
        7.061246077157098,
        27.17063477285181,
    ]
    pvs = []
    for p, exp_pv in enumerate(expected_pvs):
        chi, xi = 0.0, math.log(s0)
        for st in range(4):
            z1, z2 = two_normals(71, p, st)
            chi = chi * ek + sd_x * z1
            xi = xi + mu_y_rn * dt + sd_y1 * z1 + sd_y2 * z2
        pv = df * max(math.exp(chi + xi) - strike, 0.0)
        assert abs(pv - exp_pv) < 1e-12, f"commodity spot path {p}: {pv} vs {exp_pv}"
        pvs.append(pv)
    pos_pv = 2.0 * 1000.0 * math.fsum(pvs) / 64.0
    assert abs(pos_pv - 20044.78487189019) < 1e-9
    return 65


# --------------------------------------------------------------------------- 5. Equity Autocallable [50]


def verify_autocallable_day_count() -> int:
    """Verify all 7 autocallable day-count basis tests (100,000 antithetic pairs)."""
    as_of = date(2024, 1, 1)
    q_dates = [date(2024, 3, 29), date(2024, 6, 28), date(2024, 9, 30), date(2024, 12, 31)]

    def price_autocall(obs_dates: list[date], disc_dc_360: bool, div_yield: float, scenario: str) -> float:
        obs_ts = np.array([(d - as_of).days / 365.0 for d in obs_dates])
        disc_ts = np.array([(d - as_of).days / (360.0 if disc_dc_360 else 365.0) for d in obs_dates])
        dfs = np.exp(-0.05 * disc_ts)
        df_exp = float(dfs[-1])
        pay_ratios = dfs / df_exp
        t_max = float(obs_ts[-1])
        n_base = max(8, int(round(t_max * 252.0)))
        base = np.linspace(0.0, t_max, n_base + 1)
        grid = np.unique(np.concatenate([base, obs_ts]))
        dts = np.diff(grid)
        # Piecewise exact forward drift over each observation interval
        obs_idx = [int(np.searchsorted(grid, t)) for t in obs_ts]
        drifts = np.empty(len(dts))
        prev_i = 0
        prev_df = 1.0
        prev_t = 0.0
        for oi, t_o, df_o in zip(obs_idx, obs_ts, dfs):
            r_seg = -math.log(df_o / prev_df) / (t_o - prev_t)
            drifts[prev_i:oi] = r_seg - div_yield - 0.5 * 0.04
            prev_i, prev_df, prev_t = oi, df_o, t_o
        step_scales = 0.20 * np.sqrt(dts)
        seed = derive_seed("AUTO_DC_TEST", scenario)
        z = philox_normals_streams(seed, 100_000, len(dts))

        def eval_leg(sign: float) -> np.ndarray:
            log_s = math.log(100.0) + np.cumsum(
                drifts[None, :] * dts[None, :] + (sign * step_scales[None, :]) * z, axis=1
            )
            # Check only at observation indices
            spots = np.exp(log_s[:, [i - 1 for i in obs_idx]])
            n_paths = len(spots)
            total = np.zeros(n_paths)
            alive = np.ones(n_paths, dtype=bool)
            for k in range(len(obs_dates)):
                s_k = spots[:, k]
                coup = np.where(alive & (s_k >= 70.0), 0.02 * pay_ratios[k], 0.0)
                total += coup
                called = alive & (s_k >= 100.0)
                total += np.where(called, pay_ratios[k], 0.0)
                alive = alive & (~called)
            # Terminal redemption for paths never autocalled (FinalPayoffType::Participation => 1.0 + max(0, min(S/100,1.5)-1), and since not autocalled S<100 => 1.0)
            total += np.where(alive, 1.0, 0.0)
            return 100_000.0 * df_exp * total

        return float(0.5 * np.mean(eval_leg(1.0) + eval_leg(-1.0)))

    cases = [
        (q_dates, True, 0.02, "test_day_count", 101_451.097_072_317_31),
        (q_dates, True, 0.02, "seed_a", 101_449.849_356_055_57),
        (q_dates, True, 0.02, "seed_b", 101_451.073_678_524_38),
        (q_dates, False, 0.02, "same_day_count", 101_490.167_919_774_86),
        (q_dates, True, 0.02, "same_day_count", 101_452.423_388_833_98),
        (q_dates, False, 0.02, "clock_regression", 101_488.690_269_467_9),
        (q_dates, True, 0.02, "clock_regression", 101_451.073_130_812_09),
        ([date(2024, 7, 1)], True, 0.0, "obs_df", 99_445.605_498_449_21),
    ]
    for obs_d, dc360, div_y, scen, exp_v in cases:
        pv = price_autocall(obs_d, dc360, div_y, scen)
        assert abs(pv - exp_v) < 1e-6, f"autocall {scen} dc360={dc360}: {pv} vs {exp_v}"
    return len(cases)


# --------------------------------------------------------------------------- 6. Rough Bergomi & Selected Models [50]


def price_rbergomi_blp(
    seed: int,
    n_paths: int,
    n_steps: int,
    T: float,
    s0: float,
    strike: float,
    r: float,
    q: float,
    vol: float,
    eta: float,
    hurst: float,
    rho: float,
    qty: float,
) -> float:
    """Exact BLP hybrid Volterra rough Bergomi MC matching ``RoughBergomiEuler``."""
    norms = philox_normals_seq(seed, n_paths * 5 * n_steps).reshape(n_paths, 5 * n_steps)
    dt = T / n_steps
    gamma = hurst - 0.5
    sqrt_2h = math.sqrt(2.0 * hurst)
    l00 = math.sqrt(dt)
    cov = dt ** (gamma + 1.0) / (gamma + 1.0)
    var_i = dt ** (2.0 * gamma + 1.0) / (2.0 * gamma + 1.0)
    l10 = cov / l00
    l11 = math.sqrt(max(var_i - l10 * l10, 0.0))
    alpha = gamma + 1.0
    far_w = np.array([(((m**alpha) - ((m - 1) ** alpha)) / alpha) * (dt**gamma) for m in range(2, n_steps + 1)])
    M = np.zeros((n_steps, 2 * n_steps), dtype=np.float64)
    for k in range(1, n_steps + 1):
        M[k - 1, 2 * (k - 1)] = sqrt_2h * l10
        M[k - 1, 2 * (k - 1) + 1] = sqrt_2h * l11
        for j in range(k - 1):
            M[k - 1, 2 * j] = sqrt_2h * far_w[k - j - 2] * l00
    fbm_all = norms[:, : 2 * n_steps]
    levels = fbm_all @ M.T
    y_prev = np.concatenate([np.zeros((n_paths, 1)), levels[:, :-1]], axis=1)
    z_drive = fbm_all[:, 0::2]
    z_indep = norms[:, 2 * n_steps :: 3]
    z_corr = rho * z_drive + math.sqrt(max(1.0 - rho * rho, 0.0)) * z_indep
    t_grid = np.arange(n_steps) * dt
    v_t = (vol * vol) * np.exp(eta * y_prev - 0.5 * eta * eta * (t_grid ** (2.0 * hurst)))
    log_s = math.log(s0) + np.sum((r - q - 0.5 * v_t) * dt + np.sqrt(v_t * dt) * z_corr, axis=1)
    return qty * math.exp(-r * T) * float(np.mean(np.maximum(np.exp(log_s) - strike, 0.0)))


def verify_rough_bergomi_and_selected_models() -> int:
    """Verify ``test_rough_bergomi.rs`` and ``selected_model.rs``."""
    checked = 0
    T_leap = 366 / 365.0
    seed_rb = derive_seed("EQ_CALL_TEST", "base")
    assert seed_rb == 14654142071378678591

    # Seeded rough Bergomi cases in test_rough_bergomi.rs
    rb_cases = [
        (40_000, 100.0, 0.20, 0.0, 1.9, 0.1, -0.9, 653.2533610966955),
        (30_000, 105.0, 0.22, 0.01, 1.5, 0.12, -0.7, 571.5189319571253),
        (40_000, 100.0, 0.20, 0.0, 1.2, 0.05, -0.8, 752.2389121932066),
        (40_000, 100.0, 0.20, 0.0, 1.2, 0.10, -0.8, 730.2921160932507),
        (40_000, 100.0, 0.20, 0.0, 1.2, 0.25, -0.8, 708.3136454583228),
        (40_000, 100.0, 0.20, 0.0, 1.2, 0.45, -0.8, 711.9311061875208),
        (500, 100.0, 0.20, 0.0, 1.9, 0.1, -0.9, 666.6140700564237),
    ]
    for n_p, strike, vol, r_rate, eta, hurst, rho, exp_v in rb_cases:
        pv = price_rbergomi_blp(seed_rb, n_p, 100, T_leap, 100.0, strike, r_rate, 0.0, vol, eta, hurst, rho, 100.0)
        assert abs(pv - exp_v) < 1e-9, f"rBergomi case {exp_v}: {pv}"
        checked += 1

    # QuantLib BlackCalculator small-eta BS limits
    for r_rate, exp_bs in [(0.0, 797.6435354518616), (0.10, 1329.504575496065)]:
        df_bs = math.exp(-r_rate * T_leap)
        calc = ql.BlackCalculator(
            ql.PlainVanillaPayoff(ql.Option.Call, 100.0), 100.0 / df_bs, 0.20 * math.sqrt(T_leap), df_bs
        )
        assert abs(100.0 * calc.value() - exp_bs) < 1e-10
        checked += 1

    # selected_model.rs: seed("MODEL-GREEKS", "greeks_crn") == 4803100025750112026
    seed_sm = derive_seed("MODEL-GREEKS", "greeks_crn")
    assert seed_sm == 4803100025750112026
    T_sm = 1.0  # 2025-01-01 to 2026-01-01 (non-leap)
    n_sm = 512

    # 6a. MonteCarloRoughBergomi on spot stencil 99, 100, 101
    rb_vals = [
        price_rbergomi_blp(seed_sm, n_sm, 100, T_sm, s, 100.0, 0.0, 0.0, 0.20, 0.8, 0.1, -0.7, 1.0)
        for s in (99.0, 100.0, 101.0)
    ]
    assert abs(rb_vals[1] - 8.156114272679806) < 1e-9
    assert abs((rb_vals[2] - rb_vals[0]) / 2.0 - 0.6635158076398842) < 1e-9
    assert abs((rb_vals[2] - 2.0 * rb_vals[1] + rb_vals[0]) - 0.01523232335519964) < 1e-9
    checked += 3

    # 6b. MonteCarloHeston (Andersen QE-M, 252 steps, psi_c=1.5)
    def price_heston_qe(s0: float) -> float:
        n_steps = 252
        dt = T_sm / n_steps
        kappa, theta, sigma_v, rho, v0 = 2.0, 0.04, 0.6, -0.7, 0.04
        exp_k = math.exp(-kappa * dt)
        one_m_exp = -math.expm1(-kappa * dt)
        int_dec = one_m_exp / kappa
        immig = theta * one_m_exp
        half_immig = 0.5 * immig
        sig_sq_dec = sigma_v * sigma_v * int_dec
        sqrt_dec = math.sqrt(int_dec)
        c2 = 0.5 * dt
        a_times_sig = rho * (1.0 + kappa * c2) - 0.5 * rho * rho * c2 * sigma_v
        one_m_rho_sq = (1.0 - rho) * (1.0 + rho)
        z_all = philox_normals_streams(seed_sm, n_sm, 2 * n_steps)
        total = 0.0
        for p in range(n_sm):
            x = s0
            v = v0
            row_z = z_all[p]
            for st in range(n_steps):
                z0 = row_z[2 * st]
                z1 = row_z[2 * st + 1]
                surv = v * exp_k
                m = surv + immig
                half_w = surv + half_immig
                s2 = sig_sq_dec * half_w
                s2_m = s2 / m
                psi = s2_m / m
                if psi <= 1.5:
                    sqrt_a_ps = sqrt_dec * math.sqrt(half_w / m / (2.0 * (1.0 + math.sqrt(1.0 - 0.5 * psi))))
                    sqrt_a = sigma_v * sqrt_a_ps
                    a_val = sqrt_a * sqrt_a
                    msq = max(m - a_val, 0.0)
                    sqrt_msq = math.sqrt(msq)
                    base = sqrt_msq + sqrt_a * z1
                    v_next = base * base
                    scaled = a_times_sig * sqrt_a_ps
                    scaled_sa = scaled * sqrt_a
                    g = 2.0 * scaled_sa
                    loading = scaled * sqrt_msq
                    innov = scaled_sa * (z1 * z1 - 1.0) + 2.0 * loading * z1
                    lev = innov - (2.0 * loading * loading / (1.0 - g) - 0.5 * (math.log1p(-g) + g))
                else:
                    beta = 2.0 / (s2_m + m)
                    pm = m * beta
                    # log_norm_cdf(-z1)
                    if -z1 > -5.0:
                        lcdf = math.log(NORM_CDF(-z1))
                    else:
                        u = -z1
                        lcdf = -0.5 * u * u - math.log(-u * math.sqrt(2.0 * math.pi)) - math.log1p(1.0 / (u * u))
                    v_next = max(math.log(pm) - lcdf, 0.0) / beta
                    g = (a_times_sig / beta) / sigma_v
                    lev = g * (beta * v_next) - math.log1p(pm * (g / (1.0 - g)))
                integ = 0.5 * dt * v + 0.5 * dt * v_next
                res_var = one_m_rho_sq * integ
                x *= math.exp(lev - 0.5 * res_var + math.sqrt(res_var) * z0)
                v = v_next
            total += max(x - 100.0, 0.0)
        return total / n_sm

    he_vals = [price_heston_qe(s) for s in (99.0, 100.0, 101.0)]
    assert abs(he_vals[1] - 7.3250337937676715) < 1e-9
    assert abs((he_vals[2] - he_vals[0]) / 2.0 - 0.6343949059136706) < 1e-9
    assert abs((he_vals[2] - 2.0 * he_vals[1] + he_vals[0]) - 0.016213055039647983) < 1e-9
    checked += 3

    # 6c. MonteCarloRoughHeston (100 steps, hybrid Volterra kernel)
    def price_rough_heston_mc(s0: float) -> float:
        n_steps = 100
        dt = T_sm / n_steps
        kappa, theta, sig_v, rho, v0, hurst = 2.0, 0.04, 0.3, -0.7, 0.04, 0.1
        alpha = hurst + 0.5
        inv_gamma_a = 1.0 / math.gamma(alpha)
        bridge_std = (dt**hurst) * (0.5 - hurst) / (alpha * math.sqrt(2.0 * hurst))
        scale = (dt**alpha) / alpha
        k_rev = np.array([(((m**alpha) - ((m - 1) ** alpha)) * scale) for m in range(n_steps, 0, -1)])
        sqrt_dt = math.sqrt(dt)
        inv_sqrt_dt = 1.0 / sqrt_dt
        sqrt_1m_rho2 = math.sqrt(1.0 - rho * rho)
        z_all = philox_normals_streams(seed_sm, n_sm, 3 * n_steps)
        total = 0.0
        for p in range(n_sm):
            x, v = s0, v0
            work = np.zeros(n_steps)
            row_z = z_all[p]
            for st in range(n_steps):
                z0, z1, z2 = row_z[3 * st], row_z[3 * st + 1], row_z[3 * st + 2]
                v_curr = max(v, 0.0)
                sv = math.sqrt(v_curr)
                work[st] = kappa * (theta - v_curr) + sig_v * sv * z1 * inv_sqrt_dt
                v_base = float(np.dot(work[: st + 1], k_rev[n_steps - 1 - st : n_steps]))
                v_next = max(v0 + inv_gamma_a * (v_base + sig_v * sv * bridge_std * z2), 0.0)
                z_spot = rho * z1 + sqrt_1m_rho2 * z0
                x *= math.exp(-0.5 * v_curr * dt + sv * sqrt_dt * z_spot)
                v = v_next
            total += max(x - 100.0, 0.0)
        return total / n_sm

    rh_vals = [price_rough_heston_mc(s) for s in (99.0, 100.0, 101.0)]
    assert abs(rh_vals[1] - 7.46213122727415) < 1e-9
    assert abs((rh_vals[2] - rh_vals[0]) / 2.0 - 0.583820664606868) < 1e-9
    assert abs((rh_vals[2] - 2.0 * rh_vals[1] + rh_vals[0]) - 0.02214178596473637) < 1e-9
    checked += 3

    # 6d. RoughHestonFourier (128 GL nodes across (0,1),(1,5),(5,cutoff) and 1024 fractional Adams steps)
    def price_rough_heston_fourier_grid(s0: float, n_adams: int = 1024, gl_n: int = 64, cutoff: float = 120.0) -> float:
        kappa, theta, sig_v, rho, v0, hurst = 2.0, 0.04, 0.3, -0.7, 0.04, 0.1
        alpha = hurst + 0.5
        h_step = T_sm / n_adams
        coef = (h_step**alpha) / math.gamma(alpha + 2.0)
        # Fractional Adams history weights
        j = np.arange(1, n_adams + 1, dtype=np.float64)
        a_init = (j - 1.0) ** (alpha + 1.0) - (j - 1.0 - alpha) * (j**alpha)
        # For lag k = s + 1 - i >= 1: b_k = ((k+1)^(a+1) - 2*k^(a+1) + (k-1)^(a+1))
        ks = np.arange(1, n_adams, dtype=np.float64)
        w_rev = coef * ((ks + 1.0) ** (alpha + 1.0) - 2.0 * (ks**alpha * ks) + (ks - 1.0) ** (alpha + 1.0))
        init_w = coef * a_init
        end_w = coef

        # Fractional integral I^{1-alpha} D(T) weights (Riemann-Liouville)
        # Wait: exact trap/Adams or phi(u) = exp(C(u,T) + v0 * I^{1-a}D(u,T))
        # Using fractional integral kernel of order 1-alpha on [0, T]
        beta_ord = 1.0 - alpha
        c_int = (h_step**beta_ord) / math.gamma(beta_ord + 2.0)
        w_int = np.empty(n_adams + 1, dtype=np.float64)
        # Trap fractional weights on j = 0..N for (T - t_j)^{beta_ord - 1}
        w_int[0] = c_int * ((n_adams - 1.0) ** (beta_ord + 1.0) - (n_adams - 1.0 - beta_ord) * (n_adams**beta_ord))
        for jj in range(1, n_adams):
            k = n_adams - jj
            w_int[jj] = c_int * (
                (k + 1.0) ** (beta_ord + 1.0) - 2.0 * (k ** (beta_ord + 1.0)) + (k - 1.0) ** (beta_ord + 1.0)
            )
        w_int[n_adams] = c_int

        # GL nodes on (0, 1), (1, 5), (5, cutoff)
        gx, gw = np.polynomial.legendre.leggauss(gl_n)
        us, ws = [], []
        for lo, hi in [(0.0, 1.0), (1.0, 5.0), (5.0, cutoff)]:
            us.append(0.5 * (lo + hi) + 0.5 * (hi - lo) * gx)
            ws.append(0.5 * (hi - lo) * gw)
        u_arr = np.concatenate(us)
        w_arr = np.concatenate(ws)

        # Solve Riccati trajectory vectorized across all u_arr frequencies
        u_c = u_arr - 0.5j
        iu = 1j * u_c
        a_r = -0.5 * (u_c * u_c + iu)
        b_r = iu * rho * sig_v - kappa
        c_r = 0.5 * sig_v * sig_v
        a_w = a_r * end_w
        b_w = b_r * end_w
        c_w = c_r * end_w
        inv_ml = 1.0 / (1.0 - b_w)
        chi_scale = 4.0 * c_w * inv_ml * inv_ml
        two_inv_ml = 2.0 * inv_ml

        d_traj = np.zeros((n_adams + 1, len(u_arr)), dtype=np.complex128)
        f_vals = np.zeros((n_adams + 1, len(u_arr)), dtype=np.complex128)
        f_vals[0] = a_r
        for s in range(n_adams):
            hist = f_vals[0] * init_w[s]
            if s > 0:
                hist = hist + w_rev[:s][::-1] @ f_vals[1 : s + 1]
            const = hist + a_w
            chi = chi_scale * const
            d_next = (two_inv_ml * const) / (1.0 + np.sqrt(1.0 - chi))
            d_traj[s + 1] = d_next
            f_vals[s + 1] = a_r + b_r * d_next + c_r * d_next * d_next
        c_term = kappa * theta * h_step * (0.5 * d_traj[0] + np.sum(d_traj[1:-1], axis=0) + 0.5 * d_traj[-1])
        v0_term = v0 * (w_int @ d_traj)
        phi = np.exp(c_term + v0_term)
        m_log = math.log(s0 / 100.0)
        integ = float(np.sum(w_arr * np.real(np.exp(1j * u_arr * m_log) * phi) / (u_arr * u_arr + 0.25)))
        return s0 - (math.sqrt(s0 * 100.0) / math.pi) * integ

    rhf_vals = [price_rough_heston_fourier_grid(s) for s in (99.0, 100.0, 101.0)]
    assert abs(rhf_vals[1] - 7.575068903628221) < 1e-4, f"RoughHestonFourier PV: {rhf_vals[1]}"
    assert abs((rhf_vals[2] - rhf_vals[0]) / 2.0 - 0.5976909621602431) < 1e-5
    assert abs((rhf_vals[2] - 2.0 * rhf_vals[1] + rhf_vals[0]) - 0.020938842227394616) < 1e-5
    checked += 3
    return checked


def main() -> None:
    """Run all independent exotics/equity reference verifications."""
    check_philox_known_answer()
    n1 = verify_commodity_asian()
    n2 = verify_equity_asian_mc()
    n3 = verify_hw1f_exotics()
    n4 = verify_commodity_spot_option()
    n5 = verify_autocallable_day_count()
    n6 = verify_rough_bergomi_and_selected_models()
    total = n1 + n2 + n3 + n4 + n5 + n6
    print(
        f"[PASS] exotics_equity_mc_reference: {total} entries verified "
        f"(commodity_asian={n1}, equity_asian={n2}, hw1f={n3}, "
        f"commodity_spot={n4}, autocall={n5}, rbergomi_selected={n6})."
    )


if __name__ == "__main__":
    main()
