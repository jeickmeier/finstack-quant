"""Typed cashflows surface: Python results against the cross-host goldens.

``finstack-quant-wasm/tests/facade/cashflows_parity.test.mjs`` computes every
case below through the WASM facade and checks the read-only baseline in
``finstack-quant-wasm/tests/facade/golden/cashflows_parity.json``. The same
inputs go through the Python bindings here and must give the same JSON, so
both hosts are held to the same wire contract. Decimal strings compare exactly.
Floating fields use the 1e-12 native versus wasm32 allowance of INVARIANTS.md
§2.1. Independent controls are separate from those host comparisons.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime as dt
from decimal import Decimal
import json
import math
from pathlib import Path
from typing import Any

import pytest

from finstack_quant import cashflows
from finstack_quant.cashflows.accrual import AccrualConfig, AccrualIndex, ExCouponRule, accrued_interest_amount
from finstack_quant.cashflows.aggregation import (
    aggregate_by_period,
    aggregate_cashflows_checked,
    calendar_year_ladder,
)
from finstack_quant.cashflows.builder import (
    AmortizationSpec,
    CashFlowMeta,
    CashFlowSchedule,
    CouponType,
    DefaultModelSpec,
    FeeBase,
    FeeSpec,
    FixedCouponSpec,
    FloatingCouponSpec,
    FloatingLegCompounding,
    FloatingRateSpec,
    Notional,
    PrepaymentModelSpec,
    PrincipalExchange,
    RecoveryModelSpec,
    ScheduleParams,
    StepUpCouponSpec,
    merge_cashflow_schedules,
)
from finstack_quant.cashflows.fixings import materialize_fixings
from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual, CFKind
from finstack_quant.core.dates import DayCount, DayCountContext, Tenor, build_periods
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money

GOLDEN_DIR = Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/golden"
GOLDEN: dict[str, Any] = json.loads((GOLDEN_DIR / "cashflows_parity.json").read_text())
REFERENCES = json.loads((GOLDEN_DIR / "cashflows_independent.json").read_text())
MARKET_JSON = (GOLDEN_DIR / "parity_market.json").read_text()

ISSUE = dt.date(2025, 1, 15)
MATURITY = dt.date(2027, 1, 15)
FIXED_SPEC = {
    "coupon_type": "cash",
    "rate": "0.06",
    "frequency": {"count": 6, "unit": "months"},
    "day_count": "30_360",
    "business_day_convention": "following",
    "calendar_id": "weekends_only",
    "stub": "none",
    "end_of_month": False,
    "payment_lag_days": 0,
}
FLOATING_SPEC = {
    "rate_spec": {
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "150",
        "reset_frequency": {"count": 3, "unit": "months"},
        "reset_lag_days": 0,
    },
    "coupon_type": "cash",
    "frequency": {"count": 3, "unit": "months"},
    "day_count": "act_360",
    "business_day_convention": "following",
    "calendar_id": "weekends_only",
    "stub": "none",
    "end_of_month": False,
    "payment_lag_days": 0,
}


def usd(amount: float) -> Money:
    return Money(amount, "USD")


def fixed(**overrides: Any) -> FixedCouponSpec:
    return FixedCouponSpec.from_json(json.dumps({**FIXED_SPEC, **overrides}))


def floating() -> FloatingCouponSpec:
    return FloatingCouponSpec.from_json(json.dumps(FLOATING_SPEC))


def market() -> MarketContext:
    return MarketContext.from_json(MARKET_JSON)


def builder() -> Any:
    return CashFlowSchedule.builder().principal(usd(1_000_000), ISSUE, MATURITY)


def bond() -> CashFlowSchedule:
    return builder().fixed_cf(fixed()).build()


def _treasury_first_coupon() -> dict[str, Any]:
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(usd(100_000_000), dt.date(2025, 2, 28), dt.date(2027, 2, 28))
        .fixed_cf(fixed(rate="0.04125", day_count="act_act_isma", calendar_id="usny", end_of_month=True))
        .build()
    )
    coupon = wire(schedule.coupons()[0])
    return {"accrual_end": coupon["accrual"]["end"], "payment": coupon["date"], "amount": coupon["amount"]}


def periods() -> list[Any]:
    return list(build_periods("2025Q1..2027Q1").periods)


def wire(value: Any) -> Any:
    """The JSON a WASM caller sees for a Python binding value."""
    if hasattr(value, "to_json"):
        return json.loads(value.to_json())
    if isinstance(value, dt.date):
        return value.isoformat()
    if isinstance(value, (CFKind, DayCount)):
        return str(value)
    if isinstance(value, dict):
        return {key: wire(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [wire(item) for item in value]
    return value


def dated(pairs: list[tuple[dt.date, Money]]) -> list[dict[str, Any]]:
    """``(date, Money)`` tuples as the ``{date, amount}`` rows WASM returns."""
    return [{"date": date.isoformat(), "amount": wire(amount)} for date, amount in pairs]


def assert_same(actual: Any, expected: Any, path: str = "$") -> None:
    """Structural equality with a 1e-12 relative allowance on floats."""
    if isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert sorted(actual) == sorted(expected), path
        for key in expected:
            assert_same(actual[key], expected[key], f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), path
        for index, (left, right) in enumerate(zip(actual, expected, strict=True)):
            assert_same(left, right, f"{path}[{index}]")
    elif isinstance(expected, bool) or expected is None or isinstance(expected, str):
        assert actual == expected, path
    else:
        assert isinstance(actual, (int, float)), path
        assert not isinstance(actual, bool), path
        assert math.isclose(actual, expected, rel_tol=1e-12, abs_tol=1e-12), f"{path}: {actual} != {expected}"


def _amortizing() -> Any:
    return wire(
        builder()
        .principal_exchange(PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(AmortizationSpec.linear_to(usd(400_000)))
        .fixed_cf(fixed())
        .fee(FeeSpec.fixed(dt.date(2025, 7, 15), usd(2500)))
        .add_principal_event({
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "delta": usd(-100_000),
            "kind": "amortization",
        })
        .build()
    )


def _prepayment_events() -> Any:
    # The first prepayment reduces July's installment to 150k. The second can only repay 750k.
    schedule = (
        builder()
        .amortization(AmortizationSpec.custom_principal([(dt.date(2025, 7, 15), usd(250_000))]))
        .add_principal_event({
            "date": "2025-04-15",
            "payment_date": "2025-04-17",
            "kind": "pre_payment",
            "delta": usd(-100_000),
            "application_order": "forward_order",
        })
        .add_principal_event({
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "kind": "pre_payment",
            "delta": usd(-900_000),
            "settlement_cash": usd(900_000),
            "cap_to_outstanding": True,
        })
        .build()
    )
    return [
        [f["kind"], f["principal_date"], f["date"], f["principal_delta"]["amount"], f["amount"]["amount"]]
        for f in wire(schedule)["flows"]
    ]


def test_capped_revolving_settlement_is_signed() -> None:
    event: dict[str, Any] = {
        "date": "2025-06-15",
        "payment_date": "2025-06-17",
        "kind": "revolving_repayment",
        "delta": usd(-150),
        "cap_to_outstanding": True,
    }

    def schedule(**overrides: Any) -> Any:
        builder = CashFlowSchedule.builder().principal(usd(100), ISSUE, MATURITY)
        return wire(builder.add_principal_event({**event, **overrides}).build())

    for override, expected in [({}, 100), ({"settlement_cash": usd(90)}, 90)]:
        row = next(f for f in schedule(**override)["flows"] if f["kind"] == "revolving_repayment")
        assert row["principal_date"] == event["date"]
        assert row["date"] == event["payment_date"]
        assert row["principal_delta"]["amount"] == "-100"
        assert row["amount"]["amount"] == str(expected)
    with pytest.raises(ValueError, match="unknown field"):
        schedule(cash=usd(-150))
    with pytest.raises(ValueError, match="settlement_cash"):
        schedule(settlement_cash=usd(-150))
    with pytest.raises(ValueError, match="delta <= 0"):
        schedule(kind="pre_payment", delta=usd(50))


def _step_up() -> Any:
    spec = {key: value for key, value in FIXED_SPEC.items() if key != "rate"}
    spec.update({"initial_rate": "0.05", "step_schedule": [["2026-01-15", "0.07"]]})
    return wire(builder().step_up_cf(StepUpCouponSpec.from_json(json.dumps(spec))).build())


def _windows() -> Any:
    switch = dt.date(2026, 1, 15)
    return wire(
        builder()
        .add_fixed_window(ISSUE, switch, fixed(rate="0.04"))
        .add_fixed_window(switch, MATURITY, fixed(rate="0.08"))
        .payment_split_program([(switch, CouponType.PIK), (MATURITY, CouponType.split("0.5", "0.5"))])
        .build()
    )


def _margin_steps() -> Any:
    return [
        wire(builder().float_margin_steps([(dt.date(2026, 1, 15), "250")], floating()).build(market())),
        wire(builder().add_floating_window(ISSUE, MATURITY, floating()).build(market())),
    ]


def _accessors() -> Any:
    schedule = bond()
    return {
        "flows": wire(schedule.get_flows()),
        "coupons": wire(schedule.coupons()),
        "dates": wire(schedule.dates()),
        "notional": wire(schedule.get_notional()),
        "day_count": wire(schedule.get_day_count()),
        "meta": wire(schedule.get_meta()),
    }


def _ladder() -> Any:
    schedule = bond()
    frame = schedule.calendar_year_ladder([0.5, 1.5, 2.5, 3.5, 4.5, 5.5])
    return frame.to_records()


def _from_parts() -> Any:
    schedule = bond()
    flows = schedule.get_flows()
    return [
        wire(CashFlowSchedule.from_flows(flows, schedule.get_notional(), DayCount.THIRTY_360, schedule.get_meta())),
        wire(CashFlowSchedule.from_flows(flows[1:3], Notional.par(1000, "USD"), DayCount.ACT_365F)),
    ]


def _build_cashflow_schedule() -> Any:
    spec = {
        "notional": {"initial": {"amount": "1000000", "currency": "USD"}, "amort": "none"},
        "issue_date": "2025-01-15",
        "maturity": "2027-01-15",
        "coupon_program": [{"kind": "floating", "spec": FLOATING_SPEC}],
    }
    return wire(cashflows.build_cashflow_schedule(spec, market()))


def _merge() -> Any:
    second = CashFlowSchedule.from_flows(
        [CashFlow(dt.date(2025, 6, 30), usd(1500), CFKind.FEE, 0.0)],
        Notional.par(1_000_000, "USD"),
        DayCount.ACT_360,
    )
    return wire(merge_cashflow_schedules([bond(), second], Notional.par(1_000_000, "USD"), DayCount.THIRTY_360))


def _accrual() -> Any:
    schedule = bond()
    ex_coupon = AccrualConfig.from_json(
        json.dumps({
            "ex_coupon": {"days_before_coupon": 7, "calendar_id": None},
        })
    )
    linear = AccrualIndex.build(schedule)
    with_ex_coupon = AccrualIndex.build(schedule, ex_coupon)
    payment = dt.date(2025, 7, 15)
    return {
        "amount": wire(accrued_interest_amount(schedule, dt.date(2025, 4, 15))),
        "index_currency": wire(linear.get_currency()),
        "index": [wire(linear.accrued_at(date)) for date in ("2025-01-15", "2025-04-15", "2025-07-10", "2026-12-31")],
        "index_ex_coupon": [wire(with_ex_coupon.accrued_at(date)) for date in ("2025-04-15", "2025-07-10")],
        "ex_date_calendar_days": wire(ExCouponRule(7).ex_date(payment)),
        "ex_date_business_days": wire(ExCouponRule(7, "usny").ex_date(payment)),
        "is_ex_coupon": [
            ExCouponRule(7, calendar).is_ex_coupon(payment, settlement)
            for settlement, calendar in (
                ("2025-07-07", None),
                ("2025-07-08", None),
                ("2025-07-09", None),
                ("2025-07-15", None),
                ("2025-07-02", "usny"),
                ("2025-07-03", "usny"),
                ("2025-07-07", "usny"),
            )
        ],
    }


def _aggregation() -> Any:
    flows = [
        (dt.date(2025, 3, 15), usd(100.25)),
        (dt.date(2025, 9, 15), usd(50)),
        (dt.date(2026, 2, 1), Money(75, "EUR")),
        (dt.date(2026, 2, 2), usd(0.1)),
    ]
    aggregation = aggregate_by_period(flows, periods())
    ladder = calendar_year_ladder(
        [dt.date(2025, 3, 15), dt.date(2025, 9, 15), dt.date(2026, 2, 1)],
        ["fixed", "amortization", "fee"],
        [100.25, 50, 75],
        [99, 48.5, 70.125],
    )
    return {
        "by_period": wire(aggregation),
        "get_amount": [
            wire(aggregation.get_amount("2026Q1", "EUR")),
            wire(aggregation.get_amount("2025Q1", "EUR")),
            wire(aggregation.get_amount("nope", "USD")),
        ],
        "checked": wire(aggregate_cashflows_checked(flows[:2], "USD")),
        "ladder": [
            {"year": year, "non_principal": non_principal, "principal": principal, "pv": pv}
            for year, non_principal, principal, pv in ladder
        ],
    }


def _primitives() -> Any:
    flow = CashFlow(dt.date(2025, 7, 15), usd(30_000), "fixed", accrual_factor=0.5, rate=0.06)
    accrual = CashFlowAccrual(
        dt.date(2025, 1, 15),
        dt.date(2025, 7, 15),
        DayCount.THIRTY_360,
        DayCountContext(end_is_termination_date=False),
    )
    return {
        "parse": [str(CFKind.from_name(name)) for name in ("fixed", "pre_payment", "collateral_substitution_out")],
        "interest_like": [CFKind.from_name(kind).is_coupon() for kind in ("fixed", "floating", "fee", "notional")],
        "principal_like": [
            CFKind.from_name(kind).is_principal_like() for kind in ("fixed", "pik", "amortization", "recovery")
        ],
        "cash_settlement": [
            CFKind.from_name(kind).is_cash_settlement() for kind in ("fixed", "pik", "defaulted_notional", "notional")
        ],
        "balance_date": [
            wire(flow.balance_date),
            # Only a principal row carries a balance date (record CORE-CONVENTIONS-015 #6).
            wire(
                CashFlow(
                    dt.date(2025, 7, 15),
                    usd(30_000),
                    "amortization",
                    accrual_factor=0.5,
                    rate=0.06,
                    principal=(usd(-1000), dt.date(2025, 7, 11)),
                ).balance_date
            ),
        ],
        "with_accrual": wire(flow.with_accrual(accrual)),
        "with_principal": wire(
            CashFlow(
                dt.date(2025, 7, 15),
                usd(30_000),
                "amortization",
                accrual_factor=0.5,
                rate=0.06,
                principal=(usd(-30_000), dt.date(2025, 7, 15)),
            ).with_principal(usd(-1000), dt.date(2025, 7, 11))
        ),
    }


def _coupon_type_wire(coupon_type: CouponType) -> Any:
    """``CouponType`` has no ``to_json``; read it back from a spec that embeds it."""
    return json.loads(FixedCouponSpec("0.05", ScheduleParams.semiannual_30360(), coupon_type).to_json())["coupon_type"]


def _rate_spec_field(field: str, value: Any) -> Any:
    """Wire form of a floating-rate enum without ``to_json``, read back from a spec that embeds it."""
    spec = FloatingRateSpec(
        index_id="USD-SOFR",
        forward_curve_id="USD-SOFR",
        spread_bp="0",
        reset_frequency=Tenor.parse("3M"),
        **{field: value},
    )
    return json.loads(spec.to_json())[field]


def _coupon_fee_floating() -> Any:
    undrawn = FeeBase.undrawn(usd(5_000_000))
    return [
        _coupon_type_wire(CouponType.split("0.6", "0.4")),
        wire(undrawn),
        wire(FeeSpec.fixed(dt.date(2025, 3, 1), usd(25_000))),
        wire(
            FeeSpec.periodic_bp(
                base=undrawn,
                bp="37.5",
                frequency=Tenor.parse("3M"),
                day_count=DayCount.ACT_360,
                calendar_id="usny",
                business_day_convention="modified_following",
            )
        ),
        _rate_spec_field("index_day_count", DayCount.ACT_360),
        _rate_spec_field("compounding", FloatingLegCompounding.compounded_in_arrears(5)),
        _rate_spec_field("compounding", FloatingLegCompounding.compounded_with_observation_shift(2)),
        _rate_spec_field("compounding", FloatingLegCompounding.rate_cutoff(3)),
        wire(FloatingRateSpec.sofr("150")),
        wire(FloatingRateSpec.sonia("25.5")),
        wire(FloatingRateSpec.euribor_3m("-10")),
    ]


def _default_models() -> Any:
    models = [
        DefaultModelSpec.constant_cdr(0.03),
        DefaultModelSpec.sda(1.5),
        DefaultModelSpec.constant_cdr(0.02),
        DefaultModelSpec.vector([0.01, 0.02, 0.04]),
        DefaultModelSpec.cumulative_loss([0.5, 1.5, 2.0], 0.4),
        DefaultModelSpec.timing(0.1, [15, 30, 30, 15, 10]),
    ]
    return {"models": wire(models), "mdr": [[model.mdr(month) for month in (1, 12, 31, 90)] for model in models]}


def _prepayment_models() -> Any:
    models = [
        PrepaymentModelSpec.constant_cpr(0.06),
        PrepaymentModelSpec.psa(1.5),
        PrepaymentModelSpec.psa(1.0),
        PrepaymentModelSpec.cmbs_with_lockout(60, 0.1),
        PrepaymentModelSpec.abs(0.015),
        PrepaymentModelSpec.vector([0.02, 0.05, 0.08]),
    ]
    return {"models": wire(models), "smm": [[model.smm(month) for month in (1, 12, 31, 90)] for model in models]}


def _recovery_models() -> Any:
    flat = RecoveryModelSpec.from_json(json.dumps({"rate": 0.4, "recovery_lag": 6}))
    vector = flat.with_severity_vector([0.7, 0.6, 0.55])
    return {
        "vector": wire(vector),
        "recovery_rate": [[model.recovery_rate(month) for month in (1, 2, 3, 12)] for model in (flat, vector)],
    }


def _materialize_fixings() -> Any:
    meta = CashFlowMeta.from_json(
        json.dumps({
            "projected_fixings": [{"series_id": "FIXING:USD-SOFR", "date": "2025-01-03", "value": 0.03}],
            "representation": "contractual",
            "calendar_ids": [],
            "commitment": None,
        })
    )
    schedule = CashFlowSchedule.from_flows([], Notional.par(1, "USD"), DayCount.ACT_360, meta)
    published = market().with_published_fixings("2025-01-02", ["USD-SOFR"])
    return wire(materialize_fixings(published, [schedule], "2025-01-02", "2025-01-06"))["series"]


CASES: dict[str, Callable[[], Any]] = {
    "builder.fixed_bond": lambda: wire(bond()),
    "builder.treasury_first_coupon": _treasury_first_coupon,
    "builder.amortizing_with_fee_and_event": _amortizing,
    "builder.prepayment_events": _prepayment_events,
    "builder.step_up": _step_up,
    "builder.windows_and_pik_program": _windows,
    "builder.payment_window": lambda: wire(
        builder().fixed_cf(fixed()).add_payment_window(ISSUE, dt.date(2026, 1, 15), CouponType.PIK).build()
    ),
    "builder.floating_with_market": lambda: wire(builder().floating_cf(floating()).build(market())),
    "builder.fixed_to_float": lambda: wire(
        builder()
        .fixed_to_float(dt.date(2026, 1, 15), fixed(frequency={"count": 3, "unit": "months"}), floating())
        .build(market())
    ),
    "builder.float_margin_steps_and_floating_window": _margin_steps,
    "schedule.accessors": _accessors,
    "schedule.outstanding_by_date": lambda: dated(bond().outstanding_by_date()),
    "schedule.with_representation": lambda: wire(bond().with_representation("projected")),
    "schedule.with_notional": lambda: wire(bond().with_notional(Notional.par(2_000_000, "USD"))),
    "schedule.calendar_year_ladder": _ladder,
    "schedule.from_parts_and_from_flows": _from_parts,
    "build_cashflow_schedule": _build_cashflow_schedule,
    "dated_flows": lambda: dated(bond().dated_flows()),
    "merge_cashflow_schedules": _merge,
    "accrual": _accrual,
    "aggregation": _aggregation,
    "primitives": _primitives,
    "specs.amortization": lambda: wire([
        AmortizationSpec.linear_to(usd(250_000)),
        AmortizationSpec.step_remaining([(dt.date(2026, 1, 15), usd(750_000)), (dt.date(2027, 1, 15), usd(0))]),
        AmortizationSpec.percent_of_original_per_period("0.05"),
        AmortizationSpec.percent_of_remaining_per_period("0.1"),
        AmortizationSpec.linear_between(dt.date(2025, 7, 15), dt.date(2027, 1, 15)),
        AmortizationSpec.custom_principal([(dt.date(2026, 1, 15), usd(250_000))]),
    ]),
    "specs.coupon_fee_floating": _coupon_fee_floating,
    "specs.notional": lambda: [wire(Notional.par(1_000_000.005, "USD")), str(Notional.par(5, "JPY").currency())],
    "specs.default_model": _default_models,
    "specs.prepayment_model": _prepayment_models,
    "specs.recovery_model": _recovery_models,
    "specs.schedule_params": lambda: wire([
        ScheduleParams.quarterly_act360(),
        ScheduleParams.semiannual_30360(),
        ScheduleParams.annual_actact(),
        ScheduleParams.usd_sofr_swap(),
        ScheduleParams.usd_corporate_bond(),
        ScheduleParams.eur_estr_swap(),
        ScheduleParams.eur_gov_bond(),
        ScheduleParams.gbp_sonia_swap(),
        ScheduleParams.jpy_tona_swap(),
    ]),
    "materialize_fixings": _materialize_fixings,
}


def test_python_cases_cover_the_golden_file() -> None:
    assert sorted(CASES) == sorted(GOLDEN)


@pytest.mark.parametrize("name", sorted(CASES))
def test_python_matches_the_wasm_golden(name: str) -> None:
    assert_same(CASES[name](), GOLDEN[name])


@pytest.mark.parametrize(
    ("amounts", "expected"),
    [
        (["-10000000000000000", "1", "10000000000000000"], 0.5),
        (["-0.30", "0.10", "0.20"], 0.0),
    ],
)
def test_accrual_nets_signed_components_before_proration(amounts: list[str], expected: float) -> None:
    coupon = wire(bond().coupons()[0])
    flows = [
        CashFlow.from_json(json.dumps({**coupon, "amount": {"amount": amount, "currency": "USD"}}))
        for amount in amounts
    ]
    schedule = CashFlowSchedule.from_flows(flows, Notional.par(1000, "USD"), DayCount.THIRTY_360)
    assert accrued_interest_amount(schedule, "2025-04-15").amount == expected
    assert AccrualIndex.build(schedule).accrued_at("2025-04-15").amount == expected


def test_period_aggregation_get_amount_is_the_rust_lookup() -> None:
    aggregation = aggregate_by_period([(dt.date(2025, 3, 15), usd(100.25))], periods())
    assert aggregation.get_amount("2025Q1", "USD").amount == 100.25
    assert aggregation.get_amount("2025Q1", "EUR") is None
    assert aggregation.get_amount("2025Q2", "USD") is None
    assert not hasattr(aggregation, "get")


def test_period_lookup_preserves_exact_labels_and_empty_buckets() -> None:
    from finstack_quant.cashflows.aggregation import PeriodAggregation

    aggregation = PeriodAggregation.from_json('{"2025Q1":{"USD":{"amount":"100.25","currency":"USD"}},"2025Q2":{}}')
    first = aggregation.get_period("2025Q1")
    assert first["USD"].amount == 100.25
    first["USD"] = usd(1)
    assert aggregation.get_amount("2025Q1", "USD").amount == 100.25
    assert aggregation.get_period("2025Q2") == {}
    assert aggregation["2025Q2"] == {}
    assert "2025Q2" in aggregation
    assert len(aggregation) == 2
    for missing in ["2025Q3", "2025q1", " 2025Q1", "nope", ""]:
        assert aggregation.get_period(missing) is None
        assert missing not in aggregation
        with pytest.raises(KeyError):
            _ = aggregation[missing]


@pytest.mark.parametrize(("end_of_month", "expected"), [(False, 8319672.131147541), (True, 8328767.123287671)])
def test_annual_icma_coupon_retains_contractual_february_roll(end_of_month: bool, expected: float) -> None:
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(usd(100_000_000), dt.date(2024, 6, 30), dt.date(2027, 2, 28))
        .fixed_cf(
            fixed(
                rate="0.05",
                frequency={"count": 1, "unit": "years"},
                day_count="act_act_isma",
                business_day_convention="unadjusted",
                stub="long_front",
                end_of_month=end_of_month,
            )
        )
        .build()
    )
    stub = next(flow for flow in json.loads(schedule.to_json())["flows"] if flow["kind"] == "stub")
    dates = stub["accrual"]["nominal_dates"]
    assert dates == ["2024-02-29" if end_of_month else "2024-02-28", "2025-02-28", "2026-02-28"]
    assert stub["accrual"]["context"]["coupon_period"] is None
    assert Decimal(stub["amount"]["amount"]) == pytest.approx(Decimal(str(expected)), abs=Decimal("0.005"))


@pytest.mark.parametrize("name", sorted(REFERENCES["amounts"]))
def test_contractual_schedule_amounts(name: str) -> None:
    assert [row["amount"]["amount"] for row in CASES[name]()["flows"]] == REFERENCES["amounts"][name]


def test_principal_and_aggregation_references() -> None:
    assert _prepayment_events() == REFERENCES["prepayments"]
    assert _ladder() == REFERENCES["ladder"]
    assert CASES["schedule.outstanding_by_date"]() == [
        {"date": "2025-01-15", "amount": {"amount": "1000000", "currency": "USD"}},
        {"date": "2027-01-15", "amount": {"amount": "0", "currency": "USD"}},
    ]
    actual = _aggregation()
    assert actual["checked"] == {"amount": "150.25", "currency": "USD"}
    assert actual["get_amount"] == [{"amount": "75", "currency": "EUR"}, None, None]
    assert actual["ladder"] == [
        {"year": 2025, "non_principal": 100.25, "principal": 50, "pv": 147.5},
        {"year": 2026, "non_principal": 75, "principal": 0, "pv": 70.125},
    ]


def test_coupon_and_ex_coupon_accrual_controls() -> None:
    # ACT/ACT ICMA regular half-year coupon, Labor Day postpones payment.
    assert _treasury_first_coupon() == {
        "accrual_end": "2025-08-31",
        "payment": "2025-09-02",
        "amount": {"amount": "2062500", "currency": "USD"},
    }
    # 6% 30/360 on USD 1m at 0, 90, 175 and 166 days. The last five
    # days of the first period are owed by the seller when ex-coupon.
    actual = _accrual()
    assert actual["amount"] == {"amount": "15000", "currency": "USD"}
    for key, amounts in [
        ("index", ["0", "15000", "29166.66666666666666667", "27666.66666666666666667"]),
        ("index_ex_coupon", ["15000", "-833.33333333333333333"]),
    ]:
        for row, amount in zip(actual[key], amounts, strict=True):
            assert row["currency"] == "USD"
            assert Decimal(row["amount"]) == pytest.approx(Decimal(amount), abs=Decimal("1e-10"))


@pytest.mark.parametrize(
    ("case", "field"),
    [("specs.default_model", "mdr"), ("specs.prepayment_model", "smm"), ("specs.recovery_model", "recovery_rate")],
)
def test_monthly_rates(case: str, field: str) -> None:
    for row, reference in zip(CASES[case]()[field], REFERENCES[field], strict=True):
        assert row == pytest.approx(reference, abs=REFERENCES["rate_abs_tol"])


def test_coupon_rows_against_independent_schedules() -> None:
    # QuantLib 1.43 US SOFR T+2, modified-following 3M periods and ACT/360
    # applied to 60-digit Decimal log-linear forward factors. The margin
    # steps from 150 to 250 basis points on 15 January 2026.
    projected = [
        "13805.548490204457",
        "14278.372467708612",
        "14761.70191361098",
        "15098.015513947976",
        "15041.66430628133",
        "15363.577897162784",
        "15700.002234519969",
        "15862.674976005615",
    ]
    stepped, window = _margin_steps()
    for schedule, expected in [
        (CASES["builder.floating_with_market"](), projected),
        (_build_cashflow_schedule(), projected),
        (window, projected),
        (
            stepped,
            [*projected[:4], "17541.664306281327", "17891.35567494056", "18255.557790075523", "18418.23053156117"],
        ),
        (CASES["builder.fixed_to_float"](), ["15000", "15000", "15000", "15000", *projected[4:]]),
    ]:
        rows = schedule["flows"]
        assert rows[0]["amount"] == {"amount": "-1000000", "currency": "USD"}
        assert rows[-1]["amount"] == {"amount": "1000000", "currency": "USD"}
        for row, amount in zip(rows[1:-1], expected, strict=True):
            assert row["amount"]["currency"] == "USD"
            assert Decimal(row["amount"]["amount"]) == pytest.approx(
                Decimal(amount), abs=Decimal(str(REFERENCES["usd_abs_tol"]))
            )
    assert [f.amount.amount for f in bond().coupons()] == pytest.approx([30000.0, 30000.0, 30000.0, 30000.0], abs=1e-9)


@pytest.mark.parametrize(
    ("reset", "expected_index", "expected_amount"),
    [
        # USNY spot + 2 and 3M modified following; the January 2026 maturity
        # rolls past the Martin Luther King Jr. holiday.
        (dt.date(2025, 1, 15), 0.04022219396081805, 13805.548490204514),  # Jan 17 to Apr 17, 2025
        (dt.date(2025, 10, 15), 0.04407919114153533, 15098.015513947917),  # Oct 17, 2025 to Jan 20, 2026
    ],
)
def test_term_projection_uses_the_benchmark_spot_interval(
    reset: dt.date, expected_index: float, expected_amount: float
) -> None:
    """Check the fixture against QuantLib log-linear projection factors and ACT/360."""
    flows = builder().floating_cf(floating()).build(market()).get_flows()
    coupon = next(flow for flow in flows if flow.kind == CFKind.FLOATING and flow.reset_date == reset)
    assert coupon.accrual is not None
    assert coupon.accrual.projected_index_rate == pytest.approx(expected_index, abs=1e-13, rel=0)
    assert coupon.amount.amount == pytest.approx(expected_amount, abs=1e-8)


def test_historical_coupon_uses_contractual_index_after_projection_curve_replacement() -> None:
    from finstack_quant.core.market_data import ScalarTimeSeries

    snapshot = json.loads(MARKET_JSON)
    curve = next(item for item in snapshot["curves"] if item["type"] == "forward")
    snapshot["curves"].append({**curve, "id": "PROXY"})
    mkt = MarketContext.from_json(json.dumps(snapshot))
    mkt.insert_series(ScalarTimeSeries("FIXING:PROXY", [(ISSUE, 0.05)], "step", "error"))

    def coupon(projection: str) -> Decimal:
        spec = json.loads(json.dumps(FLOATING_SPEC))
        spec["rate_spec"].update(index_id="CONTRACT", forward_curve_id=projection, spread_bp="0")
        schedule = (
            CashFlowSchedule
            .builder()
            .principal(usd(100_000_000), ISSUE, dt.date(2025, 4, 15))
            .floating_cf(FloatingCouponSpec.from_json(json.dumps(spec)))
            .build_as_of(mkt, dt.date(2025, 2, 1))
        )
        row = next(row for row in json.loads(schedule.to_json())["flows"] if row["kind"] == "floating")
        return Decimal(row["amount"]["amount"])

    with pytest.raises(ValueError, match="CONTRACT"):
        coupon("PROXY")
    mkt.insert_series(ScalarTimeSeries("FIXING:CONTRACT", [(ISSUE, 0.04)], "step", "error"))
    for projection in (curve["id"], "PROXY"):
        assert coupon(projection) == 1_000_000
