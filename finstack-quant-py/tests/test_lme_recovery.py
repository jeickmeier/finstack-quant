"""Recoveries before and after a liability management exercise, through the Python API."""

import pickle
from typing import Any

import pytest

from finstack_quant.models.credit.lme_recovery import LmeRecovery, lme_recovery


def usd(amount: int) -> dict[str, str]:
    return {"amount": str(amount), "currency": "USD"}


BORROWER: dict[str, Any] = {
    "entities": [{"id": "Borrower", "assets": usd(60)}],
    "claims": [{"id": "loan", "amount": usd(100), "obligors": [{"entity": "Borrower", "rank": 1}]}],
}
UPTIER: dict[str, Any] = {
    "kind": "uptier",
    "exchanges": [{"claim": "loan", "participation": 0.6, "exchange_rate": 0.9, "new_claim": "first-out"}],
}


def test_uptier_pays_the_new_loan_first() -> None:
    result = lme_recovery(structure=BORROWER, steps=[UPTIER])  # type: ignore[arg-type,list-item]
    assert isinstance(result, LmeRecovery)
    # 60 of assets: 24 and 36 before. The new 54 are then paid in full, and the
    # lenders who stayed get the last 6.
    frame = result.to_pandas()
    assert list(frame.columns) == [
        "id",
        "original",
        "currency",
        "amount_before",
        "amount_after",
        "recovered_before",
        "recovered_after",
        "change",
    ]
    assert frame["original"].tolist() == ["loan", "loan"]
    assert frame["recovered_before"].tolist() == [24.0, 36.0]
    assert frame["recovered_after"].tolist() == [6.0, 54.0]
    assert frame["change"].tolist() == [-18.0, 18.0]
    assert result.before["total_recovered"] == result.after["total_recovered"] == usd(60)
    assert [claim["id"] for claim in result.structure["claims"]] == ["loan", "first-out"]


def test_result_round_trips() -> None:
    result = lme_recovery(BORROWER, [UPTIER])  # type: ignore[arg-type,list-item]
    assert LmeRecovery.from_json(result.to_json()) == result
    assert pickle.loads(pickle.dumps(result)) == result  # noqa: S301 - trusted in-process round trip


def test_invalid_steps_are_value_errors() -> None:
    with pytest.raises(ValueError, match="at least one step"):
        lme_recovery(BORROWER, [])  # type: ignore[arg-type]
    unknown = {"kind": "drop_down", "from": "Parent", "to": "Subsidiary"}
    with pytest.raises(ValueError, match="'Parent'"):
        lme_recovery(BORROWER, [unknown])  # type: ignore[arg-type,list-item]
