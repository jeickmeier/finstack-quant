"""Regression coverage for core input contracts at the Python boundary."""

from datetime import date
from decimal import Decimal

import numpy as np
import pytest

from finstack_quant.core.dates import DayCount, DayCountContext, Schedule, Tenor, VolatilityClock
from finstack_quant.core.market_data import MarketContext, ScalarTimeSeries, VolSurface
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.core.table import LabeledSeries
from finstack_quant.core.types import Rate
from finstack_quant.models.correlation import validate_correlation_matrix
from finstack_quant.models.volatility import get_surface_vol


def test_decimal_precision_cannot_bypass_exact_float_validation() -> None:
    value = Decimal("0.50000000000000000000000000001")
    with pytest.raises(ValueError, match="exactly representable"):
        MarketContext().insert_price("PX", value, "USD")
    with pytest.raises(ValueError, match="exactly representable"):
        Money.from_decimal(value, "USD")
    with pytest.raises(ValueError, match=r"(?i)infinity|finite"):
        MarketContext().insert_price("PX", Decimal("1e400"))
    with pytest.raises(ValueError, match=r"(?i)infinity|finite"):
        ScalarTimeSeries("PX", [(date(2025, 1, 1), Decimal("1e400"))], "step", "flat")


@pytest.mark.parametrize("flag", [True, False, np.bool_(True), np.bool_(False)])
def test_boolean_counts_are_rejected_before_integer_conversion(flag: bool | np.bool_) -> None:
    from finstack_quant.core.market_data import (
        BaseCorrelationCurve,
        CreditIndexData,
        HazardCurve,
        SabrParameterData,
        VolCube,
    )
    from finstack_quant.core.rating_scales import RatingLevel, ScorecardScale

    hazard = HazardCurve.flat("H", "2025-01-01", 0.01, 0.4, "act_365f")
    correlation = BaseCorrelationCurve("C", [(3.0, 0.25), (10.0, 0.55)])
    builder = Schedule.builder("2025-01-01", "2026-01-01")
    bands = ScorecardScale("custom", [RatingLevel("A", 90.0, 80.0), RatingLevel("B", 70.0, 0.0)])
    params = SabrParameterData(0.02, 0.5, 0.3, -0.2)
    cube = VolCube("S", [1.0, 2.0], [5.0], [params, params], [0.03, 0.032])
    for call in (
        lambda: DayCountContext(calendar_id="nyse", bus_basis=flag),
        lambda: Compounding.periodic(flag),
        lambda: Tenor(flag, "M"),
        lambda: Tenor.from_payments_per_year(flag),
        lambda: CreditIndexData(flag, 0.4, hazard, correlation, []),
        lambda: builder.payment_lag_days(flag),
        lambda: builder.fixing_lag_business_days(flag),
        lambda: Money(1, "USD").format_with(decimals=flag),
        lambda: bands[flag],
        lambda: cube.forward_at(flag, 0),
        lambda: cube.params_at(0, flag),
    ):
        with pytest.raises(TypeError, match="bool"):
            call()


def test_integer_inputs_keep_the_index_protocol_and_unit_basis() -> None:
    class One:
        def __index__(self) -> int:
            return 1

    for one in (1, np.int64(1), One()):
        context = DayCountContext(calendar_id="nyse", bus_basis=one)
        assert DayCount.BUS_252.year_fraction("2025-01-02", "2025-01-03", context) == 1.0
        assert Tenor(one, "M").months == 1
        assert Compounding.periodic(one) == Compounding.annual()
    default_context = DayCountContext(calendar_id="nyse", bus_basis=None)
    assert DayCount.BUS_252.year_fraction("2025-01-02", "2025-01-03", default_context) == 0.003968253968253968


@pytest.mark.parametrize("value", [1 + 0j, np.complex64(1 + 2j), np.complex128(0.05 + 0.07j), np.clongdouble(1j)])
def test_rates_prices_and_series_reject_complex_numbers(value: object) -> None:
    for call in (
        lambda: Rate(value),
        lambda: MarketContext().insert_price("P", value, "USD"),
        lambda: MarketContext().insert_price("P", value),
        lambda: LabeledSeries(["A"], [value]),
    ):
        with pytest.raises(TypeError):
            call()


@pytest.mark.parametrize("values", [{5: 7}, bytearray(b"1"), b"1", "1"])
def test_series_rejects_mapping_keys_and_bytes(values: object) -> None:
    with pytest.raises(TypeError):
        LabeledSeries(["A"], values)


def test_series_preserves_integer_overflow_until_dtype_selection() -> None:
    for value in (2**63 + 1, -(2**63) - 1, np.uint64(2**64 - 1)):
        for dtype in (None, "int64"):
            with pytest.raises(OverflowError):
                LabeledSeries(["A", "B"], [value, None], dtype=dtype)
        assert LabeledSeries(["A"], [value], dtype="float64")["A"] == float(value)
        assert LabeledSeries(["A", "B"], [value, 1.5])["A"] == float(value)
    assert LabeledSeries(["A"], [np.int64(2**53 + 1)])["A"] == 2**53 + 1


def test_series_does_not_silence_invalid_integer_protocol() -> None:
    class BadIndex:
        def __index__(self) -> int:
            raise ValueError("invalid integer")

        def __float__(self) -> float:
            return 1.0

    with pytest.raises(ValueError, match="invalid integer"):
        LabeledSeries(["A"], [BadIndex()])


@pytest.mark.parametrize(
    "values",
    [
        [[0.1], [0.2, 0.3, 0.4]],
        [[0.1, 0.2, 0.3, 0.4]],
        np.array([[0.1, 0.2, 0.3, 0.4]]),
    ],
)
def test_surface_rejects_wrong_row_shape_even_when_element_count_matches(values: object) -> None:
    with pytest.raises(ValueError, match="vol_rows"):
        VolSurface(
            "VOL",
            [1.0, 2.0],
            [90.0, 100.0],
            values,  # type: ignore[arg-type]
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )


@pytest.mark.parametrize(
    "values",
    [
        [[0.1, 0.2], [0.3, 0.4]],
        np.array([[0.1, 0.2], [0.3, 0.4]]),
        [0.1, 0.2, 0.3, 0.4],
    ],
)
def test_surface_preserves_valid_shape_and_quote_conventions(values: object) -> None:
    surface = VolSurface(
        "VOL",
        [1.0, 2.0],
        [1.0, 2.0],
        values,
        secondary_axis="tenor",
        interpolation_mode="total_variance",
        quote_type="normal",
    )
    assert get_surface_vol(surface, 1.0, 2.0) == 0.2
    assert surface.secondary_axis == "tenor"
    assert surface.interpolation_mode == "total_variance"
    assert surface.quote_type == "normal"


def test_surface_input_layout_preserves_clock_displacements_and_axes() -> None:
    clock = VolatilityClock(date(2025, 1, 15), DayCount.ACT_365F)
    grid = np.array([[0.21, 0.2, 0.22], [0.24, 0.23, 0.25]])

    def surface(values: object) -> VolSurface:
        return VolSurface(
            "VOL",
            [1.0, 2.0],
            [0.01, 0.02, 0.03],
            values,
            secondary_axis="strike",
            quote_type="shifted_black_lognormal",
            interpolation_mode="total_variance",
            displacements=[0.01, 0.02],
            expiry_clock=clock,
        )

    expected = surface(grid.ravel())
    assert expected.displacements == [0.01, 0.02]
    assert expected.expiry_clock.reference_date == clock.reference_date
    for values in (grid.tolist(), np.asfortranarray(grid), grid.ravel().tolist()):
        assert surface(values).to_json() == expected.to_json()
    for values in (grid.T, grid.T.tolist()):
        with pytest.raises(ValueError, match="vol_rows"):
            surface(values)


def test_correlation_validator_rejects_zero_pivot_indefinite_residual() -> None:
    with pytest.raises(ValueError, match="positive"):
        validate_correlation_matrix([1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0], 3, 1e-10)
