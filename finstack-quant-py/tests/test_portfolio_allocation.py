from __future__ import annotations

import array
from collections import UserDict
from collections.abc import Iterable, Iterator, Mapping, Sequence
import itertools
import json
from pathlib import Path
import pickle
import subprocess
import sys
from types import MappingProxyType
from typing import TYPE_CHECKING, Any

import numpy as np
import pandas as pd
import polars as pl
import pyarrow as pa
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
    assert not json.loads(portfolio.schema.validate("credit_allocation_spec.schema.json", json.dumps(spec)))[
        "has_errors"
    ]
    assert not json.loads(portfolio.schema.validate("credit_allocation.schema.json", result.to_json()))["has_errors"]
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

    readonly_spec = MappingProxyType({
        **_credit_book(),
        "limits": MappingProxyType(_credit_book()["limits"]),
    })
    assert portfolio.credit_allocation(readonly_spec).to_json() == portfolio.credit_allocation(_credit_book()).to_json()


def test_credit_policies_compare_the_ticket_with_simple_rules() -> None:
    incumbent = {"B": 3_000_000}
    spec = {"allocation": _credit_book(), "incumbent": incumbent, "realized": {"A": 0.07, "B": -0.4}}
    result = portfolio.credit_policies(MappingProxyType(spec))
    assert not json.loads(portfolio.schema.validate("credit_policies.schema.json", json.dumps(result)))["has_errors"]
    rows = {row["policy"]: row for row in result["policies"]}
    assert list(rows) == ["no_trade", "equal", "incumbent", "recommended"]
    ticket = portfolio.credit_allocation(_credit_book())
    assert (rows["no_trade"]["book"], rows["recommended"]["book"]) == (ticket.before, ticket.after)
    assert rows["equal"]["feasible"]
    assert rows["equal"]["book"]["funded"] == pytest.approx(9_500_000)

    broken = rows["incumbent"]
    assert not broken["feasible"]
    assert [(b["limit"], b["key"]) for b in broken["breaches"]] == [("parent_cap", "P"), ("stress_limit", None)]
    # 560k on A less 1.2m on B, less 3k of costs, plus 1.78m on cash.
    assert broken["realized_return"] == pytest.approx(1_137_000)
    assert rows["no_trade"]["realized_return"] == pytest.approx(2_400_000)
    assert rows["recommended"]["realized_return"] == pytest.approx(1_768_500)

    plain = portfolio.credit_policies(spec={"allocation": _credit_book()})
    assert [row["policy"] for row in plain["policies"]] == ["no_trade", "equal", "recommended"]
    assert all(row["realized_return"] is None for row in plain["policies"])


def test_credit_policies_reject_unknown_facilities_and_text() -> None:
    book = _credit_book()
    with pytest.raises(portfolio.PortfolioError, match="unknown facility 'Z'"):
        portfolio.credit_policies({"allocation": book, "incumbent": {"Z": 1}})
    with pytest.raises(portfolio.PortfolioError, match="negative"):
        portfolio.credit_policies({"allocation": book, "incumbent": {"B": -1}})
    with pytest.raises(ValueError, match="unknown field"):
        portfolio.credit_policies({"allocation": book, "unexpected": 1})
    with pytest.raises(TypeError):
        portfolio.credit_policies(json.dumps({"allocation": book}))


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
    with pytest.raises(TypeError, match="spec must be a WeightAllocationSpec or mapping"):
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
    assert not json.loads(portfolio.schema.validate("weight_allocation_result.schema.json", payload))["has_errors"]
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
    assert json.loads(portfolio.schema.validate("weight_allocation_result.schema.json", json.dumps(omitted)))[
        "has_errors"
    ]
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


class _ReadOnlyMapping(Mapping[str, Any]):
    def __init__(self, data: Mapping[str, Any]) -> None:
        self._data = dict(data)

    def __getitem__(self, key: str) -> Any:
        return self._data[key]

    def __iter__(self) -> Iterator[str]:
        return iter(self._data)

    def __len__(self) -> int:
        return len(self._data)


class _FakeList(list[Any]):
    """List subclass advertising a huge length without allocating elements."""

    def __init__(self, fake_len: int) -> None:
        super().__init__()
        self._fake_len = fake_len
        self.iterated = False

    def __len__(self) -> int:
        return self._fake_len

    def __iter__(self) -> Iterator[Any]:
        self.iterated = True
        return iter(())


def test_allocate_weights_and_credit_allocation_accept_general_mappings_and_reject_invalid_inputs() -> None:
    inverse = _CASES["inverse_subnormal"]["request"]
    expected_inverse = allocate_weights(inverse).to_json()

    nested_proxy = MappingProxyType({
        **inverse,
        "sample": MappingProxyType(inverse["sample"]),
        "strategies": [MappingProxyType(row) for row in inverse["strategies"]],
    })
    assert allocate_weights(nested_proxy).to_json() == expected_inverse
    assert allocate_weights(UserDict(inverse)).to_json() == expected_inverse
    assert allocate_weights(_ReadOnlyMapping(inverse)).to_json() == expected_inverse

    risk = _CASES["risk_initial"]["request"]
    expected_risk = allocate_weights(risk).to_json()
    risk_proxy = MappingProxyType({
        **risk,
        "covariance": MappingProxyType(risk["covariance"]),
        "risk_budget_controls": MappingProxyType(risk["risk_budget_controls"]),
    })
    assert allocate_weights(risk_proxy).to_json() == expected_risk

    credit_spec = _credit_book()
    expected_credit = portfolio.credit_allocation(credit_spec).to_json()
    assert portfolio.credit_allocation(UserDict(credit_spec)).to_json() == expected_credit
    assert portfolio.credit_allocation(_ReadOnlyMapping(credit_spec)).to_json() == expected_credit

    bad_inputs: list[Any] = [123, None, [], (), json.dumps(inverse)]
    for bad in bad_inputs:
        with pytest.raises(TypeError, match="spec must be a WeightAllocationSpec or mapping"):
            allocate_weights(bad)

    cyclic_dict: dict[str, Any] = {}
    cyclic_dict["self"] = cyclic_dict
    with pytest.raises(ValueError, match="maximum depth"):
        allocate_weights(cyclic_dict)

    backing: dict[str, Any] = {}
    cyclic_proxy = MappingProxyType(backing)
    backing["self"] = cyclic_proxy
    with pytest.raises(ValueError, match="maximum depth"):
        allocate_weights(cyclic_proxy)


def test_allocation_pre_deserialization_guards_block_zero_copy_views_and_oversized_sequences() -> None:
    inverse = _CASES["inverse_subnormal"]["request"]
    risk = _CASES["risk_initial"]["request"]

    huge_array = np.broadcast_to(0.01, (32_000_001,))
    huge_series = pd.Series(huge_array, copy=False)
    for returns in (huge_array, huge_series):
        with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
            allocate_weights({**inverse, "strategies": [{"id": "a", "returns": returns}]})
        with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
            StrategyAllocationInput("a", returns=returns)

    split_a = np.broadcast_to(0.01, (20_000_000,))
    split_b = np.broadcast_to(0.01, (12_000_001,))
    with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
        allocate_weights({
            **inverse,
            "strategies": [
                {"id": "a", "returns": split_a},
                {"id": "b", "returns": split_b},
            ],
        })

    matrix_returns = np.broadcast_to(0.01, (10_000, 10_000))
    with pytest.raises(ValueError, match="1-D sequence"):
        allocate_weights({**inverse, "strategies": [{"id": "a", "returns": matrix_returns}]})
    with pytest.raises(ValueError, match="1-D sequence"):
        StrategyAllocationInput("a", returns=matrix_returns)

    fake_dates = _FakeList(32_000_001)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**inverse, "sample": {**inverse["sample"], "dates": fake_dates}})
    assert not fake_dates.iterated

    fake_dates_spec = _FakeList(32_000_001)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        WeightAllocationSpec(
            "inverse_volatility",
            "100",
            [StrategyAllocationInput("a", returns=[0.01, 0.02])],
            capital_decimal_places=2,
            sample={**inverse["sample"], "dates": fake_dates_spec},
        )
    assert not fake_dates_spec.iterated

    huge_dates = np.broadcast_to("2025-01-01", (32_000_001,))
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**inverse, "sample": {**inverse["sample"], "dates": huge_dates}})
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        WeightAllocationSpec(
            "inverse_volatility",
            "100",
            [StrategyAllocationInput("a", returns=[0.01, 0.02])],
            capital_decimal_places=2,
            sample={**inverse["sample"], "dates": huge_dates},
        )

    huge_dates_over = _FakeList(32_000_002)
    with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
        allocate_weights({**inverse, "sample": {**inverse["sample"], "dates": huge_dates_over}})
    assert not huge_dates_over.iterated

    huge_ids = np.broadcast_to("a", (10_000_000,))
    for axis in ("strategy_ids", "column_ids"):
        with pytest.raises(portfolio.PortfolioError, match="workspace"):
            allocate_weights({**risk, "covariance": {**risk["covariance"], axis: huge_ids}})
        with pytest.raises(portfolio.PortfolioError, match="workspace"):
            WeightAllocationSpec(
                "risk_budget",
                "100",
                [StrategyAllocationInput("a", risk_budget="1")],
                capital_decimal_places=2,
                covariance={**risk["covariance"], axis: huge_ids},
                risk_budget_controls=risk["risk_budget_controls"],
            )

    wide_cov_row = [np.broadcast_to(0.0, (4096,))]
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**risk, "covariance": {**risk["covariance"], "values": wide_cov_row}})
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        WeightAllocationSpec(
            "risk_budget",
            "100",
            [StrategyAllocationInput("a", risk_budget="1")],
            capital_decimal_places=2,
            covariance={**risk["covariance"], "values": wide_cov_row},
            risk_budget_controls=risk["risk_budget_controls"],
        )

    fake_strategies = _FakeList(125_001)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({
            "scheme": "equal",
            "total_capital": "100",
            "capital_decimal_places": 2,
            "strategies": fake_strategies,
        })
    assert not fake_strategies.iterated

    fake_strategies_spec = _FakeList(125_001)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        WeightAllocationSpec("equal", "100", fake_strategies_spec, capital_decimal_places=2)
    assert not fake_strategies_spec.iterated

    row_dict = {"id": "s", "returns": [0.01] * 100}
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**inverse, "strategies": [row_dict] * 100_000})

    row_typed = StrategyAllocationInput("s", returns=[0.01] * 100)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        WeightAllocationSpec(
            "inverse_volatility",
            "100",
            [row_typed] * 100_000,
            capital_decimal_places=2,
            sample=inverse["sample"],
        )


class _SpoofedLenList(list[Any]):
    """List subclass with real C slots and a spoofed Python ``__len__``."""

    def __init__(self, fake_len: int, items: Iterable[Any]) -> None:
        super().__init__(items)
        self._fake_len = fake_len

    def __len__(self) -> int:
        return self._fake_len


class _SpoofedLenTuple(tuple[Any, ...]):
    """Tuple subclass with real C slots and a spoofed Python ``__len__``."""

    _fake_len: int

    def __new__(cls, fake_len: int, items: Iterable[Any]) -> _SpoofedLenTuple:
        obj = super().__new__(cls, items)
        obj._fake_len = fake_len
        return obj

    def __len__(self) -> int:
        return self._fake_len


class _LyingList(list[Any]):
    """Empty list subclass advertising ``__len__ == 1`` with an infinite ``__iter__``."""

    def __init__(self, fill: Any) -> None:
        super().__init__()
        self._fill = fill

    def __len__(self) -> int:
        return 1

    def __iter__(self) -> Iterator[Any]:
        return itertools.repeat(self._fill)


class _LyingSeq(Sequence[float]):
    """Custom Sequence advertising ``__len__ == 1`` while yielding 40M floats."""

    def __len__(self) -> int:
        return 1

    def __getitem__(self, index: Any) -> Any:
        return 0.01

    def __iter__(self) -> Iterator[float]:
        return itertools.repeat(0.01, 40_000_000)


class _LyingRealList(list[Any]):
    """Populated list subclass whose Python ``__len__`` under-reports its C length."""

    def __len__(self) -> int:
        return 1


def test_spoofed_len_list_and_tuple_subclasses_raise_clean_value_error() -> None:
    risk = _CASES["risk_initial"]["request"]
    containers: tuple[Any, ...] = (
        _SpoofedLenList(10**12, [MappingProxyType({})]),
        _SpoofedLenList(sys.maxsize, [MappingProxyType({})]),
        _SpoofedLenTuple(10**12, (MappingProxyType({}),)),
    )
    for container in containers:
        with pytest.raises(ValueError, match="missing field"):
            portfolio.credit_allocation({"positions": container})
        with pytest.raises(ValueError, match="unknown field"):
            allocate_weights({
                "scheme": "equal",
                "total_capital": "1000",
                "capital_decimal_places": 2,
                "strategies": [{"id": "a"}],
                "extra": container,
            })
        with pytest.raises(ValueError, match="unknown field"):
            WeightAllocationSpec(
                "equal",
                "1000",
                [StrategyAllocationInput("a")],
                capital_decimal_places=2,
                sample={"extra": container},
            )
        with pytest.raises(ValueError, match="unknown field"):
            WeightAllocationSpec(
                "risk_budget",
                "1000",
                [StrategyAllocationInput("a", risk_budget="1")],
                capital_decimal_places=2,
                covariance={**risk["covariance"], "extra": container},
                risk_budget_controls=risk["risk_budget_controls"],
            )
        with pytest.raises(ValueError, match="unknown field"):
            WeightAllocationSpec(
                "risk_budget",
                "1000",
                [StrategyAllocationInput("a", risk_budget="1")],
                capital_decimal_places=2,
                risk_budget_controls={"extra": container},
            )


def test_strategy_allocation_input_bounds_lying_sequences_and_accepts_host_sequences() -> None:
    # List subclasses are read from C slots rather than Python's overridden __iter__.
    assert StrategyAllocationInput("a", returns=_LyingList(0.01)).returns == []

    # General Sequence subclasses enforce the return history limit on every yielded element.
    with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
        StrategyAllocationInput("a", returns=_LyingSeq())

    # Unsized generators remain rejected with TypeError.
    with pytest.raises(TypeError):
        StrategyAllocationInput("a", returns=(0.01 for _ in range(10)))

    # Standard numeric host sequences remain supported.
    buf = array.array("d", [0.01, 0.02])
    expected_pair = [0.01, 0.02]
    for seq in (
        np.array([0.01, 0.02], dtype=np.float64),
        pd.Series([0.01, 0.02]),
        pl.Series([0.01, 0.02]),
        pa.array([0.01, 0.02]),
        buf,
        memoryview(buf),
    ):
        assert StrategyAllocationInput("a", returns=seq).returns == pytest.approx(expected_pair)
    assert StrategyAllocationInput("a", returns=np.array([0.01, 0.02], dtype=np.float32)).returns == pytest.approx(
        expected_pair, abs=1e-7
    )
    assert StrategyAllocationInput("a", returns=np.array([1, 2], dtype=np.int64)).returns == [1.0, 2.0]
    assert StrategyAllocationInput("a", returns=range(2)).returns == [0.0, 1.0]


def test_polars_series_and_lying_list_subclasses_enforce_pre_deserialization_guards() -> None:
    inverse = _CASES["inverse_subnormal"]["request"]
    risk = _CASES["risk_initial"]["request"]

    polars_object = pl.Series(
        "s",
        [{"id": "a", "returns": np.broadcast_to(0.01, (32_000_001,))}],
        dtype=pl.Object,
    )
    with pytest.raises(portfolio.PortfolioError, match="return history bytes"):
        allocate_weights({**inverse, "strategies": polars_object})

    polars_struct = pl.Series("s", [{"id": "s", "returns": [0.01] * 100}]).extend_constant(
        {"id": "s", "returns": [0.01] * 100}, 99_999
    )
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**inverse, "strategies": polars_struct})

    lying_cov = _LyingRealList([[0.0]] * 3000)
    with pytest.raises(portfolio.PortfolioError, match="workspace bytes"):
        allocate_weights({**risk, "covariance": {**risk["covariance"], "values": lying_cov}})

    # Empty list subclasses with hostile __iter__ terminate immediately via C-slot iteration.
    with pytest.raises(portfolio.PortfolioError):
        allocate_weights({
            "scheme": "equal",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": _LyingList({"id": "a"}),
        })
    with pytest.raises(portfolio.PortfolioError):
        allocate_weights({**risk, "covariance": {**risk["covariance"], "values": _LyingList([0.0])}})
