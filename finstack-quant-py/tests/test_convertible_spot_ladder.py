"""The convertible spot ladder against the metrics of its fields, through the Python surface."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.valuations.instruments import (
    ConvertibleBond,
    ConvertibleSpotLadder,
    convertible_spot_ladder,
    price_instrument,
)

AS_OF = datetime.date(2025, 1, 15)


def _market(spot: float) -> MarketContext:
    return (
        MarketContext()
        .insert(DiscountCurve.flat("USD-IG", AS_OF, 0.04, "act_365f"))
        .insert(HazardCurve("USD-CREDIT-BBB", AS_OF, [(1.0, 0.025)], recovery_rate=0.0, day_count="act_365f"))
        .insert_price("TECH", spot, "USD")
        .insert_price("TECH-VOL", 0.30)
    )


def _bond() -> ConvertibleBond:
    spec = json.loads(ConvertibleBond.example().to_json())
    spec["instrument"]["spec"]["conversion"]["ratio"] = 10_000.0
    return ConvertibleBond.from_json(json.dumps(spec))


# Independent NumPy forward convolution of 1,461 daily survival-conditioned
# CRR steps, with B2 at the terminal conversion kink and 1% share moves.
# With zero recovery, no dividends and no calls, early conversion cannot
# improve on hold, and scheduled coupons have no share price exposure.
@pytest.mark.parametrize(
    ("spot", "conversion", "parity", "delta", "hedge"),
    [
        (50.0, 500_000.0, 0.5, 3368.147253740579, 0.3368147253740579),
        (100.0, 1_000_000.0, 1.0, 7684.464729314903, 0.7684464729314903),
        (300.0, 3_000_000.0, 3.0, 9948.275678859558, 0.9948275678859558),
    ],
)
def test_each_row_is_the_metrics_at_that_share_price(
    spot: float, conversion: float, parity: float, delta: float, hedge: float
) -> None:
    bond = _bond()
    row = convertible_spot_ladder(bond, _market(100.0), AS_OF, [spot]).rows[0]
    result = price_instrument(
        bond,
        _market(spot),
        AS_OF,
        metrics=["delta", "parity", "conversion_value", "conversion_premium", "bond_floor"],
    )
    assert row.price == result.value.amount
    assert row.delta == result.get_metric("delta")
    assert row.parity == result.get_metric("parity")
    assert row.conversion_value == result.get_metric("conversion_value")
    assert row.conversion_premium == result.get_metric("conversion_premium")
    assert row.bond_floor == result.get_metric("bond_floor")
    assert row.conversion_value == conversion
    assert row.parity == parity
    assert row.delta == pytest.approx(delta, abs=1e-7, rel=0)
    assert row.hedge_ratio == pytest.approx(hedge, abs=1e-11, rel=0)


def test_explicit_grid_runs_through_every_regime_and_marks_the_market() -> None:
    with pytest.raises(TypeError):
        convertible_spot_ladder(_bond(), _market(100.0), AS_OF)  # type: ignore[call-arg]
    spots = [25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0]
    ladder = convertible_spot_ladder(_bond(), _market(100.0), AS_OF, spots)
    assert ladder.market_spot == 100.0
    assert [row.spot for row in ladder.rows] == spots
    assert [row.spot for row in ladder.rows if row.is_market_spot] == [100.0]
    assert {row.regime for row in ladder.rows} == {"busted", "balanced", "equity_sensitive"}
    frame = ladder.to_pandas()
    assert list(frame["spot"]) == [row.spot for row in ladder.rows]
    assert list(frame["regime"]) == [row.regime for row in ladder.rows]
    assert ladder.to_arrow().num_rows == len(frame)
    assert ladder.to_polars().height == len(frame)


@pytest.mark.parametrize("spots", [[], [0.0], [-1.0], [float("nan")], [float("inf")]])
def test_spots_the_tree_cannot_value_are_a_value_error(spots: list[float]) -> None:
    with pytest.raises(ValueError, match="share price"):
        convertible_spot_ladder(_bond(), _market(100.0), AS_OF, spots)


def test_missing_share_price_is_a_key_error() -> None:
    market = MarketContext().insert(DiscountCurve.flat("USD-IG", AS_OF, 0.04, "act_365f"))
    with pytest.raises(KeyError, match="TECH"):
        convertible_spot_ladder(_bond(), market, AS_OF, [100.0])


def test_ladder_round_trips() -> None:
    ladder = convertible_spot_ladder(_bond(), _market(100.0), AS_OF, [100.0])
    assert json.loads(ConvertibleSpotLadder.from_json(ladder.to_json()).to_json()) == json.loads(ladder.to_json())


def test_rows_follow_the_selected_model() -> None:
    bond, market = _bond(), _market(100.0)
    tf_row = convertible_spot_ladder(bond, market, AS_OF, [100.0], model="tsiveriotis_fernandes").rows[0]
    result = price_instrument(
        bond,
        market,
        AS_OF,
        model="tsiveriotis_fernandes",
        metrics=["delta", "bond_floor"],
    )
    assert tf_row.price == result.value.amount
    assert tf_row.delta == result.get_metric("delta")
    assert tf_row.bond_floor == result.get_metric("bond_floor")

    tree_row = convertible_spot_ladder(bond, market, AS_OF, [100.0], model="tree").rows[0]
    assert json.loads(tree_row.to_json()) == json.loads(
        convertible_spot_ladder(bond, market, AS_OF, [100.0]).rows[0].to_json()
    )
    assert tf_row.price != tree_row.price

    with pytest.raises(ValueError, match="tsiveriotis_fernandes"):
        convertible_spot_ladder(bond, market, AS_OF, [100.0], model="hull_white_1f")


def test_hedge_columns_are_set_at_the_market_share_price() -> None:
    ladder = convertible_spot_ladder(_bond(), _market(100.0), AS_OF, [90.0, 100.0, 110.0])
    below, market_row, above = ladder.rows
    assert (market_row.pnl, market_row.hedge_pnl, market_row.hedged_pnl) == (0.0, 0.0, 0.0)
    for row in (below, above):
        assert row.pnl == row.price - market_row.price
        assert row.hedge_pnl == -market_row.delta * (row.spot - 100.0)
        assert row.hedged_pnl > 0.0  # a convex convertible gains on both moves once hedged
    table = ladder.to_pandas()
    assert list(table.columns[-3:]) == ["pnl", "hedge_pnl", "hedged_pnl"]


def test_change_from_is_the_row_by_row_difference() -> None:
    bond = _bond()
    spots = [50.0, 150.0]
    before = convertible_spot_ladder(bond, _market(100.0), AS_OF, spots)
    after = convertible_spot_ladder(bond, _market(100.0).insert_price("TECH-VOL", 0.40), AS_OF, spots)
    change = after.change_from(before).to_pandas()
    assert list(change["spot"]) == spots
    assert list(change["price_change"]) == [a.price - b.price for a, b in zip(after.rows, before.rows, strict=True)]
    assert list(change["conversion_value_change"]) == [0.0, 0.0]
    with pytest.raises(ValueError, match="same share prices"):
        after.change_from(convertible_spot_ladder(bond, _market(100.0), AS_OF, [50.0]))
