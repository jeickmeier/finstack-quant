"""Admit public Python risk operations against independently enclosed V2 worksheets."""

from collections.abc import Callable, Iterable
import hashlib
import json
import math
from pathlib import Path
import struct
from typing import Any

import pandas as pd
import pytest

from finstack_quant import analytics as a
from tests._rolling_helpers import _grid, matches

_DATA = Path(__file__).parents[2] / "finstack-quant/analytics/tests/data"


def _fixture(name: str) -> dict:
    manifest = json.loads((_DATA / "risk_v2_manifest.json").read_bytes())
    filename = f"{name}_v2.json"
    payload = (_DATA / filename).read_bytes()
    assert hashlib.sha256(payload).hexdigest() == manifest["sha256"][filename]
    doc = json.loads(payload)
    assert manifest["version"] == doc["version"] == 2
    ids = [case["id"] for case in doc["cases"]]
    assert ids == manifest[f"{name}_ids"]
    assert len(set(ids)) == len(ids) == (129 if name == "risk" else 6)
    return doc


def _float(word: str) -> float:
    if word in {"nan", "inf", "-inf"}:
        return float(word)
    value = struct.unpack(">d", bytes.fromhex(word))[0]
    assert math.isfinite(value)
    assert struct.pack(">d", value).hex() == word
    return value


def _words(values: Iterable[float]) -> str:
    return ",".join("nan" if math.isnan(x) else struct.pack(">d", x).hex() for x in values)


def _expand(runs: list) -> list[float]:
    values = []
    for word, count in runs:
        assert type(count) is int
        assert count > 0
        values.extend([_float(word)] * count)
    return values


def _computation(case: dict, call: Callable[[], Any]) -> str:
    message = "sample projection outside the finite nonzero binary64 range"
    if case["id"] == "growth_overflow":
        message = "period cash calculation is not representable"
    elif case["periodic"] == "error":
        message = "period cash lost its positive-growth or nonzero identity"
    with pytest.raises(RuntimeError, match=message):
        call()
    return "computation"


def _scalar(case: dict, key: str, call: Callable[[], Any], *, direct: bool = False) -> str:
    if case[key] == "error":
        return _computation(case, call)
    result = call()
    if direct:
        value = result
    else:
        assert result.name == ("volatility" if key == "period_volatility" else key)
        assert list(result) == ["X"]
        (value,) = result.to_numpy()
    assert matches(value, _float(case[key]), case["id"], key), (case["id"], key, value, case[key])
    return _words([value])


def _rolling(case: dict, metric: str, grid: list[str], call: Callable[[], Any]) -> str:
    targets = case[f"rolling_{metric}"]
    if targets == ["error"]:
        return _computation(case, call)
    series = call()
    assert series.value_column == metric
    assert list(map(str, series.dates)) == grid[case["width"] :]
    values = series.values
    assert len(values) == len(series.dates)
    for i, (x, word) in enumerate(zip(values, targets, strict=True)):
        assert matches(x, _float(word), case["id"], metric), (case["id"], metric, i, x, word)
    return _words(values)


def _panel(case: dict, xs: list[float], grid: list[str], panel: a.Performance) -> dict[str, str]:
    assert panel.get_ticker_names() == ["X"]
    assert panel.get_frequency() == case["frequency"]
    assert list(map(str, panel.get_active_dates_for_ticker(0))) == grid[1:]
    assert _words(panel.get_returns_for_ticker(0)) == _words(xs)
    cash = _float(case["cash"])
    width = case["width"]
    rates = [cash] * len(xs)
    if case["periodic"] == "error":
        assert case["excess"] == []
        excess = _computation(case, lambda: panel.excess_returns(rates))
    else:
        (result,) = panel.excess_returns(rates)
        excess = _words(result)
        assert len(result) == len(xs)
        assert excess == _words(_expand(case["excess"])), case["id"]
    return {
        "excess": excess,
        "sharpe": _scalar(case, "sharpe", lambda: panel.sharpe(cash)),
        "volatility": _scalar(case, "volatility", lambda: panel.volatility(True)),
        "period_volatility": _scalar(case, "period_volatility", lambda: panel.volatility(False)),
        "rolling_sharpe": _rolling(case, "sharpe", grid, lambda: panel.rolling_sharpe(0, width, cash)),
        "rolling_volatility": _rolling(case, "volatility", grid, lambda: panel.rolling_volatility(0, width)),
    }


def _risk(case: dict, opening: str) -> dict[str, str]:
    xs = _expand(case["returns"])
    cash, factor = _float(case["cash"]), _float(case["factor"])
    outputs = {
        "direct_sharpe": _scalar(case, "sharpe", lambda: a.sharpe(xs, cash, factor), direct=True),
        "direct_volatility": _scalar(case, "volatility", lambda: a.volatility(xs, factor), direct=True),
    }
    if case["frequency"] != "direct":
        grid = _grid(opening, len(xs))
        panel = a.Performance.from_returns(
            pd.DataFrame({"X": xs}, index=grid[1:]), initial_date=opening, frequency=case["frequency"]
        )
        fresh = _panel(case, xs, grid, panel)
        restored = a.Performance.from_json(panel.to_json())
        assert _panel(case, xs, grid, restored) == fresh, case["id"]
        outputs.update(fresh)
    return outputs


def test_risk_v2() -> None:
    doc = _fixture("risk")
    assert doc["opening"] == "1900-01-01"
    for case in doc["cases"]:
        _risk(case, doc["opening"])


def _derived(actual: float, word: str) -> None:
    target = _float(word)
    if math.isfinite(target):
        assert abs(actual - target) < 1e-12, (actual, target)
    else:
        assert matches(actual, target, "derived", "class")


def _check_derived(case: dict, opening: str, frequency: str) -> None:
    xs = list(map(_float, case["returns"]))
    benchmark = list(map(_float, case["benchmark"]))
    cash = _float(case["cash"])
    grid = _grid(opening, len(xs))
    frame = pd.DataFrame({"X": xs, "BENCH": benchmark}, index=grid[1:])
    panel = a.Performance.from_returns(frame, initial_date=opening, frequency=frequency, benchmark_ticker="BENCH")
    for source in (panel, a.Performance.from_json(panel.to_json())):
        assert source.get_benchmark_idx() == 1
        assert _words(source.get_returns_for_ticker(0)) == _words(xs)
        assert _words(source.get_returns_for_ticker(1)) == _words(benchmark)
        for key, result in (
            ("treynor", source.treynor(cash)),
            ("m_squared", source.m_squared(cash)),
            ("modified_sharpe", source.modified_sharpe(cash, _float(case["confidence"]))),
        ):
            assert list(result) == ["X", "BENCH"]
            _derived(result.to_numpy()[0], case[key])
        greek = source.greeks(cash)[0]
        assert greek.n_obs == len(xs)
        for key in ("alpha", "beta", "r_squared", "adjusted_r_squared"):
            _derived(getattr(greek, key), case[key])
        roll = source.rolling_greeks("X", case["width"], cash)
        assert list(map(str, roll.dates)) == grid[case["width"] :]
        for key in ("alphas", "betas"):
            for x, word in zip(getattr(roll, key), case[key], strict=True):
                _derived(x, word)
        factors = [benchmark]
        for key, fit in (
            ("total_alpha", source.multi_factor_greeks("X", factors, cash)),
            ("total_alpha", source.multi_factor_greeks(0, frame[["BENCH"]], cash)),
            ("total_alpha", a.multi_factor_greeks(xs, factors, 252.0, "total", cash)),
            ("excess_alpha", a.multi_factor_greeks(xs, factors, 252.0, "excess")),
        ):
            _derived(fit.alpha, case[key])
            (beta,) = fit.betas
            _derived(beta, case["beta"])


def test_derived_v2() -> None:
    doc = _fixture("derived")
    assert doc["opening"] == "2020-01-01"
    assert doc["frequency"] == "daily"
    for case in doc["cases"]:
        _check_derived(case, doc["opening"], doc["frequency"])
