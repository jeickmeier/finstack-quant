"""Reciprocal NDF and total-trade rebate contracts through Python pricing."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import instrument_cashflows, price_instrument


def fixture(kind: str) -> tuple[dict[str, Any], dict[str, Any]]:
    root = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests"
    instrument = json.loads((root / "instruments/json_examples" / f"{kind}.json").read_text())
    market = json.loads((root / "fixtures/production_convertible.json").read_text())["market"]
    market["curves"][0]["base"] = "2024-01-02"
    market["prices"]["SPX-SPOT"] = {"unitless": 100.0}
    market["surfaces"] = json.loads((root / "fixtures/production_equity.json").read_text())["market"]["surfaces"]
    market["surfaces"][0]["id"] = "SPX-VOL"
    return instrument, market


@pytest.mark.parametrize("reciprocal", [False, True])
def test_ndf_quote_orientation_preserves_long_base_payoff(reciprocal: bool) -> None:
    instrument, market = fixture("ndf")
    spec = instrument["instrument"]["spec"]
    spec["notional"]["amount"] = "7000000"
    spec["contract_rate"] = 0.14285714285714285 if reciprocal else 7.0
    spec["observed_fixing"] = 0.125 if reciprocal else 8.0
    spec["quote_convention"] = "settlement_per_base" if reciprocal else "base_per_settlement"
    # The recorded fixing is known from its own date.
    result = price_instrument(
        instrument, MarketContext.from_json(json.dumps(market)), spec["fixing_date"], "discounting", []
    )
    assert result.value.amount == pytest.approx(-125_000.0, abs=1e-8)


@pytest.mark.parametrize("expired", [False, True])
def test_total_trade_rebate_and_paid_at_hit_state(expired: bool) -> None:
    instrument, market = fixture("barrier_option")
    spec = instrument["instrument"]["spec"]
    spec.update(div_yield_id=None, strike=100.0, observed_barrier_breached=True, monitoring={"type": "continuous"})
    spec["barrier"] = 120.0
    spec["quantity"] = 1000.0
    spec["rebate"]["amount"] = "25"
    spec["rebate_timing"] = "at_hit" if expired else "at_expiry"
    if expired:
        spec["at_hit_payment"] = {"status": "discharged", "hit_date": "2024-01-02", "discharge_date": "2024-01-02"}
    spec["expiry_fixing"] = 100.0
    result = price_instrument(
        instrument,
        MarketContext.from_json(json.dumps(market)),
        spec["expiry"] if expired else "2024-01-02",
        "barrier_bs_continuous",
        [],
    )
    assert result.value.amount == pytest.approx(0.0 if expired else 25.0, abs=1e-10)


def test_paid_and_unpaid_at_hit_require_evidence() -> None:
    instrument, market = fixture("barrier_option")
    spec = instrument["instrument"]["spec"]
    spec.update(observed_barrier_breached=True, rebate_timing="at_hit", monitoring={"type": "continuous"})
    spec["rebate"]["amount"] = "25"
    context = MarketContext.from_json(json.dumps(market))
    with pytest.raises((ValueError, RuntimeError), match="at_hit_payment"):
        price_instrument(instrument, context, spec["expiry"], "barrier_bs_continuous", [])
    spec["at_hit_payment"] = {"status": "unpaid", "hit_date": "2024-01-02", "due_date": spec["expiry"]}
    result = price_instrument(instrument, context, spec["expiry"], "barrier_bs_continuous", [])
    assert result.value.amount == 25.0


def quanto_fixture() -> dict[str, Any]:
    root = Path(__file__).resolve().parents[2] / "finstack-quant/valuations/tests/fixtures"
    return json.loads((root / "production_quanto_range.json").read_text())


def test_quanto_requires_the_fx_price() -> None:
    f = quanto_fixture()
    del f["market"]["prices"]["EURUSD"]
    without_fx_price = MarketContext.from_json(json.dumps(f["market"]))
    with pytest.raises(KeyError, match="EURUSD"):
        price_instrument(f["instrument"], without_fx_price, f["as_of"], "static_replication", [])


def test_quanto_rejects_asset_spot_currency_mismatch() -> None:
    f = quanto_fixture()
    f["market"]["prices"]["SPX-SPOT"]["price"]["currency"] = "USD"
    market = MarketContext.from_json(json.dumps(f["market"]))
    with pytest.raises(ValueError, match=r"(?i)currency"):
        price_instrument(f["instrument"], market, f["as_of"], "static_replication", [])


def test_discrete_barrier_contract_cannot_use_continuous_analytical_engine() -> None:
    instrument, market = fixture("barrier_option")
    spec = instrument["instrument"]["spec"]
    spec["div_yield_id"] = None
    spec["monitoring"] = {"type": "discrete", "observation_dates": [spec["expiry"]]}
    loaded = MarketContext.from_json(json.dumps(market))
    with pytest.raises(RuntimeError, match="continuous monitoring"):
        price_instrument(instrument, loaded, "2024-01-02", "barrier_bs_continuous", [])


def test_fixed_ndf_exports_only_settlement_cash() -> None:
    instrument, market = fixture("ndf")
    instrument["instrument"]["spec"]["observed_fixing"] = 7.30
    loaded = MarketContext.from_json(json.dumps(market))
    result = instrument_cashflows(instrument, loaded, "2025-03-14", "discounting")
    (row,) = result.flows
    assert row["kind"] == "derivative_settlement"
    assert row["currency"] == "USD"
    assert row.get("principal_delta") is None
    assert row.get("principal_date") is None
    pv = price_instrument(instrument, loaded, "2025-03-14", "discounting", [])
    assert float(row["native_pv"]["amount"]) == pytest.approx(pv.value.amount)


def test_variance_settlement_requires_the_preceding_close() -> None:
    instrument, market = fixture("variance_swap")
    spec = instrument["instrument"]["spec"]
    spec.update(
        start_date="2025-01-06",
        maturity="2025-01-08",
        settlement_date="2025-01-08",
        payment={"status": "unpaid"},
        publication={
            "as_of": "2025-01-08",
            "phase": "released",
            "source": "official",
            "version": "final",
            "basis": "raw",
        },
        previous_close_date="2025-01-03",
        realized_var_method="yang_zhang",
        open_series_id="bars",
        high_series_id="bars",
        low_series_id="bars",
        close_series_id="bars",
    )
    market["series"] = [
        {
            "id": "bars",
            "authority": {"source": "official", "version": "final", "basis": "raw"},
            "interpolation": "step",
            "extrapolation": "error",
            "observations": [
                ["2025-01-03", 100.0],
                ["2025-01-06", 110.0],
                ["2025-01-07", 110.0],
                ["2025-01-08", 110.0],
            ],
        }
    ]
    loaded = MarketContext.from_json(json.dumps(market))
    del spec["previous_close_date"]
    with pytest.raises((ValueError, RuntimeError), match="previous_close_date"):
        price_instrument(instrument, loaded, spec["maturity"], "discounting", [])
