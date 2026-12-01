"""Core primitives, dates and market data: behaviour owned by Rust.

Every value and message asserted here comes from the Rust crates, so the WASM
facade test ``finstack-quant-wasm/tests/facade/core_rust_owned.test.mjs``
asserts the same strings for the JavaScript twins.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime as dt
from decimal import Decimal
import re
from typing import Any

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, DayCountContext, Tenor
from finstack_quant.core.market_data import (
    DiscountCurve,
    FxDeltaVolSurface,
    FxMatrix,
    HazardCurve,
    VolCube,
)
from finstack_quant.core.math import stats
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import FxForward


def _unknown_currency(code: str) -> str:
    return f'Invalid currency code "{code}": not a supported ISO-4217 alphabetic code'


def _raises_exactly(message: str) -> Any:
    """``pytest.raises(ValueError)`` pinning the whole Rust-owned message."""
    return pytest.raises(ValueError, match=f"^{re.escape(message)}$")


@pytest.mark.parametrize(
    ("build", "code"),
    [
        (lambda: Currency(" USD "), " USD "),
        (lambda: Currency("XXX"), "XXX"),
        (lambda: Money.from_decimal(Decimal("1"), " usd "), " usd "),
        (lambda: Money(1.0, " usd "), " usd "),
    ],
)
def test_one_rust_currency_parser_names_the_code_and_does_not_trim(build: Callable[[], object], code: str) -> None:
    with _raises_exactly(_unknown_currency(code)):
        build()


@pytest.mark.parametrize(
    ("money", "expected"),
    [
        (Money(0, "USD"), '{"amount":"0","currency":"USD"}'),
        (Money.from_decimal(Decimal("0.00"), "USD"), '{"amount":"0","currency":"USD"}'),
        (Money.from_decimal(Decimal("1.2500"), "USD"), '{"amount":"-1.25","currency":"USD"}'),
    ],
)
def test_negation_is_the_exact_rust_checked_neg(money: Money, expected: str) -> None:
    negated = -money
    assert negated.to_json() == expected
    assert (-negated).to_json() == money.to_json()


def test_negated_zero_display_matches_wasm() -> None:
    # Record 012 #1/#10: negated zero is the canonical unsigned zero.
    assert str(-Money(0, "USD")) == "USD 0.00"


def test_zero_scalar_division_is_the_rust_validation_error() -> None:
    with _raises_exactly("Validation error: division by zero"):
        _ = Money(10, "USD") / 0


def test_format_with_rounding_parses_serde_names_with_rust_default() -> None:
    m = Money.from_decimal(Decimal("2.345"), "USD")
    assert m.format_with(2) == m.format_with(2, True, None, "bankers")
    with _raises_exactly(
        'Validation error: invalid value "BANKERS": unknown variant `BANKERS`, expected one of '
        "`bankers`, `midpoint_away_from_zero`, `toward_zero`, `floor`, `ceil`"
    ):
        m.format_with(2, True, None, "BANKERS")


def test_year_fractions_with_and_without_context_match_wasm() -> None:
    start, end = dt.date(2024, 3, 1), dt.date(2024, 9, 1)
    # Act/365L is defined per coupon period: the enclosing period's end year
    # selects the denominator (2025 -> 365, 2024 -> 366); frequency is unused.
    annual = DayCountContext(frequency="1Y", coupon_period=(start, dt.date(2025, 3, 1)))
    semi_annual = DayCountContext(frequency="6M", coupon_period=(start, end))
    assert DayCount.ACT_365L.year_fraction(start, end, annual) == 0.5041095890410959
    assert DayCount.ACT_365L.year_fraction(start, end, semi_annual) == 0.5027322404371585
    assert DayCount.ACT_365L.signed_year_fraction(end, start, semi_annual) == -0.5027322404371585
    assert DayCount.ACT_365L.signed_year_fraction(end, start, annual) == -0.5041095890410959
    with _raises_exactly("Validation error: ACT/365L requires the enclosing coupon_period in DayCountContext"):
        DayCount.ACT_365L.year_fraction(start, end)
    with _raises_exactly("Validation error: ACT/365L requires the enclosing coupon_period in DayCountContext"):
        DayCount.ACT_365L.signed_year_fraction(end, start)
    nyse = DayCountContext(calendar_id="nyse")
    assert DayCount.BUS_252.year_fraction(start, end, nyse) == 0.503968253968254
    assert DayCount.BUS_252.signed_year_fraction(end, start, nyse) == -0.503968253968254


def test_day_count_context_rejects_a_zero_bus_basis_in_rust() -> None:
    with _raises_exactly("Invalid Bus/252 basis: expected positive, got 0"):
        DayCountContext(bus_basis=0)
    assert DayCountContext(bus_basis=252).bus_basis == 252


def test_day_count_context_coupon_period_is_validated_in_rust() -> None:
    with _raises_exactly(
        "Validation error: coupon period start must be before end, got start=1970-01-11 end=1970-01-06"
    ):
        DayCountContext(coupon_period=(dt.date(1970, 1, 11), dt.date(1970, 1, 6)))


@pytest.mark.parametrize(("rr_10d", "bf_10d"), [([0.02], None), (None, [0.01])])
def test_fx_delta_vol_wing_pairing_is_the_rust_constructor_check(
    rr_10d: list[float] | None, bf_10d: list[float] | None
) -> None:
    with _raises_exactly("Validation error: rr_10d and bf_10d must both be provided or both omitted"):
        FxDeltaVolSurface(
            "X",
            "EUR/USD",
            [1.0],
            [0.1],
            [0.01],
            [0.005],
            delta_convention="forward_unadjusted",
            atm_convention="delta_neutral_straddle",
            butterfly_convention="smile",
            rr_10d=rr_10d,
            bf_10d=bf_10d,
        )


def test_vol_cube_node_dicts_use_the_rust_serde_shape() -> None:
    node = {"alpha": 0.02, "beta": 0.5, "rho": -0.2, "nu": 0.3}
    cube = VolCube("C", [1.0], [2.0], [{**node, "shift": None}], [0.03])
    assert cube.interpolation_mode == "vol"
    assert VolCube("C", [1.0], [2.0], [node], [0.03], "total_variance").interpolation_mode == "total_variance"
    with pytest.raises(ValueError, match=r"params_row_major\[0\]: unknown field `shfit`"):
        VolCube("C", [1.0], [2.0], [{**node, "shfit": 0.01}], [0.03])
    with pytest.raises(ValueError, match=r"params_row_major\[0\]: missing field `nu`"):
        VolCube("C", [1.0], [2.0], [{"alpha": 0.02, "beta": 0.5, "rho": -0.2}], [0.03])
    with pytest.raises(ValueError, match=r"params_row_major\[0\]: invalid type: boolean"):
        VolCube("C", [1.0], [2.0], [{**node, "beta": True}], [0.03])


def test_vol_cube_arrow_shift_distinguishes_unshifted_and_zero_shift() -> None:
    node = {"alpha": 0.02, "beta": 0.5, "rho": -0.2, "nu": 0.3}
    cube = VolCube("C", [1.0], [2.0, 3.0], [node, {**node, "shift": 0.0}], [0.03, 0.03])
    table = cube.to_arrow()
    assert ("shift", "Float64", True) in table.schema()
    assert table.to_pyarrow()["shift"].to_pylist() == [None, 0.0]


def test_hazard_curve_recovery_errors_come_from_the_rust_builder() -> None:
    with _raises_exactly("Validation error: Invalid recovery_rate: must be finite and in [0, 1], got 1.5"):
        HazardCurve("HZ", "2025-01-01", [(1.0, 0.01), (5.0, 0.02)], recovery_rate=1.5, day_count="act_365f")
    # Knots are validated against non-negative intensity when recovery_rate is valid.
    with _raises_exactly("Values must be non-negative"):
        HazardCurve("HZ", "2025-01-01", [(1.0, -0.02)], recovery_rate=0.4, day_count="act_365f")


def test_discount_curve_requires_explicit_conventions_and_rejects_obsolete_flags() -> None:
    knots = [(0.0, 1.0), (1.0, 0.98), (5.0, 0.88)]
    curve = DiscountCurve(
        "USD-OIS",
        "2025-01-01",
        knots,
        interp="monotone_convex",
        extrapolation="extend",
        day_count="act_365f",
    )
    assert curve.df(2.5) > 0.0
    with pytest.raises(TypeError, match="missing required keyword-only argument 'interp'"):
        DiscountCurve("USD-OIS", "2025-01-01", knots, extrapolation="extend", day_count="act_365f")  # type: ignore[call-arg]
    with pytest.raises(TypeError, match="forward_floor"):
        DiscountCurve(
            "USD-OIS",
            "2025-01-01",
            knots,
            interp="monotone_convex",
            extrapolation="extend",
            day_count="act_365f",
            forward_floor=-0.01,  # type: ignore[call-arg]
        )


def test_fx_matrix_from_dict_uses_the_rust_currency_pair_parser() -> None:
    matrix = FxMatrix.from_dict({"EURUSD": 1.1, "GBP/USD": 1.25}, None)
    assert matrix.rate("GBP", "USD", dt.date(2025, 1, 2), "cashflow_date").rate == 1.25
    assert matrix.rate("EUR", "USD", dt.date(2025, 1, 2), "cashflow_date").rate == 1.1
    # Six bytes but not six characters: a ValueError, never a PanicException.
    for key in ["é€x", "EURUS"]:
        with _raises_exactly(f'Validation error: invalid FX pair "{key}": expected "EURUSD" or "EUR/USD"'):
            FxMatrix.from_dict({key: 1.0}, None)
    with _raises_exactly(_unknown_currency("XYZ")):
        FxMatrix.from_dict({"EUR/XYZ": 1.0}, None)


def test_realized_variance_defaults_are_rust_owned() -> None:
    prices = [100.0, 101.0, 100.5, 102.0]
    assert stats.realized_variance(prices) == stats.realized_variance(prices, 252.0)
    o = [100.0, 101.5, 100.8, 102.0]
    h = [102.0, 103.0, 102.5, 103.5]
    lo = [99.0, 100.2, 99.9, 101.0]
    c = [101.0, 102.0, 101.5, 103.0]
    assert stats.realized_variance_ohlc(o, h, lo, c, previous_close=100.0) == stats.realized_variance_ohlc(
        o, h, lo, c, "yang_zhang", 252.0, 100.0
    )


def test_fx_forward_trade_date_convention_defaults_in_rust() -> None:
    params = {
        "id": "F",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "trade_date": dt.date(2024, 1, 15),
        "tenor": Tenor.parse("3M"),
        "notional": Money(1_000_000.0, "EUR"),
        "domestic_discount_curve_id": "USD-OIS",
        "foreign_discount_curve_id": "EUR-OIS",
        "base_calendar_id": "weekends_only",
        "quote_calendar_id": "weekends_only",
        "settlement_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    }
    explicit = FxForward.from_trade_date(params)
    assert explicit.maturity == dt.date(2024, 4, 17)
    with pytest.raises(ValueError, match="FxForwardTradeDateParams"):
        FxForward.from_trade_date({**params, "business_day_convention": "bogus"})


def test_currency_has_one_alphabetic_string_surface() -> None:
    from finstack_quant.core.currency import Currency

    currency = Currency("usd")
    assert str(currency) == "USD"
    assert currency.numeric == 840
    assert not hasattr(currency, "code")
