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
    assert deal.collateral is None
    aged = deal.to_builder().collateral_issue_loan_age_months(10).build()
    assert aged.collateral_issue_loan_age_months == 10
    assert AgencyCmo.from_json(aged.to_json()).collateral_issue_loan_age_months == 10
    with pytest.raises(ValueError, match="collateral_issue_loan_age_months"):
        deal.to_builder().collateral_issue_loan_age_months(None).build()
