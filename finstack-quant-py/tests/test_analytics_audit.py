"""Regression coverage for analytics economics and Python boundary validation."""

from datetime import date, timedelta
import json
import math
import pickle

import numpy as np
import pandas as pd
import pytest

from finstack_quant.analytics import (
    AnalyticsError,
    MultiFactorResult,
    Performance,
    max_drawdown,
    multi_factor_greeks,
    sharpe,
    sortino,
    volatility,
)
from tests.analytics_helpers import opening_date


def dates(n: int) -> list[date]:
    return [date(2024, 1, 1) + timedelta(days=i) for i in range(n)]


def panel(values: list[float], frequency: str = "daily") -> Performance:
    grid = dates(len(values))
    return Performance.from_returns(
        pd.DataFrame({"A": values}, index=grid),
        initial_date=opening_date(grid),
        frequency=frequency,
        benchmark_ticker="A",
    )


def test_empirical_tail_mass_is_preserved_in_metrics_and_summary() -> None:
    values = [-0.2] + [0.0] * 99
    perf = panel(values)
    assert perf.expected_shortfall(0.95)["A"] == pytest.approx(-0.04)
    assert perf.to_pandas(risk_free_rate=0.0, mar=0.0, omega_threshold=0.0, confidence=0.95).loc[
        "A", "expected_shortfall"
    ] == pytest.approx(-0.04)
    values[1] = 0.25
    assert panel(values).cdar(0.95)["A"] == pytest.approx(-0.04)
    assert panel([-0.2, -0.1, 0.1, 0.2]).expected_shortfall(0.625)["A"] == pytest.approx(-0.16666666666666666)


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -math.inf])
def test_invalid_scalar_inputs_raise_validation_errors(invalid: float) -> None:
    for call in (
        lambda: max_drawdown([invalid, -0.2]),
        lambda: sortino([invalid, 0.01], 0.0, 252.0),
        lambda: sortino([0.0, 0.0], invalid, 252.0),
        lambda: sharpe([0.0, 0.0], invalid, 252.0),
    ):
        with pytest.raises(AnalyticsError):
            call()


def test_singleton_sharpe_agrees_with_panel_and_rolling() -> None:
    assert math.isnan(sharpe([0.01], 0.0, 252.0))
    assert math.isnan(sortino([0.01], 0.0, 252.0))
    assert math.isnan(panel([0.01]).sharpe(risk_free_rate=0.0)["A"])
    assert all(math.isnan(v) for v in panel([0.01, 0.02]).rolling_sharpe(0, window=1, risk_free_rate=0.0).values)


@pytest.mark.parametrize(
    ("values", "expected", "tolerance"),
    [
        ([0.01, -0.01, 1e-20], 5.291502622129181e-18, 2e-32),
        ([-0.01, 0.01, -1e-20], -5.291502622129181e-18, 2e-32),
        ([0.01, -0.01, 0.0], 0.0, 0.0),
        ([0.0, 5e-324], 11.224972160321824, 4e-14),
        ([0.0, -5e-324], -11.224972160321824, 4e-14),
    ],
)
def test_sharpe_small_rewards_keep_the_close_label(values: list[float], expected: float, tolerance: float) -> None:
    # Decimal worksheet, exact binary64 observations, sample SD, 252 periods.
    grid = [date(2025, 1, 2), date(2025, 1, 3), date(2025, 1, 6)]
    perf = Performance.from_returns(
        pd.DataFrame({"A": values}, index=grid[-len(values) :]),
        initial_date=date(2024, 12, 31),
        frequency="daily",
        benchmark_ticker="A",
    )
    assert sharpe(values, 0.0, 252.0) == pytest.approx(expected, abs=tolerance, rel=0.0)
    assert perf.sharpe(0.0)["A"] == pytest.approx(expected, abs=tolerance, rel=0.0)
    rolling = perf.rolling_sharpe(0, window=len(values), risk_free_rate=0.0)
    assert rolling.dates == [date(2025, 1, 6)]
    assert rolling.values == pytest.approx([expected], abs=tolerance, rel=0.0)


@pytest.mark.parametrize("values", [[0.0, 5e-324], [0.0, -5e-324]])
def test_subnormal_annualized_volatility_is_eleven_units(values: list[float]) -> None:
    # Rounding sqrt(126) times one least-positive subnormal gives 11 units.
    perf = panel(values)
    assert volatility(values, 252.0) == 5.4e-323
    assert perf.volatility(True)["A"] == 5.4e-323
    assert perf.rolling_volatility(0, 2).values[0] == 5.4e-323


def test_rolling_sharpe_keeps_signed_infinities_and_undefined_windows() -> None:
    assert panel([0.01, 0.01]).rolling_sharpe(0, 2, 0.0).values[0] == math.inf
    assert panel([-0.01, -0.01]).rolling_sharpe(0, 2, 0.0).values[0] == -math.inf
    assert math.isnan(panel([0.0, 0.0]).rolling_sharpe(0, 2, 0.0).values[0])


def test_zero_drawdown_ratios_distinguish_undefined_and_infinite() -> None:
    for metric, args in (("calmar", ()), ("martin_ratio", (0.0,))):
        assert math.isnan(getattr(panel([0.0, 0.0, 0.0]), metric)(*args)["A"])
        ratio = getattr(panel([0.01, 0.01, 0.01]), metric)(*args)["A"]
        assert ratio == math.inf


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -math.inf])
def test_drawdown_and_benchmark_ratios_reject_invalid_cash_rates(invalid: float) -> None:
    perf = panel([-0.01, 0.0, 0.02])
    for metric, args in (
        ("sterling_ratio", (invalid, 5)),
        ("burke_ratio", (invalid,)),
        ("pain_ratio", (invalid,)),
        ("treynor", (invalid,)),
    ):
        with pytest.raises(AnalyticsError):
            getattr(perf, metric)(*args)


def test_extreme_wealth_preserves_annualized_growth_and_relative_drawdowns() -> None:
    for grid, values, expected in (
        ([date(year, 1, 1) for year in range(2001, 2021)], [-0.9] * 20, -0.8998422723804015),
        ([date(2021, 1, 1), date(2022, 1, 1)], [1e200] * 2, 5.326012590769781e199),
    ):
        perf = Performance.from_returns(
            pd.DataFrame({"A": values}, index=grid),
            initial_date=date(grid[0].year - 1, 1, 1),
            frequency="annual",
            benchmark_ticker="A",
        )
        result = perf.cagr()["A"]
        assert math.isfinite(result)
        assert result == pytest.approx(expected, rel=1e-12)

    for values in ([-0.9] * 20, [1e300] * 4):
        grid = dates(len(values))
        perf = Performance.from_returns(
            pd.DataFrame({"BENCH": values, "A": values}, index=grid),
            initial_date=opening_date(grid),
            frequency="daily",
            benchmark_ticker="BENCH",
        )
        assert all(value == 0.0 for series in perf.cumulative_returns_outperformance() for value in series)

    perf = panel([1e300, 1e300, -0.5, 0.0])
    assert perf.get_drawdown_series()[0] == pytest.approx([0.0, 0.0, -0.5, -0.5])
    assert perf.max_drawdown()["A"] == pytest.approx(-0.5)
    assert perf.drawdown_details(0, n=5)[0].max_drawdown == pytest.approx(-0.5)
    assert panel([1e-18, 1e-18]).cumulative_returns()[0][-1] == pytest.approx(2e-18, rel=1e-12, abs=0.0)
    near_wipeout = -0.9999999999999999
    mean = panel([near_wipeout] + [0.0] * 7).geometric_mean()["A"]
    assert mean > -1.0
    assert mean == pytest.approx(-0.9898684409792889, abs=1e-12)


def test_lookback_returns_accepts_maximum_calendar_date() -> None:
    perf = Performance(
        pd.DataFrame({"A": [100.0, 110.0]}, index=[date(9999, 12, 30), date.max]),
        frequency="daily",
        benchmark_ticker="A",
    )
    lookback = perf.lookback_returns(date.max)
    for values in (lookback.mtd, lookback.qtd, lookback.ytd, lookback.fytd):
        assert values[0] == pytest.approx(0.1)


def test_rolling_returns_preserve_tiny_windows_after_positive_outlier() -> None:
    values = [0.1, 1e-18, -1e-18, 1e-18, -1e-18]
    for window in (1, 3):
        rolling = panel(values).rolling_returns(0, window)
        assert rolling.dates == dates(len(values))[window - 1 :]
        # Decimal gross products for the one- and three-session windows.
        expected = {1: [0.1, 1e-18, -1e-18, 1e-18, -1e-18], 3: [0.1, 1e-18, -1e-18]}
        assert rolling.values == pytest.approx(expected[window], rel=1e-12, abs=0.0)


def test_multi_factor_extremes_return_finite_statistics_or_analytics_error() -> None:
    factors = [[-0.2, -0.1, 0.0, 0.1, 0.2]]
    # OLS on the symmetric sample gives zero slope and a mean of
    # 2.2e200. Preserve the 1e-12 scale-relative slope tolerance in raw units.
    fit = panel([3e200, 1e200, 3e200, 1e200, 3e200]).multi_factor_greeks(0, factors, risk_free_rate=0.0)
    assert fit.alpha == pytest.approx(5.544e202, rel=1e-12)
    assert abs(fit.betas[0]) < 1e188
    assert fit.r_squared == pytest.approx(0.0, abs=1e-12)
    assert fit.adjusted_r_squared == pytest.approx(-0.3333333333333333, abs=1e-12)
    assert fit.residual_vol == pytest.approx(2.0079840636817814e201, rel=1e-12)

    for values, factor_values in (
        ([1e307] * 5, factors),
        ([2e199, 4e199, 6e199, 8e199, 1e200], [[2e-151, 4e-151, 6e-151, 8e-151, 1e-150]]),
    ):
        with pytest.raises(RuntimeError):
            panel(values).multi_factor_greeks(0, factor_values, risk_free_rate=0.0)


@pytest.mark.parametrize(
    ("values", "expected"),
    [
        (
            [0.1, 1e-12, -1e-12, 1e-12, -1e-12, 1e-12],
            [9.16515138991168e11, 9.16515138991168, -6.48074069840786, 9.16515138991168],
        ),
        (
            [0.1, 1e-18, -1e-18, 1e-18, -1e-18, 1e-18],
            [9.16515138991168e17, 9.16515138991168, -6.48074069840786, 9.16515138991168],
        ),
        ([0.1, 1e-12, 1e-12, -1e-12, 1e-12, -1e-12], [math.inf, 9.16515138991168, 9.16515138991168, -6.48074069840786]),
        ([0.1, 1e-18, 1e-18, -1e-18, 1e-18, -1e-18], [math.inf, 9.16515138991168, 9.16515138991168, -6.48074069840786]),
    ],
)
def test_rolling_sortino_preserves_small_returns_after_positive_outlier(
    values: list[float], expected: list[float]
) -> None:
    # At zero MAR and 252 sessions, a 2:1 split gives sqrt(84),
    # a 1:2 split gives negative sqrt(42) and no loss gives infinity.
    rolling = panel(values).rolling_sortino(0, window=3, mar=0.0)
    assert rolling.dates == dates(6)[2:]
    assert rolling.values == pytest.approx(expected, rel=1e-12, abs=1e-12)


def test_constructors_reject_duplicate_tickers_and_derived_nan() -> None:
    grid = dates(2)
    with pytest.raises(AnalyticsError, match="duplicate ticker"):
        Performance.from_returns(
            pd.DataFrame([[0.01, 0.03], [0.02, 0.04]], columns=["A", "A"], index=grid),
            initial_date=opening_date(grid),
            frequency="daily",
            benchmark_ticker="A",
        )
    with pytest.raises(RuntimeError):
        Performance(
            pd.DataFrame({"A": [1e-300, 1e300]}, index=dates(2)),
            frequency="daily",
            benchmark_ticker="A",
        )


def test_restoration_validates_state_and_rebuilds_caches() -> None:
    perf = panel([-0.2, 0.25, 0.01])
    state = json.loads(perf.to_json())
    assert "drawdowns" not in state
    for key, value in [("drawdowns", [[0.0] * 3]), ("benchmark_idx", 99), ("return_spans", [{"start": 0, "end": 99}])]:
        changed = dict(state)
        changed[key] = value
        with pytest.raises(ValueError, match="invalid Performance JSON"):
            Performance.from_json(json.dumps(changed))
    state["returns"][0][0] = -0.3
    assert Performance.from_json(json.dumps(state)).max_drawdown()["A"] == pytest.approx(-0.3)
    restored = pickle.loads(pickle.dumps(perf))  # noqa: S301 - trusted in-process round trip
    assert restored.max_drawdown()["A"] == pytest.approx(-0.2)


def test_initial_drawdown_and_performance_conventions() -> None:
    perf = Performance(
        pd.DataFrame({"A": [100.0, 90.0, 100.0]}, index=dates(3)),
        frequency="daily",
        benchmark_ticker="A",
    )
    episode = perf.drawdown_details(0, n=5)[0]
    assert episode.start == dates(3)[0]
    assert episode.duration_days == 2
    assert not hasattr(episode, "truncated_at_start")
    assert panel([0.01, -0.02, 0.03, 0.01], "monthly").m_squared(0.12)["A"] == pytest.approx(0.09)
    assert panel([0.02, 0.02, -0.01, 0.0]).period_stats(0, "daily").kelly_risk_fraction == pytest.approx(0.5)


@pytest.mark.parametrize("n", [5, 29, 57, 58])
def test_constant_response_fit_preserves_nan_in_json(n: int) -> None:
    factor = [
        0.0,
        0.001,
        0.002,
        0.003,
        0.004,
        0.005,
        0.006,
        0.007,
        0.008,
        0.009,
        0.01,
        0.011,
        0.012,
        0.013,
        0.014,
        0.015,
        0.016,
        0.017,
        0.018,
        0.019,
        0.02,
        0.021,
        0.022,
        0.023,
        0.024,
        0.025,
        0.026,
        0.027,
        0.028,
        0.029,
        0.03,
        0.031,
        0.032,
        0.033,
        0.034,
        0.035,
        0.036,
        0.037,
        0.038,
        0.039,
        0.04,
        0.041,
        0.042,
        0.043,
        0.044,
        0.045,
        0.046,
        0.047,
        0.048,
        0.049,
        0.05,
        0.051,
        0.052,
        0.053,
        0.054,
        0.055,
        0.056,
        0.057,
    ]
    fit = panel([0.01] * n).multi_factor_greeks(0, [factor[:n]], risk_free_rate=0.0)
    assert math.isnan(fit.r_squared)
    restored = MultiFactorResult.from_json(fit.to_json())
    assert math.isnan(restored.r_squared)
    assert math.isnan(restored.adjusted_r_squared)


def test_summary_reports_compounded_total_return() -> None:
    """+10% then -20% compounds to 1.1 * 0.8 - 1 = -0.12 over the span."""
    summary = panel([0.10, -0.20]).to_pandas(risk_free_rate=0.0, mar=0.0, omega_threshold=0.0, confidence=0.95)
    assert summary.loc["A", "total_return"] == pytest.approx(-0.12, abs=1e-15)
    assert list(summary.columns)[-1] == "total_return"


def test_opposing_returns_leave_a_loss_after_round_trip() -> None:
    """Equal and opposite 2^-55 returns leave wealth one minus 2^-110."""
    perf = panel([-2.7755575615628914e-17, 2.7755575615628914e-17, 0.0])
    for source in (perf, Performance.from_json(perf.to_json())):
        assert source.get_drawdown_series()[0] == [
            -2.7755575615628914e-17,
            -7.703719777548943e-34,
            -7.703719777548943e-34,
        ]
        assert source.drawdown_details("A", n=1)[0].end is None


def test_price_recovery_ends_a_drawdown_and_survives_a_round_trip() -> None:
    prices = [100.0, 96.0, 100.0, 90.0, 100.0, 86.0, 100.0, 105.0]
    perf = Performance(pd.DataFrame({"A": prices}, index=dates(8)), frequency="daily")
    restored = Performance.from_json(perf.to_json())
    for source in (perf, restored, pickle.loads(pickle.dumps(perf))):  # noqa: S301 - trusted in-process round trip
        assert source.get_drawdown_series() == [[-0.04, 0.0, -0.1, 0.0, -0.14, 0.0, 0.0]]
        assert [e.duration_days for e in source.drawdown_details("A", n=9)] == [2, 2, 2]
        assert source.max_drawdown_duration()["A"] == 2
    state = json.loads(perf.to_json())
    assert state["prices"] == [prices]
    state["prices"][0][1] = 97.0
    with pytest.raises(ValueError, match="do not reproduce the stored returns"):
        Performance.from_json(json.dumps(state))


def test_equal_returns_have_period_statistics() -> None:
    for count in (3, 6, 12, 24):
        stats = panel([0.006] * count).period_stats("A", "daily")
        assert (stats.best, stats.worst, stats.avg_return, stats.avg_win) == (0.006,) * 4


@pytest.mark.parametrize("dtype", [np.int64, np.int32, np.uint8])
def test_ticker_index_accepts_numpy_integers(dtype: type[np.integer]) -> None:
    perf = panel([0.01, -0.02, 0.03, 0.01])
    assert perf.get_returns_for_ticker(dtype(0)) == perf.get_returns_for_ticker(0)
    assert perf.period_stats(dtype(0), "daily").n_obs == 4
    with pytest.raises(AnalyticsError, match="ticker_idx 7 is out of range"):
        perf.get_returns_for_ticker(dtype(7))
    for invalid in (np.bool_(False), np.float64(0.0)):
        with pytest.raises(TypeError, match="ticker_idx"):
            perf.get_returns_for_ticker(invalid)


def test_near_collinear_factors_match_the_exact_solution() -> None:
    # Exact rational least squares (Python fractions), rounded once. The two
    # factors differ by about one part in a million.
    first = [0.0009, 0.0125, -0.0093, 0.0099, -0.0026, -0.0026, 0.019, 0.0016, -0.0004, 0.0073, 0.0113, -0.0003]
    second = [
        0.0009000058999999999,
        0.012499990300000001,
        -0.0093000037,
        0.009899995600000001,
        -0.0026000133,
        -0.0026000151,
        0.0189999837,
        0.0015999976000000001,
        -0.0004000017,
        0.0072999968,
        0.0113000007,
        -0.0003000134,
    ]
    response = [0.0001, 0.0072, -0.0016, 0.0016, -0.0029, -0.0094, 0.0075, -0.008, -0.0059, 0.0081, -0.0032, 0.003]
    fit = multi_factor_greeks(response, [first, second], 1.0, "excess")
    assert fit.alpha == pytest.approx(-0.0025160193975761404, rel=1e-8)
    assert fit.betas == pytest.approx([75696.85671539832, -75696.414984164], rel=1e-8)
    assert fit.r_squared == pytest.approx(0.3750105234109469, rel=1e-8)


def test_regression_json_rejects_impossible_statistics() -> None:
    perf = panel([0.01, -0.02, 0.03, 0.01])
    for result, changes in [
        (perf.beta()[0], {"std_err": -1.0}),
        (perf.beta()[0], {"ci_lower": 5.0, "ci_upper": -5.0}),
        (perf.beta()[0], {"confidence_level": 7.0}),
        (perf.greeks(0.02)[0], {"r_squared": 3.0}),
        (perf.rolling_volatility("A", 3), {"values": [-0.5, 0.1]}),
    ]:
        kind = type(result)
        assert kind.from_json(result.to_json()).to_json() == result.to_json()
        with pytest.raises(ValueError, match=kind.__name__):
            kind.from_json(json.dumps({**json.loads(result.to_json()), **changes}))
