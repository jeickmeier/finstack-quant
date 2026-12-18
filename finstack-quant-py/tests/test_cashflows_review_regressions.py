"""Cashflow currency and typed/JSON validation boundary regressions."""

import datetime as dt
import json
import pickle

import pytest

from finstack_quant.cashflows.accrual import AccrualConfig, accrued_interest_amount
from finstack_quant.cashflows.aggregation import PeriodAggregation
from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule, Notional
from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual
from finstack_quant.core.dates import DayCount, DayCountContext
from finstack_quant.core.money import Money


def test_aggregation_rejects_mislabeled_money_currency() -> None:
    wire = '{"2025Q1":{"USD":{"amount":"100","currency":"EUR"}}}'
    with pytest.raises(ValueError, match=r"USD.*EUR"):
        PeriodAggregation.from_json(wire)


def test_aggregation_round_trip_preserves_currency_labels() -> None:
    wire = json.dumps({
        "2025Q1": {
            "USD": {"amount": "100", "currency": "USD"},
            "EUR": {"amount": "200", "currency": "EUR"},
        }
    })
    totals = PeriodAggregation.from_json(wire)
    restored = PeriodAggregation.from_json(totals.to_json())
    assert restored.get_amount("2025Q1", "USD") == Money(100, "USD")
    assert restored.get_amount("2025Q1", "EUR") == Money(200, "EUR")
    expected_records = [
        {"period": "2025Q1", "currency": "USD", "amount": 100.0},
        {"period": "2025Q1", "currency": "EUR", "amount": 200.0},
    ]
    assert restored.to_pandas().to_dict("records") == expected_records
    assert restored.to_arrow().to_records() == expected_records
    assert restored.to_polars().to_dicts() == expected_records


def test_dated_flows_rejects_same_invalid_economics_as_json() -> None:
    over_amortized_flow = CashFlow(
        dt.date(2025, 6, 15),
        Money(150, "USD"),
        "amortization",
        0.0,
        principal=(Money(-150, "USD"), dt.date(2025, 6, 15)),
    )
    with pytest.raises(ValueError, match="repayments exceed outstanding"):
        CashFlowSchedule.from_flows([over_amortized_flow], Notional.par(100, "USD"), DayCount.ACT_360)
    # Build a valid schedule, shrink its notional in JSON, and verify from_json rejects it immediately.
    valid = CashFlowSchedule.from_flows([over_amortized_flow], Notional.par(200, "USD"), DayCount.ACT_360)
    for table in (valid.to_pandas(), valid.to_polars(), valid.to_arrow()):
        with pytest.raises(ValueError, match="repayments exceed outstanding"):
            CashFlowSchedule.from_flows(table, Notional.par(100, "USD"), DayCount.ACT_360)
    payload = json.loads(valid.to_json())
    payload["notional"]["initial"]["amount"] = "100"
    with pytest.raises(ValueError, match="repayments exceed outstanding"):
        CashFlowSchedule.from_json(json.dumps(payload))
    with pytest.raises(ValueError, match="repayments exceed outstanding"):
        valid.with_notional(Notional.par(100, "USD"))
    untracked = CashFlowSchedule.from_flows(
        [over_amortized_flow], Notional.par(100, "USD"), DayCount.ACT_360, CashFlowMeta(untracked_principal=True)
    )
    assert untracked.dated_flows() == [(dt.date(2025, 6, 15), Money(150, "USD"))]
    with pytest.raises(ValueError, match="no tracked principal"):
        untracked.outstanding_by_date()


def test_cashflow_accrual_from_json_validates_interval() -> None:
    accrual = CashFlowAccrual(
        dt.date(2025, 1, 1),
        dt.date(2025, 7, 1),
        DayCount.ACT_360,
        DayCountContext(end_is_termination_date=False),
    )
    payload = json.loads(accrual.to_json())
    payload["start"] = "2025-07-01"
    payload["end"] = "2025-01-01"
    with pytest.raises(ValueError, match="accrual start must be before accrual end"):
        CashFlowAccrual.from_json(json.dumps(payload))


def test_dated_flows_preserves_cash_and_omits_state_rows() -> None:
    date = dt.date(2025, 6, 15)
    schedule = CashFlowSchedule.from_flows(
        [
            CashFlow(date, Money(10, "USD"), "fixed", 0.0),
            # Noncash balance events carry zero cash and an explicit delta.
            CashFlow(date, Money(0, "USD"), "pik", 0.0, principal=(Money(5, "USD"), date)),
            CashFlow(date, Money(0, "USD"), "defaulted_notional", 0.0, principal=(Money(-20, "USD"), date)),
        ],
        Notional.par(100, "USD"),
        DayCount.ACT_360,
    )
    assert schedule.dated_flows() == [(date, Money(10, "USD"))]
    assert CashFlowSchedule.from_json(schedule.to_json()).dated_flows() == schedule.dated_flows()
    assert json.loads(schedule.dated_flows()[0][1].to_json()) == {"amount": "10", "currency": "USD"}


def _coupon_schedule(flow: CashFlow) -> CashFlowSchedule:
    return CashFlowSchedule.from_flows(
        [flow],
        Notional.par(1_000, "USD"),
        DayCount.ACT_360,
        CashFlowMeta(issue_date=dt.date(2025, 1, 1), maturity=dt.date(2025, 7, 1)),
    )


def test_cashflow_rejects_late_reset_on_json_and_pickle_restore() -> None:
    flow = CashFlow(dt.date(2025, 7, 1), Money(25, "USD"), "fixed", accrual_factor=0.5)
    restore, (payload,) = flow.__reduce__()
    invalid = json.dumps({**json.loads(payload), "reset_date": "2025-07-02"})
    for decode in (CashFlow.from_json, restore):
        with pytest.raises(ValueError, match="reset_date must not be after payment date"):
            decode(invalid)
    schedule = json.loads(_coupon_schedule(flow).to_json())
    schedule["flows"][0]["reset_date"] = "2025-07-02"
    with pytest.raises(ValueError, match="reset_date must not be after payment date"):
        CashFlowSchedule.from_json(json.dumps(schedule))


@pytest.mark.parametrize("invalid", [float("nan"), float("inf"), float("-inf")])
@pytest.mark.parametrize("field", ["rate", "projected_index_rate"])
def test_nonfinite_coupon_rates_never_construct(invalid: float, field: str) -> None:
    # Record CORE-CONVENTIONS-015 #10: rows and accrual slices validate on
    # construction, so a non-finite rate never reaches serialization or a schedule.
    if field == "rate":
        with pytest.raises(ValueError, match="finite"):
            CashFlow(dt.date(2025, 7, 1), Money(25, "USD"), "fixed", accrual_factor=0.5027777777777778, rate=invalid)
    else:
        with pytest.raises(ValueError, match="finite"):
            CashFlowAccrual(
                dt.date(2025, 1, 1),
                dt.date(2025, 7, 1),
                DayCount.ACT_360,
                DayCountContext(end_is_termination_date=False),
                projected_index_rate=invalid,
            )


@pytest.mark.parametrize("wire_format", ["json", "pickle"])
# ACT/360 with 90 of 181 days accrued. Signed coupon amounts are contractual.
@pytest.mark.parametrize(
    ("rate", "projected_rate", "amount", "expected"),
    [
        (None, None, 25, 12.430939226519337),
        (-0.05, -0.055, -25, -12.430939226519337),
        (0.05, 0.045, 25, 12.430939226519337),
    ],
)
def test_coupon_rate_round_trip_preserves_metadata_and_accrual(
    wire_format: str, rate: float | None, projected_rate: float | None, amount: int, expected: float
) -> None:
    flow = CashFlow(
        dt.date(2025, 7, 1),
        Money(amount, "USD"),
        "fixed",
        accrual_factor=0.5027777777777778,
        rate=rate,
    ).with_accrual(
        CashFlowAccrual(
            dt.date(2025, 1, 1),
            dt.date(2025, 7, 1),
            DayCount.ACT_360,
            DayCountContext(end_is_termination_date=False),
            projected_index_rate=projected_rate,
        )
    )
    schedule = _coupon_schedule(flow)
    flow.validate()
    schedule.validate()
    if wire_format == "json":
        restored_flow = CashFlow.from_json(flow.to_json())
        restored_schedule = CashFlowSchedule.from_json(schedule.to_json())
    else:
        restored_flow = pickle.loads(pickle.dumps(flow))  # noqa: S301 - trusted in-process round trip
        restored_schedule = pickle.loads(pickle.dumps(schedule))  # noqa: S301 - trusted in-process round trip

    for restored in (restored_flow, restored_schedule.get_flows()[0]):
        restored.validate()
        assert restored.to_json() == flow.to_json()
        assert restored.rate == rate
        assert restored.accrual is not None
        assert restored.accrual.projected_index_rate == projected_rate
    restored_schedule.validate()
    assert restored_schedule.to_json() == schedule.to_json()
    for value in (schedule, restored_schedule):
        accrued = accrued_interest_amount(value, dt.date(2025, 4, 1), AccrualConfig())
        assert str(accrued.currency) == "USD"
        assert accrued.amount == pytest.approx(expected, abs=1e-12)
