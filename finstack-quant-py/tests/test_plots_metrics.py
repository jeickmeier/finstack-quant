"""Instrument panels must preserve the producer's value, unit family and risk keys."""

from datetime import date
import json

from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import reporting
from finstack_quant.core.market_data import DiscountCurve, MarketContext, PriceCurve
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Bond, CommodityFuture, list_standard_metrics, price_instrument


def _mark(day: str = "2025-01-15", rate: float = 0.04) -> ValuationResult:
    bond = Bond.example()
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f"))
    keys = ["carry_total", "coupon_income", "pull_to_par", "roll_down", "funding_cost"]
    return price_instrument(bond, market, day, metrics=[*keys, "bucketed_dv01", "ytm", "dirty_price_pct"])


def test_history_uses_effective_dates_and_distinguishes_quote_from_rate() -> None:
    marks = [_mark("2025-02-15"), _mark()]
    a, b = Figure().subplots(1, 2)
    assert plots.metric_history(marks, "dirty_price_pct", ax=a) is a
    assert plots.metric_history(marks, "ytm", ax=b) is b
    assert a.yaxis.get_major_formatter().xmax == 100
    assert b.yaxis.get_major_formatter().xmax == 1
    # USNY following cash flows with T+1 FICC settlement. Discount from settlement
    # on ACT/365F and solve the street yield with semiannual ICMA periods.
    np.testing.assert_allclose(a.lines[0].get_ydata(), [101.54746577293058, 101.91537077502936], rtol=0, atol=1e-9)
    np.testing.assert_allclose(b.lines[0].get_ydata(), [0.04044657420023534, 0.0404511901495479], rtol=0, atol=1e-10)
    np.testing.assert_array_equal(
        b.lines[0].get_xdata(), np.array([r.as_of for r in reversed(marks)], dtype="datetime64[D]")
    )
    with pytest.raises(ValueError, match="one mark"):
        plots.metric_history([marks[0], marks[0]], ax=a)
    with pytest.raises(KeyError):
        plots.metric_history(marks, "not_present", ax=a)
    assert len(a.lines) == 1


def test_risk_grid_and_slices_preserve_sparse_cells_and_coordinates() -> None:
    a, b = Figure().subplots(1, 2)
    marks = {(5, 20): _mark(rate=0.05), (-5, 20): _mark(rate=0.03), (5, 10): _mark()}
    reporting.MetricGrid(marks).plot("ytm", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=a)
    matrix = a.images[0].get_array()
    assert matrix.mask[1, 0]
    assert matrix[1, 1] == pytest.approx(0.04044657420023534, abs=1e-10)
    assert matrix[0, 0] == pytest.approx(0.03025903947194286, abs=1e-10)
    assert a.texts[0].get_text() == "3.03%"
    reporting.PriceProfile({5: marks[5, 20], -5: marks[-5, 20]}).plot(metric="ytm", xlabel="Rate (bp)", ax=b)
    np.testing.assert_array_equal(b.lines[0].get_ydata(), matrix[0])
    assert b.yaxis.get_major_formatter().xmax == 1
    with pytest.raises(ValueError, match="valuation date"):
        reporting.MetricGrid({**marks, (0, 20): _mark("2025-01-16")}).plot(xlabel="R", ylabel="S", ax=a)
    with pytest.raises(ValueError, match="finite"):
        reporting.MetricGrid({(0, np.nan): _mark()}).plot(xlabel="R", ylabel="S", ax=a)
    assert len(a.images) == 1


def _reported(measures: dict[str, float], name: str = "USD-notes") -> ValuationResult:
    # Hand-authored wire inputs for display tests. Deserialization uses the public validator.
    return ValuationResult.from_json(
        json.dumps({
            "schema_version": 1,
            "instrument_id": name,
            "as_of": "2025-01-15",
            "value": {"amount": "100", "currency": "USD"},
            "measures": measures,
            "meta": {
                "numeric_mode": "f64",
                "rounding": {
                    "ingest_scale_by_currency": {},
                    "output_scale_by_currency": {},
                    "tolerances": {"generic_epsilon": 1e-10},
                    "version": 1,
                },
            },
        })
    )


def test_raw_unit_requires_user_convention_for_comparison() -> None:
    key = "breakeven"
    first = _reported({key: 5.0})
    second = _reported({key: 5.0}, "second")
    a, b = Figure().subplots(1, 2)
    plots.metric_comparison([first], key, ax=a)
    assert "unit unspecified" in a.get_ylabel()
    with pytest.raises(ValueError, match="unit"):
        plots.metric_comparison([first, second], key, ax=b)
    assert not b.has_data()
    plots.metric_comparison([first, second], key, unit="bp", ax=b)
    assert b.get_ylabel() == "bp"
    assert [p.get_height() for p in b.patches] == [5, 5]


def test_all_registered_metric_keys_can_be_displayed_without_unit_inference() -> None:
    """Test transport of every key, including metrics requiring additional pricing inputs."""
    keys = list_standard_metrics()
    assert keys
    ax = Figure().subplots()
    for key in keys:
        result = _reported({key: 5.25})
        units = result.metric_units()
        ax.clear()
        plots.metric_comparison([result], key, ax=ax)
        assert ax.patches[0].get_height() == 5.25, key
        if units[key] == "unknown":
            assert "unspecified" in ax.get_ylabel(), key


def test_bucket_chart_uses_only_composite_rows() -> None:
    mark = _mark()
    ax = mark.plot.metric_buckets("bucketed_dv01", ax=Figure().subplots())
    expected = {" / ".join(parts): v for parts, v in mark.metric_series("bucketed_dv01")}
    actual = {label.get_text(): bar.get_width() for label, bar in zip(ax.get_yticklabels(), ax.patches, strict=True)}
    assert actual == expected
    assert list(map(abs, actual.values())) == sorted(map(abs, expected.values()))
    with pytest.raises(ValueError, match="coordinate"):
        mark.plot.metric_buckets("ytm", ax=ax)


def test_carry_uses_the_reported_total_and_deducts_funding() -> None:
    # Quoted USD amounts. Both reports have $8 coupon, $1 price gain and $2 financing.
    funded = _reported({"coupon_income": 8, "pull_to_par": -0.5, "roll_down": 1.5, "funding_cost": 2, "carry_total": 7})
    ax = funded.plot.carry_bridge(ax=Figure().subplots())
    assert [p.get_height() for p in ax.patches] == [8, -0.5, 1.5, -2, 7]
    assert [p.get_y() for p in ax.patches] == [0, 8, 7.5, 9, 0]
    unsplit = _reported({
        "coupon_income": 8,
        "pull_to_par": 0,
        "roll_down": 1,
        "funding_cost": 2,
        "carry_total": 7,
        "carry_decomposition_degenerate": 1,
    })
    ax = unsplit.plot.carry_bridge(ax=Figure().subplots())
    assert "Unsplit PV change" in [t.get_text() for t in ax.get_xticklabels()]
    assert [p.get_height() for p in ax.patches] == [8, 1, -2, 7]
    assert [p.get_y() for p in ax.patches] == [0, 8, 9, 0]


def test_contract_strip_uses_quotes_instead_of_position_value() -> None:
    future = CommodityFuture.example()
    day = date(2025, 1, 2)
    curve = PriceCurve(
        future.forward_curve_id,
        day,
        [(0, 100.0), (2, 98.0)],
        kind="price",
        day_count="act_365f",
        interp="linear",
        extrapolation="flat",
    )
    mark = price_instrument(future, MarketContext().insert(curve), day, metrics=["futures_price"])
    ax = reporting.FuturesCurve({future.expiry: mark}).plot(label="Iron ore", ax=Figure().subplots())
    assert ax.lines[0].get_ydata()[0] == mark["futures_price"] != mark.price
    assert ax.get_ylabel() == "USD / unit"
    with pytest.raises(ValueError, match="distinct"):
        reporting.FuturesCurve({future.expiry: mark, day: mark}).plot(label="Iron ore", ax=ax)
