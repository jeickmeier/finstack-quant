"""Library calls that replace the second round of notebook workarounds (portfolio, scenarios, factor, liquidity)."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.models.factor.risk import PositionRiskRequest, PositionRiskSource, position_risk_report
from finstack_quant.models.liquidity import LiquidationHorizon, days_to_liquidate, trading_liquidity
from finstack_quant.portfolio import (
    Portfolio,
    Position,
    ReplayResult,
    ScenarioPnlBatchItem,
    historical_risk_source,
    scenario_pnl,
    value_portfolio,
)
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario, horizon_breakeven
from finstack_quant.valuations.instruments import Equity
from tests._bond_factory import make_fixed_bond

_PARALLEL_HORIZON = {
    "method": "parallel",
    "execution_policy": "parallel",
    "full_cross_attribution": False,
    "residual_abs": 1,
    "residual_fraction": 0.001,
}

AS_OF = datetime.date(2025, 1, 15)


def _equity_book() -> tuple[Portfolio, MarketContext]:
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
        .insert_price("ACME-SPOT", 100.0, "USD")
    )
    stock = (
        Equity
        .builder()
        .id("ACME")
        .ticker("ACME")
        .currency("USD")
        .quantity(1.0)
        .spot_id("ACME-SPOT")
        .discount_curve_id("USD-OIS")
        .build()
    )
    book = Portfolio.builder("book", "USD", AS_OF).position(Position("acme", stock, 10)).build()
    return book, market


def _rty_surface() -> VolSurface:
    return VolSurface(
        "RTY",
        [0.5, 1.0],
        [100.0],
        [[0.2], [0.2]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )


def test_warnings_table_names_the_empty_target() -> None:
    spec = ScenarioSpec("s", [OperationSpec.equity_price_pct(["RTY"], -10.0)])
    with pytest.raises(KeyError, match="RTY"):
        apply_scenario(spec, MarketContext(), AS_OF)
    empty = ScenarioSpec("s", [OperationSpec.vol_surface_bucket_pct("RTY", -10.0, [])])
    table = apply_scenario(empty, MarketContext().insert(_rty_surface()), AS_OF).report.to_warnings_table().to_pandas()
    assert list(table.columns) == ["kind", "target", "message"]
    assert table[["kind", "target"]].values.tolist() == [["vol_surface_bucket_empty_selection", "RTY"]]
    assert table["message"].tolist() == ["Vol surface 'RTY': bucket shock matched zero grid points (empty selector)"]


def test_scenario_batch_table_has_one_row_per_scenario_with_the_book_total() -> None:
    book, market = _equity_book()
    down = ScenarioSpec("down", [OperationSpec.equity_price_pct(["ACME-SPOT"], -10.0)])
    rty = OperationSpec.equity_price_pct(["RTY"], -10.0)
    with pytest.raises(KeyError, match="RTY"):
        scenario_pnl(book, [down, ScenarioSpec("rty", [rty])], market)

    # Fully bound: ten shares at 100 lose 100, while RTY is not in the
    # book. An explicit empty volatility bucket retains the warning row.
    market.insert_price("RTY", 80.0, "USD").insert(_rty_surface())
    empty = OperationSpec.vol_surface_bucket_pct("RTY", -10.0, [])
    batch = scenario_pnl(book, [down, ScenarioSpec("rty", [rty, empty])], market)
    table = ScenarioPnlBatchItem.concat(batch).to_pandas()
    assert list(table.columns) == ["scenario_id", "scenario_name", "total", "warning_count", "acme"]
    assert table["scenario_id"].tolist() == ["down", "rty"]
    assert table["scenario_name"].isna().all()
    assert table["total"].tolist() == pytest.approx([-100.0, 0.0])
    assert table["warning_count"].tolist() == [0, 1]
    assert table["acme"].tolist() == pytest.approx([-100.0, 0.0])
    warnings = ScenarioPnlBatchItem.concat_warnings(batch).to_pandas()
    assert warnings[["scenario_id", "kind", "target"]].values.tolist() == [
        ["rty", "vol_surface_bucket_empty_selection", "RTY"]
    ]


def test_historical_source_labels_the_stress_tail_scenarios() -> None:
    book, market = _equity_book()
    moves = [-10.0, 5.0, -20.0, 2.0, 1.0, 3.0, -1.0, 4.0, 0.5, 6.0]
    batch = scenario_pnl(
        book,
        [
            ScenarioSpec(f"2025-01-{day:02d}", [OperationSpec.equity_price_pct(["ACME-SPOT"], move)])
            for day, move in enumerate(moves, start=1)
        ],
        market,
    )
    request = PositionRiskRequest(
        ["acme"],
        historical_risk_source(batch, ["acme"]),
        horizon_years=0.003968253968253968,
        units="USD",
        confidence=0.8,
    )
    stress = position_risk_report(request).stress
    # The two worst days of ten: -20% on the 3rd (-200) and -10% on the 1st (-100).
    table = stress.to_scenario_table().to_pandas()
    assert list(table.columns) == ["scenario_index", "scenario_id", "weight", "portfolio_pnl", "acme"]
    assert table["scenario_id"].tolist() == ["2025-01-03", "2025-01-01"]
    assert table["portfolio_pnl"].tolist() == pytest.approx([-200.0, -100.0])
    assert [row.scenario_id for row in stress.tail_scenarios] == ["2025-01-03", "2025-01-01"]

    unlabeled = PositionRiskSource.historical([[-1.0, 2.0, 0.5]])
    assert "scenario_ids" not in json.loads(unlabeled.to_json())
    with pytest.raises(ValueError, match="scenario_ids"):
        PositionRiskSource.historical([[-1.0, 2.0, 0.5]], scenario_ids=["a"])


def test_entity_table_and_empty_replay_attribution() -> None:
    book, market = _equity_book()
    entities = value_portfolio(book, market, metrics=[]).to_entity_table().to_pandas()
    assert list(entities.columns) == ["entity_id", "value", "currency"]
    assert entities["value"].tolist() == pytest.approx([1_000.0])
    assert entities["currency"].tolist() == ["USD"]

    money = {"amount": "0", "currency": "USD"}
    empty = ReplayResult.from_json(
        json.dumps({
            "steps": [],
            "summary": {
                "start_date": "2025-01-15",
                "end_date": "2025-01-15",
                "num_steps": 0,
                "start_value": money,
                "end_value": money,
                "total_mtm_pnl": money,
                "max_mtm_drawdown": money,
                "max_mtm_drawdown_fraction": 0.0,
                "max_mtm_drawdown_peak_date": "2025-01-15",
                "max_mtm_drawdown_trough_date": "2025-01-15",
            },
        })
    )
    table = empty.to_attribution_table().to_pandas()
    assert table.empty
    assert list(table.columns[:4]) == ["date", "currency", "total_pnl", "carry"]


def test_trading_liquidity_reads_the_history() -> None:
    # Returns 0.25, -0.5, 1.0 with 100 of cash traded on each of the last three days.
    history = trading_liquidity([4.0, 5.0, 2.5, 5.0], [10.0, 20.0, 40.0, 20.0])
    assert (history.observation_days, history.last_close, history.avg_daily_volume) == (4, 5.0, 22.5)
    assert history.roll_spread == pytest.approx(1.0606601717798212, abs=1e-12)
    assert history.amihud == pytest.approx(0.005833333333333333, abs=1e-15)
    assert history.kyle_proxy == pytest.approx(0.125, abs=1e-15)
    assert history.units_for_value(50.0) == 10.0
    assert history.to_pandas().shape == (1, 6)
    horizon = days_to_liquidate(45.0, history.avg_daily_volume, 0.5)
    assert isinstance(horizon, LiquidationHorizon)
    assert (horizon.kind, horizon.days) == ("finite", 4.0)
    with pytest.raises(ValueError, match="equal lengths"):
        trading_liquidity([4.0, 5.0], [10.0])


def test_horizon_breakeven_zeroes_the_pnl_on_a_rate_move() -> None:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
    bond = make_fixed_bond("NOTE", Money(1_000_000, "USD"), 0.05, AS_OF, datetime.date(2030, 1, 15), "none", "USD-OIS")
    hold = ScenarioSpec(
        "hold",
        [
            OperationSpec.time_roll_forward(
                "3M",
                True,
                "weekends_only_modified_following",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            )
        ],
    )
    breakeven = horizon_breakeven(
        bond,
        market,
        AS_OF,
        hold,
        shift=OperationSpec.curve_parallel_bp("discount", "USD-OIS", 200.0),
        controls=_PARALLEL_HORIZON,
    )
    assert 0.0 < breakeven.shift_bp < 200.0
    # Independent 70-digit Decimal bisection. Semiannual 30/360 coupons of USD 25,000
    # (final USD 1,025,000) have US Modified Following payment offsets from Jan 15, 2025
    # of 181, 365, 546, 730, 911, 1098, 1279, 1462, 1643 and 1826 days. The opening PV
    # is USD 1,042,961.98103159624. Discount each payment n days out at the rolled
    # factor exp(-(.04 + b/10000) * (n-90)/365) and equate the sum to the opening PV.
    assert breakeven.shift_bp == pytest.approx(23.193614962108767, rel=0.0, abs=1e-6)
    # The solver stops within 1e-6 bp; on USD 1m of a five-year note (about USD 450 per bp) the
    # P&L there is within USD 5e-4 of zero.
    assert breakeven.result.attribution.total_pnl == pytest.approx(0.0, abs=1e-3)
    with pytest.raises(ValueError, match="curve_parallel_bp"):
        horizon_breakeven(
            bond,
            market,
            AS_OF,
            hold,
            OperationSpec.time_roll_forward(
                "1M",
                True,
                "weekends_only_modified_following",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            ),
            controls=_PARALLEL_HORIZON,
        )
    # A falling rate only adds to the carry, so there is no breakeven below zero.
    with pytest.raises(RuntimeError, match="same sign"):
        horizon_breakeven(
            bond,
            market,
            AS_OF,
            hold,
            OperationSpec.curve_parallel_bp("discount", "USD-OIS", -200.0),
            controls=_PARALLEL_HORIZON,
        )
