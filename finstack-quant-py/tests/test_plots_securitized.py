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

from finstack_quant import reporting
from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec
from finstack_quant.core.market_data import DiscountCurve, MarketContext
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
    doc = json.loads(AssetBackedFacility.example().to_json())
    doc["instrument"]["spec"]["reinvestment"] = {
        "end": "2026-01-15",
        "is_active": True,
        "criteria": {"max_price_pct": 100.0, "min_yield": 0.0},
        "assumptions": {"price_pct": 100.0, "spread_bp": 700.0, "maturity_months": 60},
    }
    doc["instrument"]["spec"]["draws"] = [{"date": "2024-06-01", "amount": {"amount": "4000000", "currency": "USD"}}]
    facility = AssetBackedFacility.from_json(json.dumps(doc))
    return facility.project(market, AS_OF)


def test_mbs_speed_has_one_monthly_observation_per_payment_date(market: MarketContext) -> None:
    flows = instrument_cashflows(AgencyMbsPassthrough.example(), market, AS_OF, "discounting")
    periods = {r["date"]: r["prepayment_smm"] for r in flows.flows}
    assert len(periods) < len(flows.flows)
    ax = flows.plot.prepayment_speed(ax=Figure().subplots())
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
    ax = InstrumentCashflowEnvelope.from_json(json.dumps(raw)).plot.prepayment_speed(ax=Figure().subplots())
    assert np.isnan(np.asarray(ax.lines[0].get_ydata())[0])
    raw["flows"][0]["prepayment_smm"] = 0.01
    raw["flows"][1]["prepayment_smm"] = 0.03
    with pytest.raises(ValueError, match="Conflicting"):
        InstrumentCashflowEnvelope.from_json(json.dumps(raw)).plot.prepayment_speed(ax=ax)
    assert len(ax.lines) == 1


@pytest.mark.parametrize("metric", ["wal", "effective_duration", "effective_convexity", "pv"])
def test_cpr_curve_orders_native_results_on_the_annual_grid(
    market: MarketContext, metric: Literal["wal", "effective_duration", "effective_convexity", "pv"]
) -> None:
    priced: dict[float, ValuationResult] = {}
    for speed in (0.13, 0.01, 0.06):
        spec = PrepaymentModelSpec.constant_cpr(speed)
        mbs = AgencyMbsPassthrough.example().to_builder().prepayment_spec(spec).build()
        priced[speed] = price_instrument(
            mbs, market, AS_OF, metrics=["wal", "effective_duration", "effective_convexity"]
        )
    ax = reporting.PrepaymentSensitivity(priced).plot(metric=metric, ax=Figure().subplots())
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
        reporting.PrepaymentSensitivity({0.01: first, 0.02: second}).plot(ax=ax)
    with pytest.raises(ValueError, match="annual CPR"):
        reporting.PrepaymentSensitivity({float("nan"): first}).plot(ax=ax)
    with pytest.raises(KeyError, match="wal"):
        reporting.PrepaymentSensitivity({0.01: first}).plot(ax=ax)
    assert not ax.has_data()
    assert not ax.get_title()


def test_default_curve_keeps_original_balance_and_conditional_rates_separate() -> None:
    loss = DefaultModelSpec.cumulative_loss([0.0, 0.1, 0.2, 0.6], 0.6)
    model = DefaultModelSpec.constant_cdr(0.06)
    fig = Figure()
    left, right = fig.subplots(1, 2)
    model.plot(6, ax=left)
    loss.plot(6, cumulative=True, label="2024", ax=right)
    np.testing.assert_array_equal(left.lines[0].get_xdata(), np.arange(1, 7))
    np.testing.assert_array_equal(left.lines[0].get_ydata(), [model.mdr(i, None) for i in range(1, 7)])
    np.testing.assert_array_equal(right.lines[0].get_xdata(), np.arange(7))
    np.testing.assert_array_equal(right.lines[0].get_ydata(), [loss.get_target(i) for i in range(7)])
    assert right.get_legend_handles_labels()[1] == ["2024"]
    with pytest.raises(ValueError, match="Cumulative"):
        model.plot(12, cumulative=True, ax=right)
    assert len(right.lines) == 1
    FigureCanvasAgg(fig).draw()


def test_credit_flows_keep_recovery_lags_and_annual_excess_spread(projection: FacilityProjection) -> None:
    data = projection.diagnostics
    table = data.to_arrow().to_dict()
    assert table["defaults"][0] > 0
    assert table["recoveries"][0] == 0
    assert max(table["recoveries"]) > 0
    left, right = Figure().subplots(1, 2)
    assert data.plot.pool_credit_flows(ax=left) is left
    np.testing.assert_array_equal(left.lines[0].get_ydata(), table["defaults"])
    np.testing.assert_array_equal(left.lines[1].get_ydata(), table["recoveries"])
    data.plot.excess_spread(ax=right)
    np.testing.assert_array_equal(right.lines[-1].get_xdata(), left.lines[0].get_xdata())
    np.testing.assert_array_equal(right.lines[-1].get_ydata(), table["excess_spread"])
    assert isinstance(right.yaxis.get_major_formatter(), PercentFormatter)


def test_facility_uses_applied_draw_dates_and_signed_lender_total(projection: FacilityProjection) -> None:
    table = projection.to_arrow().to_dict()
    ax = projection.plot(ax=Figure().subplots())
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
        .instrument_pricing_overrides({
            "model_config": {
                "mc_paths": 10_000,
                "mc_antithetic": False,
                "mc_seed_scenario": "base",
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
    assert paths.num_paths_total == 10_000
    ids = paths.outcomes_table().to_dict()["path_id"]
    assert ids == [3079, 5666, 7553, 9433]
    ax = Figure().subplots()
    with pytest.raises(ValueError, match="distinct"):
        paths.plot.revolver_utilization(path_ids=[ids[0], ids[0]], ax=ax)
    with pytest.raises(ValueError, match="retained"):
        paths.plot.revolver_utilization(path_ids=[ids[0], paths.num_paths_total], ax=ax)
    assert not ax.has_data()
    paths.plot.revolver_utilization(path_ids=[9433, 5666], ax=ax)
    assert ax.get_legend_handles_labels()[1] == ["Path 9433", "Path 5666"]
    # Independent Philox4x32-10 and 48-digit OU replay, seed 15116833557685656328.
    # Weekly civil-date refinement retains all 164 simulation steps (Record 11 §3);
    # indices below pick the contractual quarterly dates plus maturity (162) and
    # holiday-adjusted final payment (163), where closing holds utilization fixed
    # on/after maturity (Record 11 §2).
    quarterly_indices = [0, 13, 26, 40, 54, 67, 80, 94, 108, 121, 134, 148, 162, 163]
    expected_dates = np.asarray(
        [
            "2024-01-01",
            "2024-04-01",
            "2024-07-01",
            "2024-10-01",
            "2025-01-01",
            "2025-04-01",
            "2025-07-01",
            "2025-10-01",
            "2026-01-01",
            "2026-04-01",
            "2026-07-01",
            "2026-10-01",
            "2027-01-01",
            "2027-01-04",
        ],
        dtype="datetime64[D]",
    )
    expected_u_9433 = [
        0.2,
        0.16368152455037785,
        0.3555324721509558,
        0.43830804045727656,
        0.3408588255039043,
        0.5380780178681958,
        0.5349213521464826,
        0.5796159457534992,
        0.5260698820845492,
        0.7133411357620604,
        0.7560098710106914,
        0.9268644170579797,
        0.8542661914667746,
        0.8542661914667746,
    ]
    expected_u_5666 = [
        0.2,
        0.5641035379404651,
        0.7830619413047241,
        0.743570855173456,
        0.7621227579818023,
        0.6421941530245352,
        0.8045567925814402,
        0.7547767766558258,
        0.5111127539565173,
        0.32828519726963423,
        0.5171401043410178,
        0.49670559502728456,
        0.7035014490543464,
        0.7035014490543464,
    ]
    assert len(ax.lines[0].get_xdata()) == 164
    np.testing.assert_array_equal(ax.lines[0].get_xdata(), ax.lines[1].get_xdata())
    np.testing.assert_array_equal(ax.lines[0].get_xdata()[quarterly_indices], expected_dates)
    np.testing.assert_allclose(ax.lines[0].get_ydata()[quarterly_indices], expected_u_9433, rtol=0, atol=1e-12)
    np.testing.assert_allclose(ax.lines[1].get_ydata()[quarterly_indices], expected_u_5666, rtol=0, atol=1e-12)
