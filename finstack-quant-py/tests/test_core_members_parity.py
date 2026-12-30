"""Core handle members bound in both hosts: the Python side of the S20 fixtures.

The WASM facade test ``finstack-quant-wasm/tests/facade/core_members.test.mjs``
asserts the same values for the JavaScript twins. The variance anchors use offline NumPy log returns, sample variances and
Rogers-Satchell ranges. Absolute allowances cover binary64 reduction order.
"""

from __future__ import annotations

import datetime as dt

import pytest

from finstack_quant.core.dates import DayCount, DayCountContext, Tenor
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, VolCube
from finstack_quant.core.math import Compounding
from finstack_quant.core.math.stats import log_returns, realized_variance, realized_variance_ohlc
from finstack_quant.core.types import Bps, Rate

PRICES = [100.0, 101.0, 99.5, 100.2, 102.0]
OPEN = [100.0, 101.0, 99.5, 100.2]
HIGH = [101.5, 102.0, 100.8, 101.0]
LOW = [99.0, 99.2, 98.9, 99.6]
CLOSE = [101.0, 99.5, 100.2, 100.6]


def test_realized_variance_controls_are_explicit() -> None:
    assert realized_variance(PRICES, 252.0) == pytest.approx(0.04341008921510013, rel=1e-13)
    assert realized_variance(PRICES, 52.0) == pytest.approx(0.008957637457084153, rel=1e-13)
    assert realized_variance_ohlc({
        "open": OPEN[1:],
        "high": HIGH[1:],
        "low": LOW[1:],
        "close": CLOSE[1:],
        "method": "yang_zhang",
        "annualization_factor": 252.0,
        "previous_close": CLOSE[0],
    }) == pytest.approx(0.04489594471070698, rel=1e-13)
    assert realized_variance_ohlc({
        "open": OPEN,
        "high": HIGH,
        "low": LOW,
        "close": CLOSE,
        "method": "parkinson",
        "annualization_factor": 252.0,
        "previous_close": None,
    }) == pytest.approx(0.04439216444474536, rel=1e-13)


def test_realized_variance_availability_and_log_domain() -> None:
    assert realized_variance([100.0], 252.0) is None
    assert realized_variance([100.0, 100.0], 252.0) == 0.0
    assert log_returns([1e-300, 1e300]) == pytest.approx([1381.5510557964274])
    with pytest.raises(ValueError, match=r"positive"):
        log_returns([0.0])


def test_rate_family_values_match_wasm() -> None:
    assert Rate("12.5bp").as_decimal == 0.00125
    assert Rate("17.5bp").as_bp == 17.5
    assert Bps(-1995).as_percent == -19.95
    assert Rate(0.0525).to_json() == "0.0525"
    assert Bps(25).to_json() == "25"


def test_day_count_and_tenor_values_match_wasm() -> None:
    assert str(DayCount.from_name(" Act_Act_Isma ")) == "act_act_isma"
    assert str(DayCount.NL_365) == "nl_365"
    tenor = Tenor.parse("3M")
    assert str(tenor.unit) == "M"
    assert tenor.to_days_approx() == 91
    assert Tenor.parse("1M").add_to_date(dt.date(2025, 1, 31), business_day_convention="unadjusted") == dt.date(
        2025, 2, 28
    )
    # Calendar adjustment is an explicit required argument.
    assert Tenor.parse("1M").add_to_date(
        dt.date(2025, 5, 31), "nyse", business_day_convention="modified_following"
    ) == dt.date(2025, 6, 30)
    assert (
        Tenor.parse("6M").to_years_with_context(
            dt.date(2025, 1, 15), day_count=DayCount.ACT_360, business_day_convention="unadjusted"
        )
        == 0.5027777777777778
    )


def test_day_count_context_round_trips_like_wasm() -> None:
    ctx = DayCountContext("nyse", "3M", 252, (dt.date(1970, 1, 11), dt.date(1970, 1, 21)), True)
    assert DayCountContext.from_json(ctx.to_json()) == ctx
    assert "frequency=Tenor.parse('3M')" in repr(ctx)


def test_vol_cube_grid_index_is_checked_by_rust() -> None:
    cube = VolCube.from_json(
        '{"id":"CUBE","expiries":[1.0,2.0],"tenors":[5.0],'
        '"params":[{"alpha":0.02,"beta":0.5,"rho":-0.2,"nu":0.4},'
        '{"alpha":0.03,"beta":0.5,"rho":-0.1,"nu":0.3,"shift":0.01}],'
        '"forwards":[0.03,0.035],"interpolation_mode":"vol"}'
    )
    assert cube.forward_at(1, 0) == 0.035
    with pytest.raises(ValueError, match=r"grid index \(2, 0\) outside shape \(2, 1\)"):
        cube.forward_at(2, 0)
    with pytest.raises(ValueError, match=r"grid index \(0, 1\) outside shape \(2, 1\)"):
        cube.params_at(0, 1)


def test_hazard_curve_json_round_trip() -> None:
    curve = HazardCurve(
        "HZ",
        "2025-01-01",
        [(1.0, 0.02), (5.0, 0.03)],
        recovery_rate=0.4,
        day_count="act_365f",
        issuer="ACME",
        seniority="senior",
        currency="USD",
    )
    assert HazardCurve.from_json(curve.to_json()).to_json() == curve.to_json()
    assert curve.knots == [1.0, 5.0]
    assert curve.hazard_rates == [0.02, 0.03]
    assert curve.day_count == DayCount.ACT_365F
    assert curve.calendar_id is None


def test_realized_variance_includes_the_opening_gap() -> None:
    bars = [110.0] * 3
    for method in ["yang_zhang", "close_to_close"]:
        params = {
            "open": bars,
            "high": bars,
            "low": bars,
            "close": bars,
            "method": method,
            "annualization_factor": 252.0,
            "previous_close": 100.0,
        }
        assert realized_variance_ohlc(params) == pytest.approx(0.7630585514439497, abs=1e-13)
        with pytest.raises(ValueError, match="previous_close"):
            realized_variance_ohlc({**params, "previous_close": None})
    assert (
        realized_variance_ohlc({
            "open": [110.0],
            "high": [110.0],
            "low": [110.0],
            "close": [110.0],
            "method": "yang_zhang",
            "annualization_factor": 252.0,
            "previous_close": 100.0,
        })
        is None
    )


def test_realized_variance_rejects_implicit_or_coerced_controls() -> None:
    params = {
        "open": OPEN,
        "high": HIGH,
        "low": LOW,
        "close": CLOSE,
        "method": "parkinson",
        "annualization_factor": 252.0,
        "previous_close": None,
    }
    with pytest.raises(TypeError):
        realized_variance(PRICES)
    for key in params:
        missing = params.copy()
        del missing[key]
        with pytest.raises(ValueError, match="expected exactly"):
            realized_variance_ohlc(missing)
    with pytest.raises(ValueError, match="expected exactly"):
        realized_variance_ohlc({**params, "frequency": "daily"})
    with pytest.raises(ValueError, match="invalid method"):
        realized_variance_ohlc({**params, "method": "unknown"})
    with pytest.raises(TypeError):
        realized_variance_ohlc({**params, "method": None})
    for invalid in (True, "252", None):
        with pytest.raises(TypeError):
            realized_variance(PRICES, invalid)
        with pytest.raises(TypeError):
            realized_variance_ohlc({**params, "annualization_factor": invalid})
    with pytest.raises(RuntimeError):
        realized_variance([1.0, 1.0001], 5e-324)


def test_compounding_conversions_match_wasm() -> None:
    # Offline Decimal values for 5% over two years.
    for convention, df in [
        (Compounding.simple(), 0.9090909090909091),
        (Compounding.annual(), 0.9070294784580499),
        (Compounding.semi_annual(), 0.905950644799755),
    ]:
        assert convention.df_from_rate(0.05, 2.0) == pytest.approx(df, abs=1e-15)
        assert convention.rate_from_df(df, 2.0) == pytest.approx(0.05, abs=1e-14)
    assert Compounding.semi_annual().convert_rate(0.05, 2.0, Compounding.annual()) == pytest.approx(0.050625, abs=1e-15)
    with pytest.raises(ValueError, match="strictly positive finite t"):
        Compounding.annual().rate_from_df(0.9, 0.0)


def test_compounding_frequency_and_range_errors() -> None:
    # Exact binary64 denominator is 2^-54. The log quote uses offline Decimal.
    simple = Compounding.simple()
    assert simple.df_from_rate(-3.0, 0.3333333333333333) == 18014398509481984.0
    assert simple.convert_rate(-3.0, 0.3333333333333333, "continuous") == pytest.approx(-112.28984325071114, abs=5e-14)
    assert str(Compounding.periodic(4294967295)) == "periodic(4294967295)"
    with pytest.raises(ValueError, match="strictly positive"):
        Compounding.periodic(0)
    with pytest.raises(TypeError):
        Compounding.periodic(2.5)
    for n in (-1, 4294967296):
        with pytest.raises(OverflowError):
            Compounding.periodic(n)
    with pytest.raises(ValueError, match="denominator"):
        simple.df_from_rate(-3.0, 0.33333333333333337)
    with pytest.raises(RuntimeError, match="df_from_rate"):
        Compounding.continuous().df_from_rate(800.0, 1.0)
    with pytest.raises(RuntimeError, match="rate_from_df"):
        simple.rate_from_df(1e150, 1.0)
    with pytest.raises(RuntimeError, match="convert_rate"):
        Compounding.semi_annual().convert_rate(-1.99, 100.0, simple)


def test_discount_forward_endpoint_resolution_and_tail() -> None:
    # CORE-MARKET-01, offline Decimal with exact binary64 factors.
    curve = DiscountCurve(
        "CLOSE",
        "2025-01-01",
        [(0, 1), (1, 0.1), (2, 0.10000000000000002)],
        interp="log_linear",
        extrapolation="error",
        day_count="act_365f",
    )
    assert curve.forward(1.0, 2.0) == pytest.approx(-1.3877787807814454e-16, abs=5e-32)
    with pytest.raises(ValueError, match="minimum knot"):
        curve.df(-0.25)
    with pytest.raises(ValueError, match="maximum knot"):
        curve.forward(1.0, 2.1)
    with pytest.raises(ValueError, match="strictly positive horizon"):
        curve.zero_rate(0.0, "continuous")
    extend = DiscountCurve.flat("EXTEND", "2025-01-01", 0.04, "act_365f")
    assert extend.df(-1.0) == pytest.approx(1.0408107741923882, abs=5e-16)


def test_discount_curve_rate_table_matches_wasm() -> None:
    curve = DiscountCurve.from_zero_rates(
        "USD-OIS", "2025-01-02", [(1.0, 0.04), (5.0, 0.05)], "continuous", "act_365f", "log_linear", "extend"
    )
    table = curve.rate_table([1.0, 5.0], "continuous").to_pandas()
    assert list(table.columns) == ["t", "df", "zero_rate", "forward_rate"]
    assert table["df"].tolist() == pytest.approx([0.9607894391523232, 0.7788007830714049], abs=1e-12)
    assert table["forward_rate"].tolist() == pytest.approx([0.04, 0.0525], abs=1e-12)
    with pytest.raises(ValueError, match="t2 > t1"):
        curve.rate_table([2.0, 1.0], "continuous")
