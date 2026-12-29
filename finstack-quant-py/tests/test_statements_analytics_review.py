"""Borrower reviews using the Rust schema examples shared with the WASM facade."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant import statements_analytics as sa

SCHEMAS = Path(__file__).parents[2] / "finstack-quant/statements-analytics/schemas/statements_analytics/1"


def _expected_float(text: str) -> object:
    # Schema examples publish twelve significant digits. Apply the stage 7
    # absolute-plus-relative tolerance only to numeric output leaves.
    value = float(text)
    return pytest.approx(value, abs=1e-10 + 1e-8 * abs(value))


def _example(name: str, *, expected: bool = False) -> Any:
    document = (SCHEMAS / f"{name}.schema.json").read_text()
    return json.loads(document, parse_float=_expected_float if expected else float)["examples"][0]


def test_financial_review_applies_the_publication_cutoff_inclusively() -> None:
    spec = _example("financial_review_spec")
    original = sa.financial_review(spec)
    assert original == _example("financial_review", expected=True)
    quarter = original["quarters"][0]
    assert quarter["reported_ebitda"] == 200
    assert quarter["ebitda_margin"] == pytest.approx(0.2)
    assert quarter["cash_conversion"] == pytest.approx(0.6)
    assert quarter["ttm"] is None

    revision = dict(spec["observations"][0], source="restatement", revision=1, available="2025-06-01", ebitda=150)
    spec["observations"].insert(0, revision)
    assert sa.financial_review(spec) == original
    spec["as_of"] = revision["available"]
    updated = sa.financial_review(spec)["quarters"][0]
    assert updated["observation"]["source"] == "restatement"
    assert updated["reported_ebitda"] == 150
    assert updated["cash_conversion"] == pytest.approx(0.8)


def test_credit_downside_distinguishes_limit_equality_and_missing_assumptions() -> None:
    spec = _example("credit_downside_spec")
    result = sa.credit_downside(spec)
    assert result == _example("credit_downside", expected=True)
    assert (result["funded"], result["committed"], result["ead"]) == (80, 100, 90)
    assert result["base"]["expected_loss"] == pytest.approx(0.72)
    assert result["base"]["periods"][0]["ebitda_boundary"] == 80
    assert result["downside"]["first_breach"] is None
    recovery = result["downside"]["recovery"]
    assert recovery is not None
    assert recovery["allocations"][0]["recovery_rate"] == pytest.approx(0.6666666666666666, rel=1e-14)
    severe = result["severe"]
    assert severe["first_breach"] == severe["first_cash_shortfall"] == severe["first_maturity_gap"] == "2026-03-31"
    assert result["base"]["first_constraint"] == {"status": "none"}
    assert severe["first_constraint"] == {
        "status": "reached",
        "date": "2026-03-31",
        "constraints": ["covenant_breach", "cash_shortfall", "maturity_gap"],
    }
    assert severe["periods"][0]["cash_shortfall"] == 30
    assert severe["periods"][0]["cash_headroom"] == -30
    assert severe["periods"][0]["leverage"] == pytest.approx(5.063291139240507, rel=1e-14)
    assert severe["recovery"] is not None
    assert len(severe["recovery"]["allocations"]) == 1

    spec["severe"]["periods"][0]["ebitda"] = None
    spec["severe"]["pd"] = None
    spec["severe"]["estate"] = None
    missing = sa.credit_downside(spec)["severe"]
    assert missing["first_unavailable_leverage"] == "2026-03-31"
    assert missing["first_constraint"] == {"status": "leverage_unavailable", "date": "2026-03-31"}
    assert missing["periods"][0]["breach"] is None
    assert missing["expected_loss"] is None
    assert missing["recovery"] is None


@pytest.mark.parametrize("operation", ["financial_review", "credit_downside", "credit_watchlist"])
def test_borrower_review_accepts_only_typed_dictionaries(operation: str) -> None:
    run = getattr(sa, operation)
    spec = _example(f"{operation}_spec")
    with pytest.raises(TypeError, match="dict"):
        run(json.dumps(spec))
    with pytest.raises(ValueError, match="unknown field"):
        run({**spec, "extra_key": 1})


def test_credit_downside_rejects_mismatched_forecast_dates() -> None:
    spec = _example("credit_downside_spec")
    spec["severe"]["periods"][0]["date"] = "2026-04-01"
    with pytest.raises(ValueError, match="dates"):
        sa.credit_downside(spec)


def test_credit_watchlist_ranks_borrowers_and_keeps_missing_tests_unresolved() -> None:
    spec = _example("credit_watchlist_spec")
    rows = sa.credit_watchlist(spec)
    assert rows[0] == _example("watchlist_row", expected=True)
    assert (rows[0]["rank"], rows[0]["status"], rows[0]["headroom"]) == (1, "unresolved", None)
    assert rows[0]["reasons"][0] == {"status": "unresolved", "period": None, "detail": "covenant_tests"}

    ended = spec["borrowers"][0]
    other = {**ended, "review": {**ended["review"], "issuer": "Aardvark", "quarters": []}}
    names = [row["issuer"] for row in sa.credit_watchlist({**spec, "borrowers": [ended, other]})]
    assert names == sorted(names)

    with pytest.raises(ValueError, match="listed twice"):
        sa.credit_watchlist({**spec, "borrowers": [ended, ended]})
    with pytest.raises(ValueError, match="instead of 2030-01-01"):
        sa.credit_watchlist({**spec, "as_of": "2030-01-01"})
