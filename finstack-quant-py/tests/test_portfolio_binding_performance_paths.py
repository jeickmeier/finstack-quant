"""Regression tests for portfolio binding performance paths."""

from __future__ import annotations

from datetime import date
import json

import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.models.factor.risk import build_stress_attribution
from finstack_quant.portfolio import (
    Portfolio,
    PortfolioValuation,
    scenario_pnl,
    value_portfolio,
)
from finstack_quant.scenarios import ScenarioSpec

AS_OF = "2025-01-15"


def _portfolio_json() -> str:
    return json.dumps({
        "id": "PERF-PATHS",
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


def _market() -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(AS_OF),
            [(0.0, 1.0), (0.5, 0.98), (1.0, 0.95)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return market


def _scenario_batch_json() -> str:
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


def test_value_portfolio_returns_typed_roundtrippable_result() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    market = _market()

    valuation = value_portfolio(portfolio, market)
    round_tripped = PortfolioValuation.from_json(valuation.to_json())

    assert isinstance(valuation, PortfolioValuation)
    assert valuation.total_value == pytest.approx(round_tripped.total_value)
    assert valuation.base_currency == round_tripped.base_currency
    assert valuation.as_of == round_tripped.as_of
    assert len(valuation) == len(round_tripped)


def test_value_portfolio_metrics_select_pv_only_or_explicit_risk() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    market = _market()

    pv_only = json.loads(value_portfolio(portfolio, market, metrics=[]).to_json())
    dv01_only = json.loads(value_portfolio(portfolio, market, metrics=["dv01"]).to_json())

    pv_measures = pv_only["position_values"]["USD-POS"]["valuation_result"]["measures"]
    dv01_measures = dv01_only["position_values"]["USD-POS"]["valuation_result"]["measures"]
    assert pv_measures == {}
    assert "dv01" in dv01_measures
    assert "theta" not in dv01_measures


def test_scenario_pnl_of_a_list_matches_one_at_a_time_and_accepts_loaded_inputs() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    market = _market()
    scenarios = [ScenarioSpec.from_json(json.dumps(scenario)) for scenario in json.loads(_scenario_batch_json())]

    # The list's items and the one-at-a-time results are compared through their
    # canonical JSON.
    batch = [json.loads(item.to_json()) for item in scenario_pnl(portfolio, scenarios, market)]
    expected = [json.loads(scenario_pnl(portfolio, [scenario], market)[0].to_json()) for scenario in scenarios]

    assert batch == expected
    assert [item["scenario_id"] for item in batch] == ["up_10bp", "down_15bp"]
    # A portfolio and a market loaded from JSON reach the same answer as the typed handles.
    from_json = scenario_pnl(
        Portfolio.from_json(_portfolio_json()), scenarios, MarketContext.from_json(market.to_json())
    )
    assert [json.loads(item.to_json()) for item in from_json] == batch
    # Portfolio JSON text is not a portfolio: it goes through `Portfolio.from_json`.
    with pytest.raises(TypeError, match="'Portfolio'"):
        scenario_pnl(_portfolio_json(), scenarios, market)
    # Market JSON text is not a market: it goes through the loader.
    with pytest.raises(TypeError, match="MarketContext"):
        scenario_pnl(portfolio, scenarios, market.to_json())
    assert scenario_pnl(portfolio, [], market) == []
    # Scenarios are a list of `ScenarioSpec`; JSON text is not one.
    with pytest.raises(TypeError):
        scenario_pnl(portfolio, _scenario_batch_json(), market)


def test_numpy_position_pnls_match_nested_lists() -> None:
    position_ids = ["A", "B"]
    position_pnls = np.asarray(
        [
            [-8.0, -2.0] + [0.5] * 38,
            [-2.0, -4.0] + [0.5] * 38,
        ],
        dtype=np.float64,
    )
    nested = position_pnls.tolist()

    stress_numpy = build_stress_attribution(position_ids, position_pnls, 0.95)
    stress_list = build_stress_attribution(position_ids, nested, 0.95)

    assert stress_numpy.to_json() == stress_list.to_json()


def test_numpy_inputs_reject_wrong_shapes() -> None:
    with pytest.raises(ValueError, match="position_pnls must have 2 rows, got 3"):
        build_stress_attribution(
            ["A", "B"],
            np.ones((3, 10), dtype=np.float64),
            0.95,
        )
