"""Regression checks for core Python input conversion and value protocols."""

from __future__ import annotations

import numpy as np
import numpy.typing as npt
import pytest

from finstack_quant.core.math import linalg, stats
from finstack_quant.core.types import CreditRating


def matrix_layout(values: list[list[float]], layout: str) -> npt.NDArray[np.float64]:
    """Keep logical values identical while changing physical strides."""
    array = np.asarray(values, dtype=np.float64)
    if layout == "fortran":
        return np.asfortranarray(array)
    if layout == "transpose":
        return array.T.copy().T
    if layout == "strided":
        storage = np.zeros((array.shape[0] * 2, array.shape[1] * 2))
        storage[::2, ::2] = array
        return storage[::2, ::2]
    if layout == "reversed":
        return array[::-1, ::-1].copy()[::-1, ::-1]
    return array


@pytest.mark.parametrize("layout", ["c", "fortran", "transpose", "strided", "reversed"])
def test_triangular_operations_preserve_logical_matrix_order(layout: str) -> None:
    lower = matrix_layout([[1.0, 0.0], [2.0, 3.0]], layout)
    assert linalg.apply_lower_triangular(lower, [4.0, 5.0]) == pytest.approx([4.0, 23.0])
    assert linalg.cholesky_solve(lower, [1.0, 1.0]) == pytest.approx([11.0 / 9.0, -1.0 / 9.0])


@pytest.mark.parametrize("layout", ["c", "fortran", "transpose", "strided", "reversed"])
def test_shrinkage_preserves_observation_rows_and_variable_columns(layout: str) -> None:
    values = [[1.0, 10.0], [2.0, 20.0], [4.0, 30.0], [8.0, 40.0]]
    covariance, shrinkage = linalg.ledoit_wolf_shrinkage(matrix_layout(values, layout))
    expected_covariance, expected_shrinkage = linalg.ledoit_wolf_shrinkage(values)
    np.testing.assert_allclose(covariance, expected_covariance, rtol=0.0, atol=0.0)
    assert shrinkage == expected_shrinkage


def test_rating_equality_and_hashing_use_typed_values() -> None:
    rating = CreditRating.from_name("AAA")
    alias = CreditRating.from_name("Aaa")
    assert rating == alias
    assert hash(rating) == hash(alias)
    assert {rating, alias} == {CreditRating.AAA}
    assert {rating: "highest quality"}[alias] == "highest quality"
    assert rating != "AAA"
    label = "AAA"
    assert label != rating
    assert rating != "Aaa"
    assert len({rating, "AAA", "Aaa"}) == 3
    assert "AAA" not in {rating: "highest quality"}
    with pytest.raises(TypeError):
        _ = rating < "AAA"


@pytest.mark.parametrize(
    "function",
    [
        "mean",
        "variance",
        "population_variance",
        "mean_var",
        "std_dev",
        "median",
        "finite_min",
        "finite_max",
        "finite_count",
        "log_returns",
        "realized_variance",
    ],
)
@pytest.mark.parametrize("layout", ["contiguous", "strided", "reversed"])
def test_statistic_array_inputs_match_list_semantics(function: str, layout: str) -> None:
    source = np.array([1.0, 2.0, 4.0, 8.0], dtype=np.float64)
    if layout == "strided":
        storage = np.zeros(source.size * 2)
        storage[::2] = source
        source = storage[::2]
    elif layout == "reversed":
        source = source[::-1]
    statistic = getattr(stats, function)
    before = source.copy()
    assert statistic(source) == pytest.approx(statistic(source.tolist()), nan_ok=True)
    np.testing.assert_array_equal(source, before)


@pytest.mark.parametrize("function", ["quantile"])
def test_quantile_array_inputs_preserve_caller_storage(function: str) -> None:
    source = np.array([8.0, 4.0, 2.0, 1.0], dtype=np.float64)[::-1]
    before = source.copy()
    statistic = getattr(stats, function)
    assert statistic(source, 0.3) == pytest.approx(statistic(source.tolist(), 0.3))
    np.testing.assert_array_equal(source, before)


@pytest.mark.parametrize("function", ["covariance", "correlation"])
def test_pairwise_statistic_array_inputs_preserve_strides(function: str) -> None:
    x = np.array([1.0, 9.0, 2.0, 9.0, 4.0, 9.0])[::2]
    y = np.array([8.0, 4.0, 2.0])[::-1]
    statistic = getattr(stats, function)
    assert statistic(x, y) == pytest.approx(statistic(x.tolist(), y.tolist()))


def test_ohlc_array_inputs_match_list_semantics() -> None:
    opening = np.array([100.0, 101.0, 103.0, 102.0])[::-1]
    high, low, close = opening + 2.0, opening - 2.0, opening + 1.0
    actual = stats.realized_variance_ohlc(opening, high, low, close, previous_close=100.0)
    expected = stats.realized_variance_ohlc(
        opening.tolist(), high.tolist(), low.tolist(), close.tolist(), previous_close=100.0
    )
    assert actual == pytest.approx(expected)


@pytest.mark.parametrize("data", [np.ones((2, 2)), np.array(1.0), [[1.0]], ["invalid"]])
def test_statistic_rejects_non_vector_or_non_numeric_inputs(data: object) -> None:
    with pytest.raises(TypeError):
        stats.mean(data)


def test_statistics_keep_empty_and_non_finite_policies_in_rust() -> None:
    empty = np.array([], dtype=np.float64)
    assert stats.mean(empty) is None
    assert stats.variance(empty) is None
    assert stats.std_dev(np.array([1.0], dtype=np.float64)) is None
    assert stats.median(empty) is None
    assert stats.finite_count(np.array([1.0, np.nan, np.inf])) == 1
    assert stats.finite_min(np.array([np.nan])) is None
    assert stats.finite_max(np.array([np.inf])) is None
    with pytest.raises(ValueError, match="finite"):
        stats.mean(np.array([1.0, np.nan]))
    with pytest.raises(ValueError, match="finite"):
        stats.realized_variance(np.array([1.0, np.nan]))


def test_expected_shortfall_weights_the_boundary_and_preserves_input() -> None:
    data = np.array([1.0, -4.0, -1.0, 2.0])
    assert stats.expected_shortfall(data, 0.625) == pytest.approx(-3.0)
    np.testing.assert_array_equal(data, [1.0, -4.0, -1.0, 2.0])
    for sample, confidence, message in [
        ([], 0.625, "nonempty"),
        ([1.0, float("nan")], 0.625, "finite"),
        ([1.0], 1.0, "confidence"),
    ]:
        with pytest.raises(ValueError, match=message):
            stats.expected_shortfall(sample, confidence)


@pytest.mark.parametrize("curve_name", ["DiscountCurve", "ForwardCurve"])
@pytest.mark.parametrize("value", [True, False, np.bool_(True), np.bool_(False), "0.05", 1 + 0j])
def test_flat_curves_reject_non_real_rates(curve_name: str, value: object) -> None:
    from finstack_quant.core import market_data

    constructor = getattr(market_data, curve_name)
    with pytest.raises(TypeError, match="continuous_rate"):
        constructor.flat("D", "2025-01-01", value, "act_365f")


@pytest.mark.parametrize("curve_name", ["DiscountCurve", "ForwardCurve"])
@pytest.mark.parametrize("rate", [-0.01, 0, np.float64(0.04), 2.0])
def test_flat_curves_preserve_real_rate_domain(curve_name: str, rate: float) -> None:
    import math

    from finstack_quant.core import market_data

    curve = getattr(market_data, curve_name).flat("D", "2025-01-01", rate, "act_365f")
    assert curve.df(1.0) == pytest.approx(math.exp(-rate), rel=1e-14)


def test_symmetric_eigen_reports_output_overflow_as_runtime_error() -> None:
    with pytest.raises(RuntimeError, match="non-finite eigenvalue"):
        linalg.symmetric_eigen([[1e308, 9e307], [9e307, 1e308]])


@pytest.mark.parametrize("scale", [1e-300, 1.0, 1e307])
def test_symmetric_eigen_preserves_finite_eigenpairs_at_extreme_scales(scale: float) -> None:
    values, vectors = linalg.symmetric_eigen([[scale, 0.9 * scale], [0.9 * scale, scale]])
    assert sorted(value / scale for value in values) == pytest.approx([0.1, 1.9], abs=1e-14)
    assert np.isfinite(vectors).all()


@pytest.mark.parametrize(
    "amount",
    [np.int64(2**53 + 1), np.int64(-(2**53 + 1)), np.int64(-(2**63)), np.uint64(2**64 - 1)],
)
def test_numpy_integer_market_prices_keep_exact_decimal_amounts(amount: object) -> None:
    from decimal import Decimal

    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.core.money import Money

    market = MarketContext().insert_price("P", amount, "USD")
    price = market.get_price("P")
    assert price.amount_decimal == Decimal(int(amount))
    assert Money.from_json(price.to_json()).amount_decimal == price.amount_decimal
    restored = MarketContext.from_json(market.to_json())
    assert restored.get_price("P").amount_decimal == price.amount_decimal


def test_market_price_integer_protocol_does_not_use_float_or_silence_errors() -> None:
    from decimal import Decimal

    from finstack_quant.core.market_data import MarketContext

    class IndexedAmount:
        def __index__(self) -> int:
            return 2**53 + 1

        def __float__(self) -> float:
            raise AssertionError("integer prices must not use float")

    class InvalidIndex(IndexedAmount):
        def __index__(self) -> int:
            raise ValueError("invalid integer amount")

    market = MarketContext().insert_price("P", IndexedAmount(), "USD")
    assert market.get_price("P").amount_decimal == Decimal(2**53 + 1)
    with pytest.raises(ValueError, match="invalid integer amount"):
        market.insert_price("P", InvalidIndex(), "USD")
    assert market.get_price("P").amount_decimal == Decimal(2**53 + 1)


def test_numpy_integer_money_operands_remain_exact() -> None:
    from decimal import Decimal

    from finstack_quant.core.money import Money

    amount = np.uint64(2**64 - 1)
    unit = Money(1, "USD")
    assert (unit * amount).amount_decimal == Decimal(int(amount))
    assert unit.convert_at_rate("EUR", amount).amount_decimal == Decimal(int(amount))
    assert (Money.from_decimal(Decimal(int(amount)), "USD") / amount).amount_decimal == Decimal(1)
