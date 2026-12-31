"""Typed cashflows surface: Python results against the cross-host fixtures.

``finstack-quant-wasm/tests/facade/cashflows_parity.test.mjs`` computes every
case below through the WASM facade and checks the read-only baseline in
``finstack-quant-wasm/tests/facade/parity/cashflows_parity.json``. The same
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
from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest
from finstack_quant.cashflows.aggregation import (
    aggregate_by_period,
    calendar_year_ladder,
    cash_total,
)
import finstack_quant.cashflows.builder as cfb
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
from finstack_quant.cashflows.fixings import ProjectedFixing, materialize_fixings
from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual, CFKind
from finstack_quant.core.dates import DayCount, DayCountContext, PeriodPlan, Tenor, build_periods
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money

PARITY_DIR = Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/parity"
PARITY: dict[str, Any] = json.loads((PARITY_DIR / "cashflows_parity.json").read_text())
MARKET_JSON = (PARITY_DIR / "parity_market.json").read_text()

ISSUE = dt.date(2025, 1, 15)
CURVE_DATE = dt.date(2025, 1, 1)
MATURITY = dt.date(2027, 1, 15)
FIXED_SPEC = {
    "coupon_type": "cash",
    "rate": "0.06",
    "schedule": {
        "frequency": {"count": 6, "unit": "months"},
        "day_count": "30_360",
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
        "stub": "none",
        "grid": "natural",
        "adjust_accrual_dates": False,
        "payment_lag_days": 0,
    },
}
FLOATING_SPEC = {
    "rate_spec": {
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "150",
        "gearing": "1",
        "gearing_includes_spread": True,
        "compounding": "simple",
        "reset_lag_days": 0,
    },
    "coupon_type": "cash",
    "schedule": {
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
        "stub": "none",
        "grid": "natural",
        "adjust_accrual_dates": False,
        "payment_lag_days": 0,
    },
}


def usd(amount: float) -> Money:
    return Money(amount, "USD")


def fixed(**overrides: Any) -> FixedCouponSpec:
    schedule = dict(FIXED_SPEC["schedule"])
    for key in schedule:
        if key in overrides:
            schedule[key] = overrides.pop(key)
    return FixedCouponSpec.from_json(json.dumps({**FIXED_SPEC, "schedule": schedule, **overrides}))


def floating() -> FloatingCouponSpec:
    return FloatingCouponSpec.from_json(json.dumps(FLOATING_SPEC))


def market() -> MarketContext:
    return MarketContext.from_json(MARKET_JSON)


def builder() -> Any:
    return (
        CashFlowSchedule
        .builder()
        .principal(usd(1_000_000), ISSUE, ISSUE, MATURITY)
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
    )


def bond() -> CashFlowSchedule:
    return builder().fixed_cf(fixed()).build()


def _treasury_first_coupon() -> dict[str, Any]:
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(usd(100_000_000), dt.date(2025, 2, 28), dt.date(2025, 2, 28), dt.date(2027, 2, 28))
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
        .fixed_cf(fixed(rate="0.04125", day_count="act_act_isma", calendar_id="usny", grid="end_of_month"))
        .build()
    )
    coupon = wire(schedule.coupons()[0])
    return {"accrual_end": coupon["accrual"]["end"], "payment": coupon["date"], "amount": coupon["amount"]}


def periods() -> PeriodPlan:
    return build_periods("2025Q1..2027Q1")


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
            "cash": usd(100_000),
            "kind": "amortization",
        })
        .build()
    )


def _prepayment_events() -> Any:
    # The first prepayment reduces July's installment to 150k. The second repays the remaining 750k.
    schedule = (
        builder()
        .amortization(AmortizationSpec.custom_principal([(dt.date(2025, 7, 15), usd(250_000))]))
        .add_principal_event({
            "date": "2025-04-15",
            "payment_date": "2025-04-17",
            "kind": "pre_payment",
            "delta": usd(-100_000),
            "cash": usd(100_000),
            "application_order": "forward_order",
        })
        .add_principal_event({
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "kind": "pre_payment",
            "delta": usd(-750_000),
            "cash": usd(750_000),
        })
        .build()
    )
    return [
        [f["kind"], f["principal_date"], f["date"], f["principal_delta"]["amount"], f["amount"]["amount"]]
        for f in wire(schedule)["flows"]
    ]


def test_revolving_settlement_is_literal_and_overdraft_rejected() -> None:
    event: dict[str, Any] = {
        "date": "2025-06-15",
        "payment_date": "2025-06-17",
        "kind": "revolving_repayment",
        "delta": usd(-100),
        "cash": usd(102),
    }

    def schedule(**overrides: Any) -> Any:
        builder = (
            CashFlowSchedule
            .builder()
            .principal(usd(100), ISSUE, ISSUE, MATURITY)
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
        )
        return wire(builder.add_principal_event({**event, **overrides}).build())

    for override, expected in [({}, 102), ({"cash": usd(90)}, 90), ({"cash": usd(-150)}, -150)]:
        row = next(f for f in schedule(**override)["flows"] if f["kind"] == "revolving_repayment")
        assert row["principal_date"] == event["date"]
        assert row["date"] == event["payment_date"]
        assert row["principal_delta"]["amount"] == "-100"
        assert row["amount"]["amount"] == str(expected)
    with pytest.raises(ValueError, match="unknown field"):
        schedule(settlement_cash=usd(-150))
    with pytest.raises(ValueError, match="negative"):
        schedule(delta=usd(-150))
    assert schedule(kind="pre_payment", delta=usd(50))["flows"][-1]["amount"]["amount"] == "150"


def test_same_day_movements_close_together_and_preserve_each_settlement() -> None:
    repayment = {
        "date": "2025-06-15",
        "payment_date": "2025-06-18",
        "kind": "revolving_repayment",
        "delta": usd(-75),
        "cash": usd(77),
    }
    draw = {
        "date": "2025-06-15",
        "payment_date": "2025-06-16",
        "kind": "revolving_draw",
        "delta": usd(50),
        "cash": usd(-49),
    }
    for first, second in [(repayment, draw), (draw, repayment)]:
        builder = (
            CashFlowSchedule
            .builder()
            .principal(usd(50), ISSUE, ISSUE, MATURITY)
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
        )
        invalid = dict(first)
        del invalid["cash"]
        with pytest.raises(ValueError, match=r"missing field .*cash"):
            builder.add_principal_event(invalid)
        schedule = builder.add_principal_event(first).add_principal_event(second).build()
        rows = wire(schedule)["flows"]
        assert [(f["kind"], f["amount"]["amount"], f["principal_delta"]["amount"]) for f in rows] == [
            ("notional", "-50", "0"),
            ("revolving_draw", "-49", "50"),
            ("revolving_repayment", "77", "-75"),
            ("notional", "25", "-25"),
        ]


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
        .payment_splits_until([(switch, CouponType.PIK), (MATURITY, CouponType.split("0.5"))])
        .build()
    )


def test_payment_steps_reject_duplicates_atomically_and_retain_the_base_split() -> None:
    program = builder().fixed_cf(fixed(coupon_type="pik"))
    switch = dt.date(2026, 1, 15)
    with pytest.raises(ValueError, match="dates must be strictly increasing"):
        program.payment_splits_until([(switch, CouponType.CASH), (switch, CouponType.PIK)])
    rows = wire(program.payment_splits_until([(switch, CouponType.CASH)]).build())["flows"]
    assert [flow["kind"] for flow in rows] == ["notional", "fixed", "fixed", "pik", "pik", "notional"]


def _margin_steps() -> Any:
    return [
        wire(builder().float_margin_steps([(dt.date(2026, 1, 15), "250")], floating()).build(market(), CURVE_DATE)),
        wire(builder().add_floating_window(ISSUE, MATURITY, floating()).build(market(), CURVE_DATE)),
    ]


def _accessors() -> Any:
    schedule = bond()
    return {
        "flows": wire(schedule.get_flows()),
        "coupons": wire(schedule.coupons()),
        "dates": wire(schedule.dates()),
        "opening": schedule.get_opening(),
        "meta": wire(schedule.get_meta()),
    }


def ladder_rows(table: Any) -> Any:
    """The rows a WASM caller sees for a ladder table."""
    return [
        {"year": row["year"]}
        | {column: {"amount": row[column], "currency": row["currency"]} for column in ("principal_cash", "other_cash")}
        for row in table.to_records()
    ]


def _ladder() -> Any:
    return ladder_rows(bond().calendar_year_ladder())


def _from_parts() -> Any:
    schedule = bond()
    flows = schedule.get_flows()
    return [
        wire(CashFlowSchedule.from_flows(flows, schedule.get_opening(), schedule.get_meta())),
        wire(CashFlowSchedule.from_flows(flows[1:3], None, CashFlowMeta(representation="contractual"))),
    ]


def _build_cashflow_schedule() -> Any:
    spec = {
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2025-01-15",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2027-01-15",
        "coupon_program": [{"kind": "floating", "spec": FLOATING_SPEC}],
    }
    return wire(cashflows.build_cashflow_schedule(spec, market(), CURVE_DATE))


def _merge() -> Any:
    meta = CashFlowMeta(representation="contractual")
    first = CashFlowSchedule.from_flows(bond().get_flows(), None, meta)
    second = CashFlowSchedule.from_flows(
        [CashFlow(dt.date(2025, 6, 30), usd(1500), CFKind.FEE, 0.0)],
        None,
        meta,
    )
    return wire(merge_cashflow_schedules([first, second]))


def _accrual() -> Any:
    schedule = bond()
    linear = AccrualIndex.build(schedule, "USD", [])
    with_ex_coupon = AccrualIndex.build(schedule, "USD", ["2025-07-08", None, None, None])
    return {
        "amount": wire(accrued_interest(schedule, dt.date(2025, 4, 15), "USD", [])),
        "index_currency": wire(linear.get_currency()),
        "index": [wire(linear.get_accrued(date)) for date in ("2025-01-15", "2025-04-15", "2025-07-10", "2026-12-31")],
        "index_ex_coupon": [wire(with_ex_coupon.get_accrued(date)) for date in ("2025-04-15", "2025-07-10")],
    }


def _aggregation() -> Any:
    flows = [
        (dt.date(2025, 3, 15), usd(100.25)),
        (dt.date(2025, 9, 15), usd(50)),
        (dt.date(2026, 2, 1), Money(75, "EUR")),
        (dt.date(2026, 2, 2), usd(0.1)),
    ]
    aggregation = aggregate_by_period(flows, periods())
    ladder = calendar_year_ladder([
        CashFlow(dt.date(2025, 3, 15), usd(100.25), "fixed", 0.0),
        CashFlow(dt.date(2025, 9, 15), usd(50), "amortization", 0.0, principal=(usd(-50), dt.date(2025, 9, 15))),
        CashFlow(dt.date(2026, 2, 1), Money(75, "EUR"), "fee", 0.0),
    ])
    return {
        "by_period": wire(aggregation),
        "get_amount": [
            wire(aggregation.get_amount("2026Q1", "EUR")),
            wire(aggregation.get_amount("2025Q1", "EUR")),
        ],
        "checked": wire(cash_total(flows[:2], "USD")),
        "ladder": ladder_rows(ladder),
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
    schedule = ScheduleParams(
        stub="short_front",
        grid="natural",
        adjust_accrual_dates=False,
        frequency=Tenor.parse("6M"),
        day_count="30_360",
        calendar_id="weekends_only",
        business_day_convention="modified_following",
    )
    return json.loads(FixedCouponSpec("0.05", schedule, coupon_type).to_json())["coupon_type"]


def _overnight_compounding(method: FloatingLegCompounding) -> Any:
    """Read back the validated overnight compounding choice from its rate specification."""
    spec = FloatingRateSpec(
        index_id="USD-SOFR",
        forward_curve_id="USD-SOFR",
        spread_bp="0",
        gearing="1",
        gearing_includes_spread=True,
        reset_lag_days=0,
        fixing_calendar_id="sofr",
        overnight_index_constraints="daily",
        overnight_basis=DayCount.ACT_360,
        compounding=method,
    )
    return json.loads(spec.to_json())["compounding"]


def _coupon_fee_floating() -> Any:
    term = FloatingRateSpec(
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="150",
        gearing="1",
        gearing_includes_spread=True,
        reset_lag_days=0,
        compounding="simple",
        index_day_count=DayCount.ACT_360,
    )
    undrawn = FeeBase.undrawn(usd(5_000_000))
    return [
        _coupon_type_wire(CouponType.split("0.6")),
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
                stub="short_front",
                accrual_basis="opening",
            )
        ),
        json.loads(term.to_json())["index_day_count"],
        _overnight_compounding(FloatingLegCompounding.compounded_in_arrears(5)),
        _overnight_compounding(FloatingLegCompounding.compounded_with_observation_shift(2)),
        _overnight_compounding(FloatingLegCompounding.rate_cutoff(3)),
    ]


def _default_models() -> Any:
    models = [
        DefaultModelSpec.constant_cdr(0.03),
        DefaultModelSpec.sda_age(1.5),
        DefaultModelSpec.constant_cdr(0.02),
        DefaultModelSpec.vector([0.01, 0.02, 0.04]),
        DefaultModelSpec.cumulative_loss([0.5, 1.5, 2.0], 0.4),
        DefaultModelSpec.timing(0.1, [15, 30, 30, 15, 10]),
    ]
    return {
        "models": wire(models),
        "mdr": [
            [model.mdr(month, capacity) for month in (1, 12, 31, 90)]
            for model, capacity in zip(models, (None, None, None, None, 1.0, 1.0), strict=True)
        ],
    }


def _prepayment_models() -> Any:
    models = [
        PrepaymentModelSpec.constant_cpr(0.06),
        PrepaymentModelSpec.psa(1.5),
        PrepaymentModelSpec.psa(1.0),
        PrepaymentModelSpec.lockout(60, 0.1),
        PrepaymentModelSpec.abs(0.015),
        PrepaymentModelSpec.vector([0.02, 0.05, 0.08]),
    ]
    return {"models": wire(models), "smm": [[model.smm(month) for month in (1, 12, 31, 90)] for model in models]}


def _recovery_models() -> Any:
    flat = RecoveryModelSpec.from_json(json.dumps({"curve": "constant", "rate": 0.4, "lag_months": 6}))
    vector = RecoveryModelSpec.vector([0.7, 0.6, 0.55], 6)
    return {
        "vector": wire(vector),
        "recovery_rate": [[model.get_rate(month) for month in (1, 2, 3, 12)] for model in (flat, vector)],
    }


def _materialize_fixings() -> Any:
    from finstack_quant.core.market_data import ScalarTimeSeries

    opening = market()
    opening.insert_series(ScalarTimeSeries("FIXING:USD-SOFR", [], "step", "error"))
    quote = ProjectedFixing("USD-SOFR", "2025-01-03", 0.03, "2025-01-02", "USD-OIS")
    return wire(materialize_fixings(opening, [("USD-SOFR", "2025-01-03")], [quote]))["series"]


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
    "builder.floating_with_market": lambda: wire(builder().floating_cf(floating()).build(market(), CURVE_DATE)),
    "builder.fixed_to_float": lambda: wire(
        builder()
        .fixed_to_float(dt.date(2026, 1, 15), fixed(frequency={"count": 3, "unit": "months"}), floating())
        .build(market(), CURVE_DATE)
    ),
    "builder.float_margin_steps_and_floating_window": _margin_steps,
    "schedule.accessors": _accessors,
    "schedule.outstanding_by_date": lambda: dated(bond().outstanding_by_date()),
    "schedule.calendar_year_ladder": _ladder,
    "schedule.from_parts_and_from_flows": _from_parts,
    "build_cashflow_schedule": _build_cashflow_schedule,
    "get_settlements": lambda: dated(bond().get_settlements(ISSUE, True)),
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
    "specs.notional": lambda: [
        wire(Notional(usd(1_000_000.005), ISSUE, AmortizationSpec.NONE)),
        str(Notional(Money(5, "JPY"), ISSUE, AmortizationSpec.NONE).currency()),
    ],
    "specs.default_model": _default_models,
    "specs.prepayment_model": _prepayment_models,
    "specs.recovery_model": _recovery_models,
    "materialize_fixings": _materialize_fixings,
}


def test_python_cases_cover_the_fixture_file() -> None:
    assert sorted(CASES) == sorted(PARITY)


@pytest.mark.parametrize("name", sorted(CASES))
def test_python_matches_the_wasm_fixture(name: str) -> None:
    assert_same(CASES[name](), PARITY[name])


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
    schedule = CashFlowSchedule.from_flows(flows, None, CashFlowMeta(representation="contractual"))
    assert accrued_interest(schedule, "2025-04-15", "USD", []).amount == expected
    assert AccrualIndex.build(schedule, "USD", []).get_accrued("2025-04-15").amount == expected


def test_period_aggregation_get_amount_is_the_rust_lookup() -> None:
    aggregation = aggregate_by_period([(dt.date(2025, 3, 15), usd(100.25))], periods())
    assert aggregation.get_amount("2025Q1", "USD").amount == 100.25
    assert aggregation.get_amount("2025Q1", "EUR") is None
    assert aggregation.get_amount("2025Q2", "USD") is None
    assert not hasattr(aggregation, "get")


def test_period_lookup_distinguishes_empty_and_out_of_plan() -> None:
    aggregation = aggregate_by_period([(dt.date(2025, 3, 15), usd(100.25))], periods())
    assert aggregation.plan == periods()
    first = aggregation.get_period("2025Q1")
    assert first["USD"].amount == 100.25
    first["USD"] = usd(1)
    assert aggregation.get_amount("2025Q1", "USD").amount == 100.25
    assert aggregation.get_period("2025Q2") is None
    assert "2025Q2" not in aggregation
    assert len(aggregation) == 1
    assert aggregation.get_period("2025Q3") is None
    with pytest.raises(KeyError):
        _ = aggregation["2025Q3"]
    assert "2025Q3" not in aggregation
    for invalid in ["2028Q1", "nope", ""]:
        with pytest.raises(ValueError, match=r"invalid period|outside the reporting plan"):
            _ = invalid in aggregation
    for malformed in ["nope", ""]:
        with pytest.raises(ValueError, match="invalid period"):
            aggregation.get_period(malformed)
        with pytest.raises(ValueError, match="invalid period"):
            aggregation.get_amount(malformed, "USD")


@pytest.mark.parametrize(("end_of_month", "expected"), [(False, 8319672.131147541), (True, 8328767.123287671)])
def test_annual_icma_coupon_retains_contractual_february_roll(end_of_month: bool, expected: float) -> None:
    schedule = (
        CashFlowSchedule
        .builder()
        .principal(usd(100_000_000), dt.date(2024, 6, 30), dt.date(2024, 6, 30), dt.date(2027, 2, 28))
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
        .fixed_cf(
            fixed(
                rate="0.05",
                frequency={"count": 1, "unit": "years"},
                day_count="act_act_isma",
                business_day_convention="unadjusted",
                stub="long_front",
                grid="end_of_month" if end_of_month else "natural",
            )
        )
        .build()
    )
    stub = next(flow for flow in json.loads(schedule.to_json())["flows"] if flow["kind"] == "stub")
    parent = next(coupon for coupon in wire(schedule)["meta"]["coupon_calculations"] if coupon["is_stub"])
    dates = parent["accrual"]["nominal_dates"]
    assert dates == ["2024-02-29" if end_of_month else "2024-02-28", "2025-02-28", "2026-02-28"]
    assert parent["accrual"]["context"]["coupon_period"] is None
    assert Decimal(stub["amount"]["amount"]) == pytest.approx(Decimal(str(expected)), abs=Decimal("0.005"))


def test_balances_and_aggregation_totals() -> None:
    assert CASES["schedule.outstanding_by_date"]() == [
        {"date": "2025-01-15", "amount": {"amount": "1000000", "currency": "USD"}},
        {"date": "2027-01-15", "amount": {"amount": "0", "currency": "USD"}},
    ]
    actual = _aggregation()
    assert actual["checked"] == {"amount": "150.25", "currency": "USD"}
    assert actual["get_amount"] == [{"amount": "75", "currency": "EUR"}, None]
    zero_eur, fee = ({"amount": amount, "currency": "EUR"} for amount in ("0", "75"))
    assert actual["ladder"] == [
        {"year": 2025, "principal_cash": wire(usd(50)), "other_cash": wire(usd(100.25))},
        {"year": 2026, "principal_cash": zero_eur, "other_cash": fee},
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
            assert Decimal(row["amount"]["amount"]) == pytest.approx(Decimal(amount), abs=Decimal("1e-8"))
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
    flows = builder().floating_cf(floating()).build(market(), CURVE_DATE).get_flows()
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
        spec["rate_spec"].update(
            index_id="CONTRACT", forward_curve_id=projection, spread_bp="0", index_day_count="act_360"
        )
        schedule = (
            CashFlowSchedule
            .builder()
            .principal(usd(100_000_000), ISSUE, ISSUE, dt.date(2025, 4, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(FloatingCouponSpec.from_json(json.dumps(spec)))
            .build(mkt, dt.date(2025, 2, 1))
        )
        row = next(row for row in json.loads(schedule.to_json())["flows"] if row["kind"] == "floating")
        return Decimal(row["amount"]["amount"])

    with pytest.raises(ValueError, match="CONTRACT"):
        coupon("PROXY")
    mkt.insert_series(ScalarTimeSeries("FIXING:CONTRACT", [(ISSUE, 0.04)], "step", "error"))
    for projection in (curve["id"], "PROXY"):
        assert coupon(projection) == 1_000_000
