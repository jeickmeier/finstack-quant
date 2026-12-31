"""Debt-service attribution and replay using the same contracts as the WASM facade."""

from decimal import Decimal
import json
from pathlib import Path

import pytest

from finstack_quant.cashflows import SculptedDebtResult, sculpt_debt
import finstack_quant.cashflows.builder as cfb
from finstack_quant.cashflows.builder import AmortizationSpec, CashFlowSchedule, FixedCouponSpec

REQUESTS = json.loads(
    (Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/parity/sculpting_requests.json").read_text()
)


@pytest.mark.parametrize("case", ["lagged", "tied"])
def test_debt_service_by_earning_period(case: str) -> None:
    """Period amounts equal the schedule rows earned in that period."""
    result = sculpt_debt(REQUESTS[case])
    periods = result.periods
    flows = json.loads(result.schedule.to_json())["flows"]
    if case == "lagged":
        assert periods[0]["payment_date"] == "2025-04-17"
        assert next(row["date"] for row in flows if row["kind"] == "fee") == "2025-04-15"
    else:
        assert [p["payment_date"] for p in periods] == ["2025-04-04", "2025-04-04"]
    for period in periods:
        assert period["actual_dscr"] == pytest.approx(1.25, abs=1e-12)
        end = period["accrual_end"]
        earned = [row for row in flows if "accrual" in row and row["accrual"]["end"] == end]
        principal = [row for row in flows if row["kind"] == "amortization" and row["principal_date"] == end]
        assert [row["amount"] for row in earned if row["kind"] in ("fixed", "stub")] == [period["interest"]]
        assert [row["amount"] for row in earned if row["kind"] == "fee"] == [period["fees"]]
        assert [row["amount"] for row in principal] == [period["scheduled_principal"]]


def test_sculpted_pik_replays_with_cash_interest_and_exact_principal() -> None:
    request = REQUESTS["capitalizing"]
    result = sculpt_debt(request)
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
    coupon = FixedCouponSpec.from_json(
        json.dumps({"schedule": request["schedule"], "rate": "0.07", "coupon_type": "cash"})
    )
    replay = (
        CashFlowSchedule
        .builder()
        .principal(restored.sized_principal, request["issue_date"], request["issue_date"], request["maturity"])
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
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
