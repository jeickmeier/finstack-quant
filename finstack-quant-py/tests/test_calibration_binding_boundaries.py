"""Calibration bindings preserve canonical validation and loading limits."""

from collections.abc import Callable
import datetime
from decimal import Decimal
import json

import pytest

from finstack_quant.calibration import (
    CalibrationEnvelope,
    CalibrationEnvelopeError,
    CalibrationPlan,
    CalibrationResultEnvelope,
    CalibrationStep,
    CdsQuote,
    CdsTrancheQuote,
    FxSpotDatum,
    InflationQuote,
    PriceDatum,
    RateQuote,
    SolverConfig,
    StepWithQuotes,
    ValidationConfig,
    VolQuote,
    XccyQuote,
    calibrate,
    dry_run,
    validate_butterfly_spread,
    validate_calendar_spread,
    validate_calibration,
    validate_surface,
    validate_vol_bounds,
)
from finstack_quant.calibration.hull_white import CapFloorQuote, SwaptionQuote
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.portfolio import ContractLimitExceededError


def test_price_datum_and_market_context_preserve_exact_money() -> None:
    amount = Decimal("12345678901234567890.1234567")
    money = Money.from_decimal(amount, "USD")
    for currency in (None, Currency("USD")):
        datum = PriceDatum("ASSET", money, currency)
        context = MarketContext().insert_price("ASSET", money, currency)
        assert (datum.value, datum.currency) == context.get_price("ASSET") == (amount, "USD")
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
                [CalibrationStep.discount("USD-OIS", {"currency": "USD", "base_date": "2026-09-30"})],
                quote_sets={"USD-OIS": [quote.id]},
            ),
            market_data=[quote],
        )
    )
    assert result.success


@pytest.mark.parametrize("seasonal_factors", [None, {"monthly_adjustments": [0.01, -0.01] * 6}])
def test_inflation_step_rejects_removed_seasonal_factors(seasonal_factors: object) -> None:
    with pytest.raises(ValueError, match="seasonal_factors"):
        CalibrationStep.inflation(
            "USD-CPI",
            {
                "currency": "USD",
                "base_date": "2026-09-30",
                "discount_curve_id": "USD-OIS",
                "index": "USA-CPI-U",
                "observation_lag": "3M",
                "base_cpi": 320.0,
                "source_base_date": "2026-06-01",
                "source_base_cpi": 320.0,
                "day_count": "act_365f",
                "interpolation": "linear",
                "extrapolation": "extend",
                "seasonal_factors": seasonal_factors,
            },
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
    step = CalibrationStep.cap_floor_hull_white("HW-CAPS", params, quote_set="caps")
    encoded = json.loads(step.to_json())
    assert encoded["index_id"] == "EUR-EURIBOR-3M"
    assert "payment_frequency" not in encoded
    assert CalibrationStep.from_json(step.to_json()).params["index_id"] == "EUR-EURIBOR-3M"

    with pytest.raises(ValueError, match="payment_frequency"):
        CalibrationStep.cap_floor_hull_white("HW-CAPS", {**params, "payment_frequency": "quarterly"}, quote_set="caps")

    del encoded["index_id"]
    with pytest.raises(ValueError, match="index_id"):
        CalibrationStep.from_json(json.dumps(encoded))


@pytest.mark.parametrize("settings", [{"tolerance": -1.0}, {"tolerance": 0.0}, {"max_iterations": 0}])
def test_solver_config_constructor_and_json_reject_invalid_settings(settings: dict) -> None:
    with pytest.raises(ValueError, match=r"must be (?:.*positive|at least 1)"):
        SolverConfig(**settings)
    with pytest.raises(ValueError, match=r"must be (?:.*positive|at least 1)"):
        SolverConfig.from_json(json.dumps(settings))


def test_result_loading_rejects_metadata_beyond_canonical_depth_limit() -> None:
    payload = json.loads(calibrate(CalibrationEnvelope(CalibrationPlan([]))).to_json())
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
        CapFloorQuote(5.0, 0.04, 0.2, is_cap=True, is_normal_vol=False)
    with pytest.raises(ValueError, match="normal/Bachelier"):
        CapFloorQuote.from_json(
            json.dumps({"maturity": 5.0, "strike": 0.04, "volatility": 0.2, "is_cap": True, "is_normal_vol": False})
        )


def test_omitted_optional_fields_take_the_rust_authoring_defaults_and_accept_none() -> None:
    """CFCC-003: optional authoring fields reach the Rust consts; None is the omitted value."""
    futures = json.loads(RateQuote.futures("F", "CME:SR3", "2026-09-15", 96.5, convexity_adjustment=None).to_json())
    assert futures["convexity_adjustment"] == 0.0
    option = json.loads(VolQuote.option_vol("O", "AAPL", "2027-05-08", 155.0, 0.28, option_type=None).to_json())
    assert option["option_vol"]["option_type"] == "call"
    hazard = CalibrationStep.hazard(
        "ACME",
        {
            "entity": "ACME",
            "currency": "USD",
            "base_date": "2026-05-08",
            "discount_curve_id": "USD-OIS",
            "recovery_rate": 0.4,
            "seniority": None,
        },
    )
    assert hazard.params["seniority"] == "senior"
    surface = {"base_date": "2026-05-08", "underlying_ticker": "AAPL"}
    assert "model" not in CalibrationStep.vol_surface("V", surface).params
    with pytest.raises(ValueError, match=r"unknown field.*model"):
        CalibrationStep.vol_surface("V", {**surface, "model": "sabr"})
    assert CalibrationStep.parametric("P", {"base_date": "2026-05-08", "model": None}).params["model"] == "ns"


def test_hull_white_quote_flags_are_required() -> None:
    """CFCC-003: Rust has no default for the vol unit or the cap/floor side."""
    with pytest.raises(TypeError, match="is_normal_vol"):
        SwaptionQuote(1.0, 5.0, 0.20)  # type: ignore[call-arg]
    with pytest.raises(TypeError, match="is_cap"):
        CapFloorQuote(5.0, 0.04, 0.007)  # type: ignore[call-arg]
    assert SwaptionQuote(1.0, 5.0, 0.20, False).is_normal_vol is False
    assert CapFloorQuote(5.0, 0.04, 0.007, False, True).is_cap is False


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
        [CalibrationStep.discount("USD-OIS", {"currency": "USD", "base_date": "2026-05-08"})],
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
            "attachment": 0.03,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_pct": 0.01,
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
            "attachment": 0.08,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_pct": 0.01,
            "coupon_bp": 100.0,
            "convention": {"currency": "USD", "doc_clause": "isda_na"},
        })
    cds = CdsQuote.par_spread("ACME-5Y", "ACME", "USD", "xr14", "5Y", 120.0, 0.4)
    assert (cds.entity, cds.recovery_rate) == ("ACME", 0.4)
    assert cds.convention == {"currency": "USD", "doc_clause": "xr14"}
    assert cds.pillar == {"tenor": {"count": 5, "unit": "years"}}
    assert PriceDatum("AAPL", 187.5, "USD").currency == "USD"
    assert FxSpotDatum("EURUSD", "EUR", "USD", 1.1).from_ == "EUR"


def test_surface_validators_accept_a_clean_surface_and_reject_arbitrage() -> None:
    """CFCC-009: the Rust vol-surface checks run on a standalone surface."""
    clean = _surface([[0.205, 0.20, 0.205], [0.215, 0.21, 0.215]])
    config = ValidationConfig()
    validate_vol_bounds(clean, config)
    validate_surface(clean, config, [100.0, 100.0])
    validate_calendar_spread(clean, config, [100.0, 100.0])
    validate_butterfly_spread(clean, config, [100.0, 100.0])

    inverted = _surface([[0.30, 0.30, 0.30], [0.10, 0.10, 0.10]])
    with pytest.raises(ValueError, match=r"(?i)calendar"):
        validate_calendar_spread(inverted, config, [100.0, 100.0])
    validate_calendar_spread(inverted, ValidationConfig(check_arbitrage=False), [100.0, 100.0])
    with pytest.raises(ValueError, match="forward"):
        validate_surface(clean, config, [100.0])
    with pytest.raises(ValueError, match="volatility"):
        validate_vol_bounds(clean, ValidationConfig(max_volatility=0.1))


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
    assert loaded.to_dict() == direct.to_dict()
    assert loaded.to_dict()["max_forward_rate"] == ValidationConfig().to_dict()["max_forward_rate"]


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
        lambda currency: CalibrationStep.discount("USD-OIS", {"currency": currency, "base_date": "2026-05-08"}),
        lambda currency: CdsQuote.upfront({
            "id": "CDS",
            "entity": "ACME",
            "convention": {"currency": currency, "doc_clause": "xr14"},
            "pillar": {"tenor": {"count": 5, "unit": "years"}},
            "coupon_bp": 100.0,
            "upfront_pct": 0.01,
            "upfront_basis": "clean",
            "recovery_rate": 0.4,
        }),
        lambda currency: CdsTrancheQuote({
            "id": "IG-3-7",
            "index": "CDX.NA.IG",
            "series": 42,
            "attachment": 0.03,
            "detachment": 0.07,
            "maturity": "2031-06-20",
            "upfront_pct": 0.01,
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


@pytest.mark.parametrize("check_arbitrage", [False, True])
@pytest.mark.parametrize(
    "forwards", [[], [100.0], [100.0, 0.0], [100.0, -1.0], [100.0, float("nan")], [100.0, float("inf")]]
)
def test_surface_validation_requires_forward_inputs(check_arbitrage: bool, forwards: list[float]) -> None:
    surface = _surface([[0.20, 0.20, 0.20], [0.21, 0.21, 0.21]])
    config = ValidationConfig(check_arbitrage=check_arbitrage)
    for validate in (validate_surface, validate_calendar_spread, validate_butterfly_spread):
        with pytest.raises(ValueError, match="forward"):
            validate(surface, config, forwards)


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
    config = ValidationConfig()
    validate_calendar_spread(surface, config, [100.0, 100.0])
    with pytest.raises(ValueError, match="fixed forward-moneyness"):
        validate_calendar_spread(surface, config, [100.0, 200.0])
    validate_calendar_spread(surface, ValidationConfig(tolerance=0.09), [100.0, 200.0])
    with pytest.raises(ValueError, match="volatility"):
        validate_surface(surface, ValidationConfig(check_arbitrage=False, max_volatility=0.1), [100.0, 200.0])


def test_calibration_params_objects_take_python_dates() -> None:
    """A ``datetime.date`` in a params object serializes to its ISO string."""
    as_date = CalibrationStep.discount("D", {"currency": "USD", "base_date": datetime.date(2026, 5, 8)})
    as_text = CalibrationStep.discount("D", {"currency": "USD", "base_date": "2026-05-08"})
    assert as_date.to_json() == as_text.to_json()
    with pytest.raises(ValueError, match="invalid discount step"):
        CalibrationStep.discount("D", {"currency": "USD", "base_date": datetime.datetime(2026, 5, 8, 12)})


def test_inline_calibration_inputs_match_explicit_envelope() -> None:
    step = CalibrationStep.discount("USD-OIS", {"currency": "USD", "base_date": "2026-09-30"})
    quote = RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.04)
    explicit = CalibrationEnvelope(
        CalibrationPlan([step], id="inline", quote_sets={"USD-OIS": [quote.id]}),
        market_data=[quote],
    )
    authored = CalibrationEnvelope.from_steps("inline", [StepWithQuotes(step, [quote])])
    assert authored.content_hash() == explicit.content_hash()
    assert calibrate(authored).success


def test_inline_calibration_preserves_quote_set_reuse_and_rejects_duplicate_inputs() -> None:
    params = {"currency": "USD", "base_date": "2026-09-30"}
    first = CalibrationStep.discount("USD-OIS", params, quote_set="deposits")
    next_step = CalibrationStep.discount("USD-OIS-2", params, quote_set="deposits")
    quote = RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.04)
    envelope = CalibrationEnvelope.from_steps("reuse", [StepWithQuotes(first, [quote]), StepWithQuotes(next_step, [])])
    assert envelope.plan.quote_sets == {"deposits": ["USD-DEP-3M"]}
    assert len(envelope.market_data) == 1
    original = CalibrationEnvelope.from_steps("reuse", [StepWithQuotes(first, [quote])])
    assert original.with_step(StepWithQuotes(next_step, [])).content_hash() == envelope.content_hash()
    with pytest.raises(ValueError, match="Duplicate definition of calibration quote set"):
        original.with_step(StepWithQuotes(next_step, [quote]))
    assert len(original.plan.steps) == 1
    bumped = envelope.bump_quotes_bp(2.5, quote_set="deposits")
    shifted = RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.04025)
    expected = CalibrationEnvelope.from_steps(
        "reuse", [StepWithQuotes(first, [shifted]), StepWithQuotes(next_step, [])]
    )
    assert bumped.content_hash() == expected.content_hash()
    assert original.with_step(StepWithQuotes(next_step, [])).content_hash() == envelope.content_hash()
    removed = envelope.without_quote(quote.id)
    assert removed.plan.quote_sets == {"deposits": []}
    assert not removed.market_data
    with pytest.raises(ValueError, match="bump must be finite"):
        envelope.bump_quotes_bp(float("nan"))

    with pytest.raises(ValueError, match="duplicate calibration market input"):
        CalibrationEnvelope.from_steps("duplicate", [StepWithQuotes(first, [quote, quote])])


def test_native_step_parameters_use_distinct_output_and_quote_ids() -> None:
    from finstack_quant.calibration import DiscountCurveParams

    fields = DiscountCurveParams(curve_id="USD-OIS", currency="USD", base_date="2026-05-08")
    step = CalibrationStep("discount-front", fields, "on-the-run")
    wire = json.loads(step.to_json())
    assert wire["kind"] == "discount"
    assert wire["curve_id"] == "USD-OIS"
    assert wire["id"] == "discount-front"
    assert wire["quote_set"] == "on-the-run"
    assert fields.to_dict()["interpolation"] == "log_linear"
    with pytest.raises(ValueError, match="nonempty"):
        CalibrationStep("discount-front", fields, "")
    with pytest.raises(TypeError, match="native calibration step"):
        CalibrationStep("discount-front", fields.to_dict())


@pytest.mark.parametrize("read", [dry_run, validate_calibration, calibrate])
def test_execution_requires_a_typed_envelope_or_dict(read: Callable[[object], object]) -> None:
    envelope = CalibrationEnvelope(CalibrationPlan([], id="smoke"))
    wire = json.loads(envelope.to_json())

    class EnvelopeLike:
        def to_dict(self) -> dict[str, object]:
            return wire

    read(envelope)
    read(wire)
    for value in (EnvelopeLike(), [], None, envelope.to_json()):
        with pytest.raises(TypeError, match="CalibrationEnvelope or an envelope dict"):
            read(value)


def test_step_with_quotes_requires_a_sequence() -> None:
    step = CalibrationStep.discount("USD-OIS", {"currency": "USD", "base_date": "2026-05-08"})
    assert StepWithQuotes(step, ()).step.id == "USD-OIS"
    for quotes in (None, "", b"", bytearray(), {}, iter(())):
        with pytest.raises(TypeError, match="quotes"):
            StepWithQuotes(step, quotes)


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


def test_step_factories_and_serde_reject_blank_identifiers() -> None:
    params = {"currency": "USD", "base_date": "2026-05-08"}
    for step_id, quote_set in ((" ", "quotes"), ("USD-OIS", " ")):
        with pytest.raises(ValueError, match="IDs must be nonempty"):
            CalibrationStep.discount(step_id, params, quote_set)

    step = CalibrationStep.discount("USD-OIS", params)
    assert step.quote_set == "USD-OIS"
    assert step.params["curve_id"] == "USD-OIS"
    for field in ("id", "quote_set"):
        wire = json.loads(step.to_json())
        wire[field] = " "
        with pytest.raises(ValueError, match="IDs must be nonempty"):
            CalibrationStep.from_json(json.dumps(wire))
