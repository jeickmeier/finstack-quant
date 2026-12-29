import json
import pickle

import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.money import Money
from finstack_quant.margin import (
    ClearingStatus,
    CollateralAssetClass,
    CsaSpec,
    DrcPosition,
    EligibleCollateralSchedule,
    FrtbSbaEngine,
    FrtbSensitivities,
    ImMethodology,
    MarginCallType,
    MarginTenor,
    OtcMarginSpec,
    SimmCalculator,
    SimmCreditClassification,
    SimmSensitivities,
)
from finstack_quant.valuations.instruments import (
    EquityTotalReturnSwap,
    FiIndexTotalReturnSwap,
    InterestRateSwap,
)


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


def test_csa_builder_im_simm_in_place_identity_and_consumed_rejection() -> None:
    builder = CsaSpec.builder("CSA-SIMM", "USD", "USD-OIS")
    assert builder is builder.calendar_id("usny")
    assert builder is builder.vm_params({
        "threshold": Money(0, "USD"),
        "mta": Money(500_000, "USD"),
        "rounding": Money(10_000, "USD"),
        "independent_amount": Money(0, "USD"),
        "frequency": "daily",
        "settlement_lag": 1,
    })
    assert builder is builder.vm_rounding(Money(0, "USD"))
    assert builder is builder.eligible_collateral(EligibleCollateralSchedule.cash_only())
    assert builder is builder.im_simm()

    built = builder.build()
    assert built.im_methodology == ImMethodology.SIMM
    assert built.im_mpor_days == 10
    assert built.im_threshold == Money(50_000_000, "USD")
    assert built.im_segregated is True
    assert built.vm_rounding == Money(0, "USD")

    with pytest.raises(ValueError, match="consumed"):
        builder.build()
    with pytest.raises(ValueError, match="consumed"):
        builder.vm_rounding(Money(10_000, "USD"))
    with pytest.raises(ValueError, match="consumed"):
        builder.im_simm()


def test_h12_getters_and_f17_otc_margin_spec_helpers() -> None:
    qual = SimmCreditClassification.qualifying("financial")
    assert qual.risk_class == "qualifying"
    assert qual.sector == "financial"

    non_qual = SimmCreditClassification.non_qualifying()
    assert non_qual.risk_class == "non_qualifying"
    assert non_qual.sector is None

    bilateral = OtcMarginSpec.usd_bilateral("USD-OIS")
    assert bilateral.base_currency == "USD"
    assert bilateral.csa.base_currency == "USD"
    assert bilateral.clearing_status == ClearingStatus.bilateral()
    assert bilateral.is_bilateral is True
    assert bilateral.is_cleared is False
    assert bilateral.ccp is None
    assert bilateral.simm_credit_classification is None
    assert bilateral.get_im_methodology() == ImMethodology.SIMM
    assert bilateral.validate() is None
    with pytest.raises(ValueError, match="simm_credit_classification"):
        bilateral.validate_for_credit()

    credit_bilateral = bilateral.with_simm_credit_classification(qual)
    assert credit_bilateral.simm_credit_classification is not None
    assert credit_bilateral.simm_credit_classification.risk_class == "qualifying"
    assert credit_bilateral.simm_credit_classification.sector == "financial"
    assert credit_bilateral.validate_for_credit() is None

    no_im_csa = CsaSpec.usd_regulatory("USD-OIS").to_builder().im_params(None).build()
    no_im_spec = OtcMarginSpec.bilateral_simm(no_im_csa)
    assert no_im_spec.get_im_methodology() is None
    assert no_im_spec.validate() is None
    assert no_im_spec.validate_for_credit() is None

    cleared = OtcMarginSpec.cleared("LCH", "EUR", "EUR-ESTR")
    assert cleared.is_cleared is True
    assert cleared.is_bilateral is False
    assert cleared.ccp == "LCH"
    assert cleared.clearing_status == ClearingStatus.cleared("LCH")
    assert cleared.base_currency == "EUR"
    assert cleared.get_im_methodology() == ImMethodology.CLEARING_HOUSE
    assert cleared.validate() is None
    assert cleared.validate_for_credit() is None

    with pytest.raises(ValueError, match="collateral curve id"):
        OtcMarginSpec.usd_bilateral("   ")

    drc = DrcPosition(
        issuer="ACME",
        maturity_years=2.5,
        jtd_amount=1_000_000.0,
        rating_bucket=3,
        sector="corporate",
        seniority="senior_unsecured",
        pnl_adjustment=-12_500.0,
    )
    assert drc.issuer == "ACME"
    assert drc.maturity_years == 2.5
    assert drc.jtd_amount == 1_000_000.0
    assert drc.rating_bucket == 3
    assert drc.sector == "corporate"
    assert drc.seniority == "senior_unsecured"
    assert drc.pnl_adjustment == -12_500.0

    drc_default = DrcPosition(
        issuer="SOV",
        maturity_years=5.0,
        jtd_amount=250_000.0,
        rating_bucket=1,
        sector="sovereign",
        seniority="covered_bond",
    )
    assert drc_default.pnl_adjustment == 0.0
    assert drc_default.sector == "sovereign"
    assert drc_default.seniority == "covered_bond"


def test_f17_simm_calculator_with_mpor_copy_on_write_and_validation() -> None:
    sens = SimmSensitivities("USD")
    sens.add_ir_delta("USD", "5Y", 50_000.0)

    base = SimmCalculator("v2_6")
    mpor20 = base.with_mpor(20)
    assert base.mpor_days == 10
    assert mpor20.mpor_days == 20
    # Independent worksheet: 50,000 * 60 = 3,000,000 at 10d; * sqrt(2) at 20d.
    im10 = base.calculate_from_sensitivities(sens, "USD", "2025-01-15")
    im20 = mpor20.calculate_from_sensitivities(sens, "USD", "2025-01-15")
    assert im10.amount.amount == pytest.approx(3_000_000.0, abs=1e-6)
    assert im20.amount.amount == pytest.approx(4_242_640.687119285, abs=1e-6)
    assert im20.mpor_days == 20

    overlay = SimmCalculator.from_finstack_config("v2_6", FinstackConfig()).with_mpor(5)
    assert overlay.mpor_days == 5
    im5 = overlay.calculate_from_sensitivities(sens, "USD", "2025-01-15")
    assert im5.amount.amount == pytest.approx(2_121_320.3435596424, abs=1e-6)

    with pytest.raises(ValueError, match="SIMM MPOR must be positive"):
        base.with_mpor(0)
    with pytest.raises(ValueError, match="SIMM MPOR must be positive"):
        SimmCalculator("v2_6", 0)


def test_f17_trs_builders_accept_typed_dict_and_none_margin_spec() -> None:
    typed_spec = OtcMarginSpec.usd_bilateral("USD-OIS")
    wire_spec = json.loads(typed_spec.to_json())

    for cls in (EquityTotalReturnSwap, FiIndexTotalReturnSwap):
        example = cls.example()

        with_typed = example.to_builder().margin_spec(typed_spec).build()
        assert with_typed.margin_spec == wire_spec

        with_dict = example.to_builder().margin_spec(wire_spec).build()
        assert with_dict.margin_spec == wire_spec

        cleared = with_typed.to_builder().margin_spec(None).build()
        assert cleared.margin_spec is None

        with pytest.raises(ValueError, match="margin_spec"):
            example.to_builder().margin_spec({"bogus": True})
        with pytest.raises(ValueError, match="margin_spec"):
            example.to_builder().margin_spec(typed_spec.to_json())
