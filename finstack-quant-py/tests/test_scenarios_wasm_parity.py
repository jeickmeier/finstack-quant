"""Cross-host fixtures for the scenarios members that WASM binds as free functions.

``tests/data/scenarios_wasm_parity.json`` holds the Python outputs for a fixed
set of inputs. This module pins Python to that file and
``finstack-quant-wasm/tests/facade/scenarios_parity.test.mjs`` pins the WASM
free functions (``operationSpec*``, ``curveKind*``, ``rateBindingSpecValidate``,
``scenarioSpec*``, ``horizonResult*``) to the same file, so both hosts are held
to one set of numbers and wire shapes.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.scenarios import (
    CurveKind,
    HierarchyTarget,
    OperationSpec,
    RateBindingSpec,
    ScenarioSpec,
    TenorMatchMode,
    TimeRollMode,
    compute_horizon_return,
    parallel_bp_many,
)

GOLDEN: dict[str, Any] = json.loads((Path(__file__).parent / "data" / "scenarios_wasm_parity.json").read_text())
ENUMS = {"CurveKind": CurveKind, "TenorMatchMode": TenorMatchMode, "TimeRollMode": TimeRollMode}


def exact(message: str) -> str:
    """Regex matching exactly ``message``."""
    return f"^{re.escape(message)}$"


def python_args(name: str, args: list[Any]) -> list[Any]:
    """Host conversion of the shared JSON arguments into the Python call shape."""

    def convert(arg: Any) -> Any:
        if name == "rate_binding":
            return RateBindingSpec.from_json(json.dumps(arg))
        if isinstance(arg, dict) and "path" in arg:
            return HierarchyTarget.from_json(json.dumps(arg))
        if isinstance(arg, list) and arg and isinstance(arg[0], list):
            return [tuple(pair) for pair in arg]
        return arg

    return [convert(arg) for arg in args]


def python_kwargs(kwargs: dict[str, Any]) -> dict[str, Any]:
    """Host conversion of shared keyword arguments: structured-credit specs become their typed classes."""
    from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec

    typed = {
        "default_spec": DefaultModelSpec,
        "prepayment_spec": PrepaymentModelSpec,
        "recovery_spec": RecoveryModelSpec,
    }
    return {name: typed[name].from_json(json.dumps(value)) for name, value in kwargs.items()}


def wire(value: Any) -> Any:
    """Canonical wire object(s) of an operation or a list of operations."""
    if isinstance(value, list):
        return [json.loads(item.to_json()) for item in value]
    return json.loads(value.to_json())


@pytest.mark.parametrize("case", GOLDEN["constructors"], ids=lambda case: case["py"])
def test_operation_constructors_match_the_shared_fixture(case: dict[str, Any]) -> None:
    factory = parallel_bp_many if case["py"] == "parallel_bp_many" else getattr(OperationSpec, case["py"])
    built = factory(*python_args(case["py"], case["args"]), **python_kwargs(case.get("kwargs", {})))
    assert wire(built) == case["expected"]
    if not isinstance(built, list):
        assert built.requires_instruments() is case["requires_instruments"]
        assert built.mutates_instruments() is case["mutates_instruments"]
        assert built.validate() is None


def test_every_operation_constructor_has_a_shared_case() -> None:
    predicates = {"from_json", "to_json", "validate", "requires_instruments", "mutates_instruments"}
    constructors = {name for name in dir(OperationSpec) if not name.startswith("_")} - predicates - {"kind"}
    assert constructors == {case["py"] for case in GOLDEN["constructors"]} - {"parallel_bp_many"}


@pytest.mark.parametrize("case", GOLDEN["invalid_operations"], ids=lambda case: case["operation"]["kind"])
def test_operation_validate_errors_match_the_shared_fixture(case: dict[str, Any]) -> None:
    operation = OperationSpec.from_json(json.dumps(case["operation"]))
    with pytest.raises(ValueError, match=exact(case["error"]["message"])):
        operation.validate()


def test_enum_classmethods_match_the_shared_wire_values() -> None:
    for type_name, variants in GOLDEN["enums"].items():
        for variant, expected in variants.items():
            if type_name == "Compounding":
                binding = RateBindingSpec(
                    "n",
                    "c",
                    "1Y",
                    compounding=Compounding(variant) if variant == "periodic(1)" else getattr(Compounding, variant)(),
                )
                assert json.loads(binding.to_json())["compounding"] == expected
            else:
                assert str(getattr(ENUMS[type_name], variant.upper())) == expected


@pytest.mark.parametrize("case", GOLDEN["invalid_bindings"], ids=lambda case: case["binding"]["tenor"])
def test_rate_binding_validate_errors_match_the_shared_fixture(case: dict[str, Any]) -> None:
    binding = RateBindingSpec.from_json(json.dumps(case["binding"]))
    with pytest.raises(ValueError, match=exact(case["error"]["message"])):
        binding.validate()


def test_scenario_spec_predicates_match_the_shared_fixture() -> None:
    golden = GOLDEN["scenario_spec"]
    for case in golden["cases"]:
        spec = ScenarioSpec.from_json(json.dumps(case["spec"]))
        assert spec.requires_instruments() is case["requires_instruments"]
        assert spec.mutates_instruments() is case["mutates_instruments"]


def test_horizon_explain_and_factor_contribution_match_the_shared_fixture() -> None:
    golden = GOLDEN["horizon"]
    result = compute_horizon_return(
        golden["instrument"],
        MarketContext.from_json(json.dumps(golden["market"])),
        golden["as_of"],
        ScenarioSpec.from_json(json.dumps(golden["scenario"])),
    )
    assert result.explain() == golden["explain"]
    for factor, expected in golden["factor_contribution"].items():
        assert result.factor_contribution(factor) == pytest.approx(expected, abs=1e-12)
    with pytest.raises(ValueError, match=exact(golden["bad_factor_error"]["message"])):
        result.factor_contribution("nope")
