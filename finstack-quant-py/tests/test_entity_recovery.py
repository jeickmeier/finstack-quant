"""Recoveries on claims against a group of legal entities, through the Python API."""

import pickle
from typing import Any

import pytest

from finstack_quant.core.money import Money
from finstack_quant.models.credit.entity_recovery import EntityRecovery, entity_recovery


def usd(amount: int) -> dict[str, str]:
    return {"amount": str(amount), "currency": "USD"}


def double_dip() -> dict[str, Any]:
    """A finance subsidiary issues 200, guaranteed by the company, and lends it on."""
    return {
        "entities": [
            {"id": "Company", "assets": usd(600)},
            {"id": "Finance", "assets": usd(0), "owner": "Company"},
        ],
        "claims": [
            {"id": "old", "amount": usd(800), "obligors": [{"entity": "Company", "rank": 1}]},
            {
                "id": "new",
                "amount": usd(200),
                "obligors": [{"entity": "Finance", "rank": 1}, {"entity": "Company", "rank": 1}],
            },
        ],
        "intercompany": [{"id": "proceeds", "lender": "Finance", "borrower": "Company", "amount": usd(200), "rank": 1}],
    }


def test_double_dip_pays_the_new_lenders_twice() -> None:
    result = entity_recovery(structure=double_dip())  # type: ignore[arg-type]
    assert isinstance(result, EntityRecovery)
    # 1,200 of claims share 600 of assets, 50% each. The new lenders collect 100
    # from the subsidiary and 100 on the guarantee.
    assert [claim["recovery_rate"] for claim in result.claims] == [0.5, 1.0]
    assert [source["amount"] for source in result.claims[1]["sources"]] == [usd(100), usd(100)]
    assert result.total_recovered == Money(600, "USD")
    assert result.outside_equity == Money(0, "USD")
    assert result.entities[0]["paid_intercompany"] == usd(100)
    assert result.intercompany[0]["recovered"] == usd(100)


def test_result_exports_and_round_trips() -> None:
    result = entity_recovery(double_dip())  # type: ignore[arg-type]
    frame = result.to_pandas()
    assert list(frame.columns) == ["id", "currency", "amount", "recovered", "shortfall", "recovery_rate"]
    assert frame["id"].tolist() == ["old", "new"]
    assert frame["shortfall"].tolist() == [400.0, 0.0]
    assert EntityRecovery.from_json(result.to_json()) == result
    assert pickle.loads(pickle.dumps(result)) == result  # noqa: S301 - trusted in-process round trip


def test_invalid_structures_name_the_item() -> None:
    structure = double_dip()
    structure["claims"][0]["obligors"][0]["entity"] = "Parent"
    with pytest.raises(ValueError, match="'old' names an unknown entity 'Parent'"):
        entity_recovery(structure)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="missing field `entities`"):
        entity_recovery({})  # type: ignore[typeddict-item]
