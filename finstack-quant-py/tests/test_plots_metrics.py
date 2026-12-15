"""Instrument panels must preserve the producer's value, unit family and risk keys."""

from datetime import date
import json

from matplotlib.figure import Figure
import numpy as np
import pytest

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
    np.testing.assert_array_equal(a.lines[0].get_ydata(), [r["dirty_price_pct"] for r in reversed(marks)])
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
    plots.metric_grid(marks, "ytm", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=a)
    matrix = a.images[0].get_array()
    assert matrix.mask[1, 0]
    assert matrix[1, 1] == marks[5, 10]["ytm"]
    assert matrix[0, 0] == marks[-5, 20]["ytm"]
    assert a.texts[0].get_text() == f"{marks[-5, 20]['ytm']:.2%}"
    plots.price_profile({5: marks[5, 20], -5: marks[-5, 20]}, metric="ytm", xlabel="Rate (bp)", ax=b)
    np.testing.assert_array_equal(b.lines[0].get_ydata(), matrix[0])
    assert b.yaxis.get_major_formatter().xmax == 1
    with pytest.raises(ValueError, match="valuation date"):
        plots.metric_grid({**marks, (0, 20): _mark("2025-01-16")}, xlabel="R", ylabel="S", ax=a)
    with pytest.raises(ValueError, match="finite"):
        plots.metric_grid({(0, np.nan): _mark()}, xlabel="R", ylabel="S", ax=a)
    assert len(a.images) == 1


def test_raw_unit_requires_user_convention_for_comparison() -> None:
    payload = json.loads(_mark().to_json())
    key = "breakeven"
    payload["measures"] = {key: 5}
    first = ValuationResult.from_json(json.dumps(payload))
    payload["instrument_id"] = "second"
    second = ValuationResult.from_json(json.dumps(payload))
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
    payload = json.loads(_mark().to_json())
    keys = list_standard_metrics()
    payload["measures"] = {key: i + 0.25 for i, key in enumerate(keys)}
    result = ValuationResult.from_json(json.dumps(payload))
    units = result.metric_units()
    ax = Figure().subplots()
    for key in keys:
        ax.clear()
        plots.metric_comparison([result], key, ax=ax)
        assert ax.patches[0].get_height() == payload["measures"][key], key
        if units[key] == "unknown":
            assert "unspecified" in ax.get_ylabel(), key


def test_bucket_chart_uses_only_composite_rows() -> None:
    mark = _mark()
    ax = plots.metric_buckets(mark, "bucketed_dv01", ax=Figure().subplots())
    expected = {" / ".join(parts): v for parts, v in mark.metric_series("bucketed_dv01")}
    actual = {label.get_text(): bar.get_width() for label, bar in zip(ax.get_yticklabels(), ax.patches, strict=True)}
    assert actual == expected
    assert list(map(abs, actual.values())) == sorted(map(abs, expected.values()))
    with pytest.raises(ValueError, match="coordinate"):
        plots.metric_buckets(mark, "ytm", ax=ax)


def test_carry_uses_the_reported_total_and_deducts_funding() -> None:
    mark = _mark()
    payload = json.loads(mark.to_json())
    payload["measures"]["funding_cost"] = 2.0
    payload["measures"]["carry_total"] -= 2.0
    funded = ValuationResult.from_json(json.dumps(payload))
    ax = plots.carry_bridge(funded, ax=Figure().subplots())
    assert ax.patches[3].get_height() == pytest.approx(-2.0)
    assert ax.patches[-1].get_height() == funded["carry_total"]
    assert ax.patches[-1].get_y() == 0
    payload["measures"]["carry_decomposition_degenerate"] = 1
    payload["measures"]["pull_to_par"] = 0
    payload["measures"]["roll_down"] = mark["roll_down"] + mark["pull_to_par"]
    unsplit = ValuationResult.from_json(json.dumps(payload))
    ax = plots.carry_bridge(unsplit, ax=Figure().subplots())
    assert "Unsplit PV change" in [t.get_text() for t in ax.get_xticklabels()]
    assert ax.patches[1].get_height() == pytest.approx(unsplit["roll_down"])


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
    ax = plots.futures_curve({future.expiry: mark}, label="Iron ore", ax=Figure().subplots())
    assert ax.lines[0].get_ydata()[0] == mark["futures_price"] != mark.price
    assert ax.get_ylabel() == "USD / unit"
    with pytest.raises(ValueError, match="distinct"):
        plots.futures_curve({future.expiry: mark, day: mark}, label="Iron ore", ax=ax)
