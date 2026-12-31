from __future__ import annotations

from cProfile import Profile
from datetime import date
import json

import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import Portfolio, PortfolioAttribution, attribute_portfolio_pnl

AS_OF_T0 = "2025-01-15"
AS_OF_T1 = "2025-01-16"


def _portfolio_json(currency: str = "USD", base_currency: str = "USD") -> str:
    curve_id = f"{currency}-OIS"
    return json.dumps({
        "id": f"{currency}-ATTR",
        "as_of": AS_OF_T0,
        "base_currency": base_currency,
        "entities": {"FUND": {"id": "FUND"}},
        "positions": [
            {
                "position_id": f"{currency}-POS",
                "entity_id": "FUND",
                "instrument_id": f"{currency}-DEP",
                "instrument_spec": {
                    "type": "deposit",
                    "spec": {
                        "id": f"{currency}-DEP",
                        "notional": {"amount": "1000000", "currency": currency},
                        "start_date": AS_OF_T0,
                        "maturity": "2025-07-15",
                        "day_count": "act_360",
                        "business_day_convention": "modified_following",
                        "fixed_rate": "0.04",
                        "discount_curve_id": curve_id,
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    })


def _market(
    currency: str, as_of: str, discounts: tuple[float, float] = (0.98, 0.95), fx: float | None = None
) -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            f"{currency}-OIS",
            date.fromisoformat(as_of),
            [(0.0, 1.0), (0.5, discounts[0]), (1.0, discounts[1])],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    if fx is not None:
        matrix = FxMatrix(None)
        matrix.set_quotes([(Currency("EUR"), Currency("USD"), fx)])
        market.insert_fx(matrix)
    return market


def _ordered_two_position_portfolio_json() -> str:
    payload = json.loads(_portfolio_json())
    first = payload["positions"][0]
    second = json.loads(json.dumps(first))
    first["position_id"] = "USD-POS-Z"
    second["position_id"] = "USD-POS-A"
    second["instrument_id"] = "USD-DEP-2"
    second["instrument_spec"]["spec"]["id"] = "USD-DEP-2"
    payload["positions"] = [first, second]
    return json.dumps(payload)


def test_attribute_portfolio_pnl_returns_typed_aggregate_money_and_nested_json() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    market_t0 = _market("USD", AS_OF_T0)
    market_t1 = _market("USD", AS_OF_T1, discounts=(0.978, 0.948))

    result = attribute_portfolio_pnl(
        portfolio,
        market_t0,
        market_t1,
        AS_OF_T0,
        AS_OF_T1,
        "parallel",
    )

    assert isinstance(result, PortfolioAttribution)
    assert isinstance(result.total_pnl, Money)
    assert isinstance(result.rates_curves_pnl, Money)
    assert result.total_pnl.currency == Currency("USD")
    # Jan 15 opening PV, Jan 16 conditional roll and new Hagan-West
    # curve. Both comparisons are in USD with room for binary cancellation.
    assert result.total_pnl.amount == pytest.approx(-1886.7003025294, abs=1e-7)
    assert result.rates_curves_pnl.amount == pytest.approx(-1982.4824502754, abs=1e-7)
    assert result.result_invalid is False

    by_position = result.by_position
    assert list(by_position) == ["USD-POS"]
    assert by_position["USD-POS"].currency == "USD"

    report = result.reconciliation_check(1.0e-8)
    assert report.is_reconciled is True
    assert report.tolerance == pytest.approx(1.0e-8)
    assert abs(float(report.closure_error)) <= 1.0e-8

    restored = json.loads(result.to_json())
    assert restored["by_position"] == {key: json.loads(entry.to_json()) for key, entry in by_position.items()}
    assert restored["by_position"]["USD-POS"]["total_pnl"]["currency"] == "USD"
    assert restored["total_pnl"]["currency"] == "USD"


def test_attribute_portfolio_pnl_accepts_loaded_inputs_and_tracks_fx_translation() -> None:
    market_t0 = _market("EUR", AS_OF_T0, fx=1.10)
    market_t1 = _market("EUR", AS_OF_T1, fx=1.12)
    portfolio = Portfolio.from_json(_portfolio_json("EUR"))

    typed = attribute_portfolio_pnl(
        portfolio,
        market_t0,
        market_t1,
        AS_OF_T0,
        AS_OF_T1,
        "parallel",
    )
    from_json = attribute_portfolio_pnl(
        Portfolio.from_json(_portfolio_json("EUR")),
        MarketContext.from_json(market_t0.to_json()),
        MarketContext.from_json(market_t1.to_json()),
        AS_OF_T0,
        AS_OF_T1,
        "parallel",
    )

    assert typed.fx_translation_pnl.currency == Currency("USD")
    # Hagan-West first interval for 0.98/0.95 discounts at 0.5/1y:
    # the Jan 15 deposit PV is 999,919.09400562 EUR. USD moves by 0.02.
    assert typed.fx_translation_pnl.amount == pytest.approx(19_998.38188011247, abs=1e-7)
    assert json.loads(typed.to_json()) == json.loads(from_json.to_json())
    # Portfolio JSON text is not a portfolio: it goes through `Portfolio.from_json`.
    with pytest.raises(TypeError, match="'Portfolio'"):
        attribute_portfolio_pnl(_portfolio_json("EUR"), market_t0, market_t1, AS_OF_T0, AS_OF_T1, "parallel")
    # Market JSON text is not a market: it goes through the loader.
    with pytest.raises(TypeError, match="MarketContext"):
        attribute_portfolio_pnl(portfolio, market_t0.to_json(), market_t1, AS_OF_T0, AS_OF_T1, "parallel")
    with pytest.raises(TypeError, match="MarketContext"):
        attribute_portfolio_pnl(portfolio, market_t0, market_t1.to_json(), AS_OF_T0, AS_OF_T1, "parallel")


def test_portfolio_attribution_uses_native_config_without_json() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    opening = _market("USD", AS_OF_T0)
    closing = _market("USD", AS_OF_T1, discounts=(0.978, 0.948))
    config = FinstackConfig(rounding_mode="floor")
    wire_result = attribute_portfolio_pnl(
        portfolio, opening, closing, AS_OF_T0, AS_OF_T1, "parallel", json.loads(config.to_json())
    )

    with Profile() as calls:
        native_result = attribute_portfolio_pnl(portfolio, opening, closing, AS_OF_T0, AS_OF_T1, "parallel", config)

    called = {entry.code for entry in calls.getstats()}
    assert json.dumps.__code__ not in called
    assert json.loads.__code__ not in called
    assert native_result.total_pnl.amount == pytest.approx(-1886.7003025294, abs=1e-7)
    assert native_result.to_json() == wire_result.to_json()


def test_position_dataframe_is_position_id_plus_the_rust_wide_row() -> None:
    result = attribute_portfolio_pnl(
        Portfolio.from_json(_ordered_two_position_portfolio_json()),
        _market("USD", AS_OF_T0),
        _market("USD", AS_OF_T1, discounts=(0.978, 0.948)),
        AS_OF_T0,
        AS_OF_T1,
        "parallel",
    )

    position_ids = ["USD-POS-Z", "USD-POS-A"]
    assert list(result.by_position) == position_ids
    assert list(json.loads(result.to_json())["by_position"]) == position_ids

    frame = result.to_position_table().to_pandas()
    wide = result.by_position["USD-POS-Z"].to_pandas()

    assert list(frame.columns) == ["position_id", *wide.columns]
    assert list(frame["position_id"]) == position_ids
    assert list(frame["instrument_id"]) == ["USD-DEP", "USD-DEP-2"]
    assert frame["num_repricings"].dtype == "int64"
    assert frame["result_invalid"].dtype == "bool"
    for row in (wide.iloc[0], frame.iloc[0], frame.iloc[1]):
        assert row["total_pnl"] == pytest.approx(-1886.7003025294, abs=1e-7)
        assert row["rates_curves_pnl"] == pytest.approx(-1982.4824502754, abs=1e-7)
        assert row["currency"] == "USD"
