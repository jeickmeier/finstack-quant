"""Cash-flow schedules built from a JSON spec: load the text, build, serialise."""

from __future__ import annotations

import datetime
import doctest
import json

import pytest

from finstack_quant.cashflows import build_cashflow_schedule
from finstack_quant.cashflows.accrual import accrued_interest
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import Bond, price_instrument


def _custom_cashflow_bond(
    bond_id: str,
    schedule: CashFlowSchedule,
    day_count: str,
    quote_compounding: str,
    discount_curve_id: str,
    quoted_clean_price_pct: float | None = None,
) -> Bond:
    builder = (
        Bond
        .builder()
        .id(bond_id)
        .notional(Money(1_000_000, "USD"))
        .issue_date("2024-08-31")
        .maturity("2025-08-31")
        .cashflow_spec({
            "custom": {
                "schedule": schedule,
                "conventions": {
                    "frequency": {"count": 12, "unit": "months"},
                    "day_count": day_count,
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "stub": "none",
                    "grid": "natural",
                    "adjust_accrual_dates": False,
                    "payment_lag_days": 0,
                },
            }
        })
        .quote_compounding(quote_compounding)
        .discount_curve_id(discount_curve_id)
        .settlement_convention({"settlement_days": 0, "settlement_calendar_id": "weekends_only"})
    )
    if quoted_clean_price_pct is not None:
        builder = builder.instrument_pricing_overrides({
            "market_quotes": {"quoted_clean_price_pct": quoted_clean_price_pct}
        })
    return builder.build()


def _schedule_json(spec_json: str, market_json: str | None = None, as_of: object = None) -> str:
    """Build a schedule from JSON text: load the spec and the market, build, serialise."""
    market = MarketContext.from_json(market_json) if market_json is not None else None
    return build_cashflow_schedule(json.loads(spec_json), market, as_of).to_json()


def _quote(schedule_json: str, as_of: datetime.date | str) -> float:
    """Quote a USD schedule from JSON with all coupons held to payment."""
    return accrued_interest(CashFlowSchedule.from_json(schedule_json), as_of, "USD", []).amount


def test_typed_build_runtime_doc_example() -> None:
    """The installed callable's example must use the canonical program wire form."""
    example = doctest.DocTestParser().get_doctest(
        build_cashflow_schedule.__doc__ or "", {}, "build_cashflow_schedule", None, 0
    )
    assert example.examples
    result = doctest.DocTestRunner().run(example)
    assert result.failed == 0


def _cashflow_spec() -> str:
    return json.dumps({
        "notional": {
            "opening_date": "2024-08-31",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-08-31",
        "maturity": "2025-08-31",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "coupon_type": "cash",
                    "rate": "0.06",
                    "schedule": {
                        "frequency": {"count": 12, "unit": "months"},
                        "day_count": "30_360",
                        "business_day_convention": "following",
                        "calendar_id": "weekends_only",
                        "stub": "none",
                        "grid": "natural",
                        "adjust_accrual_dates": False,
                        "payment_lag_days": 0,
                    },
                },
            }
        ],
    })


def _market_json() -> str:
    return json.dumps({
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": "USD-OIS",
                "base": "2024-01-01",
                "day_count": "act_365f",
                "knot_points": [[0.0, 1.0], [1.0, 0.95], [5.0, 0.80]],
                "interp_style": "linear",
                "extrapolation": "extend",
            }
        ],
        "fx": None,
        "surfaces": [],
        "prices": {},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })


def _floating_cashflow_spec() -> str:
    return json.dumps({
        "notional": {
            "opening_date": "2025-01-15",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2026-01-15",
        "coupon_program": [
            {
                "kind": "floating",
                "spec": {
                    "rate_spec": {
                        "index_id": "USD-SOFR-3M",
                        "forward_curve_id": "USD-SOFR-3M",
                        "spread_bp": "150.0",
                        "gearing": "1.0",
                        "gearing_includes_spread": True,
                        "index_floor_bp": None,
                        "all_in_floor_bp": None,
                        "all_in_cap_bp": None,
                        "index_cap_bp": None,
                        "reset_lag_days": 0,
                        "fixing_calendar_id": None,
                        "compounding": "simple",
                        "overnight_basis": None,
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
                },
            }
        ],
    })


def _floating_market_json() -> str:
    market = json.loads(_market_json())
    market["curves"].append({
        "type": "forward",
        "id": "USD-SOFR-3M",
        "base": "2025-01-15",
        "day_count": "act_360",
        "index_tenor": {"count": 3, "unit": "months"},
        "knot_points": [[0.0, 1.0], [1.0, 0.9656054162575665], [5.0, 0.8065414401773269]],
        "interp_style": "log_linear",
        "extrapolation": "extend",
    })
    return json.dumps(market)


def test_cashflows_namespace_build_validate_accrual_and_price_bond() -> None:
    schedule_json = _schedule_json(_cashflow_spec())
    schedule = json.loads(schedule_json)
    assert schedule["meta"]["issue_date"] == "2024-08-31"

    assert json.loads(CashFlowSchedule.from_json(schedule_json).to_json()) == schedule
    flows = CashFlowSchedule.from_json(schedule_json).get_settlements("2024-01-01", True)
    assert len(flows) == len(schedule["flows"])
    # QuantLib US 30/360, contractual issue on August 31, 178 days to February 28.
    assert _quote(schedule_json, "2025-02-28") == pytest.approx(29666.666666666668, abs=1e-8)

    bond = _custom_cashflow_bond(
        "CUSTOM-CF", CashFlowSchedule.from_json(schedule_json), "30_360", "quarterly", "USD-OIS", 99.0
    )
    instrument = json.loads(bond.to_json())
    assert instrument["instrument"]["type"] == "bond"

    market = MarketContext.from_json(_market_json())
    result = price_instrument(bond, market, "2024-09-03", "discounting")
    wire_result = price_instrument(instrument, market, "2024-09-03", "discounting")
    # 99 clean plus three contractual 30/360 days of accrued interest.
    assert result.value.amount == pytest.approx(990_500.0, abs=1e-7)
    assert wire_result.value.amount == pytest.approx(990_500.0, abs=1e-7)
    # Also exercise discounting without a market quote. The full 6% coupon
    # accrues from Aug 31 to Aug 31 and pays Sep 1. ACT/365F linear factors.
    unquoted = _custom_cashflow_bond(
        "UNQUOTED", CashFlowSchedule.from_json(schedule_json), "30_360", "quarterly", "USD-OIS"
    )
    discounted = price_instrument(unquoted, market, "2024-09-03", "discounting")
    assert discounted.value.amount == pytest.approx(1014618.6560816558, abs=1e-7)
    assert result.instrument_id == "CUSTOM-CF"
    assert result.currency == "USD"


def test_cashflows_builds_floating_schedule_with_market_json() -> None:
    schedule_json = _schedule_json(_floating_cashflow_spec(), _floating_market_json(), "2025-01-15")
    schedule = json.loads(schedule_json)

    float_flows = [flow for flow in schedule["flows"] if flow["kind"] == "floating"]
    assert float_flows
    # QuantLib US Settlement T+2 and modified-following benchmark maturities.
    assert [row["rate"] for row in float_flows] == pytest.approx(
        [0.050153572593264924, 0.05015528399506617, 0.050156995507876945, 0.05122467711898353], abs=1e-13
    )
    assert [float(row["amount"]["amount"]) for row in float_flows] == pytest.approx(
        [12538.39314831623, 12678.141232086173, 12817.898852012997, 13090.75081929579], abs=1e-8
    )


def test_cashflows_builds_step_up_with_payment_program() -> None:
    spec = json.loads(_cashflow_spec())
    spec["issue_date"] = "2024-01-01"
    spec["notional"]["opening_date"] = spec["issue_date"]
    spec["maturity"] = "2026-01-01"
    fixed = spec["coupon_program"][0]["spec"]
    initial_rate = fixed.pop("rate")
    spec["coupon_program"] = [
        {
            "kind": "step_up",
            "spec": {
                **fixed,
                "initial_rate": initial_rate,
                "step_schedule": [["2025-01-01", "0.07"]],
            },
        }
    ]
    spec["payment_program"] = [
        {
            "kind": "program",
            "steps": [
                {"until": "2025-01-01", "split": "pik"},
                {"until": "2026-01-01", "split": "cash"},
            ],
        }
    ]

    schedule = json.loads(_schedule_json(json.dumps(spec)))
    assert any(flow["kind"] == "pik" for flow in schedule["flows"])


def test_cashflows_builds_fixed_to_float_and_explicit_windows() -> None:
    floating = json.loads(_floating_cashflow_spec())["coupon_program"][0]["spec"]
    market = _floating_market_json()
    schedule = floating["schedule"]
    base = {
        "notional": {
            "opening_date": "2025-01-01",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-01",
        "maturity": "2027-01-01",
    }

    fixed_to_float = {
        **base,
        "coupon_program": [
            {
                "kind": "fixed_to_float",
                "switch": "2026-01-01",
                "fixed": {"coupon_type": "cash", "rate": "0.04", "schedule": schedule},
                "floating": floating,
            }
        ],
    }
    with pytest.raises(ValueError, match="no publication on 2026-01-01"):
        _schedule_json(json.dumps(fixed_to_float), market, "2025-01-15")
    # A separate T-2 contract observes Term SOFR on the second preceding publication day.
    floating["rate_spec"]["reset_lag_days"] = 2
    built = json.loads(_schedule_json(json.dumps(fixed_to_float), market, "2025-01-15"))
    assert {flow["kind"] for flow in built["flows"]} >= {"fixed", "floating"}

    explicit_windows = {
        **base,
        "coupon_program": [
            {
                "kind": "fixed_window",
                "start": "2025-01-01",
                "end": "2026-01-01",
                "spec": {"coupon_type": "cash", "rate": "0.04", "schedule": schedule},
            },
            {
                "kind": "floating_window",
                "start": "2026-01-01",
                "end": "2027-01-01",
                "spec": floating,
            },
        ],
    }
    built = json.loads(_schedule_json(json.dumps(explicit_windows), market, "2025-01-15"))
    assert {flow["kind"] for flow in built["flows"]} >= {"fixed", "floating"}


def test_cashflows_reports_overlapping_payment_windows() -> None:
    spec = json.loads(_cashflow_spec())
    spec["issue_date"] = "2025-01-01"
    spec["notional"]["opening_date"] = spec["issue_date"]
    spec["maturity"] = "2027-01-01"
    spec["payment_program"] = [
        {
            "kind": "window",
            "start": "2025-01-01",
            "end": "2026-06-01",
            "split": "pik",
        },
        {
            "kind": "window",
            "start": "2026-01-01",
            "end": "2027-01-01",
            "split": "cash",
        },
    ]

    with pytest.raises(ValueError, match="overlapping payment windows"):
        _schedule_json(json.dumps(spec))


def test_cashflows_accrued_interest_requires_aligned_first_ex_dates() -> None:
    schedule = CashFlowSchedule.from_json(_schedule_json(_cashflow_spec()))
    assert accrued_interest(schedule, "2025-02-28", "USD", ["2025-08-27"]).amount == pytest.approx(
        29666.666666666668, abs=1e-8
    )
    with pytest.raises(ValueError, match="first ex date"):
        accrued_interest(schedule, "2025-02-28", "USD", [None, None])


def test_cashflows_bond_from_cashflows_allows_missing_quoted_clean_price_pct() -> None:
    schedule_json = _schedule_json(_cashflow_spec())
    schedule = CashFlowSchedule.from_json(schedule_json)
    bond = _custom_cashflow_bond("CUSTOM-CF-NO-QUOTE", schedule, "act_365f", "periodic(1)", "USD-OIS")
    instrument = json.loads(bond.to_json())

    assert instrument["instrument"]["type"] == "bond"
    spec = instrument["instrument"]["spec"]
    assert spec["id"] == "CUSTOM-CF-NO-QUOTE"
    assert spec["cashflow_spec"]["custom"]["conventions"]["day_count"] == "act_365f"
    assert spec["cashflow_spec"]["custom"]["schedule"] == json.loads(schedule_json)
    with pytest.raises(ValueError, match="unknown_day_count"):
        _custom_cashflow_bond("BAD-QUOTE", schedule, "unknown_day_count", "periodic(1)", "USD-OIS")


def test_cashflows_reject_malformed_json_and_invalid_dates() -> None:
    schedule_json = _schedule_json(_cashflow_spec())

    # Validation/parse failures map to ValueError per the binding error contract
    # (finstack-quant-py/src/errors.rs `core_to_py`).
    with pytest.raises(ValueError, match="CashFlowSchedule"):
        CashFlowSchedule.from_json("{not json")

    with pytest.raises(ValueError, match="CashFlowSchedule"):
        CashFlowSchedule.from_json(
            json.dumps({
                "schema_version": "finstack_quant.cashflows.schedule/1",
                "schedule": json.loads(schedule_json),
            })
        )

    # `as_of` now accepts `datetime.date | str`, so a malformed string is
    # rejected by the shared date extractor before it reaches the cashflow
    # crate. Same `ValueError`, but the message names the offending value and
    # the reason, and is identical across every date-taking entry point.
    with pytest.raises(ValueError, match=r"Invalid date '2025-02-30'"):
        _quote(schedule_json, "2025-02-30")

    # The date-object spelling must reach the same computation as the string.
    assert _quote(schedule_json, datetime.date(2025, 6, 30)) == (_quote(schedule_json, "2025-06-30"))


def test_cashflows_reject_malformed_market_json() -> None:
    with pytest.raises(ValueError, match="JSON parse error"):
        _schedule_json(_floating_cashflow_spec(), "{not json")


def test_cashflows_missing_forward_curve_raises_key_error() -> None:
    # Missing-id lookups (forward curve not in market) map to KeyError per
    # the binding error contract (finstack-quant-py/src/errors.rs `core_to_py`).
    with pytest.raises(KeyError, match="USD-SOFR-3M"):
        _schedule_json(_floating_cashflow_spec(), _market_json(), "2025-01-15")


def test_cashflows_build_is_deterministic_and_accrual_is_finite() -> None:
    # Cross-language determinism fixture: the same spec is exercised in
    # finstack-quant-wasm/tests/facade/cashflows.test.mjs so the surfaces are comparable.
    first = _schedule_json(_cashflow_spec())
    second = _schedule_json(_cashflow_spec())
    assert first == second  # byte-identical canonical JSON

    accrued = _quote(first, "2025-02-28")
    assert isinstance(accrued, float)
    assert accrued == pytest.approx(29666.666666666668, abs=1e-8)


def test_cashflows_reject_amortization_over_notional() -> None:
    schedule = json.loads(_schedule_json(_cashflow_spec()))
    schedule["flows"].append({
        "date": "2025-03-31",
        "reset_date": None,
        "amount": {"amount": "1000011", "currency": "USD"},
        "kind": "amortization",
        "accrual_factor": 0.0,
        "rate": None,
        "principal_delta": {"amount": "-1000011", "currency": "USD"},
        "principal_date": "2025-03-31",
    })

    with pytest.raises(ValueError, match="principal repayments exceed outstanding"):
        CashFlowSchedule.from_json(json.dumps(schedule))


@pytest.mark.parametrize(
    ("issue_date", "maturity", "day_count", "as_of", "expected"),
    [
        ("2025-01-15", "2025-10-15", "act_act_isma", "2025-07-15", 50_000.0),
        ("2024-08-31", "2025-02-28", "30e_360_isda", "2025-01-31", 41_666.666666666664),
    ],
)
def test_accrual_retains_contractual_day_count_context(
    issue_date: str, maturity: str, day_count: str, as_of: str, expected: float
) -> None:
    spec = json.loads(_cashflow_spec())
    spec.update(issue_date=issue_date, maturity=maturity)
    spec["notional"]["opening_date"] = spec["issue_date"]
    spec["coupon_program"][0]["spec"]["rate"] = "0.1"
    spec["coupon_program"][0]["spec"]["schedule"].update(
        frequency={"count": 6, "unit": "months"},
        day_count=day_count,
        business_day_convention="unadjusted",
        stub="long_back",
    )
    raw = CashFlowSchedule.from_json(_schedule_json(json.dumps(spec))).to_json()
    assert _quote(raw, as_of) == pytest.approx(expected, abs=1e-8)


def test_icma_long_back_stub_preserves_february_roll_day_accrual() -> None:
    spec = json.loads(_cashflow_spec())
    spec.update(issue_date="2025-01-30", maturity="2025-03-15")
    spec["notional"]["opening_date"] = spec["issue_date"]
    spec["coupon_program"][0]["spec"]["rate"] = "0.12"
    spec["coupon_program"][0]["spec"]["schedule"].update(
        frequency={"count": 1, "unit": "months"},
        day_count="act_act_isma",
        business_day_convention="unadjusted",
        stub="long_back",
    )
    raw = CashFlowSchedule.from_json(_schedule_json(json.dumps(spec))).to_json()
    # [2025-01-30, 2025-02-28) = 1/12 year -> 10,000; [2025-02-28, 2025-03-15) inside
    # [2025-02-28, 2025-03-30) = 15/(12*30) = 1/24 year -> 5,000 (total coupon 15,000).
    assert _quote(raw, "2025-02-28") == pytest.approx(10_000.0, abs=1e-8)


def test_typed_accrual_reference_metadata_roundtrips() -> None:
    from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual, CFKind
    from finstack_quant.core.dates import DayCount, DayCountContext
    from finstack_quant.core.money import Money

    start = datetime.date(2025, 1, 15)
    end = datetime.date(2025, 10, 15)
    july = datetime.date(2025, 7, 15)
    next_january = datetime.date(2026, 1, 15)
    with pytest.raises(ValueError, match="nominal boundaries"):
        CashFlowAccrual(start, end, DayCount.ACT_ACT_ISMA, DayCountContext(coupon_period=(start, july), frequency="6M"))

    metadata = CashFlowAccrual(
        start,
        end,
        DayCount.ACT_ACT_ISMA,
        DayCountContext(frequency="6M", end_is_termination_date=True),
        nominal_dates=[start, july, next_january],
    )
    # Authored ICMA long stub with one full and one half semiannual period.
    flow = CashFlow(end, Money(75_000, "USD"), CFKind.STUB, 0.75).with_accrual(metadata)
    restored = CashFlow.from_json(flow.to_json())
    assert restored.accrual_factor == pytest.approx(0.75)
    assert restored.accrual is not None
    assert restored.accrual.nominal_dates == [start, july, next_january]
    assert restored.accrual.context.coupon_period is None
    assert restored.accrual.context.end_is_termination_date is True


def test_build_cashflow_schedule_accepts_as_of_cutoff() -> None:
    from finstack_quant.core.cashflow import CFKind
    from finstack_quant.core.market_data import MarketContext, ScalarTimeSeries

    spec = json.loads(_floating_cashflow_spec())
    market_without_fixing = MarketContext.from_json(_floating_market_json())
    with pytest.raises((KeyError, ValueError), match=r"fixing|FIXING"):
        build_cashflow_schedule(spec, market_without_fixing, as_of="2025-02-01")

    market = MarketContext.from_json(_floating_market_json())
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", [(datetime.date(2025, 1, 15), 0.06)], "step", "error"))
    typed = build_cashflow_schedule(spec, market, as_of=datetime.date(2025, 2, 1))
    assert typed.to_json() == build_cashflow_schedule(spec, market, as_of="2025-02-01").to_json()
    first_coupon = next(flow for flow in typed.get_flows() if flow.kind == CFKind.FLOATING)
    assert first_coupon.rate == pytest.approx(0.075, abs=1e-12)
