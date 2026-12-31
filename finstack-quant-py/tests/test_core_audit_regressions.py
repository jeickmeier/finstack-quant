"""Financial validation and lifecycle contracts at the Python boundary."""

from datetime import date
import json
import math

import pytest

from finstack_quant.core.dates import Schedule
from finstack_quant.core.market_data import (
    DiscountCurve,
    FxMatrix,
    HazardCurve,
    InflationCurve,
    MarketContext,
    PriceCurve,
    ScalarTimeSeries,
)
from finstack_quant.core.money import Money

_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}


def test_schedule_notebook_preview_limits_the_displayed_periods() -> None:
    schedule = (
        Schedule
        .builder("2025-01-01", "2028-01-01")
        .frequency("1M")
        .stub_rule("none")
        .grid("natural")
        .unadjusted()
        .build()
    )
    assert len(schedule.to_pandas()) == 36
    assert schedule.to_polars().height == 36
    assert schedule.to_arrow().num_rows == 36
    html = schedule._repr_html_()
    assert html is not None
    assert 1 < html.count("<tr>") < 37
    assert "..." in html
    assert "period_end" in html


def test_fixing_and_yield_inserts_use_canonical_keys_and_copies() -> None:
    series = ScalarTimeSeries("observation", [("2025-01-01", 0.035)], "step", "error")
    market = MarketContext().insert_fixing("USD-SOFR", series)
    copy = market.copy()
    copy.insert_price("SPX-DIV", 0.016)
    copy.insert_price("SPX", Money(100, "USD"))
    assert series.id == "observation"
    assert market.get_series("FIXING:USD-SOFR").id == "FIXING:USD-SOFR"
    assert market.prices() == {}
    assert copy.prices() == {"SPX-DIV": 0.016, "SPX": Money(100, "USD")}
    with pytest.raises(ValueError, match="must not already carry"):
        copy.insert_fixing("FIXING:USD-SOFR", series)


def test_market_copy_isolates_global_fx_and_dated_fixings() -> None:
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.10)])
    fx.set_quote_on("EUR", "USD", "2025-01-02", "cashflow_date", 1.05)
    market = MarketContext().insert_fx(fx)
    copy = market.copy()
    copy.fx_required().set_quotes([("EUR", "USD", 1.21)])
    fx.set_quote_on("EUR", "USD", "2025-01-02", "cashflow_date", 1.07)

    eur = Money(1_000_000, "EUR")
    assert market.convert_money(eur, "USD", "2025-01-03", "cashflow_date").amount == Money(1_100_000, "USD")
    assert copy.convert_money(eur, "USD", "2025-01-03", "cashflow_date").amount == Money(1_210_000, "USD")
    assert copy.fx_required().rate("EUR", "USD", "2025-01-02", "cashflow_date").rate == 1.05


def cpi_curve() -> InflationCurve:
    return InflationCurve(
        "CPI",
        "2025-01-01",
        [(0.0, 300.0), (1.0, 306.0), (2.0, 312.0)],
        series=_USD_SERIES,
        day_count="act_365f",
        interp="log_linear",
        extrapolation="error",
    )


@pytest.mark.parametrize(("t1", "t2"), [(1.0, 1.0), (1.0, 0.0), (math.nan, 1.0), (0.0, math.inf)])
def test_invalid_inflation_interval_raises_value_error(t1: float, t2: float) -> None:
    with pytest.raises(ValueError, match=r"finite 0\.0 <= t1 < t2"):
        cpi_curve().inflation_rate(t1, t2)


@pytest.mark.parametrize("base_cpi", [math.nan, math.inf, 0.0, -300.0])
def test_invalid_base_cpi_is_rejected(base_cpi: float) -> None:
    with pytest.raises(ValueError, match=r"positive|finite"):
        InflationCurve(
            "CPI",
            "2025-01-01",
            [(0.0, base_cpi), (1.0, 306.0)],
            series=_USD_SERIES,
            day_count="act_365f",
            interp="log_linear",
            extrapolation="error",
        )


def test_curve_deserialization_preserves_validation() -> None:
    state = json.loads(cpi_curve().to_json())
    state["knot_points"][0][1] = -300.0
    with pytest.raises(ValueError, match="positive"):
        InflationCurve.from_json(json.dumps(state))


def test_hazard_interpolation_rejects_inconsistent_survival() -> None:
    with pytest.raises(TypeError, match="interp"):
        HazardCurve(
            "HZ",
            "2025-01-01",
            [(1.0, 0.02), (2.0, 1.0)],
            recovery_rate=0.4,
            day_count="act_365f",
            interp="linear",
        )


def test_eom_rejects_incompatible_schedules() -> None:
    builder = (
        Schedule.builder("2025-01-31", "2025-12-31").frequency("1M").stub_rule("none").grid("end_of_month").unadjusted()
    )
    with pytest.raises(ValueError, match="end-of-month"):
        builder.frequency("1W").build()


def test_market_condition_keeps_price_and_cpi_frozen_on_original_clock() -> None:
    cpi = cpi_curve()
    price = PriceCurve(
        id="PRICE",
        base_date="2025-01-01",
        knots=[(0.0, 100.0), (1.0, 110.0), (2.0, 120.0)],
        kind="price",
        day_count="act_365f",
        interp="linear",
        extrapolation="flat",
    )
    market = MarketContext()
    market.insert(cpi)
    market.insert(price)
    conditioned = market.condition("2025-07-03")
    assert conditioned.get_inflation_curve("CPI").base_date == date(2025, 1, 1)
    assert conditioned.get_inflation_curve("CPI").cpi(1e-8) == pytest.approx(cpi.cpi(1e-8))
    assert conditioned.get_price_curve("PRICE").price(1e-8) == pytest.approx(price.price(1e-8))


# CORE-004: one day-count parser (DayCount | str through the canonical DayCount::from_str).
@pytest.mark.parametrize("day_count", ["act_360", " ACT_360 ", "Act_360"])
def test_curve_constructors_accept_daycount_objects_and_normalized_names(day_count: str) -> None:
    from finstack_quant.core.dates import DayCount
    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve
    from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel

    for dc in (day_count, DayCount.ACT_360):
        knots = [(0.0, 1.0), (1.0, 0.95)]
        assert (
            DiscountCurve(
                "D",
                "2025-01-01",
                knots,
                interp="monotone_convex",
                extrapolation="extend",
                day_count=dc,
            ).day_count
            == DayCount.ACT_360
        )
        assert (
            DiscountCurve.from_dates(
                "D",
                "2025-01-01",
                [("2026-01-01", 0.95)],
                day_count=dc,
                interp="monotone_convex",
                extrapolation="extend",
            ).day_count
            == DayCount.ACT_360
        )
        fwd = ForwardCurve(
            id="F",
            base_date="2025-01-01",
            knots=[(1.0, 0.965)],
            interp="log_linear",
            extrapolation="extend",
            day_count=dc,
        )
        assert fwd.day_count == DayCount.ACT_360
        hz = HazardCurve("H", "2025-01-01", [(1.0, 0.02)], recovery_rate=0.4, day_count=dc)
        assert hz.day_count == DayCount.ACT_360
        cpi = InflationCurve(
            "CPI",
            "2025-01-01",
            [(0.0, 300.0), (1.0, 306.0)],
            series=_USD_SERIES,
            day_count=dc,
            interp="log_linear",
            extrapolation="error",
        )
        assert cpi.day_count == DayCount.ACT_360
        price = PriceCurve(
            id="P",
            base_date="2025-01-01",
            knots=[(0.0, 100.0), (1.0, 101.0)],
            day_count=dc,
            kind="price",
            interp="linear",
            extrapolation="flat",
        )
        assert price.day_count == DayCount.ACT_360
        merton = MertonModel(
            100.0, 0.2, 80.0, 0.03, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        )
        assert (
            merton.to_hazard_curve("M", "2025-01-01", [1.0, 2.0], 0.4, dc, {"survival_basis": "terminal_proxy"})[
                0
            ].day_count
            == DayCount.ACT_360
        )


def test_curve_day_count_rejects_non_daycount_types() -> None:
    from finstack_quant.core.market_data import DiscountCurve

    with pytest.raises(TypeError, match="DayCount or str"):
        DiscountCurve(
            "D",
            "2025-01-01",
            [(0.0, 1.0), (1.0, 0.95)],
            interp="monotone_convex",
            extrapolation="extend",
            day_count=360,
        )


def test_schedule_builder_grid_selection_keeps_frequency_and_stub() -> None:
    # Record CORE-CONVENTIONS-008 #2: a grid selector never resets other choices.
    builder = Schedule.builder("2025-03-19", "2026-03-18").frequency("6M").stub_rule("short_back").unadjusted()
    spec = builder.grid("quarterly_imm").to_spec()
    assert (spec["frequency"], spec["stub"], spec["grid"]) == (
        {"count": 6, "unit": "months"},
        "short_back",
        "quarterly_imm",
    )
    assert [d.isoformat() for d in builder.build().dates] == ["2025-03-19", "2025-09-17", "2026-03-18"]


def test_schedule_builder_requires_every_choice() -> None:
    with pytest.raises(ValueError, match="frequency, stub, grid, payment convention"):
        Schedule.builder("2025-01-15", "2026-01-15").build()
    spec = Schedule.builder("2025-01-15", "2026-01-15").frequency("3M").stub_rule("none").grid("natural").unadjusted()
    payload = spec.to_spec()
    payload["business_day_convention"] = "following"
    with pytest.raises(ValueError, match="needs a calendar"):
        Schedule.from_spec(payload)


# CORE-007: MarketContext len/bool come from Rust MarketContext::len/is_empty.
def test_market_context_len_and_bool_count_fx_collateral_and_dividends() -> None:
    from finstack_quant.core.currency import Currency
    from finstack_quant.core.market_data import FxMatrix

    empty = MarketContext()
    assert (len(empty), bool(empty)) == (0, False)

    fx = FxMatrix(None)
    fx.set_quotes([(Currency("EUR"), Currency("USD"), 1.1)])
    fx_only = MarketContext().insert_fx(fx)
    assert (len(fx_only), bool(fx_only)) == (1, True)
    assert (fx_only or MarketContext()) is fx_only

    state = json.loads(MarketContext().to_json())
    state["dividends"] = [
        {"id": "AAPL-DIV", "underlying": "AAPL", "share_basis": "AAPL", "events": [], "currency": "USD"}
    ]
    dividends_only = MarketContext.from_json(json.dumps(state))
    assert (len(dividends_only), bool(dividends_only)) == (1, True)


# CORE-008: CreditIndexData issuer-level inputs and accessors.
def test_credit_index_data_issuer_curves_recoveries_and_weights() -> None:
    from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData, CreditIndexState

    index_curve = HazardCurve.flat("CDX-IG", "2025-01-01", 0.01, 0.4, "act_365f")
    issuer_a = HazardCurve.flat("A-HZD", "2025-01-01", 0.02, 0.3, "act_365f")
    base_corr = BaseCorrelationCurve("CDX-IG-BC", [(3.0, 0.25), (10.0, 0.55)])

    homogeneous = CreditIndexData(2, 0.4, index_curve, base_corr, [])
    assert not homogeneous.has_issuer_curves()
    assert homogeneous.issuer_ids() == []
    assert homogeneous.num_constituents == 2
    assert homogeneous.recovery_rate == 0.4
    with pytest.raises(ValueError, match="homogeneous"):
        homogeneous.get_issuer_curve("A")

    state = CreditIndexState(
        "CDX-IG",
        {
            "mode": "named",
            "members": [
                {"issuer_id": "A", "credit_curve_id": "A-HZD", "recovery_rate": 0.3, "weight": 0.9},
                {"issuer_id": "B", "credit_curve_id": "CDX-IG", "recovery_rate": 0.4, "weight": 0.1},
            ],
        },
        index_curve.id,
        base_corr.id,
        [],
    )
    ctx = MarketContext().insert(index_curve).insert(issuer_a).insert(base_corr)
    data = ctx.insert_credit_index_state(state).get_credit_index("CDX-IG")
    assert data.recovery_rate is None
    assert data.num_constituents == 2
    assert data.has_issuer_curves()
    assert data.issuer_ids() == ["A", "B"]
    assert data.get_issuer_curve("A").id == "A-HZD"
    for lookup in (data.get_issuer_curve, data.get_issuer_weight, data.get_issuer_recovery):
        with pytest.raises(KeyError, match="C"):
            lookup("C")
    assert (data.get_issuer_recovery("A"), data.get_issuer_recovery("B")) == (0.3, 0.4)
    assert (data.get_issuer_weight("A"), data.get_issuer_weight("B")) == (0.9, 0.1)

    stored = json.loads(ctx.to_json())["credit_indices"][0]
    assert stored["composition"] == state.composition
    stored["composition"]["members"][1]["issuer_id"] = "A"
    with pytest.raises(ValueError, match="duplicate issuer"):
        ctx.insert_credit_index_state(CreditIndexState.from_json(json.dumps(stored)))
    assert ctx.get_credit_index("CDX-IG").issuer_ids() == ["A", "B"]


def test_slice9_curve_contract_regressions() -> None:
    pre_base = date(2024, 12, 31)
    negative_rate = DiscountCurve(
        "CHF-OIS",
        "2025-01-01",
        [(0.0, 1.0), (1.0, 1.002)],
        interp="linear",
        extrapolation="extend",
        day_count="act_365f",
    )
    assert negative_rate.forward(0.0, 1.0) < 0.0
    with pytest.raises(ValueError, match="zero_rate_on_date requires mapped time t > 0"):
        negative_rate.zero_rate(pre_base, "continuous")

    with pytest.raises(ValueError, match="t > 0"):
        HazardCurve("HZ-ZERO", "2025-01-01", [(0.0, 0.02)], recovery_rate=0.4, day_count="act_365f")

    hz = HazardCurve("HZ-MULTI", "2025-01-01", [(1.0, 0.02), (3.0, 0.03)], recovery_rate=0.4, day_count="act_365f")
    with pytest.raises(ValueError, match="hazard_rate requires finite non-negative time"):
        hz.hazard_rate(float("nan"))

    conditioned = MarketContext().insert(hz).condition(date(2030, 1, 1))
    assert conditioned.get_hazard("HZ-MULTI").hazard_rate(0.5) == pytest.approx(0.03, rel=1e-12)


def test_dividend_snapshot_preserves_entitlement_payment_and_currency() -> None:
    state = json.loads(MarketContext().to_json())
    event = {
        "event_id": "Q1",
        "ex_date": "2025-04-01",
        "pay_date": "2025-07-01",
        "amount": {"amount": "10", "currency": "USD"},
    }
    state["dividends"] = [
        {"id": "EQ-DIV", "underlying": "EQ", "share_basis": "EQ", "currency": "USD", "events": [event]}
    ]
    restored = json.loads(MarketContext.from_json(json.dumps(state)).to_json())
    assert restored["dividends"] == state["dividends"]
    event["amount"]["currency"] = "JPY"
    with pytest.raises(ValueError, match="validation failed"):
        MarketContext.from_json(json.dumps(state))


def test_one_one_is_rejected_for_annualized_market_clocks() -> None:
    from finstack_quant.core.dates import VolatilityClock

    with pytest.raises(ValueError, match="annualized"):
        DiscountCurve.flat("USD", "2025-01-01", 0.05, "one_one")
    with pytest.raises(ValueError, match="annualized"):
        VolatilityClock.from_json('{"reference_date":"2025-01-01","day_count":"one_one"}')

    curve = DiscountCurve.flat("USD", "2025-01-01", 0.05, "act_365f")
    # Continuously compounded ACT/365F over 1, 365 and 3652 days.
    for target, expected in [
        (date(2025, 1, 2), 0.9998630230808251),
        (date(2026, 1, 1), 0.951229424500714),
        (date(2035, 1, 1), 0.6063645096904667),
    ]:
        assert curve.df(target) == pytest.approx(expected, abs=1e-14)


def test_core_stepwise_audit_2026_12_regressions() -> None:
    from finstack_quant.core.math.special_functions import (
        norm_cdf,
        standard_normal_inv_cdf,
        student_t_cdf,
        student_t_inv_cdf,
    )
    from finstack_quant.models.credit.lgd import BetaRecovery

    # Slices 1 & 2: smooth libm norm_cdf & double-precision owned standard_normal_inv_cdf.
    knot = 0.7071067811865475
    assert norm_cdf(math.nextafter(knot, -math.inf)) <= norm_cdf(knot) <= norm_cdf(math.nextafter(knot, math.inf))
    assert standard_normal_inv_cdf(1e-300) == pytest.approx(-37.0470962993612, rel=1e-14)
    assert standard_normal_inv_cdf(0.9999999999999999) == pytest.approx(8.209536151601387, rel=1e-14)

    # Slice 3: high-df Student-t & checked BetaRecovery.quantile (off statrs).
    assert student_t_inv_cdf(0.025, 3e7) == pytest.approx(-1.9599640636157651, abs=1e-12)
    assert student_t_cdf(1.96, 1e18) == pytest.approx(0.9750021048517795, abs=1e-12)
    recovery = BetaRecovery(0.4, 0.2)
    q = recovery.quantile(0.5)
    # Median of Beta(2, 3), offline Decimal root of the quartic CDF.
    assert q == pytest.approx(0.38572756813238955, abs=1e-12)

    # Slice 7: Schedule fixing dates adjust period start to contractual reset date before lag.
    gblo = (
        Schedule
        .builder(date(2025, 3, 15), date(2025, 9, 15))
        .frequency("3M")
        .stub_rule("none")
        .grid("natural")
        .adjust_with("modified_following", "gblo")
        .fixing_lag_business_days(0)
        .build()
    )
    assert gblo.fixing_dates == [date(2025, 3, 17), date(2025, 6, 16)]

    eom = (
        Schedule
        .builder(date(2025, 5, 31), date(2025, 11, 30))
        .frequency("6M")
        .stub_rule("none")
        .grid("end_of_month")
        .adjust_with("modified_following", "target2")
        .fixing_lag_business_days(2)
        .build()
    )
    assert eom.fixing_dates == [date(2025, 5, 28)]

    # Slice 8: Money scaling admits multi-digit f64 factors below ~4.19e-13.
    vnd_pv = Money(25_000_000_000_000, "VND") * 9.357622968840175e-14
    assert vnd_pv.amount == pytest.approx(2.33940574221004375, rel=1e-14)
