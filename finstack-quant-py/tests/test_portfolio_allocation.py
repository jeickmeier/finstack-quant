from __future__ import annotations

import json
import pickle
import subprocess
import sys

import numpy as np
import pytest

from finstack_quant.portfolio import StrategyAllocationInput, WeightAllocationSpec, allocate_weights


def test_empty_numpy_covariance_matches_empty_rows_without_aborting_python() -> None:
    script = """
import os

if os.name == 'posix':
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))

import numpy as np
from finstack_quant.portfolio import PortfolioError, StrategyAllocationInput, WeightAllocationSpec, allocate_weights

strategies = [StrategyAllocationInput('a', risk_budget=1.0)]
empty_matrix = np.empty((0, 0))
equal = WeightAllocationSpec('equal', 100.0, strategies, covariance=empty_matrix)
assert allocate_weights(equal).allocations[0]['weight'] == 1.0

errors = []
for empty in ([], empty_matrix):
    request = WeightAllocationSpec('risk_budget', 100.0, strategies, covariance=empty)
    try:
        allocate_weights(request)
    except PortfolioError as error:
        errors.append(str(error))
assert len(errors) == 2 and errors[0] == errors[1]
"""
    result = subprocess.run(  # noqa: S603 - fixed interpreter and test script, no shell.
        [sys.executable, "-c", script], capture_output=True, text=True, timeout=20, check=False
    )
    assert result.returncode == 0, result.stderr


@pytest.mark.parametrize("covariance", [[[True]], np.array([[True]])])
def test_covariance_rejects_boolean_values(covariance: object) -> None:
    strategies = [StrategyAllocationInput("a", risk_budget=1.0)]
    with pytest.raises(TypeError, match="covariance"):
        WeightAllocationSpec("risk_budget", 100.0, strategies, covariance=covariance)


def test_allocate_weights_inverse_volatility_from_dict_spec() -> None:
    spec = {
        "scheme": "inverse_volatility",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "low_vol", "returns": [0.01, 0.02, 0.01, 0.02]},
            {"id": "high_vol", "returns": [0.05, -0.05, 0.05, -0.05]},
        ],
        "money_decimal_places": 2,
    }

    wire_result = allocate_weights(spec).to_json()
    with pytest.raises(TypeError, match="spec must be a list, a dict or a DataFrame, not a string"):
        allocate_weights(json.dumps(spec))
    request = WeightAllocationSpec(
        "inverse_volatility",
        1000.0,
        [
            StrategyAllocationInput("low_vol", returns=[0.01, 0.02, 0.01, 0.02]),
            StrategyAllocationInput("high_vol", returns=[0.05, -0.05, 0.05, -0.05]),
        ],
        money_decimal_places=2,
    )
    assert allocate_weights(request).to_json() == wire_result
    result = json.loads(wire_result)

    assert result["scheme"] == "inverse_volatility"
    low, high = result["allocations"]
    assert low["id"] == "low_vol"
    assert low["weight"] > high["weight"]
    assert low["weight"] + high["weight"] == pytest.approx(1.0)


def test_allocation_inputs_pickle_through_canonical_json() -> None:
    strategy = StrategyAllocationInput("credit", fixed_weight=1.0)
    request = WeightAllocationSpec("fixed", 500.0, [strategy], money_decimal_places=2)

    wire = request.to_json()
    rebuilt = pickle.loads(pickle.dumps(WeightAllocationSpec.from_json(wire)))  # noqa: S301
    assert isinstance(rebuilt, WeightAllocationSpec)
    assert rebuilt.to_json() == wire
    assert rebuilt.scheme == "fixed"
    assert rebuilt.total_capital == 500.0
    assert rebuilt.money_decimal_places == 2
    assert rebuilt.covariance is None
    assert rebuilt.strategies[0].id == "credit"
    assert rebuilt.strategies[0].fixed_weight == 1.0
    assert rebuilt.strategies[0].returns == []
    assert rebuilt.strategies[0].risk_budget is None

    restored_strategy = pickle.loads(pickle.dumps(strategy))  # noqa: S301
    assert isinstance(restored_strategy, StrategyAllocationInput)
    assert restored_strategy.to_json() == strategy.to_json()
    assert allocate_weights(rebuilt).to_json() == allocate_weights(request).to_json()
