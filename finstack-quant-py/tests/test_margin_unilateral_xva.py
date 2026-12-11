"""Unilateral CVA / DVA / FVA bindings.

Golden values match ``xva::cva::tests::unilateral_legs_match_closed_forms_on_the_host_fixture``
in Rust and ``tests/facade/margin_xva.test.mjs`` in WASM.
"""

from __future__ import annotations

from datetime import date
import math

import pytest

from finstack_quant.core.market_data import DiscountCurve, HazardCurve
from finstack_quant.margin import (
    ExposureDiagnostics,
    ExposureProfile,
    compute_bilateral_xva,
    compute_cva,
    compute_dva,
    compute_fva,
)

DEFAULT_PROB = 1.0 - math.exp(-0.04)


def _profile() -> ExposureProfile:
    return ExposureProfile(
        as_of="2025-01-01",
        currency="USD",
        basis={"kind": "external", "source_id": "host-grid", "policy_id": "unsecured"},
        dates=["2025-01-01", "2026-01-01", "2027-01-01"],
        times=[0.0, 1.0, 2.0],
        mtm_values=[1e6] * 3,
        epe=[1e6] * 3,
        ene=[5e5] * 3,
        diagnostics=ExposureDiagnostics(total_time_points=3),
    )


def _curves() -> tuple[HazardCurve, DiscountCurve]:
    hazard = HazardCurve("CPTY", date(2025, 1, 1), [(30.0, 0.02)], recovery_rate=0.40, day_count="act_365f")
    discount = DiscountCurve(
        "USD-OIS",
        date(2025, 1, 1),
        [(0.0, 1.0), (5.0, 1.0)],
        interp="log_linear",
        extrapolation="extend",
        day_count="act_365f",
    )
    return hazard, discount


def test_unilateral_legs_match_the_rust_closed_forms() -> None:
    hazard, discount = _curves()
    profile = _profile()

    cva = compute_cva(profile, hazard, discount, 0.40)
    assert cva.cva == pytest.approx(0.6 * 1e6 * DEFAULT_PROB, abs=1e-6)
    assert cva.cva == pytest.approx(23_526.336_508_606, abs=1e-6)
    assert cva.total_xva == cva.cva
    assert cva.dva is None
    assert cva.fva is None

    assert compute_dva(profile, hazard, discount, 0.40) == pytest.approx(0.6 * 5e5 * DEFAULT_PROB, abs=1e-6)
    assert compute_fva(profile, discount, 50.0, 25.0) == pytest.approx(7_500.0, abs=1e-6)

    bilateral = compute_bilateral_xva(profile, hazard, hazard, discount, 0.40, 0.40)
    assert bilateral.cva < cva.cva  # first-to-default weighting lowers the bilateral leg


def test_unilateral_legs_reject_invalid_inputs() -> None:
    hazard, discount = _curves()
    profile = _profile()
    with pytest.raises(ValueError, match="recovery_rate"):
        compute_cva(profile, hazard, discount, 1.5)
    with pytest.raises(ValueError, match="own_recovery_rate"):
        compute_dva(profile, hazard, discount, -0.1)
    with pytest.raises(ValueError, match="funding_benefit_bp"):
        compute_fva(profile, discount, 25.0, 50.0)
