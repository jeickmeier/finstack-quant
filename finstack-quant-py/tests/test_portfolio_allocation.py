from __future__ import annotations

import json
import pickle
import subprocess
import sys
from typing import TYPE_CHECKING

import numpy as np
import pytest

from finstack_quant import portfolio
from finstack_quant.portfolio import StrategyAllocationInput, WeightAllocationSpec, allocate_weights

if TYPE_CHECKING:
    from finstack_quant._wire.portfolio import CreditAllocationSpec


def _credit_book() -> CreditAllocationSpec:
    return json.loads(portfolio.schema.get("credit_allocation_spec.schema.json"))["examples"][0]


def test_credit_allocation_reports_the_binding_limit_and_cash_benchmark() -> None:
    spec = _credit_book()
    result = portfolio.credit_allocation(spec)
    assert spec == _credit_book()
    assert json.loads(portfolio.schema.validate("credit_allocation_spec.schema.json", json.dumps(spec))) == []
    assert json.loads(portfolio.schema.validate("credit_allocation.schema.json", json.dumps(result))) == []
    assert (result["action"], result["position_id"]) == ("buy", "B")
    assert result["amount"] == pytest.approx(1_500_000)
    assert result["incremental_return"] == pytest.approx(73_500)
    assert result["binding_limits"] == ["stress_limit"]
    assert result["before"]["stress_loss"] == pytest.approx(800_000)
    assert result["after"]["stress_loss"] == pytest.approx(950_000)
    assert result["after"]["cash"] == pytest.approx(90_500_000)
    # Net yield 7% on funded amounts, 2% on cash, 10 bp cost on the new ticket.
    assert result["before"]["net_return"] == pytest.approx(2_400_000)
    assert result["after"]["net_return"] == pytest.approx(2_473_500)

    spec["limits"]["stress_limit"] = 2_000_000
    parent_limited = portfolio.credit_allocation(spec)
    assert parent_limited["binding_limits"] == ["parent_cap"]
    assert parent_limited["amount"] == pytest.approx(2_000_000)

    spec["positions"][1]["minimum_ticket"] = 2_500_000
    blocked = portfolio.credit_allocation(spec)
    assert (blocked["action"], blocked["amount"]) == ("pass", 0)
    assert "minimum_ticket" in blocked["binding_limits"]
    assert blocked["before"] == blocked["after"]


def test_credit_allocation_rejects_stale_facilities_and_invalid_records() -> None:
    spec = _credit_book()
    spec["positions"][1]["as_of"] = "2026-12-13"
    with pytest.raises(portfolio.PortfolioError, match="as_of"):
        portfolio.credit_allocation(spec)
    with pytest.raises(ValueError, match="unknown field"):
        portfolio.credit_allocation({**_credit_book(), "unexpected": 1})
    with pytest.raises(TypeError):
        portfolio.credit_allocation(json.dumps(spec))


def test_empty_numpy_covariance_matches_empty_rows_without_aborting_python() -> None:
    script = """
import os

if os.name == 'posix':
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))

import numpy as np
from finstack_quant.portfolio import PortfolioError, StrategyAllocationInput, WeightAllocationSpec, allocate_weights

strategies = [StrategyAllocationInput('a', risk_budget='1')]
empty_matrix = np.empty((0, 0))
equal = WeightAllocationSpec('equal', '100', [StrategyAllocationInput('a')], capital_decimal_places=2)
assert allocate_weights(equal).allocations[0]['weight'] == 1.0

errors = []
for empty in ([], empty_matrix):
    request = WeightAllocationSpec(
        'risk_budget',
        '100',
        strategies,
        capital_decimal_places=2,
        covariance={'strategy_ids': ['a'], 'values': empty, 'horizon': 'annual', 'source': 'sample'},
        risk_budget_controls={'tolerance': 1e-10, 'max_sweeps': 1000},
    )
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


@pytest.mark.parametrize("values", [[[True]], np.array([[True]])])
def test_covariance_rejects_boolean_values(values: object) -> None:
    strategies = [StrategyAllocationInput("a", risk_budget="1")]
    cov = {"strategy_ids": ["a"], "values": values, "horizon": "annual", "source": "sample"}
    with pytest.raises(TypeError, match="covariance"):
        WeightAllocationSpec(
            "risk_budget",
            "100",
            strategies,
            capital_decimal_places=2,
            covariance=cov,
            risk_budget_controls={"tolerance": 1e-10, "max_sweeps": 1000},
        )


def test_allocate_weights_inverse_volatility_from_dict_spec() -> None:
    sample = {
        "dates": ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05"],
        "return_basis": "daily_simple_total_return",
        "currency": "USD",
    }
    spec = {
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "low_vol", "returns": [0.01, 0.02, 0.01, 0.02]},
            {"id": "high_vol", "returns": [0.05, -0.05, 0.05, -0.05]},
        ],
        "sample": sample,
    }

    wire_result = allocate_weights(spec).to_json()
    with pytest.raises(TypeError, match="spec must be a list, a dict or a DataFrame, not a string"):
        allocate_weights(json.dumps(spec))
    request = WeightAllocationSpec(
        "inverse_volatility",
        "1000",
        [
            StrategyAllocationInput("low_vol", returns=[0.01, 0.02, 0.01, 0.02]),
            StrategyAllocationInput("high_vol", returns=[0.05, -0.05, 0.05, -0.05]),
        ],
        capital_decimal_places=2,
        sample=sample,
    )
    assert allocate_weights(request).to_json() == wire_result
    result = json.loads(wire_result)

    assert result["scheme"] == "inverse_volatility"
    low, high = result["allocations"]
    assert low["id"] == "low_vol"
    # Alternating deviations 0.005 and 0.05 imply a 10:1 allocation.
    assert high["id"] == "high_vol"
    assert low["weight"] == pytest.approx(0.9090909090909091, abs=1e-14)
    assert high["weight"] == pytest.approx(0.09090909090909091, abs=1e-14)


def test_allocation_inputs_pickle_through_canonical_json() -> None:
    from decimal import Decimal

    strategy = StrategyAllocationInput("credit", fixed_weight="1")
    request = WeightAllocationSpec("fixed", "500", [strategy], capital_decimal_places=2)

    wire = request.to_json()
    rebuilt = pickle.loads(pickle.dumps(WeightAllocationSpec.from_json(wire)))  # noqa: S301
    assert isinstance(rebuilt, WeightAllocationSpec)
    assert rebuilt.to_json() == wire
    assert rebuilt.scheme == "fixed"
    assert rebuilt.total_capital == Decimal("500")
    assert rebuilt.capital_decimal_places == 2
    assert rebuilt.sample is None
    assert rebuilt.covariance is None
    assert rebuilt.risk_budget_controls is None
    assert rebuilt.strategies[0].id == "credit"
    assert rebuilt.strategies[0].fixed_weight == Decimal("1")
    assert rebuilt.strategies[0].returns == []
    assert rebuilt.strategies[0].risk_budget is None

    restored_strategy = pickle.loads(pickle.dumps(strategy))  # noqa: S301
    assert isinstance(restored_strategy, StrategyAllocationInput)
    assert restored_strategy.to_json() == strategy.to_json()
    assert allocate_weights(rebuilt).to_json() == allocate_weights(request).to_json()


def test_allocation_exact_fixed_ccd_risk_budget_and_apportionment() -> None:
    # Exact 7e28 apportionment across three equal sleeves.
    huge = allocate_weights({
        "scheme": "equal",
        "total_capital": "70000000000000000000000000000",
        "capital_decimal_places": 0,
        "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}],
    })
    assert [row["capital"] for row in huge.allocations] == [
        "23333333333333333333333333334",
        "23333333333333333333333333333",
        "23333333333333333333333333333",
    ]

    # Non-exact fixed weights rejected cleanly.
    with pytest.raises(portfolio.PortfolioError, match="sum exactly to 1"):
        allocate_weights({
            "scheme": "fixed",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "fixed_weight": "0.5000000004"},
                {"id": "b", "fixed_weight": "0.5"},
            ],
        })

    # CCD 2-asset ERC [[1, -1.5], [-1.5, 4]] -> [2/3, 1/3].
    rb = allocate_weights({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.5"},
            {"id": "b", "risk_budget": "0.5"},
        ],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "values": [[1.0, -1.5], [-1.5, 4.0]],
            "horizon": "annual",
            "source": "sample",
        },
        "risk_budget_controls": {"tolerance": 1e-10, "max_sweeps": 1000},
    })
    assert rb.allocations[0]["weight"] == pytest.approx(2.0 / 3.0, abs=1e-12)
    assert rb.allocations[1]["weight"] == pytest.approx(1.0 / 3.0, abs=1e-12)
    assert rb.diagnostics["risk_budget"]["sweeps"] == 0

    # Singular active covariance fails validation; tight sweep cap raises RuntimeError.
    with pytest.raises(portfolio.PortfolioError, match="strictly positive definite"):
        allocate_weights({
            "scheme": "risk_budget",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "risk_budget": "0.5"},
                {"id": "b", "risk_budget": "0.5"},
            ],
            "covariance": {
                "strategy_ids": ["a", "b"],
                "values": [[1.0, 1.0], [1.0, 1.0]],
                "horizon": "annual",
                "source": "sample",
            },
            "risk_budget_controls": {"tolerance": 1e-10, "max_sweeps": 1000},
        })

    with pytest.raises(RuntimeError, match="did not converge"):
        allocate_weights({
            "scheme": "risk_budget",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "risk_budget": "0.1"},
                {"id": "b", "risk_budget": "0.9"},
            ],
            "covariance": {
                "strategy_ids": ["a", "b"],
                "values": [[1.0, -0.999999], [-0.999999, 1.0]],
                "horizon": "annual",
                "source": "sample",
            },
            "risk_budget_controls": {"tolerance": 1e-12, "max_sweeps": 2},
        })
