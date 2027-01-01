"""Behavioral contracts shared with the WASM valuation facade."""

from __future__ import annotations

import copy
import json
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import price_instrument

_FIXTURES = json.loads(
    (
        Path(__file__).parents[2] / "finstack-quant/valuations/tests/fixtures/valuation_binding_regressions.json"
    ).read_text()
)
_MARKET = MarketContext.from_json(json.dumps(_FIXTURES["market"]))


@pytest.mark.parametrize("model", ["black76", "static_replication"])
@pytest.mark.parametrize("missing", ["curves", "surfaces"])
def test_cms_missing_market_data_preserves_key_error(model: str, missing: str) -> None:
    market = copy.deepcopy(_FIXTURES["market"])
    market[missing] = []
    loaded = MarketContext.from_json(json.dumps(market))
    with pytest.raises(KeyError, match="USD-"):
        price_instrument(_FIXTURES["cms"], loaded, "2025-01-02", model)


@pytest.mark.parametrize("model", ["black76", "static_replication"])
def test_cms_invalid_contract_preserves_value_error(model: str) -> None:
    instrument = copy.deepcopy(_FIXTURES["cms"])
    instrument["instrument"]["spec"]["accrual_fractions"] = []
    with pytest.raises(ValueError, match="vectors must have equal length"):
        price_instrument(instrument, _MARKET, "2025-01-02", model)


def test_metric_fixing_requirement_preserves_value_error() -> None:
    instrument = copy.deepcopy(_FIXTURES["cms"])
    instrument["instrument"]["spec"].update(
        fixing_dates=["2025-01-03"],
        payment_dates=["2025-04-03"],
        replication_support={"lower": 0.000001, "upper": 0.20},
        metric_pricing_overrides={"theta_period": {"count": 2, "unit": "days"}},
    )
    market = copy.deepcopy(_FIXTURES["market"])
    surface = market["surfaces"][0]
    surface["expiries"] = [0.001, *surface["expiries"]]
    ncols = len(surface["secondary_values"])
    surface["vols_row_major"] = [0.0] * (len(surface["expiries"]) * ncols)
    loaded = MarketContext.from_json(json.dumps(market))
    with pytest.raises(ValueError, match=r"(?i)fixing"):
        price_instrument(instrument, loaded, "2025-01-02", "static_replication", ["theta"])


def test_commodity_mc_details_survive_binding_and_scale_with_position() -> None:
    instrument = copy.deepcopy(_FIXTURES["commodity"])

    def price() -> dict:
        result = price_instrument(instrument, _MARKET, "2025-01-02", "monte_carlo_schwartz_smith")
        return json.loads(result.to_json())

    base = price()
    replay = price()
    assert base["value"] == replay["value"]
    assert base["details"] == replay["details"], "same seed and contract must replay exactly"
    assert base["details"]["type"] == "monte_carlo"
    details = base["details"]["data"]
    assert details["standard_error"] > 0
    assert details["estimator_paths"] == details["simulated_paths"] == 2000
    assert details["seed"] == "42"
    assert len(details["time_grid"]) == 2
    assert details["time_grid"][0] == 0
    assert details["sampling"]["type"] == "independent"
    # Independent Python single-step exact joint Gaussian terminal transition
    # using Random123 Philox4x32-10 path streams, Box-Muller (ln(1-u1)) and exact
    # OU covariance (closed-form Black-76 price 9324.394832693875, terminal log
    # variance 0.04656111877908, DF 0.986402162279486).
    assert float(base["value"]["amount"]) == pytest.approx(9535.518853626683, abs=1e-8)
    assert details["standard_error"] == pytest.approx(291.94404709833026, abs=1e-9)
    instrument["instrument"]["spec"]["quantity"] = 10_000
    scaled = price()
    assert float(scaled["value"]["amount"]) == pytest.approx(95_355.18853626683, abs=1e-7)
    assert scaled["details"]["data"]["standard_error"] == pytest.approx(2919.4404709833025, abs=1e-8)


def test_metric_missing_volatility_preserves_key_error() -> None:
    # Black pricing and its surface vega require the declared WTI-VOL surface.
    with pytest.raises(KeyError, match="WTI-VOL"):
        price_instrument(
            _FIXTURES["commodity"],
            _MARKET,
            "2025-01-02",
            "black76",
            ["vega"],
        )


def test_commodity_mc_rejects_black_surface_volatility_risk() -> None:
    with pytest.raises(ValueError, match="Black surface vega, vanna and volga are not supported"):
        price_instrument(
            _FIXTURES["commodity"],
            _MARKET,
            "2025-01-02",
            "monte_carlo_schwartz_smith",
            ["vega"],
        )


# Independent Decimal Hagan-West discounting and log-linear projection
# with QuantLib 1.43 US Settlement dates. The 10Y swap starting Jan 6,
# 2026 pays semiannual fixed against quarterly float, par 0.03011477298258.
@pytest.mark.parametrize(
    ("strike", "expected_usd"),
    [("0.00001", 72_458.56196685834), ("0.02", 24_345.040082615822), ("0.03", 276.24474282466645), ("0.04", 0.0)],
)
@pytest.mark.parametrize("model", ["black76", "static_replication"])
def test_cms_replication_zero_volatility_matches_discounted_intrinsic(
    model: str, strike: str, expected_usd: float
) -> None:
    instrument = copy.deepcopy(_FIXTURES["cms"])
    instrument["instrument"]["spec"]["strike"] = strike
    instrument["instrument"]["spec"]["replication_support"] = {"lower": 0.000001, "upper": 0.20}
    market = copy.deepcopy(_FIXTURES["market"])
    surface = market["surfaces"][0]
    surface["secondary_values"] = [0.000005, *surface["secondary_values"]]
    surface["vols_row_major"] = [0.0] * (len(surface["expiries"]) * len(surface["secondary_values"]))
    loaded = MarketContext.from_json(json.dumps(market))
    result = price_instrument(instrument, loaded, "2025-01-02", model)
    assert result.price == pytest.approx(expected_usd, abs=1e-7)


@pytest.mark.parametrize(
    ("model", "as_of", "expected_usd"),
    [
        # USD 5 intrinsic per barrel on 1,000 barrels at expiry.
        ("black76", "2025-06-15", 5_000.0),
        # Same independent 2,000-path single-step exact transition as the diagnostics test.
        ("monte_carlo_schwartz_smith", "2025-01-02", 9535.518853626683),
    ],
)
def test_commodity_spot_money_currency_is_checked(model: str, as_of: str, expected_usd: float) -> None:
    instrument = _FIXTURES["commodity"]
    market = copy.deepcopy(_FIXTURES["market"])

    def price() -> float:
        return price_instrument(instrument, MarketContext.from_json(json.dumps(market)), as_of, model).price

    assert price() == pytest.approx(expected_usd, abs=1e-8)
    market["prices"]["WTI-SPOT"] = {"price": {"amount": "80", "currency": "USD"}}
    assert price() == pytest.approx(expected_usd, abs=1e-8)
    market["prices"]["WTI-SPOT"]["price"]["currency"] = "EUR"
    with pytest.raises(ValueError, match="Currency mismatch: expected USD, got EUR"):
        price()
