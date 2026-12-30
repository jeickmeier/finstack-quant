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
    assert linalg.cholesky_solve(lower, [1.0, 1.0]) == pytest.approx([1.2222222222222223, -0.1111111111111111])


@pytest.mark.parametrize("layout", ["c", "fortran", "transpose", "strided", "reversed"])
def test_shrinkage_preserves_observation_rows_and_variable_columns(layout: str) -> None:
    values = [[1.0, 10.0], [2.0, 20.0], [4.0, 30.0], [8.0, 40.0]]
    covariance, shrinkage = linalg.ledoit_wolf_shrinkage(matrix_layout(values, layout))
    # Exact rational evaluation of the population-normalized Frobenius
    # estimator, intensity 1448358 / 4399625. Allow binary64 reduction error.
    np.testing.assert_allclose(
        covariance,
        [[26.57945691394153, 19.285490524760633], [19.285490524760633, 105.60804308605847]],
        rtol=0.0,
        atol=1e-13,
    )
    assert shrinkage == pytest.approx(0.3292003295735432, rel=0.0, abs=1e-15)


def test_shrinkage_distinguishes_range_failure_from_invalid_panel() -> None:
    with pytest.raises(RuntimeError):
        linalg.ledoit_wolf_shrinkage([[1e308], [-1e308]])
    with pytest.raises(ValueError, match="finite"):
        linalg.ledoit_wolf_shrinkage([[1.0], [np.nan]])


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
    if function == "realized_variance":
        # Each return is +ln(2) or -ln(2), so unit annualization gives ln(2)^2.
        for prices in (source, source.tolist()):
            assert statistic(prices, 1.0) == pytest.approx(0.4804530139182014, abs=1e-15)
    else:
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
    high = np.array([104.0, 105.0, 103.0, 102.0])
    low = np.array([100.0, 101.0, 99.0, 98.0])
    close = np.array([103.0, 104.0, 102.0, 101.0])
    actual = stats.realized_variance_ohlc({
        "open": opening,
        "high": high,
        "low": low,
        "close": close,
        "method": "yang_zhang",
        "annualization_factor": 252.0,
        "previous_close": 100.0,
    })
    from_lists = stats.realized_variance_ohlc({
        "open": opening.tolist(),
        "high": high.tolist(),
        "low": low.tolist(),
        "close": close.tolist(),
        "method": "yang_zhang",
        "annualization_factor": 252.0,
        "previous_close": 100.0,
    })
    # NumPy sample variances and Rogers-Satchell range, Yang-Zhang annualization.
    assert actual == pytest.approx(0.29438974497605097, abs=1e-13)
    assert from_lists == pytest.approx(0.29438974497605097, abs=1e-13)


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
        stats.realized_variance(np.array([1.0, np.nan]), 252.0)


def test_mean_preserves_small_terms_after_large_values_cancel() -> None:
    for residual, expected in [
        (1e-20, 3.3333333333333333e-21),
        (-1e-12, -3.3333333333333334e-13),
        (4.0, 1.3333333333333333),
    ]:
        sample = np.array([1e308, -1e308, residual])
        for shift in range(3):
            values = np.roll(sample, shift)
            assert stats.mean(values) == expected
            assert stats.mean(values[::-1].tolist()) == expected
    assert stats.mean([1e308, 1e308]) == 1e308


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
@pytest.mark.parametrize(
    ("rate", "expected_df"),
    [(-0.01, 1.010050167084168), (0, 1.0), (np.float64(0.04), 0.9607894391523232), (2.0, 0.1353352832366127)],
)
def test_flat_curves_preserve_real_rate_domain(curve_name: str, rate: float, expected_df: float) -> None:

    from finstack_quant.core import market_data

    curve = getattr(market_data, curve_name).flat("D", "2025-01-01", rate, "act_365f")
    assert curve.df(1.0) == pytest.approx(expected_df, rel=1e-14)


def test_symmetric_eigen_reports_output_overflow_as_runtime_error() -> None:
    with pytest.raises(RuntimeError, match="non-finite eigenvalue"):
        linalg.symmetric_eigen([[1e308, 9e307], [9e307, 1e308]], 1e-15, 1000)


# Equal-diagonal 2x2 matrices with symmetric and antisymmetric modes.
# Each absolute tolerance allows 1e-14 of that matrix's diagonal entry.
@pytest.mark.parametrize(
    ("scale", "off", "expected", "tolerance"),
    [
        (1e-300, 9e-301, [1e-301, 1.9e-300], 1e-314),
        (1.0, 0.9, [0.1, 1.9], 1e-14),
        (1e307, 9e306, [1e306, 1.9e307], 1e293),
    ],
)
def test_symmetric_eigen_preserves_finite_eigenpairs_at_extreme_scales(
    scale: float, off: float, expected: list[float], tolerance: float
) -> None:
    values, vectors = linalg.symmetric_eigen([[scale, off], [off, scale]], 1e-15, 1000)
    assert sorted(values) == pytest.approx(expected, abs=tolerance)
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


def test_cancellation_and_extreme_price_levels() -> None:
    """Paired rows are exchangeable and log-linear midpoints are geometric means."""
    from itertools import permutations

    from finstack_quant.core.market_data import PriceCurve

    for rows in permutations([(2.0**54, 0.0), (0.0, 1.0), (1.0, -1.0)]):
        assert stats.covariance([x for x, _ in rows], [y for _, y in rows]) == -0.5
    a, b = 1.5 * 2.0**537, 2.0**-537
    for left, right in [(a, b), (b, a)]:
        curve = PriceCurve(
            "P",
            "2025-01-02",
            [(0.0, left), (1.0, right)],
            kind="price",
            day_count="act_365f",
            interp="log_linear",
            extrapolation="flat",
        )
        assert curve.price(0.5) == pytest.approx(1.5**0.5, rel=1e-13)


@pytest.mark.parametrize("flag", [True, False, np.bool_(True), np.bool_(False)])
def test_real_inputs_reject_boolean_scalars(flag: bool | np.bool_) -> None:
    """Real-valued inputs must not be coerced to 1.0 or 0.0."""
    from finstack_quant.core.cashflow import CashFlowAccrual
    from finstack_quant.core.dates import DayCount, DayCountContext
    from finstack_quant.core.market_data import ForwardCurve, HazardCurve
    from finstack_quant.core.math import special_functions
    from finstack_quant.core.rating_scales import RatingLevel

    base = "2025-01-02"
    hazard = HazardCurve.flat("H", base, 0.02, 0.4, "act_365f")
    for call in [
        lambda: HazardCurve.flat("H", base, 0.02, flag, "act_365f"),
        lambda: HazardCurve.flat("H", base, flag, 0.4, "act_365f"),
        lambda: HazardCurve.from_dates("H", base, [("2026-01-02", 0.02)], day_count="act_365f", recovery_rate=flag),
        lambda: HazardCurve.from_dates("H", base, [("2026-01-02", flag)], day_count="act_365f", recovery_rate=0.4),
        lambda: HazardCurve.from_survival_probs("H", base, [(1.0, 0.98)], flag, "act_365f"),
        lambda: HazardCurve.from_survival_probs("H", base, [(1.0, flag)], 0.4, "act_365f"),
        lambda: hazard.with_recovery_rate(flag),
        lambda: ForwardCurve.from_zero_rates(
            "F", base, [(1.0, flag), (2.0, 0.04)], "continuous", "act_365f", "linear", "flat"
        ),
        lambda: CashFlowAccrual(base, "2025-04-02", DayCount.ACT_360, DayCountContext(), flag),
        lambda: RatingLevel("B", flag, 0.0),
        lambda: stats.quantile([1, 2], flag),
        lambda: special_functions.norm_cdf(flag),
    ]:
        with pytest.raises(TypeError):
            call()
    assert special_functions.norm_cdf(0) == special_functions.norm_cdf(np.float64(0)) == 0.5


@pytest.mark.parametrize(
    ("value", "expected_df"),
    [
        (1, 0.36787944117144233),
        (0.025, 0.9753099120283326),
        (np.int64(1), 0.36787944117144233),
        (np.float64(0.025), 0.9753099120283326),
    ],
)
def test_real_inputs_preserve_integer_and_fractional_values(value: float, expected_df: float) -> None:

    from finstack_quant.core.cashflow import CashFlowAccrual
    from finstack_quant.core.dates import DayCount, DayCountContext
    from finstack_quant.core.market_data import ForwardCurve, HazardCurve

    base = "2025-01-02"
    flat = HazardCurve.flat("H", base, value, 0.4, "act_365f")
    assert flat.hazard_rate(1.0) == value
    assert flat.with_recovery_rate(value).recovery_rate == value
    dated = HazardCurve.from_dates("H", base, [("2026-01-02", value)], day_count="act_365f", recovery_rate=value)
    assert dated.hazard_rate(1.0) == value
    assert dated.recovery_rate == value
    survival = HazardCurve.from_survival_probs("H", base, [(1.0, 0.98)], value, "act_365f")
    assert survival.recovery_rate == value
    forward = ForwardCurve.from_zero_rates(
        "F", base, [(1.0, value), (2.0, value)], "continuous", "act_365f", "linear", "flat"
    )
    assert forward.df(1.0) == pytest.approx(expected_df)
    accrual = CashFlowAccrual(base, "2025-04-02", DayCount.ACT_360, DayCountContext(), value)
    assert accrual.projected_index_rate == value


def test_nominal_dates_presence() -> None:
    """Explicit wire boundaries must be valid for the accrual convention."""
    import json

    from finstack_quant.core.cashflow import CashFlowAccrual
    from finstack_quant.core.dates import DayCount, DayCountContext

    base = "2025-01-02"
    row = CashFlowAccrual(base, "2025-04-02", DayCount.ACT_360, DayCountContext())
    wire = json.loads(row.to_json())
    assert "nominal_dates" not in wire
    for dates in (None, [], [base], [base, "2025-02-03", "2025-04-02"]):
        with pytest.raises(ValueError, match=r"nominal|sequence|array"):
            CashFlowAccrual.from_json(json.dumps({**wire, "nominal_dates": dates}))


def test_dated_price_curve_requires_distinct_bus_252_times() -> None:
    from functools import partial

    from finstack_quant.core.market_data import PriceCurve

    base = "2025-01-02"
    from_dates = partial(
        PriceCurve.from_dates,
        "WTI",
        base,
        kind="price",
        day_count="bus_252",
        interp="linear",
        extrapolation="flat",
    )
    points = [(base, -1.0), ("2025-02-03", 2.0)]
    with pytest.raises(ValueError, match="requires a holiday calendar"):
        from_dates(points)
    with pytest.raises(ValueError, match="strictly increasing"):
        from_dates([("2025-01-04", 1.0), ("2025-01-05", 2.0)], calendar_id="nyse")
    curve = from_dates(points, calendar_id="nyse")
    assert list(curve.knots) == [0.0, 0.07936507936507936]


def test_fx_surface_pair_parsing_respects_rust_spelling() -> None:
    """Pair strings and tuples share strict currency validation."""
    from finstack_quant.core.market_data import FxDeltaVolSurface

    for pair in ("EURUSD", "eur/Usd", ("EUR", "USD")):
        assert FxDeltaVolSurface("F", pair, [1.0], [0.12], [0.01], [0.002]).pair == "EUR/USD"
    for pair in (" EUR/USD ", "USD/USD", ("EUR", "EUR")):
        with pytest.raises(ValueError, match=r"currency|CurrencyPair"):
            FxDeltaVolSurface("F", pair, [1.0], [0.12], [0.01], [0.002])


def test_nested_icma_dates_validate_on_both_periods() -> None:
    """Validate both the component and its original period before restoring an accrual."""
    import json

    from finstack_quant.core.cashflow import CashFlowAccrual
    from finstack_quant.core.dates import DayCount, DayCountContext

    dates = ["2025-01-15", "2025-07-15", "2026-01-15"]

    def period(start: str) -> CashFlowAccrual:
        return CashFlowAccrual(
            start, "2025-10-15", DayCount.ACT_ACT_ISMA, DayCountContext(frequency="6M"), nominal_dates=dates
        )

    wire = json.loads(period("2025-03-15").with_coupon_period(period(dates[0])).to_json())
    assert wire["nominal_dates"] == wire["coupon_period"]["nominal_dates"] == dates
    assert json.loads(CashFlowAccrual.from_json(json.dumps(wire)).to_json()) == wire
    for invalid in (None, [], dates[:2], [dates[0], dates[2], dates[1]]):
        for row in (wire, wire["coupon_period"]):
            row["nominal_dates"] = invalid
            with pytest.raises(ValueError, match=r"nominal|sequence|array"):
                CashFlowAccrual.from_json(json.dumps(wire))
            row["nominal_dates"] = dates
