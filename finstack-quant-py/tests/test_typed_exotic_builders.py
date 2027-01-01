import json

import pytest

from finstack_quant.valuations.instruments import (
    AgencyCmo,
    AgencyMbsPassthrough,
    AgencyTba,
    AsianOption,
    Autocallable,
    BarrierOption,
    Basket,
    CallableRangeAccrual,
    CliquetOption,
    DollarRoll,
    LeveredRealEstateEquity,
    LookbackOption,
    PrivateMarketsFund,
    RangeAccrual,
    RealEstateAsset,
    Snowball,
    Tarn,
)

_Exotic = (
    AgencyCmo
    | AgencyMbsPassthrough
    | AgencyTba
    | AsianOption
    | Autocallable
    | BarrierOption
    | Basket
    | CallableRangeAccrual
    | CliquetOption
    | DollarRoll
    | LeveredRealEstateEquity
    | LookbackOption
    | PrivateMarketsFund
    | RangeAccrual
    | RealEstateAsset
    | Snowball
    | Tarn
)


@pytest.mark.parametrize(
    "instrument_type",
    [
        AgencyCmo,
        AgencyMbsPassthrough,
        AgencyTba,
        AsianOption,
        Autocallable,
        BarrierOption,
        Basket,
        CallableRangeAccrual,
        CliquetOption,
        DollarRoll,
        LeveredRealEstateEquity,
        LookbackOption,
        PrivateMarketsFund,
        RangeAccrual,
        RealEstateAsset,
        Snowball,
        Tarn,
    ],
)
def test_builder_copies_all_contract_terms(instrument_type: type[_Exotic]) -> None:
    contract = instrument_type.example()
    copy = contract.to_builder().id("EX.01").build()
    expected = contract.to_dict()
    expected["id"] = "EX.01"

    assert copy.to_dict() == expected
    assert contract.id != copy.id


def test_payoff_payment_evidence_and_strike_setting_roundtrip() -> None:
    from datetime import date

    cliquet = (
        CliquetOption
        .example()
        .to_builder()
        .initial_level(None)
        .strike_setting_date("2024-01-01")
        .payment_status("pending")
        .build()
    )
    assert cliquet.strike_setting_date == date(2024, 1, 1)
    assert cliquet.payment_status == "pending"
    assert cliquet.initial_level is None
    rows = [
        {
            "date": "2024-06-28",
            "payment_date": "2024-06-28",
            "call": None,
            "coupon": [0.7, 0.02],
            "coupon_status": "discharged",
        },
        {"date": "2024-12-31", "payment_date": "2024-12-31", "call": 1.0, "coupon": None},
    ]
    note = Autocallable.example().to_builder().observations(rows).principal_status("pending").build()
    assert note.observations == rows
    assert note.principal_status == "pending"
    coupon = RangeAccrual.example().to_builder().payment_status("discharged").build()
    assert coupon.payment_status == "discharged"
    assert coupon.to_builder().payment_status(None).build().payment_status is None


def test_real_estate_builder_preserves_explicit_costs_and_optional_schedule() -> None:
    from datetime import date
    from decimal import Decimal

    from finstack_quant.core.money import Money

    amount = Money.from_decimal(Decimal("1500.00000000003"), "USD")
    date_and_cost = [(date(2027, 1, 1), 9_000.25)]
    asset = (
        RealEstateAsset
        .example()
        .to_builder()
        .capex_schedule(date_and_cost)
        .acquisition_costs([amount])
        .disposition_costs([amount])
        .build()
    )

    assert asset.capex_schedule == date_and_cost
    assert asset.acquisition_costs[0].amount_decimal == Decimal("1500.00000000003")
    assert asset.disposition_costs == [amount]
    assert asset.to_builder().capex_schedule(None).build().capex_schedule is None


def test_mbs_issue_loan_age_has_no_default() -> None:
    aged = AgencyMbsPassthrough.example().to_builder().issue_loan_age_months(13).build()
    assert aged.issue_loan_age_months == 13
    wire = json.loads(aged.to_json())
    assert AgencyMbsPassthrough.from_json(json.dumps(wire)).issue_loan_age_months == 13
    del wire["instrument"]["spec"]["issue_loan_age_months"]
    with pytest.raises(ValueError, match="issue_loan_age_months"):
        AgencyMbsPassthrough.from_json(json.dumps(wire))


def test_cmo_without_a_pool_needs_the_loan_age_at_issue() -> None:
    deal = AgencyCmo.example()
    assert deal.collateral is not None
    updated_pool = {**deal.collateral, "issue_loan_age_months": 10}
    aged = deal.to_builder().collateral(updated_pool).build()
    assert aged.collateral["issue_loan_age_months"] == 10
    assert AgencyCmo.from_json(aged.to_json()).collateral["issue_loan_age_months"] == 10
    wire = json.loads(aged.to_json())
    del wire["instrument"]["spec"]["collateral"]
    with pytest.raises(ValueError, match="collateral"):
        AgencyCmo.from_json(json.dumps(wire))
