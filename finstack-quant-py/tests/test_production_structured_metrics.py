"""Independent structured-credit accrued-interest and effective-rate contracts."""

import json
import math
from pathlib import Path

import pytest

from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import StructuredCredit, price_instrument


def fixture() -> dict:
    result = json.loads(
        (
            Path(__file__).resolve().parents[2]
            / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
        ).read_text()
    )
    spec = result["instrument"]["instrument"]["spec"]
    spec["loss_recognition"] = "at_liquidation"
    spec["loss_allocation"] = "par_preserving"
    spec["prepayment_spec"] = {"cpr": 0.0, "curve": "constant"}
    spec["default_spec"] = {"cdr": 0.0, "curve": "constant"}
    return result


def test_cox_pool_prices_annual_intensities_above_one() -> None:
    f = fixture()
    market = MarketContext.from_json(json.dumps(f["market"]))
    spec = f["instrument"]["instrument"]["spec"]
    # A one-month, zero-coupon, zero-recovery note loses its full face on default.
    maturity = "2024-02-01"
    spec.update(
        frequency={"unit": "months", "count": 1},
        first_payment_date=maturity,
        maturity=maturity,
        recovery_spec={"curve": "constant", "rate": 0, "lag_months": 0},
    )
    spec["pool"]["assets"][0].update(maturity=maturity, rate=0)
    note = spec["tranches"]["tranches"][0]
    note.update(maturity=maturity, coupon={"fixed": {"rate": "0"}})
    # Offline exponential survival at 1/12 year on USD 100m face.
    # USD 0.0001 is one trillionth of face, the original fractional tolerance.
    for hazard, expected_loss in [
        (1.0, 7_995_558.537067675),
        (2.0, 15_351_827.510938592),
        (12.0, 63_212_055.882855766),
    ]:
        spec["stochastic_default_spec"] = {
            "model": "lognormal_intensity",
            "base_hazard": hazard,
            "log_loading": 0,
            "mean_reversion": 0,
        }
        spec["stochastic_seed"] = 42
        deal = StructuredCredit.from_json(json.dumps(f["instrument"]))
        result = deal.price_stochastic(market, f["as_of"], num_paths=8, antithetic=True)
        assert result.expected_loss.amount == pytest.approx(expected_loss, abs=1e-4, rel=0)


@pytest.mark.parametrize("cdr", [0.0, 0.9])
def test_seasoned_accrued_precedes_projected_losses(cdr: float) -> None:
    f = fixture()
    f["instrument"]["instrument"]["spec"]["default_spec"]["cdr"] = cdr
    result = price_instrument(
        f["instrument"],
        MarketContext.from_json(json.dumps(f["market"])),
        "2024-02-15",
        "discounting",
        ["accrued"],
    )
    # 100m opening face * 6% annual coupon * 45 actual/360 days.
    assert result.get_metric("accrued") == pytest.approx(750_000.0, abs=1e-6)


def test_effective_model_rates() -> None:
    f = fixture()
    spec = f["instrument"]["instrument"]["spec"]
    spec["prepayment_spec"]["cpr"] = 0.36
    spec["default_spec"]["cdr"] = 0.07
    result = price_instrument(
        f["instrument"],
        MarketContext.from_json(json.dumps(f["market"])),
        f["as_of"],
        "discounting",
        ["cpr", "cdr"],
    )
    assert result.get_metric("cpr") == pytest.approx(0.36, abs=1e-12)
    assert result.get_metric("cdr") == pytest.approx(0.07, abs=1e-12)


def test_recovery_risk_uses_credit_model_recovery() -> None:
    f = fixture()
    spec = f["instrument"]["instrument"]["spec"]
    spec["default_spec"]["cdr"] = 0.03
    spec["recovery_spec"]["rate"] = 0.55
    result = price_instrument(
        f["instrument"],
        MarketContext.from_json(json.dumps(f["market"])),
        f["as_of"],
        "discounting",
        ["recovery01"],
    )
    assert abs(result.get_metric("recovery01")) > 1.0


def test_clean_dirty_settlement_target_and_typed_date() -> None:
    from datetime import date

    from finstack_quant.valuations.instruments import (
        StructuredCredit,
        tranche_metrics,
        tranche_oas,
    )

    f = fixture()
    spec = f["instrument"]["instrument"]["spec"]
    spec["quote_settlement_date"] = "2024-05-15"
    deal = StructuredCredit.from_json(json.dumps(f["instrument"]))
    assert deal.quote_settlement_date == date(2024, 5, 15)
    builder = StructuredCredit.builder()
    assert builder.quote_settlement_date(date(2024, 5, 15)) is builder
    as_of = "2024-02-15"
    market = MarketContext.from_json(json.dumps(f["market"]))
    base = price_instrument(
        f["instrument"],
        market,
        as_of,
        "discounting",
        ["accrued", "clean_price", "dirty_price", "clean_price_pct", "dirty_price_pct"],
    )
    # Offline ACT/360 quarterly coupons on USD 100m, 44 days accrued.
    # QuantLib 1.43 NYSE Following payment dates. Discount from 15 May
    # on the flat 3% ACT/365F curve. CS01 is a +1bp cash spread move.
    clean, dirty = 125.60037000793791, 126_333_703.34127124
    assert base.get_metric("accrued") == pytest.approx(733_333.3333333333, abs=1e-6)
    assert base.get_metric("clean_price") == pytest.approx(125_600_370.00793791, abs=1e-6)
    assert base.get_metric("dirty_price") == pytest.approx(dirty, abs=1e-6)
    assert base.get_metric("clean_price_pct") == pytest.approx(clean, abs=1e-12)
    assert base.get_metric("dirty_price_pct") == pytest.approx(126.33370334127125, abs=1e-10)
    tranche_id = spec["tranches"]["tranches"][0]["id"]
    metrics = tranche_metrics(deal, tranche_id, market, as_of, clean)
    assert abs(metrics.z_spread_bp) < 1e-6
    assert metrics.cs01 == pytest.approx(-95_366.685535621, abs=1e-6)
    assert metrics.spread_duration == pytest.approx(7.548792049418742, abs=1e-10)
    config = {
        "num_paths": 1,
        "stochastic_rates": False,
        "stochastic_credit": False,
        "hw1f_mean_reversion": 0.05,
        "hw1f_sigma": 0.01,
        "prepay_beta": 7.0,
        "credit_loading": 0.3,
        "seed": "42",
        "tolerance": 1e-12,
    }
    oas = tranche_oas(deal, tranche_id, market, as_of, clean, config)
    assert abs(oas.oas) < 1e-8
    assert oas.model_price == pytest.approx(clean, abs=1e-8)
    for quote in [{"quoted_clean_price_pct": clean}, {"quoted_dirty_price_currency": dirty}]:
        spec["instrument_pricing_overrides"] = {"market_quotes": quote}
        priced = price_instrument(
            f["instrument"],
            market,
            as_of,
            "discounting",
            ["z_spread", "cs01", "spread_duration"],
        )
        assert abs(priced.get_metric("z_spread")) < 1e-8
        assert priced.get_metric("cs01") == pytest.approx(-95_366.685535621, abs=1e-6)
        assert priced.get_metric("spread_duration") == pytest.approx(7.548792049418742, abs=1e-10)


def test_paid_down_note_keeps_cash_and_null_quotes() -> None:
    from finstack_quant.valuations.instruments import tranche_metrics

    f = fixture()
    note = f["instrument"]["instrument"]["spec"]["tranches"]["tranches"][0]
    note["current_balance"]["amount"] = "0"
    market = MarketContext.from_json(json.dumps(f["market"]))
    deal = StructuredCredit.from_json(json.dumps(f["instrument"]))
    result = tranche_metrics(deal, note["id"], market, f["as_of"])
    assert math.isfinite(result.pv)
    assert result.clean_price_pct is None
    assert result.dirty_price_pct is None
    assert result.target_price_pct is None
    assert json.loads(result.to_json())["dirty_price_pct"] is None


@pytest.mark.parametrize(
    ("compounding", "expected"),
    [("quarterly", 317.0494274489677), ("semi_annual", 320.6927417474550), ("periodic(1)", 328.1104877405139)],
)
def test_deal_quotes_its_spreads_on_its_own_compounding(compounding: str, expected: float) -> None:
    """Quarterly on the CLO, another basis when the deal says so."""
    from finstack_quant.valuations.instruments import StructuredCredit, tranche_metrics

    f = fixture()
    deal = StructuredCredit.from_json(json.dumps(f["instrument"]))
    assert str(deal.quote_compounding) == "quarterly"
    deal = deal.to_builder().quote_compounding(compounding).build()
    assert str(deal.quote_compounding) == compounding
    tranche_id = f["instrument"]["instrument"]["spec"]["tranches"]["tranches"][0]["id"]
    market = MarketContext.from_json(json.dumps(f["market"]))
    # The semiannual spread is bisected offline at a clean 99.25, which settles at
    # par on 2024-02-15. On this flat 3% curve the one compounded n times a
    # year is n(e^((r+c)/n) - e^(r/n)), with c the continuous spread.
    metrics = tranche_metrics(deal, tranche_id, market, "2024-02-15", 99.25)
    assert metrics.z_spread_bp == pytest.approx(expected, abs=1e-5)
