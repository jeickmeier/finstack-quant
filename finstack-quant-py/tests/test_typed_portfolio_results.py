"""Typed result-return contract for the portfolio attribution/performance surface.

Every computation entry point returns a typed ``Py*`` wrapper; the exact JSON
wire string is available from ``result.to_json()``. Each wrapper carries typed getters, ``to_json``, a static
``from_json``, and ``to_dataframe``.
"""

from __future__ import annotations

from datetime import date
import json
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
import finstack_quant.portfolio as pf

AS_OF = "2025-01-15"


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------


def _brinson_config(start: str = "2025-01-01", end: str = "2025-04-01") -> dict[str, Any]:
    return {
        "start": start,
        "end": end,
        "currency": "USD",
        "basis": {
            "portfolio_series_id": "PORT",
            "benchmark_series_id": "BENCH",
            "return_policy": "total_return",
            "valuation": "dirty settlement",
            "fx": "native USD",
            "fees": "net of fees",
        },
    }


def _brinson_sectors() -> list[dict[str, Any]]:
    return [
        {
            "sector": "TECH",
            "portfolio_weight": "0.60",
            "benchmark_weight": "0.40",
            "portfolio_return": 0.08,
            "benchmark_return": 0.06,
        },
        {
            "sector": "ENERGY",
            "portfolio_weight": "0.40",
            "benchmark_weight": "0.60",
            "portfolio_return": 0.01,
            "benchmark_return": 0.03,
        },
    ]


def _campisi_period(start: str = "2025-01-01", end: str = "2025-03-15") -> pf.FiAttributionResult:
    basis = pf.ReportingBasis("portfolio", "benchmark", "reinvested", "dirty settlement", "native USD", "net of fees")
    config = pf.FiAttributionConfig(start, end, "USD", basis, ["CORP", "GOVT"])
    mark = Money(80, "USD")
    coupon = Money(5, "USD")
    portfolio = [
        pf.FiPositionSnapshot("P-CORP", "CORP", "0.5", 0.02, mark, coupon),
        pf.FiPositionSnapshot("P-GOVT", "GOVT", "0.5", 0.01, mark, coupon),
    ]
    benchmark = [
        pf.FiPositionSnapshot("B-CORP", "CORP", "0.4", 0.015, mark, coupon),
        pf.FiPositionSnapshot("B-GOVT", "GOVT", "0.6", 0.012, mark, coupon),
    ]
    return pf.campisi_attribution(portfolio, benchmark, config)


def _reference_table() -> pf.DurationCellTable:
    reference = [
        {"duration": 0.5, "total_return": 0.01},
        {"duration": 1.5, "total_return": 0.02},
        {"duration": 2.5, "total_return": 0.03},
    ]
    return pf.cell_returns_from_reference(reference, "UST", {"width": 1.0})


_GRID_PORTFOLIO = [
    {"cell": "0-3", "sector": "GOVT", "weight": "0.5", "total_return": 0.02},
    {"cell": "3-7", "sector": "CORP", "weight": "0.5", "total_return": 0.03},
]
_GRID_BENCHMARK = [
    {"cell": "0-3", "sector": "GOVT", "weight": "0.6", "total_return": 0.01},
    {"cell": "3-7", "sector": "CORP", "weight": "0.4", "total_return": 0.02},
]

_FACTOR_BRINSON_INPUT = {
    "asset_ids": ["A"],
    "asset_returns": [0.02],
    "exposures": [1.0],
    "factor_names": ["Market"],
    "portfolio_weights": ["1.0"],
    "benchmark_weights": ["1.0"],
}


def _portfolio_json() -> str:
    return json.dumps({
        "id": "TYPED-RESULTS",
        "as_of": AS_OF,
        "base_currency": "USD",
        "entities": {"FUND": {"id": "FUND"}},
        "positions": [
            {
                "position_id": "USD-POS",
                "entity_id": "FUND",
                "instrument_id": "USD-DEP",
                "instrument_spec": {
                    "type": "deposit",
                    "spec": {
                        "id": "USD-DEP",
                        "notional": {"amount": "1000000", "currency": "USD"},
                        "start_date": AS_OF,
                        "maturity": "2025-07-15",
                        "day_count": "act_360",
                        "business_day_convention": "modified_following",
                        "fixed_rate": "0.04",
                        "discount_curve_id": "USD-OIS",
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    })


def _market(as_of: str = AS_OF, bump: float = 0.0) -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(as_of),
            [(0.0, 1.0), (0.5, 0.98 - bump), (1.0, 0.95 - bump)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return market


def _scenario_batch_json() -> str:
    from finstack_quant.scenarios import ScenarioSpec

    scenarios = []
    for scenario_id, bp in (("up_10bp", 10.0), ("down_15bp", -15.0)):
        operations = [
            {
                "kind": "curve_parallel_bp",
                "curve_kind": "discount",
                "curve_id": "USD-OIS",
                "discount_curve_id": None,
                "bp": bp,
            }
        ]
        spec = ScenarioSpec.from_json(json.dumps({"id": scenario_id, "operations": operations}))
        scenarios.append(json.loads(spec.to_json()))
    return json.dumps(scenarios)


_ALLOCATION_SPEC = {
    "scheme": "inverse_volatility",
    "total_capital": "1000000",
    "capital_decimal_places": 2,
    "strategies": [
        {"id": "S1", "returns": [0.01, -0.02, 0.015, 0.005]},
        {"id": "S2", "returns": [0.002, -0.001, 0.003, 0.001]},
    ],
    "sample": {
        "dates": ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05"],
        "return_basis": "daily_simple_total_return",
        "sampling": "daily",
        "cutoff": "2025-01-05",
        "fees": "net",
        "flows": "external flows removed",
        "currency": "USD",
    },
}


def _approx_equal(a: Any, b: Any) -> bool:
    """Structural equality with float tolerance.

    The workspace's ``serde_json`` does not enable ``float_roundtrip``, so a
    JSON parse can land one ULP away from the serialized double; exact
    equality on re-serialized documents is therefore too strict.
    """
    if isinstance(a, float) and isinstance(b, float):
        return a == pytest.approx(b, rel=1e-12, abs=1e-15)
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(_approx_equal(a[k], b[k]) for k in a)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(_approx_equal(x, y) for x, y in zip(a, b, strict=True))
    return bool(a == b)


def _assert_contract(wrapper: Any, cls: type) -> None:
    """The mandatory accessor set on every result wrapper."""
    assert isinstance(wrapper, cls)
    assert isinstance(wrapper.to_json(), str)
    restored = cls.from_json(wrapper.to_json())
    assert _approx_equal(json.loads(restored.to_json()), json.loads(wrapper.to_json()))
    frame = wrapper.to_pandas()
    assert hasattr(frame, "columns")


def _frame_columns(wrapper: Any) -> list[str]:
    return list(wrapper.to_pandas().columns)


# ---------------------------------------------------------------------------
# Brinson
# ---------------------------------------------------------------------------


def test_brinson_fachler_returns_typed_result() -> None:
    result = pf.brinson_fachler(_brinson_sectors(), _brinson_config())
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.BrinsonPeriodResult)
    assert result.total_allocation == pytest.approx(expected["total_allocation"])
    assert result.total_excess_return == pytest.approx(expected["total_excess_return"])
    assert [s["sector"] for s in result.sectors] == ["TECH", "ENERGY"]
    assert _frame_columns(result) == ["sector", "allocation", "selection", "interaction", "total"]


def test_carino_link_returns_typed_result() -> None:
    period1 = pf.brinson_fachler(_brinson_sectors(), _brinson_config("2025-01-01", "2025-04-01"))
    period2 = pf.brinson_fachler(_brinson_sectors(), _brinson_config("2025-04-01", "2025-07-01"))
    result = pf.carino_link([period1, period2])
    expected = json.loads(result.to_json())
    # Typed per-period results and their JSON link to the same answer.
    precomputed = [json.loads(period1.to_json()), json.loads(period2.to_json())]
    assert json.loads(pf.carino_link(precomputed).to_json()) == expected
    with pytest.raises(TypeError, match="periods must be a list, a dict or a DataFrame, not a string"):
        pf.carino_link(json.dumps(precomputed))

    _assert_contract(result, pf.CarinoLinkedAttribution)
    assert result.portfolio_return_compounded == pytest.approx(expected["portfolio_return_compounded"])
    assert result.linked_allocation == pytest.approx(expected["linked_allocation"])
    assert len(result.periods) == 2
    assert _frame_columns(result) == ["sector", "allocation", "selection", "interaction", "total"]


# ---------------------------------------------------------------------------
# Campisi
# ---------------------------------------------------------------------------


def test_campisi_attribution_returns_typed_result() -> None:
    result = _campisi_period()
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.FiAttributionResult)
    assert result.active_return == pytest.approx(expected["active_return"])
    assert result.total_allocation == pytest.approx(expected["total_allocation"])
    assert result.portfolio_components["total"] == pytest.approx(expected["portfolio_components"]["total"])
    assert _frame_columns(result) == [
        "sector",
        "portfolio_weight",
        "benchmark_weight",
        "portfolio_return",
        "benchmark_return",
        "benchmark_comparator",
        "allocation",
        "active_carry",
        "active_treasury",
        "active_spread",
        "residual",
        "total_active",
    ]


def test_campisi_carino_link_returns_typed_result() -> None:
    first = _campisi_period().to_json()
    second = _campisi_period("2025-03-15", "2025-05-15").to_json()
    periods = [pf.FiAttributionResult.from_json(first), pf.FiAttributionResult.from_json(second)]
    result = pf.campisi_carino_link(periods)
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.FiCarinoLinkedResult)
    assert result.linked_allocation == pytest.approx(expected["linked_allocation"])
    assert result.portfolio_return_compounded == pytest.approx(expected["portfolio_return_compounded"])
    assert _frame_columns(result) == [
        "sector",
        "allocation",
        "active_carry",
        "active_treasury",
        "active_spread",
        "residual",
        "total_active",
    ]


def test_campisi_carino_link_accepts_typed_results() -> None:
    period = _campisi_period()
    later = _campisi_period("2025-03-15", "2025-05-15")
    result = pf.campisi_carino_link([period, later])
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.FiCarinoLinkedResult)
    assert result.linked_residual == pytest.approx(expected["linked_residual"])


def test_fi_attribution_reconciliation_check_returns_typed_report() -> None:
    period = _campisi_period()
    report = pf.FiAttributionResult.from_json(period.to_json()).reconciliation_check(1e-10)
    expected = json.loads(report.to_json())

    _assert_contract(report, pf.ReconciliationReport)
    assert report.is_reconciled is expected["is_reconciled"]
    assert report.closure_error == pytest.approx(expected["closure_error"], abs=1e-15)
    assert report.tolerance == pytest.approx(1e-10)
    assert _frame_columns(report) == ["closure_error", "is_reconciled", "tolerance"]


# ---------------------------------------------------------------------------
# Excess returns
# ---------------------------------------------------------------------------


def test_cell_returns_from_reference_returns_typed_table() -> None:
    reference = [{"duration": 1.0, "total_return": 0.02}]
    table = pf.cell_returns_from_reference(reference, "UST", {"width": 2.0})
    expected = json.loads(table.to_json())

    _assert_contract(table, pf.DurationCellTable)
    assert table.base_label == "UST"
    assert table.cells[0]["base_return"] == pytest.approx(expected["cells"][0]["base_return"])
    assert _frame_columns(table) == ["label", "lower", "upper", "base_return", "observed"]


def test_cell_returns_from_curves_returns_typed_table() -> None:
    start = DiscountCurve.flat("start", date(2025, 1, 1), 0.02, "act_365f")
    end = DiscountCurve.flat("end", date(2025, 4, 1), 0.03, "act_365f")
    config = {"width": 1.0}

    table = pf.cell_returns_from_curves(start, end, 0.25, 2.0, "UST", config)
    expected = json.loads(table.to_json())

    _assert_contract(table, pf.DurationCellTable)
    assert len(table.cells) == len(expected["cells"]) == 2


def test_excess_returns_returns_typed_result() -> None:
    table = _reference_table()
    positions = [
        {"id": "B1", "weight": "0.5", "duration": 0.5, "total_return": 0.03},
        {"id": "B2", "weight": "0.5", "duration": 1.5, "total_return": 0.025},
    ]

    result = pf.excess_returns(positions, table)
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.ExcessReturnResult)
    assert result.portfolio_excess_return == pytest.approx(expected["portfolio_excess_return"])
    assert [p["id"] for p in result.positions] == ["B1", "B2"]
    assert _frame_columns(result) == ["id", "cell", "base_return", "excess_return"]


# ---------------------------------------------------------------------------
# Grid attribution
# ---------------------------------------------------------------------------


def test_grid_attribution_returns_typed_result() -> None:
    result = pf.grid_attribution(_GRID_PORTFOLIO, _GRID_BENCHMARK, _brinson_config())
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.GridAttributionResult)
    assert result.active_return == pytest.approx(expected["active_return"])
    assert result.total_selection == pytest.approx(expected["total_selection"])
    assert _frame_columns(result) == [
        "cell",
        "portfolio_weight",
        "benchmark_weight",
        "benchmark_cell_return",
        "curve_effect",
    ]
    assert result.to_sector_effects_table().column_names() == [
        "cell",
        "sector",
        "allocation_effect",
        "selection_effect",
    ]


def test_grid_carino_link_returns_typed_result() -> None:
    period1 = pf.grid_attribution(
        _GRID_PORTFOLIO, _GRID_BENCHMARK, _brinson_config("2025-01-01", "2025-04-01")
    ).to_json()
    period2 = pf.grid_attribution(
        _GRID_PORTFOLIO, _GRID_BENCHMARK, _brinson_config("2025-04-01", "2025-07-01")
    ).to_json()
    periods = [json.loads(period1), json.loads(period2)]

    result = pf.grid_carino_link(periods)
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.GridCarinoLinkedResult)
    assert result.linked_selection == pytest.approx(expected["linked_selection"])
    assert len(result.periods) == 2
    assert _frame_columns(result) == [
        "portfolio_return_compounded",
        "benchmark_return_compounded",
        "active_return_compounded",
        "linked_curve",
        "linked_sector",
        "linked_selection",
    ]


# ---------------------------------------------------------------------------
# Factor Brinson
# ---------------------------------------------------------------------------


def test_factor_brinson_attribution_returns_typed_result() -> None:
    result = pf.factor_brinson_attribution(_FACTOR_BRINSON_INPUT, [0.02])
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.FactorBrinsonResult)
    assert result.active_return == pytest.approx(expected["active_return"])
    assert result.allocation == pytest.approx(expected["allocation"])
    assert _frame_columns(result) == ["factor", "active_loading", "factor_return", "contribution"]
    assert result.to_asset_contributions_table().column_names() == [
        "asset",
        "specific_return",
        "active_weight",
        "contribution",
    ]


# ---------------------------------------------------------------------------
# Performance
# ---------------------------------------------------------------------------


def test_twrr_linked_returns_typed_result() -> None:
    returns = [0.05, 0.03]
    dates = ["2021-01-01", "2022-01-01", "2023-01-01"]
    result = pf.twrr_linked(returns, dates)

    _assert_contract(result, pf.LinkedReturn)
    assert result.start.isoformat() == "2021-01-01"
    assert result.end.isoformat() == "2023-01-01"
    assert result.cumulative == pytest.approx(0.0815)
    assert result.annualised == pytest.approx(0.039951921965626254)
    assert result.is_annualised is True
    assert result.terminal_loss is False
    assert result.num_periods == 2
    assert _frame_columns(result) == [
        "start",
        "end",
        "cumulative",
        "annualised",
        "is_annualised",
        "terminal_loss",
        "num_periods",
    ]
    short = pf.twrr_linked(returns, ["2023-03-01", "2023-09-01", "2024-02-29"])
    assert short.is_annualised is False
    assert short.annualised is None


# ---------------------------------------------------------------------------
# Metrics aggregation
# ---------------------------------------------------------------------------


def test_aggregate_metrics_returns_typed_portfolio_metrics() -> None:
    portfolio = pf.Portfolio.from_json(_portfolio_json())
    market = _market()
    valuation = pf.value_portfolio(portfolio, market)

    metrics = pf.aggregate_metrics(valuation)
    expected = json.loads(metrics.to_json())

    assert isinstance(metrics, pf.PortfolioMetrics)
    assert json.loads(metrics.to_json()) == expected
    restored = pf.PortfolioMetrics.from_json(metrics.to_json())
    assert json.loads(restored.to_json()) == expected
    assert hasattr(metrics.to_pandas(), "columns")


# ---------------------------------------------------------------------------
# Replay
# ---------------------------------------------------------------------------


def test_replay_portfolio_returns_typed_result() -> None:
    portfolio = pf.Portfolio.from_json(_portfolio_json())
    snapshots = [
        {"date": "2025-01-15", "market": json.loads(_market("2025-01-15").to_json())},
        {"date": "2025-01-16", "market": json.loads(_market("2025-01-16", bump=0.001).to_json())},
    ]
    config = {"mode": "pv_only"}

    result = pf.replay_portfolio(portfolio, snapshots, config)
    expected = json.loads(result.to_json())

    _assert_contract(result, pf.ReplayResult)
    assert result.summary.num_steps == expected["summary"]["num_steps"] == 2
    assert len(result.steps) == 2
    assert isinstance(result.summary, pf.ReplaySummary)
    assert isinstance(result.steps[0], pf.ReplayStep)
    assert result.steps[0].date == date(2025, 1, 15)
    assert result.steps[0].valuation.total_base_currency == result.summary.start_value
    assert result.steps[0].daily_mtm_pnl is None
    assert _frame_columns(result) == ["date", "value", "daily_mtm_pnl", "cumulative_mtm_pnl"]


def test_replay_portfolio_typed_snapshot_tuples_match_the_json_wire() -> None:
    portfolio = pf.Portfolio.from_json(_portfolio_json())
    m0, m1 = _market("2025-01-15"), _market("2025-01-16", bump=0.001)
    config = {"mode": "pv_only"}
    wire = [
        {"date": "2025-01-15", "market": json.loads(m0.to_json())},
        {"date": "2025-01-16", "market": json.loads(m1.to_json())},
    ]

    typed = pf.replay_portfolio(portfolio, [(date(2025, 1, 15), m0), ("2025-01-16", m1)], pf.ReplayConfig("pv_only"))
    from_dicts = pf.replay_portfolio(portfolio, wire, config)

    assert json.loads(typed.to_json()) == json.loads(from_dicts.to_json())
    refused = r"replay snapshots must be a list of \(date, market\) tuples or a list of dicts"
    with pytest.raises(TypeError, match=refused):
        pf.replay_portfolio(portfolio, json.dumps(wire), config)
    # A mapping would iterate its keys; it is not a snapshot list.
    with pytest.raises(TypeError, match=refused):
        pf.replay_portfolio(portfolio, wire[0], config)
    with pytest.raises(ValueError, match=r"all \(date, market\) tuples"):
        pf.replay_portfolio(portfolio, [(date(2025, 1, 15), m0), wire[1]], config)


# ---------------------------------------------------------------------------
# Allocation
# ---------------------------------------------------------------------------


def test_allocate_weights_returns_typed_result() -> None:
    result = pf.allocate_weights(_ALLOCATION_SPEC)
    _assert_contract(result, pf.WeightAllocationResult)
    assert result.scheme == "inverse_volatility"
    assert result.source.sample == _ALLOCATION_SPEC["sample"]
    assert [row["id"] for row in result.allocations] == ["S1", "S2"]
    assert result.diagnostics["weights_sum"] == pytest.approx(1.0, abs=1e-15)
    assert _frame_columns(result) == ["id", "weight", "capital", "volatility", "risk_contribution"]


def test_allocation_rejects_unsupported_target_volatility() -> None:
    spec = {**_ALLOCATION_SPEC, "target_volatility": None}
    with pytest.raises(ValueError, match="target_volatility"):
        pf.allocate_weights(spec)


# ---------------------------------------------------------------------------
# Scenario P&L batch
# ---------------------------------------------------------------------------


def test_scenario_pnl_returns_typed_items() -> None:
    portfolio = pf.Portfolio.from_json(_portfolio_json())
    market = _market()
    from finstack_quant.scenarios import ScenarioSpec

    scenarios = [ScenarioSpec.from_json(json.dumps(scenario)) for scenario in json.loads(_scenario_batch_json())]

    batch = pf.scenario_pnl(portfolio, scenarios, market)
    expected = [json.loads(item.to_json()) for item in batch]

    assert isinstance(batch, list)
    assert [item.scenario_id for item in batch] == ["up_10bp", "down_15bp"]
    for item, expected_item in zip(batch, expected, strict=True):
        _assert_contract(item, pf.ScenarioPnlBatchItem)
        assert isinstance(item.pnl, pf.ScenarioPnl)
        assert item.pnl.total == pytest.approx(float(expected_item["pnl"]["total"]["amount"]))
        assert item.report.operations_applied == expected_item["report"]["operations_applied"]
        assert item.to_arrow().column_names() == ["scenario_id", "position_id", "pnl"]
        assert list(item.to_pandas().columns) == ["scenario_id", "position_id", "pnl"]
    assert pf.scenario_pnl(portfolio, [], market) == []


def test_json_twins_return_wire_strings() -> None:
    """Every ``_json`` twin returns a parseable JSON string."""
    assert isinstance(json.loads(pf.brinson_fachler(_brinson_sectors(), _brinson_config()).to_json()), dict)
    assert isinstance(json.loads(pf.twrr_linked([0.01], ["2024-01-01", "2024-06-01"]).to_json()), dict)
    assert isinstance(json.loads(pf.allocate_weights(_ALLOCATION_SPEC).to_json()), dict)
