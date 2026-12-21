from __future__ import annotations

import json
from pathlib import Path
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
    assert json.loads(portfolio.schema.validate("credit_allocation.schema.json", result.to_json())) == []
    assert (result.action, result.position_id) == ("buy", "B")
    assert result.amount == pytest.approx(1_500_000)
    assert result.incremental_return == pytest.approx(73_500)
    assert result.binding_limits == ["stress_limit"]
    assert result.before["stress_loss"] == pytest.approx(800_000)
    assert result.after["stress_loss"] == pytest.approx(950_000)
    assert result.after["cash"] == pytest.approx(90_500_000)
    # Net yield 7% on funded amounts, 2% on cash, 10 bp cost on the new ticket.
    assert result.before["net_return"] == pytest.approx(2_400_000)
    assert result.after["net_return"] == pytest.approx(2_473_500)

    tickets = result.to_pandas()
    assert list(tickets.columns) == [
        "position_id",
        "selected",
        "action",
        "capacity",
        "amount",
        "incremental_return",
        "binding_limits",
    ]
    assert tickets.iloc[0][["position_id", "action", "binding_limits"]].tolist() == ["B", "buy", "stress_limit"]
    assert bool(tickets.iloc[0]["selected"])
    assert len(tickets) == 1 + len(result.alternatives)
    book = result.to_book_table().to_pandas().set_index("metric")
    assert book.loc["stress_loss"].tolist() == pytest.approx([800_000, 950_000])
    assert book.loc["net_return"].tolist() == pytest.approx([2_400_000, 2_473_500])
    rooms = result.to_position_table().to_pandas().set_index(["book", "id"])["parent_room"]
    assert rooms.loc[("after", "B")] == pytest.approx(result.after["positions"][1]["parent_room"])

    spec["limits"]["stress_limit"] = 2_000_000
    parent_limited = portfolio.credit_allocation(spec)
    assert parent_limited.binding_limits == ["parent_cap"]
    assert parent_limited.amount == pytest.approx(2_000_000)

    spec["positions"][1]["minimum_ticket"] = 2_500_000
    blocked = portfolio.credit_allocation(spec)
    assert (blocked.action, blocked.amount) == ("pass", 0)
    assert "minimum_ticket" in blocked.binding_limits
    assert blocked.before == blocked.after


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
    try:
        request = WeightAllocationSpec(
            'risk_budget',
            '100',
            strategies,
            capital_decimal_places=2,
            covariance={
                'strategy_ids': ['a'], 'column_ids': ['a'], 'values': empty, 'horizon': 'annual', 'source': 'sample',
                'cutoff': '2025-01-03', 'currency': 'USD', 'return_basis': 'simple_total_return',
            },
            risk_budget_controls={'tolerance': 1e-10, 'max_sweeps': 1000},
        )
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
    cov = {
        "strategy_ids": ["a"],
        "column_ids": ["a"],
        "values": values,
        "horizon": "annual",
        "source": "sample",
        "cutoff": "2025-01-03",
        "currency": "USD",
        "return_basis": "simple_total_return",
    }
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
        "sampling": "daily",
        "cutoff": "2025-01-05",
        "fees": "net",
        "flows": "external flows removed",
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
            "column_ids": ["a", "b"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [[1.0, -1.5], [-1.5, 4.0]],
            "horizon": "annual",
            "source": "sample",
        },
        "risk_budget_controls": {"tolerance": 1e-10, "max_sweeps": 1000},
    })
    assert rb.allocations[0]["weight"] == pytest.approx(0.6666666666666666, abs=1e-12)
    assert rb.allocations[1]["weight"] == pytest.approx(0.3333333333333333, abs=1e-12)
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
                "column_ids": ["a", "b"],
                "cutoff": "2025-01-03",
                "currency": "USD",
                "return_basis": "simple_total_return",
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
                "column_ids": ["a", "b"],
                "cutoff": "2025-01-03",
                "currency": "USD",
                "return_basis": "simple_total_return",
                "values": [[1.0, -0.999999], [-0.999999, 1.0]],
                "horizon": "annual",
                "source": "sample",
            },
            "risk_budget_controls": {"tolerance": 1e-12, "max_sweeps": 2},
        })


_CASES = json.loads(
    (Path(__file__).resolve().parents[2] / "finstack-quant/portfolio/tests/fixtures/allocation_cases.json").read_text(
        encoding="utf-8"
    )
)


@pytest.mark.parametrize("name", _CASES)
def test_allocation_wire_and_replay_match_independent_cases(name: str) -> None:
    case = _CASES[name]
    result = allocate_weights(case["request"])
    payload = result.to_json()
    assert json.loads(portfolio.schema.validate("weight_allocation_result.schema.json", payload)) == []
    for actual in (result, portfolio.WeightAllocationResult.from_json(payload)):
        assert json.loads(actual.source.to_json()) == case["request"]
        assert [a["weight"] for a in actual.allocations] == pytest.approx(
            case["weights"], abs=case["weight_tolerance"], rel=0
        )
        assert [a["capital"] for a in actual.allocations] == case["capital"]
        if "volatility" in case:
            assert [a["volatility"] for a in actual.allocations] == case["volatility"]
        if "sweeps" in case:
            assert actual.diagnostics["risk_budget"]["sweeps"] == case["sweeps"]
        if "residuals" in case:
            assert [a["risk_contribution"] for a in actual.allocations] == [0.5, 0.5]
            assert [a["risk_contribution_residual"] for a in actual.allocations] == case["residuals"]
            assert actual.diagnostics["risk_budget"]["max_relative_error"] == case["max_relative_error"]


def test_allocation_restoration_rejects_missing_or_inconsistent_source_and_output() -> None:
    inverse = allocate_weights(_CASES["inverse_subnormal"]["request"]).to_json()
    risk = allocate_weights(_CASES["risk_initial"]["request"]).to_json()
    fixed = json.loads(allocate_weights(_CASES["fixed_ordinary"]["request"]).to_json())
    fixed["allocations"][0]["weight"], fixed["allocations"][1]["weight"] = 0.99, 0.01
    with pytest.raises(portfolio.PortfolioError, match="disagree"):
        portfolio.WeightAllocationResult.from_json(json.dumps(fixed))

    equal_risk = {
        **_CASES["risk_initial"]["request"],
        "strategies": [{"id": "a", "risk_budget": "0.5"}, {"id": "b", "risk_budget": "0.5"}],
        "risk_budget_controls": {"tolerance": 1e-10, "max_sweeps": 10},
    }
    claimed = json.loads(allocate_weights(equal_risk).to_json())
    assert claimed["diagnostics"]["risk_budget"]["max_relative_error"] == 0
    claimed["allocations"][0]["risk_contribution"], claimed["allocations"][1]["risk_contribution"] = 0.95, 0.05
    with pytest.raises(portfolio.PortfolioError, match="disagree"):
        portfolio.WeightAllocationResult.from_json(json.dumps(claimed))

    omitted = json.loads(inverse)
    del omitted["source"]
    assert json.loads(portfolio.schema.validate("weight_allocation_result.schema.json", json.dumps(omitted)))
    with pytest.raises(ValueError, match="source"):
        portfolio.WeightAllocationResult.from_json(json.dumps(omitted))

    for wire, path, value in (
        (inverse, ("source", "strategies", 0, "returns", 1), 1e-323),
        (inverse, ("source", "sample", "dates", 1), "2025-01-01"),
        (inverse, ("diagnostics", "sample", "observation_count"), 3),
        (inverse, ("allocations", 0, "capital"), "1"),
        (inverse, ("allocations", 0, "volatility"), 1e-323),
        (risk, ("source", "covariance", "column_ids"), ["b", "a"]),
        (risk, ("allocations", 0, "is_active"), False),
        (risk, ("allocations", 0, "risk_contribution_residual"), 0),
        (risk, ("diagnostics", "risk_budget", "sweeps"), 1),
        (risk, ("diagnostics", "risk_budget", "max_relative_error"), 0),
    ):
        invalid = json.loads(wire)
        target = invalid
        for key in path[:-1]:
            target = target[key]
        target[path[-1]] = value
        with pytest.raises(portfolio.PortfolioError):
            portfolio.WeightAllocationResult.from_json(json.dumps(invalid))


def test_allocation_exact_budget_and_range_errors() -> None:
    risk = _CASES["risk_initial"]["request"]
    with pytest.raises(RuntimeError, match="did not converge"):
        allocate_weights({**risk, "risk_budget_controls": {"tolerance": 1e-30, "max_sweeps": 10}})
    # Three equal nonintegral amounts at this precision require more than 96 coefficient bits.
    with pytest.raises(RuntimeError):
        allocate_weights({**_CASES["equal_large"]["request"], "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}]})


@pytest.mark.parametrize("field", ["sampling", "fees", "flows", "cutoff"])
def test_inverse_requires_complete_provenance(field: str) -> None:
    request = _CASES["inverse_subnormal"]["request"]
    sample = request["sample"].copy()
    del sample[field]
    with pytest.raises(ValueError, match=field):
        allocate_weights({**request, "sample": sample})
    with pytest.raises(ValueError, match=field):
        WeightAllocationSpec(
            "inverse_volatility",
            "3",
            [
                StrategyAllocationInput("a", returns=[0, 5e-324]),
                StrategyAllocationInput("b", returns=[0, 1e-323]),
            ],
            capital_decimal_places=0,
            sample=sample,
        )


@pytest.mark.parametrize("field", ["column_ids", "return_basis", "currency", "cutoff"])
def test_covariance_requires_complete_provenance(field: str) -> None:
    request = _CASES["risk_initial"]["request"]
    covariance = request["covariance"].copy()
    del covariance[field]
    with pytest.raises(ValueError, match=field):
        allocate_weights({**request, "covariance": covariance})
    with pytest.raises(ValueError, match=field):
        WeightAllocationSpec(
            "risk_budget",
            "100",
            [
                StrategyAllocationInput("a", risk_budget="0.5"),
                StrategyAllocationInput("b", risk_budget="0.5"),
            ],
            capital_decimal_places=2,
            covariance=covariance,
            risk_budget_controls=request["risk_budget_controls"],
        )


def test_allocation_rejects_stale_sample_and_invalid_matrices() -> None:
    inverse = _CASES["inverse_subnormal"]["request"]
    with pytest.raises(portfolio.PortfolioError):
        allocate_weights({**inverse, "sample": {**inverse["sample"], "cutoff": "2025-01-02"}})
    risk = _CASES["risk_initial"]["request"]
    for invalid in ({"column_ids": ["b", "a"]}, {"values": [[1, 0], [0]]}):
        with pytest.raises(portfolio.PortfolioError):
            allocate_weights({**risk, "covariance": {**risk["covariance"], **invalid}})
    wide = {**risk, "covariance": {**risk["covariance"], "values": [[0] * 4096]}}
    with pytest.raises(portfolio.PortfolioError, match="covariance axis"):
        WeightAllocationSpec.from_json(json.dumps(wide))
    # A scalar broadcast advertises an over-budget matrix without allocating its cells.
    with pytest.raises(portfolio.PortfolioError, match="workspace"):
        WeightAllocationSpec(
            "risk_budget",
            "100",
            [
                StrategyAllocationInput("a", risk_budget="0.5"),
                StrategyAllocationInput("b", risk_budget="0.5"),
            ],
            capital_decimal_places=2,
            covariance={
                **risk["covariance"],
                "values": np.broadcast_to(1.0, (4096, 4096)),
            },
            risk_budget_controls=risk["risk_budget_controls"],
        )


def test_malformed_1d_covariance_values_raises_value_error() -> None:
    risk = _CASES["risk_initial"]["request"]
    with pytest.raises(ValueError, match=r"covariance\.values"):
        allocate_weights({**risk, "covariance": {**risk["covariance"], "values": [1.0, 2.0]}})
