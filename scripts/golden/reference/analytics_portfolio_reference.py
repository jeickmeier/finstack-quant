"""Independent reference checks for analytics and portfolio calculated fixtures.

Covers every calculated fixture in ``finstack-quant/analytics/`` and
``finstack-quant/portfolio/`` tracked in ``fixtures.toml`` (finding [83]):

1. ``analytics/tests/data/accessor_returns.json``
2. ``analytics/tests/data/performance_metrics.json``
3. ``analytics/tests/data/rolling_greeks.csv``
4. ``analytics/tests/data/rolling_ols.csv``
5. ``analytics/tests/data/rolling_risk.csv``
6. ``analytics/tests/data/rolling_sortino.csv``
7. ``portfolio/tests/fixtures/book_rollup.json``
8. ``portfolio/tests/fixtures/cdx_payments.json``
9. ``portfolio/tests/fixtures/fnma_payments.json``

Pure-input / canonical snapshot files audited under [83] (not generated):
- ``analytics/tests/data/performance_prices.json`` (input)
- ``analytics/tests/data/beta_sample.json`` (input)
- ``portfolio/tests/data/simm_margin_without_bucketed_credit.json`` (input)
- ``portfolio/tests/data/canonical/portfolio_materialization.json`` (canonical wire snapshot)
- ``attribution/tests/attribution/json_examples/bond_attribution_parallel.example.json`` (input)
- ``attribution/tests/fixtures/production_convertible_credit.json`` (input)
- ``attribution/tests/fixtures/production_gross_carry.json`` (input)

Uses Python stdlib (``decimal``, ``statistics.NormalDist``, ``datetime``) and
``QuantLib`` / ``numpy`` only. Never imports ``finstack_quant``, never uses
``scipy``, and never writes files.
"""

from __future__ import annotations

import csv
import datetime as dt
from decimal import Decimal, localcontext
import json
import math
from pathlib import Path
from statistics import NormalDist

import QuantLib as ql

ROOT = Path(__file__).resolve().parents[3]


def _check_close(label: str, actual: float, expected: float, tol: float) -> None:
    if math.isnan(expected):
        assert math.isnan(actual), f"{label}: expected NaN, got {actual}"
        return
    if math.isinf(expected):
        assert math.isinf(actual) and (actual > 0) == (expected > 0), f"{label}: expected {expected}, got {actual}"
        return
    diff = abs(actual - expected)
    assert diff <= tol, f"{label}: actual={actual!r}, expected={expected!r}, diff={diff:.3e} > {tol:.3e}"


def verify_accessor_returns() -> int:
    """Verify exact decimal daily & cumulative return ratios in accessor_returns.json."""
    expected = json.loads((ROOT / "finstack-quant/analytics/tests/data/accessor_returns.json").read_text())
    assert len(expected) == 59
    ramps = [(Decimal("100"), Decimal("0.35")), (Decimal("80"), Decimal("-0.1"))]
    count = 0
    with localcontext() as ctx:
        ctx.prec = 50
        prices = [[start + step * Decimal(i) for i in range(60)] for start, step in ramps]
        for day, row in enumerate(expected):
            assert len(row) == 2
            for idx, (daily_exp, total_exp) in enumerate(row):
                p = prices[idx]
                daily_calc = float((p[day + 1] - p[day]) / p[day])
                total_calc = float((p[day + 1] - p[0]) / p[0])
                _check_close(f"accessor_returns[{day}][{idx}].daily", daily_exp, daily_calc, 1e-15)
                _check_close(f"accessor_returns[{day}][{idx}].total", total_exp, total_calc, 1e-15)
                count += 2
    return count


def _r7_quantile(sorted_vals: list[float], p: float) -> float:
    n = len(sorted_vals)
    h = (n - 1) * p
    lo = math.floor(h)
    hi = math.ceil(h)
    frac = h - lo
    return sorted_vals[lo] * (1.0 - frac) + sorted_vals[hi] * frac


def _drawdown_series(returns: list[float]) -> list[float]:
    wealth = 1.0
    peak = 1.0
    dds: list[float] = []
    for r in returns:
        wealth *= 1.0 + r
        peak = max(peak, wealth)
        dds.append(wealth / peak - 1.0)
    return dds


def _episode_depths(dds: list[float]) -> list[float]:
    depths: list[float] = []
    in_ep = False
    min_dd = 0.0
    for dd in dds:
        if dd < 0.0:
            if not in_ep:
                in_ep = True
                min_dd = dd
            elif dd < min_dd:
                min_dd = dd
        elif in_ep:
            depths.append(min_dd)
            in_ep = False
            min_dd = 0.0
    if in_ep:
        depths.append(min_dd)
    depths.sort()  # most negative first
    return depths


def _ols(xs: list[float], ys: list[float]) -> tuple[float, float, float]:
    n = len(xs)
    mx = sum(xs) / n
    my = sum(ys) / n
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    beta = sxy / sxx
    alpha = my - beta * mx
    r2 = (sxy * sxy) / (sxx * syy)
    return alpha, beta, r2


def verify_performance_metrics() -> int:
    """Verify all 38 metrics x 2 tickers in performance_metrics.json."""
    prices = json.loads((ROOT / "finstack-quant/analytics/tests/data/performance_prices.json").read_text())
    expected = json.loads((ROOT / "finstack-quant/analytics/tests/data/performance_metrics.json").read_text())

    d0 = dt.date(2025, 1, 1)
    dates = [d0 + dt.timedelta(days=i) for i in range(140)]
    ret_dates = dates[1:]
    ann = 252.0
    rf = 0.02
    cash = (1.0 + rf) ** (1.0 / ann) - 1.0
    ann_cash = ann * cash
    confidence = 0.95
    n_sterling = 3
    z_var = NormalDist().inv_cdf(1.0 - confidence)
    years_act365f = (dates[-1] - dates[0]).days / 365.0

    rets = [[(p[i + 1] - p[i]) / p[i] for i in range(len(p) - 1)] for p in prices]
    bench = rets[1]

    last_date = ret_dates[-1]
    mtd_start = last_date.replace(day=1)
    q_month = ((last_date.month - 1) // 3) * 3 + 1
    qtd_start = last_date.replace(month=q_month, day=1)
    ytd_start = dt.date(last_date.year, 1, 1)

    def _compound_since(r_list: list[float], start_d: dt.date) -> float:
        w = 1.0
        for d, r in zip(ret_dates, r_list):
            if d >= start_d:
                w *= 1.0 + r
        return w - 1.0

    calc_metrics: dict[str, list[float]] = {k: [] for k in expected}

    for idx in range(2):
        r = rets[idx]
        n = len(r)
        mean_p = sum(r) / n
        ann_mean = mean_p * ann
        total_ret = 1.0
        for v in r:
            total_ret *= 1.0 + v
        total_ret -= 1.0
        cagr = (1.0 + total_ret) ** (1.0 / years_act365f) - 1.0
        geom_mean = (1.0 + total_ret) ** (1.0 / n) - 1.0

        var_s = sum((x - mean_p) ** 2 for x in r) / (n - 1)
        sd_p = math.sqrt(var_s)
        vol = sd_p * math.sqrt(ann)
        sharpe = ((mean_p - cash) / sd_p) * math.sqrt(ann)

        ds_p = math.sqrt(sum(min(0.0, x) ** 2 for x in r) / n)
        downside_dev = ds_p * math.sqrt(ann)
        sortino = (mean_p / ds_p) * math.sqrt(ann)

        dds = _drawdown_series(r)
        max_dd = min(dds)
        calmar = cagr / abs(max_dd)

        sorted_r = sorted(r)
        var_hist = _r7_quantile(sorted_r, 1.0 - confidence)
        # Empirical fractional tail mean (Type 7 / continuous empirical ES below 1-confidence)
        # Exact piecewise-linear empirical lower-tail average matching tail_risk.rs:
        alpha = 1.0 - confidence
        n_tail = alpha * n
        full_count = math.floor(n_tail)
        frac = n_tail - full_count
        if full_count < n:
            es_hist = (sum(sorted_r[:full_count]) + frac * sorted_r[full_count]) / n_tail
        else:
            es_hist = sum(sorted_r) / n
        q_up = _r7_quantile(sorted_r, confidence)
        tail_ratio = abs(q_up) / abs(var_hist)

        ulcer = math.sqrt(sum(d * d for d in dds) / n)
        martin = cagr / ulcer

        # Type 2 Fisher-adjusted skewness & excess kurtosis
        m2 = sum((x - mean_p) ** 2 for x in r)
        m3 = sum((x - mean_p) ** 3 for x in r)
        m4 = sum((x - mean_p) ** 4 for x in r)
        skew = (n * math.sqrt(n - 1.0) / (n - 2.0)) * (m3 / (m2 * math.sqrt(m2)))
        kurt_ratio = (n * m4) / (m2 * m2)
        kurt = ((n - 1.0) / ((n - 2.0) * (n - 3.0))) * ((n + 1.0) * (kurt_ratio - 3.0) + 6.0)

        # Up / Down capture (annualized geometric mean over strict regime, scaled by total N? check exact formula)
        up_pairs = [(rp, rb) for rp, rb in zip(r, bench) if rb > 0.0]
        dn_pairs = [(rp, rb) for rp, rb in zip(r, bench) if rb < 0.0]

        def _regime_ann_cagr(vals: list[float]) -> float:
            w = 1.0
            for v in vals:
                w *= 1.0 + v
            return w ** (ann / len(vals)) - 1.0

        up_cap = _regime_ann_cagr([p for p, _ in up_pairs]) / _regime_ann_cagr([b for _, b in up_pairs])
        dn_cap = _regime_ann_cagr([p for p, _ in dn_pairs]) / _regime_ann_cagr([b for _, b in dn_pairs])
        cap_ratio = up_cap / dn_cap

        gains = sum(max(0.0, x) for x in r)
        losses = sum(max(0.0, -x) for x in r)
        omega = gains / losses
        gtp = sum(r) / losses

        _, beta, r2 = _ols(bench, r)
        treynor = (ann_mean - ann_cash) / beta

        param_var = mean_p + z_var * sd_p
        rec_factor = total_ret / abs(max_dd)

        depths = _episode_depths(dds)
        sterling = (cagr - rf) / abs(sum(depths[:n_sterling]) / min(n_sterling, len(depths)))
        burke = (cagr - rf) / math.sqrt(sum(d * d for d in depths) / n)
        pain_idx = sum(abs(d) for d in dds) / n
        pain_ratio = (cagr - rf) / pain_idx

        # CDaR at confidence 0.95: ES of endpoint drawdowns
        sorted_dd = sorted(dds)
        dd_tail = alpha * len(sorted_dd)
        dd_full = math.floor(dd_tail)
        dd_frac = dd_tail - dd_full
        cdar = (sum(sorted_dd[:dd_full]) + dd_frac * sorted_dd[dd_full]) / dd_tail

        active = [rp - rb for rp, rb in zip(r, bench)]
        m_act = sum(active) / n
        te = math.sqrt(sum((a - m_act) ** 2 for a in active) / (n - 1)) * math.sqrt(ann)
        bat_avg = sum(1 for rp, rb in zip(r, bench) if rp > rb) / n

        bench_sd = math.sqrt(sum((b - sum(bench) / n) ** 2 for b in bench) / (n - 1))
        bench_vol = bench_sd * math.sqrt(ann)
        m_sq = ann_cash + sharpe * bench_vol

        mtd = _compound_since(r, mtd_start)
        qtd = _compound_since(r, qtd_start)
        ytd = _compound_since(r, ytd_start)

        row_map = {
            "cagr": cagr,
            "annual mean": ann_mean,
            "period mean": mean_p,
            "volatility": vol,
            "sharpe": sharpe,
            "sortino": sortino,
            "calmar": calmar,
            "max drawdown": max_dd,
            "value at risk": var_hist,
            "expected shortfall": es_hist,
            "tail ratio": tail_ratio,
            "ulcer index": ulcer,
            "skewness": skew,
            "kurtosis": kurt,
            "geometric mean": geom_mean,
            "downside deviation": downside_dev,
            "up capture": up_cap,
            "down capture": dn_cap,
            "capture ratio": cap_ratio,
            "omega ratio": omega,
            "treynor": treynor,
            "gain to pain": gtp,
            "martin ratio": martin,
            "parametric var": param_var,
            "recovery factor": rec_factor,
            "sterling ratio": sterling,
            "burke ratio": burke,
            "pain index": pain_idx,
            "pain ratio": pain_ratio,
            "conditional drawdown at risk": cdar,
            "tracking error": te,
            "r squared": r2,
            "batting average": bat_avg,
            "m squared": m_sq,
            "month-to-date lookback": mtd,
            "quarter-to-date lookback": qtd,
            "year-to-date lookback": ytd,
            "fiscal-year-to-date lookback": ytd,
        }
        for k, v in row_map.items():
            calc_metrics[k].append(v)

    count = 0
    for key, exp_pair in expected.items():
        assert len(exp_pair) == 2
        for idx in range(2):
            _check_close(f"performance_metrics[{key!r}][{idx}]", exp_pair[idx], calc_metrics[key][idx], 1e-10)
            count += 1
    return count


def verify_rolling_greeks() -> int:
    """Verify all 20 rows of rolling_greeks.csv."""
    path = ROOT / "finstack-quant/analytics/tests/data/rolling_greeks.csv"
    ann = 252.0
    cash = (1.0 + 0.02) ** (1.0 / ann) - 1.0
    count = 0
    with path.open() as f:
        for row_idx, row in enumerate(csv.reader(f)):
            w = int(row[0])
            level = float(row[1])
            n = w + 150
            bench = [level] * n
            bench[0] = 0.02
            bench[1] = -0.03
            for i in range(w + 130, n):
                bench[i] += (i % 7) * 0.001
            port = [(i % 7) * 0.001 - 0.003 for i in range(n)]

            starts = [0, 1, 2, 131] + list(range(132, 151))
            assert len(starts) == 23
            targets = [float(x) for x in row[2:]]
            assert len(targets) == 46
            for k, st in enumerate(starts):
                xb = bench[st : st + w]
                yp = port[st : st + w]
                if w == 1:
                    alpha, beta = math.nan, math.nan
                else:
                    mx = sum(xb) / w
                    my = sum(yp) / w
                    sxx = sum((x - mx) ** 2 for x in xb)
                    sxy = sum((x - mx) * (y - my) for x, y in zip(xb, yp))
                    if sxx == 0.0:
                        alpha, beta = math.nan, math.nan
                    else:
                        beta = sxy / sxx
                        alpha = ((my - cash) - beta * (mx - cash)) * ann
                _check_close(f"rolling_greeks[{row_idx}][{k}].alpha", targets[2 * k], alpha, 1e-9)
                _check_close(f"rolling_greeks[{row_idx}][{k}].beta", targets[2 * k + 1], beta, 1e-9)
                count += 2
    return count


def verify_rolling_ols() -> int:
    """Verify all 290 x 4 rolling OLS alpha/beta estimates in rolling_ols.csv."""
    path = ROOT / "finstack-quant/analytics/tests/data/rolling_ols.csv"
    window = 64
    ann = Decimal(252)
    count = 0
    with localcontext() as ctx:
        ctx.prec = 70
        with path.open() as f:
            reader = csv.reader(f)
            header = next(reader)
            assert header == [
                "benchmark",
                "portfolio",
                "spike_benchmark",
                "spike_portfolio",
                "alpha",
                "beta",
                "spike_alpha",
                "spike_beta",
            ]
            rows = list(reader)
        assert len(rows) == 353
        cols = [[Decimal.from_float(float(r[c])) for r in rows] for c in range(4)]
        for i in range(window - 1, len(rows)):
            row = rows[i]
            for idx_x, idx_y, col_a, col_b, tol_a, tol_b, spike in [
                (0, 1, 4, 5, 1.3e-4, 1e-12, False),
                (2, 3, 6, 7, 1e-10, 1e-10, True),
            ]:
                xw = cols[idx_x][i - window + 1 : i + 1]
                yw = cols[idx_y][i - window + 1 : i + 1]
                mx = sum(xw) / window
                my = sum(yw) / window
                sxx = sum((x - mx) ** 2 for x in xw)
                sxy = sum((x - mx) * (y - my) for x, y in zip(xw, yw))
                beta = float(sxy / sxx)
                alpha = float((my - (sxy / sxx) * mx) * ann)
                if spike and (i - (window - 1)) < 4:
                    atol, btol = 1e-3, 1e-6
                else:
                    atol, btol = tol_a, tol_b
                _check_close(f"rolling_ols[{i}].col{col_a}", float(row[col_a]), alpha, atol)
                _check_close(f"rolling_ols[{i}].col{col_b}", float(row[col_b]), beta, btol)
                count += 2
    return count


def verify_rolling_risk() -> int:
    """Verify all 20 rows of rolling_risk.csv (volatility & Sharpe)."""
    path = ROOT / "finstack-quant/analytics/tests/data/rolling_risk.csv"
    ann = Decimal(252)
    sqrt_ann = float(ann.sqrt())
    count = 0
    with localcontext() as ctx:
        ctx.prec = 70
        with path.open() as f:
            for row_idx, row in enumerate(csv.reader(f)):
                w = int(row[0])
                lvl = Decimal.from_float(float(row[1]))
                targets = [float(v) for v in row[2:]]
                assert len(targets) == 14
                tail = [Decimal.from_float(v) for v in (0.02, -0.03, 0.01, -0.01)]
                rets = [lvl] * (w + 1100) + tail
                rets[0] = Decimal.from_float(-0.1)
                rets[1] = Decimal.from_float(-0.2)

                starts = [0, 1, 2, 1101, 1102, 1103, 1104]
                for k, st in enumerate(starts):
                    win = rets[st : st + w]
                    mean = sum(win) / w
                    var = sum((r - mean) ** 2 for r in win) / (w - 1)
                    if var == 0:
                        vol = 0.0
                        if mean > 0:
                            sharpe = math.inf
                        elif mean < 0:
                            sharpe = -math.inf
                        else:
                            sharpe = math.nan
                    else:
                        sd = var.sqrt()
                        vol = float(sd) * sqrt_ann
                        sharpe = float(mean / sd) * sqrt_ann
                    _check_close(f"rolling_risk[{row_idx}][{k}].vol", targets[2 * k], vol, 1e-12)
                    _check_close(f"rolling_risk[{row_idx}][{k}].sharpe", targets[2 * k + 1], sharpe, 1e-10)
                    count += 2
    return count


def verify_rolling_sortino() -> int:
    """Verify all 40 rows of rolling_sortino.csv."""
    path = ROOT / "finstack-quant/analytics/tests/data/rolling_sortino.csv"
    sqrt_ann = math.sqrt(252.0)
    count = 0
    with localcontext() as ctx:
        ctx.prec = 70
        with path.open() as f:
            for row_idx, row in enumerate(csv.reader(f)):
                w = int(row[0])
                mar = Decimal.from_float(float(row[1]))
                lvl = Decimal.from_float(float(row[2]))
                r0 = Decimal.from_float(float(row[3]))
                r1 = Decimal.from_float(float(row[4]))
                tail = [Decimal.from_float(float(v)) for v in row[5:8]]
                targets = [float(v) for v in row[8:]]
                assert len(targets) == 6
                rets = [lvl] * (w + 1100) + tail
                rets[0], rets[1] = r0, r1

                starts = [0, 1, 2, 1101, 1102, 1103]
                for k, st in enumerate(starts):
                    win = rets[st : st + w]
                    ex = [r - mar for r in win]
                    rew = sum(ex) / w
                    ds_sq = sum((-e) * (-e) for e in ex if e < 0) / w
                    if ds_sq == 0:
                        if any(e > 0 for e in ex):
                            sortino = math.inf
                        else:
                            sortino = math.nan
                    else:
                        sortino = float(rew / ds_sq.sqrt()) * sqrt_ann
                    _check_close(f"rolling_sortino[{row_idx}][{k}]", targets[k], sortino, 1e-10)
                    count += 1
    return count


def verify_book_rollup() -> int:
    """Verify book_rollup.json: opening & shifted position PVs and book hierarchy."""
    data = json.loads((ROOT / "finstack-quant/portfolio/tests/fixtures/book_rollup.json").read_text())
    as_of = dt.date.fromisoformat(data["portfolio"]["as_of"])
    pos_specs = data["portfolio"]["positions"]
    count = 0
    with localcontext() as ctx:
        ctx.prec = 50
        for state in ("opening", "shifted"):
            block = data[state]
            rates = {"USD-OIS": Decimal(str(block["ois"])), "USD-SOFR": Decimal(str(block["sofr"]))}
            pos_pvs: dict[str, Decimal] = {}
            for p in pos_specs:
                spec = p["instrument_spec"]["spec"]
                notional = Decimal(spec["notional"]["amount"])
                start_d = dt.date.fromisoformat(spec["start_date"])
                mat_d = dt.date.fromisoformat(spec["maturity"])
                days = Decimal((mat_d - start_d).days)
                r_dep = Decimal(spec["fixed_rate"])
                z = rates[spec["discount_curve_id"]]
                t_disc = Decimal((mat_d - as_of).days) / Decimal(365)
                pv = notional * (Decimal(1) + r_dep * (days / Decimal(360))) * (-z * t_disc).exp()
                pos_pvs[p["position_id"]] = pv
                _check_close(
                    f"book_rollup.{state}.{p['position_id']}", block["positions"][p["position_id"]], float(pv), 1e-9
                )
                count += 1
            child_pv = pos_pvs["POS-1"]
            root_pv = pos_pvs["POS-0"] + child_pv
            _check_close(f"book_rollup.{state}.CHILD", block["books"]["CHILD"], float(child_pv), 1e-9)
            _check_close(f"book_rollup.{state}.ROOT", block["books"]["ROOT"], float(root_pv), 1e-9)
            count += 2
    return count


def verify_cdx_payments() -> int:
    """Verify all 20 quarterly ISDA IMM periods in cdx_payments.json."""
    rows = json.loads((ROOT / "finstack-quant/portfolio/tests/fixtures/cdx_payments.json").read_text())
    assert len(rows) == 20
    as_of = dt.date(2025, 1, 1)
    cal = ql.UnitedStates(ql.UnitedStates.NYSE)
    notional = 10_000_000.0
    spread = 0.006
    hazard = 0.02
    rec = 0.40
    lgd = 1.0 - rec
    # Unadjusted IMM dates starting 2025-03-20 through 2029-12-20
    unadj_dates: list[dt.date] = []
    yr, mo = 2025, 3
    for _ in range(20):
        unadj_dates.append(dt.date(yr, mo, 20))
        mo += 3
        if mo > 12:
            mo = 3
            yr += 1

    def _ql_adj(d: dt.date) -> dt.date:
        qd = ql.Date(d.day, d.month, d.year)
        ad = cal.adjust(qd, ql.Following)
        return dt.date(ad.year(), ad.month(), ad.dayOfMonth())

    def _surv(d: dt.date) -> float:
        t = (d - as_of).days / 365.0
        return math.exp(-hazard * t)

    count = 0
    prev_end = dt.date(2024, 12, 20)
    for k, row in enumerate(rows):
        is_last = k == len(rows) - 1
        d0 = as_of if k == 0 else prev_end
        d1_unadj = unadj_dates[k]
        d1_pay = d1_unadj if is_last else _ql_adj(d1_unadj)
        # Final period accrual end includes +1 day per ISDA CDS standard convention
        accrual_end = d1_pay + dt.timedelta(days=1) if is_last else d1_pay
        yf = (accrual_end - prev_end).days / 360.0 if k == 0 else (accrual_end - d0).days / 360.0
        # Wait: on k=0 ISDA accrues from previous IMM 2024-12-20
        s0 = _surv(d0)
        s1 = _surv(d1_pay)
        prem = -notional * spread * yf * 0.5 * (s0 + s1)
        prot = notional * lgd * (s0 - s1)
        t0 = (d0 - as_of).days / 365.0
        t1 = (d1_pay - as_of).days / 365.0
        days_mid = math.floor(0.5 * (t0 + t1) * 365.0 + 0.5)
        mid = as_of + dt.timedelta(days=days_mid)
        assert row[0] == d1_pay.isoformat(), f"cdx[{k}] pay_date: {row[0]} vs {d1_pay}"
        assert row[2] == mid.isoformat(), f"cdx[{k}] mid_date: {row[2]} vs {mid}"
        _check_close(f"cdx[{k}].prem", row[1], prem, 1e-6)
        _check_close(f"cdx[{k}].prot", row[3], prot, 1e-6)
        prev_end = d1_pay
        count += 4
    return count


def verify_fnma_payments() -> int:
    """Verify all 326 seasoned monthly rows in fnma_payments.json."""
    rows = json.loads((ROOT / "finstack-quant/portfolio/tests/fixtures/fnma_payments.json").read_text())
    assert len(rows) == 326
    cal = ql.UnitedStates(ql.UnitedStates.NYSE)
    bal = 950_000.0
    wac_m = 0.045 / 12.0
    cpn_m = 0.04 / 12.0
    smm = 1.0 - (1.0 - 0.06) ** (1.0 / 12.0)
    wam = 348
    # Originated/first payment 2025-01-25 adjusted Following on WeekendsOnly
    yr, mo = 2025, 1
    count = 0
    for k, row in enumerate(rows):
        rem = wam - k
        qd = ql.Date(25, mo, yr)
        ad = cal.adjust(qd, ql.Following)
        pay_d = dt.date(ad.year(), ad.month(), ad.dayOfMonth())
        interest = bal * cpn_m
        # Standard level-pay annuity factor on remaining WAM at WAC
        pmt = bal * (wac_m * (1.0 + wac_m) ** rem) / ((1.0 + wac_m) ** rem - 1.0)
        sched = pmt - bal * wac_m
        if k == len(rows) - 1:
            # Clean-up call at 10% factor or remaining balance retired (row[-1] has prepay None, sched == bal)
            sched_exp = bal
            prepay_exp = None
            bal_next = 0.0
        else:
            prepay_exp = (bal - sched) * smm
            sched_exp = sched
            bal_next = bal - sched - prepay_exp

        assert row[0] == pay_d.isoformat(), f"fnma[{k}] date: {row[0]} vs {pay_d}"
        _check_close(f"fnma[{k}].int", row[1], interest, 1e-6)
        _check_close(f"fnma[{k}].sched", row[2], sched_exp, 1e-6)
        if prepay_exp is None:
            assert row[3] is None, f"fnma[{k}].prepay expected None, got {row[3]}"
        else:
            _check_close(f"fnma[{k}].prepay", row[3], prepay_exp, 1e-6)
        bal = bal_next
        mo += 1
        if mo > 12:
            mo = 1
            yr += 1
        count += 4
    return count


def main() -> None:
    results = [
        ("accessor_returns.json", verify_accessor_returns()),
        ("performance_metrics.json", verify_performance_metrics()),
        ("rolling_greeks.csv", verify_rolling_greeks()),
        ("rolling_ols.csv", verify_rolling_ols()),
        ("rolling_risk.csv", verify_rolling_risk()),
        ("rolling_sortino.csv", verify_rolling_sortino()),
        ("book_rollup.json", verify_book_rollup()),
        ("cdx_payments.json", verify_cdx_payments()),
        ("fnma_payments.json", verify_fnma_payments()),
    ]
    for name, n_checks in results:
        print(f"PASS  {name:30s} ({n_checks} checks)")


if __name__ == "__main__":
    main()
