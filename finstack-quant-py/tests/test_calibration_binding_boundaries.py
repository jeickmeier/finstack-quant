"""Calibration bindings preserve canonical validation and loading limits."""

from collections.abc import Callable
import datetime
from decimal import Decimal
import json
from pathlib import Path
import pickle
from typing import TYPE_CHECKING

import pytest

from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationEnvelopeError,
    CalibrationPlan,
    CalibrationResultEnvelope,
    CalibrationStep,
    CapFloorHullWhiteStepParams,
    CdsQuote,
    CdsTrancheQuote,
    DiscountCurveParams,
    FxSpotDatum,
    HazardCurveParams,
    InflationCurveParams,
    InflationQuote,
    ParametricCurveParams,
    PriceDatum,
    RateQuote,
    SolverConfig,
    ValidationConfig,
    VolSurfaceParams,
    XccyQuote,
    calibrate,
    calibrate_bermudan_lmm_base_vol,
    calibrate_bermudan_lmm_base_vol_with_config,
    dry_run,
    validate_calibration,
)
from finstack_quant.calibration.hull_white import CapFloorQuote, SwaptionQuote
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, DayCountContext, VolatilityClock
from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.models.volatility import check_surface
from finstack_quant.portfolio import ContractLimitExceededError
from finstack_quant.valuations.instruments import BermudanSwaption, FxOption

if TYPE_CHECKING:
    from finstack_quant._wire.models import ArbitrageCheckConfig


def test_bermudan_lmm_accepts_typed_and_envelope_inputs() -> None:
    """Both inputs reach the same Rust market lookup."""
    lmm_cfg = {
        "displacement": 0.0,
        "loading_profile": "linear_two_factor_v1",
        "train_groups": 64,
        "price_groups": 64,
        "seed": "42",
        "antithetic": True,
        "min_steps_between_events": 2,
        "basis_degree": 2,
        "oos_lsmc": True,
    }
    swaption = (
        BermudanSwaption
        .example()
        .to_builder()
        .instrument_pricing_overrides({"model_config": {"lmm_bermudan": lmm_cfg}})
        .build()
    )
    market = MarketContext()
    as_of = "2025-01-01"
    with pytest.raises(ValueError, match="lmm_bermudan"):
        calibrate_bermudan_lmm_base_vol(BermudanSwaption.example(), market, as_of)
    for instrument in (swaption, json.loads(swaption.to_json())):
        with pytest.raises(KeyError, match="USD-OIS"):
            calibrate_bermudan_lmm_base_vol(instrument, market, as_of)
        with pytest.raises(KeyError, match="USD-OIS"):
            calibrate_bermudan_lmm_base_vol_with_config(instrument, market, as_of, 0.0, "linear_two_factor_v1")

    with pytest.raises(ValueError, match="bermudan_swaption"):
        calibrate_bermudan_lmm_base_vol(FxOption.example(), market, as_of)  # type: ignore[invalid-argument-type]


def test_price_datum_and_market_context_preserve_exact_money() -> None:
    amount = Decimal("12345678901234567890.1234567")
    money = Money.from_decimal(amount, "USD")
    for currency in (None, Currency("USD")):
        datum = PriceDatum("ASSET", money, currency)
        context = MarketContext().insert_price("ASSET", money, currency)
        assert (datum.value, datum.currency) == (amount, "USD")
        assert context.get_price("ASSET") == money
        restored = PriceDatum.from_json(datum.to_json())
        assert (restored.value, restored.currency) == (amount, "USD")

    for constructor in (PriceDatum, MarketContext().insert_price):
        with pytest.raises(ValueError, match="does not match Money currency"):
            constructor("ASSET", money, "EUR")
        with pytest.raises(TypeError):
            constructor("ASSET", True)


@pytest.mark.parametrize("spread", [float("nan"), float("inf"), float("-inf")])
def test_swap_quote_rejects_nonfinite_optional_spread(spread: float) -> None:
    with pytest.raises(ValueError, match="Invalid spread_decimal: must be finite"):
        RateQuote.swap("USD-SWAP-2Y", "USD-SOFR-OIS", "2Y", 0.04, spread_decimal=spread)


@pytest.mark.parametrize("spread", [None, 0.0, 0.001, -0.001])
def test_swap_quote_preserves_finite_or_absent_spread(spread: float | None) -> None:
    quote = RateQuote.swap("USD-SWAP-2Y", "USD-SOFR-OIS", "2Y", 0.04, spread_decimal=spread)
    assert json.loads(quote.to_json())["spread_decimal"] == spread
    result = calibrate(
        CalibrationEnvelope(
            CalibrationPlan(
                [
                    CalibrationStep(
                        "USD-OIS",
                        DiscountCurveParams(
                            currency="USD",
                            base_date="2026-09-30",
                            overnight_projection={"index_id": "USD-SOFR-OIS", "projection_curve_id": "USD-OIS"},
                        ),
                    )
                ],
                quote_sets={"USD-OIS": [quote.id]},
            ),
            market_data=[quote],
        )
    )
    assert result.success


@pytest.mark.parametrize("seasonal_factors", [None, {"monthly_adjustments": [0.01, -0.01] * 6}])
def test_inflation_step_rejects_removed_seasonal_factors(seasonal_factors: object) -> None:
    with pytest.raises(ValueError, match="seasonal_factors"):
        CalibrationStep(
            "USD-CPI",
            InflationCurveParams(
                currency="USD",
                base_date="2026-09-30",
                discount_curve_id="USD-OIS",
                index="USA-CPI-U",
                observation_lag="3M",
                base_cpi=320.0,
                source_base_date="2026-06-01",
                source_base_cpi=320.0,
                day_count="act_365f",
                interpolation="linear",
                extrapolation="extend",
                seasonal_factors=seasonal_factors,
            ),
            quote_set="cpi-quotes",
        )


def test_cap_floor_step_preserves_required_index_and_rejects_frequency_override() -> None:
    params = {
        "discount_curve_id": "EUR-OIS",
        "forward_curve_id": "EUR-EURIBOR-3M",
        "index_id": "EUR-EURIBOR-3M",
        "currency": "EUR",
        "base_date": "2026-09-30",
        "fit_tolerance": 1e-4,
    }
    step = CalibrationStep("HW-CAPS", CapFloorHullWhiteStepParams(**params), quote_set="caps")
    encoded = json.loads(step.to_json())
    assert encoded["index_id"] == "EUR-EURIBOR-3M"
    assert "payment_frequency" not in encoded
    assert CalibrationStep.from_json(step.to_json()).params["index_id"] == "EUR-EURIBOR-3M"

    with pytest.raises(ValueError, match="payment_frequency"):
        CalibrationStep(
            "HW-CAPS", CapFloorHullWhiteStepParams(**params, payment_frequency="quarterly"), quote_set="caps"
        )

    del encoded["index_id"]
    with pytest.raises(ValueError, match="index_id"):
        CalibrationStep.from_json(json.dumps(encoded))


@pytest.mark.parametrize("settings", [{"tolerance": -1.0}, {"tolerance": 0.0}, {"max_iterations": 0}])
def test_solver_config_constructor_and_json_reject_invalid_settings(settings: dict) -> None:
    with pytest.raises(ValueError, match=r"must be (?:.*positive|at least 1)"):
        SolverConfig(**settings)
    with pytest.raises(ValueError, match=r"must be (?:.*positive|at least 1)"):
        SolverConfig.from_json(json.dumps(settings))


def test_request_and_result_pickle_preserve_the_wire_envelopes() -> None:
    request = CalibrationEnvelope(CalibrationPlan([], id="pickle"), [])
    for original in (request, calibrate(request)):
        wire = original.to_json()
        restored = type(original).from_json(json=wire)
        unpickled = pickle.loads(pickle.dumps(original))  # noqa: S301
        assert type(unpickled) is type(original)
        assert restored.to_json() == unpickled.to_json() == wire
        assert restored.content_hash() == unpickled.content_hash() == original.content_hash()


def test_result_loading_rejects_metadata_beyond_canonical_depth_limit() -> None:
    payload = json.loads(calibrate(CalibrationEnvelope(CalibrationPlan([]), [])).to_json())
    metadata: dict = {"leaf": 1}
    for _ in range(110):
        metadata = {"child": metadata}
    payload["result"]["report"]["explanation"] = {
        "type": "calibration",
        "entries": [{"kind": "computation_step", "name": "probe", "description": "nested", "metadata": metadata}],
    }
    with pytest.raises(ContractLimitExceededError, match="depth"):
        CalibrationResultEnvelope.from_json(json.dumps(payload))


def test_cap_floor_quote_rejects_lognormal_construction_and_json() -> None:
    with pytest.raises(ValueError, match="normal/Bachelier"):
        CapFloorQuote(
            5.0,
            0.04,
            0.2,
            is_cap=True,
            include_first_coupon=False,
            is_normal_vol=False,
        )
    with pytest.raises(ValueError, match="normal/Bachelier"):
        CapFloorQuote.from_json(
            json.dumps({
                "maturity": 5.0,
                "strike": 0.04,
                "volatility": 0.2,
                "is_cap": True,
                "include_first_coupon": False,
                "is_normal_vol": False,
            })
        )


def test_cap_floor_quote_preserves_first_coupon_convention() -> None:
    for include_first_coupon in (False, True):
        quote = CapFloorQuote(
            5.0,
            0.04,
            0.009,
            is_cap=True,
            include_first_coupon=include_first_coupon,
            is_normal_vol=True,
        )
        assert quote.include_first_coupon is include_first_coupon
        restored = CapFloorQuote.from_json(quote.to_json())
        assert restored.include_first_coupon is include_first_coupon


def test_omitted_optional_fields_take_the_rust_authoring_defaults() -> None:
    """Optional quote and typed step fields use Rust defaults."""
    futures = json.loads(RateQuote.futures("F", "CME:SR3", "2026-09-15", 96.5, convexity_adjustment=None).to_json())
    assert futures["convexity_adjustment"] == 0.0
    hazard = CalibrationStep(
        "ACME",
        HazardCurveParams(
            entity="ACME", currency="USD", base_date="2026-05-08", discount_curve_id="USD-OIS", recovery_rate=0.4
        ),
    )
    assert hazard.params["seniority"] == "senior"
    surface = {
        "base_date": "2026-05-08",
        "underlying_ticker": "AAPL",
        "sabr_controls": {
            "residual_tolerance": 1e-12,
            "step_tolerance": 1e-12,
            "max_iterations": 2000,
            "nu_bounds": [0.001, 2.0],
            "rho_bounds": [-0.99, 0.99],
        },
        "sabr_mode": "free",
        "beta": 0.5,
        "expiry_extrapolation": "error",
    }
    assert "model" not in CalibrationStep("V", VolSurfaceParams(**surface)).params
    with pytest.raises(ValueError, match=r"unknown field.*model"):
        CalibrationStep("V", VolSurfaceParams(**surface, model="sabr"))
    with pytest.raises(ValueError, match="missing field `model`"):
        ParametricCurveParams(currency="USD", base_date="2026-05-08")


def test_hull_white_quote_flags_are_required() -> None:
    """CFCC-003: Rust has no default for the vol unit or the cap/floor side."""
    with pytest.raises(TypeError, match="is_normal_vol"):
        SwaptionQuote(1.0, 5.0, 0.20)  # type: ignore[call-arg]
    with pytest.raises(TypeError, match="is_cap"):
        CapFloorQuote(5.0, 0.04, 0.007)  # type: ignore[call-arg]
    assert SwaptionQuote(1.0, 5.0, 0.20, False).is_normal_vol is False
    assert CapFloorQuote(5.0, 0.04, 0.007, False, False, True).is_cap is False


def _surface(vols: list[list[float]]) -> VolSurface:
    return VolSurface(
        "EQ-VOL",
        [1.0, 2.0],
        [90.0, 100.0, 110.0],
        vols,
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )


def test_typed_market_data_feeds_the_envelope() -> None:
    """CFCC-009: typed quotes and datums are accepted wherever market data is."""
    quotes = [
        RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.052),
        RateQuote.swap("USD-SWAP-2Y", "USD-SOFR-OIS", "2Y", 0.049),
    ]
    plan = CalibrationPlan(
        [
            CalibrationStep(
                "USD-OIS",
                DiscountCurveParams(
                    currency="USD",
                    base_date="2026-05-08",
                    overnight_projection={"index_id": "USD-SOFR-OIS", "projection_curve_id": "USD-OIS"},
                ),
            )
        ],
        quote_sets={"USD-OIS": [quote.id for quote in quotes]},
        settings={"fx": {"pivot_currency": None}},
    )
    data = [
        InflationQuote.inflation_swap("ZC5Y", "2031-05-08", 0.025, "USA-CPI-U", "USD"),
        InflationQuote.yoy_inflation_swap("YOY5Y", "2031-05-08", 0.024, "USA-CPI-U", "1Y", "USD"),
        XccyQuote("X5Y", "EUR-USD", "5Y", -12.5, spot_fx=1.1),
        CdsTrancheQuote({
            "id": "IG-3-7",
            "index": "CDX.NA.IG",
            "series": 42,
            "index_version": 1,
            "upfront_basis": "clean",
            "settlement_date": "2026-05-13",
            "schedule": {"type": "quarterly", "first_accrual_day": "2026-03-20", "calendar_id": "nyse"},
            "terms": {
                "first_covered_day": "2026-03-20",
                "settlement": {
                    "protection": {"type": "civil_day"},
                    "include_today": True,
                    "quote": {"type": "dirty"},
                    "claims": {"type": "scheduled"},
                    "limits": {
                        "normalized_tolerance": 1e-8,
                        "max_depth": 20,
                        "grid_step": 0.001,
                        "max_factor_evaluations": 100000000,
                        "max_state_visits": 20000000000,
                    },
                },
            },
            "credit_events": [],
            "fit_tolerance": 0.001,
            "attachment": 0.03,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_fraction": 0.01,
            "coupon_bp": 100.0,
            "convention": {"currency": "USD", "doc_clause": "isda_na"},
        }),
        FxSpotDatum("EURUSD", "EUR", "USD", 1.1),
        PriceDatum("AAPL", 187.5),
        {
            "kind": "dividend_schedule",
            "id": "AAPL-DIVS",
            "underlying": "AAPL",
            "share_basis": "AAPL",
            "currency": "USD",
            "events": [],
        },
    ]
    envelope = CalibrationEnvelope(plan, market_data=[*quotes, *data])
    kinds = [datum["kind"] for datum in envelope.market_data[2:]]
    assert kinds == [
        "inflation_quote",
        "inflation_quote",
        "xccy_quote",
        "cds_tranche_quote",
        "fx_spot",
        "price",
        "dividend_schedule",
    ]
    assert calibrate(envelope).success
    for datum in data[:-1]:
        assert type(datum).from_json(datum.to_json()).to_json() == datum.to_json()


def test_typed_quotes_expose_fields_and_reject_invalid_inputs() -> None:
    yoy = InflationQuote.yoy_inflation_swap("YOY5Y", "2031-05-08", 0.024, "USA-CPI-U", "1Y", "USD")
    assert (yoy.type, yoy.rate, yoy.index, yoy.frequency, yoy.convention) == (
        "yoy_inflation_swap",
        0.024,
        "USA-CPI-U",
        "1Y",
        "USD",
    )
    assert str(yoy.maturity) == "2031-05-08"
    with pytest.raises(ValueError, match="Invalid rate: must be finite"):
        InflationQuote.inflation_swap("ZC", "2031-05-08", float("nan"), "USA-CPI-U", "USD")
    with pytest.raises(ValueError, match="spot_fx"):
        XccyQuote("X", "EUR-USD", "5Y", -12.5, spot_fx=-1.0)
    with pytest.raises(ValueError, match="attachment"):
        CdsTrancheQuote({
            "id": "T",
            "index": "CDX.NA.IG",
            "series": 42,
            "index_version": 1,
            "upfront_basis": "clean",
            "settlement_date": "2026-05-13",
            "schedule": {"type": "quarterly", "first_accrual_day": "2026-03-20", "calendar_id": "nyse"},
            "terms": {
                "first_covered_day": "2026-03-20",
                "settlement": {
                    "protection": {"type": "civil_day"},
                    "include_today": True,
                    "quote": {"type": "dirty"},
                    "claims": {"type": "scheduled"},
                    "limits": {
                        "normalized_tolerance": 1e-8,
                        "max_depth": 20,
                        "grid_step": 0.001,
                        "max_factor_evaluations": 100000000,
                        "max_state_visits": 20000000000,
                    },
                },
            },
            "credit_events": [],
            "fit_tolerance": 0.001,
            "attachment": 0.08,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_fraction": 0.01,
            "coupon_bp": 100.0,
            "convention": {"currency": "USD", "doc_clause": "isda_na"},
        })
    cds = CdsQuote.par_spread("ACME-5Y", "ACME", "USD", "xr14", "5Y", 120.0, 0.4)
    assert (cds.entity, cds.recovery_rate) == ("ACME", 0.4)
    assert cds.convention == {"currency": "USD", "doc_clause": "xr14"}
    assert cds.pillar == {"tenor": {"count": 5, "unit": "years"}}
    wire = json.loads(cds.to_json()) | {"type": "cds_quoted_spread", "coupon_bp": 100.0}
    quoted = CdsQuote.from_json(json.dumps(wire))
    assert (quoted.type, quoted.coupon_bp) == ("cds_quoted_spread", 100.0)
    assert json.loads(quoted.to_json()) == wire
    assert PriceDatum("AAPL", 187.5, "USD").currency == "USD"
    assert FxSpotDatum("EURUSD", "EUR", "USD", 1.1).from_ == "EUR"


def _overlap_checks(forwards: list[float]) -> "ArbitrageCheckConfig":
    return {
        "forward_prices": forwards,
        "total_variance_abs_tol": 1e-8,
    }


def test_model_surface_checks_distinguish_findings_from_invalid_inputs() -> None:
    clean = _surface([[0.205, 0.20, 0.205], [0.215, 0.21, 0.215]])
    config = _overlap_checks([100.0, 100.0]) | {"price_abs_tol": 1e-8}
    assert check_surface(clean, config).status == "passed"

    inverted = _surface([[0.30, 0.30, 0.30], [0.10, 0.10, 0.10]])
    report = check_surface(inverted, config)
    assert report.status == "failed"
    assert report.counts_by_type["calendar_spread"] > 0
    bounds = {
        "max_volatility": 0.1,
    }
    assert check_surface(clean, bounds).counts_by_type == {"volatility_bounds": 6}


@pytest.mark.parametrize(
    ("label", "expected"),
    [("pct_1.1", 110.0), ("pct_0.07", 7.0), ("pct_0.29", 29.0), ("rate_0.0029", 29.0), ("rate_62.5bp", 62.5)],
)
def test_cds_quote_basis_points_come_from_rust_accessor(label: str, expected: float) -> None:
    """CORE-CONVENTIONS-018: a Rate spread passes through its single binary64 ``as_bp`` view."""
    from finstack_quant.calibration import CdsQuote
    from finstack_quant.core.types import Rate

    kind, raw = label.split("_", 1)
    value = Rate.from_percent(float(raw)) if kind == "pct" else Rate(raw if raw.endswith("bp") else float(raw))
    assert value.as_bp == pytest.approx(expected, rel=1e-15, abs=0.0)
    quote = CdsQuote.par_spread(
        id="Q",
        entity="ACME",
        currency="USD",
        doc_clause="isda_na",
        pillar="5Y",
        spread_bp=value,
        recovery_rate=0.4,
    )
    assert json.loads(quote.to_json())["spread_bp"] == value.as_bp


def test_partial_validation_config_json_uses_canonical_rust_defaults() -> None:
    direct = ValidationConfig(max_hazard_rate=2.0)
    loaded = ValidationConfig.from_json('{"max_hazard_rate": 2.0}')
    assert json.loads(loaded.to_json()) == json.loads(direct.to_json())
    assert (
        json.loads(loaded.to_json())["max_forward_rate"] == json.loads(ValidationConfig().to_json())["max_forward_rate"]
    )


def test_dividend_schedule_uses_direct_wire_fields() -> None:
    from finstack_quant import calibration

    datum = {
        "kind": "dividend_schedule",
        "id": "AAPL-DIVS",
        "underlying": "AAPL",
        "share_basis": "AAPL",
        "currency": "USD",
        "events": [
            {
                "event_id": "Q1",
                "ex_date": "2026-08-15",
                "pay_date": "2026-08-15",
                "amount": {"amount": "0.25", "currency": "USD"},
            }
        ],
    }
    envelope = CalibrationEnvelope(CalibrationPlan([]), market_data=[datum])
    assert envelope.market_data == [datum]
    assert CalibrationEnvelope.from_json(envelope.to_json()).market_data == [datum]
    assert calibrate(envelope).success
    assert not hasattr(calibration, "DividendScheduleDatum")
    with pytest.raises(ValueError, match="schedule"):
        CalibrationEnvelope(
            CalibrationPlan([]),
            market_data=[{"kind": "dividend_schedule", "schedule": {k: v for k, v in datum.items() if k != "kind"}}],
        )


class _CurrencyLike:
    code = "USD"


def test_calibration_currency_conversion_uses_the_core_contract() -> None:
    def par_spread(currency: object) -> CdsQuote:
        return CdsQuote.par_spread("CDS", "ACME", currency, "xr14", "5Y", 125.0, 0.4)

    assert par_spread("USD").to_json() == par_spread(Currency("USD")).to_json()
    with pytest.raises(TypeError, match="Currency or str"):
        par_spread(_CurrencyLike())
    with pytest.raises(ValueError, match=r"currency|Currency"):
        par_spread("NOT-A-CURRENCY")


@pytest.mark.parametrize(
    "factory",
    [
        lambda currency: CalibrationStep("USD-OIS", DiscountCurveParams(currency=currency, base_date="2026-05-08")),
        lambda currency: CdsQuote.upfront({
            "id": "CDS",
            "entity": "ACME",
            "convention": {"currency": currency, "doc_clause": "xr14"},
            "pillar": {"tenor": {"count": 5, "unit": "years"}},
            "coupon_bp": 100.0,
            "upfront_fraction": 0.01,
            "upfront_basis": "clean",
            "recovery_rate": 0.4,
        }),
        lambda currency: CdsTrancheQuote({
            "id": "IG-3-7",
            "index": "CDX.NA.IG",
            "series": 42,
            "index_version": 1,
            "upfront_basis": "clean",
            "settlement_date": "2026-05-13",
            "schedule": {"type": "quarterly", "first_accrual_day": "2026-03-20", "calendar_id": "nyse"},
            "terms": {
                "first_covered_day": "2026-03-20",
                "settlement": {
                    "protection": {"type": "civil_day"},
                    "include_today": True,
                    "quote": {"type": "dirty"},
                    "claims": {"type": "scheduled"},
                    "limits": {
                        "normalized_tolerance": 1e-8,
                        "max_depth": 20,
                        "grid_step": 0.001,
                        "max_factor_evaluations": 100000000,
                        "max_state_visits": 20000000000,
                    },
                },
            },
            "credit_events": [],
            "fit_tolerance": 0.001,
            "attachment": 0.03,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_fraction": 0.01,
            "coupon_bp": 100.0,
            "convention": {"currency": currency, "doc_clause": "isda_na"},
        }),
    ],
)
def test_calibration_params_objects_take_currency_wire_codes(
    factory: Callable[[object], CdsQuote | CdsTrancheQuote | CalibrationStep],
) -> None:
    """A params object takes the serde currency form; a ``Currency`` serializes to it."""
    assert factory("USD").to_json() == factory(Currency("USD")).to_json()
    with pytest.raises(TypeError, match="not JSON serializable"):
        factory(_CurrencyLike())
    with pytest.raises(ValueError, match="NOT-A-CURRENCY"):
        factory("NOT-A-CURRENCY")


@pytest.mark.parametrize(
    "forwards", [[], [100.0], [100.0, 0.0], [100.0, -1.0], [100.0, float("nan")], [100.0, float("inf")]]
)
def test_sampled_model_checks_require_one_positive_forward_per_expiry(forwards: list[float]) -> None:
    surface = _surface([[0.20, 0.20, 0.20], [0.21, 0.21, 0.21]])
    with pytest.raises(ValueError, match=r"forward|finite|JSON|number"):
        check_surface(surface, _overlap_checks(forwards))


def test_surface_calendar_uses_forward_moneyness() -> None:
    surface = VolSurface(
        "MONEYNESS",
        [1.0, 2.0],
        [100.0, 200.0],
        [[0.4, 0.1], [0.3, 0.2]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    assert check_surface(surface, _overlap_checks([100.0, 100.0])).status == "passed"
    point_only = check_surface(surface, _overlap_checks([100.0, 200.0]) | {"total_variance_abs_tol": 0.09})
    assert point_only.status == "incomplete"
    [calendar] = [entry for entry in point_only.coverage if entry["check"] == "calendar_spread"]
    assert len(calendar["gaps"]) == 1
    assert "Point-only" in calendar["gaps"][0]
    drift = _overlap_checks([100.0, 150.0])
    report = check_surface(surface, drift)
    assert report.status == "failed"
    assert report.counts_by_type["calendar_spread"] > 0
    assert check_surface(surface, drift | {"total_variance_abs_tol": 0.09}).status == "passed"


def test_calibration_params_objects_take_python_dates() -> None:
    """A ``datetime.date`` in a params object serializes to its ISO string."""
    as_date = CalibrationStep("D", DiscountCurveParams(currency="USD", base_date=datetime.date(2026, 5, 8)))
    as_text = CalibrationStep("D", DiscountCurveParams(currency="USD", base_date="2026-05-08"))
    assert as_date.to_json() == as_text.to_json()
    with pytest.raises(ValueError, match="invalid DiscountCurveParams"):
        CalibrationStep("D", DiscountCurveParams(currency="USD", base_date=datetime.datetime(2026, 5, 8, 12)))


def test_calibration_plan_preserves_shared_quote_inputs_and_derives_quote_shocks() -> None:
    params = DiscountCurveParams(currency="USD", base_date="2026-09-30")
    first = CalibrationStep("USD-OIS", params, quote_set="deposits")
    next_step = CalibrationStep("USD-OIS-2", params, quote_set="deposits")
    quote = RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.04)
    plan = CalibrationPlan([first, next_step], id="reuse", quote_sets={"deposits": [quote.id]})
    envelope = CalibrationEnvelope(plan, market_data=[quote])
    assert envelope.plan.quote_sets == {"deposits": [quote.id]}
    assert len(envelope.market_data) == 1
    assert calibrate(envelope).success

    bumped = envelope.bump_quotes_bp("deposits", 2.5)
    shifted = RateQuote.deposit(quote.id, "USD-SOFR-OIS", "3M", 0.04025)
    assert bumped.content_hash() == CalibrationEnvelope(plan, [shifted]).content_hash()
    assert envelope.market_data[0]["rate"] == 0.04
    removed = envelope.without_quote(quote.id)
    assert removed.plan.quote_sets == {"deposits": []}
    assert not removed.market_data
    with pytest.raises(ValueError, match="bump must be finite"):
        envelope.bump_quotes_bp(None, float("nan"))
    with pytest.raises(CalibrationEnvelopeError, match="duplicate"):
        validate_calibration(CalibrationEnvelope(plan, [quote, quote]))


def test_native_step_parameters_use_distinct_output_and_quote_ids() -> None:
    fields = DiscountCurveParams(curve_id="USD-OIS", currency="USD", base_date="2026-05-08")
    step = CalibrationStep("discount-front", fields, "on-the-run")
    wire = json.loads(step.to_json())
    assert wire["kind"] == "discount"
    assert wire["curve_id"] == "USD-OIS"
    assert wire["id"] == "discount-front"
    assert wire["quote_set"] == "on-the-run"
    assert json.loads(fields.to_json())["interpolation"] == "log_linear"
    assert CalibrationStep("discount-front", step.params, "on-the-run").to_json() == step.to_json()
    with pytest.raises(ValueError, match="nonempty"):
        CalibrationStep("discount-front", fields, "")
    with pytest.raises(TypeError, match="native calibration step"):
        CalibrationStep("discount-front", "invalid-params")


@pytest.mark.parametrize("read", [dry_run, validate_calibration, calibrate])
def test_execution_requires_a_typed_envelope_or_dict(read: Callable[[object], object]) -> None:
    envelope = CalibrationEnvelope(CalibrationPlan([], id="smoke"), [])
    wire = json.loads(envelope.to_json())

    class EnvelopeLike:
        def to_dict(self) -> dict[str, object]:
            return wire

    read(envelope)
    read(wire)
    for value in (EnvelopeLike(), [], None, envelope.to_json()):
        with pytest.raises(TypeError, match="CalibrationEnvelope or an envelope dict"):
            read(value)


@pytest.mark.parametrize("case", ["version", "shape", "depth"])
def test_calibration_mapping_matches_strict_json_diagnostics(case: str) -> None:
    wire = json.loads(CalibrationEnvelope(CalibrationPlan([], id="smoke"), []).to_json())
    if case == "version":
        family, version = wire["schema"].rsplit("/", 1)
        wire["schema"] = f"{family}/{int(version) + 1}"
    elif case == "shape":
        wire["plan"]["steps"] = "invalid"
    else:
        nested: object = None
        for _ in range(100):
            nested = [nested]
        wire["unknown"] = nested

    with pytest.raises(CalibrationEnvelopeError) as text_error:
        CalibrationEnvelope.from_json(json.dumps(wire))
    with pytest.raises(CalibrationEnvelopeError) as mapping_error:
        dry_run(wire)
    assert mapping_error.value.kind == text_error.value.kind == "strict_load"
    assert mapping_error.value.diagnostics == text_error.value.diagnostics
    assert str(mapping_error.value) == str(text_error.value)


def test_calibration_envelope_requires_market_data() -> None:
    with pytest.raises(TypeError, match="market_data"):
        CalibrationEnvelope(CalibrationPlan([]))


@pytest.mark.parametrize(("base", "quote", "rate"), [("EUR", "EUR", 1.0), ("EUR", "USD", 0.0), ("EUR", "USD", -1.0)])
def test_fx_spot_validation_is_consistent_in_authored_and_wire_inputs(base: str, quote: str, rate: float) -> None:
    with pytest.raises(ValueError, match=r"Invalid FX rate|identity"):
        FxSpotDatum("spot", base, quote, rate)

    invalid = {"id": "spot", "from": base, "to": quote, "rate": rate}
    with pytest.raises(ValueError, match=r"Invalid FX rate|identity"):
        FxSpotDatum.from_json(json.dumps(invalid))

    envelope = CalibrationEnvelope(
        CalibrationPlan([], id="fx", settings={"fx": {"pivot_currency": None}}),
        market_data=[FxSpotDatum("spot", "EUR", "USD", 1.1)],
    )
    assert dry_run(envelope).is_valid
    assert calibrate(envelope).success

    wire = json.loads(envelope.to_json())
    wire["market_data"] = [{"kind": "fx_spot", **invalid}]
    for read in (dry_run, validate_calibration, calibrate):
        with pytest.raises(CalibrationEnvelopeError, match=r"Invalid FX rate|identity"):
            read(wire)


@pytest.mark.parametrize("rate", [float("inf"), float("nan")])
def test_fx_spot_rejects_nonfinite_rates(rate: float) -> None:
    with pytest.raises(ValueError, match="FX"):
        FxSpotDatum("spot", "EUR", "USD", rate)


def test_fx_spot_rejects_boolean_rate() -> None:
    with pytest.raises(TypeError, match="rate"):
        FxSpotDatum("spot", "EUR", "USD", True)


def test_step_constructor_and_serde_reject_blank_identifiers() -> None:
    params = {"currency": "USD", "base_date": "2026-05-08"}
    for step_id, quote_set in ((" ", "quotes"), ("USD-OIS", " ")):
        with pytest.raises(ValueError, match="IDs must be nonempty"):
            CalibrationStep(step_id, DiscountCurveParams(**params), quote_set)

    step = CalibrationStep("USD-OIS", DiscountCurveParams(**params))
    assert step.quote_set == "USD-OIS"
    assert step.params["curve_id"] == "USD-OIS"
    for field in ("id", "quote_set"):
        wire = json.loads(step.to_json())
        wire[field] = " "
        with pytest.raises(ValueError, match="IDs must be nonempty"):
            CalibrationStep.from_json(json.dumps(wire))


def test_lmm_replays_annual_black_vol_on_the_delivered_surface_clock() -> None:
    as_of = datetime.date(2025, 1, 2)
    fixture = Path(__file__).parent / "data/calibration_wasm_parity.json"
    trade = BermudanSwaption.from_json(json.dumps(json.loads(fixture.read_text())["restored_lmm"]))

    def evaluate(clock: DayCount, annual_vol: float, last_expiry: float) -> float:
        surface = VolSurface(
            "USD-SWPNVOL",
            [0.001, last_expiry],
            [0.001, 0.20],
            [[annual_vol, annual_vol], [annual_vol, annual_vol]],
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            expiry_clock=VolatilityClock(as_of, clock, DayCountContext()),
        )
        market = MarketContext().insert(DiscountCurve.flat("D", as_of, 0.03, "act_365f")).insert(surface)
        return calibrate_bermudan_lmm_base_vol(trade, MarketContext.from_json(market.to_json()), as_of)

    # Rebonato basket on Jan 17 anniversaries 2029..2037. Under a
    # single 3% continuous curve the float PV weights are adjacent DF
    # drops. Weighted second loading 0.213742477241042, norm 0.814792451285719.
    # Each clock supplies the same Black total variance. Allow binary roundoff.
    assert evaluate(DayCount.ACT_365F, 0.2, 15.0) == pytest.approx(0.24546128242156118, abs=1e-12)
    assert evaluate(DayCount.ACT_360, 0.1986254132645683, 15.0) == pytest.approx(0.24546128242156118, abs=1e-12)
    # Direct config entry point matches the identical zero-displacement Rebonato solution.
    surface = VolSurface(
        "USD-SWPNVOL",
        [0.001, 15.0],
        [0.001, 0.20],
        [[0.2, 0.2], [0.2, 0.2]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
        expiry_clock=VolatilityClock(as_of, DayCount.ACT_365F, DayCountContext()),
    )
    market = MarketContext().insert(DiscountCurve.flat("D", as_of, 0.03, "act_365f")).insert(surface)
    assert calibrate_bermudan_lmm_base_vol_with_config(
        trade, market, as_of, 0.0, "linear_two_factor_v1"
    ) == pytest.approx(0.24546128242156118, abs=1e-12)
    with pytest.raises(ValueError, match="out of bounds"):
        evaluate(DayCount.ACT_365F, 0.2, 3.0)
