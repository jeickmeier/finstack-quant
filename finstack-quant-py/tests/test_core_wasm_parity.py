"""Cross-host fixtures for the ``finstack_quant.core`` surface bound in WASM.

Every case below is computed by Rust and exposed through both hosts. The same
case names, inputs and expected values are asserted by the WASM facade test
``finstack-quant-wasm/tests/facade/core_parity.test.mjs`` against the shared
fixture file ``tests/data/core_wasm_parity.json``. Dates are compared as ISO
strings: Python returns ``datetime.date`` and WASM returns epoch days, which
each test converts.

The shared file is a read-only serialization and host-parity baseline. Financial
controls are separately documented in core_independent.json, including
calendar dates, statistics, curve and FX references.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core import config, currency, dates, rating_scales, types
from finstack_quant.core.market_data import (
    BaseCorrelationCurve,
    CreditIndexData,
    DiscountCurve,
    ForwardCurve,
    FxMatrix,
    HazardCurve,
    InflationCurve,
    InflationExpectedRelease,
    InflationIndex,
    InflationObservation,
    MarketContext,
    PriceCurve,
    SabrParameterData,
    ScalarTimeSeries,
    VolCubeExpirySlice,
    VolSurface,
)
from finstack_quant.core.math import linalg, special_functions, stats
from finstack_quant.core.money import Money
from finstack_quant.models import volatility

_USD_SERIES = {
    "series_id": "US-CPI-U",
    "reference_base": "fixture=100",
    "seasonally_adjusted": False,
    "currency": "USD",
    "selection": "first",
}

PARITY = Path(__file__).parent / "data" / "core_wasm_parity.json"


def _iso(value: datetime.date | None) -> str | None:
    return None if value is None else value.isoformat()


def _isos(values: list[datetime.date]) -> list[str]:
    return [value.isoformat() for value in values]


def _discount() -> DiscountCurve:
    return DiscountCurve.from_zero_rates(
        "USD-OIS",
        "2025-01-02",
        [(0.5, 0.04), (1.0, 0.042), (5.0, 0.045)],
        "semi_annual",
        "act_365f",
        "monotone_convex",
        "extend",
    )


def _inflation() -> InflationCurve:
    return InflationCurve(
        "US-CPI",
        "2025-01-02",
        [(0.0, 300.0), (5.0, 331.2)],
        series=_USD_SERIES,
        day_count="act_365f",
        interp="log_linear",
        extrapolation="flat",
    )


def _price() -> PriceCurve:
    return PriceCurve(
        id="WTI",
        base_date="2025-01-02",
        knots=[(0.0, 72.0), (1.0, 70.5)],
        kind="price",
        day_count="act_365f",
        interp="linear",
        extrapolation="flat",
    )


def _base_correlation() -> BaseCorrelationCurve:
    return BaseCorrelationCurve("CDX-IG", [(3.0, 0.25), (7.0, 0.45)])


def test_numeric_correlation_source_has_an_exact_law_and_contract() -> None:
    from finstack_quant.core.market_data import CreditIndexState
    from finstack_quant.models.correlation import CopulaSpec

    # SHA-256 of finstack-canon/c2, NUL and compact key-sorted JSON,
    # computed independently with hashlib for each declared copula.
    gaussian = "sha256:6f738c110539bf59e97053345fcb0c241ab4a8213c4144ea52bd9477c065014f"
    student = "sha256:25724f7828056f42f989b1dc217a65c40699e7e69291e0b0244c0aca6582b3b8"
    assert CopulaSpec.gaussian().fingerprint() == gaussian
    assert CopulaSpec.student_t(6.0).fingerprint() == student
    source = {
        "series": 42,
        "index_version": 1,
        "maturity": "2029-12-20",
        "market_origin": "2025-01-02",
        "curve_id": "CDX-IG",
        "quote_ids": [],
        "copula_fingerprint": gaussian,
    }
    hazard = HazardCurve.flat("CDX-IG-HZD", "2025-01-02", 0.01, 0.4, "act_365f")
    data = CreditIndexData(4, 0.4, hazard, _base_correlation(), [source])
    assert data.correlation_bindings == [source]
    state = CreditIndexState(
        "POOL",
        {"mode": "homogeneous", "num_constituents": 4, "recovery_rate": 0.4},
        "CDX-IG-HZD",
        "CDX-IG",
        [source],
    )
    assert CreditIndexState.from_json(state.to_json()).correlation_bindings == [source]
    with pytest.raises(ValueError, match="repeated"):
        CreditIndexData(4, 0.4, hazard, _base_correlation(), [source, source])


def _surface() -> VolSurface:
    return VolSurface(
        "SPX-VOL",
        [0.5, 1.0],
        [90.0, 100.0, 110.0],
        [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )


def _shifted_surface() -> VolSurface:
    return VolSurface(
        "SPX-VOL",
        [0.5, 1.0],
        [90.0, 100.0, 110.0],
        [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
        secondary_axis="strike",
        quote_type="shifted_black_lognormal",
        interpolation_mode="vol",
        displacements=[0.01, 0.015],
    )


def _expiry_slice(quote_type: str = "black_lognormal", displacements: list[float] | None = None) -> VolCubeExpirySlice:
    return VolCubeExpirySlice(
        "USD-SWAPTION-1Y",
        1.0,
        [2.0, 5.0],
        [0.02, 0.03, 0.04],
        [0.3, 0.25, 0.27, 0.28, 0.24, 0.26],
        quote_type=quote_type,
        displacements=displacements,
    )


EXPECTED_RELEASES = [
    InflationExpectedRelease("2024-10-01", "2024-11-13", "2024-10-01"),
    InflationExpectedRelease("2024-11-01", "2024-12-11", "2024-11-01"),
]


def _series() -> ScalarTimeSeries:
    return ScalarTimeSeries(
        "SOFR-FIXINGS",
        [("2025-01-02", 0.0431), ("2025-01-06", 0.0433)],
        interpolation="linear",
        extrapolation="flat",
    )


def _index() -> InflationIndex:
    return InflationIndex(
        "US-CPI-U",
        [
            InflationObservation("2024-10-01", 315.664, "2024-11-13"),
            InflationObservation("2024-11-01", 315.493, "2024-12-11"),
            InflationObservation("2024-12-01", 315.605, "2025-01-15"),
        ],
        _USD_SERIES,
        "2025-01-15",
    )


def _fx() -> FxMatrix:
    matrix = FxMatrix(None)
    matrix.set_quotes([("EUR", "USD", 1.1), ("GBP", "USD", 1.27)])
    return matrix


def _market() -> MarketContext:
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f"))
    market.insert(_inflation())
    market.insert(_price())
    market.insert(_base_correlation())
    market.insert(_surface())
    market.insert_fx(_fx())
    market.insert_price("SPX", 5900.0)
    market.insert_price("ACME", 12.5, "USD")
    market.insert_series(_series())
    market.insert_inflation_index(_index())
    # A credit index is persisted by reference, so its curves are stored too.
    hazard = HazardCurve.flat("CDX-IG-HZD", "2025-01-02", 0.01, 0.4, "act_365f")
    market.insert(hazard)
    market.insert_credit_index("CDX-IG-43", CreditIndexData(125, 0.4, hazard, _base_correlation(), []))
    return market


def _schedule() -> dates.Schedule:
    return (
        dates.Schedule
        .builder("2025-01-15", "2026-01-15")
        .frequency("3M")
        .stub_rule("none")
        .grid("natural")
        .adjust_with("modified_following", "nyse")
        .payment_lag_days(2)
        .build()
    )


def _config() -> config.FinstackConfig:
    cfg = config.FinstackConfig("midpoint_away_from_zero")
    cfg = cfg.with_output_scale("JPY", 2)
    cfg.set_extension("core.example.v1", {"flag": True, "levels": [1, 2]})
    return cfg


def _attributes() -> types.Attributes:
    attributes = types.Attributes()
    attributes.add_tag("energy")
    attributes.set_meta("sector", "utilities")
    return attributes


def _eigen() -> list[float]:
    values, _vectors = linalg.symmetric_eigen([[2.0, 0.0], [0.0, 5.0]], 1e-15, 1000)
    return sorted(values)


def _ledoit_wolf() -> dict[str, Any]:
    covariance, shrinkage = linalg.ledoit_wolf_shrinkage([[1.0, 1.0], [-1.0, -1.0], [2.0, -2.0], [-2.0, 2.0]])
    return {"covariance": [x for row in covariance for x in row], "shrinkage": shrinkage}


US_FEDERAL = dates.FiscalConfig(10, 1)
NYSE = dates.HolidayCalendar("nyse")
REGISTRY = rating_scales.RatingScaleRegistry.from_json(
    (Path(__file__).parent / "data" / "agency_style_rating_scales.json").read_text()
)


def _registry_config() -> config.FinstackConfig:
    """A configuration carrying REGISTRY under the rating-scale extension key."""
    cfg = config.FinstackConfig()
    cfg.set_extension(rating_scales.RATING_SCALES_EXTENSION_KEY, json.loads(REGISTRY.to_json()))
    return cfg


SERIES = [100.0, 101.5, 99.75, 102.25, 103.0]

CASES: dict[str, Callable[[], Any]] = {
    # Validated data-class construction also has a callable WASM counterpart.
    "rating_level_try_new": lambda: json.loads(rating_scales.RatingLevel("AAA", 95, 90).to_json()),
    "scorecard_scale_try_new": lambda: json.loads(
        rating_scales.ScorecardScale(
            "custom", [rating_scales.RatingLevel("A", 90, 85), rating_scales.RatingLevel("B", 70, 0)], "fixture"
        ).to_json()
    ),
    "sabr_parameter_data_new": lambda: [
        json.loads(SabrParameterData(0.2, 1, 0, -0.5).to_json()),
        json.loads(SabrParameterData(0.2, 0.5, 0.4, -0.3, shift=-0.01).to_json()),
    ],
    # --- dates: IMM, CDS and option rules ---------------------------------
    "third_wednesday": lambda: _iso(dates.third_wednesday(3, 2025)),
    "third_friday": lambda: _iso(dates.third_friday(3, 2025)),
    "next_imm": lambda: _iso(dates.next_imm("2025-03-20")),
    "is_imm_date": lambda: [dates.is_imm_date("2025-03-19"), dates.is_imm_date("2025-03-20")],
    "is_cds_date": lambda: [dates.is_cds_date("2025-03-20"), dates.is_cds_date("2025-03-19")],
    "next_cds_date": lambda: _iso(dates.next_cds_date("2025-03-20")),
    "prev_cds_date": lambda: _iso(dates.prev_cds_date("2025-03-20")),
    "prev_cds_semiannual_roll": lambda: _iso(dates.prev_cds_semiannual_roll("2024-02-14")),
    "next_semiannual_cds_maturity": lambda: _iso(dates.next_semiannual_cds_maturity("2028-09-20")),
    "next_third_friday": lambda: _iso(dates.next_third_friday("2025-03-21")),
    # --- dates: SIFMA ------------------------------------------------------
    "sifma_settlement_date": lambda: _iso(dates.sifma_settlement_date(3, 2027, dates.SifmaSettlementClass.A)),
    "sifma_settlement_date_class_b": lambda: _iso(dates.sifma_settlement_date(1, 2026, dates.SifmaSettlementClass.B)),
    "next_sifma_settlement": lambda: _iso(dates.next_sifma_settlement("2027-03-16", dates.SifmaSettlementClass.A)),
    # --- dates: DateExt, calendars, day counts ---------------------------------
    "add_business_days": lambda: _iso(dates.add_business_days("2025-06-27", 3, "target2")),
    "add_weekdays": lambda: _iso(dates.add_weekdays("2025-06-27", -3)),
    "add_months": lambda: _iso(dates.add_months("2024-01-31", 1)),
    "end_of_month": lambda: _iso(dates.end_of_month("2024-02-15")),
    "is_weekend": lambda: [dates.is_weekend("2025-01-04"), dates.is_weekend("2025-01-06")],
    "quarter": lambda: dates.quarter("2025-08-15"),
    "fiscal_year": lambda: [dates.fiscal_year("2024-11-15", US_FEDERAL), dates.fiscal_year("2024-09-30", US_FEDERAL)],
    "months_until": lambda: dates.months_until("2020-01-15", "2022-03-10"),
    "days_since_epoch": lambda: dates.days_since_epoch("2025-01-02"),
    "thirty_360_day_counts": lambda: (
        [
            dates.DayCount.from_name(name).year_fraction("2025-01-31", "2025-03-31")
            for name in ("30_360", "30_360_isda", "30e_360", "30_360_it")
        ]
        + [
            dates.DayCount.THIRTY_E_360_ISDA.year_fraction(
                "2025-01-31", "2025-02-28", dates.DayCountContext(end_is_termination_date=flag)
            )
            for flag in (False, True)
        ]
    ),
    "holiday_calendar": lambda: {
        "code": str(dates.HolidayCalendar("NYSE + gblo")),
        "is_holiday": NYSE.is_holiday("2025-01-01"),
        "is_business_day": NYSE.is_business_day("2025-01-06"),
        "count_business_days": NYSE.count_business_days("2025-01-01", "2025-02-01"),
        "metadata_id": NYSE.metadata.id,
    },
    # --- dates: periods and schedules -------------------------------------------
    "period_id": lambda: [
        str(dates.PeriodId.parse("2025M12").shift(1, "gregorian")),
        str(dates.PeriodId.quarter(2025, 1).shift(-1, "gregorian")),
        str(dates.PeriodId.parse("FY2025Q4").shift(1, dates.FiscalConfig(10, 1))),
        dates.PeriodId.week(2025, 5).kind.annualization_factor,
        dates.PeriodId.week(2025, 5).kind.slots_per_year,
    ],
    "build_periods": lambda: json.loads(dates.build_periods("2025Q1..Q4", "2025Q2").to_json()),
    "build_fiscal_periods": lambda: json.loads(dates.build_fiscal_periods("FY2025Q1..Q2", US_FEDERAL).to_json()),
    "schedule": lambda: json.loads(_schedule().to_json()),
    "schedule_dates": lambda: _isos(_schedule().payment_dates),
    "schedule_cds_imm": lambda: _isos(
        dates.Schedule
        .builder("2025-03-20", "2026-03-20")
        .grid("natural")
        .unadjusted()
        .frequency("3M")
        .stub_rule("short_back")
        .build()
        .dates
    ),
    # --- math ---------------------------------------------------------------------
    "symmetric_eigen": _eigen,
    "ledoit_wolf_shrinkage": _ledoit_wolf,
    "mean_var": lambda: list(stats.mean_var(SERIES)),
    "stats_summary": lambda: [
        stats.mean(SERIES),
        stats.variance(SERIES),
        stats.std_dev(SERIES),
        stats.median(SERIES),
        stats.quantile(SERIES, 0.3),
        stats.finite_min(SERIES),
        stats.finite_max(SERIES),
    ],
    "stats_missing_is_none": lambda: [
        stats.mean([]) is None,
        stats.variance([1.0]) is None,
        stats.std_dev([1.0]) is None,
        stats.median([]) is None,
        stats.finite_min([float("nan")]) is None,
    ],
    "finite_count": lambda: stats.finite_count([1.0, float("nan"), float("inf"), 2.0]),
    "log_returns": lambda: stats.log_returns(SERIES),
    "norm_with_params": lambda: [
        special_functions.norm_cdf_with_params(1.5, 1.0, 2.0),
        special_functions.norm_pdf_with_params(1.5, 1.0, 2.0),
    ],
    "student_t": lambda: [
        special_functions.student_t_cdf(1.2, 5.0),
        special_functions.student_t_inv_cdf(0.975, 5.0),
    ],
    # --- config, rating scales, types, money ----------------------------------------
    "finstack_config": lambda: json.loads(_config().to_json()),
    "finstack_config_scales": lambda: [
        _config().get_output_scale("JPY"),
        _config().get_output_scale("USD"),
        _config().get_ingest_scale("USD"),
        str(_config().get_rounding_mode()),
        _config().extension_keys(),
    ],
    "rating_registry": lambda: {
        "scale_ids": REGISTRY.scale_ids(),
        "known": REGISTRY.is_known_rating_scale(" SP "),
        "scale": json.loads(REGISTRY.rating_scale("sp").to_json()),
        "source": REGISTRY.entry("moodys").source,
        "classify": REGISTRY.rating_scale("sp").classify(77.5).name,
        "level_position": REGISTRY.rating_scale("sp").level_position(" bbb "),
        "extension_key": rating_scales.RATING_SCALES_EXTENSION_KEY,
        "from_config": rating_scales.registry_from_config(_registry_config()).scale_ids(),
    },
    "credit_rating": lambda: [
        str(types.CreditRating.from_name("Baa3")),
        types.CreditRating.BBB.notches_to("BB"),
        types.CreditRating.AA_PLUS.to_moodys_string(),
        types.CreditRating.BB_PLUS.is_investment_grade(),
        types.CreditRating.NR.is_speculative_grade(),
        types.CreditRating.D.is_default(),
        types.CreditRating.BBB_MINUS.to_json(),
    ],
    "attributes": lambda: {
        "json": json.loads(_attributes().to_json()),
        "matches": [_attributes().matches_selector("tag:energy"), _attributes().matches_selector("meta:sector=tech")],
        "items": [list(item) for item in _attributes().items()],
    },
    "rate_zero": lambda: [types.Rate.ZERO.as_decimal, types.Bps.ZERO.as_bp],
    "money": lambda: [
        json.loads(Money.zero("USD").to_json()),
        [Money(12.5, "EUR").amount, str(Money(12.5, "EUR").currency)],
    ],
    "currency": lambda: [
        str(currency.Currency.from_numeric(840)),
        currency.JPY.decimals,
        currency.TRY.numeric,
    ],
    # --- market data ------------------------------------------------------------------
    "discount_curve": lambda: json.loads(_discount().to_json()),
    "discount_curve_queries": lambda: [
        _discount().zero_rate(2.0, "continuous"),
        _discount().zero_rate(2.0, "periodic(1)"),
        _discount().zero_rate(2.0, "semi_annual"),
        _discount().zero_rate("2027-01-02", "quarterly"),
        _discount().df("2027-01-02"),
        _discount().df_between_dates("2026-01-02", "2027-01-02"),
        ForwardCurve.from_discount_curve("USD-FWD", _discount(), "3M").rate_between(1.0, 1.25, 0.25),
        str(_discount().day_count),
        _discount().interp_style,
        _discount().extrapolation,
        list(_discount().knots),
        list(_discount().dfs),
    ],
    "discount_curve_from_dates": lambda: json.loads(
        DiscountCurve.from_dates(
            "USD-OIS",
            "2025-01-02",
            [("2026-01-02", 0.96), ("2030-01-02", 0.8)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        ).to_json()
    ),
    "inflation_curve": lambda: json.loads(_inflation().to_json()),
    "inflation_curve_queries": lambda: [
        _inflation().cpi(2.5),
        _inflation().cpi("2027-07-02"),
        _inflation().inflation_rate(0.0, 5.0),
    ],
    "price_curve": lambda: json.loads(_price().to_json()),
    "price_curve_queries": lambda: [_price().price(0.5), _price().price("2025-07-02"), _price().kind],
    "base_correlation_curve": lambda: json.loads(_base_correlation().to_json()),
    "base_correlation": lambda: _base_correlation().get_correlation(5.0),
    "vol_surface": lambda: json.loads(_surface().to_json()),
    "vol_surface_queries": lambda: [
        volatility.get_surface_vol(_surface(), 0.75, 100.0),
        _surface().secondary_values,
        list(_surface().grid_shape),
        _surface().secondary_axis,
        _surface().quote_type,
        _surface().interpolation_mode,
        _surface().expiry_clock,
    ],
    "vol_surface_displacements": lambda: [
        _surface().displacements,
        _shifted_surface().displacements,
        _shifted_surface().quote_type,
        json.loads(_shifted_surface().to_json()),
        VolSurface(
            "SPX-VOL",
            [0.5, 1.0],
            [90.0, 100.0, 110.0],
            [0.24, 0.2, 0.22, 0.23, 0.21, 0.22],
            secondary_axis="strike",
            quote_type="shifted_black_lognormal",
            interpolation_mode="vol",
            displacements=[0.01, 0.015],
        ).to_json()
        == _shifted_surface().to_json(),
    ],
    "vol_cube_expiry_slice": lambda: json.loads(_expiry_slice().to_json()),
    "vol_cube_expiry_slice_queries": lambda: [
        _expiry_slice().id,
        _expiry_slice().expiry,
        _expiry_slice().tenors,
        _expiry_slice().strikes,
        _expiry_slice().vols,
        _expiry_slice().quote_type,
        _expiry_slice().displacements,
        list(_expiry_slice().grid_shape),
        _expiry_slice("shifted_black_lognormal", [0.01, 0.02]).displacements,
        _expiry_slice("normal").quote_type,
        json.loads(VolCubeExpirySlice.from_json(_expiry_slice().to_json()).to_json()),
    ],
    "scalar_time_series": lambda: json.loads(_series().to_json()),
    "scalar_time_series_queries": lambda: [
        _series().get_value("2025-01-04"),
        _series().get_value_exact("2025-01-06"),
        _iso(_series().first_date),
        _iso(_series().last_date),
    ],
    "inflation_index": lambda: json.loads(_index().to_json()),
    "inflation_index_queries": lambda: [
        _index().get_observation("2024-10-01").value,
        _index().qualified_monthly_observation(2024, 11, "2024-12-11"),
        _isos(list(_index().date_range() or ())),
        _iso(_index().knowledge_date),
    ],
    "inflation_index_expected_releases": lambda: [
        _index().get_expected_releases(),
        _index().get_expected_release("2024-10-01"),
        json.loads(_index().with_expected_releases(EXPECTED_RELEASES).to_json()),
    ],
    "fx_matrix": lambda: [
        _fx().rate("EUR", "USD", "2025-01-02", "cashflow_date").rate,
        _fx().rate("USD", "GBP", "2025-01-02", "cashflow_date").rate,
    ],
    "market_context": lambda: json.loads(_market().to_json()),
    "market_context_queries": lambda: {
        "curve_ids": _market().curve_ids(),
        "stats": _market().stats(),
        "contains": ["USD-OIS" in _market(), "missing" in _market()],
        "is_empty": [not _market(), not MarketContext()],
        "df": _market().get_discount("USD-OIS").df(1.0),
        "vol": volatility.get_surface_vol(_market().get_surface("SPX-VOL"), 0.75, 100.0),
        "series": _market().get_series("SOFR-FIXINGS").get_value("2025-01-06"),
        "index_knowledge_date": _iso(_market().get_inflation_index("US-CPI-U").knowledge_date),
        "credit_index": _market().get_credit_index("CDX-IG-43").num_constituents,
        "fx_rate": _market().fx_required().rate("EUR", "USD", "2025-01-02", "cashflow_date").rate,
        "converted": [
            _market().convert_money(Money(100.0, "EUR"), "USD", "2025-01-02", "cashflow_date").amount.amount,
            str(_market().convert_money(Money(100.0, "EUR"), "USD", "2025-01-02", "cashflow_date").amount.currency),
            _market().convert_money(Money(100.0, "EUR"), "USD", "2025-01-02", "cashflow_date").rate.rate,
            _market().convert_money(Money(100.0, "EUR"), "USD", "2025-01-02", "cashflow_date").rate.triangulated,
            _market().convert_money(Money(100.0, "USD"), "USD", "2025-01-02", "cashflow_date").rate is None,
        ],
        "rolled_base_date": _iso(_market().condition("2025-02-01").get_discount("USD-OIS").base_date),
        "round_trip": json.loads(MarketContext.from_json(_market().to_json()).to_json())
        == json.loads(_market().to_json()),
    },
}


def _close(actual: Any, expected: Any, path: str) -> None:
    if isinstance(expected, float) or (isinstance(actual, float) and isinstance(expected, int)):
        assert actual == pytest.approx(expected, rel=1e-12, abs=1e-14), path
    elif isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert sorted(actual) == sorted(expected), path
        for key, value in expected.items():
            _close(actual[key], value, f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, (list, tuple)), path
        assert len(actual) == len(expected), path
        for index, value in enumerate(expected):
            _close(actual[index], value, f"{path}[{index}]")
    else:
        assert actual == expected, path


REFERENCES = json.loads(PARITY.with_name("core_independent.json").read_text())["expected"]


@pytest.mark.parametrize("name", sorted(REFERENCES))
def test_core_independent_references(name: str) -> None:
    _close(CASES[name](), REFERENCES[name], name)


def test_registry_and_market_queries_match_inputs() -> None:
    # From the published score bands and ordering in agency_style_rating_scales.json.
    ratings = CASES["rating_registry"]()
    assert ratings["classify"] == "A+"
    assert ratings["level_position"] == 8
    # Flat 4% continuously compounded ACT/365F, spot USD 1.10 per EUR.
    context = CASES["market_context_queries"]()
    assert context["df"] == pytest.approx(0.9607894391523232, abs=1e-14)
    assert context["vol"] == pytest.approx(0.205, abs=1e-14)
    assert context["series"] == 0.0433
    assert context["credit_index"] == 125
    assert context["fx_rate"] == 1.1
    assert context["converted"] == [110.0, "USD", 1.1, False, True]


def test_fixture_lists_exactly_these_cases() -> None:
    assert sorted(json.loads(PARITY.read_text())) == sorted(CASES)


@pytest.mark.parametrize("name", sorted(CASES))
def test_python_matches_the_cross_host_fixture(name: str) -> None:
    _close(CASES[name](), json.loads(PARITY.read_text())[name], name)


def test_fx_matrix_rejects_unknown_currency_in_set_quotes() -> None:
    """Rust currency validation rejects unknown codes cleanly."""
    with pytest.raises(ValueError, match="Invalid currency code"):
        FxMatrix(None).set_quotes([("EUR", "XYZ", 1.0)])


def test_unknown_names_raise_the_rust_error_kind() -> None:
    with pytest.raises(KeyError):
        dates.HolidayCalendar("not-a-calendar")
    with pytest.raises(KeyError):
        _market().get_discount("missing")
    with pytest.raises(ValueError, match="Invalid price curve kind"):
        PriceCurve(
            id="X",
            base_date="2025-01-02",
            knots=[(0.0, 1.0), (1.0, 2.0)],
            kind="Price",
            day_count="act_365f",
            interp="linear",
            extrapolation="flat",
        )
    with pytest.raises(ValueError, match="monthly index must be in 1"):
        dates.PeriodId.month(2025, 13)
    with pytest.raises(ValueError, match="std_dev must be finite and positive"):
        special_functions.norm_cdf_with_params(0.0, 0.0, -1.0)


@pytest.mark.parametrize(
    "selector",
    [
        "period_plan.schema.json",
        "schedule_spec.schema.json",
        "schedule.schema.json",
        "scorecard_scale.schema.json",
    ],
)
def test_core_schemas_behind_the_wasm_types_publish_a_valid_example(selector: str) -> None:
    """The schemas that generate the TypeScript twins carry an example that validates."""
    from finstack_quant.core import schema

    examples = json.loads(schema.get(selector))["examples"]
    assert examples
    for example in examples:
        assert not json.loads(schema.validate(selector, json.dumps(example)))["has_errors"]


def test_period_plan_and_schedule_json_validate_against_their_schemas() -> None:
    from finstack_quant.core import schema

    plan = dates.build_periods("2025Q1..Q4", "2025Q2").to_json()
    assert not json.loads(schema.validate("period_plan.schema.json", plan))["has_errors"]
    assert not json.loads(schema.validate("schedule.schema.json", _schedule().to_json()))["has_errors"]
    spec = json.dumps(
        dates.Schedule
        .builder("2025-01-15", "2026-01-15")
        .stub_rule("none")
        .grid("natural")
        .unadjusted()
        .frequency("3M")
        .to_spec()
    )
    assert not json.loads(schema.validate("schedule_spec.schema.json", spec))["has_errors"]
    scale = REGISTRY.rating_scale("moodys").to_json()
    assert not json.loads(schema.validate("scorecard_scale.schema.json", scale))["has_errors"]
