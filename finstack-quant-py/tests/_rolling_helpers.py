"""Self-contained fixture loaders and exact risk comparators for rolling tests."""

from __future__ import annotations

from collections.abc import Callable, Iterator
import csv
from datetime import date, timedelta
import hashlib
import json
import math
from pathlib import Path
import struct
import sys
from typing import Any

import pandas as pd

_DATA = Path(__file__).resolve().parents[2] / "finstack-quant/analytics/tests/data"
_SUPPORT = _DATA.parents[1] / "benches/support"
_SEEDS = {
    2500: "375a230f6de4d6cbbb1d1ef482839e6a599cc78d3e089909ea1ad2e63b050b19",
    10000: "b8d33f91fc063ccc2a4fba305f1a05b5c813c30cec463c5c63a87669f0db37f6",
    40000: "97e906c70234961b5ada1dbf626576971acb7480bd649ac770a1d14d25c38dc7",
}


def _grid(opening: str, count: int) -> list[str]:
    start = date.fromisoformat(opening)
    return [(start + timedelta(days=i)).isoformat() for i in range(count + 1)]


def _target(text: str) -> float | str:
    return float(text) if math.isfinite(float(text)) else text


def _case(
    name: str,
    width: int,
    cash: float,
    grid: list[str],
    values: list[float],
    dates: list[str],
    sharpe: list[Any],
    volatility: list[Any],
) -> dict[str, Any]:
    if not len(dates) == len(sharpe) == len(volatility) == max(0, len(values) + 1 - width):
        raise ValueError(f"{name}: incomplete reference")
    if dates != grid[width:]:
        raise ValueError(f"{name}: unexpected closing dates")
    return {
        "name": name,
        "width": width,
        "cash": cash,
        "grid": grid,
        "series": [values],
        "labels": ["X"],
        "frequency": "daily",
        "ticker": 0,
        "dates": dates,
        "sharpe": sharpe,
        "volatility": volatility,
    }


def _seed_cases() -> Iterator[dict[str, Any]]:
    words = [line for i in (1, 2) for line in (_SUPPORT / f"seed17_{i}.hex").read_text().splitlines()]
    targets = [
        line.split(",") for i in range(1, 5) for line in (_SUPPORT / f"daily_w63_{i}.csv").read_text().splitlines()
    ]
    if len(words) != 40000 or len(targets) != 39938:
        raise ValueError("incomplete seed17 worksheet")
    values = [struct.unpack(">d", bytes.fromhex(word))[0] for word in words]
    ratios, vol = zip(*targets, strict=True)
    grid = _grid("2020-01-01", 40000)
    for n, digest in _SEEDS.items():
        if hashlib.sha256(("\n".join(words[:n]) + "\n").encode()).hexdigest() != digest:
            raise ValueError("return input changed")
        yield _case(
            f"seed17_{n}",
            63,
            0.02,
            grid[: n + 1],
            values[:n],
            grid[63 : n + 1],
            list(map(float, ratios[: n - 62])),
            list(map(float, vol[: n - 62])),
        )


def _eviction_cases() -> Iterator[dict[str, Any]]:
    with (_SUPPORT / "eviction.csv").open() as source:
        for row in csv.DictReader(source):
            xs = list(map(float, row["returns"].split("|")))
            yield _case(
                row["case"],
                int(row["width"]),
                float(row["cash"]),
                _grid(row["opening"], len(xs)),
                xs,
                row["dates"].split("|"),
                list(map(_target, row["sharpe"].split("|"))),
                list(map(_target, row["volatility"].split("|"))),
            )


def frozen_columns(file: str) -> list[list[float]]:
    """Decode both independent columns, preserving signed zero and adjacent words."""
    with (_DATA / file).open() as stream:
        left, right = zip(*csv.reader(stream), strict=True)
    return [[struct.unpack(">d", bytes.fromhex(word))[0] for word in col] for col in (left, right)]


def _legacy_case(name: str) -> dict[str, Any]:
    def columns(file: str) -> list[list[float]]:
        with (_DATA / file).open() as stream:
            return [list(map(float, col)) for col in zip(*csv.reader(stream), strict=True)]

    if name == "price_10000":
        cols = columns("rolling_prices.csv")
        grid = _grid("2000-01-01", 9999)
        sharpe, vol = columns("rolling_price_targets.csv")
        if len(cols) != 2 or len(cols[0]) != 10000 or len(sharpe) != 9937:
            raise ValueError("invalid price benchmark shape")
        return {
            "name": name,
            "width": 63,
            "cash": 0.02,
            "grid": grid,
            "series": cols,
            "labels": ["ASSET", "BENCH"],
            "frequency": "daily",
            "ticker": 0,
            "dates": grid[63:],
            "sharpe": sharpe,
            "volatility": vol,
            "price_return_hashes": [
                "e4004b75a5a45e7017f4e566eda222ba3323cf4e2d27476e54ee470a6b4c9af1",
                "7015528fe78cbb7bb23fb081173d18f2885b3cb9b7054a9e11c3f440003741d3",
            ],
        }
    if name != "w60_252":
        raise ValueError("unknown legacy case")
    grid = _grid("2024-12-31", 252)
    xs, benchmark = frozen_columns("w60_inputs.csv")
    c = _case(name, 60, 0.02, grid, xs, grid[60:], *columns("rolling_w60.csv"))
    return {**c, "series": [xs, benchmark], "labels": ["bench", "benchmark"]}


def _overlay(data: dict[str, dict[str, Any]], file: str, sizes: dict[str, int]) -> None:
    seen: dict[str, set[int]] = {name: set() for name in sizes}
    for name in sizes:
        data[name]["sharpe_v2"] = data[name]["sharpe"].copy()
    with (_DATA / file).open() as stream:
        for key, index, original, corrected in csv.reader(stream):
            name = "seed17_40000" if key == "seed17" else key
            if name not in seen:
                raise ValueError(f"unregistered V2 case {name}")
            i = int(index)
            if i in seen[name] or not 0 <= i < len(data[name]["sharpe"]):
                raise ValueError(f"invalid V2 row {name} {i}")
            if struct.pack(">d", data[name]["sharpe"][i]).hex() != original or original == corrected:
                raise ValueError(f"changed original V2 target {name} {i}")
            data[name]["sharpe_v2"][i] = struct.unpack(">d", bytes.fromhex(corrected))[0]
            seen[name].add(i)
    if {name: len(indices) for name, indices in seen.items()} != sizes:
        raise ValueError("incomplete V2 corrections")


def numerical_cases() -> dict[str, dict[str, Any]]:
    """Return the verified fixture family shared by rolling tests and benchmarks."""
    manifest = json.loads((_DATA / "risk_v2_manifest.json").read_bytes())
    if manifest["version"] != 2:
        raise ValueError("unrecognized risk fixture version")
    for file in ("w60_inputs.csv", "price_returns.csv", "risk_v2_changes.csv", "risk_v2_seed_changes.csv"):
        if hashlib.sha256((_DATA / file).read_bytes()).hexdigest() != manifest["sha256"][file]:
            raise ValueError(f"changed V2 input {file}")
    for file in ("rolling_prices.csv", "rolling_price_targets.csv", "rolling_w60.csv"):
        if hashlib.sha256((_DATA / file).read_bytes()).hexdigest() != manifest["legacy_sha256"][file]:
            raise ValueError(f"changed historical input {file}")
    rows = list(_eviction_cases())
    if len(rows) != 68:
        raise ValueError("eviction worksheet changed")
    data: dict[str, dict[str, Any]] = {r["name"]: r for r in [*rows, *_seed_cases()]}
    pair = data["w4_pair"]
    data["active"] = {
        **data["w4_alone"],
        "name": "active",
        "labels": ["BENCH", "µ-growth"],
        "grid": pair["grid"],
        "series": [pair["series"][0], [None, *data["w4_alone"]["series"][0]]],
        "ticker": 1,
    }
    data["overlong"] = {**pair, "name": "overlong", "width": 6, "dates": [], "sharpe": [], "volatility": []}
    for key, attrs in {
        "zero_window": {"width": 0, "error": "rolling window"},
        "missing_frequency": {"frequency": None, "error": "frequency"},
        "invalid_ticker": {"ticker": 1, "error": "ticker"},
        "invalid_cash": {"cash": -1.0, "error": "annual-effective cash"},
        "missing_cash": {"error": "missing"},
        "duplicate_date": {"grid": [pair["grid"][0], pair["grid"][1], *pair["grid"][1:-1]], "error": "date"},
        "interior_wipeout": {"series": [[0.0, -1.0, 0.0, 0.0, 0.0]], "error": "wipeout"},
        "nonfinite": {"series": [[0.0, "nan", 0.0, 0.0, 0.0]], "error": "finite"},
    }.items():
        data[key] = {**pair, **attrs, "name": key, "dates": [], "sharpe": [], "volatility": []}
    for name in ("price_10000", "w60_252"):
        data[name] = _legacy_case(name)
    _overlay(data, "risk_v2_changes.csv", {"price_10000": 1040, "w60_252": 46})
    _overlay(data, "risk_v2_seed_changes.csv", {"seed17_40000": 4173, "w4_cash": 5, "w63_cash": 5})
    for name, count in (("seed17_2500", 264), ("seed17_10000", 1076)):
        row = data[name]
        row["sharpe_v2"] = data["seed17_40000"]["sharpe_v2"][: len(row["sharpe"])]
        if sum(x != y for x, y in zip(row["sharpe"], row["sharpe_v2"], strict=True)) != count:
            raise ValueError(f"incomplete V2 prefix {name}")
    return data


def prepare_panel(performance: Any, case: dict[str, Any]) -> Callable[[], Any]:
    """Build a Performance constructor closure from a test case dict."""
    prices = "price_return_hashes" in case
    grid = case["grid"]
    data = dict(zip(case["labels"], case["series"], strict=True))
    frame = pd.DataFrame(data, index=grid if prices else grid[1:], dtype=float)
    if prices:
        return lambda: performance(frame, frequency="daily", benchmark_ticker="BENCH")
    benchmark = "benchmark" if case.get("name") == "w60_252" else None
    return lambda: performance.from_returns(
        frame, initial_date=grid[0], frequency=case["frequency"], benchmark_ticker=benchmark
    )


def check_series(series: Any, case: dict[str, Any], metric: str) -> None:
    """Assert that a rolling output matches metric, dates, and exact limits."""
    label, dates, xs = series.value_column, list(map(str, series.dates)), series.values.tolist()
    if label != metric or dates != case["dates"] or len(xs) != len(case[metric]):
        raise ValueError("wrong metric, dates or result length")
    v2 = case.get("sharpe_v2") if metric == "sharpe" else None
    if v2 is not None and len(v2) != len(xs):
        raise ValueError("wrong V2 target length")
    for i, (x, y) in enumerate(zip(xs, case[metric], strict=True)):
        if not matches(x, y, case["name"], metric) or (v2 is not None and not matches(x, v2[i], case["name"], metric)):
            expected = y if v2 is None else (y, v2[i])
            raise ValueError(f"{case['name']} {metric} {dates[i]}: {x} vs {expected}")


def matches(actual: Any, expected: Any, case: str, metric: str, *, legacy_relative: bool | str = False) -> bool:
    """Compare one output using exact integer-ratio limits and classes."""
    if isinstance(actual, bool) or not isinstance(actual, (float, int)):
        return False
    actual_f, expected_f = float(actual), float(expected)
    if math.isnan(expected_f):
        return math.isnan(actual_f)
    if not math.isfinite(expected_f) or abs(expected_f) < sys.float_info.min:
        return struct.pack(">d", actual_f) == struct.pack(">d", expected_f)
    if not math.isfinite(actual_f) or abs(actual_f) < sys.float_info.min or (actual_f < 0) != (expected_f < 0):
        return False
    return _normal_matches(actual_f, expected_f, case == "w3_tiny" and metric == "sharpe", legacy_relative)


def _normal_matches(actual: float, expected: float, tiny: bool, legacy_relative: bool | str) -> bool:
    x, dx = actual.as_integer_ratio()
    y, dy = expected.as_integer_ratio()
    delta = abs(x * dy - y * dx)
    target, denominator = abs(y) * dx, dx * dy
    if legacy_relative == "strict" and delta * 10**12 >= target:
        return False
    if legacy_relative is True and delta * 10**12 > target:
        return False
    if tiny and delta * 10**32 > 2 * denominator:
        return False
    if abs(expected) < 1e-12 or abs(expected) > 1e16:
        return delta * 10**15 < 4 * target
    if abs(expected) < 0.01:
        return delta * 10**14 < 3 * denominator
    return delta * 10**12 < denominator
