import json
import pickle

import pytest

from finstack_quant.core.money import Money
from finstack_quant.margin import (
    CollateralAssetClass,
    CsaSpec,
    DrcPosition,
    FrtbSbaEngine,
    FrtbSensitivities,
    ImMethodology,
    MarginCallType,
    MarginTenor,
    OtcMarginSpec,
    SimmCreditClassification,
)
from finstack_quant.valuations.instruments import InterestRateSwap


@pytest.mark.parametrize(
    ("value", "constant_name", "wire_label"),
    [
        (ImMethodology.SIMM, "SIMM", "simm"),
        (MarginTenor.DAILY, "DAILY", "daily"),
        (MarginCallType.VARIATION_MARGIN_POST, "VARIATION_MARGIN_POST", "variation_margin_post"),
        (CollateralAssetClass.CASH, "CASH", "cash"),
    ],
)
def test_margin_enums_pickle_through_variant_factory(
    value: ImMethodology | MarginTenor | MarginCallType | CollateralAssetClass,
    constant_name: str,
    wire_label: str,
) -> None:
    assert value.__reduce__() == (getattr, (type(value), constant_name))
    assert str(value) == wire_label
    assert repr(value) == f"{type(value).__name__}.{constant_name}"
    restored = pickle.loads(pickle.dumps(value))  # noqa: S301 - locally generated pickle
    assert restored == value
    assert repr(restored) == repr(value)
    assert str(restored) == str(value)
    assert hash(restored) == hash(value)


def test_csa_explicit_terms_and_independent_edit() -> None:
    regulatory = CsaSpec.usd_regulatory("USD-OIS")
    updated = regulatory.to_builder().vm_threshold(Money(250_000, "USD"), Money(50_000, "USD")).im_params(None).build()
    assert updated.vm_threshold == Money(250_000, "USD")
    assert not updated.requires_im
    assert regulatory.vm_threshold == Money(0, "USD")
    assert regulatory.requires_im

    with pytest.raises(ValueError, match="calendar_id"):
        CsaSpec.builder("CSA-EXPLICIT", "USD", "USD-OIS").build()
    with pytest.raises(ValueError, match="denominated in USD"):
        regulatory.to_builder().vm_threshold(Money(1000, "EUR"), Money(100, "USD")).build()


def test_threshold_edit_preserves_custom_vm_terms() -> None:
    original = (
        CsaSpec
        .usd_regulatory("USD-OIS")
        .to_builder()
        .vm_params({
            "threshold": Money(1000, "USD"),
            "mta": Money(500, "USD"),
            "rounding": Money(250, "USD"),
            "independent_amount": Money(50_000, "USD"),
            "frequency": "daily",
            "settlement_lag": 1,
        })
        .build()
    )
    modified = original.to_builder().vm_threshold(Money(2_000, "USD"), Money(750, "USD")).build()
    assert (modified.vm_threshold, modified.vm_mta) == (Money(2_000, "USD"), Money(750, "USD"))
    assert modified.vm_rounding == original.vm_rounding == Money(250, "USD")
    assert modified.vm_independent_amount == original.vm_independent_amount == Money(50_000, "USD")


def test_typed_otc_spec_attaches_to_existing_rates_trade() -> None:
    csa = CsaSpec.usd_regulatory("USD-OIS")
    spec = OtcMarginSpec.bilateral_simm(csa).with_simm_credit_classification(SimmCreditClassification.non_qualifying())
    # Exercise the same margin metadata route as an authored IRS.
    trade = InterestRateSwap.example()
    builder = InterestRateSwap.builder()
    doc = trade.to_dict()
    result = (
        builder
        .id("IRS-TYPED-CSA")
        .notional(trade.notional)
        .fixed_leg(trade.fixed_leg)
        .float_leg(trade.float_leg)
        .side(doc["side"])
        .margin_spec(spec)
        .build()
    )
    assert result.margin_spec == json.loads(spec.to_json())


def test_native_drc_position_validates_before_aggregation() -> None:
    kwargs = {
        "issuer": "ACME",
        "jtd_amount": 1_000_000.0,
        "rating_bucket": 3,
        "sector": "corporate",
        "seniority": "senior_unsecured",
        "maturity_years": 1.0,
    }
    sens = FrtbSensitivities("USD")
    sens.add_drc_position(DrcPosition(**kwargs))
    assert FrtbSbaEngine().calculate(sens).drc == pytest.approx(22500.0)  # 75% LGD, A rating at 3%.
    with pytest.raises(ValueError, match="maturity"):
        DrcPosition(**(kwargs | {"maturity_years": -1.0}))


def test_vm_rounding_is_a_typed_builder_term() -> None:
    regulatory = CsaSpec.usd_regulatory("USD-OIS")
    exact = regulatory.to_builder().vm_rounding(Money(0, "USD")).vm_threshold(Money(0, "USD"), Money(0, "USD")).build()
    assert exact.vm_rounding == Money(0, "USD")
    assert exact.vm_settlement_lag == regulatory.vm_settlement_lag
    with pytest.raises(ValueError, match="rounding"):
        regulatory.to_builder().vm_rounding(Money(-1, "USD")).build()
