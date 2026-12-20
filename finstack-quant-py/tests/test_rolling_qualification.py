"""Direct rolling admission on complete independent worksheets, through the public Analytics API."""

import csv
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import struct

import pandas as pd
import pytest

from finstack_quant.analytics import AnalyticsError, Performance, sharpe
from tests._rolling_helpers import (
    _normal_matches,
    check_series,
    frozen_columns,
    matches,
    numerical_cases,
    prepare_panel,
)

_CASES = numerical_cases()


def test_strict_risk_comparison_vectors() -> None:
    source = Path(__file__).parents[2] / "finstack-quant/test-utils/tests/data/risk_comparisons.json"
    payload = source.read_bytes()
    assert hashlib.sha256(payload).hexdigest() == "5da6ad9dcd0afd58637be527c5e067f70592ce0bdd658c5e30b8b56684a798db"
    corpus = json.loads(payload)
    assert corpus["version"] == 1
    assert len(corpus["cases"]) == len({r["id"] for r in corpus["cases"]}) == 114
    for row in corpus["cases"]:
        actual, expected = (struct.unpack(">d", bytes.fromhex(row[k]))[0] for k in ("actual", "expected"))
        assert row["mode"] in {"standard", "w3_tiny"}
        assert matches(actual, expected, row["mode"], "sharpe") is row["accept"], row["id"]
    for invalid in (None, "nan", "1.0", True):
        assert not matches(invalid, math.nan, "standard", "sharpe")
        assert not matches(invalid, 1.0, "standard", "sharpe")


def test_exact_decimal_limits() -> None:
    # Exact decimal equality cannot be constructed by subtracting two binary64 words.
    assert not _normal_matches(Fraction("1.000000000001"), Fraction("1"), False, False)
    assert not _normal_matches(Fraction("0.00100000000003"), Fraction("0.001"), False, False)
    assert not _normal_matches(Fraction("1.000000000000004e-17"), Fraction("1e-17"), False, False)
    assert _normal_matches(Fraction("1.000000000000002e-17"), Fraction("1e-17"), True, False)
    assert _normal_matches(Fraction("0.001000000000001"), Fraction("0.001"), False, True)
    assert not _normal_matches(Fraction("0.001000000000001"), Fraction("0.001"), False, "strict")


@pytest.mark.parametrize("name", [k for k, v in _CASES.items() if "error" not in v])
def test_complete_dated_outputs_survive_panel_release(name: str) -> None:
    case = _CASES[name]
    panel = prepare_panel(Performance, case)()
    ticker = case["ticker"]
    if name in {"w60_252", "price_10000"}:
        expected = frozen_columns("price_returns.csv") if name == "price_10000" else case["series"]
        for source in (panel, Performance.from_json(panel.to_json())):
            assert source.get_ticker_names() == case["labels"]
            assert source.get_benchmark_idx() == 1
            assert list(map(str, source.get_dates())) == case["grid"][1:]
            for i, column in enumerate(expected):
                actual = source.get_returns_for_ticker(i)
                assert len(actual) == len(column)
                assert struct.pack(f">{len(actual)}d", *actual) == struct.pack(f">{len(column)}d", *column)
            if source is not panel:
                check_series(source.rolling_sharpe(ticker, case["width"], case["cash"]), case, "sharpe")
                check_series(source.rolling_volatility(ticker, case["width"]), case, "volatility")
    ratio = panel.rolling_sharpe(ticker, case["width"], case["cash"])
    volatility = panel.rolling_volatility(ticker, case["width"])
    if name == "active":
        wire = json.loads(panel.to_json())
        assert wire["ticker_names"] == ["BENCH", "µ-growth"]
        assert wire["return_spans"] == [{"start": 0, "end": 5}, {"start": 1, "end": 5}]
    if name == "w3_tiny":
        assert matches(sharpe(case["series"][0], 0.0, 252.0), 5.291502622129181e-18, name, "sharpe")
    del panel
    check_series(ratio, case, "sharpe")
    check_series(volatility, case, "volatility")


def test_frequency_and_terminal_wipeout() -> None:
    # Reference worksheet shared with the Rust Performance controls (90 decimal digits).
    with (Path(__file__).parents[2] / "finstack-quant/analytics/tests/data/rolling_frequency.csv").open() as f:
        rows = list(csv.DictReader(f))
    assert len(rows) == 7
    for row in rows:
        perf = Performance.from_returns(
            pd.DataFrame({"X": [0.0, float(row["returns"])]}, index=[row["first"], row["second"]]),
            initial_date="2024-01-01",
            frequency=row["frequency"],
        )
        ref = {
            "name": "frequency",
            "dates": [row["second"]],
            "sharpe": [float(row["sharpe"])],
            "volatility": [float(row["volatility"])],
        }
        check_series(perf.rolling_sharpe(0, 2, 0.0), ref, "sharpe")
        check_series(perf.rolling_volatility(0, 2), ref, "volatility")


def test_rolling_validation_precedence() -> None:
    panel = prepare_panel(Performance, _CASES["missing_frequency"])()
    for idx, width, message in [(1, 0, "ticker_idx"), (0, 0, "rolling window"), (0, 6, "frequency")]:
        with pytest.raises(AnalyticsError, match=message):
            panel.rolling_sharpe(idx, width, math.nan)
        with pytest.raises(AnalyticsError, match=message):
            panel.rolling_volatility(idx, width)
    valid = prepare_panel(Performance, _CASES["w4_pair"])()
    with pytest.raises(TypeError, match="risk_free_rate"):
        valid.rolling_sharpe(0, 4)
    for cash in (-1.0, -1.25, math.nan, math.inf):
        with pytest.raises(AnalyticsError, match="annual-effective cash"):
            valid.rolling_sharpe(0, 6, cash)
    for name in ("interior_wipeout", "duplicate_date", "nonfinite"):
        with pytest.raises(AnalyticsError, match=_CASES[name]["error"]):
            prepare_panel(Performance, _CASES[name])()
