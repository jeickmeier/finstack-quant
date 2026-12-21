"""Independent historical SIMM v2.6 parameter and concentration vectors."""

import json

import pytest

from finstack_quant.core.money import Money
from finstack_quant.margin import CsaSpec, FrtbSbaEngine, FrtbSensitivities, SimmCalculator, SimmSensitivities


# SIMM v2.6 5Y weights are 60, 23 and 97 for a USD 100 sensitivity.
@pytest.mark.parametrize(("currency", "expected"), [("USD", 6_000.0), ("JPY", 2_300.0), ("BRL", 9_700.0)])
def test_ir_currency_weights(currency: str, expected: float) -> None:
    sensitivities = SimmSensitivities("USD")
    sensitivities.add_ir_delta(currency, "5Y", 100.0)
    result = SimmCalculator().calculate_from_sensitivities(sensitivities, "USD", "2025-01-15")
    assert result.amount.amount == pytest.approx(expected)


def test_cq_raw_concentration() -> None:
    sensitivities = SimmSensitivities("USD")
    sensitivities.add_credit_qualifying_delta("financial", "BANK", "5Y", 100_000.0)
    result = SimmCalculator().calculate_from_sensitivities(sensitivities, "USD", "2025-01-15")
    assert result.amount.amount == pytest.approx(9_000_000.0)


def test_fx_percent_risk_and_raw_concentration() -> None:
    sensitivities = SimmSensitivities("USD")
    sensitivities.add_fx_delta("EUR", 10_000_000.0)
    result = SimmCalculator().calculate_from_sensitivities(sensitivities, "USD", "2025-01-15")
    assert result.amount.amount == pytest.approx(74_000_000.0)


def test_girr_vega_underlying_decay() -> None:
    sensitivities = FrtbSensitivities("USD")
    sensitivities.add_girr_vega("USD", "5Y", "1Y", 100.0)
    sensitivities.add_girr_vega("USD", "5Y", "5Y", 100.0)
    result = FrtbSbaEngine(scenarios=["medium"], risk_classes=["girr"]).calculate(sensitivities)
    # Independent medium-correlation GIRR vega control for 1Y and 5Y underlyings.
    assert result.total == pytest.approx(198.02976741653378)


def test_curvature_scales_expiries_before_netting() -> None:
    # Same equity factor: equal and opposite volatility-weighted vegas do not
    # offset curvature when one expires in 14 days and the other in 365 days.
    inputs = [
        {
            "risk_class": "equity",
            "bucket": "residual",
            "factor": "ACME",
            "risk_tenor": None,
            "expiry_tenor": tenor,
            "volatility_weighted_vega": amount,
        }
        for tenor, amount in [("2W", 1000.0), ("1Y", -1000.0)]
    ]
    sensitivities = SimmSensitivities.from_json(json.dumps({"base_currency": "USD", "curvature": inputs}))
    result = SimmCalculator().calculate_from_sensitivities(sensitivities, "USD", "2025-01-15")
    # Independent SIMM curvature control using 14/365-day expiries and the 99.5% normal quantile.
    assert result.amount.amount == pytest.approx(3_190.2037081622536)


def test_csa_im_collateral_terms_preserve_gross_and_apply_signed_mta() -> None:
    im_params = {
        "methodology": "simm",
        "mpor_days": 40,
        "threshold": Money(10_000, "USD"),
        "mta": Money(1500, "USD"),
        "segregated": True,
    }
    csa = CsaSpec.usd_regulatory("USD-OIS").to_builder().im_params(im_params).build()
    result = csa.apply_im_terms(24_000.0, 13_000.0)
    assert result.gross_initial_margin == Money(24_000, "USD")
    assert result.required_collateral == Money(14_000, "USD")
    assert result.current_collateral == Money(13_000, "USD")
    assert result.transfer == Money(0, "USD")
    assert result.segregated
    assert str(result.gross_initial_margin.currency) == "USD"
    # IM is already MPOR-adjusted. Applying contract terms must not scale it again.
    boundary = csa.to_builder().im_params(im_params | {"mta": Money(1000, "USD"), "segregated": False}).build()
    assert boundary.apply_im_terms(24_000.0, 13_000.0).transfer == Money(1_000, "USD")
    returned = boundary.apply_im_terms(24_000.0, 16_000.0)
    assert returned.transfer == Money(-2_000, "USD")
    assert not returned.segregated
    for invalid in [-1.0, float("nan"), float("inf")]:
        with pytest.raises(ValueError, match=r"finite|nonnegative|non-negative"):
            csa.apply_im_terms(invalid, 0.0)
        with pytest.raises(ValueError, match=r"finite|nonnegative|non-negative"):
            csa.apply_im_terms(24_000.0, invalid)


@pytest.mark.parametrize(
    ("methodology", "mpor_days", "segregated"),
    [("simm", 10, True), ("schedule", 10, True), ("clearing_house", 5, False), ("haircut", 2, False)],
)
def test_csa_builder_preserves_im_segregation(methodology: str, mpor_days: int, segregated: bool) -> None:
    terms = {
        "methodology": methodology,
        "mpor_days": mpor_days,
        "threshold": Money(0, "USD"),
        "mta": Money(0, "USD"),
        "segregated": segregated,
    }
    original = CsaSpec.usd_regulatory("USD-OIS")
    assert original.to_builder().im_params(terms).build().im_segregated is segregated
    assert (
        original.to_builder().im_params(terms | {"segregated": not segregated}).build().im_segregated is not segregated
    )


def test_instrument_roundtrip_preserves_csa_owned_no_im_election() -> None:
    """The public instrument wire carries one agreement without duplicate elections."""
    from finstack_quant.valuations.instruments import InterestRateSwap

    csa = json.loads(CsaSpec.usd_regulatory("USD-OIS").to_json())
    csa["im_params"] = None
    csa["vm_params"]["frequency"] = "weekly"
    csa["vm_params"]["settlement_lag"] = 3
    spec = {"csa": csa, "clearing_status": "bilateral"}
    payload = json.loads(InterestRateSwap.example().to_json())
    payload["instrument"]["spec"]["margin_spec"] = spec
    swap = InterestRateSwap.from_json(json.dumps(payload))
    canonical = {"csa": {k: v for k, v in csa.items() if k != "im_params"}, "clearing_status": "bilateral"}
    assert swap.margin_spec == canonical
    assert json.loads(swap.to_json())["instrument"]["spec"]["margin_spec"] == canonical
    for retired in ["im_methodology", "vm_frequency", "settlement_lag"]:
        payload["instrument"]["spec"]["margin_spec"] = spec | {retired: "simm"}
        with pytest.raises(ValueError, match="unknown field"):
            InterestRateSwap.from_json(json.dumps(payload))
