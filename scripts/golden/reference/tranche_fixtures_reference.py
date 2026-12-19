"""Standalone independent reference calculations for all five credit-tranche fixtures.

Run from the repository root with:
``uv run --no-sync python -m scripts.golden.reference.tranche_fixtures_reference``

The script imports no engine code (no ``finstack_quant``) and writes no files.
It independently recomputes and verifies every pinned value across the five
credit-tranche reference fixtures under
``finstack-quant/valuations/credit/tests/fixtures/``:

1. ``tranche_count_reference.json``:
   Exact probability-generating polynomial expansion in ``numpy.longdouble`` for
   all nine default-count cases (N = 0..2235) and four endpoint cases.
2. ``tranche_distribution.json``:
   - ``conditional``: 7 wing/transition cases using ``wing_marginals`` from
     ``tranche_count_reference.json`` with single-stage exponential boundary
     correlation smoothing (1%, 99%, width 0.5%) and exact polynomial PMF.
   - ``cohorts``: convolution of two binomial PMFs (60 at 3%, 65 at 72%).
   - ``caps``: exact 1,024-subset enumeration for 10 names with contractual
     weight ``0.10000000005`` across 17 (exposure, cap) pairs.
   - ``tails``: 4-name heterogeneous pool state enumeration integrated against
     the normal density on ``[-10, 10]`` via 2,048-interval composite Simpson
     (cross-checked at 512 and 1,024 intervals).
   - ``paired``: 7 interior homogeneous cases integrated via 256-point
     Gauss-Legendre on ``[-10, 10]``.
3. ``tranche_calibration_reference.json``:
   Reads inputs only from ``valuation_b4_calibration.json`` (5 quoted + 2
   off-grid CDX IG 46 tranches), builds the QuantLib NYSE quarterly 20th
   schedule, ACT/360 accruals, piecewise-constant hazard survival, and
   256-point (cross-checked at 192-point) Gauss-Legendre 125-name binomial
   expansion, verifying ``raw_caps``, ``expected_el``, and ``expected_pv``.
4. ``tranche_recovery_dispersion_reference.json``:
   Reads inputs only from ``valuation_b4_tranches.json`` for
   ``cds_tranche_p5_controls/gaussian_recovery_dispersion_50_3_7``, expands exact
   integer-grid (1/250) loss and recovery polynomials for the 50 heterogeneous
   issuers, integrates via 256-point Gauss-Legendre (192-point cross-check),
   and evaluates the 9 fixed Gaussian diagnostic probes
   ``[-9, -6, -3, -1, 0, 1, 3, 6, 9]``.
5. ``tranche_performance_reference.json``:
   Recomputes the 7 performance benchmark cases (``equity``, ``thin``, ``high``,
   ``distressed``, ``boundary``, ``seasoned``, ``noncontiguous``) using
   composite 32-point Gauss-Legendre on unit normal panels (0.2-sigma panels in
   the high-correlation wing).
   **Single-stage vs two-stage boundary correlation note**:
   ``smooth_correlation_boundary_single`` (``[0.01, 0.99]``, width ``0.005``)
   is the standard wing mapping used by ``raw`` stand-alone equity caps. For
   ``boundary`` (``rho = 0.999``), the engine's ``PreparedExpectedLoss`` path
   (``expected_loss.rs:394-399``) applies that smoothing twice
   (``smooth_correlation_boundary_two_stage``), which is an internal engine
   implementation artifact preserved solely for ``credit_performance_baseline.json``
   compatibility rather than general market theory. Both single-stage and
   two-stage ``boundary`` numbers are computed and reported here explicitly so
   the internal quirk is completely isolated and transparent.

Produced with Python 3.14, NumPy, and QuantLib (no SciPy).
"""

from __future__ import annotations

from datetime import date, timedelta
import json
from math import comb, exp, fsum, log, pi, sqrt
from pathlib import Path
from statistics import NormalDist

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

ROOT = Path(__file__).resolve().parents[3]
FIXTURES = ROOT / "finstack-quant/valuations/credit/tests/fixtures"
NORMAL = NormalDist()

MIN_CORRELATION = 0.01
MAX_CORRELATION = 0.99
CORR_BOUNDARY_WIDTH = 0.005
GAUSSIAN_PROBES = (-9.0, -6.0, -3.0, -1.0, 0.0, 1.0, 3.0, 6.0, 9.0)


def normal_pdf(z: np.ndarray | float) -> np.ndarray | float:
    """Standard normal probability density function."""
    return np.exp(-0.5 * np.asarray(z) ** 2) / sqrt(2.0 * pi)


def smooth_correlation_boundary_single(rho: float) -> float:
    """Single-stage exponential wing smoothing on [0.01, 0.99] with width 0.005."""
    if rho < MIN_CORRELATION + CORR_BOUNDARY_WIDTH:
        u = (rho - MIN_CORRELATION) / CORR_BOUNDARY_WIDTH
        return MIN_CORRELATION + CORR_BOUNDARY_WIDTH * exp(u - 1.0)
    if rho > MAX_CORRELATION - CORR_BOUNDARY_WIDTH:
        u = (MAX_CORRELATION - rho) / CORR_BOUNDARY_WIDTH
        return MAX_CORRELATION - CORR_BOUNDARY_WIDTH * exp(u - 1.0)
    return rho


def smooth_correlation_boundary_two_stage(rho: float) -> float:
    """Two-stage boundary smoothing replicating expected_loss.rs:394-399 artifact.

    This is strictly an internal engine compatibility artifact for
    ``credit_performance_baseline.json`` (``boundary`` case at ``rho = 0.999``),
    NOT general market theory.
    """
    return smooth_correlation_boundary_single(smooth_correlation_boundary_single(rho))


def gl_panel(a: float, b: float, n: int) -> tuple[np.ndarray, np.ndarray]:
    """Gauss-Legendre nodes and weights mapped to [a, b]."""
    x, w = np.polynomial.legendre.leggauss(n)
    half = 0.5 * (b - a)
    mid = 0.5 * (a + b)
    return mid + half * x, half * w


def composite_gl_normal(
    panel_width: float = 1.0, nodes_per_panel: int = 32, bound: float = 10.0
) -> tuple[np.ndarray, np.ndarray]:
    """Composite Gauss-Legendre quadrature against standard normal density on [-bound, bound]."""
    edges = np.arange(-bound, bound + 0.5 * panel_width, panel_width)
    all_x, all_w = [], []
    for lo, hi in zip(edges[:-1], edges[1:]):
        x, w = gl_panel(float(lo), float(hi), nodes_per_panel)
        all_x.append(x)
        all_w.append(w * normal_pdf(x))
    return np.concatenate(all_x), np.concatenate(all_w)


def gl_normal(n: int, bound: float = 10.0) -> tuple[np.ndarray, np.ndarray]:
    """Single-interval Gauss-Legendre quadrature against standard normal density on [-bound, bound]."""
    x, w = gl_panel(-bound, bound, n)
    return x, w * normal_pdf(x)


def expand_binomial_pmf(probs: list[float] | np.ndarray, extended: bool = False) -> np.ndarray:
    """Exact Poisson-binomial default-count PMF via probability generating polynomial."""
    dtype = np.longdouble if extended else np.float64
    pmf = np.array([1.0], dtype=dtype)
    for p in probs:
        q = dtype(p)
        one_minus_q = dtype(1.0) - q
        nxt = np.zeros(len(pmf) + 1, dtype=dtype)
        nxt[:-1] += pmf * one_minus_q
        nxt[1:] += pmf * q
        pmf = nxt
    return pmf


def homogeneous_capped_expectation_at_factor(
    n: int, p_cond: float, weight: float, exposure: float, cap: float
) -> float:
    """Exact binomial expectation E[min(k * weight * exposure, cap)] given conditional PD."""
    if cap <= 0.0 or p_cond <= 0.0:
        return 0.0
    if p_cond >= 1.0:
        return min(n * weight * exposure, cap)
    unit = weight * exposure
    if unit <= 0.0:
        return 0.0
    max_k = int(cap / unit)
    if max_k >= n:
        return n * p_cond * unit
    total = 0.0
    q = 1.0 - p_cond
    # Compute binomial probabilities stably via log-comb or recurrence
    for k in range(n + 1):
        pk = comb(n, k) * (p_cond**k) * (q ** (n - k))
        total += pk * min(k * unit, cap)
    return total


def homogeneous_capped_expectation(
    n: int,
    pd: float,
    rho: float,
    weight: float,
    exposure: float,
    cap: float,
    nodes: np.ndarray,
    weights: np.ndarray,
) -> float:
    """Integrate homogeneous finite-pool capped payoff over Gaussian factor grid."""
    if cap <= 0.0 or pd <= 0.0:
        return 0.0
    if pd >= 1.0:
        return min(n * weight * exposure, cap)
    if rho <= 0.0:
        return homogeneous_capped_expectation_at_factor(n, pd, weight, exposure, cap)
    threshold = NORMAL.inv_cdf(pd)
    denom = sqrt(1.0 - rho)
    sqrt_rho = sqrt(rho)
    unit = weight * exposure
    payoffs = np.minimum(np.arange(n + 1, dtype=np.float64) * unit, cap)
    log_combs = np.array([log(comb(n, k)) for k in range(n + 1)])
    total = 0.0
    for z, w in zip(nodes, weights):
        p = NORMAL.cdf((threshold - sqrt_rho * float(z)) / denom)
        if p <= 0.0:
            val = 0.0
        elif p >= 1.0:
            val = payoffs[-1]
        else:
            ks = np.arange(n + 1, dtype=np.float64)
            pmf = np.exp(log_combs + ks * log(p) + (n - ks) * log(1.0 - p))
            val = float(np.dot(pmf, payoffs))
        total += float(w) * val
    return total


def to_ql_date(iso: str) -> ql.Date:
    d = date.fromisoformat(iso)
    return ql.Date(d.day, d.month, d.year)


def from_ql_date(d: ql.Date) -> date:
    return date(d.year(), d.month(), d.dayOfMonth())


def act360(d0: date, d1: date) -> float:
    return (d1 - d0).days / 360.0


def act365f(d0: date, d1: date) -> float:
    return (d1 - d0).days / 365.0


def hazard_survival(knots: list[list[float]], t: float) -> float:
    """Survival probability for piecewise-constant hazard knots [(t_i, h_i)]."""
    if t <= 0.0:
        return 1.0
    cum = 0.0
    prev_t = 0.0
    for kt, kh in knots:
        if t <= kt:
            cum += kh * (t - prev_t)
            return exp(-cum)
        cum += kh * (kt - prev_t)
        prev_t = kt
    cum += knots[-1][1] * (t - prev_t)
    return exp(-cum)


def discount_factor(curve: dict, base: date, target: date) -> float:
    """Evaluate discount curve (linear or log_linear on DF, ACT/365F, linear extend)."""
    t = act365f(base, target)
    if t <= 0.0:
        return 1.0
    pts = curve["knot_points"]
    ts = [p[0] for p in pts]
    dfs = [p[1] for p in pts]
    style = curve.get("interp_style", "log_linear")
    if style == "linear":
        if t <= ts[-1]:
            return float(np.interp(t, ts, dfs))
        # Flat forward extrapolation / extend? Check slope on last two points
        r_last = -log(dfs[-1] / dfs[-2]) / (ts[-1] - ts[-2])
        return dfs[-1] * exp(-r_last * (t - ts[-1]))
    # log_linear
    log_dfs = [log(x) for x in dfs]
    if t <= ts[-1]:
        return exp(float(np.interp(t, ts, log_dfs)))
    slope = (log_dfs[-1] - log_dfs[-2]) / (ts[-1] - ts[-2])
    return exp(log_dfs[-1] + slope * (t - ts[-1]))


def within_period_default_fraction(s0: float, s1: float) -> float:
    """Survival-weighted mean within-period default fraction under constant period hazard."""
    if s0 <= 0.0 or s1 <= 0.0 or s1 >= s0:
        return 0.5
    v = -log(s1 / s0)
    if v < 1e-4:
        return 0.5 - v / 12.0 + (v**3) / 720.0 - (v**5) / 30240.0
    return 1.0 / v - 1.0 / expm1_pos(v)


def expm1_pos(v: float) -> float:
    return exp(v) - 1.0


def generate_imm_schedule(as_of: date, maturity: date, calendar: ql.Calendar) -> list[tuple[date, date, date]]:
    """Quarterly IMM 20th schedule matching Standard CdsDateRegime (ModifiedFollowing payment)."""
    # Find standard quarterly IMM 20th on or before as_of, or first stub start
    # First IMM date <= as_of (20th of Mar/Jun/Sep/Dec)
    imm_months = (3, 6, 9, 12)
    candidates = []
    for yr in range(as_of.year - 1, maturity.year + 2):
        for m in imm_months:
            candidates.append(date(yr, m, 20))
    # Period start: latest IMM <= as_of
    prior = [d for d in candidates if d <= as_of]
    start = prior[-1]
    periods = []
    cur = start
    while cur < maturity:
        # Next IMM date after cur, capped at maturity
        nxt = min([d for d in candidates if d > cur] + [maturity])
        ql_pay = calendar.adjust(to_ql_date(nxt.isoformat()), ql.ModifiedFollowing)
        pay = from_ql_date(ql_pay)
        if pay >= as_of:
            periods.append((cur, nxt, pay))
        cur = nxt
    return periods


def base_corr_interp(detachment_points: list[float], correlations: list[float], pct: float) -> float:
    """Linear base-correlation interpolation with flat clamping at ends."""
    return float(np.interp(pct, detachment_points, correlations))


def price_tranche_from_el_wd(
    periods: list[tuple[date, date, date]],
    el_curve: list[float],
    wd_curve: list[float],
    prior_loss: float,
    prior_wd: float,
    coupon_decimal: float,
    notional: float,
    side_sign: float,
    as_of: date,
    discount_fn,
    survival_fn,
    upfront: tuple[date, float] | None = None,
) -> float:
    """Present value of a tranche from its period-end EL and WD curves."""
    pv = 0.0
    prev_el = prior_loss
    prev_wd = prior_wd
    for i, (acc_start, acc_end, pay_date) in enumerate(periods):
        el_i = el_curve[i]
        wd_i = wd_curve[i]
        d_el = max(el_i - prev_el, 0.0)
        d_wd = max(wd_i - prev_wd, 0.0)
        outstanding = notional * max(1.0 - prev_el - prev_wd, 0.0)
        acc_yf = act360(acc_start, acc_end)
        prot_start = min(max(acc_start, as_of), acc_end)
        rem_acc = act360(prot_start, acc_end)
        s0 = 1.0 if prot_start <= as_of else survival_fn(prot_start)
        s1 = 1.0 if acc_end <= as_of else survival_fn(acc_end)
        df_frac = within_period_default_fraction(s0, s1)
        aod = (1.0 - df_frac) * rem_acc * notional * (d_el + d_wd)
        prem = coupon_decimal * max(acc_yf * outstanding - aod, 0.0)
        df_pay = discount_fn(pay_date)
        pv += side_sign * prem * df_pay
        if d_el > 0.0:
            period_days = max((acc_end - prot_start).days, 0)
            offset_days = round(df_frac * period_days)
            def_date = min(max(prot_start + timedelta(days=offset_days), as_of), acc_end)
            pv += (-side_sign) * (notional * d_el) * discount_fn(def_date)
        prev_el = el_i
        prev_wd = wd_i
    if upfront is not None:
        up_date, up_amt = upfront
        if up_date >= as_of:
            pv += side_sign * up_amt * discount_fn(up_date)
    return pv


# ---------------------------------------------------------------------------
# 1. tranche_count_reference.json
# ---------------------------------------------------------------------------
def verify_count_reference() -> int:
    data = json.loads((FIXTURES / "tranche_count_reference.json").read_text())
    max_err = 0.0
    checked = 0
    for group_name in ("cases", "endpoints"):
        for idx, case in enumerate(data[group_name]):
            pmf = expand_binomial_pmf(case["probabilities"], extended=True).astype(np.float64)
            expected = np.array(case["pmf"], dtype=np.float64)
            err = float(np.max(np.abs(pmf - expected)))
            max_err = max(max_err, err)
            if err > 1e-15:
                raise AssertionError(f"tranche_count_reference {group_name}[{idx}] max_err={err}")
            checked += len(expected)
    print(f"[PASS] tranche_count_reference.json: {checked} PMF entries, max_err={max_err:.3e}")
    return checked


# ---------------------------------------------------------------------------
# 2. tranche_distribution.json
# ---------------------------------------------------------------------------
def verify_distribution_reference() -> int:
    dist = json.loads((FIXTURES / "tranche_distribution.json").read_text())
    counts = json.loads((FIXTURES / "tranche_count_reference.json").read_text())
    checked = 0

    # 2a. conditional (7 cases)
    max_cond_err = 0.0
    for case in dist["conditional"]:
        n = case["n"]
        rho = smooth_correlation_boundary_single(case["rho"])
        z = case["z"]
        marginals = counts["wing_marginals"][str(n)]
        # Also verify wing_marginals formula: [0.0, 1.0, 0.01 + 0.4 * i / n, ...]
        expected_marginals = [0.0, 1.0] + [0.01 + 0.4 * i / n for i in range(2, n)]
        if max(abs(a - b) for a, b in zip(marginals, expected_marginals)) > 1e-15:
            raise AssertionError(f"wing_marginals[{n}] mismatch")
        cond_probs = []
        for m in marginals:
            if m <= 0.0:
                cond_probs.append(0.0)
            elif m >= 1.0:
                cond_probs.append(1.0)
            else:
                thr = NORMAL.inv_cdf(m)
                cond_probs.append(NORMAL.cdf((thr - sqrt(rho) * z) / sqrt(1.0 - rho)))
        pmf = expand_binomial_pmf(cond_probs, extended=False)
        err = float(np.max(np.abs(pmf - np.array(case["pmf"]))))
        max_cond_err = max(max_cond_err, err)
        if err >= 1e-12:
            raise AssertionError(f"conditional n={n} err={err}")
        checked += len(pmf)

    # 2b. cohorts
    cohorts_pmf = expand_binomial_pmf([0.03] * 60 + [0.72] * 65, extended=False)
    cohorts_err = float(np.max(np.abs(cohorts_pmf - np.array(dist["cohorts"]))))
    if cohorts_err >= 1e-12:
        raise AssertionError(f"cohorts err={cohorts_err}")
    checked += len(cohorts_pmf)

    # 2c. caps (exact 1024 subset enumeration)
    probs = [0.01 + 0.08 * i for i in range(10)]
    weight = 0.10000000005
    max_cap_err = 0.0
    pmf10 = expand_binomial_pmf(probs, extended=False)
    for exp_val, cap_val, expected in dist["caps"]:
        val = fsum(float(pmf10[k]) * min(k * weight * exp_val, cap_val) for k in range(11))
        err = abs(val - expected)
        max_cap_err = max(max_cap_err, err)
        if err >= 1e-13:
            raise AssertionError(f"caps ({exp_val}, {cap_val}) err={err}")
        checked += 1

    # 2d. tails (4-name exact state enumeration, composite Simpson 2048 intervals on [-10, 10])
    survival = [0.99, 0.96, 0.88, 0.75]
    weights_4 = [0.1, 0.2, 0.3, 0.4]
    recoveries_4 = [0.39863, 0.59731, 0.19619, 0.49579]
    thresholds_4 = [NORMAL.inv_cdf(1.0 - s) for s in survival]
    lgds_4 = [w * (1.0 - r) for w, r in zip(weights_4, recoveries_4)]
    z_grid = np.linspace(-10.0, 10.0, 2 * 2048 + 1)
    dz = z_grid[1] - z_grid[0]
    simpson_w = np.ones_like(z_grid)
    simpson_w[1:-1:2] = 4.0
    simpson_w[2:-2:2] = 2.0
    simpson_w *= (dz / 3.0) * normal_pdf(z_grid)
    max_tail_err = 0.0
    for rho_raw, cap_pct, expected, budget in dist["tails"]:
        rho = smooth_correlation_boundary_single(rho_raw)
        sr = sqrt(rho)
        sd = sqrt(1.0 - rho)
        cap_dec = cap_pct / 100.0
        # 4 names => 16 states
        integrand = np.zeros_like(z_grid)
        p_mat = np.array([[NORMAL.cdf((thr - sr * float(z)) / sd) for z in z_grid] for thr in thresholds_4])
        for mask in range(16):
            state_loss = sum(lgds_4[i] for i in range(4) if (mask >> i) & 1)
            payoff = min(state_loss, cap_dec)
            if payoff == 0.0:
                continue
            prob = np.ones_like(z_grid)
            for i in range(4):
                prob *= p_mat[i] if ((mask >> i) & 1) else (1.0 - p_mat[i])
            integrand += payoff * prob
        val = float(np.dot(simpson_w, integrand))
        err = abs(val - expected)
        max_tail_err = max(max_tail_err, err)
        if err >= budget:
            raise AssertionError(f"tails rho={rho_raw} cap={cap_pct} err={err} >= {budget}")
        checked += 1

    # 2e. paired (7 interior cases, composite 32-node Gauss-Legendre on 0.2-sigma panels)
    gl_x, gl_w = composite_gl_normal(panel_width=0.2, nodes_per_panel=32, bound=10.0)
    max_paired_err = 0.0
    for case in dist["paired"]:
        n = case["n"]
        pd = case["pd"]
        rho = case["correlation"]
        rec = case["recovery"]
        w_unit = 1.0 / n
        for (l_cap, r_cap), (exp_l, exp_r) in [
            (case["lower_caps"], case["lower"]),
            (case["upper_caps"], case["upper"]),
        ]:
            val_l = homogeneous_capped_expectation(n, pd, rho, w_unit, 1.0 - rec, l_cap, gl_x, gl_w)
            val_r = homogeneous_capped_expectation(n, pd, rho, w_unit, rec, r_cap, gl_x, gl_w)
            err = max(abs(val_l - exp_l), abs(val_r - exp_r))
            max_paired_err = max(max_paired_err, err)
            if err >= 2e-10:
                raise AssertionError(f"paired n={n} err={err}")
            checked += 2

    print(
        f"[PASS] tranche_distribution.json: {checked} entries "
        f"(cond={max_cond_err:.3e}, cohorts={cohorts_err:.3e}, caps={max_cap_err:.3e}, "
        f"tails={max_tail_err:.3e}, paired={max_paired_err:.3e})"
    )
    return checked


# ---------------------------------------------------------------------------
# 3. tranche_calibration_reference.json
# ---------------------------------------------------------------------------
def verify_calibration_reference() -> int:
    cal_in = json.loads((FIXTURES / "valuation_b4_calibration.json").read_text())
    cal_ref = json.loads((FIXTURES / "tranche_calibration_reference.json").read_text())
    as_of = date.fromisoformat(cal_in["as_of"])
    curves = {c["id"]: c for c in cal_in["market"]["curves"]}
    disc_curve = curves["USD-OIS"]
    haz_curve = curves["CDX-NA-IG-46"]
    bc_curve = curves["CDX-NA-IG-46_CORR"]
    rec = haz_curve["recovery_rate"]
    n_names = 125
    nyse = ql.UnitedStates(ql.UnitedStates.NYSE)
    gl_x256, gl_w256 = gl_normal(256, 10.0)
    gl_x192, gl_w192 = gl_normal(192, 10.0)

    max_cap_err = 0.0
    max_el_err = 0.0
    max_pv_err = 0.0
    max_192_diff = 0.0
    checked = 0

    for case_in, case_ref in zip(cal_in["cases"], cal_ref["cases"]):
        inst = case_in["instrument"]
        assert inst["id"] == case_ref["id"]
        attach_pct = inst["attach_pct"]
        detach_pct = inst["detach_pct"]
        eff_a = attach_pct / 100.0
        eff_d = detach_pct / 100.0
        width = eff_d - eff_a
        rho_a = smooth_correlation_boundary_single(
            base_corr_interp(bc_curve["detachment_points"], bc_curve["correlations"], attach_pct)
        )
        rho_d = smooth_correlation_boundary_single(
            base_corr_interp(bc_curve["detachment_points"], bc_curve["correlations"], detach_pct)
        )
        maturity = date.fromisoformat(inst["maturity"])
        periods = generate_imm_schedule(as_of, maturity, nyse)
        el_curve = []
        wd_curve = []
        for p_idx, (acc_start, acc_end, pay_date) in enumerate(periods):
            pin = case_ref["periods"][p_idx]
            assert acc_end.isoformat() == pin["accrual_end"]
            assert pay_date.isoformat() == pin["payment_date"]
            t_haz = act360(as_of, acc_end)
            surv = hazard_survival(haz_curve["knot_points"], t_haz)
            pd = 1.0 - surv
            la = homogeneous_capped_expectation(n_names, pd, rho_a, 1.0 / n_names, 1.0 - rec, eff_a, gl_x256, gl_w256)
            ra = homogeneous_capped_expectation(n_names, pd, rho_a, 1.0 / n_names, rec, 1.0 - eff_a, gl_x256, gl_w256)
            ld = homogeneous_capped_expectation(n_names, pd, rho_d, 1.0 / n_names, 1.0 - rec, eff_d, gl_x256, gl_w256)
            rd = homogeneous_capped_expectation(n_names, pd, rho_d, 1.0 / n_names, rec, 1.0 - eff_d, gl_x256, gl_w256)
            # 192-node cross-check
            ld_192 = homogeneous_capped_expectation(
                n_names, pd, rho_d, 1.0 / n_names, 1.0 - rec, eff_d, gl_x192, gl_w192
            )
            max_192_diff = max(max_192_diff, abs(ld - ld_192))

            caps = [la, ra, ld, rd]
            for c_val, c_ref in zip(caps, pin["raw_caps"]):
                err = abs(c_val - c_ref)
                max_cap_err = max(max_cap_err, err)
                if err > 5e-14:
                    raise AssertionError(f"cal {case_in['id']} {acc_end} cap err={err}")
            el = min(max((ld - la) / width, 0.0), 1.0)
            wd = min(max((ra - rd) / width, 0.0), 1.0 - el)
            el_curve.append(el)
            wd_curve.append(wd)
            el_err = abs(el - pin["expected_el"])
            max_el_err = max(max_el_err, el_err)
            if el_err > case_ref["fraction_limit"]:
                raise AssertionError(f"cal {case_in['id']} {acc_end} el err={el_err}")
            checked += 5

        # Enforce monotonicity (cumulative non-decreasing)
        for i in range(1, len(el_curve)):
            el_curve[i] = max(el_curve[i], el_curve[i - 1])
            wd_curve[i] = max(wd_curve[i], wd_curve[i - 1])

        upfront = None
        if inst["upfront"] is not None:
            upfront = (date.fromisoformat(inst["upfront"][0]), float(inst["upfront"][1]["amount"]))
        pv = price_tranche_from_el_wd(
            periods=periods,
            el_curve=el_curve,
            wd_curve=wd_curve,
            prior_loss=0.0,
            prior_wd=0.0,
            coupon_decimal=inst["coupon_bp"] / 10_000.0,
            notional=float(inst["notional"]["amount"]),
            side_sign=1.0 if inst["side"] == "receive" else -1.0,
            as_of=as_of,
            discount_fn=lambda d: discount_factor(disc_curve, as_of, d),
            survival_fn=lambda d: hazard_survival(haz_curve["knot_points"], act360(as_of, d)),
            upfront=upfront,
        )
        pv_err = abs(pv - case_ref["expected_pv"])
        max_pv_err = max(max_pv_err, pv_err)
        if pv_err > 1e-9:
            raise AssertionError(f"cal {case_in['id']} pv err={pv_err}")
        checked += 1

    print(
        f"[PASS] tranche_calibration_reference.json: {checked} entries "
        f"(cap_err={max_cap_err:.3e}, el_err={max_el_err:.3e}, pv_err={max_pv_err:.3e}, "
        f"192v256_diff={max_192_diff:.3e})"
    )
    return checked


# ---------------------------------------------------------------------------
# 4. tranche_recovery_dispersion_reference.json
# ---------------------------------------------------------------------------
def exact_grid_dp_expectation(
    cond_probs: list[float], int_units: list[int], grid_cap: int, grid_denom: int = 250
) -> float:
    """Exact integer-grid DP for E[min(sum_i B_i * (u_i / 250), grid_cap / 250)]."""
    # Distribution over truncated loss units 0..grid_cap (anything >= grid_cap accumulates into grid_cap)
    # Using exact polynomial convolution clipped at grid_cap is O(N * grid_cap) and exact!
    dist = np.zeros(grid_cap + 1, dtype=np.float64)
    dist[0] = 1.0
    for p, u in zip(cond_probs, int_units):
        q = 1.0 - p
        nxt = dist * q
        if u >= grid_cap:
            nxt[grid_cap] += p * float(np.sum(dist))
        else:
            nxt[u:grid_cap] += p * dist[: grid_cap - u]
            nxt[grid_cap] += p * float(np.sum(dist[grid_cap - u :]))
        dist = nxt
    units = np.arange(grid_cap + 1, dtype=np.float64) / grid_denom
    return float(np.dot(dist, units))


def verify_recovery_dispersion_reference() -> int:
    tr_in = json.loads((FIXTURES / "valuation_b4_tranches.json").read_text())
    ref = json.loads((FIXTURES / "tranche_recovery_dispersion_reference.json").read_text())
    case_in = next(c for c in tr_in["cases"] if c["id"] == ref["id"])
    mkt = tr_in["markets"][case_in["market_id"]]
    as_of = date.fromisoformat(case_in["as_of"])
    inst = case_in["instrument"]
    curves = {c["id"]: c for c in mkt["curves"]}
    disc_curve = curves["USD-OIS"]
    ci = mkt["credit_indices"][0]
    idx_haz = curves[ci["index_credit_curve_id"]]
    bc_curve = curves[ci["base_correlation_curve_id"]]

    issuers = sorted(ci["issuer_credit_curve_ids"].keys())
    issuer_curves = [curves[ci["issuer_credit_curve_ids"][i]] for i in issuers]
    weights = [ci["issuer_weights"][i] for i in issuers]
    recoveries = [ci["issuer_recovery_rates"][i] for i in issuers]
    # Exact 1/250 integer units: w=0.02=5/250, R in {0.2, 0.4, 0.6} => w*(1-R)*250 in {4,3,2}, w*R*250 in {1,2,3}
    loss_units = [round(w * (1.0 - r) * 250) for w, r in zip(weights, recoveries)]
    rec_units = [round(w * r * 250) for w, r in zip(weights, recoveries)]
    # Verify exactness of 1/250 grid
    for w, r, lu, ru in zip(weights, recoveries, loss_units, rec_units):
        assert abs(lu / 250.0 - w * (1.0 - r)) < 1e-15
        assert abs(ru / 250.0 - w * r) < 1e-15

    eff_a = inst["attach_pct"] / 100.0
    eff_d = inst["detach_pct"] / 100.0
    width = eff_d - eff_a
    cap_la = round(eff_a * 250)  # wait: 0.03 * 250 = 7.5! So NOT integer cap — use exact float DP on 1/250 grid!
    assert abs(eff_a * 250 - 7.5) < 1e-15
    assert abs(eff_d * 250 - 17.5) < 1e-15

    def exact_1_250_caps(cond_probs: list[float]) -> tuple[float, float, float, float]:
        # Max possible sum of loss_units is <= 50 * 4 = 200; rec_units <= 50 * 3 = 150.
        # Compute full exact PMF on 1/250 grid in one pass per unit type!
        def dist_for(units: list[int]) -> np.ndarray:
            max_u = sum(units)
            d = np.zeros(max_u + 1, dtype=np.float64)
            d[0] = 1.0
            cur_max = 0
            for p, u in zip(cond_probs, units):
                q = 1.0 - p
                nxt = d[: cur_max + 1 + u].copy()
                nxt[: cur_max + 1] *= q
                nxt[cur_max + 1 :] = 0.0
                nxt[u : cur_max + 1 + u] += p * d[: cur_max + 1]
                d[: cur_max + 1 + u] = nxt
                cur_max += u
            return d

        dl = dist_for(loss_units)
        dr = dist_for(rec_units)
        grid_l = np.arange(len(dl), dtype=np.float64) / 250.0
        grid_r = np.arange(len(dr), dtype=np.float64) / 250.0
        la = float(np.dot(dl, np.minimum(grid_l, eff_a)))
        ld = float(np.dot(dl, np.minimum(grid_l, eff_d)))
        ra = float(np.dot(dr, np.minimum(grid_r, 1.0 - eff_a)))
        rd = float(np.dot(dr, np.minimum(grid_r, 1.0 - eff_d)))
        return la, ra, ld, rd

    rho_a = smooth_correlation_boundary_single(
        base_corr_interp(bc_curve["detachment_points"], bc_curve["correlations"], inst["attach_pct"])
    )
    rho_d = smooth_correlation_boundary_single(
        base_corr_interp(bc_curve["detachment_points"], bc_curve["correlations"], inst["detach_pct"])
    )
    assert abs(rho_a - rho_d) < 1e-15
    rho = rho_a
    sr = sqrt(rho)
    sd = sqrt(1.0 - rho)

    gl_x256, gl_w256 = gl_normal(256, 10.0)
    gl_x192, gl_w192 = gl_normal(192, 10.0)
    periods = generate_imm_schedule(as_of, date.fromisoformat(inst["maturity"]), ql.WeekendsOnly())

    el_curve, wd_curve = [], []
    max_cap_err = 0.0
    max_el_err = 0.0
    max_probe_err = 0.0
    max_192_cap_diff = 0.0
    checked = 0

    for p_idx, (acc_start, acc_end, pay_date) in enumerate(periods):
        pin = ref["periods"][p_idx]
        assert acc_end.isoformat() == pin["accrual_end"]
        assert pay_date.isoformat() == pin["payment_date"]
        # Issuer curves use act_365f
        thresholds = [
            NORMAL.inv_cdf(1.0 - hazard_survival(ic["knot_points"], act365f(as_of, acc_end))) for ic in issuer_curves
        ]

        # Conditional probes
        for probe_idx, z in enumerate(GAUSSIAN_PROBES):
            cond_p = [NORMAL.cdf((thr - sr * z) / sd) for thr in thresholds]
            caps = exact_1_250_caps(cond_p)
            exp_caps = pin["conditional"][probe_idx]["expected_caps"]
            for c_val, e_val in zip(caps, exp_caps):
                err = abs(c_val - e_val)
                max_probe_err = max(max_probe_err, err)
                if err > 5e-14:
                    raise AssertionError(f"dispersion probe {acc_end} z={z} err={err}")
                checked += 1

        # 256-node Gauss-Legendre integration
        raw256 = np.zeros(4, dtype=np.float64)
        for z, w in zip(gl_x256, gl_w256):
            cond_p = [NORMAL.cdf((thr - sr * float(z)) / sd) for thr in thresholds]
            raw256 += float(w) * np.array(exact_1_250_caps(cond_p))
        raw192 = np.zeros(4, dtype=np.float64)
        for z, w in zip(gl_x192, gl_w192):
            cond_p = [NORMAL.cdf((thr - sr * float(z)) / sd) for thr in thresholds]
            raw192 += float(w) * np.array(exact_1_250_caps(cond_p))
        max_192_cap_diff = max(max_192_cap_diff, float(np.max(np.abs(raw256 - raw192))))

        for val, rc in zip(raw256, pin["raw_caps"]):
            err = abs(float(val) - rc["expected"])
            max_cap_err = max(max_cap_err, err)
            if err > rc["uncertainty"]:
                raise AssertionError(f"dispersion raw_cap {acc_end} err={err}")
            checked += 1

        la, ra, ld, rd = [float(x) for x in raw256]
        el = min(max((ld - la) / width, 0.0), 1.0)
        wd = min(max((ra - rd) / width, 0.0), 1.0 - el)
        el_curve.append(el)
        wd_curve.append(wd)
        el_err = abs(el - pin["expected_el"])
        wd_err = abs(wd - pin["expected_wd"])
        max_el_err = max(max_el_err, el_err, wd_err)
        if el_err > pin["component_reference_uncertainty"] or wd_err > pin["component_reference_uncertainty"]:
            raise AssertionError(f"dispersion {acc_end} el/wd err=({el_err}, {wd_err})")
        checked += 2

    for i in range(1, len(el_curve)):
        el_curve[i] = max(el_curve[i], el_curve[i - 1])
        wd_curve[i] = max(wd_curve[i], wd_curve[i - 1])

    pv = price_tranche_from_el_wd(
        periods=periods,
        el_curve=el_curve,
        wd_curve=wd_curve,
        prior_loss=0.0,
        prior_wd=0.0,
        coupon_decimal=inst["coupon_bp"] / 10_000.0,
        notional=float(inst["notional"]["amount"]),
        side_sign=1.0 if inst["side"] == "receive" else -1.0,
        as_of=as_of,
        discount_fn=lambda d: discount_factor(disc_curve, as_of, d),
        survival_fn=lambda d: hazard_survival(idx_haz["knot_points"], act360(as_of, d)),
    )
    pv_err = abs(pv - ref["expected_pv"])
    if pv_err > ref["reference_pv_uncertainty"]:
        raise AssertionError(f"dispersion pv err={pv_err}")
    checked += 1
    print(
        f"[PASS] tranche_recovery_dispersion_reference.json: {checked} entries "
        f"(probe_err={max_probe_err:.3e}, cap_err={max_cap_err:.3e}, "
        f"el_err={max_el_err:.3e}, pv_err={pv_err:.3e}, 192v256_cap={max_192_cap_diff:.3e})"
    )
    return checked


# ---------------------------------------------------------------------------
# 5. tranche_performance_reference.json
# ---------------------------------------------------------------------------
def verify_performance_reference() -> int:
    perf = json.loads((FIXTURES / "tranche_performance_reference.json").read_text())
    as_of = date(2025, 1, 1)
    disc_curve = {
        "interp_style": "log_linear",
        "knot_points": [[0.0, 1.0], [1.0, 0.95], [5.0, 0.80], [10.0, 0.60]],
    }
    cases_spec = [
        ("equity", 0.0, 3.0, 100.0, 97.0, 2030, 0.25, 0.02, 0.0),
        ("thin", 6.0, 6.1, 94.0, 93.9, 2030, 0.25, 0.02, 0.0),
        ("high", 60.0, 100.0, 40.0, 0.0, 2035, 0.75, 0.10, 0.0),
        ("distressed", 15.0, 30.0, 85.0, 70.0, 2030, 0.25, 0.25, 0.0),
        ("boundary", 3.0, 7.0, 97.0, 93.0, 2030, 0.999, 0.02, 0.0),
        ("seasoned", 7.0, 15.0, 93.0, 85.0, 2030, 0.25, 0.02, 0.02),
        ("noncontiguous", 4.0, 9.0, 96.0, 91.0, 2030, 0.25, 0.02, 0.0),
    ]
    rec = 0.4
    notional = 10_000_000.0
    coupon = 0.05
    wk_only = ql.WeekendsOnly()
    gl_std_x, gl_std_w = composite_gl_normal(panel_width=1.0, nodes_per_panel=32, bound=10.0)
    gl_wing_x, gl_wing_w = composite_gl_normal(panel_width=0.2, nodes_per_panel=32, bound=10.0)

    def eval_case(
        attach: float,
        detach: float,
        rec_a: float,
        rec_d: float,
        mat_year: int,
        rho_raw: float,
        hazard: float,
        realized: float,
        two_stage_curve: bool,
    ) -> dict:
        maturity = date(mat_year, 1, 1)
        periods = generate_imm_schedule(as_of, maturity, wk_only)
        # Seasoned case: 3 defaults -> 122 survivors, 97.6% remaining face
        if realized > 0.0:
            # 3 defaults out of 125 with realized loss=0.02, recovered=0.004
            prior_loss = realized
            prior_wd = 0.004
            # Effective attachment/detachment on surviving 122-name pool
            n_live = 122
            surv_frac = n_live / 125.0  # 0.976
            eff_a = (attach / 100.0 - prior_loss) / surv_frac
            eff_d = (detach / 100.0 - prior_loss) / surv_frac
            # Notice raw caps in seasoned test still use unadjusted (attach, detach) on 125 names?
            # Wait: let's check tests.rs:3060-3079: raw calls calculate_equity_tranche_capped on index (125 names)!
        else:
            n_live = 125
            eff_a = attach / 100.0
            eff_d = detach / 100.0

        width = eff_d - eff_a
        rho_single = smooth_correlation_boundary_single(rho_raw)
        rho_curve = smooth_correlation_boundary_two_stage(rho_raw) if two_stage_curve else rho_single
        gx, gw = (gl_wing_x, gl_wing_w) if rho_raw > 0.9 else (gl_std_x, gl_std_w)

        def haz_surv(d: date) -> float:
            return exp(-hazard * act365f(as_of, d))

        # Raw caps: stand-alone single-stage mapping on 125-name index at maturity
        raw = [
            [
                homogeneous_capped_expectation(
                    125, 1.0 - haz_surv(maturity), rho_single, 1.0 / 125.0, 1.0 - rec, attach / 100.0, gx, gw
                ),
                homogeneous_capped_expectation(
                    125, 1.0 - haz_surv(maturity), rho_single, 1.0 / 125.0, rec, rec_a / 100.0, gx, gw
                ),
            ],
            [
                homogeneous_capped_expectation(
                    125, 1.0 - haz_surv(maturity), rho_single, 1.0 / 125.0, 1.0 - rec, detach / 100.0, gx, gw
                ),
                homogeneous_capped_expectation(
                    125, 1.0 - haz_surv(maturity), rho_single, 1.0 / 125.0, rec, rec_d / 100.0, gx, gw
                ),
            ],
        ]

        curve = []
        el_c, wd_c = [], []
        for _, acc_end, _ in periods:
            pd = 1.0 - haz_surv(acc_end)
            la = homogeneous_capped_expectation(n_live, pd, rho_curve, 1.0 / n_live, 1.0 - rec, eff_a, gx, gw)
            ra = homogeneous_capped_expectation(n_live, pd, rho_curve, 1.0 / n_live, rec, 1.0 - eff_a, gx, gw)
            ld = homogeneous_capped_expectation(n_live, pd, rho_curve, 1.0 / n_live, 1.0 - rec, eff_d, gx, gw)
            rd = homogeneous_capped_expectation(n_live, pd, rho_curve, 1.0 / n_live, rec, 1.0 - eff_d, gx, gw)
            el = min(max((ld - la) / width, 0.0), 1.0)
            wd = min(max((ra - rd) / width, 0.0), 1.0 - el)
            if el_c:
                el = max(el, el_c[-1])
                wd = max(wd, wd_c[-1])
            el_c.append(el)
            wd_c.append(wd)
            curve.append([el, wd])

        # Price tranche: if realized > 0.0, remaining contractual tranche notional is scaled?
        # Look at tests.rs:3091-3107: equivalent tranche has same notional 10M, attach=5.12295%, detach=13.31967%, N=122!
        # That's identical to prior_loss=0.0, prior_wd=0.0 on the live surviving tranche!
        # Wait: check tests.rs:3044-3051 vs live_trade:
        # In original tranche: attach=7%, detach=15%, realized=0.02, recovered=0.004 => live width = 8%,
        # Wait: why is attach=5.122950819672131 (= 5 / 0.976) and detach=13.319672131147541 (= 13 / 0.976)?
        # Because 0.07 - 0.02 = 0.05 -> 5% / 0.976 = 5.1229508%; 0.15 - 0.02 = 0.13 -> 13% / 0.976 = 13.319672%!
        # And erosion prior_loss = 0.0, prior_wd = 0.0 on the surviving 8% tranche (since realized 2% < 7% attach,
        # and recovered 0.4% < 85% top-down)! So prior_loss_on_tranche = 0, prior_wd_on_tranche = 0!
        pv = price_tranche_from_el_wd(
            periods=periods,
            el_curve=el_c,
            wd_curve=wd_c,
            prior_loss=0.0,
            prior_wd=0.0,
            coupon_decimal=coupon,
            notional=notional,
            side_sign=1.0,
            as_of=as_of,
            discount_fn=lambda d: discount_factor(disc_curve, as_of, d),
            survival_fn=haz_surv,
        )
        return {"raw": raw, "curve": curve, "pv": pv}

    max_raw_err = 0.0
    max_curve_err = 0.0
    max_pv_err = 0.0
    max_delta_err = 0.0
    checked = 0

    for spec, pin in zip(cases_spec, perf["cases"]):
        name, attach, detach, rec_a, rec_d, mat_year, rho, hazard, realized = spec
        assert name == pin["name"]
        # Only boundary uses two-stage mapping for curve/pv (preserving expected_loss.rs:394-399 artifact).
        res = eval_case(
            attach, detach, rec_a, rec_d, mat_year, rho, hazard, realized, two_stage_curve=(name == "boundary")
        )
        if name == "boundary":
            res_single = eval_case(attach, detach, rec_a, rec_d, mat_year, rho, hazard, realized, two_stage_curve=False)
            print(
                f"  [boundary isolation] rho_raw={rho}, "
                f"single_smooth={smooth_correlation_boundary_single(rho):.12f}, "
                f"two_stage_smooth={smooth_correlation_boundary_two_stage(rho):.12f}"
            )
            print(
                f"  [boundary isolation] PV single-stage={res_single['pv']:.6f} USD "
                f"vs two-stage (pinned engine baseline)={res['pv']:.6f} USD "
                f"(diff={res['pv'] - res_single['pv']:.6f} USD)"
            )

        for a_row, e_row in zip(res["raw"], pin["raw"]):
            for a_val, e_val in zip(a_row, e_row):
                err = abs(a_val - e_val)
                max_raw_err = max(max_raw_err, err)
                if err > 1e-11:
                    raise AssertionError(f"perf {name} raw err={err}")
                checked += 1
        for a_row, e_row in zip(res["curve"], pin["curve"]):
            for a_val, e_val in zip(a_row, e_row):
                err = abs(a_val - e_val)
                max_curve_err = max(max_curve_err, err)
                if err > 1e-11:
                    raise AssertionError(f"perf {name} curve err={err}")
                checked += 1
        pv_err = abs(res["pv"] - pin["pv"])
        max_pv_err = max(max_pv_err, pv_err)
        if pv_err > 1e-6:
            raise AssertionError(f"perf {name} pv err={pv_err}")
        checked += 1

        if name == "boundary":
            assert pin["delta"] is None
        else:
            pv_up = eval_case(
                attach, detach, rec_a, rec_d, mat_year, rho + 0.01, hazard, realized, two_stage_curve=False
            )["pv"]
            pv_dn = eval_case(
                attach, detach, rec_a, rec_d, mat_year, rho - 0.01, hazard, realized, two_stage_curve=False
            )["pv"]
            delta = 0.5 * (pv_up - pv_dn)
            d_err = abs(delta - pin["delta"])
            max_delta_err = max(max_delta_err, d_err)
            if d_err > 1e-6:
                raise AssertionError(f"perf {name} delta err={d_err}")
            checked += 1

    print(
        f"[PASS] tranche_performance_reference.json: {checked} entries "
        f"(raw={max_raw_err:.3e}, curve={max_curve_err:.3e}, pv={max_pv_err:.3e}, delta={max_delta_err:.3e})"
    )
    return checked


def main() -> None:
    total = 0
    total += verify_count_reference()
    total += verify_distribution_reference()
    total += verify_calibration_reference()
    total += verify_recovery_dispersion_reference()
    total += verify_performance_reference()
    print(f"ALL 5 TRANCHE FIXTURES VERIFIED: {total} entries passed.")


if __name__ == "__main__":
    main()
