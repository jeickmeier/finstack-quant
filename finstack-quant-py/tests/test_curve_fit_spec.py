"""``finstack_quant.curve_fit``: the model specification through the Python binding."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import pickle
from typing import Any

import pytest

from finstack_quant.curve_fit import ModelSpec
from finstack_quant.portfolio import ContractLimitExceededError, ContractValidationError

EXAMPLE_PATH = Path(__file__).resolve().parents[2] / "finstack-quant/curve_fit/tests/data/model_spec.json"
EXAMPLE: dict[str, Any] = json.loads(EXAMPLE_PATH.read_text())


def example() -> dict[str, Any]:
    """Return a fresh copy of the documented example spec."""
    return copy.deepcopy(EXAMPLE)


def test_the_documented_example_builds_and_round_trips() -> None:
    spec = ModelSpec(example())
    text = spec.to_json()
    assert json.loads(text) == EXAMPLE
    again = ModelSpec.from_json(text)
    assert again == spec
    assert again.to_json() == text
    assert ModelSpec(spec) == spec
    assert pickle.loads(pickle.dumps(spec)) == spec  # noqa: S301 - trusted in-process round trip
    assert repr(spec).startswith("ModelSpec(")


def test_equal_specs_give_equal_text_whatever_the_key_order() -> None:
    reordered = example()
    values = reordered["search"]["values"]
    reordered["search"]["values"] = {key: values[key] for key in reversed(list(values))}
    assert ModelSpec(reordered).to_json() == ModelSpec(example()).to_json()


def test_specs_that_differ_are_not_equal() -> None:
    other = example()
    other["control"]["max_iterations"] = 99
    assert ModelSpec(other) != ModelSpec(example())
    assert ModelSpec(example()) != "not a spec"


@pytest.mark.parametrize(
    ("path", "value", "fragment"),
    [
        (("terms", 0, "knots", "values"), [1.0, 3.0, 2.0], "strictly increasing"),
        (("terms", 0, "knots", "values"), [1.0, 2.0], "at least three"),
        (("terms", 1, "name"), "base", "more than once"),
        (("search", "values", "lambda_a"), {"scalar": -1.0}, "not negative"),
        (("loss", "burn_in"), 400, "burn_in"),
        (("control", "tolerance"), 0.0, "tolerance"),
        (("control", "min_pivot"), 1.0, "min_pivot"),
        (("control", "max_iterations"), 0, "max_iterations"),
    ],
)
def test_the_constructor_rejects_a_spec_that_breaks_a_rule(path: tuple[Any, ...], value: Any, fragment: str) -> None:
    spec = example()
    target = spec
    for key in path[:-1]:
        target = target[key]
    target[path[-1]] = value
    with pytest.raises(ValueError, match=fragment):
        ModelSpec(spec)


def test_a_shared_term_belongs_to_a_joint_fit_and_takes_one_weight() -> None:
    shared = example()
    shared["terms"][1]["scope"] = "shared"
    with pytest.raises(ValueError, match="scope 'shared' needs the cohort mode 'joint'"):
        ModelSpec(shared)

    # The same spec under the joint mode is accepted and keeps its scopes.
    shared["cohort"]["mode"] = "joint"
    spec = ModelSpec(shared)
    assert json.loads(spec.to_json()) == shared
    assert spec != ModelSpec(example())

    # A weight per cohort belongs to a term each cohort owns.
    spline = copy.deepcopy(shared)
    spline["terms"][0]["scope"] = "shared"
    with pytest.raises(ValueError, match="'lambda_s' weights a penalty of the shared term 'base'"):
        ModelSpec(spline)
    spline["search"]["values"]["lambda_s"] = {"scalar": 5.0}
    assert ModelSpec(spline) != spec

    # A scope is one of two words, and every term states one.
    unknown = example()
    unknown["terms"][0]["scope"] = "global"
    with pytest.raises(ValueError, match="global"):
        ModelSpec(unknown)
    missing = example()
    del missing["terms"][1]["scope"]
    with pytest.raises(ValueError, match="scope"):
        ModelSpec(missing)


def test_the_constructor_rejects_a_mapping_of_the_wrong_shape() -> None:
    unknown = example()
    unknown["terms"][0]["extra"] = 1
    with pytest.raises(ValueError, match="extra"):
        ModelSpec(unknown)

    missing = example()
    del missing["control"]
    with pytest.raises(ValueError, match="control"):
        ModelSpec(missing)

    not_finite = example()
    not_finite["search"]["values"]["lambda_a"] = {"scalar": float("nan")}
    with pytest.raises(ValueError, match="non-finite"):
        ModelSpec(not_finite)

    with pytest.raises(ValueError, match="model spec"):
        ModelSpec(json.dumps(example()))


def test_the_strict_loader_reports_contract_findings() -> None:
    with pytest.raises(ContractValidationError):
        ModelSpec.from_json("{")

    newer = example()
    newer["schema"] = "finstack_quant.curve_fit_spec/2"
    with pytest.raises(ContractValidationError) as unsupported:
        ModelSpec.from_json(json.dumps(newer))
    assert [finding["code"] for finding in unsupported.value.report] == ["contract/version-unsupported"]

    unknown = example()
    unknown["terms"][0]["penalties"][0]["extra"] = 1
    with pytest.raises(ContractValidationError) as structure:
        ModelSpec.from_json(json.dumps(unknown))
    assert [finding["code"] for finding in structure.value.report] == ["contract/structure-invalid"]

    invalid = example()
    invalid["terms"][0]["knots"]["values"] = [1.0, 1.0, 2.0]
    with pytest.raises(ContractValidationError, match="strictly increasing") as semantic:
        ModelSpec.from_json(json.dumps(invalid))
    assert [finding["code"] for finding in semantic.value.report] == ["contract/semantic-invalid"]


def test_the_strict_loader_bounds_its_input() -> None:
    deep = "[" * 200 + "]" * 200
    with pytest.raises(ContractLimitExceededError):
        ModelSpec.from_json(deep)
