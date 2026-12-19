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
    MarketContext,
    VolCube,
    VolSurface,
)
from finstack_quant.core.math import stats
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import FxForward


def _unknown_currency(code: str) -> str:
    return f'Validation error: Invalid currency code "{code}": not a supported ISO-4217 alphabetic code'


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
    with _raises_exactly("Validation error: Invalid Bus/252 basis: expected positive, got 0"):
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


def test_fx_matrix_set_quotes_uses_the_rust_currency_parser() -> None:
    matrix = FxMatrix(None)
    matrix.set_quotes([("EUR", "USD", 1.1), ("GBP", "USD", 1.25)])
    assert matrix.rate("GBP", "USD", dt.date(2025, 1, 2), "cashflow_date").rate == 1.25
    assert matrix.rate("EUR", "USD", dt.date(2025, 1, 2), "cashflow_date").rate == 1.1
    with _raises_exactly(_unknown_currency("XYZ")):
        matrix.set_quotes([("EUR", "XYZ", 1.0)])


def test_realized_variance_defaults_are_rust_owned() -> None:
    prices = [100.0, 101.0, 100.5, 102.0]
    # NumPy log returns and Yang-Zhang sample variances annualized at 252.
    assert stats.realized_variance(prices) == pytest.approx(0.02882251083288568, abs=1e-13)
    assert stats.realized_variance(prices, 252.0) == pytest.approx(0.02882251083288568, abs=1e-13)
    o = [100.0, 101.5, 100.8, 102.0]
    h = [102.0, 103.0, 102.5, 103.5]
    lo = [99.0, 100.2, 99.9, 101.0]
    c = [101.0, 102.0, 101.5, 103.0]
    assert stats.realized_variance_ohlc(o, h, lo, c, previous_close=100.0) == pytest.approx(
        0.09074915110536935, abs=1e-13
    )
    assert stats.realized_variance_ohlc(o, h, lo, c, "yang_zhang", 252.0, 100.0) == pytest.approx(
        0.09074915110536935, abs=1e-13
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


def test_vol_surface_flat_is_a_marked_level_and_a_one_node_grid_is_not() -> None:
    import json
    import pickle

    from finstack_quant.models.volatility import get_surface_vol, get_surface_vol_clamped

    flat = VolSurface.flat("EQ-VOL", 0.2, secondary_axis="strike", quote_type="black_lognormal")
    assert flat.is_flat
    assert flat.grid_shape == (1, 1)
    assert (flat.expiries, flat.secondary_values, flat.vols) == ([1.0], [1.0], [[0.2]])
    assert flat.interpolation_mode == "vol"
    # The level answers the checked lookup far from the stored node.
    assert get_surface_vol(flat, 0.75, 4200.0) == 0.2
    assert get_surface_vol(flat, 30.0, 0.0025) == 0.2
    assert get_surface_vol_clamped(flat, 0.75, 4200.0) == 0.2
    with pytest.raises(ValueError, match=re.escape("volatility expiry must be positive, got 0")):
        get_surface_vol(flat, 0.0, 100.0)

    # The mark is stored, and survives JSON, pickle and a market round trip.
    payload = json.loads(flat.to_json())
    assert payload["flat"] is True
    assert VolSurface.from_json(flat.to_json()) == flat
    assert pickle.loads(pickle.dumps(flat)).is_flat  # noqa: S301
    market = MarketContext.from_json(MarketContext().insert(flat).to_json())
    assert market.get_surface("EQ-VOL").is_flat
    assert get_surface_vol(market.get_surface("EQ-VOL"), 0.75, 4200.0) == 0.2

    # The same node without the mark is an observed one-quote grid.
    observed = VolSurface(
        "EQ-VOL",
        [1.0],
        [1.0],
        [0.2],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    assert not observed.is_flat
    assert "flat" not in json.loads(observed.to_json())
    assert observed != flat
    assert get_surface_vol(observed, 1.0, 1.0) == 0.2
    with pytest.raises(ValueError, match=re.escape("volatility coordinate 0.75 is out of bounds [1, 1]")):
        get_surface_vol(observed, 0.75, 1.0)

    # One stored form: a marked document must be exactly what `flat` writes.
    with pytest.raises(ValueError, match="must store exactly one node at expiry 1 and secondary coordinate 1"):
        VolSurface.from_json(json.dumps({**payload, "expiries": [2.0]}))
    with pytest.raises(ValueError, match="a flat volatility surface cannot carry a displacement"):
        VolSurface.flat("EQ-VOL", 0.2, secondary_axis="strike", quote_type="shifted_black_lognormal")
    with pytest.raises(ValueError, match="Values must be non-negative"):
        VolSurface.flat("EQ-VOL", -0.01, secondary_axis="strike", quote_type="black_lognormal")
    with pytest.raises(TypeError):
        VolSurface.flat("EQ-VOL", 0.2)  # type: ignore[call-arg]
    normal = VolSurface.flat("IR-VOL", 0.008, secondary_axis="tenor", quote_type="normal")
    assert (normal.secondary_axis, normal.quote_type) == ("tenor", "normal")
