"""Raw fixing windows and recovery-scaled spread shocks through public APIs."""

import json
from pathlib import Path

import pytest

from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule, Notional
from finstack_quant.cashflows.fixings import ProjectedFixing, materialize_fixings
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.scenarios import ScenarioSpec, apply_scenario
from finstack_quant.valuations.instruments import Bond

FIXTURES = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures"


def test_materialized_fixings_roundtrip_and_failure_atomicity() -> None:
    market = MarketContext()
    observation = ProjectedFixing("FIXING:USD-SOFR", "2025-01-03", 0.03)
    metadata = CashFlowMeta(projected_fixings=[observation])
    assert metadata.projected_fixings[0].value == 0.03
    assert CashFlowMeta.from_json(metadata.to_json()).projected_fixings[0].value == 0.03
    schedule = CashFlowSchedule.from_flows([], Notional.par(1.0, "USD"), DayCount.ACT_360, metadata)
    # Friday SOFR publishes on Monday. A roll arriving before its release has no observation.
    pre_release = materialize_fixings(market, [schedule], "2025-01-02", "2025-01-06")
    assert json.loads(pre_release.to_json())["series"] == []
    rolled = materialize_fixings(pre_release, [schedule], "2025-01-06", "2025-01-07")
    repeated = materialize_fixings(rolled, [schedule], "2025-01-06", "2025-01-07")
    data = json.loads(repeated.to_json())
    assert data["series"][0]["observations"] == [["2025-01-03", 0.03]]
    assert json.loads(market.to_json())["series"] == []
    missing = CashFlowSchedule.from_flows(
        [],
        Notional.par(1.0, "USD"),
        DayCount.ACT_360,
        CashFlowMeta(projected_fixings=[ProjectedFixing("FIXING:USD-SOFR", "2025-01-03")]),
    )
    with pytest.raises(ValueError, match="missing pre-roll projection"):
        materialize_fixings(market, [missing], "2025-01-06", "2025-01-07")
    assert json.loads(market.to_json())["series"] == []
    # The existing observation has priority over an unavailable projection.
    retained = materialize_fixings(rolled, [missing], "2025-01-06", "2025-01-07")
    assert json.loads(retained.to_json())["series"] == data["series"]


def test_direct_hazard_shock_and_retired_mode_rejection() -> None:
    from finstack_quant.valuations.instruments import price_instrument

    fixture = json.loads((FIXTURES / "production_cds_option.json").read_text())
    hazard = next(curve for curve in fixture["market"]["curves"] if curve["type"] == "hazard")
    market = MarketContext.from_json(json.dumps(fixture["market"]))
    legacy = {
        "id": "legacy",
        "hazard_bump_mode": "first_order_shift",
        "operations": [{"kind": "curve_parallel_bp", "curve_kind": "par_cds", "curve_id": hazard["id"], "bp": 10}],
    }
    with pytest.raises(ValueError, match=r"unknown field.*hazard_bump_mode"):
        ScenarioSpec.from_json(json.dumps(legacy))

    par_cds = {
        "id": "par-cds",
        "operations": [
            {
                "kind": "curve_parallel_bp",
                "curve_kind": "par_cds",
                "curve_id": hazard["id"],
                "discount_curve_id": "USD-OIS",
                "bp": 10,
            }
        ],
    }
    with pytest.raises(ValueError, match=rf"hazard curve '{hazard['id']}' has no lossless calibration recipe"):
        apply_scenario(ScenarioSpec.from_json(json.dumps(par_cds)), market, fixture["as_of"])

    # Quote risk and both clean-forward hedge measures need the original par quotes.
    for metric in ("cs01", "delta", "gamma"):
        with pytest.raises(
            RuntimeError, match=rf"Metric '{metric}'.*calibration recipe for hazard curve '{hazard['id']}'"
        ):
            price_instrument(fixture["instrument"], market, fixture["as_of"], metrics=[metric])


def test_frn_time_roll_preserves_raw_index_excluding_coupon_spread() -> None:
    fixture = json.loads((FIXTURES / "production_quanto_range.json").read_text())
    market = fixture["market"]
    market["curves"] = [curve for curve in market["curves"] if curve["id"] == "USD-OIS"]
    market["curves"][0]["knot_points"] = [[0, 1], [1, 1], [10, 1]]
    market["curves"].append({
        "type": "forward",
        "id": "USD-SOFR-3M",
        "base": fixture["as_of"],
        "day_count": "act_360",
        "index_tenor": {"count": 3, "unit": "months"},
        # Projection factors that reprice every 90/360 window at a 3% simple rate.
        "knot_points": [[0.0, 1.0], [1.0, 0.9705541719280729], [2.0, 0.9419754006469873]],
        "interp_style": "log_linear",
        "extrapolation": "extend",
        "rate_calibration": None,
        "fx_policy": None,
    })
    bond = Bond.floating({
        "id": "ROLL-FRN",
        "notional": Money(1_000_000, "USD"),
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "150",
        "issue_date": "2025-01-03",
        "maturity": "2026-01-03",
        "frequency": Tenor.quarterly(),
        "day_count": DayCount.ACT_360,
        "quote_compounding": {"periodic": 4},
        "discount_curve_id": "USD-OIS",
    })
    instrument = json.loads(bond.to_json())
    instrument["instrument"]["spec"]["cashflow_spec"]["floating"]["rate_spec"]["reset_lag_days"] = 0
    scenario = {
        "id": "roll",
        "operations": [
            {"kind": "time_roll_forward", "period": "4D", "apply_shocks": False, "roll_mode": "calendar_days"}
        ],
    }
    result = apply_scenario(
        ScenarioSpec.from_json(json.dumps(scenario)),
        MarketContext.from_json(json.dumps(market)),
        fixture["as_of"],
        None,
        [instrument],
    )
    assert result.report.time_roll["failed_instruments"] == []
    series = next(
        series for series in json.loads(result.market.to_json())["series"] if series["id"] == "FIXING:USD-SOFR-3M"
    )
    assert series["observations"] == [["2025-01-03", pytest.approx(0.03, abs=1e-12)]]
    scenario["operations"][0]["period"] = "1D"
    repeated = apply_scenario(
        ScenarioSpec.from_json(json.dumps(scenario)),
        result.market,
        result.report.time_roll["new_date"],
        None,
        result.instruments,
    )
    assert repeated.report.time_roll["failed_instruments"] == []
    assert json.loads(repeated.market.to_json())["series"] == json.loads(result.market.to_json())["series"]
