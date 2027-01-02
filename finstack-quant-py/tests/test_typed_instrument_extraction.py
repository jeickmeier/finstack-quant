"""Typed instruments skip the JSON round trip but prepare identically.

Pricing entry points clone a typed instance's inner Rust instrument instead of
serializing it to an envelope and parsing it back. Each typed call must match
the same call on the envelope dict
(``json.loads(to_json())``) exactly: results, cashflows, VaR, structured-credit
metrics, composite legs, statement debt, scenario and horizon runs, portfolio
positions, optimization candidates, attribution, and error messages. Envelope
text is not an instrument argument: every entry point refuses it with
``TypeError``.
"""

from __future__ import annotations

from collections.abc import Callable
import datetime
import json

import pytest

from finstack_quant import statements
from finstack_quant.attribution import AttributionInputs, attribute_pnl, attribute_pnl_many
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.market_data import DiscountCurve, MarketContext, ScalarTimeSeries
from finstack_quant.core.money import Money
from finstack_quant.core.types import Rate
from finstack_quant.portfolio import CandidatePosition, Portfolio, Position
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario, compute_horizon_return
from finstack_quant.valuations import calculate_var, composite
from finstack_quant.valuations.instruments import (
    AssetBackedFacility,
    Bond,
    CapFloor,
    CdsIndex,
    CdsOption,
    CdsTranche,
    ConvertibleBond,
    CreditDefaultSwap,
    EquityOption,
    FxForward,
    FxOption,
    InterestRateSwap,
    MarketHistory,
    RevolvingCredit,
    StructuredCredit,
    Swaption,
    TermLoan,
    instrument_cashflows,
    price_instrument,
    tranche_metrics,
    validate_instrument_json,
)
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import projection_curve, typed_pricing_inputs

_PARALLEL_HORIZON = {
    "method": "parallel",
    "execution_policy": "parallel",
    "full_cross_attribution": False,
    "residual_abs": 1,
    "residual_fraction": 0.001,
}

AS_OF = datetime.date(2024, 1, 15)

EXAMPLE_TYPES = [
    AssetBackedFacility,
    Bond,
    CapFloor,
    CdsIndex,
    CdsOption,
    CdsTranche,
    ConvertibleBond,
    CreditDefaultSwap,
    EquityOption,
    FxForward,
    FxOption,
    InterestRateSwap,
    RevolvingCredit,
    StructuredCredit,
    Swaption,
    TermLoan,
]


def _market(as_of: datetime.date = AS_OF, df_5y: float = 0.82) -> MarketContext:
    return (
        MarketContext()
        .insert(
            DiscountCurve(
                "USD-OIS",
                as_of,
                [(0.0, 1.0), (1.0, 0.96), (5.0, df_5y), (10.0, 0.67)],
                interp="monotone_convex",
                extrapolation="extend",
                day_count="act_365f",
            )
        )
        .insert(projection_curve("USD-SOFR-3M", as_of, [(0.0, 0.04), (5.0, 0.042), (10.0, 0.045)]))
        .insert_fixing(
            "USD-SOFR-3M", ScalarTimeSeries("FIXING:USD-SOFR-3M", [(datetime.date(2024, 1, 11), 0.04)], "step", "error")
        )
    )


def _fixed_bond() -> Bond:
    return make_fixed_bond(
        "B1",
        Money(1_000_000.0, Currency("USD")),
        Rate(0.05),
        AS_OF,
        datetime.date(2029, 1, 15),
        StubKind.NONE,
        "USD-OIS",
    )


def _frn() -> Bond:
    return Bond.floating_with_convention(
        {
            "id": "FRN1",
            "notional": Money(1_000_000.0, Currency("USD")),
            "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "150",
            "issue_date": AS_OF,
            "maturity": datetime.date(2029, 1, 15),
            "frequency": Tenor.quarterly(),
            "day_count": DayCount.ACT_360,
            "quote_compounding": {"periodic": 4},
            "discount_curve_id": "USD-OIS",
        },
        "us_corporate",
    )


def _snapshot(value: object) -> object:
    """Comparable form of a result: its wire JSON without the wall-clock stamp."""
    payload = json.loads(value.to_json())  # type: ignore[attr-defined]
    if isinstance(payload, dict) and isinstance(payload.get("meta"), dict):
        payload["meta"].pop("timestamp", None)
    return payload


def _assert_same(typed: Callable[[], object], via_json: Callable[[], object], *, error: str | None = None) -> None:
    if error is None:
        assert _snapshot(typed()) == _snapshot(via_json())
        return
    with pytest.raises(ValueError, match=error) as typed_error:
        typed()
    with pytest.raises(ValueError, match=error) as wire_error:
        via_json()
    assert str(typed_error.value) == str(wire_error.value)


def _envelope(instrument: object) -> dict:
    """The instrument's canonical envelope dict: the input form that is not the typed object."""
    return json.loads(instrument.to_json())  # type: ignore[attr-defined]


def _assert_text_refused(call: Callable[[], object]) -> None:
    """A ``str`` is a value, never a JSON document: envelope text is refused."""
    with pytest.raises(TypeError, match="expected a typed instrument instance or a canonical instrument envelope dict"):
        call()


@pytest.mark.parametrize("cls", EXAMPLE_TYPES, ids=lambda cls: cls.__name__)
def test_price_and_cashflows_typed_equal_envelope(cls: type) -> None:
    instrument, market, day, model = typed_pricing_inputs(cls)
    envelope = _envelope(instrument)
    _assert_same(
        lambda: price_instrument(instrument, market, day, model),
        lambda: price_instrument(envelope, market, day, model),
    )
    unsupported = {
        CapFloor,
        CdsIndex,
        CdsOption,
        CdsTranche,
        ConvertibleBond,
        CreditDefaultSwap,
        EquityOption,
        FxOption,
        Swaption,
    }
    _assert_same(
        lambda: instrument_cashflows(instrument, market, day, "discounting"),
        lambda: instrument_cashflows(envelope, market, day, "discounting"),
        error=(
            r"not priced under model 'discounting' in instrument_cashflows"
            r"|supports cashflow export only for Black76, Normal, or HullWhite1F, got discounting"
        )
        if cls in unsupported
        else None,
    )
    _assert_text_refused(lambda: price_instrument(instrument.to_json(), market, day, model))
    _assert_text_refused(lambda: instrument_cashflows(instrument.to_json(), market, day, "discounting"))


@pytest.mark.parametrize(
    ("make", "metrics"),
    [
        (_fixed_bond, ["dirty_price", "ytm", "dv01", "z_spread", "theta", "bucketed_dv01"]),
        (_frn, ["dirty_price", "dv01", "discount_margin", "theta", "bucketed_dv01"]),
    ],
    ids=["fixed", "frn"],
)
def test_bond_metrics_typed_equal_envelope(make: Callable[[], Bond], metrics: list[str]) -> None:
    bond = make()
    _assert_same(
        lambda: price_instrument(bond, _market(), AS_OF, metrics=metrics),
        lambda: price_instrument(_envelope(bond), _market(), AS_OF, metrics=metrics),
    )
    _assert_text_refused(lambda: price_instrument(bond.to_json(), _market(), AS_OF, metrics=metrics))


def test_bond_cashflows_typed_equal_envelope() -> None:
    bond = _fixed_bond()
    _assert_same(
        lambda: instrument_cashflows(bond, _market(), AS_OF, "discounting"),
        lambda: instrument_cashflows(_envelope(bond), _market(), AS_OF, "discounting"),
    )
    _assert_text_refused(lambda: instrument_cashflows(bond.to_json(), _market(), AS_OF, "discounting"))


def test_metric_pricing_overrides_merge_identically() -> None:
    overrides = {"bump_config": {"rate_bump_bp": 2.5}, "theta_period": {"count": 1, "unit": "weeks"}}
    bond = _fixed_bond()
    _assert_same(
        lambda: price_instrument(
            bond, _market(), AS_OF, metrics=["dv01", "theta"], extras={"metric_pricing_overrides": overrides}
        ),
        lambda: price_instrument(
            _envelope(bond), _market(), AS_OF, metrics=["dv01", "theta"], extras={"metric_pricing_overrides": overrides}
        ),
    )
    _assert_same(
        lambda: price_instrument(bond, _market(), AS_OF, extras={"metric_pricing_overrides": {"bogus": 1}}),
        lambda: price_instrument(_envelope(bond), _market(), AS_OF, extras={"metric_pricing_overrides": {"bogus": 1}}),
        error="bogus",
    )
    _assert_text_refused(
        lambda: price_instrument(bond.to_json(), _market(), AS_OF, extras={"metric_pricing_overrides": overrides})
    )


def test_calculate_var_typed_equal_envelope() -> None:
    shift = lambda s: [  # noqa: E731
        {
            "factor": {
                "type": "discount_rate",
                "curve_id": "USD-OIS",
                "tenor_years": 5.0,
                "grid_years": [3.0, 5.0, 7.0],
            },
            "shift": s,
        }
    ]
    history = MarketHistory(
        AS_OF,
        [
            {"date": "2024-01-12", "shifts": shift(0.0010)},
            {"date": "2024-01-11", "shifts": shift(-0.0005)},
            {"date": "2024-01-10", "shifts": shift(0.0020)},
        ],
    )
    instruments = [_fixed_bond(), _frn()]
    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    _assert_same(
        lambda: calculate_var(instruments, _market(), history, AS_OF, cfg),
        lambda: calculate_var([_envelope(i) for i in instruments], _market(), history, AS_OF, cfg),
    )
    _assert_text_refused(lambda: calculate_var([i.to_json() for i in instruments], _market(), history, AS_OF, cfg))


def test_structured_credit_metrics_typed_equal_envelope() -> None:
    deal = StructuredCredit.example()
    envelope = _envelope(deal)
    tranche_ids = [t["id"] for t in envelope["instrument"]["spec"]["tranches"]["tranches"]]
    assert tranche_ids
    for tranche_id in tranche_ids:
        _assert_same(
            lambda tid=tranche_id: tranche_metrics(deal, tid, _market(), AS_OF),
            lambda tid=tranche_id: tranche_metrics(envelope, tid, _market(), AS_OF),
        )
    _assert_text_refused(lambda: tranche_metrics(deal.to_json(), tranche_ids[0], _market(), AS_OF))


def test_composite_leg_typed_equal_envelope() -> None:
    bond = _fixed_bond()
    _assert_same(
        lambda: composite.CompositeLegSpec("B1", bond, 1.0),
        lambda: composite.CompositeLegSpec("B1", _envelope(bond), 1.0),
    )
    _assert_text_refused(lambda: composite.CompositeLegSpec("B1", bond.to_json(), 1.0))


@pytest.mark.parametrize("cls", [Bond, TermLoan, EquityOption], ids=lambda cls: cls.__name__)
def test_statement_add_debt_typed_equal_envelope(cls: type) -> None:
    def build(instrument: object) -> object:
        builder = statements.ModelBuilder("deal")
        builder.add_debt("DEBT", instrument)
        builder.periods("2025Q1..Q2", None)
        builder.value("x", [("2025Q1", 1.0)])
        return builder.build()

    instrument = cls.example()
    _assert_same(
        lambda: build(instrument),
        lambda: build(_envelope(instrument)),
        error="equity_option.*not supported in a financial statement capital structure"
        if cls is EquityOption
        else None,
    )
    _assert_text_refused(lambda: build(instrument.to_json()))


@pytest.mark.parametrize("cls", EXAMPLE_TYPES, ids=lambda cls: cls.__name__)
def test_scenario_and_horizon_typed_equal_envelope(cls: type) -> None:
    instrument, market, day, _ = typed_pricing_inputs(cls)
    envelope = _envelope(instrument)
    roll = ScenarioSpec(
        "roll",
        [
            OperationSpec.time_roll_forward(
                "1M",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "constant_tenor", "carry": True, "hazard_rolls": []},
            )
        ],
    )
    shock = ScenarioSpec("up25", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])
    _assert_same(
        lambda: apply_scenario(roll, market, day, instruments=[instrument]),
        lambda: apply_scenario(roll, market, day, instruments=[envelope]),
    )
    _assert_same(
        lambda: compute_horizon_return(
            instrument,
            market,
            day,
            shock,
            controls=_PARALLEL_HORIZON,
        ),
        lambda: compute_horizon_return(
            envelope,
            market,
            day,
            shock,
            controls=_PARALLEL_HORIZON,
        ),
    )
    _assert_text_refused(lambda: apply_scenario(roll, market, day, instruments=[instrument.to_json()]))
    _assert_text_refused(
        lambda: compute_horizon_return(
            instrument.to_json(),
            market,
            day,
            shock,
            controls=_PARALLEL_HORIZON,
        )
    )


@pytest.mark.parametrize("cls", EXAMPLE_TYPES, ids=lambda cls: cls.__name__)
def test_portfolio_position_and_candidate_typed_equal_envelope(cls: type) -> None:
    instrument = cls.example()
    envelope = _envelope(instrument)
    _assert_same(
        lambda: Portfolio.builder("book", "USD", AS_OF).position(Position("P1", instrument, 2.0)).build(),
        lambda: Portfolio.builder("book", "USD", AS_OF).position(Position("P1", envelope, 2.0)).build(),
    )
    _assert_same(
        lambda: CandidatePosition("C1", "ACME", instrument, max_weight=0.5),
        lambda: CandidatePosition("C1", "ACME", envelope, max_weight=0.5),
    )
    _assert_text_refused(
        lambda: Portfolio.builder("book", "USD", AS_OF).position(Position("P1", instrument.to_json(), 2.0)).build()
    )
    _assert_text_refused(lambda: CandidatePosition("C1", "ACME", instrument.to_json(), max_weight=0.5))


def test_portfolio_positions_enforce_instrument_envelope_depth_limit() -> None:
    envelope = _envelope(Bond.example())
    nested: object = None
    for _ in range(97):
        nested = [nested]
    envelope["metadata"] = nested

    with pytest.raises(ValueError, match="JSON depth"):
        Position("P1", envelope, 2.0)
    with pytest.raises(ValueError, match="JSON depth"):
        CandidatePosition("C1", "ACME", envelope)


def test_instrument_mapping_preserves_nested_wrappers_and_coerced_key_order() -> None:
    envelope = _envelope(Bond.example())
    spec = envelope["instrument"]["spec"]
    spec["notional"] = Money(1_000_000, "USD")
    spec["attributes"] = {"meta": {17: "first", "18": "last"}}

    canonical = json.loads(validate_instrument_json(envelope))
    assert canonical["instrument"]["spec"]["notional"] == {"amount": "1000000", "currency": "USD"}
    assert canonical["instrument"]["spec"]["attributes"]["meta"] == {"17": "first", "18": "last"}
    _assert_same(
        lambda: Position("P1", Bond.from_json(json.dumps(canonical)), 2.0),
        lambda: Position("P1", envelope, 2.0),
    )


def test_instrument_mapping_rejects_duplicate_keys_after_coercion() -> None:
    envelope = _envelope(Bond.example())
    envelope["instrument"]["spec"]["attributes"] = {"meta": {17: "first", "17": "last"}}
    with pytest.raises(ValueError, match='duplicate JSON object key "17"'):
        validate_instrument_json(envelope)
    with pytest.raises(ValueError, match='duplicate JSON object key "17"'):
        Position("P1", envelope, 2.0)


def test_literal_instrument_json_still_rejects_duplicate_keys() -> None:
    original = Bond.example().to_json()
    duplicate = original.replace('"schema":', '"schema":"wrong","schema":', 1)
    with pytest.raises(ValueError, match="duplicate JSON object key"):
        validate_instrument_json(duplicate)


@pytest.mark.parametrize(("value", "message"), [(True, "boolean"), (float("inf"), "non-finite float")])
def test_instrument_mapping_keeps_numeric_validation(value: bool | float, message: str) -> None:
    envelope = _envelope(Bond.example())
    envelope["instrument"]["spec"]["settlement_days"] = value
    with pytest.raises(ValueError, match=message):
        CandidatePosition("C1", "ACME", envelope)
    with pytest.raises(ValueError, match=message):
        validate_instrument_json(envelope)


@pytest.mark.parametrize("cls", EXAMPLE_TYPES, ids=lambda cls: cls.__name__)
def test_attribution_typed_equal_envelope(cls: type) -> None:
    instrument, market, day, _ = typed_pricing_inputs(cls)
    roll = ScenarioSpec(
        "roll",
        [
            OperationSpec.time_roll_forward(
                "7D",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "constant_tenor", "carry": True, "hazard_rolls": []},
            )
        ],
    )
    end = apply_scenario(roll, market, day, instruments=[instrument])
    inputs = AttributionInputs(
        market_t0=market,
        market_t1=end.market,
        as_of_t0=datetime.date.fromisoformat(day),
        as_of_t1=end.report.effective_as_of(day),
        method="parallel",
    )
    _assert_same(
        lambda: attribute_pnl(instrument, inputs),
        lambda: attribute_pnl(_envelope(instrument), inputs),
        # A hypothetical market roll does not confirm a second index close.
        error="CDS index settlement must match valuation close" if cls is CdsIndex else None,
    )
    _assert_text_refused(lambda: attribute_pnl(instrument.to_json(), inputs))


def test_cds_index_attribution_typed_equal_envelope_at_the_confirmed_close() -> None:
    instrument, market, day, _ = typed_pricing_inputs(CdsIndex)
    shock = ScenarioSpec("up25", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])
    end = apply_scenario(shock, market, day, instruments=[instrument])
    inputs = AttributionInputs(
        market_t0=market,
        market_t1=end.market,
        as_of_t0=day,
        as_of_t1=day,
        method="parallel",
    )
    _assert_same(
        lambda: attribute_pnl(instrument, inputs),
        lambda: attribute_pnl(_envelope(instrument), inputs),
    )


def test_cap_attribution_requires_the_fixing_the_window_crosses() -> None:
    instrument, market, day, _ = typed_pricing_inputs(CapFloor)
    roll = ScenarioSpec(
        "roll",
        [
            OperationSpec.time_roll_forward(
                "7D",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "constant_tenor", "carry": False, "hazard_rolls": []},
            )
        ],
    )
    # The explicit USD-SOFR-3M history is empty. Without the cap on the
    # roll there is no projected observation to fill the December 29 reset.
    end = apply_scenario(roll, market, day)
    inputs = AttributionInputs(
        market_t0=market,
        market_t1=end.market,
        as_of_t0=datetime.date.fromisoformat(day),
        as_of_t1=end.report.effective_as_of(day),
        method="parallel",
    )
    _assert_same(
        lambda: attribute_pnl(instrument, inputs),
        lambda: attribute_pnl(_envelope(instrument), inputs),
        error="Missing fixing for 'USD-SOFR-3M' on 2023-12-29 in series 'FIXING:USD-SOFR-3M': no exact observation",
    )


def test_equity_attribution_refuses_an_unrolled_volatility_clock() -> None:
    instrument, market, _, _ = typed_pricing_inputs(EquityOption)
    inputs = AttributionInputs(
        market_t0=market,
        market_t1=market,
        as_of_t0=datetime.date(2023, 12, 28),
        as_of_t1=datetime.date(2024, 1, 4),
        method="parallel",
    )
    _assert_same(
        lambda: attribute_pnl(instrument, inputs),
        lambda: attribute_pnl(_envelope(instrument), inputs),
        error="equity volatility surface 'EQUITY-VOL' expiry_clock is anchored on 2023-12-28, expected 2024-01-04",
    )


def test_attribution_many_typed_equal_envelope() -> None:
    instruments = [_fixed_bond(), _frn()]
    t1 = datetime.date(2024, 1, 22)
    market_t1 = _market(t1, df_5y=0.81)
    typed = attribute_pnl_many(
        AttributionInputs(
            market_t0=_market(),
            market_t1=market_t1,
            as_of_t0=AS_OF,
            as_of_t1=t1,
            method="parallel",
        ),
        instruments,
    )
    via_json = attribute_pnl_many(
        AttributionInputs(
            market_t0=_market(),
            market_t1=market_t1,
            as_of_t0=AS_OF,
            as_of_t1=t1,
            method="parallel",
        ),
        [_envelope(i) for i in instruments],
    )
    assert [a.to_json() for a in typed] == [a.to_json() for a in via_json]
    _assert_text_refused(
        lambda: attribute_pnl_many(
            AttributionInputs(
                market_t0=_market(),
                market_t1=market_t1,
                as_of_t0=AS_OF,
                as_of_t1=t1,
                method="parallel",
            ),
            [i.to_json() for i in instruments],
        )
    )


@pytest.mark.parametrize("make", [_fixed_bond, _frn], ids=["fixed", "frn"])
def test_priced_scenario_horizon_attribution_typed_equal_envelope(make: Callable[[], Bond]) -> None:
    """Most examples need curves `_market` lacks; these bonds price on it, so results are compared."""
    bond = make()
    envelope = _envelope(bond)
    roll = ScenarioSpec(
        "roll",
        [
            OperationSpec.time_roll_forward(
                "1M",
                True,
                "calendar_days",
                {"fixings": "project", "volatility": "constant_tenor", "carry": True, "hazard_rolls": []},
            )
        ],
    )
    shock = ScenarioSpec("up25", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])
    t1 = datetime.date(2024, 1, 22)
    market_t1 = _market(t1, df_5y=0.81)
    for typed, via_json in [
        (
            lambda: apply_scenario(roll, _market(), AS_OF, instruments=[bond]),
            lambda: apply_scenario(roll, _market(), AS_OF, instruments=[envelope]),
        ),
        (
            lambda: compute_horizon_return(
                bond,
                _market(),
                AS_OF,
                shock,
                controls=_PARALLEL_HORIZON,
            ),
            lambda: compute_horizon_return(
                envelope,
                _market(),
                AS_OF,
                shock,
                controls=_PARALLEL_HORIZON,
            ),
        ),
        (
            lambda: attribute_pnl(
                bond,
                AttributionInputs(
                    market_t0=_market(),
                    market_t1=market_t1,
                    as_of_t0=AS_OF,
                    as_of_t1=t1,
                    method="parallel",
                ),
            ),
            lambda: attribute_pnl(
                envelope,
                AttributionInputs(
                    market_t0=_market(),
                    market_t1=market_t1,
                    as_of_t0=AS_OF,
                    as_of_t1=t1,
                    method="parallel",
                ),
            ),
        ),
    ]:
        _assert_same(typed, via_json)
    _assert_text_refused(lambda: apply_scenario(roll, _market(), AS_OF, instruments=[bond.to_json()]))
    _assert_text_refused(
        lambda: compute_horizon_return(
            bond.to_json(),
            _market(),
            AS_OF,
            shock,
            controls=_PARALLEL_HORIZON,
        )
    )
