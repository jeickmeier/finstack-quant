import json

import pytest

from finstack_quant.calibration import CalibrationConfig, RateBounds, SolverConfig, ValidationConfig


def test_solver_config_wire_shape() -> None:
    config = SolverConfig.from_json("{}")
    assert json.loads(config.to_json()) == {"tolerance": 1e-12, "max_iterations": 100}
    configured = SolverConfig(tolerance=1e-10, max_iterations=200)
    assert SolverConfig.from_json(configured.to_json()) == configured


@pytest.mark.parametrize("field", ["bracket_expansion", "initial_bracket_size", "bracket_min", "bracket_max"])
def test_solver_config_rejects_unused_bracket_controls(field: str) -> None:
    with pytest.raises(ValueError, match=field):
        SolverConfig.from_json(json.dumps({field: 1.0}))


def test_calibration_config_merges_nested_wire_fields() -> None:
    defaults = json.loads(CalibrationConfig().to_json())
    config = CalibrationConfig(solver={"max_iterations": 64}, use_parallel=False)
    assert config.solver.max_iterations == 64
    assert config.solver.tolerance == defaults["solver"]["tolerance"]
    assert json.loads(config.to_json())["validation"] == defaults["validation"]
    assert not config.use_parallel
    assert not hasattr(config, "tolerance")
    assert not hasattr(config, "max_iterations")


def test_calibration_config_accepts_typed_nested_values() -> None:
    solver = SolverConfig(tolerance=1e-10, max_iterations=200)
    bounds = RateBounds(-0.02, 0.25)
    validation = ValidationConfig()
    typed = CalibrationConfig(solver=solver, rate_bounds=bounds, rate_bounds_policy="explicit", validation=validation)
    wire = CalibrationConfig(
        solver=json.loads(solver.to_json()),
        rate_bounds=json.loads(bounds.to_json()),
        rate_bounds_policy="explicit",
        validation=json.loads(validation.to_json()),
    )
    assert json.loads(typed.to_json()) == json.loads(wire.to_json())
    assert json.loads(typed.to_json())["rate_bounds_policy"] == "explicit"
    assert json.loads(CalibrationConfig(rate_bounds=bounds).to_json())["rate_bounds_policy"] == "auto_currency"


@pytest.mark.parametrize("field", ["tolerance", "max_iterations", "unknown_field"])
def test_calibration_config_rejects_flat_or_unknown_fields(field: str) -> None:
    with pytest.raises(ValueError, match=field):
        CalibrationConfig(**{field: 1})


def test_calibration_config_rejects_unknown_nested_fields() -> None:
    with pytest.raises(ValueError, match="unknown_field"):
        CalibrationConfig(solver={"unknown_field": 1})
    with pytest.raises(ValueError, match="null"):
        CalibrationConfig(solver=None)


@pytest.mark.parametrize("options", [{}, {"enabled": True}, {"enabled": True, "max_entries": 2}])
def test_calibration_config_explanation_overrides(options: dict) -> None:
    config = json.loads(CalibrationConfig(explain=options).to_json())
    if options.get("enabled", False):
        assert config["explain"]["enabled"] is True
        assert config["explain"]["max_entries"] == options.get("max_entries", 0)
    else:
        assert "explain" not in config


@pytest.mark.parametrize("limit", [None, -1, 4294967296])
def test_trace_capacity_is_a_required_portable_integer(limit: int | None) -> None:
    with pytest.raises(ValueError, match=r"max_entries|u32|invalid type|invalid value"):
        CalibrationConfig(explain={"enabled": True, "max_entries": limit})
