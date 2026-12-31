"""Tests for the ``VolCube`` normal (Bachelier) vol API bindings."""

from __future__ import annotations

import math

import pytest

from finstack_quant.core.market_data import VolCube, VolCubeExpirySlice, VolSurface
from finstack_quant.models.volatility import (
    get_cube_expiry_slice_vol,
    get_cube_vol,
    get_cube_vol_clamped,
    get_surface_vol_clamped,
    materialize_cube_expiry_slice,
    materialize_cube_tenor_slice,
)

FORWARD = 0.03


def _example_cube() -> VolCube:
    """Positive-rates 2x2 SABR cube with a flat forward of 3%."""
    expiries = [1.0, 5.0]
    tenors = [2.0, 10.0]
    params = [{"alpha": 0.2, "beta": 1.0, "rho": -0.2, "nu": 0.4}] * 4
    forwards = [FORWARD] * 4
    return VolCube("SWPT-CUBE", expiries, tenors, params, forwards)


def test_normal_and_lognormal_sabr_atm_quotes() -> None:
    cube = _example_cube()
    vol_ln = get_cube_vol(cube, 1.0, 2.0, FORWARD, "black_lognormal")
    vol_n = get_cube_vol(cube, 1.0, 2.0, FORWARD, "normal")
    # QuantLib 1.43 sabrVolatility with normal and shifted-lognormal quotes.
    assert vol_ln == pytest.approx(0.20170666666666667, abs=1e-12)
    assert vol_n == pytest.approx(0.0060412, abs=1e-12)


def test_unshifted_cube_rejects_displaced_output() -> None:
    cube = _example_cube()
    shifted = "shifted_black_lognormal"
    with pytest.raises(ValueError, match="shifted"):
        get_cube_vol(cube, 1.0, 2.0, FORWARD, shifted)
    with pytest.raises(ValueError, match=r"shifted"):
        get_cube_vol_clamped(cube, 1.0, 2.0, FORWARD, shifted)
    with pytest.raises(ValueError, match="shifted"):
        materialize_cube_tenor_slice(cube, 2.0, [FORWARD], shifted, "vol", "SABR-TENOR")
    with pytest.raises(ValueError, match="shifted"):
        materialize_cube_expiry_slice(cube, 1.0, [FORWARD], shifted, "vol", "SABR-EXPIRY")


def test_displaced_black_cube_requires_an_explicit_shifted_family() -> None:
    # Beta one with zero vol-of-vol reduces to constant Black on the displaced rates.
    node = {"alpha": 0.2, "beta": 1.0, "rho": 0.0, "nu": 0.0, "shift": 0.02}
    cube = VolCube("SHIFT", [1.0], [5.0], [node], [-0.01])
    assert get_cube_vol(cube, 1.0, 5.0, -0.01, "shifted_black_lognormal") == pytest.approx(0.2, abs=1e-14)
    with pytest.raises(ValueError, match="displacement"):
        get_cube_vol(cube, 1.0, 5.0, -0.01, "black_lognormal")
    with pytest.raises(ValueError, match="displacement"):
        materialize_cube_expiry_slice(cube, 1.0, [-0.01], "black_lognormal", "vol", "BLACK")


def test_vol_normal_raises_outside_grid() -> None:
    cube = _example_cube()
    with pytest.raises(ValueError, match="volatility coordinate 20 is out of bounds"):
        get_cube_vol(cube, 20.0, 2.0, FORWARD, "normal")


def test_vol_normal_clamped_finite_and_positive() -> None:
    cube = _example_cube()
    # Inside the grid.
    v = get_cube_vol_clamped(cube, 1.0, 2.0, FORWARD, "normal")
    assert math.isfinite(v)
    assert v == pytest.approx(0.0060412, abs=1e-12)
    # Clamped extrapolation beyond the grid edges never raises.
    v_extrap = get_cube_vol_clamped(cube, 20.0, 50.0, FORWARD, "normal")
    assert math.isfinite(v_extrap)
    assert v_extrap == pytest.approx(0.006206, abs=1e-12)


def test_materialize_normal_slices_preserve_their_axes() -> None:
    cube = _example_cube()
    strikes = [0.02, FORWARD, 0.04]

    tenor_slice = materialize_cube_tenor_slice(cube, 2.0, strikes, "normal", "vol", "SABR-TENOR")
    assert isinstance(tenor_slice, VolSurface)
    assert tenor_slice.quote_type == "normal"

    expiry_slice = materialize_cube_expiry_slice(cube, 1.0, strikes, "normal", "vol", "SABR-EXPIRY")
    assert isinstance(expiry_slice, VolCubeExpirySlice)
    assert expiry_slice.quote_type == "normal"
    assert expiry_slice.expiry == 1.0
    assert expiry_slice.tenors == [2.0, 10.0]
    assert get_cube_expiry_slice_vol(expiry_slice, 2.0, FORWARD) == pytest.approx(0.0060412, abs=1e-12)

    # ATM node of the materialized slice matches the point query.
    assert get_surface_vol_clamped(tenor_slice, 1.0, FORWARD) == pytest.approx(0.0060412, abs=1e-12)


def test_interpolation_mode_is_exposed_and_changes_expiry_interpolation() -> None:
    expiries = [1.0, 5.0]
    tenors = [2.0, 10.0]
    params = [
        {"alpha": 0.15, "beta": 1.0, "rho": -0.2, "nu": 0.4},
        {"alpha": 0.15, "beta": 1.0, "rho": -0.2, "nu": 0.4},
        {"alpha": 0.35, "beta": 1.0, "rho": -0.2, "nu": 0.4},
        {"alpha": 0.35, "beta": 1.0, "rho": -0.2, "nu": 0.4},
    ]
    forwards = [FORWARD] * 4
    vol_cube = VolCube("VOL", expiries, tenors, params, forwards, "vol")
    variance_cube = VolCube("VAR", expiries, tenors, params, forwards, "total_variance")

    assert vol_cube.interpolation_mode == "vol"
    assert variance_cube.interpolation_mode == "total_variance"
    # QuantLib at midpoint alpha for vol mode, midpoint 1Y/5Y total variance otherwise.
    assert get_cube_vol(vol_cube, 3.0, 2.0, FORWARD, "black_lognormal") == pytest.approx(0.25565, abs=1e-12)
    assert get_cube_vol(variance_cube, 3.0, 2.0, FORWARD, "black_lognormal") == pytest.approx(
        0.334113639921332, abs=1e-12
    )


def test_materialized_expiry_slice_uses_direct_vol_tenor_interpolation() -> None:
    params = [{"alpha": 0.15, "beta": 1.0, "rho": -0.2, "nu": 0.4}] * 2
    cube = VolCube(
        "VAR",
        [1.0],
        [1.0, 4.0],
        params,
        [0.02, 0.05],
        "total_variance",
    )
    expiry_slice = materialize_cube_expiry_slice(cube, 1.0, [FORWARD], "black_lognormal", "vol", "SABR-EXPIRY")
    low = get_cube_vol(cube, 1.0, 1.0, FORWARD, "black_lognormal")
    high = get_cube_vol(cube, 1.0, 4.0, FORWARD, "black_lognormal")

    assert low == pytest.approx(0.1619247407777998, abs=1e-12)
    assert high == pytest.approx(0.19771947158215947, abs=1e-12)
    assert get_cube_expiry_slice_vol(expiry_slice, 1.0, FORWARD) == pytest.approx(0.1619247407777998, abs=1e-12)
    assert get_cube_expiry_slice_vol(expiry_slice, 4.0, FORWARD) == pytest.approx(0.19771947158215947, abs=1e-12)
    assert get_cube_expiry_slice_vol(expiry_slice, 2.5, FORWARD) == pytest.approx(0.17982210617997963, abs=1e-12)


def test_non_finite_sabr_shift_is_rejected() -> None:
    params = [{"alpha": 0.2, "beta": 1.0, "rho": -0.2, "nu": 0.4, "shift": math.inf}]
    with pytest.raises(ValueError, match=r"params_row_major\[0\]: non-finite float"):
        VolCube("BAD-SHIFT", [1.0], [2.0], params, [FORWARD])


def test_normal_sabr_rejects_nonpositive_shifted_levels_for_positive_beta() -> None:
    cev = [{"alpha": 0.01, "beta": 0.5, "rho": -0.2, "nu": 0.4}]
    cube = VolCube("CEV", [1.0], [2.0], cev, [-0.01])
    with pytest.raises(ValueError, match=r"(?i)sabr"):
        get_cube_vol(cube, 1.0, 2.0, -0.01, "normal")
    with pytest.raises(ValueError, match=r"(?i)sabr"):
        get_cube_vol_clamped(cube, 1.0, 2.0, -0.01, "normal")

    normal = [{"alpha": 0.01, "beta": 0.0, "rho": -0.2, "nu": 0.4}]
    normal_cube = VolCube("NORMAL", [1.0], [2.0], normal, [-0.01])
    assert math.isfinite(get_cube_vol(normal_cube, 1.0, 2.0, -0.02, "normal"))


def test_mixed_beta_endpoints_and_interpolation() -> None:
    params = [{"alpha": a, "beta": b, "rho": 0.0, "nu": 0.0} for a, b in [(0.04, 0.5), (0.2, 1.0)]]
    cube = VolCube("MIXED", [1.0], [5.0, 10.0], params, [0.04, 0.04])
    for tenor, expected in [(5.0, 0.20008333333333), (10.0, 0.2)]:
        assert get_cube_vol(cube, 1.0, tenor, 0.04, "black_lognormal") == pytest.approx(expected, abs=1e-12)
    for tenor in [7.5, 7.50000001]:
        with pytest.raises(ValueError, match="different beta"):
            get_cube_vol(cube, 1.0, tenor, 0.04, "black_lognormal")
        with pytest.raises(ValueError, match=r"different beta"):
            get_cube_vol_clamped(cube, 1.0, tenor, 0.04, "black_lognormal")
