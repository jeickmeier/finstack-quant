"""Independent reference verifier for all five ``calibration/`` fixtures.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.calibration_fixtures_reference``.
The script imports nothing from the engine and writes no files. It recomputes
every expected value in all five fixtures under ``finstack-quant/calibration/``
using QuantLib 1.43 and independent SVI / total-variance formulas, prints a
per-fixture summary with maximum error, and exits non-zero on any mismatch.

Fixtures covered (all 5 in ``finstack-quant/calibration/``):

- ``calibration/benches/support/credit_smiles.json``: QuantLib 1.43
  ``sabrVolatility`` for normal (beta=0, alpha=0.01), CEV (beta=0.5, alpha=0.05),
  lognormal (beta=1.0, alpha=0.30), 41 held-out strikes, and 10x21 credit
  vol panel using the ACT/360 annual OIS discount curve.
- ``calibration/tests/fixtures/flat_calendar.json``: linear total-variance
  interpolation between ``w(182/365) = 0.04`` and ``w(1.0) = 0.0401``.
- ``calibration/tests/fixtures/svi_calendar.json``: raw Gatheral SVI total
  variance evaluated per slice at ``F(t) = 100 * exp(0.01*t + 0.09*t^2)`` and
  linearly interpolated in total variance across expiries.
- ``calibration/tests/fixtures/svi_surface.json``: raw Gatheral SVI slices at
  ``183/365``, ``548/365``, and ``3.0`` years with non-flat forward
  ``F(t) = 100 / DF(t)``, linearly interpolated in total variance.
- ``calibration/tests/fixtures/vol_calendar.json``: QuantLib 1.43
  ``sabrVolatility`` on three slices linearly interpolated in total variance.
"""

from datetime import date
import json
import math
from pathlib import Path

import numpy as np
import QuantLib as ql  # type: ignore[import-not-found]

ROOT = Path(__file__).resolve().parents[3]


def raw_svi(k: float, a: float, b: float, rho: float, m: float, sigma: float) -> float:
    """Gatheral raw SVI total variance w(k)."""
    dx = k - m
    return a + b * (rho * dx + math.hypot(dx, sigma))


def verify_credit_smiles() -> tuple[int, float]:
    """Verify ``calibration/benches/support/credit_smiles.json`` via QuantLib SABR."""
    data = json.loads((ROOT / "finstack-quant/calibration/benches/support/credit_smiles.json").read_text())
    strikes = data["strikes"]
    max_err = 0.0
    count = 0

    for label, alpha, beta in [("normal", 0.01, 0.0), ("cev", 0.05, 0.5), ("lognormal", 0.30, 1.0)]:
        for k, exp_v in zip(strikes, data[label], strict=True):
            got = ql.sabrVolatility(k, 0.01, 2.0, alpha, beta, 0.5, -0.25)
            max_err = max(max_err, abs(got - exp_v))
            count += 1

    for k, exp_v in data["held_out"]:
        got = ql.sabrVolatility(k, 0.01, 2.0, 0.30, 1.0, 0.5, -0.25)
        max_err = max(max_err, abs(got - exp_v))
        count += 1

    # ACT/360 OIS linear discount knots from credit_calibration.rs:571-573
    base = date(2026, 5, 8)
    ois_days = [0, 4, 96, 369, 735, 1830]
    ois_dfs = [1.0, 0.999419629, 0.986312630, 0.950282124, 0.907024165, 0.800168315]

    for i, row in enumerate(data["panel"]):
        expiry_d = date.fromisoformat(row["expiry"])
        days = (expiry_d - base).days
        t = days / 365.0
        assert abs(t - row["time"]) < 1e-14
        df_t = float(np.interp(days, ois_days, ois_dfs))
        fwd = 0.01 / df_t
        alpha = 0.280 + 0.005 * i
        for k, exp_v in zip(strikes, row["vols"], strict=True):
            got = ql.sabrVolatility(k, fwd, t, alpha, 1.0, 0.5, -0.25)
            max_err = max(max_err, abs(got - exp_v))
            count += 1

    assert max_err < 1e-10, f"credit_smiles max_err={max_err}"
    return count, max_err


def verify_flat_calendar() -> tuple[int, float]:
    """Verify ``calibration/tests/fixtures/flat_calendar.json``."""
    rows = json.loads((ROOT / "finstack-quant/calibration/tests/fixtures/flat_calendar.json").read_text())
    t1, t2 = 182.0 / 365.0, 1.0
    w1, w2 = 0.04, 0.0401
    max_err = 0.0
    for i, (t, exp_v) in enumerate(rows):
        expected_t = t1 + (t2 - t1) * i / 40.0
        assert abs(t - expected_t) < 1e-14
        w = w1 + (w2 - w1) * (t - t1) / (t2 - t1)
        got = math.sqrt(w / t)
        max_err = max(max_err, abs(got - exp_v))
    assert max_err < 1e-14
    return len(rows), max_err


def verify_svi_calendar() -> tuple[int, float]:
    """Verify ``calibration/tests/fixtures/svi_calendar.json``."""
    rows = json.loads((ROOT / "finstack-quant/calibration/tests/fixtures/svi_calendar.json").read_text())
    strikes = [80.0, 95.0, 103.0, 115.0, 135.0]
    slices = [
        (0.5, (0.015, 0.50, 0.6, 0.20, 0.10)),
        (1.5, (0.060, 0.525, 0.6, 0.08, 0.10)),
        (3.0, (0.180, 0.55, 0.6, 0.00, 0.10)),
    ]
    fwds = {t: 100.0 * math.exp(0.01 * t + 0.09 * t * t) for t, _ in slices}

    max_err = 0.0
    count = 0
    for row in rows:
        t = row[0]
        if t <= 1.5:
            (t_lo, p_lo), (t_hi, p_hi) = slices[0], slices[1]
        else:
            (t_lo, p_lo), (t_hi, p_hi) = slices[1], slices[2]
        alpha_t = (t - t_lo) / (t_hi - t_lo)
        for k, exp_v in zip(strikes, row[1:], strict=True):
            w_lo = raw_svi(math.log(k / fwds[t_lo]), *p_lo)
            w_hi = raw_svi(math.log(k / fwds[t_hi]), *p_hi)
            w = (1.0 - alpha_t) * w_lo + alpha_t * w_hi
            got = math.sqrt(w / t)
            max_err = max(max_err, abs(got - exp_v))
            count += 1
    assert max_err < 1e-14
    return count, max_err


def verify_svi_surface() -> tuple[int, float]:
    """Verify ``calibration/tests/fixtures/svi_surface.json``."""
    rows = json.loads((ROOT / "finstack-quant/calibration/tests/fixtures/svi_surface.json").read_text())
    strikes = [
        71.96158228507392,
        80.0,
        84.29785353394374,
        87.04097393715993,
        94.57807957466859,
        95.0,
        101.96228375495879,
        102.80226040724847,
        103.0,
        113.08248644797332,
        114.3967086031245,
        115.0,
        124.34424848165706,
        125.41875769684313,
        135.0,
        136.77867332982277,
        143.92316457014783,
        151.69998314762162,
        162.1456883746764,
        174.08194787431987,
        189.94209209604952,
        213.10576186386047,
        231.6366976781092,
        254.80036744592013,
        282.5967711672932,
        324.2913767493528,
    ]
    dfs = {
        183.0 / 365.0: 0.9727412568931132,
        548.0 / 365.0: 0.8042189423401577,
        3.0: 0.4317105234290797,
    }
    slices = [
        (183.0 / 365.0, (0.02, 0.15, 0.3, 0.10, 0.25)),
        (548.0 / 365.0, (0.07, 0.16, 0.3, 0.05, 0.25)),
        (3.0, (0.19, 0.17, 0.3, 0.00, 0.25)),
    ]
    fwds = {t: 100.0 / dfs[t] for t, _ in slices}

    max_err = 0.0
    count = 0
    for row in rows:
        t = row[0]
        if t <= slices[1][0]:
            (t_lo, p_lo), (t_hi, p_hi) = slices[0], slices[1]
        else:
            (t_lo, p_lo), (t_hi, p_hi) = slices[1], slices[2]
        alpha_t = (t - t_lo) / (t_hi - t_lo)
        for k, exp_v in zip(strikes, row[1:], strict=True):
            w_lo = raw_svi(math.log(k / fwds[t_lo]), *p_lo)
            w_hi = raw_svi(math.log(k / fwds[t_hi]), *p_hi)
            w = (1.0 - alpha_t) * w_lo + alpha_t * w_hi
            got = math.sqrt(w / t)
            max_err = max(max_err, abs(got - exp_v))
            count += 1
    assert max_err < 1e-13, f"svi_surface max_err={max_err}"
    return count, max_err


def verify_vol_calendar() -> tuple[int, float]:
    """Verify ``calibration/tests/fixtures/vol_calendar.json`` via QuantLib SABR."""
    rows = json.loads((ROOT / "finstack-quant/calibration/tests/fixtures/vol_calendar.json").read_text())
    strikes = [80.0, 95.0, 103.0, 115.0, 135.0]
    slices = [
        (0.5, (0.25, 1.0, 0.20, -0.20)),
        (1.5, (0.22, 1.0, 0.18, -0.15)),
        (3.0, (0.20, 1.0, 0.16, -0.10)),
    ]
    fwds = {t: 100.0 * math.exp(0.01 * t + 0.09 * t * t) for t, _ in slices}

    max_err = 0.0
    count = 0
    for row in rows:
        t = row[0]
        if t <= 1.5:
            (t_lo, p_lo), (t_hi, p_hi) = slices[0], slices[1]
        else:
            (t_lo, p_lo), (t_hi, p_hi) = slices[1], slices[2]
        alpha_t = (t - t_lo) / (t_hi - t_lo)
        for k, exp_v in zip(strikes, row[1:], strict=True):
            v_lo = ql.sabrVolatility(k, fwds[t_lo], t_lo, *p_lo)
            v_hi = ql.sabrVolatility(k, fwds[t_hi], t_hi, *p_hi)
            w = (1.0 - alpha_t) * (v_lo * v_lo * t_lo) + alpha_t * (v_hi * v_hi * t_hi)
            got = math.sqrt(w / t)
            max_err = max(max_err, abs(got - exp_v))
            count += 1
    assert max_err < 1e-14
    return count, max_err


def main() -> None:
    """Verify all 5 calibration fixtures and print summary results."""
    checks = [
        ("calibration/benches/support/credit_smiles.json", verify_credit_smiles),
        ("calibration/tests/fixtures/flat_calendar.json", verify_flat_calendar),
        ("calibration/tests/fixtures/svi_calendar.json", verify_svi_calendar),
        ("calibration/tests/fixtures/svi_surface.json", verify_svi_surface),
        ("calibration/tests/fixtures/vol_calendar.json", verify_vol_calendar),
    ]
    for name, fn in checks:
        count, err = fn()
        print(f"PASS {name}: {count} values, max_abs_err={err:.3e}")


if __name__ == "__main__":
    main()
