"""Debt-service attribution and replay using the same contracts as the WASM facade."""

from decimal import Decimal
import json
from pathlib import Path

import pytest

from finstack_quant.cashflows import SculptedDebtResult, sculpt_debt
from finstack_quant.cashflows.builder import AmortizationSpec, CashFlowSchedule, FixedCouponSpec

REQUESTS = json.loads(
    (Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/golden/sculpting_requests.json").read_text()
)


# Offline debt-service sizing by backward discounting each period's
# available service. The tolerances cover binary64 sizing in USD.
REFERENCES = json.loads(
    (Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/golden/sculpting_references.json").read_text()
)


def _assert_periods(result: SculptedDebtResult, case: str, tolerance: float) -> None:
    for actual, expected in zip(result.periods, REFERENCES[case], strict=True):
        assert actual["accrual_end"] == expected["end"]
        for field in (
            "opening_balance",
            "closing_balance",
            "fees",
            "interest",
            "scheduled_principal",
            "capitalized_interest",
        ):
            assert Decimal(actual[field]["amount"]) == pytest.approx(
                Decimal(str(expected[field])), abs=Decimal(str(tolerance))
            )


@pytest.mark.parametrize("case", ["lagged", "tied"])
def test_debt_service_by_earning_period(case: str) -> None:
    result = sculpt_debt(REQUESTS[case])
    periods = result.periods
    flows = json.loads(result.schedule.to_json())["flows"]
    _assert_periods(result, case, 1e-9)
    if case == "lagged":
        assert periods[0]["payment_date"] == "2025-04-17"
        assert next(row["date"] for row in flows if row["kind"] == "fee") == "2025-04-15"
    else:
        assert [p["payment_date"] for p in periods] == ["2025-04-04", "2025-04-04"]
    for actual, expected in zip(periods, REFERENCES[case], strict=True):
        assert actual["actual_dscr"] == pytest.approx(1.25, abs=1e-12)
        for field, kinds, date_field in (
            ("interest", ("fixed", "stub"), "accrual_end"),
            ("fees", ("fee",), "accrual_end"),
            ("scheduled_principal", ("amortization",), "principal_date"),
        ):
            rows = [
                Decimal(row["amount"]["amount"])
                for row in flows
                if row["kind"] in kinds
                and (row["principal_date"] if date_field == "principal_date" else row["accrual"]["end"])
                == expected["end"]
            ]
            assert rows == pytest.approx([Decimal(str(expected[field]))], abs=Decimal("1e-9"))


def test_sculpted_pik_replays_with_cash_interest_and_exact_principal() -> None:
    request = REQUESTS["capitalizing"]
    result = sculpt_debt(request)
    _assert_periods(result, "capitalizing", 1e-12)
    assert result.to_arrow().to_dict()["capitalized_interest"] == pytest.approx(
        [12.034812812242704, 0, 0, 0], abs=1e-12
    )
    assert [p["actual_dscr"] for p in result.periods] == pytest.approx([1.3] * 4, abs=1e-12)
    assert Decimal(result.periods[-1]["closing_balance"]["amount"]) == 0

    restored = SculptedDebtResult.from_json(result.to_json())
    assert restored.periods == result.periods
    assert restored.amortization.kind == "sculpted"
    terms = AmortizationSpec.sculpted(restored.amortization.items)
    assert terms == result.amortization
    assert Decimal(json.loads(terms.to_json())["sculpted"]["items"][0][1]["amount"]) == Decimal("-12.034812812243")
    coupon = FixedCouponSpec.from_json(json.dumps({**request["schedule"], "rate": "0.07", "coupon_type": "cash"}))
    replay = (
        CashFlowSchedule
        .builder()
        .principal(restored.sized_principal, request["issue_date"], request["maturity"])
        .amortization(terms)
        .fixed_cf(coupon)
        .build()
    )
    assert replay.to_json() == result.schedule.to_json()

    default = sculpt_debt({**request, "constraints": {}})
    assert default.amortization.kind == "custom_principal"
    assert all(Decimal(p["capitalized_interest"]["amount"]) == 0 for p in default.periods)


def test_cash_fees_limit_the_size_when_interest_capitalizes() -> None:
    """The first year's 20 / 1.3 of debt service pays a 10% fee on at most 153.846."""
    result = sculpt_debt({**REQUESTS["capitalizing"], "periodic_fee_bp": "1000"})
    assert result.sized_principal.amount == pytest.approx(153.84615384615384, rel=1e-14)
    first = result.periods[0]
    for field, expected in (
        ("fees", "15.38461538461538"),
        ("interest", "0"),
        ("capitalized_interest", "10.76923076923077"),
        ("scheduled_principal", "0"),
    ):
        assert Decimal(first[field]["amount"]) == pytest.approx(Decimal(expected), abs=Decimal("1e-11"))
