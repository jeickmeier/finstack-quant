"""Cashflow currency and typed/JSON validation boundary regressions."""

import datetime as dt
import json
import pickle

import pytest

from finstack_quant.cashflows.accrual import accrued_interest
from finstack_quant.cashflows.aggregation import PeriodAggregation
from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual
from finstack_quant.core.dates import DayCount, DayCountContext, build_periods
from finstack_quant.core.money import Money


def test_fiscal_aggregation_preserves_exact_money_and_actuals_cutoff() -> None:
    from decimal import Decimal

    from finstack_quant.cashflows.aggregation import aggregate_by_period
    from finstack_quant.core.dates import FiscalConfig, build_fiscal_periods
    from finstack_quant.statements import ModelBuilder

    plan = build_fiscal_periods("FY2025Q1..FY2025Q2", FiscalConfig(4, 1), "FY2025Q1")
    amount = Money.from_decimal(Decimal("9007199254740992.01"), "USD")
    report = aggregate_by_period([(dt.date(2024, 7, 1), amount)], plan)
    assert report.plan == plan
    assert report.get_period("FY2025Q1") is None
    assert report.get_amount("FY2025Q2", "USD") == amount
    assert report.to_arrow().to_records() == [
        {"period": "FY2025Q2", "currency": "USD", "amount": "9007199254740992.01"}
    ]

    # Generic dictionary inputs must retain the calendar and the exact amount.
    builder = ModelBuilder("report").periods("2025Q1..2025Q2")
    builder.value("x", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    model = builder.build().with_meta("report", report)
    assert json.loads(model.to_json())["meta"]["report"] == json.loads(report.to_json())


def test_aggregation_rejects_mislabeled_money_currency() -> None:
    plan = json.loads(build_periods("2025Q1..Q2").to_json())
    row = {"period": "2025Q1", "currency": "USD", "amount": {"amount": "100", "currency": "EUR"}}
    with pytest.raises(ValueError, match=r"USD.*EUR"):
        PeriodAggregation.from_json(json.dumps({"plan": plan, "totals": [row]}))


def test_aggregation_round_trip_preserves_currency_labels() -> None:
    plan = build_periods("2025Q1..Q2", "2025Q1")
    rows = [
        {"period": "2025Q1", "currency": "EUR", "amount": {"amount": "200", "currency": "EUR"}},
        {"period": "2025Q1", "currency": "USD", "amount": {"amount": "100", "currency": "USD"}},
    ]
    for invalid in [rows[::-1], [rows[0], rows[0]], [{**rows[0], "period": "2025Q3"}]]:
        with pytest.raises(ValueError, match=r"unique and ordered|outside the reporting plan"):
            PeriodAggregation.from_json(json.dumps({"plan": json.loads(plan.to_json()), "totals": invalid}))
    wire = json.dumps({"plan": json.loads(plan.to_json()), "totals": rows})
    totals = PeriodAggregation.from_json(wire)
    restored = PeriodAggregation.from_json(totals.to_json())
    assert restored.plan == plan
    assert restored.get_amount("2025Q1", "USD") == Money(100, "USD")
    assert restored.get_amount("2025Q1", "EUR") == Money(200, "EUR")
    expected_records = [
        {"period": "2025Q1", "currency": "EUR", "amount": "200"},
        {"period": "2025Q1", "currency": "USD", "amount": "100"},
    ]
    assert restored.to_pandas().to_dict("records") == expected_records
    assert restored.to_arrow().to_records() == expected_records
    assert restored.to_polars().to_dicts() == expected_records


def test_get_settlements_rejects_same_invalid_economics_as_json() -> None:
    over_amortized_flow = CashFlow(
        dt.date(2025, 6, 15),
        Money(150, "USD"),
        "amortization",
        0.0,
        principal=(Money(-150, "USD"), dt.date(2025, 6, 15)),
    )
    meta = CashFlowMeta(representation="contractual")
    opening = {"opening_date": "2025-01-01", "balance": Money(100, "USD"), "through_date": "2025-06-15"}
    with pytest.raises(ValueError, match="repayments exceed outstanding"):
        CashFlowSchedule.from_flows([over_amortized_flow], opening, meta)
    valid = CashFlowSchedule.from_flows([over_amortized_flow], {**opening, "balance": Money(200, "USD")}, meta)
    payload = json.loads(valid.to_json())
    payload["opening"]["balance"]["amount"] = "100"
    with pytest.raises(ValueError, match="repayments exceed outstanding"):
        CashFlowSchedule.from_json(json.dumps(payload))
    untracked = CashFlowSchedule.from_flows([over_amortized_flow], None, meta)
    assert untracked.get_settlements("2025-06-15", True) == [(dt.date(2025, 6, 15), Money(150, "USD"))]
    assert untracked.get_settlements("2025-06-15", False) == []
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


def test_get_settlements_preserves_cash_and_omits_state_rows() -> None:
    date = dt.date(2025, 6, 15)
    schedule = CashFlowSchedule.from_flows(
        [
            CashFlow(date, Money(10, "USD"), "fixed", 0.0),
            # Noncash balance events carry zero cash and an explicit delta.
            CashFlow(date, Money(0, "USD"), "pik", 0.0, principal=(Money(5, "USD"), date)),
            CashFlow(date, Money(0, "USD"), "defaulted_notional", 0.0, principal=(Money(-20, "USD"), date)),
        ],
        {"opening_date": "2025-01-01", "through_date": "2025-06-15", "balance": Money(100, "USD")},
        CashFlowMeta(representation="contractual"),
    )
    assert schedule.get_settlements(date, True) == [(date, Money(10, "USD"))]
    assert CashFlowSchedule.from_json(schedule.to_json()).get_settlements(date, True) == schedule.get_settlements(
        date, True
    )
    assert json.loads(schedule.get_settlements(date, True)[0][1].to_json()) == {"amount": "10", "currency": "USD"}


def _coupon_schedule(flow: CashFlow) -> CashFlowSchedule:
    return CashFlowSchedule.from_flows(
        [flow],
        None,
        CashFlowMeta(representation="contractual", issue_date=dt.date(2025, 1, 1), maturity=dt.date(2025, 7, 1)),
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
        accrued = accrued_interest(value, dt.date(2025, 4, 1), "USD", [])
        assert str(accrued.currency) == "USD"
        assert accrued.amount == pytest.approx(expected, abs=1e-12)
