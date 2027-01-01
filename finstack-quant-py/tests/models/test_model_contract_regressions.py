"""Model metadata and validation remain intact across the Python boundary."""

import json
import math

import pytest

from finstack_quant.core.market_data import VolCube, VolCubeExpirySlice, VolSurface
from finstack_quant.models.correlation import CopulaSpec
from finstack_quant.models.credit import DynamicRecoverySpec, EndogenousHazardSpec
from finstack_quant.models.factor.risk import evaluate_risk_budget
from finstack_quant.models.volatility import (
    get_cube_expiry_slice_vol,
    get_cube_expiry_slice_vol_clamped,
    get_cube_vol,
    get_surface_vol,
    get_surface_vol_clamped,
    materialize_cube_expiry_slice,
    materialize_cube_tenor_slice,
)


def test_cube_materialization_retains_expiry_tenor_and_displacement() -> None:
    node = {"alpha": 0.03, "beta": 0.5, "rho": -0.2, "nu": 0.4, "shift": 0.03}
    cube = VolCube("SHIFT", [1.0, 2.0], [5.0, 10.0], [node] * 4, [0.01] * 4)
    strikes = [-0.01, 0.0, 0.01]
    grid = materialize_cube_expiry_slice(cube, 1.0, strikes, "shifted_black_lognormal", "vol", "SABR-EXPIRY")
    assert isinstance(grid, VolCubeExpirySlice)
    assert grid.expiry == 1.0
    assert grid.tenors == [5.0, 10.0]
    assert grid.grid_shape == (2, 3)
    assert grid.quote_type == "shifted_black_lognormal"
    assert grid.displacements == [0.03, 0.03]
    # goldens.generators.academic.sabr_smile_reference.sabr_float, 80-digit
    # Decimal, shifted forward 0.04 and shifted strike 0.02 at one year.
    black_quote = 0.2444151316336374
    normal_quote = 0.007043082283015661
    for tenor in grid.tenors:
        assert get_cube_expiry_slice_vol(grid, tenor, -0.01) == pytest.approx(black_quote)
        assert get_cube_vol(cube, 1.0, tenor, -0.01, "shifted_black_lognormal") == pytest.approx(black_quote)
    assert get_cube_expiry_slice_vol_clamped(grid, 20.0, -0.01) == pytest.approx(black_quote)
    with pytest.raises(ValueError, match="out of bounds"):
        get_cube_expiry_slice_vol(grid, 20.0, -0.01)
    restored = VolCubeExpirySlice.from_json(grid.to_json())
    assert restored.expiry == grid.expiry
    assert restored.displacements == grid.displacements
    frame = grid.to_pandas()
    assert frame.columns.tolist() == ["expiry", "tenor", "strike", "vol"]
    assert frame["expiry"].tolist() == [1.0] * 6

    normal = materialize_cube_expiry_slice(cube, 1.0, strikes, "normal", "vol", "SABR-EXPIRY")
    assert normal.quote_type == "normal"
    assert normal.displacements is None
    assert get_cube_expiry_slice_vol(normal, 5.0, -0.01) == pytest.approx(normal_quote)
    assert get_cube_vol(cube, 1.0, 5.0, -0.01, "normal") == pytest.approx(normal_quote)
    surface = materialize_cube_tenor_slice(cube, 5.0, strikes, "shifted_black_lognormal", "vol", "SABR-TENOR")
    assert surface.quote_type == "shifted_black_lognormal"
    assert surface.displacements == [0.03, 0.03]
    assert VolSurface.from_json(surface.to_json()).displacements == [0.03, 0.03]


def test_stored_quotes_only_blend_matching_displacements() -> None:
    params = [{"alpha": 0.2, "beta": 1.0, "rho": 0.0, "nu": 0.0, "shift": s} for s in [0.02, 0.04, 0.04, 0.04]]
    cube = VolCube("SHIFT", [1.0, 3.0], [5.0, 10.0], params, [0.03] * 4)
    strikes = [0.02, 0.03, 0.04]
    surface = materialize_cube_tenor_slice(cube, 5.0, strikes, "shifted_black_lognormal", "vol", "SABR-TENOR")
    grid = materialize_cube_expiry_slice(cube, 1.0, strikes, "shifted_black_lognormal", "vol", "SABR-EXPIRY")
    for surface_lookup in [get_surface_vol, get_surface_vol_clamped]:
        assert surface_lookup(surface, 1.0, 0.03) == pytest.approx(0.2)
        with pytest.raises(ValueError, match="different displacements"):
            surface_lookup(surface, 2.0, 0.03)
    for slice_lookup in [get_cube_expiry_slice_vol, get_cube_expiry_slice_vol_clamped]:
        assert slice_lookup(grid, 10.0, 0.03) == pytest.approx(0.2)
        with pytest.raises(ValueError, match="different displacements"):
            slice_lookup(grid, 7.5, 0.03)


def test_shifted_surface_constructor_keeps_metadata_and_validates_shape() -> None:
    for vols in [[0.2, 0.21], [[0.2, 0.21]]]:
        surface = VolSurface(
            "SHIFT",
            [1.0],
            [-0.01, 0.01],
            vols,
            secondary_axis="strike",
            quote_type="shifted_black_lognormal",
            interpolation_mode="vol",
            displacements=[0.03],
        )
        assert surface.displacements == [0.03]
        assert surface.quote_type == "shifted_black_lognormal"
    with pytest.raises(ValueError, match="displacement"):
        VolSurface(
            "SHIFT",
            [1.0],
            [-0.01, 0.01],
            [0.2, 0.21],
            secondary_axis="strike",
            quote_type="shifted_black_lognormal",
            interpolation_mode="vol",
        )
    with pytest.raises(TypeError, match="missing required keyword-only argument 'interpolation_mode'"):
        VolSurface(  # type: ignore[call-arg]
            "SHIFT",
            [1.0],
            [-0.01, 0.01],
            [0.2, 0.21],
            secondary_axis="strike",
            quote_type="black_lognormal",
        )
    with pytest.raises(TypeError, match="unexpected keyword argument"):
        VolSurface(  # type: ignore[call-arg]
            "SHIFT",
            [1.0],
            [-0.01, 0.01],
            [0.2, 0.21],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            bogus=1,
        )
    with pytest.raises(TypeError, match="quote_type"):
        VolCubeExpirySlice("SHIFT", 1.0, [5.0, 10.0], [0.01], [0.2, 0.2])  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="displacement"):
        VolCubeExpirySlice(
            "SHIFT", 1.0, [5.0, 10.0], [0.01], [0.2, 0.2], quote_type="shifted_black_lognormal", displacements=[0.03]
        )


@pytest.mark.parametrize("recovery", [-0.1, 1.5])
def test_dynamic_recovery_json_cannot_bypass_validation(recovery: float) -> None:
    payload = json.loads(DynamicRecoverySpec.constant(0.4).to_json())
    payload["base_recovery"] = recovery
    with pytest.raises(ValueError, match=r"base_recovery must lie in \[0, 1\]"):
        DynamicRecoverySpec.from_json(json.dumps(payload))


def test_endogenous_hazard_rejects_empty_tabular_snapshot() -> None:
    payload = json.loads(EndogenousHazardSpec.power_law(0.1, 1.5, 2.0).to_json())
    payload["leverage_hazard_map"] = {"tabular": {"leverage_points": [], "hazard_points": []}}
    with pytest.raises(ValueError, match="required only for parametric hazard maps"):
        EndogenousHazardSpec.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match="Input dimensions do not match"):
        EndogenousHazardSpec.from_json('{"leverage_hazard_map":{"tabular":{"leverage_points":[],"hazard_points":[]}}}')


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -math.inf])
def test_risk_budget_rejects_non_finite_risk_inputs(invalid: float) -> None:
    with pytest.raises(ValueError, match="component VaR"):
        evaluate_risk_budget(["A"], [invalid], [1.0], 1.0, 1.2)
    with pytest.raises(ValueError, match="portfolio_var"):
        evaluate_risk_budget(["A"], [1.0], [1.0], invalid, 1.2)
    with pytest.raises(ValueError, match="utilization_threshold"):
        evaluate_risk_budget(["A"], [1.0], [1.0], 1.0, invalid)
    with pytest.raises(ValueError, match="component VaR"):
        evaluate_risk_budget(["A"], [invalid], [1.0], -1.0, 1.2)
    with pytest.raises(ValueError, match="portfolio_var"):
        evaluate_risk_budget(["A"], [-1.0], [1.0], invalid, 1.2)
    with pytest.raises(ValueError, match="utilization_threshold"):
        evaluate_risk_budget(["A"], [-1.0], [1.0], -1.0, invalid)


def test_risk_budget_rejects_negative_targets_even_if_they_sum_to_one() -> None:
    with pytest.raises(ValueError, match="risk budget target"):
        evaluate_risk_budget(["A", "B"], [1.0, 1.0], [-0.5, 1.5], 2.0, 1.2)
    with pytest.raises(ValueError, match="risk budget target"):
        evaluate_risk_budget(["A", "B"], [-1.0, -1.0], [-0.5, 1.5], -2.0, 1.2)
    # Equal shares of the two-unit loss give each position its unit target.
    control = evaluate_risk_budget(["A", "B"], [-1.0, -1.0], [0.5, 0.5], -2.0, 1.2)
    assert control.total_overbudget == 0.0
    assert [row.utilization for row in control.positions] == [1.0, 1.0]


def test_rfl_tail_dependence_is_a_probability_with_exact_endpoints() -> None:
    copula = CopulaSpec.random_factor_loading(0.2).build()
    assert copula.tail_dependence(0.0) == 0.0
    assert copula.tail_dependence(1.0) == 1.0
    assert 0.0 < copula.tail_dependence(0.3) < 1.0
