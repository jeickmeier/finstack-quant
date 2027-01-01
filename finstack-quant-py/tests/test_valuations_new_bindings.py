"""Smoke tests for valuation-owned cashflow and coupon-profile bindings.

Covers:
- B4: `instrument_cashflows` and its typed twin `instrument_cashflows`
      (``InstrumentCashflowEnvelope``).
- Product-specific coupon-profile entry points.
"""

from __future__ import annotations

from datetime import date

import pytest

from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.valuations.instruments import (
    InstrumentCashflowEnvelope,
    instrument_cashflows,
    price_instrument,
    validate_instrument_json,
)
from tests.tests_typed_helpers import projection_curve


def _instrument_json(instrument: dict[str, object]) -> dict:
    return {"schema": "finstack_quant.instrument/1", "instrument": instrument}


# B4 — instrument_cashflows


def _build_deposit_market() -> tuple[dict, MarketContext]:
    inst_json = _instrument_json({
        "type": "deposit",
        "spec": {
            "id": "DEP-B4",
            "notional": {"amount": "1000000", "currency": "USD"},
            "start_date": "2025-01-15",
            "maturity": "2025-06-15",
            "day_count": "act_360",
            "business_day_convention": "modified_following",
            "fixed_rate": "0.05",
            "discount_curve_id": "USD-OIS",
            "attributes": {},
        },
    })
    mc = MarketContext()
    mc.insert(
        DiscountCurve(
            "USD-OIS",
            date(2025, 1, 15),
            [(0.0, 1.0), (0.5, 0.975), (1.0, 0.95)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return inst_json, mc


def test_instrument_cashflows_deposit_reconciles_with_price() -> None:
    inst_json, market = _build_deposit_market()
    envelope = instrument_cashflows(inst_json, market, "2025-01-15", "discounting")
    df = envelope.to_pandas()

    assert isinstance(envelope, InstrumentCashflowEnvelope)
    assert envelope.reconciles_with_base_value is True
    assert envelope.model == "discounting"
    assert envelope.currency == "USD"
    assert envelope.as_of == date(2025, 1, 15)
    assert len(df) > 0
    for col in ("date", "amount", "currency", "kind", "discount_factor", "pv"):
        assert col in df.columns

    # Offline Hagan-West first interval gives DF 0.9793120183244651 at
    # day 151. Same-day funding is excluded and ACT/360 accrual is discounted.
    pr = price_instrument(inst_json, market, "2025-01-15", model="discounting")
    assert pr.price == pytest.approx(999_850.3675976588, abs=0.01)
    assert envelope.total_pv == pytest.approx(999_850.3675976588, abs=1e-6)
    assert list(df["pv"]) == pytest.approx([0, 20_538.349273193646, 979_312.0183244651], abs=1e-6)
    funding = envelope.flows[0]
    assert funding["native_amount"]["currency"] == "USD"
    assert float(funding["native_amount"]["amount"]) == -1_000_000.0
    assert funding["native_pv"] is None
    assert funding.get("fx_rate") is None


def test_cash_amount_adds_chosen_kinds_in_the_payment_window() -> None:
    # ACT/360 interest on USD 1m at 5% for the 151 days from 15 January to 15 June:
    # 1,000,000 * 0.05 * 151 / 360 = 20,972.2222...
    inst_json, market = _build_deposit_market()
    flows = instrument_cashflows(inst_json, market, "2025-01-15", "discounting")
    interest = flows.cash_amount(["fixed"], "2025-01-15", "2025-06-15")
    assert str(interest.currency) == "USD"
    assert interest.amount == pytest.approx(20_972.222222222223, abs=1e-9)
    # The 15 January draw is on the window's exclusive start, so only the repayment counts.
    assert flows.cash_amount(["notional", "fixed"], "2025-01-15", "2025-06-15").amount == pytest.approx(
        1_020_972.2222222222, abs=1e-6
    )
    assert flows.cash_amount(["commitment_fee"], "2025-01-15", "2025-06-15").amount == 0.0
    with pytest.raises(ValueError, match="after its start"):
        flows.cash_amount(["fixed"], "2025-06-15", "2025-06-15")
    with pytest.raises(ValueError, match="unknown cashflow kind 'not_a_kind'"):
        flows.cash_amount(["not_a_kind"], "2025-01-15", "2025-06-15")


def test_explained_price_carries_trace_and_provenance() -> None:
    inst_json, market = _build_deposit_market()

    plain = price_instrument(inst_json, market, "2025-01-15", model="discounting")
    assert plain.explanation is None
    provenance = plain.provenance
    assert provenance is not None
    assert provenance["model"] == "discounting"
    assert provenance["requested_as_of"] == "2025-01-15"
    assert provenance["market_dependencies"]["curves"]["discount_curves"] == ["USD-OIS"]
    assert "sensitivity_bumps" not in provenance

    explained = price_instrument(
        inst_json,
        market,
        "2025-01-15",
        model="discounting",
        metrics=["dv01"],
        extras={"metric_pricing_overrides": {"bump_config": {"rate_bump_bp": 5.0}}, "explain": True},
    )
    bumps = explained.provenance["sensitivity_bumps"]
    assert bumps["rate_bump_bp"] == 5.0
    assert bumps["vol_bump_decimal"] == 0.01

    trace = explained.explanation
    assert trace["type"] == "pricing"
    entries = trace["entries"]
    assert entries
    assert all(entry["kind"] == "cashflow_pv" for entry in entries)
    assert all(entry["curve_id"] == "USD-OIS" for entry in entries)
    assert [entry["pv_amount"] for entry in entries] == pytest.approx(
        [0, 20_538.349273193646, 979_312.0183244651], abs=0.01
    )
    assert explained.price == pytest.approx(999_850.3675976588, abs=0.01)

    # The stamps survive the wire format.
    restored = type(explained).from_json(explained.to_json())
    assert restored.provenance == explained.provenance
    assert restored.explanation == explained.explanation


def test_instrument_cashflows_serialization_and_dataframe() -> None:
    """PYPY-010: the envelope is compiled Rust and supports serialization and tabular views."""
    from finstack_quant import valuations

    inst_json, market = _build_deposit_market()
    envelope = instrument_cashflows(inst_json, market, "2025-01-15", "discounting")
    text = envelope.to_json()

    assert not hasattr(valuations, "instrument_cashflows")
    assert type(instrument_cashflows).__name__ == "builtin_function_or_method"
    assert InstrumentCashflowEnvelope.from_json(text).to_json() == envelope.to_json()
    df = envelope.to_pandas()
    assert str(df["date"].dtype).startswith("datetime64")
    assert list(df.columns)[:4] == ["date", "amount", "currency", "kind"]
    at = envelope.to_arrow()
    assert at.num_rows == len(df)
    assert at.column_names()[:4] == ["date", "amount", "currency", "kind"]


def test_instrument_cashflows_unsupported_model_raises() -> None:
    inst_json, market = _build_deposit_market()
    with pytest.raises(ValueError, match=r"monte_carlo_gbm|supported|not priced"):
        instrument_cashflows(inst_json, market, "2025-01-15", "monte_carlo_gbm").to_json()


def _revolving_credit_json(*, gearing: str | None = None, credit_curve: bool = False) -> dict:
    return _instrument_json({
        "type": "revolving_credit",
        "spec": {
            "id": "RC-PY-BINDING",
            "commitment": {"amount": "50000000", "currency": "USD"},
            "drawn": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-01-01",
            "maturity": "2027-01-01",
            "rate": (
                {"fixed": {"rate": "0.05"}}
                if gearing is None
                else {
                    "floating": {
                        "index_id": "USD-SOFR-3M",
                        "forward_curve_id": "USD-SOFR-3M",
                        "spread_bp": "250",
                        "gearing": gearing,
                        "gearing_includes_spread": True,
                        "floor_bp": "0",
                        "all_in_floor_bp": None,
                        "cap_bp": None,
                        "index_cap_bp": None,
                        "fixing_calendar_id": None,
                        "compounding": "simple",
                        "reset_lag_days": 2,
                    }
                }
            ),
            "day_count": "act_360",
            "business_day_convention": "modified_following",
            "yield_basis": "act_360",
            "frequency": {"count": 3, "unit": "months"},
            "quote_compounding": {"periodic": 4},
            "fees": {
                "commitment_fee_tiers": [{"threshold": "0", "bp": "25"}],
                "usage_fee_tiers": [{"threshold": "0", "bp": "10"}],
                "facility_fee_bp": 5.0,
            },
            "draw_repay_spec": {
                "deterministic": [
                    {
                        "date": "2024-06-01",
                        "amount": {"amount": "5000000", "currency": "USD"},
                        "is_draw": True,
                    }
                ]
            },
            "discount_curve_id": "USD-OIS",
            "credit_curve_id": "USD-HZ" if credit_curve else None,
            "recovery_rate": 0.4 if credit_curve else 0.0,
            "stub": "short_front",
            "attributes": {"tags": [], "meta": {}},
        },
    })


def _revolving_credit_market(*, credit_curve: bool = False) -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            date(2024, 1, 1),
            [(0.0, 1.0), (1.0, 0.97), (5.0, 0.85)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    market.insert(projection_curve("USD-SOFR-3M", date(2024, 1, 1), [(5.0, 0.03)]))
    if credit_curve:
        market.insert(
            HazardCurve("USD-HZ", date(2024, 1, 1), [(1.0, 0.02), (5.0, 0.02)], recovery_rate=0.4, day_count="act_365f")
        )
    return market


def test_revolving_credit_binding_validates_floating_rate_spec() -> None:
    with pytest.raises(ValueError, match="gearing"):
        validate_instrument_json(_revolving_credit_json(gearing="0"))


def test_revolving_credit_custom_metrics_use_as_of_balance() -> None:
    # ``drawn`` (10M of 50M) is the balance at the valuation date; the
    # fixture's 5M draw on 2024-06-01 lies in the future of 2024-03-01 and
    # must not enter the as-of metrics.
    result = price_instrument(
        _revolving_credit_json(),
        _revolving_credit_market(),
        "2024-03-01",
        "discounting",
        ["utilization_rate", "available_capacity"],
    )
    assert result.get_metric("utilization_rate") == pytest.approx(0.20)
    assert result.get_metric("available_capacity") == pytest.approx(40_000_000.0)


def test_revolving_credit_rejects_events_on_or_before_the_valuation_date() -> None:
    market = _revolving_credit_market()
    # Deterministic events in (issue_date, as_of] replay from issue_date (Wave 7C):
    # the 2024-06-01 5M draw brings drawn to 15M of 50M by 2024-07-01.
    replayed = price_instrument(
        _revolving_credit_json(),
        market,
        "2024-07-01",
        "discounting",
        ["utilization_rate", "available_capacity"],
    )
    assert replayed.get_metric("utilization_rate") == pytest.approx(0.30)
    assert replayed.get_metric("available_capacity") == pytest.approx(35_000_000.0)

    # An event dated on or before commitment (issue_date) is still rejected.
    bad = _revolving_credit_json()
    bad["instrument"]["spec"]["draw_repay_spec"]["deterministic"][0]["date"] = "2024-01-01"
    with pytest.raises(ValueError, match="must be after"):
        price_instrument(bad, market, "2024-07-01", "discounting", ["utilization_rate"])


def test_revolving_credit_credit_cashflows_fail_closed() -> None:
    with pytest.raises(ValueError, match="model-specific cashflow decomposition"):
        instrument_cashflows(
            _revolving_credit_json(credit_curve=True),
            _revolving_credit_market(credit_curve=True),
            "2024-01-01",
            "discounting",
        ).to_json()


def test_credit_envelope_excludes_prefunding_recovery() -> None:
    from finstack_quant.core.money import Money
    from finstack_quant.portfolio import Portfolio, Position, value_portfolio
    from finstack_quant.valuations.instruments import Bond

    as_of, issue, maturity = date(2024, 4, 2), date(2025, 4, 2), date(2026, 4, 2)
    market = (
        MarketContext()
        .insert(
            DiscountCurve(
                "USD-OIS",
                as_of,
                [(0.0, 1.0), (3.0, 1.0)],
                day_count="act_365f",
                interp="log_linear",
                extrapolation="extend",
            )
        )
        .insert(HazardCurve.flat("ISSUER", as_of, 0.22314355131420976, 0.4, "act_365f"))
    )
    bond = Bond.zero_coupon("FUNDED", Money(100, "USD"), issue, maturity, "continuous", "USD-OIS")
    bond = bond.to_builder().credit_curve_id("ISSUER").build()
    # Independent exponential default masses with 80% annual survival,
    # USD 40 recovery, zero rates and no default payment before funding.
    for origin, first, last, redemption, expected_pv in (
        (as_of, 0.019557291446545833, 0.01565540119610631, 64.0, 70.4),
        (issue, 0.02444661430817785, 0.01956925149513289, 80.0, 88.0),
    ):
        envelope = instrument_cashflows(bond, market, origin, "hazard_rate")
        recovery = [float(item["native_pv"]["amount"]) for item in envelope.recovery]
        assert len(recovery) == 365
        assert recovery[0] == pytest.approx(first, abs=1e-12)
        assert recovery[-1] == pytest.approx(last, abs=1e-12)
        assert all(str(item["date"]) > issue.isoformat() for item in envelope.recovery)
        assert envelope.total_pv == pytest.approx(expected_pv)
        result = price_instrument(bond, market, origin, "hazard_rate", extras={"explain": True})
        assert result.price == pytest.approx(expected_pv)
        trace = result.explanation
        assert trace is not None
        assert not trace.get("truncated")
        payments = [entry for entry in trace["entries"] if entry["kind"] == "cashflow_pv"]
        defaults = [entry["metadata"] for entry in trace["entries"] if entry.get("name") == "default_recovery_pv"]
        assert len(payments) + len(defaults) == len(trace["entries"])
        assert len(defaults) == len(envelope.recovery)
        assert all(str(item["interval_end"]) > issue.isoformat() for item in defaults)
        assert [item["pv_amount"] for item in defaults] == pytest.approx(recovery)
        assert [entry["pv_amount"] for entry in payments] == pytest.approx([0, 0, redemption])
        funding = next(entry for entry in payments if entry["date"] == issue.isoformat())
        assert funding["pv_amount"] == 0
        assert funding.get("survival_probability") is None

    book = (
        Portfolio
        .builder("SIGNED", "USD", issue)
        .position(Position("LONG", bond, 1.0))
        .position(Position("SHORT", bond, -1.0))
        .build()
    )
    valuation = value_portfolio(book, market)
    assert valuation.get_position_value("LONG").value_native.amount == pytest.approx(88.0)
    assert valuation.get_position_value("SHORT").value_native.amount == pytest.approx(-88.0)


def test_native_swap_pv_uses_each_currency_curve() -> None:
    from finstack_quant.core.dates import build_periods
    from finstack_quant.core.market_data import FxMatrix
    from finstack_quant.core.money import Money
    from finstack_quant.valuations.instruments import FxSwap

    origin = date(2024, 1, 1)
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.1)])
    market = MarketContext().insert_fx(fx)
    for curve, factor in (("USD-OIS", 0.95), ("EUR-OIS", 0.98)):
        market.insert(
            DiscountCurve(
                curve,
                origin,
                [(0.0, 1.0), (1.0, factor)],
                day_count="act_365f",
                interp="log_linear",
                extrapolation="extend",
            )
        )
    swap = (
        FxSwap.example().to_builder().far_date("2024-12-31").far_rate(1.0).notional(Money(100_000_000, "EUR")).build()
    )
    envelope = instrument_cashflows(swap, market, origin, "discounting")
    by_period = envelope.native_pv_by_period(build_periods("2024Q4..Q4"))
    assert by_period["2024Q4"]["USD"].amount == pytest.approx(95_000_000)
    assert by_period["2024Q4"]["EUR"].amount == pytest.approx(-98_000_000)


def test_agency_wal_includes_pending_june_principal() -> None:
    from finstack_quant.valuations.instruments import AgencyMbsPassthrough

    origin = date(2025, 6, 2)
    pool = (
        AgencyMbsPassthrough
        .example()
        .to_builder()
        .issue_date("2025-01-01")
        .maturity("2025-05-31")
        .wam_months(1)
        .last_paid_accrual_end("2025-04-30")
        .factor_vintage(None)
        .build()
    )
    market = MarketContext().insert(
        DiscountCurve(
            pool.discount_curve_id,
            origin,
            [(0.0, 1.0), (1.0, 0.95)],
            interp="log_linear",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    result = price_instrument(pool, market, origin, model="discounting", metrics=["wal"])
    assert result.get_metric("wal") == pytest.approx(0.06388888888888888, abs=1e-12)
