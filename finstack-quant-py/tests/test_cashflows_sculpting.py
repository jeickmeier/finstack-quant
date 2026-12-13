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


@pytest.mark.parametrize(("case", "fee_total"), [("lagged", "273.96"), ("tied", "49.34")])
def test_debt_service_by_earning_period(case: str, fee_total: str) -> None:
    result = sculpt_debt(REQUESTS[case])
    periods = result.periods
    flows = json.loads(result.schedule.to_json())["flows"]
    assert round(sum(Decimal(p["fees"]["amount"]) for p in periods), 2) == Decimal(fee_total)
    if case == "lagged":
        assert periods[0]["payment_date"] == "2025-04-17"
        assert next(row["date"] for row in flows if row["kind"] == "fee") == "2025-04-15"
    else:
        assert [p["payment_date"] for p in periods] == ["2025-04-04", "2025-04-04"]
    for period in periods:
        earned = {
            row["kind"]: row["amount"] for row in flows if row.get("accrual", {}).get("end") == period["accrual_end"]
        }
        assert period["interest"] == (earned.get("fixed") or earned["stub"])
        assert period["fees"] == earned["fee"]
        assert period["scheduled_principal"] == next(
            row["amount"]
            for row in flows
            if row["kind"] == "amortization" and row["principal_date"] == period["accrual_end"]
        )
        assert period["actual_dscr"] == pytest.approx(1.25, abs=1e-12)


def test_sculpted_pik_replays_with_cash_interest_and_exact_principal() -> None:
    request = REQUESTS["capitalizing"]
    result = sculpt_debt(request)
    first = result.periods[0]
    pik = Decimal(first["capitalized_interest"]["amount"])
    assert float(pik) == pytest.approx(12.0348128122427, abs=1e-12)
    assert float(first["interest"]["amount"]) == pytest.approx(20 / 1.3, abs=1e-12)
    assert result.to_arrow().to_dict()["capitalized_interest"] == pytest.approx([float(pik), 0, 0, 0], abs=1e-12)
    assert [p["actual_dscr"] for p in result.periods] == pytest.approx([1.3] * 4, abs=1e-12)
    assert Decimal(first["closing_balance"]["amount"]) == Decimal(first["opening_balance"]["amount"]) + pik
    assert Decimal(result.periods[-1]["closing_balance"]["amount"]) == 0

    restored = SculptedDebtResult.from_json(result.to_json())
    assert restored.periods == result.periods
    assert restored.amortization.kind == "sculpted"
    terms = AmortizationSpec.sculpted(restored.amortization.items)
    assert terms == result.amortization
    assert Decimal(json.loads(terms.to_json())["sculpted"]["items"][0][1]["amount"]) == -pik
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


def test_sculpting_cannot_capitalize_fee_shortfalls() -> None:
    with pytest.raises(ValueError, match=r"(?i)fee|coupon|capitaliz"):
        sculpt_debt({**REQUESTS["capitalizing"], "periodic_fee_bp": "1000"})
