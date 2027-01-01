"""Concurrent GIL-release coverage for CPU-heavy portfolio bindings."""

from __future__ import annotations

from collections.abc import Callable
from datetime import date, timedelta
import json
import math
import sys
import threading
import time

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.models.factor import FactorModelConfig
from finstack_quant.models.factor.risk import decompose_factors
from finstack_quant.models.liquidity import (
    amihud_illiquidity,
    kyle_volume_proxy,
    roll_effective_spread,
)
from finstack_quant.portfolio import (
    FactorModel,
    Portfolio,
    aggregate_metrics,
    attribute_portfolio_pnl,
    brinson_fachler,
    carino_link,
    compute_factor_sensitivities,
    replay_portfolio,
    twrr_linked,
    value_portfolio,
)

AS_OF = date(2025, 1, 15)


def _portfolio_spec_json(position_count: int) -> str:
    positions = []
    for index in range(position_count):
        instrument_id = f"DEP-{index}"
        positions.append({
            "position_id": f"POS-{index}",
            "entity_id": "FUND",
            "instrument_id": instrument_id,
            "instrument_spec": {
                "type": "deposit",
                "spec": {
                    "id": instrument_id,
                    "notional": {
                        "amount": str(1_000_000 + index),
                        "currency": "USD",
                    },
                    "start_date": AS_OF.isoformat(),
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
        })
    return json.dumps({
        "id": f"GIL-{position_count}",
        "as_of": AS_OF.isoformat(),
        "base_currency": "USD",
        "entities": {"FUND": {"id": "FUND"}},
        "positions": positions,
    })


def _market(as_of: date = AS_OF, rate: float = 0.04) -> MarketContext:
    knots = [(year, math.exp(-rate * year)) for year in (0.0, 0.5, 1.0, 2.0)]
    return MarketContext().insert(
        DiscountCurve("USD-OIS", as_of, knots, interp="monotone_convex", extrapolation="extend", day_count="act_365f")
    )


def _replay_snapshots(snapshot_count: int) -> list[dict[str, object]]:
    snapshots = []
    for index in range(snapshot_count):
        snapshot_date = AS_OF + timedelta(days=index)
        snapshots.append({
            "date": snapshot_date.isoformat(),
            "market": json.loads(_market(snapshot_date, 0.04 + index * 0.0001).to_json()),
        })
    return snapshots


def _factor_model_config_json() -> str:
    return json.dumps({
        "factors": [
            {
                "id": "usd_rates",
                "factor_type": "rates",
                "market_mapping": {
                    "curve_parallel": {
                        "curve_ids": ["USD-OIS"],
                        "units": "rate_bp",
                    }
                },
                "description": "Parallel USD rates shift",
            }
        ],
        "covariance": {
            "factor_ids": ["usd_rates"],
            "n": 1,
            "data": [0.0001],
        },
        "matching": {
            "mapping_table": [
                {
                    "dependency_filter": {},
                    "attribute_filter": {},
                    "factor_id": "usd_rates",
                }
            ]
        },
        "risk_measure": "variance",
        "horizon_years": 1.0,
        "bump_config": {"rates_bp": 1.0},
    })


_GIL_PROBE_ATTEMPTS = 8


def _gil_heartbeat(started: threading.Event, stop: threading.Event, progress: list[int]) -> None:
    started.set()
    while not stop.is_set():
        progress[0] += 1
        time.sleep(0)


def _assert_releases_gil[T](call: Callable[[], T]) -> T:
    """Run one native call while a Python heartbeat requires the GIL.

    A long thread-switch interval prevents ordinary Python bytecode boundaries
    around the call from scheduling the heartbeat. The heartbeat itself yields
    explicitly, so it can make progress only while the native binding releases
    the GIL and cannot starve the calling thread when Rust finishes.

    Short ``py.detach`` windows can miss the scheduler on a loaded CI runner,
    so a GIL-releasing call is retried a few times before failing.
    """
    last_progress = 0
    holder: list[T] = []

    for _ in range(_GIL_PROBE_ATTEMPTS):
        started = threading.Event()
        stop = threading.Event()
        progress = [0]

        worker = threading.Thread(
            target=_gil_heartbeat,
            args=(started, stop, progress),
            daemon=True,
        )
        worker.start()
        assert started.wait(timeout=1.0)

        old_interval = sys.getswitchinterval()
        sys.setswitchinterval(1.0)
        before = progress[0]
        try:
            holder.append(call())
            after = progress[0]
        finally:
            sys.setswitchinterval(old_interval)
            stop.set()
            worker.join(timeout=1.0)

        last_progress = after
        if after > before:
            return holder[-1]

    msg = (
        "background Python thread made no progress during native work "
        f"(progress stayed at {last_progress} across {_GIL_PROBE_ATTEMPTS} attempts)"
    )
    raise AssertionError(msg)


def test_portfolio_from_json_releases_gil_during_json_build() -> None:
    portfolio_json = _portfolio_spec_json(10_000)
    portfolio = _assert_releases_gil(lambda: Portfolio.from_json(portfolio_json))

    assert len(portfolio) == 10_000


def test_compatibility_build_spec_path_releases_gil() -> None:
    portfolio_json = _portfolio_spec_json(10_000)
    round_tripped = _assert_releases_gil(lambda: Portfolio.from_json(portfolio_json).to_json())

    assert len(json.loads(round_tripped)["positions"]) == 10_000


def test_value_portfolio_loaded_from_json_releases_gil_and_preserves_result() -> None:
    portfolio_json = _portfolio_spec_json(3_000)
    portfolio = Portfolio.from_json(portfolio_json)
    market = _market()

    valuation = _assert_releases_gil(lambda: value_portfolio(portfolio, market, metrics=[]))
    result = json.loads(valuation.to_json())
    # Portfolio JSON text is not a portfolio: it goes through `Portfolio.from_json`.
    with pytest.raises(TypeError, match="'Portfolio'"):
        value_portfolio(portfolio_json, market, metrics=[])

    assert len(result["position_values"]) == 3_000
    assert result["as_of"] == AS_OF.isoformat()


def test_raw_valuation_metric_aggregation_releases_gil() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(3_000))
    market = _market()
    valuation = value_portfolio(portfolio, market, metrics=[])

    metrics_json = _assert_releases_gil(lambda: aggregate_metrics(valuation).to_json())

    by_position = json.loads(metrics_json)["by_position"]
    assert len(by_position) == 3_000
    assert all(entry["metrics"] == {} for entry in by_position.values())


def test_attribution_nested_serialization_releases_gil() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(256))
    next_date = AS_OF + timedelta(days=1)
    result = attribute_portfolio_pnl(
        portfolio,
        _market(AS_OF, 0.04),
        _market(next_date, 0.041),
        AS_OF.isoformat(),
        next_date.isoformat(),
        "parallel",
    )

    result_json = _assert_releases_gil(result.to_json)

    assert len(json.loads(result_json)["by_position"]) == 256


def test_replay_parse_and_compute_release_gil() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(500))
    snapshots = _replay_snapshots(20)

    typed = _assert_releases_gil(lambda: replay_portfolio(portfolio, snapshots, {"mode": "pv_only"}))
    result = json.loads(typed.to_json())

    assert len(result["steps"]) == 20
    assert result["summary"]["num_steps"] == 20


def test_replay_detached_parse_preserves_value_error_mapping() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(1))

    with pytest.raises(ValueError, match="invalid snapshots JSON"):
        replay_portfolio(portfolio, [{}], {"mode": "pv_only"})


def test_factor_stress_releases_gil_and_returns_position_results() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(2_000))
    market = _market()
    config = FactorModelConfig.from_json(_factor_model_config_json())

    result = _assert_releases_gil(
        lambda: FactorModel.from_config(config).factor_stress(
            portfolio, market, AS_OF.isoformat(), [("usd_rates", 1.0)]
        )
    )

    assert len(result.position_pnl) == 2_000
    assert math.isfinite(result.total_pnl)
    assert result.stressed_decomposition.total_risk >= 0.0

    result_json = _assert_releases_gil(result.to_json)
    round_tripped = _assert_releases_gil(lambda: type(result).from_json(result_json))
    assert round_tripped.total_pnl == pytest.approx(result.total_pnl)


def test_factor_stress_rejects_invalid_config_after_detached_parse() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(1))

    with pytest.raises(TypeError, match="FactorModelConfig"):
        FactorModel.from_config('{"factors":')
    with pytest.raises(ValueError, match="EOF"):
        FactorModel.from_config(FactorModelConfig.from_json('{"factors":')).factor_stress(
            portfolio, _market(), AS_OF.isoformat(), [("usd_rates", 1.0)]
        )


def test_position_what_if_uses_combined_baseline_analysis() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(2))
    result = FactorModel.from_config(FactorModelConfig.from_json(_factor_model_config_json())).position_what_if(
        portfolio, _market(), AS_OF.isoformat(), [{"kind": "remove", "position_id": "POS-1"}]
    )

    assert result.before.total_risk > result.after.total_risk
    assert len(result.delta) == 1


def test_position_what_if_rejects_unsupported_add() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(2))
    with pytest.raises(ValueError, match=r"unknown variant.*add"):
        FactorModel.from_config(FactorModelConfig.from_json(_factor_model_config_json())).position_what_if(
            portfolio, _market(), AS_OF.isoformat(), [{"kind": "add", "position": {}}]
        )


def test_large_twrr_parse_link_and_serialize_release_gil() -> None:
    from datetime import date, timedelta

    returns = [0.000001] * 200_000
    origin = date(2000, 1, 1)
    dates = [origin + timedelta(days=i) for i in range(len(returns) + 1)]

    result_json = _assert_releases_gil(lambda: twrr_linked(returns, dates).to_json())
    assert result_json is not None
    result = json.loads(result_json)

    assert result["num_periods"] == 200_000
    assert result["cumulative"] > 0.0


def test_large_carino_parse_compute_and_serialize_release_gil() -> None:
    from datetime import date, timedelta

    period = [
        {
            "sector": "A",
            "portfolio_weight": "0.6",
            "benchmark_weight": "0.4",
            "portfolio_return": 1.0 / 512.0,
            "benchmark_return": 1.0 / 1024.0,
        },
        {
            "sector": "B",
            "portfolio_weight": "0.4",
            "benchmark_weight": "0.6",
            "portfolio_return": -1.0 / 1024.0,
            "benchmark_return": 0.0,
        },
    ]
    base_cfg = {
        "start": "2000-01-01",
        "end": "2000-01-02",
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
    period_result = json.loads(brinson_fachler(period, base_cfg).to_json())
    origin = date(2000, 1, 1)
    periods = []
    for day in range(1_000):
        entry = {
            **period_result,
            "source": {
                **period_result["source"],
                "config": {
                    **base_cfg,
                    "start": (origin + timedelta(days=day)).isoformat(),
                    "end": (origin + timedelta(days=day + 1)).isoformat(),
                },
            },
        }
        periods.append(entry)

    result_json = _assert_releases_gil(lambda: carino_link(periods).to_json())
    result = json.loads(result_json)

    assert len(result["periods"]) == 1_000
    assert [entry["sector"] for entry in result["linked_sectors"]] == ["A", "B"]


def test_sensitivity_result_conversion_and_decomposition_release_gil() -> None:
    factor_config = json.loads(_factor_model_config_json())
    portfolio = Portfolio.from_json(_portfolio_spec_json(2_000))
    factors = factor_config["factors"]
    covariance = factor_config["covariance"]
    market = _market()
    matrix = _assert_releases_gil(
        lambda: compute_factor_sensitivities(
            portfolio,
            factors,
            market,
            AS_OF.isoformat(),
            bump_config={"rates_bp": 1.0},
        )
    )
    decomposition = _assert_releases_gil(
        lambda: decompose_factors(
            matrix,
            covariance,
            "variance",
            {
                "reporting_currency": "USD",
                "horizon_years": 1.0,
                "sensitivity_units": ["rates_bp"],
                "covariance_units": ["rates_bp"],
            },
        )
    )

    assert matrix.n_positions == 2_000
    assert matrix.n_factors == 1
    assert len(matrix.position_ids) == 2_000
    assert math.isfinite(decomposition.total_risk)


def test_vector_liquidity_estimators_release_gil() -> None:
    returns = [0.001, -0.001] * 500_000
    cash_turnover = [1_000_000.0] * len(returns)
    share_volumes = [10_000.0] * len(returns)

    roll = _assert_releases_gil(lambda: roll_effective_spread(returns))
    amihud = _assert_releases_gil(lambda: amihud_illiquidity(returns, cash_turnover))
    kyle = _assert_releases_gil(lambda: kyle_volume_proxy(returns, share_volumes, 100.0))

    assert roll is not None
    assert roll > 0.0
    assert amihud is not None
    assert amihud > 0.0
    assert kyle is not None
    assert kyle > 0.0
