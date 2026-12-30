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
        (
            ("terms", 0, "knots"),
            {"kind": "fixed", "values": [1.0, 3.0, 2.0]},
            "fixed knots must be strictly increasing",
        ),
        (
            ("terms", 0, "knots"),
            {"kind": "fixed", "values": [1.0, 2.0]},
            "fixed knots need at least three values, found 2",
        ),
        (("terms", 0, "knots", "candidates"), [1.0, 3.0, 2.0], "candidate knots must be strictly increasing"),
        (("terms", 0, "knots", "candidates"), [1.0, 2.0], "candidate knots need at least three values, found 2"),
        (("terms", 0, "knots", "min_count"), 0, "min_count must be at least 1"),
        (("terms", 1, "name"), "base", "more than once"),
        (("search", "values", "lambda_a"), {"scalar": -1.0}, "not negative"),
        (("loss", "burn_in"), 400, "burn_in"),
        (("control", "tolerance"), 0.0, "tolerance"),
        (("control", "min_pivot"), 1.0, "min_pivot"),
        (("control", "max_iterations"), 0, "max_iterations"),
        (("control", "feasibility_tolerance"), 0.0, "feasibility_tolerance"),
        (("constraints", 0, "name"), "", "name is empty"),
        (("constraints", 0, "high", "cohort"), "CCC", "which the spec does not declare"),
        (("constraints", 0, "high", "effects"), [], "does not say how term 'currency' enters"),
        (("constraints", 0, "high"), {"kind": "constant", "value": 0.0}, "both sides are constants"),
        (
            ("constraints", 0, "low"),
            {"kind": "row", "cohort": "AA", "effects": [{"kind": "average", "term": "currency"}]},
            "needs the cohort mode 'joint'",
        ),
        (("constraints", 0, "grid", "column"), "spread", "not the spline's x column"),
        (("constraints", 0, "grid", "points", "step"), 0.0, "step must be finite and positive"),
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

    # A shared spline has one set of knots, so they cannot be chosen cohort
    # by cohort.
    spline = copy.deepcopy(shared)
    spline["terms"][0]["scope"] = "shared"
    with pytest.raises(ValueError, match="support knots are chosen for each cohort and need the scope 'per_cohort'"):
        ModelSpec(spline)

    # A weight per cohort belongs to a term each cohort owns.
    spline["terms"][0]["knots"] = {"kind": "fixed", "values": [1.0, 5.0, 10.0]}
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


def test_a_ladder_is_stated_in_full_and_belongs_to_a_joint_fit() -> None:
    ladder = {
        "kind": "ordered_ladder",
        "name": "rating_order",
        "across": ["AAA", "AA", "A"],
        "within": None,
        "others": [{"kind": "level", "term": "currency", "level": "USD"}],
        "grid": {
            "column": "duration",
            "points": {"kind": "stepped", "over": "union", "step": 0.5},
            "pairing": "same",
        },
        "gap": 0.0,
    }
    joint = example()
    joint["cohort"]["mode"] = "joint"
    joint["constraints"].append(ladder)
    spec = ModelSpec(joint)
    assert json.loads(spec.to_json())["constraints"][1] == ladder
    assert ModelSpec.from_json(spec.to_json()) == spec

    # Cohorts fitted one at a time cannot be held in order.
    apart = copy.deepcopy(joint)
    apart["cohort"]["mode"] = "independent"
    with pytest.raises(ValueError, match="orders 3 cohorts, which needs the cohort mode 'joint'"):
        ModelSpec(apart)

    # `within` takes None for an order across cohorts alone, and is written.
    unstated = copy.deepcopy(joint)
    del unstated["constraints"][1]["within"]
    with pytest.raises(ValueError, match="within"):
        ModelSpec(unstated)
    by_level = copy.deepcopy(joint)
    by_level["constraints"][1].update(within={"term": "currency", "levels": ["USD", "EUR"]}, others=[])
    assert ModelSpec(by_level) != spec


def test_the_constructor_rejects_a_mapping_of_the_wrong_shape() -> None:
    unknown = example()
    unknown["terms"][0]["extra"] = 1
    with pytest.raises(ValueError, match="extra"):
        ModelSpec(unknown)

    missing = example()
    del missing["control"]
    with pytest.raises(ValueError, match="control"):
        ModelSpec(missing)

    no_constraints = example()
    del no_constraints["constraints"]
    with pytest.raises(ValueError, match="constraints"):
        ModelSpec(no_constraints)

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
    assert [finding["code"] for finding in unsupported.value.report["diagnostics"]] == ["contract/version-unsupported"]

    unknown = example()
    unknown["terms"][0]["penalties"][0]["extra"] = 1
    with pytest.raises(ContractValidationError) as structure:
        ModelSpec.from_json(json.dumps(unknown))
    assert [finding["code"] for finding in structure.value.report["diagnostics"]] == ["contract/structure-invalid"]

    invalid = example()
    invalid["terms"][0]["knots"]["candidates"] = [1.0, 1.0, 2.0]
    with pytest.raises(ContractValidationError, match="strictly increasing") as semantic:
        ModelSpec.from_json(json.dumps(invalid))
    assert [finding["code"] for finding in semantic.value.report["diagnostics"]] == ["contract/semantic-invalid"]


def test_the_strict_loader_bounds_its_input() -> None:
    deep = "[" * 200 + "]" * 200
    with pytest.raises(ContractLimitExceededError):
        ModelSpec.from_json(deep)
