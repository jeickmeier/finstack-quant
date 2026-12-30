"""QuantLib Hull-White 1F Bermudan swaption Greeks reference.

Run from the repository root with:
``uv run --no-sync python -m goldens.generators.quantlib.bermudan_hw1f_greeks``

The script reads no file, imports nothing from ``finstack_quant``, and writes
nothing. It computes independent ``FdHullWhiteSwaptionEngine`` benchmarks for
the Bermudan HW1F Greek tests in
``finstack-quant/valuations/tests/valuations/production_audit.rs`` and
``swaption/metric_reuse.rs``:

1. ``b8_cached_hw_risk_rebuilds_the_active_grid``:
   ``a = 0.12, sigma = 0.025``, flat 3% continuous ACT/365F discount curve,
   10NC2 co-terminal Bermudan payer swaption (2027-01-17 to 2037-01-17, first
   exercise 2029-01-17, semi-annual 30/360 fixed vs quarterly ACT/360 float).
2. ``m11_hw_greeks_use_the_active_parameters_and_tree_grid``:
   same instrument and parameters (``a = 0.12, sigma = 0.025``).
3. ``bermudan_hw_sigma_vega_uses_absolute_bump``:
   same instrument with ``a = 0.05, sigma = 0.008``.

Methodology:
- ``delta`` (USD per unit parallel continuous rate), ``gamma``, and
  ``hw_sigma_vega`` (USD per 0.01 absolute sigma) come from QuantLib's
  ``FdHullWhiteSwaptionEngine`` on converged finite-difference PDE grids.
"""

from __future__ import annotations

import QuantLib as ql  # type: ignore[import-not-found]  # noqa: N813

QL_AS_OF = ql.Date(1, 1, 2025)
DC_CURVE = ql.Actual365Fixed()
CAL = ql.WeekendsOnly()
NOTIONAL = 10_000_000.0
STRIKE = 0.03


def ql_fd_price(
    r: float, a: float, sigma: float, tgrid: int = 200, xgrid: int = 200, eval_date: ql.Date = QL_AS_OF
) -> float:
    """Price the 10NC2 Bermudan payer swaption with QuantLib's HW1F FD engine."""
    ql.Settings.instance().evaluationDate = eval_date
    ts = ql.YieldTermStructureHandle(ql.FlatForward(eval_date, r, DC_CURVE))
    fixed_sched = ql.Schedule(
        ql.Date(17, 1, 2027),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Forward,
        False,
    )
    float_sched = ql.Schedule(
        ql.Date(17, 1, 2027),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Quarterly),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Forward,
        False,
    )
    ex_sched = ql.Schedule(
        ql.Date(17, 1, 2029),
        ql.Date(17, 1, 2037),
        ql.Period(ql.Semiannual),
        CAL,
        ql.ModifiedFollowing,
        ql.ModifiedFollowing,
        ql.DateGeneration.Backward,
        False,
    )
    ex_dates = [d for d in ex_sched if d < ql.Date(17, 1, 2037)]
    ibor = ql.IborIndex(
        "USD-3M",
        ql.Period("3M"),
        0,
        ql.USDCurrency(),
        CAL,
        ql.ModifiedFollowing,
        False,
        ql.Actual360(),
        ts,
    )
    swap = ql.VanillaSwap(
        ql.VanillaSwap.Payer,
        NOTIONAL,
        fixed_sched,
        STRIKE,
        ql.Thirty360(ql.Thirty360.USA),
        float_sched,
        ibor,
        0.0,
        ql.Actual360(),
    )
    swaption = ql.Swaption(swap, ql.BermudanExercise(ex_dates))
    model = ql.HullWhite(ts, a, sigma)
    swaption.setPricingEngine(ql.FdHullWhiteSwaptionEngine(model, tgrid, xgrid))
    return float(swaption.NPV())


def ql_fd_greeks(a: float, sigma: float, tgrid: int = 200, xgrid: int = 200) -> dict[str, float]:
    """Compute PV, parallel delta, and HW sigma vega via QuantLib FD."""
    h_r = 1e-4
    h_s = 1e-4
    pv = ql_fd_price(0.03, a, sigma, tgrid, xgrid)
    delta = (ql_fd_price(0.03 + h_r, a, sigma, tgrid, xgrid) - ql_fd_price(0.03 - h_r, a, sigma, tgrid, xgrid)) / (
        2.0 * h_r
    )
    vega = (
        0.01
        * (ql_fd_price(0.03, a, sigma + h_s, tgrid, xgrid) - ql_fd_price(0.03, a, sigma - h_s, tgrid, xgrid))
        / (2.0 * h_s)
    )
    return {"pv": pv, "delta": delta, "hw_sigma_vega": vega}


def main() -> None:
    """Print converged QuantLib FD benchmarks for the Bermudan HW1F tests."""
    g1_200 = ql_fd_greeks(0.12, 0.025, 200, 200)
    g1_400 = ql_fd_greeks(0.12, 0.025, 400, 400)
    g2_200 = ql_fd_greeks(0.05, 0.008, 200, 200)
    g2_400 = ql_fd_greeks(0.05, 0.008, 400, 400)
    print(f"QL FD 200x200 (a=0.12, sigma=0.025): {g1_200}")
    print(f"QL FD 400x400 (a=0.12, sigma=0.025): {g1_400}")
    print(f"QL FD 200x200 (a=0.05, sigma=0.008): {g2_200}")
    print(f"QL FD 400x400 (a=0.05, sigma=0.008): {g2_400}")

    # Independent QuantLib FD (400x800, 10bp smooth FD for gamma) for swaption/metric_reuse.rs
    mr_eval = ql.Date(15, 1, 2027)
    dr_smooth = 0.001
    for sigma in (0.01, 0.015):
        p0 = ql_fd_price(0.035, 0.03, sigma, 400, 800, mr_eval)
        pp = ql_fd_price(0.035 + dr_smooth, 0.03, sigma, 400, 800, mr_eval)
        pm = ql_fd_price(0.035 - dr_smooth, 0.03, sigma, 400, 800, mr_eval)
        delta = (pp - pm) / (2.0 * dr_smooth)
        gamma = (pp - 2.0 * p0 + pm) / (dr_smooth * dr_smooth)
        print(
            f"metric_reuse QL FD 400x800 (2027-01-15, a=0.03, sigma={sigma}): "
            f"pv={p0:.6f}, delta={delta:.2f}, dv01={delta * 1e-4:.4f}, gamma={gamma:.6e}"
        )


if __name__ == "__main__":
    main()
