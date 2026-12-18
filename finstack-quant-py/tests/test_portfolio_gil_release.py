"""Concurrent GIL-release coverage for CPU-heavy portfolio bindings."""

from __future__ import annotations

from collections.abc import Callable
from datetime import date
import json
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
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, rate, "act_365f"))


def _replay_snapshots() -> list[dict[str, object]]:
    observations = [
        (date(2025, 1, 15), 0.0400),
        (date(2025, 1, 16), 0.0401),
        (date(2025, 1, 17), 0.0402),
        (date(2025, 1, 18), 0.0403),
        (date(2025, 1, 19), 0.0404),
        (date(2025, 1, 20), 0.0405),
        (date(2025, 1, 21), 0.0406),
        (date(2025, 1, 22), 0.0407),
        (date(2025, 1, 23), 0.0408),
        (date(2025, 1, 24), 0.0409),
        (date(2025, 1, 25), 0.0410),
        (date(2025, 1, 26), 0.0411),
        (date(2025, 1, 27), 0.0412),
        (date(2025, 1, 28), 0.0413),
        (date(2025, 1, 29), 0.0414),
        (date(2025, 1, 30), 0.0415),
        (date(2025, 1, 31), 0.0416),
        (date(2025, 2, 1), 0.0417),
        (date(2025, 2, 2), 0.0418),
        (date(2025, 2, 3), 0.0419),
    ]
    return [{"date": day.isoformat(), "market": json.loads(_market(day, rate).to_json())} for day, rate in observations]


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

    # Decimal worksheet for this and the replay/attribution cases uses
    # 181 ACT/360 days of coupon, discounted to the quoted snapshot on
    # ACT/365F. The allowance covers binary64 PV accumulation in USD.
    assert valuation.total_value == pytest.approx(3_004_726_662.428217, abs=1e-5)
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
    next_date = date(2025, 1, 16)
    result = attribute_portfolio_pnl(
        portfolio,
        _market(AS_OF, 0.04),
        _market(next_date, 0.041),
        AS_OF.isoformat(),
        next_date.isoformat(),
        "parallel",
    )

    result_json = _assert_releases_gil(result.to_json)

    assert result.total_pnl.amount == pytest.approx(-98_192.9252113354, abs=1e-5)
    assert len(json.loads(result_json)["by_position"]) == 256


def test_replay_parse_and_compute_release_gil() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(500))
    snapshots = _replay_snapshots()

    typed = _assert_releases_gil(lambda: replay_portfolio(portfolio, snapshots, {"mode": "pv_only"}))
    result = json.loads(typed.to_json())

    assert len(result["steps"]) == 20
    assert result["summary"]["num_steps"] == 20
    assert typed.summary.start_value.amount == pytest.approx(500_162_729.6087006, abs=1e-5)
    assert typed.summary.end_value.amount == pytest.approx(500_782_767.2741749, abs=1e-5)
    assert typed.summary.total_mtm_pnl.amount == pytest.approx(620_037.6654742953, abs=1e-5)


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
    # Dated ACT/360 deposits with 2,001,999,000 aggregate notional,
    # continuous 4% plus one bp on ACT/365F. Variance uses the central
    # one-bp move and 0.0001 factor variance. Allow for PV subtraction.
    assert result.total_pnl == pytest.approx(-99_282.28814606725, abs=1e-5)
    assert result.stressed_decomposition.total_risk == pytest.approx(985_648.395987123, rel=1e-9)

    result_json = _assert_releases_gil(result.to_json)
    round_tripped = _assert_releases_gil(lambda: type(result).from_json(result_json))
    assert round_tripped.total_pnl == pytest.approx(-99_282.28814606725, abs=1e-5)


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

    assert result.before.total_risk == pytest.approx(0.9837795831161784, rel=1e-9)
    assert result.after.total_risk == pytest.approx(0.24594464983433323, rel=1e-9)
    assert len(result.delta) == 1


def test_position_what_if_rejects_unsupported_add() -> None:
    portfolio = Portfolio.from_json(_portfolio_spec_json(2))
    with pytest.raises(ValueError, match=r"unknown variant.*add"):
        FactorModel.from_config(FactorModelConfig.from_json(_factor_model_config_json())).position_what_if(
            portfolio, _market(), AS_OF.isoformat(), [{"kind": "add", "position": {}}]
        )


def test_large_twrr_parse_link_and_serialize_release_gil() -> None:
    returns = [0.000001] * 200_000

    result_json = _assert_releases_gil(lambda: twrr_linked(returns, 2.0).to_json())
    assert result_json is not None
    result = json.loads(result_json)

    assert result["num_periods"] == 200_000
    # Independent 60-digit decimal powers of 1.000001 over 200,000
    # and 100,000 periods, respectively. PORTFOLIO-ATTRIBUTION-004
    # requires stable compounding even for very small period returns.
    assert result["cumulative"] == pytest.approx(0.22140263601998156, abs=1e-11)
    assert result["is_annualised"] is True
    assert result["annualised"] == pytest.approx(0.10517086281713994, abs=1e-11)


def test_large_carino_parse_compute_and_serialize_release_gil() -> None:
    period = [
        {
            "sector": "A",
            "portfolio_weight": 0.6,
            "benchmark_weight": 0.4,
            "portfolio_return": 0.000002,
            "benchmark_return": 0.000001,
        },
        {
            "sector": "B",
            "portfolio_weight": 0.4,
            "benchmark_weight": 0.6,
            "portfolio_return": -0.000001,
            "benchmark_return": 0.0,
        },
    ]
    period_result = json.loads(brinson_fachler(period).to_json())
    periods = [period_result] * 10_000

    result_json = _assert_releases_gil(lambda: carino_link(periods).to_json())
    result = json.loads(result_json)

    # Decimal compounding over 10,000 periods at 0.8 and 0.4 ppm.
    assert len(result["periods"]) == 10_000
    assert result["portfolio_return_compounded"] == pytest.approx(0.008032082278572482, abs=1e-11)
    assert result["benchmark_return_compounded"] == pytest.approx(0.004008009874135678, abs=1e-11)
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
        )
    )
    decomposition = _assert_releases_gil(lambda: decompose_factors(matrix, covariance))

    assert matrix.n_positions == 2_000
    assert matrix.n_factors == 1
    assert len(matrix.position_ids) == 2_000
    assert decomposition.total_risk == pytest.approx(985_746.155552475, rel=1e-9)


def test_vector_liquidity_estimators_release_gil() -> None:
    returns = [0.001, -0.001] * 500_000
    cash_turnover = [1_000_000.0] * len(returns)
    share_volumes = [10_000.0] * len(returns)

    roll = _assert_releases_gil(lambda: roll_effective_spread(returns))
    amihud = _assert_releases_gil(lambda: amihud_illiquidity(returns, cash_turnover))
    kyle = _assert_releases_gil(lambda: kyle_volume_proxy(returns, share_volumes, 100.0))

    assert roll is not None
    assert roll == pytest.approx(0.002, abs=1e-14)
    assert amihud is not None
    assert amihud == pytest.approx(1e-9, abs=1e-19)
    assert kyle is not None
    assert kyle == pytest.approx(1e-5, abs=1e-15)
