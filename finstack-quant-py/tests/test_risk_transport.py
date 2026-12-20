"""Separate Python extraction failures from Analytics validation and range errors."""

import json
import math
import struct
from typing import Any

import numpy as np
import pandas as pd
import polars as pl
import pytest

from finstack_quant import analytics as a
from tests._rolling_helpers import matches

_DATES = ["2020-01-02", "2020-01-03", "2020-01-04", "2020-01-05"]
_OPENING = "2020-01-01"
# Independent annual row from finstack-quant/analytics/tests/data/rolling_frequency.csv.
_SHARPE = 0.7071067811865476
_VOL = 0.08838834764831845


def _panel(frequency: str | None = "annual") -> a.Performance:
    frame = pd.DataFrame({"X": [0.0, 0.125]}, index=_DATES[:2])
    return a.Performance.from_returns(frame, initial_date=_OPENING, frequency=frequency)


@pytest.mark.parametrize(
    "xs",
    [
        (0.0, 0.125),
        [0.0, 0.125],
        np.array([0.0, 0.125]),
        np.array([0.0, 1.0, 0.125, -1.0])[::2],
        np.array([0.125, 0.0])[::-1],
        np.array([0.0, 0.125], dtype=np.float32),
        np.ma.array([0.0, 0.125], mask=False),
        pd.Series([0.0, 0.125], dtype="Float64"),
        pl.Series([0.0, 0.125], dtype=pl.Float32),
    ],
)
def test_sequence_extraction(xs: Any) -> None:
    assert struct.pack(">dd", *xs).hex() == "00000000000000003fc0000000000000"
    assert matches(a.sharpe(xs, 0.0, 1.0), _SHARPE, "annual", "sharpe")
    assert matches(a.volatility(xs, 1.0), _VOL, "annual", "volatility")
    assert struct.pack(">dd", *_panel().excess_returns(xs)[0]).hex() == "00000000000000000000000000000000"


def test_float32_widening_and_raw_words() -> None:
    frame = pd.DataFrame(
        {"f32": np.array([0.1, -0.0], dtype=np.float32), "f64": [0.1, 0.10000000000000002]}, index=_DATES[:2]
    )
    panel = a.Performance.from_returns(frame, initial_date=_OPENING)
    assert struct.pack(">dd", *panel.get_returns_for_ticker(0)).hex() == "3fb99999a00000008000000000000000"
    assert struct.pack(">dd", *panel.get_returns_for_ticker(1)).hex() == "3fb999999999999a3fb999999999999b"


@pytest.mark.parametrize(
    ("xs", "error", "cause"),
    [
        ([None, 0.125], TypeError, "returns"),
        ([True, 0.125], TypeError, "returns"),
        (["0", "1"], TypeError, "returns"),
        (np.array([False, True]), TypeError, "numeric dtype"),
        (np.array([[0.0, 0.125]]), TypeError, "1-D"),
        (np.ma.array([0.0, 0.125], mask=[True, False]), ValueError, "masked observations"),
        (pd.Series([pd.NA, 0.125], dtype="Float64"), a.AnalyticsError, "return 0 must be finite"),
        (pl.Series([None, 0.125], dtype=pl.Float64), a.AnalyticsError, "return 0 must be finite"),
        ([math.nan, 0.125], a.AnalyticsError, "return 0 must be finite"),
        ([math.inf, 0.125], a.AnalyticsError, "return 0 must be finite"),
        ([-math.inf, 0.125], a.AnalyticsError, "return 0 must be finite"),
        ([-1.0, 0.125], a.AnalyticsError, "return 0 must be finite"),
    ],
)
def test_invalid_sequence(xs: Any, error: type[Exception], cause: str) -> None:
    with pytest.raises(error, match=cause):
        a.sharpe(xs, 0.0, 1.0)
    with pytest.raises(error, match=cause):
        a.volatility(xs, 1.0)


@pytest.mark.parametrize("format_name", ["pandas", "polars"])
def test_ragged_labels_cash_grid_and_restore(format_name: str) -> None:
    data = {"µ-growth": [None, -0.0, 0.125, None], "0": [0.0, 0.125, None, None]}
    if format_name == "pandas":
        frame = pd.DataFrame(data, index=_DATES, dtype="Float64")
        panel = a.Performance.from_returns(frame, initial_date=_OPENING, frequency="annual", benchmark_ticker="0")
    else:
        frame = pl.DataFrame({"when": _DATES, **data})
        panel = a.Performance.from_returns(
            frame, initial_date=_OPENING, frequency="annual", benchmark_ticker="0", date_col="when"
        )
    for source in (panel, a.Performance.from_json(panel.to_json())):
        assert source.get_ticker_names() == ["µ-growth", "0"]
        assert source.get_benchmark_idx() == source.get_ticker_index("0") == 1
        assert source.get_ticker_index("µ-growth") == 0
        assert list(map(str, source.get_dates())) == _DATES
        assert json.loads(source.to_json())["return_spans"] == [{"start": 1, "end": 3}, {"start": 0, "end": 2}]
        assert struct.pack(">dd", *source.get_returns_for_ticker(0)).hex() == "80000000000000003fc0000000000000"
        assert struct.pack(">dd", *source.get_returns_for_ticker("0")).hex() == "00000000000000003fc0000000000000"
        first, second = source.excess_returns([0.125, 0.0, 0.125, 0.25])
        assert struct.pack(">dd", *first).hex() == "80000000000000000000000000000000"
        assert struct.pack(">dd", *second).hex() == "bfc00000000000003fc0000000000000"
        for ticker, date in ((0, _DATES[2]), ("µ-growth", _DATES[2]), ("0", _DATES[1]), (1, _DATES[1])):
            ratio = source.rolling_sharpe(ticker, 2, 0.0)
            risk = source.rolling_volatility(ticker, 2)
            assert list(map(str, ratio.dates)) == list(map(str, risk.dates)) == [date]
            assert matches(ratio.values.item(), _SHARPE, "annual", "sharpe")
            assert matches(risk.values.item(), _VOL, "annual", "volatility")
        with pytest.raises(a.AnalyticsError, match='"<rf>" at row 2'):
            source.excess_returns([-1.0, 0.0])
        with pytest.raises(a.AnalyticsError, match="annual-effective cash"):
            source.excess_returns([0.0, 0.0, 0.0, -1.0])
        with pytest.raises(KeyError, match="missing"):
            source.rolling_sharpe("missing", 0, -1.0)


@pytest.mark.parametrize("index", [-0.0, 0.5, True, False])
def test_noninteger_arguments(index: Any) -> None:
    panel = _panel()
    with pytest.raises(TypeError, match="ticker_idx"):
        panel.rolling_sharpe(index, 0, -1.0)
    with pytest.raises(TypeError, match="integer"):
        panel.rolling_volatility(0, index)


@pytest.mark.parametrize("index", [2**32 - 1, 2**32, 2**53 - 1, 2**53])
def test_native_usize_arguments(index: int) -> None:
    panel = _panel()
    with pytest.raises(a.AnalyticsError, match=f"ticker_idx {index}"):
        panel.rolling_sharpe(index, 0, -1.0)
    with pytest.raises(a.AnalyticsError, match=f"ticker_idx {index}"):
        panel.rolling_volatility(index, 0)
    with pytest.raises(a.AnalyticsError, match="annual-effective cash"):
        panel.rolling_sharpe(0, index, -1.0)
    for series in (panel.rolling_sharpe(0, index, 0.0), panel.rolling_volatility(0, index)):
        assert series.dates == []
        assert series.values.size == 0


def test_python_conversion_and_required_arguments() -> None:
    panel = _panel()
    with pytest.raises(a.AnalyticsError, match="ticker_idx -1"):
        panel.rolling_sharpe(-1, 0, math.nan)
    with pytest.raises(OverflowError, match="negative"):
        panel.rolling_volatility(0, -1)
    with pytest.raises(OverflowError, match="too big"):
        panel.rolling_sharpe(0, 2**64, -1.0)
    with pytest.raises(TypeError, match="integer"):
        panel.rolling_sharpe(0, True, -1.0)
    with pytest.raises(TypeError, match="numeric"):
        panel.sharpe(True)
    with pytest.raises(TypeError, match="risk_free_rate"):
        a.sharpe([0.0, 0.125])
    with pytest.raises(TypeError, match="periods_per_year"):
        a.volatility([0.0, 0.125])
    with pytest.raises(TypeError, match="initial_date"):
        a.Performance.from_returns(pd.DataFrame({"X": [0.0, 0.125]}, index=_DATES[:2]))


@pytest.mark.parametrize("factor", [0.0, -1.0, math.nan, math.inf, -math.inf])
def test_domain_precedence(factor: float) -> None:
    with pytest.raises(a.AnalyticsError, match="observation frequency"):
        a.sharpe([math.nan], 0.0, factor)
    with pytest.raises(a.AnalyticsError, match="observation frequency"):
        a.volatility([math.nan], factor)
    no_frequency = _panel(None)
    with pytest.raises(a.AnalyticsError, match="frequency"):
        no_frequency.volatility(True)
    assert matches(no_frequency.volatility(False).to_numpy().item(), _VOL, "annual", "volatility")
    with pytest.raises(a.AnalyticsError, match="frequency"):
        no_frequency.excess_returns([-1.0])
    for cash in (-1.0, -1.25, math.nan, math.inf, -math.inf):
        with pytest.raises(a.AnalyticsError, match="annual-effective cash"):
            a.sharpe([math.nan], cash, factor)
        with pytest.raises(a.AnalyticsError, match="annual-effective cash"):
            no_frequency.sharpe(cash)


def test_derived_validation() -> None:
    panel = _panel()
    for confidence in (0.5, 1.0, math.nan, math.inf):
        with pytest.raises(a.AnalyticsError, match="confidence"):
            panel.modified_sharpe(0.0, confidence)
        with pytest.raises(a.AnalyticsError, match="annual-effective cash"):
            panel.modified_sharpe(-1.0, confidence)
    with pytest.raises(a.AnalyticsError, match="benchmark ticker"):
        panel.treynor(0.0)
    with pytest.raises(a.AnalyticsError, match="total responses require"):
        a.multi_factor_greeks([0.0, 0.125], [[0.0, 0.125]], 1.0, "total")
    with pytest.raises(a.AnalyticsError, match="excess responses do not accept"):
        a.multi_factor_greeks([0.0, 0.125], [[0.0, 0.125]], 1.0, "excess", 0.02)


@pytest.mark.parametrize("price", [0.0, -1.0, math.nan, math.inf, -math.inf])
def test_price_validation_and_valid_terminal(price: float) -> None:
    prices = pd.DataFrame({"µ": [2.0, price, 1.0, 0.0], "BENCH": [1.0] * 4}, index=_DATES)
    with pytest.raises(a.AnalyticsError, match='"µ" at row 1: price must be finite and positive'):
        a.Performance(prices, benchmark_ticker="BENCH")
    valid = pd.DataFrame({"µ": [2.0, 2.0, 1.0, 0.0], "BENCH": [1.0] * 4}, index=_DATES)
    panel = a.Performance(valid, benchmark_ticker="BENCH")
    assert panel.get_returns_for_ticker("µ") == [0.0, -0.5, -1.0]


def test_table_validation() -> None:
    for dates, cause in ((_DATES[:2][::-1], "dates not strictly ascending"), ([_DATES[0]] * 2, "duplicate date")):
        with pytest.raises(a.AnalyticsError, match=f'"<panel>" at row 2: {cause}'):
            a.Performance.from_returns(pd.DataFrame({"X": [0.0, 0.125]}, index=dates), initial_date=_OPENING)
    with pytest.raises(a.AnalyticsError, match='"<panel>" at row 1: duplicate date'):
        a.Performance.from_returns(pd.DataFrame({"X": [0.0, 0.125]}, index=_DATES[:2]), initial_date=_DATES[0])
    with pytest.raises(a.AnalyticsError, match='"µ" at row 0: return column has no observations'):
        a.Performance.from_returns(pd.DataFrame({"µ": [None] * 4}, index=_DATES, dtype=float), initial_date=_OPENING)
    for invalid in (pd.NA, -1.0, -1.125, math.inf):
        frame = pd.DataFrame({"µ": [0.0, invalid, 0.125, 0.0]}, index=_DATES, dtype="Float64")
        with pytest.raises(a.AnalyticsError, match='"µ" at row 1: returns must be finite'):
            a.Performance.from_returns(frame, initial_date=_OPENING)


def test_last_column_failure_and_terminal_loss() -> None:
    frame = pd.DataFrame({f"T{i}": [0.0, 0.125, 0.0, 0.125] for i in range(3000)}, index=_DATES)
    frame["T2999"] = [0.0, 0.0, -1.0, 0.0]
    with pytest.raises(a.AnalyticsError, match=r'"T2999" at row 2: .*wipeout'):
        a.Performance.from_returns(frame, initial_date=_OPENING, frequency="annual")
    frame["T2999"] = [0.0, 0.0, 0.0, 5e-324]
    tiny = a.Performance.from_returns(frame, initial_date=_OPENING, frequency="annual")
    with pytest.raises(RuntimeError, match="sample projection outside the finite nonzero binary64 range"):
        tiny.volatility(True)
    assert tiny.sharpe(0.0).to_numpy()[-1] == 0.5
    frame["T2999"] = [0.0, 0.0, 0.0, -1.0]
    valid = a.Performance.from_returns(frame, initial_date=_OPENING, frequency="annual")
    assert valid.get_returns_for_ticker(2999) == [0.0, 0.0, 0.0, -1.0]
    # Exact four-observation single-loss control, mean -1/4 and sample variance 1/4.
    assert valid.sharpe(0.0).to_numpy()[-1] == -0.5
    assert valid.volatility(True).to_numpy()[-1] == 0.5


def test_invalid_wire_does_not_become_a_financial_result() -> None:
    for invalid in ("null", '"nan"', "NaN", "Infinity", "-Infinity"):
        with pytest.raises(ValueError, match="invalid Performance JSON"):
            a.Performance.from_json(_panel().to_json().replace("0.125", invalid))
    for field, invalid, cause in (
        ("returns", [[0.0, -1.25]], '"X" at row 1'),
        ("return_spans", [{"start": 0, "end": 1}], "return span"),
        ("benchmark_idx", 1, "benchmark index out of range"),
    ):
        document = json.loads(_panel().to_json())
        document[field] = invalid
        with pytest.raises(ValueError, match=cause):
            a.Performance.from_json(json.dumps(document))
