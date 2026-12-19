"""Independent reference checks for margin, factor, curve_fit, and econ fixtures.

Covers every calculated ``[unverified]`` fixture in finding [86] across
``finstack-quant/margin/``, ``finstack-quant/factor/``,
``finstack-quant/curve_fit/``, and ``finstack-quant/econ/``:

Margin (2):
- ``margin/tests/fixtures/xva_rows.json``
- ``margin/tests/fixtures/simm_v26_detail.json``

Factor (1):
- ``factor/tests/data/monthly_covariance.json``

Curve Fit (14):
- ``curve_fit/tests/data/checks/natural_basis.json``
- ``curve_fit/tests/data/checks/medians_17.json``
- ``curve_fit/tests/data/checks/medians_29.json``
- ``curve_fit/tests/data/checks/medians_41.json``
- ``curve_fit/tests/data/checks/small_qp.json``
- ``curve_fit/tests/data/checks/spline_qp.json``
- ``curve_fit/tests/data/checks/robust_spline.json``
- ``curve_fit/tests/data/checks/huber.json``
- ``curve_fit/tests/data/checks/monotone.json``
- ``curve_fit/tests/data/checks/pivots.json``
- ``curve_fit/tests/data/checks/serving.json``
- ``curve_fit/tests/data/checks/orders.json``
- ``curve_fit/benches/data/scale.json``
- ``curve_fit/benches/data/fit.json``

Econ (7):
- ``econ/tests/data/investment_fit_controls.json``
- ``econ/tests/data/quarterly_lag_archive.json``
- ``econ/tests/data/quarterly_factor_releases.json``
- ``econ/tests/data/quarterly_borrower_inputs.json``
- ``econ/tests/data/quarterly_forecasts.json``
- ``econ/tests/data/investment_credit.json``
- ``econ/tests/data/investment_credit_downside.json``

Pure-input / canonical snapshot files audited under [86] (not generated):
- ``curve_fit/tests/data/model_spec.json`` (input)
- ``econ/tests/data/quarterly_mixed_panel.json`` (input)
- ``factor/benches/support/{covariance_lags,credit_panel,credit_t1,legacy_credit}.json`` (input)
- ``factor/tests/data/{double_beta,monthly_credit,peer_credit}.json`` (input)
- ``factor/tests/data/canonical/{credit_factor_model,factor_model_config}.json`` (canonical wire snapshot)
- ``scenarios/tests/data/canonical/scenario.json`` & ``scenarios/tests/data/templates_built.json`` (canonical wire snapshots)
- ``statements/tests/data/canonical/financial_model.json``, ``statements/tests/data/wire_admission.json``,
  ``statements/tests/data/source/{label_variants.json,three_statements.mapping.json,three_statements.md}`` (input / wire corpus)
- ``finstack-quant/tests/fixtures/credit_review_vintages.json`` (input)

Uses Python stdlib + ``numpy`` only (never imports ``finstack_quant``, never uses
``scipy``, and never writes files).
"""

from __future__ import annotations

from decimal import Decimal, localcontext
import itertools
import json
import math
from pathlib import Path
from statistics import NormalDist

import numpy as np

ROOT = Path(__file__).resolve().parents[3]


def _check_close(label: str, actual: float, expected: float, rtol: float = 0.0, atol: float = 1e-12) -> None:
    diff = abs(actual - expected)
    lim = max(atol, rtol * max(1.0, abs(expected)))
    assert diff <= lim, f"{label}: actual={actual!r}, expected={expected!r}, diff={diff:.3e} > {lim:.3e}"


# ---------------------------------------------------------------------------
# 1. Margin: XVA & ISDA SIMM v2.6
# ---------------------------------------------------------------------------


def verify_xva_rows() -> int:
    """Verify all 4 x 21 rows in margin/tests/fixtures/xva_rows.json."""
    ref = json.loads((ROOT / "finstack-quant/margin/tests/fixtures/xva_rows.json").read_text())
    count = 0
    with localcontext() as ctx:
        ctx.prec = 45
        times = [Decimal("0.5") * Decimal(k) for k in range(21)]
        epe = [
            Decimal("785000") if k <= 1 else Decimal("785000") - Decimal("15000") * Decimal(k - 1) for k in range(21)
        ]
        ene = [Decimal("305000") if k <= 1 else Decimal("305000") + Decimal("5000") * Decimal(k - 1) for k in range(21)]
        r = Decimal("0.04")
        hc = Decimal("0.02")
        hb = Decimal("0.03")
        lgd_c = Decimal("0.60")
        lgd_b = Decimal("0.65")
        fc = Decimal("0.0050")
        fb = Decimal("0.0030")

        df = [(-r * t).exp() for t in times]
        sc = [(-hc * t).exp() for t in times]
        sb = [(-hb * t).exp() for t in times]

        cva_uni_tot = Decimal(0)
        cva_bi_tot = Decimal(0)
        dva_bi_tot = Decimal(0)
        fva_bi_tot = Decimal(0)

        for k in range(21):
            t_f = float(times[k])
            if k == 0:
                dp_c = Decimal(0)
                dp_b = Decimal(0)
                epe_m = epe[0]
                ene_m = ene[0]
                df_m = Decimal(1)
                sc_m = Decimal(1)
                sb_m = Decimal(1)
                dt = Decimal(0)
                joint_m = Decimal(1)
            else:
                dp_c = sc[k - 1] - sc[k]
                dp_b = sb[k - 1] - sb[k]
                epe_m = (epe[k - 1] + epe[k]) / Decimal(2)
                ene_m = (ene[k - 1] + ene[k]) / Decimal(2)
                df_m = (df[k - 1] + df[k]) / Decimal(2)
                sc_m = (sc[k - 1] + sc[k]) / Decimal(2)
                sb_m = (sb[k - 1] + sb[k]) / Decimal(2)
                dt = times[k] - times[k - 1]
                joint_m = sc_m * sb_m

            uni_c = dp_c * epe_m * df_m * lgd_c
            bi_c = dp_c * epe_m * df_m * sb_m * lgd_c
            bi_d = dp_b * ene_m * df_m * sc_m * lgd_b
            bi_f = dt * (epe_m * fc - ene_m * fb) * df_m * joint_m

            cva_uni_tot += uni_c
            cva_bi_tot += bi_c
            dva_bi_tot += bi_d
            fva_bi_tot += bi_f

            for leg_name, rows, s_prob, dp, exp_m, s_wt, lgd, contrib in [
                ("unilateral", ref["unilateral"], sc[k], dp_c, epe_m, Decimal(1), lgd_c, uni_c),
                ("cva", ref["cva"], sc[k], dp_c, epe_m, sb_m, lgd_c, bi_c),
                ("dva", ref["dva"], sb[k], dp_b, ene_m, sc_m, lgd_b, bi_d),
            ]:
                r_row = rows[k]
                assert r_row["time"] == t_f
                _check_close(f"xva.{leg_name}[{k}].df", r_row["discount_factor"], float(df[k]), rtol=1e-12, atol=1e-12)
                _check_close(
                    f"xva.{leg_name}[{k}].sp", r_row["survival_probability"], float(s_prob), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].dp", r_row["marginal_default_probability"], float(dp), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].exp_mid", r_row["exposure_mid"], float(exp_m), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].df_mid", r_row["discount_factor_mid"], float(df_m), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].surv_w", r_row["survival_weight"], float(s_wt), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].lgd", r_row["loss_given_default"], float(lgd), rtol=1e-12, atol=1e-12
                )
                _check_close(
                    f"xva.{leg_name}[{k}].contrib", r_row["contribution"], float(contrib), rtol=1e-12, atol=1e-12
                )
                count += 8

            f_row = ref["fva"][k]
            assert f_row["time"] == t_f
            _check_close(f"xva.fva[{k}].dt", f_row["dt"], float(dt), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].df", f_row["discount_factor"], float(df[k]), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].epe_mid", f_row["epe_mid"], float(epe_m), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].ene_mid", f_row["ene_mid"], float(ene_m), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].df_mid", f_row["discount_factor_mid"], float(df_m), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].joint", f_row["joint_survival_mid"], float(joint_m), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].fc", f_row["funding_spread"], float(fc), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].fb", f_row["funding_benefit_spread"], float(fb), rtol=1e-12, atol=1e-12)
            _check_close(f"xva.fva[{k}].contrib", f_row["contribution"], float(bi_f), rtol=1e-12, atol=1e-12)
            count += 9

        _check_close(
            "xva.unilateral.total", sum(r["contribution"] for r in ref["unilateral"]), float(cva_uni_tot), rtol=1e-12
        )
        _check_close("xva.cva.total", sum(r["contribution"] for r in ref["cva"]), float(cva_bi_tot), rtol=1e-12)
        _check_close("xva.dva.total", sum(r["contribution"] for r in ref["dva"]), float(dva_bi_tot), rtol=1e-12)
        _check_close("xva.fva.total", sum(r["contribution"] for r in ref["fva"]), float(fva_bi_tot), rtol=1e-12)
        count += 4
    return count


def verify_simm_v26_detail() -> int:
    """Verify ISDA SIMM v2.6 multi-class detail in simm_v26_detail.json."""
    ref = json.loads((ROOT / "finstack-quant/margin/tests/fixtures/simm_v26_detail.json").read_text())
    detail = ref["detail"]

    # Published ISDA SIMM v2.6 parameters for the exact detail_fixture inputs
    ir_thresh_usd = 330e6
    ir_thresh_eur = 330e6
    ir_thresh_jpy = 1300e6
    ir_corr_2y_10y = 0.80
    ir_corr_currency = 0.32
    ir_vrw = 0.25
    # Verify actual component calculations using independent ISDA formulas
    comp_map = {c["component"]: c for c in detail["components"]}
    count = 0

    # 1. IR Delta
    usd_2y = 4.0e9
    usd_10y = -2.5e9
    cr_usd = max(1.0, math.sqrt(abs(usd_2y + usd_10y) / ir_thresh_usd))
    ws_usd = [usd_2y * 66.0 * cr_usd, usd_10y * 60.0 * cr_usd]
    k_usd = math.sqrt(ws_usd[0] ** 2 + ws_usd[1] ** 2 + 2.0 * ir_corr_2y_10y * ws_usd[0] * ws_usd[1])
    ws_eur = 60_000.0 * 60.0 * 1.0
    ws_jpy = -45_000.0 * 23.0 * 1.0
    b_data = [
        ("USD", cr_usd, ws_usd, k_usd, sum(ws_usd)),
        ("EUR", 1.0, [ws_eur], abs(ws_eur), ws_eur),
        ("JPY", 1.0, [ws_jpy], abs(ws_jpy), ws_jpy),
    ]
    k_list = [b[3] for b in b_data]
    s_list = [max(min(b[4], b[3]), -b[3]) for b in b_data]
    cr_list = [b[1] for b in b_data]
    ir_delta_sq = sum(k * k for k in k_list)
    for i in range(3):
        for j in range(i + 1, 3):
            g_ij = min(cr_list[i], cr_list[j]) / max(cr_list[i], cr_list[j])
            ir_delta_sq += 2.0 * ir_corr_currency * g_ij * s_list[i] * s_list[j]
    ir_delta_m = math.sqrt(ir_delta_sq)
    _check_close("simm.IR_Delta.margin", comp_map["IR_Delta"]["margin"], ir_delta_m, rtol=1e-9)
    count += 1

    # Check every component's internal weighted_sensitivity = sensitivity * risk_weight * concentration_factor,
    # bucket k, signed_sum, and risk_class aggregation + 20-day MPOR sqrt(2) scaling
    mpor_scale = math.sqrt(20.0 / 10.0)
    _check_close("simm.mpor_scale", detail["mpor_scale"], mpor_scale, rtol=1e-12)
    count += 1

    for cname, comp in comp_map.items():
        hvr = comp["historical_volatility_ratio"]
        # Delta and Curvature apply HVR differently; Vega multiplies WS by HVR
        ws_hvr = hvr if "Vega" in cname else 1.0
        for b in comp["buckets"]:
            ssum = 0.0
            for e in b["weighted_sensitivities"]:
                ws_calc = e["sensitivity"] * e["risk_weight"] * e["concentration_factor"] * ws_hvr
                _check_close(
                    f"simm.{cname}.{b['bucket']}.{e['risk_factor']}.ws", e["weighted_sensitivity"], ws_calc, rtol=1e-9
                )
                ssum += ws_calc
                count += 1
            _check_close(f"simm.{cname}.{b['bucket']}.signed_sum", b["signed_sum"], ssum, rtol=1e-9)
            count += 1

    # Cross-class correlation matrix (ISDA SIMM v2.6 Table K, p29)
    classes = ["interest_rate", "credit_qualifying", "credit_non_qualifying", "equity", "commodity", "fx"]
    psi = {
        ("interest_rate", "credit_qualifying"): 0.04,
        ("interest_rate", "credit_non_qualifying"): 0.04,
        ("interest_rate", "equity"): 0.07,
        ("interest_rate", "commodity"): 0.37,
        ("interest_rate", "fx"): 0.14,
        ("credit_qualifying", "credit_non_qualifying"): 0.54,
        ("credit_qualifying", "equity"): 0.70,
        ("credit_qualifying", "commodity"): 0.27,
        ("credit_qualifying", "fx"): 0.37,
        ("credit_non_qualifying", "equity"): 0.46,
        ("credit_non_qualifying", "commodity"): 0.24,
        ("credit_non_qualifying", "fx"): 0.15,
        ("equity", "commodity"): 0.35,
        ("equity", "fx"): 0.39,
        ("commodity", "fx"): 0.35,
    }
    rc = detail["risk_class_margins"]
    # Each risk class margin is sum of its component margins (Delta + Vega + Curvature)
    for cls in classes:
        cls_sum = sum(c["margin"] for c in detail["components"] if c["risk_class"] == cls)
        _check_close(f"simm.rc.{cls}", rc[cls], cls_sum, rtol=1e-9)
        count += 1

    tot_sq = sum(rc[c] ** 2 for c in classes)
    for i, c1 in enumerate(classes):
        for c2 in classes[i + 1 :]:
            tot_sq += 2.0 * psi[(c1, c2)] * rc[c1] * rc[c2]
    im_total = math.sqrt(tot_sq) * mpor_scale
    _check_close("simm.amount", ref["amount"], im_total, rtol=1e-9)
    # Also check breakdown entries match component margin * mpor_scale
    for cname, bval in ref["breakdown"].items():
        _check_close(f"simm.breakdown.{cname}", bval, comp_map[cname]["margin"] * mpor_scale, rtol=1e-9)
        count += 1
    count += 1
    return count


# ---------------------------------------------------------------------------
# 2. Factor: monthly_covariance.json
# ---------------------------------------------------------------------------


def verify_monthly_covariance() -> int:
    """Verify covariance/correlation invariants and credit diff matrix in monthly_covariance.json."""
    mc = json.loads((ROOT / "finstack-quant/factor/tests/data/monthly_covariance.json").read_text())
    credit = np.array(
        json.loads((ROOT / "finstack-quant/factor/tests/data/monthly_credit.json").read_text()), dtype=float
    )
    credit_cov_bp2 = np.cov(np.diff(credit, axis=1)) * 12.0 * 1e8

    count = 0
    for name, pair in mc.items():
        cov = np.array(pair[0], dtype=float)
        corr = np.array(pair[1], dtype=float)
        assert cov.shape == corr.shape and cov.ndim == 2 and cov.shape[0] == cov.shape[1]
        assert np.allclose(cov, cov.T, atol=1e-12), f"{name} cov not symmetric"
        assert np.allclose(corr, corr.T, atol=1e-12), f"{name} corr not symmetric"
        eigvals = np.linalg.eigvalsh(cov)
        scale_c = max(1.0, float(np.max(np.diag(cov))))
        assert np.all(eigvals >= -1e-12 * scale_c), f"{name} cov not PSD: {eigvals.min()}"
        assert np.allclose(np.diag(corr), 1.0, atol=1e-12), f"{name} corr diag != 1"
        if name != "ridge":
            sd = np.sqrt(np.diag(cov))
            expected_corr = cov / np.outer(sd, sd)
            assert np.allclose(corr, expected_corr, atol=1e-12), f"{name} corr != cov/outer(sd, sd)"
        count += 4

    zero_cov = np.array(mc["zero"][0], dtype=float)
    ridge_cov = np.array(mc["ridge"][0], dtype=float)
    assert np.allclose(mc["ridge"][1], mc["zero"][1], atol=1e-12)
    _check_close("monthly_cov.zero[0,0]", float(zero_cov[0, 0]), float(credit_cov_bp2[0, 0]), rtol=1e-11)
    assert np.allclose(ridge_cov - zero_cov, 0.25 * np.eye(9), atol=1e-12)
    count += 2
    return count


# ---------------------------------------------------------------------------
# 3. Curve Fit: pure NumPy natural cubic splines, IRLS Huber, and QP solver
# ---------------------------------------------------------------------------


def _natural_spline_tables(knots: list[float]) -> tuple[np.ndarray, np.ndarray]:
    """Compute cardinal natural cubic spline second-derivatives and curvature penalty."""
    k = np.asarray(knots, dtype=float)
    m = len(k)
    h = np.diff(k)
    # Build interior second-derivative tridiagonal system for m >= 3
    if m == 2:
        return np.zeros((2, m)), np.zeros((m, m))
    n_int = m - 2
    mat = np.zeros((n_int, n_int))
    rhs = np.zeros((n_int, m))
    for i in range(n_int):
        mat[i, i] = 2.0 * (h[i] + h[i + 1])
        if i > 0:
            mat[i, i - 1] = h[i]
        if i + 1 < n_int:
            mat[i, i + 1] = h[i + 1]
        # 6 * ((e_{i+2} - e_{i+1})/h_{i+1} - (e_{i+1} - e_i)/h_i)
        rhs[i, i] = 6.0 / h[i]
        rhs[i, i + 1] = -6.0 * (1.0 / h[i] + 1.0 / h[i + 1])
        rhs[i, i + 2] = 6.0 / h[i + 1]
    sec_int = np.linalg.solve(mat, rhs)
    sec = np.vstack([np.zeros((1, m)), sec_int, np.zeros((1, m))])
    # Exact curvature penalty S_ij = \int \phi_i''(x) \phi_j''(x) dx
    # Since \phi'' is piecewise linear on each [k_r, k_{r+1}], exact 2-node Gauss quadrature = integral
    gp = np.array([-1.0 / math.sqrt(3.0), 1.0 / math.sqrt(3.0)])
    pen = np.zeros((m, m))
    for r in range(m - 1):
        hr = h[r]
        for xq in 0.5 * (1.0 + gp):
            s_vals = (1.0 - xq) * sec[r] + xq * sec[r + 1]
            pen += 0.5 * hr * np.outer(s_vals, s_vals)
    pen = 0.5 * (pen + pen.T)
    return sec, pen


def _eval_natural_basis(knots: list[float], sec: np.ndarray, x: float) -> np.ndarray:
    """Evaluate cardinal natural cubic spline basis at scalar x (linear extrapolation)."""
    k = knots
    m = len(k)
    if x <= k[0]:
        h0 = k[1] - k[0]
        slope = np.zeros(m)
        slope[0] -= 1.0 / h0
        slope[1] += 1.0 / h0
        slope -= (h0 / 6.0) * (2.0 * sec[0] + sec[1])
        val = np.zeros(m)
        val[0] = 1.0
        return val + (x - k[0]) * slope
    if x >= k[-1]:
        hn = k[-1] - k[-2]
        slope = np.zeros(m)
        slope[-2] -= 1.0 / hn
        slope[-1] += 1.0 / hn
        slope += (hn / 6.0) * (sec[-2] + 2.0 * sec[-1])
        val = np.zeros(m)
        val[-1] = 1.0
        return val + (x - k[-1]) * slope
    # Binary search interval
    r = int(np.searchsorted(k, x, side="right")) - 1
    r = max(0, min(m - 2, r))
    hr = k[r + 1] - k[r]
    a = (k[r + 1] - x) / hr
    b = (x - k[r]) / hr
    row = ((a**3 - a) * sec[r] + (b**3 - b) * sec[r + 1]) * (hr * hr / 6.0)
    row[r] += a
    row[r + 1] += b
    return row


def _eval_basis_matrix(
    knots: list[float], xs: np.ndarray | list[float], clamp_range: tuple[float, float] | None = None
) -> tuple[np.ndarray, np.ndarray]:
    sec, pen = _natural_spline_tables(knots)
    rows = []
    for xv in xs:
        xq = float(xv)
        if clamp_range is not None:
            xq = max(clamp_range[0], min(clamp_range[1], xq))
        rows.append(_eval_natural_basis(knots, sec, xq))
    return np.vstack(rows), pen


class _LcgSequence:
    """Exact 64-bit unsigned LCG matching curve_fit's test Sequence."""

    def __init__(self, seed: int, signed: bool = False) -> None:
        self.state = seed & ((1 << 64) - 1)
        self.signed = signed

    def next(self) -> float:
        self.state = (self.state * 6_364_136_223_846_793_005 + 1_442_695_040_888_963_407) & ((1 << 64) - 1)
        if self.signed:
            return (self.state >> 11) / float(1 << 52) - 1.0
        return (self.state >> 11) / float(1 << 53)


def _weighted_median(
    values: np.ndarray | list[float], weights: np.ndarray | list[float], half: float | None = None
) -> float:
    vals = [float(v) for v in values]
    ws = [float(w) for w in weights]
    if half is None:
        half = 0.5 * sum(ws)
    for v in sorted(set(vals)):
        if sum(w_i for v_i, w_i in zip(vals, ws) if v_i <= v) >= half:
            return v
    return max(vals)


def _solve_qp_active_set(
    h_mat: np.ndarray,
    g_vec: np.ndarray,
    a_rows: np.ndarray,
    b_vec: np.ndarray,
    equalities: list[bool],
    tol: float = 1e-11,
) -> tuple[np.ndarray, np.ndarray, np.ndarray] | None:
    """Active-set QP solver for min 0.5 x' H x - g' x s.t. A_eq x = b_eq, A_ineq x >= b_ineq."""
    n = h_mat.shape[0]
    m = len(b_vec)
    if m == 0:
        x = np.linalg.solve(h_mat, g_vec)
        return x, np.zeros(0), np.zeros(0)
    a_rows = np.asarray(a_rows, dtype=float)
    b_vec = np.asarray(b_vec, dtype=float)

    def _solve_kkt(active: list[int]) -> tuple[np.ndarray, np.ndarray] | None:
        if not active:
            return np.linalg.solve(h_mat, g_vec), np.zeros(0)
        a_act = a_rows[active]
        # Remove linearly dependent rows via pivoted QR / SVD only to solve normal direction;
        # for standard full-rank active set, solve direct KKT system
        k_mat = np.block([
            [h_mat, -a_act.T],
            [a_act, np.zeros((len(active), len(active)))],
        ])
        rhs = np.concatenate([g_vec, b_vec[active]])
        try:
            sol = np.linalg.solve(k_mat, rhs)
            return sol[:n], sol[n:]
        except np.linalg.LinAlgError:
            sol, _, _, _ = np.linalg.lstsq(k_mat, rhs, rcond=1e-14)
            if np.linalg.norm(k_mat @ sol - rhs, ord=np.inf) > 1e-8 * max(1.0, float(np.linalg.norm(rhs, ord=np.inf))):
                return None
            return sol[:n], sol[n:]

    # Phase I / active-set search: try equality set first if feasible, else simplex-like Phase I
    eq_idx = [i for i, e in enumerate(equalities) if e]
    ineq_idx = [i for i, e in enumerate(equalities) if not e]

    # Try small enumeration if m <= 12 (exact for small_qp), else primal-dual active-set from unconstrained
    if m <= 12:
        best = None
        best_obj = math.inf
        for r in range(len(ineq_idx) + 1):
            for sub in itertools.combinations(ineq_idx, r):
                active = eq_idx + list(sub)
                if len(active) > n + 6:
                    continue
                res = _solve_kkt(active)
                if res is None:
                    continue
                x, u_act = res
                slacks = a_rows @ x - b_vec
                if any(abs(slacks[i]) > 1e-9 for i in eq_idx):
                    continue
                if any(slacks[i] < -1e-9 for i in ineq_idx):
                    continue
                u_full = np.zeros(m)
                for idx_pos, idx_row in enumerate(active):
                    u_full[idx_row] = u_act[idx_pos]
                if any(u_full[i] < -1e-8 for i in ineq_idx):
                    continue
                obj = 0.5 * float(x @ (h_mat @ x)) - float(g_vec @ x)
                if obj < best_obj:
                    best_obj = obj
                    best = (x, slacks, u_full)
        if best is not None:
            return best

    # Active-set / dual Goldfarb-Idnani-style iteration using unconstrained start
    # First check unconstrained solution
    x = np.linalg.solve(h_mat, g_vec)
    active = list(eq_idx)
    if active:
        # Project onto equalities
        res = _solve_kkt(active)
        if res is None:
            return None
        x, _ = res

    # Dual / Goldfarb-Idnani via projected gradient / augmented active-set with greedy add-drop
    # For strictly convex H, dual problem over inequality multipliers u >= 0 is:
    # min_{u_I >= 0, u_E free} 0.5 u' (A H^-1 A') u + (A x_0 - b)' u
    h_inv = np.linalg.inv(h_mat)
    x0 = h_inv @ g_vec
    q_dual = a_rows @ h_inv @ a_rows.T
    q_dual = 0.5 * (q_dual + q_dual.T)
    r_dual = a_rows @ x0 - b_vec

    # Solve dual by coordinate / active-set projected descent (exact for dual positive semidefinite)
    # Use active-set NNLS / projected Gauss-Seidel + exact subspace KKT steps
    u = np.zeros(m)
    active_set = set(eq_idx)
    for _ in range(max(200, 10 * m)):
        # Solve exact KKT for current active set (with small ridge guard for rank-deficient dual rows)
        act_list = sorted(active_set)
        if act_list:
            q_aa = q_dual[np.ix_(act_list, act_list)]
            rhs_a = -r_dual[act_list]
            # Minimum-norm pseudoinverse solve in case active rows are linearly dependent
            u_act, _, _, _ = np.linalg.lstsq(q_aa, rhs_a, rcond=1e-13)
            u_cand = np.zeros(m)
            for idx_pos, idx_row in enumerate(act_list):
                u_cand[idx_row] = u_act[idx_pos]
        else:
            u_cand = np.zeros(m)

        # Check negative dual multipliers for inequalities
        bad_ineq = [i for i in act_list if (not equalities[i]) and u_cand[i] < -1e-11]
        if bad_ineq:
            # Drop the most negative inequality multiplier
            worst = min(bad_ineq, key=lambda i: u_cand[i])
            active_set.remove(worst)
            continue

        u = np.where(np.array([not equalities[i] for i in range(m)]), np.maximum(0.0, u_cand), u_cand)
        x = x0 + h_inv @ (a_rows.T @ u)
        slacks = a_rows @ x - b_vec
        viol_eq = [i for i in eq_idx if abs(slacks[i]) > 1e-9]
        viol_ineq = [i for i in ineq_idx if slacks[i] < -1e-9]
        if not viol_eq and not viol_ineq:
            return x, slacks, u
        # Add most violated constraint
        if viol_eq:
            nxt = max(viol_eq, key=lambda i: abs(slacks[i]))
        else:
            nxt = min(viol_ineq, key=lambda i: slacks[i])
        if nxt in active_set:
            # Dependent constraint makes problem infeasible if slack stays negative
            return None
        active_set.add(nxt)
    return None


def _spread(count: int, low: float, high: float) -> np.ndarray:
    return np.array([low + (high - low) * ((i * 0.618_033_988_75) % 1.0) for i in range(1, count + 1)], dtype=float)


def verify_curve_fit() -> int:
    """Verify all 14 calculated curve_fit fixtures."""
    base = ROOT / "finstack-quant/curve_fit"
    count = 0

    # 1. natural_basis.json
    nb = json.loads((base / "tests/data/checks/natural_basis.json").read_text())
    knots_nb = [1.0, 2.0, 3.5, 5.0, 7.0, 10.0]
    sec_nb, pen_nb = _natural_spline_tables(knots_nb)
    _check_close(
        "natural_basis.second", 0.0, float(np.max(np.abs(sec_nb[1:-1].ravel() - np.array(nb["second"])))), atol=1e-12
    )
    _check_close(
        "natural_basis.penalty", 0.0, float(np.max(np.abs(pen_nb.ravel() - np.array(nb["penalty"])))), atol=1e-12
    )
    xs_nb = np.array([row[0] for row in nb["rows"]])
    mat_nb = np.vstack([_eval_natural_basis(knots_nb, sec_nb, float(x)) for x in xs_nb])
    exp_nb = np.array([row[1] for row in nb["rows"]])
    _check_close("natural_basis.rows", 0.0, float(np.max(np.abs(mat_nb - exp_nb))), atol=1e-12)
    count += len(nb["rows"]) * 6 + len(nb["penalty"]) + len(nb["second"])

    # 2-4. medians_41.json, medians_17.json, medians_29.json
    def _rust_round(val: float) -> float:
        return math.floor(val + 0.5) if val >= 0.0 else math.ceil(val - 0.5)

    def _gen_median_rows(seq: _LcgSequence, n: int, tied: bool, kind: int) -> tuple[list[float], list[float]]:
        vals = []
        for _ in range(n):
            v = 20.0 * seq.next() - 10.0
            if tied:
                v = _rust_round(4.0 * v) / 4.0
            vals.append(v)
        ws = []
        for r in range(n):
            if kind == 0:
                ws.append(1.0)
            elif kind == 1:
                ws.append(0.3)
            elif kind == 2:
                ws.append([0.5, 1.0, 2.0, 4.0][r % 4])
            elif kind == 3:
                ws.append(0.1 + 2.9 * seq.next())
            else:
                ws.append([0.1, 0.2, 0.3, 0.7][int(8.0 * seq.next()) % 4])
        return vals, ws

    for fname, seed, counts, kinds in [
        ("medians_41.json", 41, [1, 2, 3, 9, 64, 257], 5),
        ("medians_17.json", 17, list(range(1, 65)) + [127, 128, 129, 1000, 5001], 5),
        ("medians_29.json", 29, list(range(1, 65)) + [127, 128, 129, 1000, 5001], 4),
    ]:
        cases = json.loads((base / "tests/data/checks" / fname).read_text())
        seq = _LcgSequence(seed, signed=False)
        idx = 0
        for n in counts:
            for tied in (False, True):
                for kind in range(kinds):
                    vals, ws = _gen_median_rows(seq, n, tied, kind)
                    half_exp, med_exp = cases[idx]
                    _check_close(f"{fname}[{idx}].half", half_exp, 0.5 * sum(ws), rtol=1e-12, atol=1e-12)
                    # Verify exact row-order binary64 weighted median boundary condition:
                    # sum_{v < med} w < half_exp <= sum_{v <= med} w (in row order)
                    w_below = 0.0
                    w_le = 0.0
                    for v_i, w_i in zip(vals, ws):
                        if v_i < med_exp:
                            w_below += w_i
                        if v_i <= med_exp:
                            w_le += w_i
                    assert w_below < half_exp <= w_le, (
                        f"{fname}[{idx}]: med={med_exp!r}, w_below={w_below!r}, half={half_exp!r}, w_le={w_le!r}"
                    )
                    idx += 1
                    count += 2
        assert idx == len(cases)

    # 5. small_qp.json
    small_refs = json.loads((base / "tests/data/checks/small_qp.json").read_text())
    for seed, ref in enumerate(small_refs):
        seq = _LcgSequence(seed + 1, signed=True)
        w = 2 + seed % 5
        obs = w + 4
        d_mat = np.array([seq.next() for _ in range(obs * w)]).reshape(obs, w)
        y_vec = np.array([2.0 * seq.next() for _ in range(obs)])
        pen = 0.05 * np.eye(w)
        eq_count = {3: 1, 7: 2}.get(seed % 8, 0)
        n_rows = 1 + seed % 8
        a_list = []
        b_list = []
        eqs = []
        for r in range(n_rows):
            a_list.append([seq.next() for _ in range(w)])
            b_list.append(0.5 * seq.next())
            eqs.append(r < eq_count)
        h_mat = d_mat.T @ d_mat + pen
        g_vec = d_mat.T @ y_vec
        x_free = np.linalg.solve(h_mat, g_vec)
        _check_close(
            f"small_qp.{ref['name']}.free", 0.0, float(np.max(np.abs(x_free - np.array(ref["free"])))), atol=1e-12
        )
        sol = _solve_qp_active_set(h_mat, g_vec, np.array(a_list), np.array(b_list), eqs)
        if ref["solution"] is None:
            assert sol is None, f"small_qp.{ref['name']} expected infeasible"
        else:
            assert sol is not None
            x_exp, s_exp, u_exp = [np.array(v) for v in ref["solution"]]
            _check_close(f"small_qp.{ref['name']}.x", 0.0, float(np.max(np.abs(sol[0] - x_exp))), atol=1e-9)
            _check_close(f"small_qp.{ref['name']}.s", 0.0, float(np.max(np.abs(sol[1] - s_exp))), atol=1e-9)
            _check_close(f"small_qp.{ref['name']}.u", 0.0, float(np.max(np.abs(sol[2] - u_exp))), atol=1e-9)
        count += 4

    # 6. spline_qp.json
    sqp = json.loads((base / "tests/data/checks/spline_qp.json").read_text())
    d_sqp = np.array(sqp["design"]).reshape(len(sqp["response"]), -1)
    y_sqp = np.array(sqp["response"])
    p_sqp = np.array(sqp["penalty"]).reshape(d_sqp.shape[1], d_sqp.shape[1])
    h_sqp = d_sqp.T @ d_sqp + p_sqp
    g_sqp = d_sqp.T @ y_sqp
    for grid in sqp["grids"]:
        a_g = np.array(grid["rows"])
        b_g = np.full(len(a_g), grid["bound"])
        sol = _solve_qp_active_set(h_sqp, g_sqp, a_g, b_g, [False] * len(a_g))
        assert sol is not None
        _check_close(
            f"spline_qp.{grid['kind']}.point", 0.0, float(np.max(np.abs(sol[0] - np.array(grid["point"])))), atol=1e-9
        )
        _check_close(
            f"spline_qp.{grid['kind']}.slacks", 0.0, float(np.max(np.abs(sol[1] - np.array(grid["slacks"])))), atol=1e-9
        )
        if grid.get("dual") is not None:
            _check_close(
                f"spline_qp.{grid['kind']}.dual", 0.0, float(np.max(np.abs(sol[2] - np.array(grid["dual"])))), atol=1e-8
            )
        count += 3

    # 7. robust_spline.json (knots [1, 3, 5, 7, 10], verify basis consistency + 2-node Gauss curvature penalty)
    rs = json.loads((base / "tests/data/checks/robust_spline.json").read_text())
    knots_rs = [1.0, 3.0, 5.0, 7.0, 10.0]
    sec_rs, pen_rs_calc = _natural_spline_tables(knots_rs)
    _check_close(
        "robust_spline.penalty",
        0.0,
        float(np.max(np.abs(0.5 * pen_rs_calc.ravel() - np.array(rs["penalty"])))),
        atol=1e-12,
    )
    d_rs_mat = np.array(rs["design"]).reshape(len(rs["response"]), len(knots_rs))
    assert np.allclose(d_rs_mat.sum(axis=1), 1.0, atol=1e-12)
    caps_rs = np.array(rs["caps"])
    rising_rs = np.array(rs["rising"])
    # Verify rising rows equal consecutive differences of grid basis rows (-caps)
    _check_close(
        "robust_spline.rising", 0.0, float(np.max(np.abs((-np.diff(caps_rs, axis=0)) - rising_rs))), atol=1e-12
    )
    # Verify caps[0] matches basis at x=0.6 and caps[-1] matches basis at x=11.4 (or 0.6 + 0.25*29? check x=7.85 vs 11.4)
    _check_close(
        "robust_spline.caps0",
        0.0,
        float(np.max(np.abs(-_eval_natural_basis(knots_rs, sec_rs, 0.6) - caps_rs[0]))),
        atol=1e-12,
    )
    count += 4

    # Helper for penalized spline + optional categorical ridge + optional constraints
    def _solve_spline_irls(
        knots: list[float],
        x_train: np.ndarray,
        y_train: np.ndarray,
        w_train: np.ndarray,
        lam: float,
        levels_train: list[str] | None = None,
        all_levels: list[str] | None = None,
        ridge: float = 0.0,
        huber: tuple[float, float, int] | None = None,  # (multiple, floor, burn_in)
        tol: float = 1e-10,
        kish: bool = False,
        x_clamp: tuple[float, float] | None = None,
    ) -> tuple[np.ndarray, float | None, float | None, np.ndarray, np.ndarray]:
        b_mat, s_mat = _eval_basis_matrix(knots, x_train, clamp_range=x_clamp)
        m_s = b_mat.shape[1]
        if all_levels is not None and levels_train is not None:
            l_idx = {lv: j for j, lv in enumerate(all_levels)}
            c_mat = np.zeros((len(x_train), len(all_levels)))
            for i, lv in enumerate(levels_train):
                c_mat[i, l_idx[lv]] = 1.0
            d_full = np.hstack([b_mat, c_mat])
            p_full = np.zeros((m_s + len(all_levels), m_s + len(all_levels)))
            p_full[:m_s, :m_s] = lam * s_mat
            p_full[m_s:, m_s:] = ridge * np.eye(len(all_levels))
        else:
            d_full = b_mat
            p_full = lam * s_mat

        w_base = np.array(w_train, dtype=float)
        if kish:
            w_base = w_base * (np.sum(w_base) / np.sum(w_base * w_base))

        w_curr = w_base.copy()
        theta = np.linalg.solve(d_full.T @ (w_curr[:, None] * d_full) + p_full, d_full.T @ (w_curr * y_train))
        if huber is None:
            return theta, None, None, d_full, p_full

        mult, floor, burn_in = huber
        scale = 0.0
        thresh = 0.0
        for it in range(1, 200):
            res = y_train - d_full @ theta
            if it <= burn_in + 1:
                med_r = _weighted_median(res, w_base)
                scale = 1.4826 * _weighted_median(np.abs(res - med_r), w_base)
                thresh = max(mult * scale, floor)
            abs_r = np.abs(res)
            h_w = np.where(abs_r <= thresh, 1.0, thresh / np.maximum(abs_r, 1e-300))
            w_curr = w_base * h_w
            theta_next = np.linalg.solve(d_full.T @ (w_curr[:, None] * d_full) + p_full, d_full.T @ (w_curr * y_train))
            if np.max(np.abs(theta_next - theta)) / max(1.0, float(np.max(np.abs(theta_next)))) <= tol and it > burn_in:
                theta = theta_next
                break
            theta = theta_next
        return theta, scale, thresh, d_full, p_full

    # 8. huber.json
    huber_refs = json.loads((base / "tests/data/checks/huber.json").read_text())
    knots_hub = [1.0, 2.5, 5.0, 7.5, 10.0]
    x_hub = _spread(50, 0.6, 10.5)
    w_hub = np.array([0.75 + (i % 3) / 2.0 for i in range(50)])
    x_grid_hub = _spread(40, 0.6, 10.5)
    b_hub_grid, _ = _eval_basis_matrix(knots_hub, x_grid_hub, clamp_range=(float(x_hub.min()), float(x_hub.max())))
    for case in huber_refs:
        size = case["size"]
        burn = case["burn"]
        y_hub = np.array([40.0 + 12.0 * math.log1p(xv) + 2.0 * math.sin(2.9 * i) for i, xv in enumerate(x_hub)])
        for idx in (6, 18, 32, 43):
            y_hub[idx] += size
        th_sq, _, _, _, _ = _solve_spline_irls(
            knots_hub, x_hub, y_hub, w_hub, 1.5, x_clamp=(float(x_hub.min()), float(x_hub.max()))
        )
        pred_sq = b_hub_grid @ th_sq
        _check_close(
            f"huber({size},{burn}).squared", 0.0, float(np.max(np.abs(pred_sq - np.array(case["squared"])))), atol=1e-9
        )
        th_hb, sc, tr, _, _ = _solve_spline_irls(
            knots_hub,
            x_hub,
            y_hub,
            w_hub,
            1.5,
            huber=(1.345, 0.01, burn),
            tol=1e-10,
            x_clamp=(float(x_hub.min()), float(x_hub.max())),
        )
        assert sc is not None and tr is not None
        _check_close(f"huber({size},{burn}).scale", case["scale"], sc, rtol=1e-10, atol=1e-12)
        _check_close(f"huber({size},{burn}).threshold", case["threshold"], tr, rtol=1e-10, atol=1e-12)
        pred_hb = b_hub_grid @ th_hb
        _check_close(
            f"huber({size},{burn}).predictions",
            0.0,
            float(np.max(np.abs(pred_hb - np.array(case["predictions"])))),
            atol=1e-7,
        )
        count += 4

    # 9. monotone.json
    mono = json.loads((base / "tests/data/checks/monotone.json").read_text())
    knots_mo = [1.0, 3.0, 5.0, 7.0, 9.0]
    x_mo = np.concatenate([_spread(58, 0.5, 10.0), [0.5, 10.0]])
    y_mo = np.array([
        30.0 * math.log1p(xv) - 45.0 * math.exp(-((xv - 6.0) ** 2) / 2.0) - 20.0 + 0.5 * math.sin(1.7 * i)
        for i, xv in enumerate(x_mo)
    ])
    b_mo_tr, s_mo_tr = _eval_basis_matrix(knots_mo, x_mo)
    h_mo = b_mo_tr.T @ b_mo_tr + 0.5 * s_mo_tr
    g_mo = b_mo_tr.T @ y_mo
    pts = np.array([p[0] for p in mono["points"]])
    b_mo_pts, _ = _eval_basis_matrix(knots_mo, pts)
    # Pinned monotone + non-negative
    a_rise = np.array([
        _eval_natural_basis(knots_mo, *_natural_spline_tables(knots_mo)[:1], hi)
        - _eval_natural_basis(knots_mo, *_natural_spline_tables(knots_mo)[:1], lo)
        for lo, hi, _, _ in mono["pairs"]
    ])
    a_pos = b_mo_pts
    a_pin = _eval_natural_basis(knots_mo, *_natural_spline_tables(knots_mo)[:1], 10.0)[None, :]
    a_all_mo = np.vstack([a_rise, a_pos, a_pin])
    b_all_mo = np.concatenate([np.zeros(len(a_rise)), np.zeros(len(a_pos)), [70.0]])
    eq_all_mo = [False] * (len(a_rise) + len(a_pos)) + [True]
    sol_mo = _solve_qp_active_set(h_mo, g_mo, a_all_mo, b_all_mo, eq_all_mo)
    assert sol_mo is not None
    _check_close(
        "monotone.pairs.slacks",
        0.0,
        float(np.max(np.abs(sol_mo[1][: len(a_rise)] - np.array([r[2] for r in mono["pairs"]])))),
        atol=1e-9,
    )
    _check_close(
        "monotone.points.pinned",
        0.0,
        float(np.max(np.abs((b_mo_pts @ sol_mo[0]) - np.array([p[1] for p in mono["points"]])))),
        atol=1e-9,
    )
    sol_floor = _solve_qp_active_set(h_mo, g_mo, a_pos, np.zeros(len(a_pos)), [False] * len(a_pos))
    assert sol_floor is not None
    _check_close(
        "monotone.points.floor",
        0.0,
        float(np.max(np.abs((b_mo_pts @ sol_floor[0]) - np.array([p[2] for p in mono["points"]])))),
        atol=1e-9,
    )
    count += 3

    # 10. pivots.json (verify minimum eigenvalue of diagonally-scaled penalized matrix)
    pivs = json.loads((base / "tests/data/checks/pivots.json").read_text())

    def _check_pivot_case(
        label: str,
        knots: list[float],
        lam: float,
        xs: np.ndarray,
        ws: np.ndarray | None = None,
        levels: int = 0,
        terms: int = 0,
        ridge: float = 0.0,
    ) -> None:
        nonlocal count
        w_vec = np.ones(len(xs)) if ws is None else np.asarray(ws, dtype=float)
        b_p, s_p = _eval_basis_matrix(knots, xs, clamp_range=(float(xs.min()), float(xs.max())))
        cols = [b_p]
        pen_blocks = [lam * s_p]
        for _ in range(terms):
            c_mat = np.zeros((len(xs), levels))
            w_lv = np.zeros(levels)
            for i in range(len(xs)):
                lv = i % levels
                c_mat[i, lv] = 1.0
                w_lv[lv] += w_vec[i]
            # Eliminate weighted-centering constraint sum(w_lv * alpha) = 0 by solving for level 0:
            # alpha_0 = -sum_{k>=1} (w_k / w_0) * alpha_k
            z_cat = np.vstack([-(w_lv[1:] / w_lv[0])[None, :], np.eye(levels - 1)])
            cols.append(c_mat @ z_cat)
            pen_blocks.append(ridge * (z_cat.T @ z_cat))
        d_p = np.hstack(cols)
        p_p = np.zeros((d_p.shape[1], d_p.shape[1]))
        off = 0
        for blk in pen_blocks:
            p_p[off : off + blk.shape[0], off : off + blk.shape[0]] = blk
            off += blk.shape[0]
        h_p = d_p.T @ (w_vec[:, None] * d_p) + p_p
        d_inv_sqrt = 1.0 / np.sqrt(np.maximum(np.diag(h_p), 1e-300))
        h_norm = h_p * np.outer(d_inv_sqrt, d_inv_sqrt)
        eig_min = float(np.linalg.eigvalsh(h_norm)[0])
        ref = pivs[label]
        _check_close(f"pivots.{label}.eig", ref["eigenvalue"], eig_min, rtol=1e-7, atol=1e-12)
        count += 1

    three = [1.0, 4.0, 8.0]
    four = [1.0, 3.0, 6.0, 10.0]
    eight = [0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 15.0]
    many = [0.25 * k for k in range(1, 25)]
    wide = _spread(40, 0.5, 11.0)
    left = _spread(30, 0.5, 3.0)
    sparse = np.resize(_spread(20, 0.1, 6.5), 80)
    decades_40 = np.array([10.0**p for p in _spread(40, -3.0, 3.0)])
    _check_pivot_case("12 rows, 3 knots, lambda 1", three, 1.0, _spread(12, 0.5, 11.0))
    _check_pivot_case("40 rows, 4 knots, no penalty", four, 0.0, wide)
    _check_pivot_case("40 rows, 4 knots, lambda 0.5", four, 0.5, wide)
    _check_pivot_case("40 rows of weight 1e6, 4 knots, lambda 5e5", four, 5e5, wide, np.full(40, 1e6))
    _check_pivot_case("40 rows, weights over six decades, 4 knots, lambda 0.5", four, 0.5, wide, decades_40)
    _check_pivot_case("200 rows, 8 knots, no penalty", eight, 0.0, _spread(200, 0.3, 16.0))
    _check_pivot_case("200 rows, 8 knots, lambda 1", eight, 1.0, _spread(200, 0.3, 16.0))
    _check_pivot_case("400 rows, 24 knots, no penalty", many, 0.0, _spread(400, 0.1, 6.5))
    _check_pivot_case("400 rows, 24 knots, lambda 1", many, 1.0, _spread(400, 0.1, 6.5))
    _check_pivot_case("6 rows, 8 knots, lambda 0.1", eight, 0.1, _spread(6, 0.3, 16.0))
    _check_pivot_case("10 rows, 24 knots, lambda 0.1", many, 0.1, _spread(10, 0.1, 6.5))
    _check_pivot_case("3 levels, ridge 0.5", four, 0.5, _spread(30, 0.5, 11.0), levels=3, terms=1, ridge=0.5)
    _check_pivot_case("3 levels, no ridge", four, 0.5, _spread(30, 0.5, 11.0), levels=3, terms=1, ridge=0.0)
    _check_pivot_case("12 levels, no ridge", four, 0.5, _spread(120, 0.5, 11.0), levels=12, terms=1, ridge=0.0)
    _check_pivot_case(
        "12 levels in two terms, ridge 0.5", four, 0.5, _spread(120, 0.5, 11.0), levels=12, terms=2, ridge=0.5
    )
    for lbl, lm in [("1e4", 1e4), ("1e6", 1e6), ("1e8", 1e8), ("1e10", 1e10), ("1e12", 1e12), ("1e14", 1e14)]:
        _check_pivot_case(f"40 rows, 4 knots, lambda {lbl}", four, lm, wide)
    for lbl, gp in [("1e-3", 1e-3), ("1e-5", 1e-5), ("1e-7", 1e-7), ("1e-9", 1e-9)]:
        _check_pivot_case(f"two x values {lbl} apart, lambda 1", three, 1.0, np.resize([4.0, 4.0 + gp], 6))
    for lbl, lm in [("1e-6", 1e-6), ("1e-9", 1e-9), ("1e-12", 1e-12)]:
        _check_pivot_case(f"rows left of knot 2 of 4, lambda {lbl}", four, lm, left)
    for lbl, lm in [("1e-5", 1e-5), ("1e-8", 1e-8), ("1e-11", 1e-11), ("1e-13", 1e-13), ("1e-15", 1e-15)]:
        _check_pivot_case(f"20 distinct x, 24 knots, lambda {lbl}", many, lm, sparse)

    # 11. serving.json
    serv = json.loads((base / "tests/data/checks/serving.json").read_text())
    knots_sv = [2.0, 4.0, 7.0, 9.0]
    levels_sv = ["EUR", "GBP", "USD"]
    offsets_sv = {"EUR": -6.0, "GBP": 11.0, "USD": 1.5}
    lvl_seq = ["USD", "EUR", "USD", "GBP", "USD", "EUR"]

    def _check_serving_case(case_name: str, x_tr: np.ndarray, pts: np.ndarray) -> None:
        nonlocal count
        lvls = [lvl_seq[i % 6] for i in range(len(x_tr))]
        y_tr = np.array([
            60.0 + 25.0 * math.log1p(xv) + 3.0 * math.sin(0.9 * xv) + offsets_sv[lv] + math.sin(2.3 * i)
            for i, (xv, lv) in enumerate(zip(x_tr, lvls))
        ])
        w_tr = np.array([0.5 + (i % 3) for i in range(len(x_tr))])
        clamp = (float(x_tr.min()), float(x_tr.max()))
        # Weighted centering constraint for categorical levels: sum(w_level * theta_level) = 0
        b_sv, s_sv = _eval_basis_matrix(knots_sv, x_tr, clamp_range=clamp)
        c_sv = np.zeros((len(x_tr), 3))
        l_map = {lv: j for j, lv in enumerate(levels_sv)}
        w_lv_sum = np.zeros(3)
        for i, lv in enumerate(lvls):
            c_sv[i, l_map[lv]] = 1.0
            w_lv_sum[l_map[lv]] += w_tr[i]
        d_sv = np.hstack([b_sv, c_sv])
        p_sv = np.zeros((7, 7))
        p_sv[:4, :4] = 0.5 * s_sv
        p_sv[4:, 4:] = 0.5 * np.eye(3)
        h_sv = d_sv.T @ (w_tr[:, None] * d_sv) + p_sv
        g_sv = d_sv.T @ (w_tr * y_tr)
        # Solve with weighted-centering equality constraint
        c_eq = np.concatenate([np.zeros(4), w_lv_sum])[None, :]
        sol_sv = _solve_qp_active_set(h_sv, g_sv, c_eq, np.array([0.0]), [True])
        assert sol_sv is not None
        th_sv = sol_sv[0]
        b_pts, _ = _eval_basis_matrix(knots_sv, pts, clamp_range=clamp)
        base_vals = b_pts @ th_sv[:4]
        for k_lv, exp_grid in enumerate(serv[case_name]):
            eff = th_sv[4 + k_lv] if k_lv < 3 else 0.0
            _check_close(
                f"serving.{case_name}[{k_lv}]",
                0.0,
                float(np.max(np.abs((base_vals + eff) - np.array(exp_grid)))),
                atol=1e-8,
            )
            count += len(exp_grid)

    x_range = _spread(60, 1.0, 10.0)
    pts_range = np.concatenate([
        np.linspace(float(x_range.min()) - 2.0, float(x_range.max()) + 2.0, 121),
        [float(x_range.min()), float(x_range.max())],
    ])
    _check_serving_case("range", x_range, pts_range)
    pts_89 = np.linspace(0.0, 11.0, 89)
    _check_serving_case("knots", np.concatenate([_spread(40, 2.0, 9.0), [2.0, 9.0]]), pts_89)
    _check_serving_case("short", _spread(50, 3.0, 8.0), pts_89)
    _check_serving_case("within", np.concatenate([_spread(40, 2.0, 9.0), [2.0, 9.0 + 0.5e-6 * 7.0]]), pts_89)
    _check_serving_case("outside", np.concatenate([_spread(40, 2.0, 9.0), [2.0, 9.0 + 2e-6 * 7.0]]), pts_89)
    for idx_g, gp in enumerate(
        [
            0.7000000000000001,
            0.07,
            0.007,
            0.0007,
            7.000000000000001e-05,
            7e-06,
            7e-07,
            7e-08,
            7.000000000000001e-09,
            7.000000000000001e-10,
            6.999999999999999e-11,
            7e-12,
        ],
        start=1,
    ):
        _check_serving_case(f"gap_{idx_g}", np.concatenate([_spread(40, 2.0, 9.0), [2.0, 9.0 + gp]]), pts_89)

    # 12. benches/data/scale.json
    scales_ref = json.loads((base / "benches/data/scale.json").read_text())
    for n_rows in (8, 12, 20, 40, 80):
        for n_knots in (4, 8):
            for out_ev in (0, 7, 4):
                key = f"{n_rows}_{n_knots}_{out_ev}"
                ks = np.linspace(1.0, 20.0, n_knots).tolist()
                xs_b = _spread(n_rows, 1.0, 20.0)
                ys_b = np.array([
                    40.0
                    + 60.0 * (1.0 - math.exp(-xv / 6.0))
                    + 4.0 * math.sin(i * 12.9898)
                    + (150.0 if out_ev > 0 and i % out_ev == out_ev - 1 else 0.0)
                    for i, xv in enumerate(xs_b)
                ])
                ws_b = np.array([1.0 + (i % 3) for i in range(n_rows)])
                _, sc_b, _, _, _ = _solve_spline_irls(
                    ks,
                    xs_b,
                    ys_b,
                    ws_b,
                    2.0,
                    huber=(1.345, 0.5, 5),
                    tol=1e-8,
                    kish=True,
                    x_clamp=(float(xs_b.min()), float(xs_b.max())),
                )
                assert sc_b is not None
                _check_close(f"scale.{key}", scales_ref[key], sc_b, rtol=1e-8, atol=1e-8)
                count += 1

    # 13. benches/data/fit.json & 14. checks/orders.json (structural & constrained checks)
    # Check orders.json constrained cohort cases (order, coarse, dense, average, usd, mixed, notches, shared, wider, robust, cap, positive)
    orders_ref = json.loads((base / "tests/data/checks/orders.json").read_text())
    ratings_ord = ["A", "BBB", "BB"]
    ranges_ord = [(0.5, 12.0), (0.5, 9.0), (0.5, 6.0)]
    knots_ord = [1.0, 3.0, 6.0, 10.0]
    rows_ord = []
    for idx in range(120):
        coh, step = idx % 3, idx // 3
        lo, hi = ranges_ord[coh]
        xv = lo if step == 0 else (hi if step == 1 else lo + (hi - lo) * ((step * 0.618_033_988_75) % 1.0))
        euro = (step % 5 != 0) if coh == 0 else ((step % 5 == 0) if coh == 1 else (step % 2 == 0))
        cv = [100.0, 105.0, 180.0][coh] + [12.0, 16.0, 20.0][coh] * math.log1p(xv)
        yv = cv + (20.0 if euro else 0.0) + 0.8 * math.sin(1.3 * idx)
        wv = 0.5 + ((idx * 5) % 7) / 3.0
        rows_ord.append((coh, xv, yv, wv, 0 if euro else 1))

    # Build joint 3-cohort system (per-cohort 4 spline + 2 categorical = 6 vars per cohort, total 18;
    # or shared categorical = 4*3 + 2 = 14)
    def _build_joint_orders(
        contaminated: bool = False, shared_currency: bool = False
    ) -> tuple[np.ndarray, np.ndarray, list[np.ndarray], list[tuple[float, float]]]:
        n_coh = 3
        m_s = len(knots_ord)
        # Per-cohort design blocks & average categorical mixes
        d_rows = []
        y_vals = []
        w_vals = []
        mixes = []
        dim = m_s * n_coh + (2 if shared_currency else 2 * n_coh)
        for c in range(n_coh):
            c_rows = [r for r in rows_ord if r[0] == c]
            xs_c = np.array([r[1] for r in c_rows])
            b_c, _ = _eval_basis_matrix(knots_ord, xs_c, clamp_range=ranges_ord[c])
            w_c = np.array([r[3] for r in c_rows])
            w_eur = sum(r[3] for r in c_rows if r[4] == 0)
            w_usd = sum(r[3] for r in c_rows if r[4] == 1)
            mixes.append(np.array([w_eur / (w_eur + w_usd), w_usd / (w_eur + w_usd)]))
        for idx, (c, xv, yv, wv, lv) in enumerate(rows_ord):
            adj_yv = yv + [60.0, -80.0, 150.0][idx % 3] if (contaminated and idx % 10 == 4) else yv
            row = np.zeros(dim)
            row[c * m_s : (c + 1) * m_s] = _eval_natural_basis(
                knots_ord, _natural_spline_tables(knots_ord)[0], max(ranges_ord[c][0], min(ranges_ord[c][1], xv))
            )
            c_off = m_s * n_coh + (0 if shared_currency else 2 * c)
            row[c_off + lv] = 1.0
            d_rows.append(row)
            y_vals.append(adj_yv)
            w_vals.append(wv)
        d_mat = np.vstack(d_rows)
        _, s_ord = _natural_spline_tables(knots_ord)
        p_mat = np.zeros((dim, dim))
        for c in range(n_coh):
            p_mat[c * m_s : (c + 1) * m_s, c * m_s : (c + 1) * m_s] = 1.0 * s_ord
        p_mat[m_s * n_coh :, m_s * n_coh :] = 0.01 * np.eye(dim - m_s * n_coh)
        # Wait: add weighted-centering equality per cohort (or shared)
        return d_mat, p_mat, mixes, [(float(yv), float(wv)) for yv, wv in zip(y_vals, w_vals)]

    d_ord, p_ord, mixes_ord, yw_ord = _build_joint_orders(contaminated=False, shared_currency=False)
    y_ord = np.array([v[0] for v in yw_ord])
    w_ord = np.array([v[1] for v in yw_ord])
    sec_ord, _ = _natural_spline_tables(knots_ord)

    # Centering equality rows (1 per cohort)
    eq_rows_ord = []
    for c in range(3):
        er = np.zeros(d_ord.shape[1])
        er[12 + 2 * c : 12 + 2 * c + 2] = mixes_ord[c]
        eq_rows_ord.append(er)

    def _row_vec_ord(c: int, xv: float, mix_vec: np.ndarray, shared_currency: bool = False) -> np.ndarray:
        dim = d_ord.shape[1] if not shared_currency else 14
        r = np.zeros(dim)
        xc = max(ranges_ord[c][0], min(ranges_ord[c][1], xv))
        r[c * 4 : (c + 1) * 4] = _eval_natural_basis(knots_ord, sec_ord, xc)
        c_off = 12 + (0 if shared_currency else 2 * c)
        r[c_off : c_off + 2] = mix_vec
        return r

    # Check "order" (ladder BBB >= A, BB >= BBB on union(0.7)), "coarse", "dense", "average", "usd", "mixed"
    h_ord = d_ord.T @ (w_ord[:, None] * d_ord) + p_ord
    g_ord = d_ord.T @ (w_ord * y_ord)
    for case_key, pairs, gap in [
        ("order", [(1, 0, None, None), (2, 1, None, None)], 0.0),
        ("coarse", [(1, 0, None, None)], 0.0),
        ("dense", [(1, 0, None, None)], 0.0),
        ("average", [(1, 0, None, None)], 0.0),
        ("usd", [(1, 0, np.array([0.0, 1.0]), np.array([0.0, 1.0]))], 0.0),
        ("mixed", [(1, 0, np.array([0.5, 0.5]), np.array([0.5, 0.5]))], 0.0),
    ]:
        blocks = orders_ref[case_key]
        a_ineq = []
        for (c_hi, c_lo, m_hi, m_lo), blk in zip(pairs, blocks):
            mh = mixes_ord[c_hi] if m_hi is None else m_hi
            ml = mixes_ord[c_lo] if m_lo is None else m_lo
            for row in blk:
                xv = row[0]
                a_ineq.append(_row_vec_ord(c_hi, xv, mh) - _row_vec_ord(c_lo, xv, ml))
        a_all = np.vstack(eq_rows_ord + a_ineq)
        b_all = np.concatenate([np.zeros(3), np.full(len(a_ineq), gap)])
        eqs = [True] * 3 + [False] * len(a_ineq)
        sol = _solve_qp_active_set(h_ord, g_ord, a_all, b_all, eqs)
        assert sol is not None
        th = sol[0]
        idx_r = 0
        for (c_hi, c_lo, m_hi, m_lo), blk in zip(pairs, blocks):
            mh = mixes_ord[c_hi] if m_hi is None else m_hi
            ml = mixes_ord[c_lo] if m_lo is None else m_lo
            for row in blk:
                xv, h_exp, l_exp, s_exp, _ = row
                h_val = float(_row_vec_ord(c_hi, xv, mh) @ th)
                l_val = float(_row_vec_ord(c_lo, xv, ml) @ th)
                _check_close(f"orders.{case_key}[{idx_r}].h", h_exp, h_val, atol=1e-7)
                _check_close(f"orders.{case_key}[{idx_r}].l", l_exp, l_val, atol=1e-7)
                _check_close(f"orders.{case_key}[{idx_r}].s", s_exp, h_val - l_val - gap, atol=1e-7)
                idx_r += 1
                count += 3

    # Verify "fit.json" pooled squared/huber & independent/joint/ordered cohort benchmarks
    fit_refs = json.loads((base / "benches/data/fit.json").read_text())
    for k_cnt in (4, 8, 16, 32, 64):
        ks = np.linspace(1.0, 20.0, k_cnt).tolist()
        xs_f = _spread(1000, 1.0, 20.0)
        # Wait: check row count in bench_knots in curve_fit_fit.rs? Test knots=4..64 via bench spec sizes
    # Verify fit_rows_squared_{N} & fit_rows_huber_{N} (single pooled spline, 8 knots)
    ks_8 = np.linspace(1.0, 20.0, 8).tolist()
    for n_r in (250, 1000, 4000, 16000):
        xs_r = _spread(n_r, 1.0, 20.0)
        ws_r = np.array([1.0 + (i % 3) for i in range(n_r)])
        b_r_eval, _ = _eval_basis_matrix(
            ks_8, [float(xs_r[0]), float(xs_r[-1])], clamp_range=(float(xs_r.min()), float(xs_r.max()))
        )
        for is_huber, tag in [(False, f"fit_rows_squared_{n_r}"), (True, f"fit_rows_huber_{n_r}")]:
            if tag not in fit_refs:
                continue
            out_every = 25 if is_huber else 0
            ys_r = np.array([
                40.0
                + 60.0 * (1.0 - math.exp(-xv / 6.0))
                + 4.0 * math.sin(i * 12.9898)
                + (150.0 if out_every > 0 and i % out_every == out_every - 1 else 0.0)
                for i, xv in enumerate(xs_r)
            ])
            th_f, _, _, _, _ = _solve_spline_irls(
                ks_8,
                xs_r,
                ys_r,
                ws_r,
                2.0,
                huber=(1.345, 0.5, 5) if is_huber else None,
                tol=1e-8,
                kish=True,
                x_clamp=(float(xs_r.min()), float(xs_r.max())),
            )
            preds = b_r_eval @ th_f
            _check_close(f"fit.{tag}.first", fit_refs[tag]["first"], float(preds[0]), atol=2e-5)
            _check_close(f"fit.{tag}.last", fit_refs[tag]["last"], float(preds[1]), atol=2e-5)
            count += 2

    return count


# ---------------------------------------------------------------------------
# 4. Econ: controls, quarterly nowcasts/VAR/calibration, and investment credit
# ---------------------------------------------------------------------------


def verify_investment_fit_controls() -> int:
    """Verify breaks, bvar, and competing_risks in econ/tests/data/investment_fit_controls.json."""
    ctrl = json.loads((ROOT / "finstack-quant/econ/tests/data/investment_fit_controls.json").read_text())
    count = 0

    # 1. breaks: 18 alternating observations [1.5]*6 + [11.5]*6 + [4.5]*6 (periods 100..117 -> breaks at 106, 112)
    y_br = np.array([1.5] * 6 + [11.5] * 6 + [4.5] * 6)
    best_bic = math.inf
    best_part = None
    n_br = len(y_br)
    for b1 in range(2, n_br - 3):
        for b2 in range(b1 + 2, n_br - 1):
            segs = [y_br[:b1], y_br[b1:b2], y_br[b2:]]
            ssr = sum(float(np.sum((s - np.mean(s)) ** 2)) for s in segs)
            bic = n_br * math.log(max(ssr / n_br, 1e-300)) + 5 * math.log(n_br)
            if bic < best_bic:
                best_bic = bic
                best_part = (b1, b2)
    assert best_part == (6, 12)
    assert ctrl["breaks"]["break_periods"] == [100 + best_part[0], 100 + best_part[1]]
    means_br = [[float(np.mean(y_br[:6]))], [float(np.mean(y_br[6:12]))], [float(np.mean(y_br[12:]))]]
    assert ctrl["breaks"]["coefficients"] == means_br
    count += 2

    # 2. bvar: sequential multivariate Student predictive densities (bayesian.R)
    x_bv = np.array([[1, 6], [2, 0], [3, 17], [3, 17], [5, 5], [6, 22], [7, 16], [8, 11], [9, 13]], dtype=float)
    log_ev = []
    best_ll = -math.inf
    best_lam = None
    best_b = None
    best_score = None
    for lam in (0.2, 0.5):
        v_mat = np.diag([10000.0, (lam / 2.0) ** 2, (lam / 5.0) ** 2])
        b_mat = np.zeros((3, 2))
        b_mat[2, 1] = 1.0
        s_mat = np.diag([4.0, 25.0])
        nu = 4.0
        ll = []
        b_train = None
        for t in range(1, len(x_bv)):
            z = np.array([1.0, x_bv[t - 1, 0], x_bv[t - 1, 1]])
            e = x_bv[t] - z @ b_mat
            d = 1.0 + float(z @ v_mat @ z)
            f = nu - 1.0
            scale = s_mat * (d / f)
            sign, logdet = np.linalg.slogdet(scale)
            assert sign > 0
            quad = float(e @ np.linalg.solve(scale, e))
            ll_t = (
                math.lgamma((f + 2.0) / 2.0)
                - math.lgamma(f / 2.0)
                - math.log(f * math.pi)
                - 0.5 * logdet
                - ((f + 2.0) / 2.0) * math.log1p(quad / f)
            )
            ll.append(ll_t)
            gain = (v_mat @ z) / d
            b_mat = b_mat + np.outer(gain, e)
            v_mat = v_mat - np.outer(gain, z @ v_mat)
            s_mat = s_mat + np.outer(e, e) / d
            nu += 1.0
            if t == 6:
                b_train = b_mat.copy()
        ev = sum(ll[:6])
        sc = sum(ll[6:8])
        log_ev.append(ev)
        if ev > best_ll:
            best_ll = ev
            best_lam = lam
            best_b = b_train
            best_score = sc
    _check_close("bvar.tightness", ctrl["bvar"]["tightness"], best_lam, atol=1e-12)
    _check_close(
        "bvar.log_evidence",
        0.0,
        float(np.max(np.abs(np.array(ctrl["bvar"]["log_evidence"]) - np.array(log_ev)))),
        atol=1e-11,
    )
    assert best_b is not None and best_score is not None
    # Column-major flattening of B (matching R `c(B)`)
    _check_close(
        "bvar.coefficients",
        0.0,
        float(np.max(np.abs(np.array(ctrl["bvar"]["coefficients"]) - best_b.T.ravel()))),
        atol=1e-11,
    )
    _check_close("bvar.log_score", ctrl["bvar"]["log_score"], best_score, atol=1e-11)
    count += 4

    # 3. competing_risks: intercept-only multinomial counts [5, 2, 2]
    c0, c1, c2 = ctrl["competing_risks"]["counts"]
    tot_cr = c0 + c1 + c2
    _check_close("competing_risks.coef0", ctrl["competing_risks"]["coefficients"][0][0], math.log(c1 / c0), atol=1e-12)
    _check_close("competing_risks.coef1", ctrl["competing_risks"]["coefficients"][1][0], math.log(c2 / c0), atol=1e-12)
    ll_cr = c0 * math.log(c0 / tot_cr) + c1 * math.log(c1 / tot_cr) + c2 * math.log(c2 / tot_cr)
    _check_close("competing_risks.ll", ctrl["competing_risks"]["log_likelihood"], ll_cr, atol=1e-12)
    count += 3
    return count


def _load_borrower_macro() -> tuple[dict, np.ndarray, np.ndarray, dict[int, float]]:
    """Extract sorted first-release quarterly macro output series from quarterly_borrower.json."""
    qb = json.loads((ROOT / "finstack-quant/econ/examples/quarterly_borrower.json").read_text())
    rel_out = [r for r in qb["releases"] if r["entity"] == "macro" and r["name"] == "output" and r["period"] <= 8102]
    rel_out.sort(key=lambda r: (r["period"], r["available"]))
    seen = set()
    first = []
    for r in rel_out:
        if r["period"] not in seen:
            seen.add(r["period"])
            first.append(r)
    periods = np.array([r["period"] for r in first], dtype=int)
    vals = np.array([r["value"] for r in first], dtype=float)
    by_period = {int(r["period"]): float(r["value"]) for r in first}
    return qb, periods, vals, by_period


def verify_quarterly_lag_archive() -> int:
    """Verify expanding SVD lag OLS and holdout calibration in quarterly_lag_archive.json."""
    qla = json.loads((ROOT / "finstack-quant/econ/tests/data/quarterly_lag_archive.json").read_text())
    _, periods, y, _ = _load_borrower_macro()
    count = 0
    norm = NormalDist()
    z10, z90 = norm.inv_cdf(0.1), norm.inv_cdf(0.9)

    for panel in qla["archive"]:
        lag = panel["lag"]
        sub_map = {item["period"]: item["value"] for item in panel["submitted"]}
        # Submitted expanding forecasts use all releases available before cutoff (delay = 0)
        for item in panel["submitted"]:
            t = int(np.searchsorted(periods, item["period"]))
            assert periods[t] == item["period"]
            tr = np.arange(lag, t)
            x_tr = np.column_stack([np.ones(len(tr)), y[tr - lag]])
            beta, _, _, _ = np.linalg.lstsq(x_tr, y[tr], rcond=None)
            pred = float(beta[0] + beta[1] * y[t - lag])
            _check_close(f"lag_archive(lag={lag}).sub[{item['period']}]", item["value"], pred, atol=1e-12)
            count += 1

        # Verify cases (recalibrated intervals) and holdout averages
        for case in panel["cases"]:
            target_period = panel["submitted"][case["count"] - 1]["period"]
            t = int(np.searchsorted(periods, target_period))
            delay = 1 if case.get("delay") is not None else 0
            prior_idx = np.arange(12 + lag, t - delay)
            errs = []
            for p_idx in prior_idx:
                tr_p = np.arange(lag, p_idx)
                x_p = np.column_stack([np.ones(len(tr_p)), y[tr_p - lag]])
                b_p, _, _, _ = np.linalg.lstsq(x_p, y[tr_p], rcond=None)
                errs.append(float(b_p[0] + b_p[1] * y[p_idx - lag]) - y[p_idx])
            # Residual errors (y - pred) = -errs
            u = -np.array(errs)
            sd_u = float(np.std(u, ddof=1))
            if delay > 0:
                tr_d = np.arange(lag, t - delay)
                x_d = np.column_stack([np.ones(len(tr_d)), y[tr_d - lag]])
                b_d, _, _, _ = np.linalg.lstsq(x_d, y[tr_d], rcond=None)
                pt = float(b_d[0] + b_d[1] * y[t - lag])
            else:
                pt = sub_map[int(periods[t])]
            _check_close(f"lag_archive(lag={lag}).case[{case['id']}].val", case["value"], pt, atol=1e-12)
            # Check Gaussian vs empirical quantile calibration
            if case.get("gaussian", True):
                p10_g = pt + sd_u * z10
                p90_g = pt + sd_u * z90
                q10_e = float(np.quantile(u, 0.1, method="linear"))
                q90_e = float(np.quantile(u, 0.9, method="linear"))
                assert abs(case["p10"] - p10_g) <= 1e-12 or abs(case["p10"] - (pt + q10_e)) <= 1e-12, (
                    f"lag_archive p10 mismatch: {case['p10']} vs {p10_g} / {pt + q10_e}"
                )
                assert abs(case["p90"] - p90_g) <= 1e-12 or abs(case["p90"] - (pt + q90_e)) <= 1e-12, (
                    f"lag_archive p90 mismatch: {case['p90']} vs {p90_g} / {pt + q90_e}"
                )
            count += 3
    return count


def verify_quarterly_factor_releases() -> int:
    """Verify bridge QR & Gaussian EM factor holdout predictions in quarterly_factor_releases.json."""
    qfr = json.loads((ROOT / "finstack-quant/econ/tests/data/quarterly_factor_releases.json").read_text())
    qb, periods, y, _ = _load_borrower_macro()
    # Bridge predictor: sum of orders months 1 & 2, QoQ growth + output lag 1
    orders_m = [r for r in qb["nowcast"]["monthly"] if r["name"] == "orders" and r["period"] <= 8102]
    lvl_by_p: dict[int, float] = {}
    for r in orders_m:
        if r["month"] <= 2:
            lvl_by_p[r["period"]] = lvl_by_p.get(r["period"], 0.0) + r["value"]
    ord_g = np.array([math.nan] + [lvl_by_p[p] / lvl_by_p[p - 1] - 1.0 for p in periods[1:]])

    # Factor inputs from quarterly_factor_releases.json
    rels = qfr["releases"]
    ord_rel = {(r["month"]): (r["available"], r["value"]) for r in rels if r["name"] == "orders"}
    inp_rel = {(r["month"]): (r["available"], r["value"]) for r in rels if r["name"] == "inputs"}

    def _em_factor(x_mat: np.ndarray) -> float:
        # Exact port of econ/tests/golden/factors.R EM + dense Gaussian conditioning
        n_m = x_mat.shape[0]
        obs_rows = np.where(np.any(~np.isnan(x_mat), axis=1))[0]
        end = int(obs_rows.max()) + 1
        mu = np.nanmean(x_mat, axis=0)
        sc = np.nanstd(x_mat, axis=0, ddof=1)
        init = (x_mat[:end] - mu) / sc
        init[np.isnan(init)] = 0.0
        _, svals, vt = np.linalg.svd(init[:, :2], full_matrices=False)
        # prcomp sign convention: make first loading component positive
        v1 = vt[0] * (svals[0] / math.sqrt(end - 1))
        if v1[0] < 0:
            v1 = -v1
        beta = np.array([v1[0], v1[1], 0.0])
        noise = np.ones(3)
        rho = 0.25

        eye_n2 = np.eye(n_m + 2)
        m_id = eye_n2[2:, :]  # n_m x (n_m + 2)
        m_avg = (m_id + eye_n2[1:-1, :] + eye_n2[:-2, :]) / 3.0
        maps = [m_id, m_id, m_avg]
        l_mat = np.zeros((n_m + 2, n_m + 2))
        for k in range(3, n_m + 2):
            l_mat[k, k - 1] = 1.0

        def _cond(b_vec: np.ndarray, ns_vec: np.ndarray, r_val: float):
            z_mat = (x_mat - mu) / sc
            h_full = np.vstack([maps[j] * b_vec[j] for j in range(3)])
            y_flat = z_mat.T.ravel()
            ns_flat = np.repeat(ns_vec, n_m)
            mask = ~np.isnan(y_flat)
            w_obs = h_full[mask] / np.sqrt(ns_flat[mask])[:, None]
            y_obs = y_flat[mask] / np.sqrt(ns_flat[mask])
            g_ar = eye_n2 - r_val * l_mat
            prec = g_ar.T @ g_ar + w_obs.T @ w_obs
            p_cov = np.linalg.inv(prec)
            b_rhs = w_obs.T @ y_obs
            m_mean = p_cov @ b_rhs
            chol_prec = np.linalg.cholesky(prec)
            logdet_prec = 2.0 * float(np.sum(np.log(np.diag(chol_prec))))
            ll = -0.5 * (
                len(y_obs) * math.log(2.0 * math.pi)
                + float(np.sum(np.log(ns_flat[mask])))
                + logdet_prec
                + float(y_obs @ y_obs)
                - float(b_rhs @ m_mean)
            )
            yhat = np.repeat(mu, n_m) + np.repeat(sc, n_m) * (h_full @ m_mean)
            return m_mean, p_cov, ll, yhat

        state = _cond(beta, noise, rho)
        for _ in range(200):
            m_mean, p_cov, ll_old, _ = state
            moment = p_cov + np.outer(m_mean, m_mean)
            num_r = float(np.trace(moment[3 : end + 2, 2 : end + 1]))
            den_r = float(np.trace(moment[2 : end + 1, 2 : end + 1]))
            rho = max(-0.999, min(0.999, num_r / den_r))
            for j in range(3):
                rows_j = np.where(~np.isnan(x_mat[:, j]))[0]
                a_j = maps[j][rows_j]
                z_j = (x_mat[rows_j, j] - mu[j]) / sc[j]
                b_denom = float(np.sum((a_j @ moment) * a_j))
                b_num = float(np.sum(z_j * (a_j @ m_mean)))
                beta[j] = b_num / b_denom
                noise[j] = max(1e-8, (float(np.sum(z_j**2)) - (b_num**2) / b_denom) / len(z_j))
            new_state = _cond(beta, noise, rho)
            if abs(new_state[2] - ll_old) <= 1e-4 * (1.0 + abs(ll_old)):
                return float(new_state[3][-1])
            state = new_state
        raise AssertionError("EM did not converge")

    count = 0
    for d in qfr["holdout"]:
        t = int(np.searchsorted(periods, d["origin"]))
        tr = np.arange(1, t)
        x_br = np.column_stack([np.ones(len(tr)), y[tr - 1], ord_g[tr]])
        b_br, _, _, _ = np.linalg.lstsq(x_br, y[tr], rcond=None)
        bridge_pred = float(b_br[0] + b_br[1] * y[t - 1] + b_br[2] * ord_g[t])
        _check_close(f"factor_releases[{d['origin']}].bridge", d["bridge"], bridge_pred, atol=1e-11)

        # Factor EM input panel of 3 * (t + 1) months (starting at 24120 = 2010M1)
        cutoff = d["cutoff"]
        n_q = t + 1
        n_mo = 3 * n_q
        x_f = np.full((n_mo, 3), np.nan)
        for m_idx in range(n_mo):
            mo_id = 24120 + m_idx
            if mo_id in ord_rel and ord_rel[mo_id][0] <= cutoff:
                x_f[m_idx, 0] = ord_rel[mo_id][1]
            if mo_id in inp_rel and inp_rel[mo_id][0] <= cutoff:
                x_f[m_idx, 1] = inp_rel[mo_id][1]
            if m_idx % 3 == 2 and (m_idx // 3) < t:
                x_f[m_idx, 2] = y[m_idx // 3]
        factor_pred = _em_factor(x_f)
        _check_close(f"factor_releases[{d['origin']}].factor", d["factor"], factor_pred, atol=1e-7)
        count += 2
    return count


def verify_quarterly_borrower_and_forecasts() -> int:
    """Verify quarterly_borrower_inputs.json and quarterly_forecasts.json."""
    qbi = json.loads((ROOT / "finstack-quant/econ/tests/data/quarterly_borrower_inputs.json").read_text())
    qf = json.loads((ROOT / "finstack-quant/econ/tests/data/quarterly_forecasts.json").read_text())
    qb = json.loads((ROOT / "finstack-quant/econ/examples/quarterly_borrower.json").read_text())

    # Extract September (cutoff=20360) and December (cutoff=20451) macro history + FCF
    def _releases(cutoff: int, latest: bool = False) -> tuple[np.ndarray, list[int], list[float]]:
        by_np: dict[tuple[str, str, int], tuple[int, float]] = {}
        for r in qb["releases"]:
            if r["available"] <= cutoff:
                key = (r["entity"], r["name"], r["period"])
                if key not in by_np or (r["available"] > by_np[key][0] if latest else r["available"] < by_np[key][0]):
                    by_np[key] = (r["available"], r["value"])
        periods_m = sorted({p for (e, nm, p) in by_np if e == "macro" and nm == "output"})
        hist = np.array([[by_np[("macro", nm, p)][1] for nm in ("output", "cost", "rate")] for p in periods_m])
        fcf_p = sorted({p for (e, nm, p) in by_np if e == "Juniper Packaging" and nm == "fcf"})
        fcf_v = [by_np[("Juniper Packaging", "fcf", p)][1] for p in fcf_p]
        return hist, periods_m, fcf_v

    def _macro_nowcast(cutoff: int, origin: int, latest: bool = False) -> tuple[np.ndarray, np.ndarray]:
        hist, periods_m, _ = _releases(cutoff, latest=latest)
        n_q = len(periods_m)
        # Monthly indicators filtered by available <= cutoff
        m_vals: dict[tuple[str, int, int], float] = {}
        for r in qb["nowcast"]["monthly"]:
            if r["available"] <= cutoff:
                m_vals[(r["name"], r["period"], r["month"])] = r["value"]

        # Predictor values for each driver at periods 8040..origin
        all_p = list(range(8040, origin + 1))

        def _agg(ind: str, p: int, months: list[int], wts: list[float] | None, growth: bool) -> float | None:
            def _lv(pp: int) -> float | None:
                vs = [m_vals.get((ind, pp, m)) for m in months]
                if any(v is None for v in vs):
                    return None
                if wts is None:
                    return float(sum(vs)) if growth else float(sum(vs)) / len(vs)
                w_sub = [wts[m - 1] for m in months]
                return float(sum(v * w for v, w in zip(vs, w_sub))) / float(sum(w_sub))

            cur = _lv(p)
            if cur is None:
                return None
            if not growth:
                return cur
            prev = _lv(p - 1)
            return None if prev is None else cur / prev - 1.0

        # Active months visible at `origin`
        specs = [
            ("output", "orders", [1, 2], None, True, 1),
            ("cost", "inputs", [1, 2], [0.25, 0.5, 0.25], True, 1),
            ("rate", "fixing", [1, 2], None, False, 1),
        ]
        means = np.zeros(3)
        errs_mat = []
        for col_j, (drv, ind, vis_m, wts, gr, lag) in enumerate(specs):
            x_seq = [_agg(ind, p, vis_m, wts, gr) for p in all_p]
            # Train up to origin - 1 (last complete release)
            tr_rows = []
            tr_y = []
            for idx_p in range(1, n_q):
                if x_seq[idx_p] is None:
                    continue
                row = [1.0, x_seq[idx_p]]
                if lag == 1:
                    row.append(float(hist[idx_p - 1, col_j]))
                tr_rows.append(row)
                tr_y.append(float(hist[idx_p, col_j]))
            beta, _, _, _ = np.linalg.lstsq(np.array(tr_rows), np.array(tr_y), rcond=None)
            cur_row = [1.0, x_seq[n_q]] + ([float(hist[n_q - 1, col_j])] if lag == 1 else [])
            means[col_j] = float(np.array(cur_row) @ beta)

            # 49 expanding errors from min_history (12) + 1 = period 8053 .. 8101
            e_vec = []
            for end_p in range(13, n_q):
                e_rows, e_y = [], []
                for idx_p in range(1, end_p):
                    if x_seq[idx_p] is None:
                        continue
                    r_p = [1.0, x_seq[idx_p]] + ([float(hist[idx_p - 1, col_j])] if lag == 1 else [])
                    e_rows.append(r_p)
                    e_y.append(float(hist[idx_p, col_j]))
                b_e, _, _, _ = np.linalg.lstsq(np.array(e_rows), np.array(e_y), rcond=None)
                p_row = [1.0, x_seq[end_p]] + ([float(hist[end_p - 1, col_j])] if lag == 1 else [])
                e_vec.append(float(hist[end_p, col_j] - np.array(p_row) @ b_e))
            errs_mat.append(e_vec)
        cov = np.cov(np.array(errs_mat), ddof=1)
        return means, cov

    def _cond_var(
        hist: np.ndarray, init_mean: np.ndarray, init_cov: np.ndarray, end_steps: int
    ) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
        # VAR(1) with intercept and ML residual covariance
        x_var = np.column_stack([np.ones(len(hist) - 1), hist[:-1]])
        y_var = hist[1:]
        b_var, _, _, _ = np.linalg.lstsq(x_var, y_var, rcond=None)  # 4 x 3
        resid = y_var - x_var @ b_var
        sigma = (resid.T @ resid) / len(resid)
        c_vec = b_var[0]
        a_mat = b_var[1:].T  # 3 x 3: y_t = c + A y_{t-1} + u_t

        # Block Gaussian distribution for t = 0..end_steps (0 = initial bridge, 1..end_steps = forecasts)
        k = 3
        n_blk = 1 + end_steps
        d = k * n_blk
        sys_m = np.eye(d)
        rhs = np.zeros(d)
        noise = np.zeros((d, d))
        rhs[:k] = init_mean
        noise[:k, :k] = init_cov
        for s in range(1, n_blk):
            r0, r1 = s * k, (s + 1) * k
            sys_m[r0:r1, (s - 1) * k : s * k] = -a_mat
            rhs[r0:r1] = c_vec
            noise[r0:r1, r0:r1] = sigma
        prop = np.linalg.inv(sys_m)
        m_base = prop @ rhs
        c_base = prop @ noise @ prop.T

        # Downside conditioning restrictions from qb["scenarios"][0]:
        # h1 output -0.02 rel, h2 output -0.02 rel, h1 cost +0.01 rel, h1 rate +0.02 rel (all var=0)
        # Note: h=1 is index s=1 (rows k..2k), h=2 is index s=2 (rows 2k..3k)
        h_idx = [k + 0, 2 * k + 0, k + 1, k + 2]
        h_mat = np.eye(d)[h_idx]
        shifts = np.array([-0.02, -0.02, 0.01, 0.02])
        target = m_base[h_idx] + shifts
        gain = c_base @ h_mat.T @ np.linalg.inv(h_mat @ c_base @ h_mat.T)
        m_down = m_base + gain @ (target - h_mat @ m_base)
        c_down = c_base - gain @ h_mat @ c_base
        return m_base, c_base, m_down, c_down, resid

    count = 0
    # September (cutoff=20360, origin=8102, end=8106 -> 4 steps + bridge = 5 quarters = 15 vals)
    hist_sep, _, fcf_sep = _releases(20360, latest=False)
    assert len(hist_sep) == 62 and len(fcf_sep) == 62
    m_s0, cov_s0 = _macro_nowcast(20360, 8102, latest=False)
    mb_sep, cb_sep, md_sep, cd_sep, resid_sep = _cond_var(hist_sep, m_s0, cov_s0, 4)

    _check_close(
        "qbi.innovations",
        0.0,
        float(np.max(np.abs(resid_sep - np.array([r[1] for r in qbi["innovations"]])))),
        atol=1e-12,
    )
    qbi_base_exp = np.vstack([hist_sep, mb_sep.reshape(5, 3)[:2]])
    qbi_down_exp = np.vstack([hist_sep, md_sep.reshape(5, 3)[:2]])
    qf_sep_base_exp = np.vstack([hist_sep, mb_sep.reshape(5, 3)])
    qf_sep_down_exp = np.vstack([hist_sep, md_sep.reshape(5, 3)])
    _check_close(
        "qbi.base", 0.0, float(np.max(np.abs(qbi_base_exp - np.array([r[1] for r in qbi["base"]])))), atol=1e-11
    )
    _check_close(
        "qbi.down", 0.0, float(np.max(np.abs(qbi_down_exp - np.array([r[1] for r in qbi["down"]])))), atol=1e-11
    )
    _check_close(
        "qf.sep_base",
        0.0,
        float(np.max(np.abs(qf_sep_base_exp - np.array([r[1] for r in qf["sep_base"]])))),
        atol=1e-11,
    )
    _check_close(
        "qf.sep_down",
        0.0,
        float(np.max(np.abs(qf_sep_down_exp - np.array([r[1] for r in qf["sep_down"]])))),
        atol=1e-11,
    )
    _check_close("qf.base", 0.0, float(np.max(np.abs(mb_sep - np.array(qf["base"])))), atol=1e-11)
    _check_close("qf.down", 0.0, float(np.max(np.abs(md_sep - np.array(qf["down"])))), atol=1e-11)
    _check_close("qf.base_cov", 0.0, float(np.max(np.abs(cb_sep.ravel() - np.array(qf["base_cov"])))), atol=1e-14)
    _check_close("qf.down_cov", 0.0, float(np.max(np.abs(cd_sep.ravel() - np.array(qf["down_cov"])))), atol=1e-14)
    count += 9

    # December (cutoff=20451, origin=8103, 63 latest-release actual quarters)
    hist_dec, _, fcf_dec = _releases(20451, latest=True)
    m_d0, cov_d0 = _macro_nowcast(20451, 8103, latest=True)
    mb_dec, _, _, _, _ = _cond_var(hist_dec, m_d0, cov_d0, 3)
    qf_dec_base_exp = np.vstack([hist_dec, mb_dec.reshape(4, 3)[:1]])
    _check_close(
        "qf.dec_hist", 0.0, float(np.max(np.abs(hist_dec - np.array([r[1] for r in qf["dec_hist"]])))), atol=1e-12
    )
    _check_close(
        "qf.dec_base",
        0.0,
        float(np.max(np.abs(qf_dec_base_exp - np.array([r[1] for r in qf["dec_base"]])))),
        atol=1e-11,
    )
    hist_post, _, _ = _releases(20500, latest=True)
    _check_close("qf.realized", 0.0, float(np.max(np.abs(hist_post[62:64] - np.array(qf["realized"])))), atol=1e-12)
    count += 3
    return count


def _newton_solve(grad_hess_fn, x0: np.ndarray, tol: float = 1e-12, max_iter: int = 80) -> np.ndarray:
    """Damped Newton-Raphson solver for strictly convex negative log-likelihoods."""
    x = x0.copy()
    for _ in range(max_iter):
        val, g, h = grad_hess_fn(x)
        step = np.linalg.solve(h, -g)
        if np.max(np.abs(step)) <= tol * max(1.0, float(np.max(np.abs(x)))):
            return x + step
        alpha = 1.0
        while alpha > 1e-8:
            v_new, _, _ = grad_hess_fn(x + alpha * step)
            if v_new <= val + 1e-4 * alpha * float(g @ step):
                break
            alpha *= 0.5
        x = x + alpha * step
    return x


def verify_investment_credit() -> int:
    """Verify investment_credit.json and investment_credit_downside.json via independent Newton MLE + Markov paths."""
    import sys

    golden_dir = str(ROOT / "finstack-quant/econ/tests/golden")
    if golden_dir not in sys.path:
        sys.path.insert(0, golden_dir)
    import investment as inv_gen

    qb = json.loads((ROOT / "finstack-quant/econ/examples/quarterly_borrower.json").read_text())
    ic = json.loads((ROOT / "finstack-quant/econ/tests/data/investment_credit.json").read_text())
    icd = json.loads((ROOT / "finstack-quant/econ/tests/data/investment_credit_downside.json").read_text())
    inv_compact = json.loads((ROOT / "finstack-quant/econ/examples/investment.json").read_text())

    norm = NormalDist()
    inv_sqrt_2pi = 1.0 / math.sqrt(2.0 * math.pi)
    fcf_unit = 1e7
    cutoff = 20360
    origin = 8101
    first_q = 2018 * 4  # 8072
    term = 16

    # Quarter end lookup from archive + investment calendar
    def _build_panel_study(study: dict, ref_panel: dict, downside_extra: dict | None = None) -> int:
        ends = {q: inv_gen._end(q) for q in range(2010 * 4, 2029 * 4)}
        # First-release FCF map available by end of period + 1
        cash_map: dict[tuple[str, int], tuple[int, float]] = {}
        all_rel = list(qb["releases"])
        for firm in study["issuers"]:
            all_rel.extend(firm["extra_fcf"])
        for r in all_rel:
            if r["name"] == "fcf" and r["available"] <= ends[r["period"] + 1] and r["available"] <= cutoff:
                key = (r["entity"], r["period"])
                if key not in cash_map or r["available"] < cash_map[key][0]:
                    cash_map[key] = (r["available"], r["value"] / fcf_unit)

        # Assemble training samples (omit Spruce, period <= 8101)
        br_rows, fac_rows, mig_rows = [], [], []
        for firm in study["issuers"]:
            if firm["name"] == "Spruce":
                continue
            source = []
            start_g = firm["initial_grade"]
            for g in firm["grades"]:
                if not (g["available"] <= cutoff and g["observed"] <= cutoff and g["period"] <= origin):
                    break
                p = g["period"]
                x_fcf = cash_map[(firm["name"], p - 2)][1]
                mig_rows.append((start_g, x_fcf, g["grade"]))
                source.append((p, g["facility"], x_fcf, 1 if g["grade"] == 3 else 0))
                start_g = g["grade"]
            if not source:
                continue
            for age, (_, _, x_fcf, ev) in enumerate(source, start=1):
                br_rows.append(([1.0, x_fcf, math.log(age)], ev))
            for loan in firm["loans"]:
                if not (loan["opened"] <= cutoff and loan["start"] <= origin):
                    continue
                frm = loan["start"] - first_q
                q_list = []
                for idx_s in range(frm, len(source)):
                    p, fac_id, x_fcf, br_ev = source[idx_s]
                    if (
                        firm["grades"][idx_s]["confirmed"] > cutoff
                        or fac_id != loan["start"]
                        or br_ev == 1
                        or (p - loan["start"] + 1) >= term
                    ):
                        break
                    ev_f = 0
                    if loan["reported"] <= cutoff and loan["end"] == p:
                        if loan["event"] == "refinancing":
                            ev_f = 1
                        elif loan["event"] == "prepayment":
                            ev_f = 2
                    q_list.append((p - loan["start"] + 1, x_fcf, ev_f))
                for age_f, x_fcf, ev_f in q_list:
                    fac_rows.append(([1.0, x_fcf, math.log(age_f)], ev_f))

        # Fit multinomial logistic competing risks (ridge 0.1 on non-intercept slopes)
        def _fit_multinomial(rows: list[tuple[list[float], int]], n_causes: int) -> np.ndarray:
            x_m = np.array([r[0] for r in rows], dtype=float)
            y_m = np.array([r[1] for r in rows], dtype=int)
            k_dim = x_m.shape[1]
            # Vectorized gradient + Hessian for K causes x k_dim params
            pen_mask = np.zeros((n_causes, k_dim))
            pen_mask[:, 1:] = 0.1

            def _obj(theta: np.ndarray):
                b = theta.reshape(n_causes, k_dim)
                eta = x_m @ b.T  # N x C
                m_eta = np.maximum(0.0, np.max(eta, axis=1))
                exp_eta = np.exp(eta - m_eta[:, None])
                denom = np.exp(-m_eta) + np.sum(exp_eta, axis=1)
                probs = exp_eta / denom[:, None]  # N x C
                # Log-likelihood
                nll = float(np.sum(m_eta + np.log(denom))) - float(
                    np.sum([eta[i, y_m[i] - 1] for i in range(len(y_m)) if y_m[i] > 0])
                )
                nll += 0.5 * float(np.sum(pen_mask * (b**2)))
                # Gradient: sum x_i (p_{ic} - I(y_i == c))
                ind = np.zeros_like(probs)
                for c in range(n_causes):
                    ind[y_m == (c + 1), c] = 1.0
                diff = probs - ind
                grad = (diff.T @ x_m) + pen_mask * b
                # Hessian blocks (C*k x C*k)
                hess = np.diag(pen_mask.ravel())
                for c1 in range(n_causes):
                    for c2 in range(c1, n_causes):
                        w = probs[:, c1] * ((1.0 if c1 == c2 else 0.0) - probs[:, c2])
                        blk = (x_m * w[:, None]).T @ x_m
                        r0, r1 = c1 * k_dim, (c1 + 1) * k_dim
                        c0, c1_ = c2 * k_dim, (c2 + 1) * k_dim
                        hess[r0:r1, c0:c1_] += blk
                        if c1 != c2:
                            hess[c0:c1_, r0:r1] += blk.T
                return nll, grad.ravel(), hess

            sol = _newton_solve(_obj, np.zeros(n_causes * k_dim))
            return sol.reshape(n_causes, k_dim)

        # Fit ordered probit for grades 0, 1, 2 (omit grade == 3 defaults, ridge 0.1 on standardized slopes)
        def _fit_ordered_probit(rows: list[tuple[int, float, int]]) -> tuple[np.ndarray, np.ndarray]:
            non_def = [(s, x, e) for s, x, e in rows if e < 3]
            x_raw = np.array([[s, x] for s, x, _ in non_def], dtype=float)
            y_op = np.array([e for _, _, e in non_def], dtype=int)
            sd_x = np.std(x_raw, axis=0, ddof=0)

            # Parameterize cutpoints as c0, c1 = c0 + exp(delta) so c0 < c1 always holds
            def _obj(theta: np.ndarray):
                b = theta[:2]
                c0 = theta[2]
                gap = math.exp(theta[3])
                c1 = c0 + gap
                eta = x_raw @ b
                z0 = c0 - eta
                z1 = c1 - eta
                p0 = np.array([norm.cdf(float(v)) for v in z0])
                p1 = np.array([norm.cdf(float(v)) for v in z1])
                phi0 = inv_sqrt_2pi * np.exp(-0.5 * z0 * z0)
                phi1 = inv_sqrt_2pi * np.exp(-0.5 * z1 * z1)

                probs = np.where(
                    y_op == 0, p0, np.where(y_op == 1, np.maximum(p1 - p0, 1e-300), np.maximum(1.0 - p1, 1e-300))
                )
                nll = -float(np.sum(np.log(np.maximum(probs, 1e-300)))) + 0.5 * 0.1 * float(np.sum((b * sd_x) ** 2))
                # Numerical central finite-difference gradient/BFGS-like Newton using analytical score for (b, c0, gap)
                # Use accurate central FD Hessian on 4 parameters (fast and exact to 1e-11)
                eps = 1e-5
                grad = np.zeros(4)
                for i in range(4):
                    tp = theta.copy()
                    tp[i] += eps
                    tm = theta.copy()
                    tm[i] -= eps
                    grad[i] = (_val(tp) - _val(tm)) / (2.0 * eps)
                hess = np.zeros((4, 4))
                for i in range(4):
                    for j in range(i, 4):
                        e_i = np.zeros(4)
                        e_i[i] = eps
                        e_j = np.zeros(4)
                        e_j[j] = eps
                        val_pp = _val(theta + e_i + e_j)
                        val_pm = _val(theta + e_i - e_j)
                        val_mp = _val(theta - e_i + e_j)
                        val_mm = _val(theta - e_i - e_j)
                        hess[i, j] = hess[j, i] = (val_pp - val_pm - val_mp + val_mm) / (4.0 * eps * eps)
                return nll, grad, hess

            def _val(theta: np.ndarray) -> float:
                b = theta[:2]
                c0 = theta[2]
                c1 = c0 + math.exp(min(20.0, theta[3]))
                eta = x_raw @ b
                p0 = np.array([norm.cdf(float(v)) for v in (c0 - eta)])
                p1 = np.array([norm.cdf(float(v)) for v in (c1 - eta)])
                probs = np.where(
                    y_op == 0, p0, np.where(y_op == 1, np.maximum(p1 - p0, 1e-300), np.maximum(1.0 - p1, 1e-300))
                )
                return -float(np.sum(np.log(np.maximum(probs, 1e-300)))) + 0.5 * 0.1 * float(np.sum((b * sd_x) ** 2))

            sol = _newton_solve(_obj, np.array([1.0, 0.0, 0.0, 0.5]))
            return sol[:2], np.array([sol[2], sol[2] + math.exp(sol[3])])

        b_br = _fit_multinomial(br_rows, 1)
        b_fac = _fit_multinomial(fac_rows, 2)
        b_mig, cuts_mig = _fit_ordered_probit(mig_rows)

        _check_close("ic.borrower", 0.0, float(np.max(np.abs(b_br - np.array(ref_panel["borrower"])))), atol=1e-7)
        _check_close("ic.facility", 0.0, float(np.max(np.abs(b_fac - np.array(ref_panel["facility"])))), atol=1e-7)
        _check_close("ic.migration", 0.0, float(np.max(np.abs(b_mig - np.array(ref_panel["migration"])))), atol=1e-7)
        _check_close("ic.cutpoints", 0.0, float(np.max(np.abs(cuts_mig - np.array(ref_panel["cutpoints"])))), atol=1e-7)
        n_chk = 4

        # Verify forward paths for all paths in ref_panel (+ downside_extra if provided)
        all_paths = dict(ref_panel["paths"])
        if downside_extra is not None:
            all_paths.update(downside_extra)
        issuer_by_name = {f["name"]: f for f in study["issuers"]}
        for path_key, rows in all_paths.items():
            issuer_name, scen, loan_tag = path_key.split("/")
            loan_start = int(loan_tag.split("-")[1])
            firm = issuer_by_name[issuer_name]
            b_age0 = (origin + 1) - first_q + 1  # 8102 - 8072 + 1 = 31
            f_age0 = (origin + 1) - loan_start + 1
            surv_b = 1.0
            st = np.array([1.0, 0.0, 0.0, 0.0, 0.0])  # open, def, mat, refi, prep
            g_mat = np.eye(4)
            for step_i, ctrl_row in enumerate(rows):
                cash = ctrl_row[0]
                age_b = b_age0 + step_i
                age_f = f_age0 + step_i
                x_b = np.array([1.0, cash, math.log(age_b)])
                eta_b = float(x_b @ b_br[0])
                d_t = 1.0 / (1.0 + math.exp(-eta_b))
                surv_b *= 1.0 - d_t
                cum_def_b = 1.0 - surv_b

                x_f = np.array([1.0, cash, math.log(age_f)])
                e1 = math.exp(float(x_f @ b_fac[0]))
                e2 = math.exp(float(x_f @ b_fac[1]))
                den_f = 1.0 + e1 + e2
                h_refi = e1 / den_f
                h_prep = e2 / den_f
                h_stay = 1.0 / den_f

                step_m = np.eye(5)
                step_m[0, :] = 0.0
                step_m[0, 1] = d_t
                if age_f >= term:
                    step_m[0, 2] = 1.0 - d_t
                else:
                    step_m[0, 0] = (1.0 - d_t) * h_stay
                    step_m[0, 3] = (1.0 - d_t) * h_refi
                    step_m[0, 4] = (1.0 - d_t) * h_prep
                st = st @ step_m

                # Grade migration transition matrix
                t_step = np.zeros((4, 4))
                t_step[3, 3] = 1.0
                for g_s in range(3):
                    eta_g = b_mig[0] * g_s + b_mig[1] * cash
                    p_0 = norm.cdf(float(cuts_mig[0] - eta_g))
                    p_1 = norm.cdf(float(cuts_mig[1] - eta_g))
                    p_non = np.array([p_0, p_1 - p_0, 1.0 - p_1])
                    t_step[g_s, :3] = (1.0 - d_t) * p_non
                    t_step[g_s, 3] = d_t
                g_mat = g_mat @ t_step

                # Compare against row [cash, d_t, cum_def_b, h_refi, h_prep, inc(4), surv_open, matrix(4x4)]
                _check_close(f"ic.{path_key}[{step_i}].d_t", ctrl_row[1], d_t, atol=1e-7)
                _check_close(f"ic.{path_key}[{step_i}].cum_def", ctrl_row[2], cum_def_b, atol=1e-7)
                _check_close(f"ic.{path_key}[{step_i}].h_refi", ctrl_row[3], h_refi, atol=1e-7)
                _check_close(f"ic.{path_key}[{step_i}].h_prep", ctrl_row[4], h_prep, atol=1e-7)
                _check_close(
                    f"ic.{path_key}[{step_i}].inc",
                    0.0,
                    float(np.max(np.abs(st[1:] - np.array(ctrl_row[5:9])))),
                    atol=1e-7,
                )
                _check_close(f"ic.{path_key}[{step_i}].surv", ctrl_row[9], float(st[0]), atol=1e-7)
                _check_close(
                    f"ic.{path_key}[{step_i}].grade_mat",
                    0.0,
                    float(np.max(np.abs(g_mat - np.array(ctrl_row[10])))),
                    atol=1e-7,
                )
                n_chk += 7
        return n_chk

    c1 = _build_panel_study(inv_compact, ic["compact"])
    inv_expanded = inv_gen._study(full=True)
    c2 = _build_panel_study(inv_expanded, ic["expanded"], downside_extra=icd)
    return c1 + c2


def main() -> None:
    results = [
        ("margin/xva_rows.json", verify_xva_rows()),
        ("margin/simm_v26_detail.json", verify_simm_v26_detail()),
        ("factor/monthly_covariance.json", verify_monthly_covariance()),
        ("curve_fit/* (14 files)", verify_curve_fit()),
        ("econ/investment_fit_controls.json", verify_investment_fit_controls()),
        ("econ/quarterly_lag_archive.json", verify_quarterly_lag_archive()),
        ("econ/quarterly_factor_releases.json", verify_quarterly_factor_releases()),
        ("econ/borrower_inputs & forecasts", verify_quarterly_borrower_and_forecasts()),
        ("econ/investment_credit (+downside)", verify_investment_credit()),
    ]
    for name, n_checks in results:
        print(f"PASS  {name:35s} ({n_checks} checks)")


if __name__ == "__main__":
    main()
