"""Tests for periodic-return exits on ``Performance``."""

from __future__ import annotations

from datetime import date

import pandas as pd
import pytest

from finstack_quant.analytics import Performance


def _two_month_perf() -> Performance:
    idx = pd.bdate_range("2021-01-01", "2021-02-26")
    rets = pd.DataFrame({"STRAT": [0.001] * len(idx)}, index=idx)
    return Performance.from_returns(rets, initial_date=date(2020, 12, 31))


def test_periodic_monthly_shape_and_columns() -> None:
    panel = _two_month_perf().periodic_returns("monthly")
    assert len(panel) == 1
    assert len(panel[0]) == 2  # Jan + Feb 2021


def test_raw_periodic_returns_are_ticker_major_dated_points() -> None:
    idx = pd.bdate_range("2021-01-01", "2021-02-26")
    rets = pd.DataFrame(
        {
            "STRAT": [0.001] * len(idx),
            "BENCH": [0.002] * len(idx),
        },
        index=idx,
    )
    panel = Performance.from_returns(rets, initial_date=date(2020, 12, 31)).periodic_returns("monthly")

    assert len(panel) == 2
    assert [len(series) for series in panel] == [2, 2]
    for series in panel:
        assert all(isinstance(point[0], date) and isinstance(point[1], float) for point in series)
        assert [point[0] for point in series] == sorted(point[0] for point in series)


def test_periodic_annual_single_year() -> None:
    panel = _two_month_perf().periodic_returns("annual")
    assert len(panel[0]) == 1  # all observations are in 2021


def test_periodic_rejects_unknown_frequency() -> None:
    perf = _two_month_perf()
    with pytest.raises(ValueError, match=r"frequency|monthly|annual"):
        perf.periodic_returns("hourly")


def test_periodic_monthly_reconciles_with_cumulative() -> None:
    perf = _two_month_perf()
    monthly = perf.periodic_returns("monthly")[0]
    total = perf.cumulative_returns()[0][-1]
    # 21 January and 20 February weekday returns of 10 bp,
    # compounded independently in decimal arithmetic.
    assert [value for _, value in monthly] == pytest.approx([0.02121133600540338, 0.020191144860542836], abs=1e-12)
    assert total == pytest.approx(0.041830762023916966, abs=1e-12)
