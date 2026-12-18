"""Exercise mortgage, collateral and utilization charts on priced instruments."""

from __future__ import annotations

import json
from typing import Literal

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.container import BarContainer
from matplotlib.dates import date2num
from matplotlib.figure import Figure
from matplotlib.ticker import PercentFormatter
import numpy as np
import pytest

from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.reporting import plots
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    AgencyMbsPassthrough,
    AssetBackedFacility,
    FacilityProjection,
    InstrumentCashflowEnvelope,
    RevolvingCredit,
    instrument_cashflows,
    price_instrument,
)

AS_OF = "2024-01-01"


@pytest.fixture
def market() -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))


@pytest.fixture
def projection(market: MarketContext) -> FacilityProjection:
    facility = (
        AssetBackedFacility
        .example()
        .to_builder()
        .draws([{"date": "2024-06-01", "amount": {"amount": "4000000", "currency": "USD"}}])
        .build()
    )
    return facility.project(market, AS_OF)


def test_mbs_speed_has_one_monthly_observation_per_payment_date(market: MarketContext) -> None:
    flows = instrument_cashflows(AgencyMbsPassthrough.example(), market, AS_OF, "discounting")
    periods = {r["date"]: r["prepayment_smm"] for r in flows.flows}
    assert len(periods) < len(flows.flows)
    ax = plots.prepayment_speed(flows, ax=Figure().subplots())
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), np.asarray(list(periods), dtype="datetime64[D]"))
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), list(periods.values()))
    assert isinstance(ax.yaxis.get_major_formatter(), PercentFormatter)
    assert ax.get_legend_handles_labels()[1] == [flows.instrument_id]


def test_mbs_speed_preserves_gaps_and_rejects_conflicting_rows(market: MarketContext) -> None:
    flows = instrument_cashflows(AgencyMbsPassthrough.example(), market, AS_OF, "discounting")
    raw = json.loads(flows.to_json())
    for row in raw["flows"]:
        if row["date"] == raw["flows"][0]["date"]:
            row["prepayment_smm"] = None
    ax = plots.prepayment_speed(InstrumentCashflowEnvelope.from_json(json.dumps(raw)), ax=Figure().subplots())
    assert np.isnan(np.asarray(ax.lines[0].get_ydata())[0])
    raw["flows"][0]["prepayment_smm"] = 0.01
    raw["flows"][1]["prepayment_smm"] = 0.03
    with pytest.raises(ValueError, match="Conflicting"):
        plots.prepayment_speed(InstrumentCashflowEnvelope.from_json(json.dumps(raw)), ax=ax)
    assert len(ax.lines) == 1


@pytest.mark.parametrize("metric", ["wal", "duration_mod", "convexity", "pv"])
def test_cpr_curve_orders_native_results_on_the_annual_grid(
    market: MarketContext, metric: Literal["wal", "duration_mod", "convexity", "pv"]
) -> None:
    priced: dict[float, ValuationResult] = {}
    for speed in (0.13, 0.01, 0.06):
        spec = PrepaymentModelSpec.constant_cpr(speed)
        mbs = AgencyMbsPassthrough.example().to_builder().prepayment_spec(spec).build()
        priced[speed] = price_instrument(mbs, market, AS_OF, metrics=["wal", "duration_mod", "convexity"])
    ax = plots.prepayment_sensitivity(priced, metric=metric, ax=Figure().subplots())
    coordinates = sorted(priced)
    expected = [priced[c].price if metric == "pv" else priced[c].metrics[metric] for c in coordinates]
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), coordinates)
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), expected)
    assert isinstance(ax.xaxis.get_major_formatter(), PercentFormatter)


def test_mbs_comparisons_require_compatible_scenarios_before_drawing(market: MarketContext) -> None:
    pool = AgencyMbsPassthrough.example()
    other = pool.to_builder().id("Other").build()
    first = price_instrument(pool, market, AS_OF)
    second = price_instrument(other, market, AS_OF)
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="one instrument"):
        plots.prepayment_sensitivity({0.01: first, 0.02: second}, ax=ax)
    with pytest.raises(ValueError, match="annual CPR"):
        plots.prepayment_sensitivity({float("nan"): first}, ax=ax)
    with pytest.raises(KeyError, match="wal"):
        plots.prepayment_sensitivity({0.01: first}, ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()


def test_default_curve_keeps_original_balance_and_conditional_rates_separate() -> None:
    loss = DefaultModelSpec.cumulative_loss([0.0, 0.1, 0.2, 0.6], 0.6)
    model = DefaultModelSpec.constant_cdr(0.06)
    fig = Figure()
    left, right = fig.subplots(1, 2)
    plots.default_curve(model, 6, ax=left)
    plots.default_curve(loss, 6, cumulative=True, label="2024", ax=right)
    np.testing.assert_array_equal(left.lines[0].get_xdata(), np.arange(1, 7))
    np.testing.assert_array_equal(left.lines[0].get_ydata(), [model.mdr(i) for i in range(1, 7)])
    np.testing.assert_array_equal(right.lines[0].get_xdata(), np.arange(7))
    np.testing.assert_array_equal(right.lines[0].get_ydata(), [loss.cumulative_default_fraction(i) for i in range(7)])
    assert right.get_legend_handles_labels()[1] == ["2024"]
    with pytest.raises(ValueError, match="Cumulative"):
        plots.default_curve(model, 12, cumulative=True, ax=right)
    assert len(right.lines) == 1
    FigureCanvasAgg(fig).draw()


def test_credit_flows_keep_recovery_lags_and_annual_excess_spread(projection: FacilityProjection) -> None:
    data = projection.diagnostics
    table = data.to_arrow().to_dict()
    assert table["defaults"][0] > 0
    assert table["recoveries"][0] == 0
    assert max(table["recoveries"]) > 0
    left, right = Figure().subplots(1, 2)
    assert plots.pool_credit_flows(data, ax=left) is left
    np.testing.assert_array_equal(left.lines[0].get_ydata(), table["defaults"])
    np.testing.assert_array_equal(left.lines[1].get_ydata(), table["recoveries"])
    plots.excess_spread(data, ax=right)
    np.testing.assert_array_equal(right.lines[-1].get_xdata(), left.lines[0].get_xdata())
    np.testing.assert_array_equal(right.lines[-1].get_ydata(), table["excess_spread"])
    assert isinstance(right.yaxis.get_major_formatter(), PercentFormatter)


def test_facility_uses_applied_draw_dates_and_signed_lender_total(projection: FacilityProjection) -> None:
    table = projection.to_arrow().to_dict()
    ax = plots.facility_cashflows(projection, ax=Figure().subplots())
    principal, advances = ax.containers
    assert isinstance(principal, BarContainer)
    assert isinstance(advances, BarContainer)
    np.testing.assert_allclose([b.get_height() for b in advances.patches], -np.asarray(table["draw"]))
    np.testing.assert_allclose([b.get_height() for b in principal.patches], table["principal"])
    np.testing.assert_array_equal(ax.lines[-1].get_ydata(), table["lender_total"])
    draw_index = table["draw"].index(4_000_000)
    bar = advances.patches[draw_index]
    assert bar.get_x() + bar.get_width() / 2 == pytest.approx(date2num(projection.draws[0][0]))
    assert table["date"][draw_index] != "2024-06-01"
    assert table["lender_total"][draw_index] < 0


def test_revolver_paths_use_native_observation_dates_and_selected_ids(market: MarketContext) -> None:
    facility = (
        RevolvingCredit
        .example()
        .to_builder()
        .rate(0.06)
        .draw_repay_spec({
            "stochastic": {
                "utilization_process": {
                    "mean_reverting": {
                        "theta": 0.6,
                        "kappa": 1.0,
                        "sigma": 0.25,
                        "spread_sensitivity": 0.0,
                    }
                },
                "mc_config": {"credit_spread_process": {"constant": 0.025}},
            }
        })
        .build()
    )
    result = price_instrument(
        facility, market, AS_OF, extras={"capture": {"paths": {"mode": "sample", "count": 4, "seed": "17"}}}
    )
    assert result.capture is not None
    paths = result.capture.paths
    assert paths is not None
    # Sampling controls retained diagnostics only. The full simulation still runs.
    assert paths.num_paths_total > 4
    ids = paths.outcomes_table().to_dict()["path_id"]
    assert len(ids) == 4
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="distinct"):
        plots.revolver_utilization(paths, path_ids=[ids[0], ids[0]], ax=ax)
    with pytest.raises(ValueError, match="retained"):
        plots.revolver_utilization(paths, path_ids=[ids[0], paths.num_paths_total], ax=ax)
    assert not ax.has_data()
    plots.revolver_utilization(paths, path_ids=[ids[3], ids[1]], ax=ax)
    assert ax.get_legend_handles_labels()[1] == [f"Path {ids[3]}", f"Path {ids[1]}"]
    rows = paths.points_table().to_dict()
    selected = np.asarray(rows["path_id"]) == ids[3]
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), np.asarray(rows["date"], dtype="datetime64[D]")[selected])
    np.testing.assert_array_equal(ax.lines[0].get_ydata(), np.asarray(rows["utilization"])[selected])
