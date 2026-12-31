"""Composite typed twins, structured-credit value objects, and market conventions.

Covers the binding-parity fixes for the composite instrument surface
(typed ``execution_trades`` + JSON twin, date-like rebalance rules, dict
observations), the structured-credit value objects (``to_json`` /
``from_json`` / pickle / getters, dict inputs), ``KeyError`` for unknown
tranches, and the read-only ``ConventionRegistry``.
"""

from __future__ import annotations

import datetime as dt
import json
import pickle

import pandas as pd
import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DiscountCurve, MarketContext, ScalarTimeSeries
from finstack_quant.core.money import Money
from finstack_quant.valuations.composite import (
    CompositeInstrument,
    CompositeLegSpec,
    CompositeSpec,
    RebalanceRule,
    WeightingMethod,
    history,
    history_from_spec,
)
from finstack_quant.valuations.instruments import (
    AssetPool,
    RepLine,
    StructuredCredit,
    StructuredCreditTranche,
    Tranche,
    TrancheStructure,
    tranche_metrics,
    tranche_scenario_table,
)
from finstack_quant.valuations.market import (
    CdsConventionSpec,
    ConventionRegistry,
    RateIndexConventions,
)
from tests.tests_typed_helpers import canonical_structured_credit_json, projection_curve


def _equity_envelope(instrument_id: str, price: float) -> dict:
    return {
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "equity",
            "spec": {
                "id": instrument_id,
                "ticker": instrument_id,
                "currency": "USD",
                "quantity": 1.0,
                "quoted_spot": price,
                "spot_id": None,
                "div_yield_id": None,
                "discrete_dividends": [],
                "discount_curve_id": "USD",
                "attributes": {},
            },
        },
    }


def _fixed_spec() -> CompositeSpec:
    return CompositeSpec(
        "A-B",
        "USD",
        Money(100.0, Currency("USD")),
        [
            CompositeLegSpec("A", _equity_envelope("A", 100.0), 1.0),
            CompositeLegSpec("B", _equity_envelope("B", 90.0), -1.0),
        ],
        WeightingMethod.fixed_quantity(),
        RebalanceRule.manual(),
    )


# --------------------------------------------------------------------------- composite


def test_execution_trades_typed_and_dataframe() -> None:
    resolved = _fixed_spec().initialize(MarketContext(), dt.date(2025, 1, 1)).instrument
    typed = resolved.execution_trades()
    assert [t["quantity_delta"] for t in typed] == [1.0, -1.0]
    frame = resolved.execution_trades_table().to_pandas()
    assert isinstance(frame, pd.DataFrame)
    assert list(frame.columns) == ["instrument_id", "instrument_type", "quantity_delta"]
    assert list(frame["quantity_delta"]) == [1.0, -1.0]


def test_rebalance_result_exposes_typed_trades() -> None:
    result = _fixed_spec().initialize(MarketContext(), dt.date(2025, 1, 1))
    assert result.trades == json.loads(result.to_json())["trades"]
    assert list(result.to_pandas()["instrument_id"]) == ["A", "B"]
    assert result.to_arrow().num_rows == 2
    assert result.to_polars().height == 2


def test_rebalance_rule_accepts_date_objects_and_strings() -> None:
    via_dates = RebalanceRule.dates([dt.date(2025, 1, 31), pd.Timestamp("2025-02-28"), "2025-03-31"])
    via_strings = RebalanceRule.dates(["2025-01-31", "2025-02-28", "2025-03-31"])
    assert via_dates.to_json() == via_strings.to_json()
    calendar = RebalanceRule.calendar(dt.date(2025, 1, 1), "1M", "weekends_only", "following", "2026-01-01")
    assert (
        calendar.to_json()
        == RebalanceRule.calendar("2025-01-01", "1M", "weekends_only", "following", dt.date(2026, 1, 1)).to_json()
    )
    assert repr(RebalanceRule.manual()) == 'RebalanceRule(kind="manual")'
    with pytest.raises(ValueError, match=r"strictly increasing"):
        RebalanceRule.dates(["2025-02-28", "2025-01-31"])


def test_history_engine_accepts_observation_lists() -> None:
    state = json.loads(MarketContext().to_json())
    observations = [{"date": "2025-01-01", "state": state}, {"date": "2025-01-02", "state": state}]
    via_list = history_from_spec(_fixed_spec(), observations)
    via_json = history_from_spec(_fixed_spec(), json.loads(json.dumps(observations)))
    assert via_list.to_json() == via_json.to_json()
    with pytest.raises(ValueError, match="invalid composite observations: invalid type: string"):
        history_from_spec(_fixed_spec(), json.dumps(observations))
    assert via_list.dates == ["2025-01-01", "2025-01-02"]
    assert list(via_list.to_pandas()["return_index"]) == [100.0, 100.0]
    assert via_list.to_arrow().num_rows == 2
    resolved = _fixed_spec().initialize(MarketContext(), dt.date(2025, 1, 1)).instrument
    assert len(history(resolved, observations)) == 2


def test_composite_reprs_and_spec_getters() -> None:
    spec = _fixed_spec()
    assert repr(spec).startswith("CompositeSpec(id='A-B', reporting_currency='USD', capital=100")
    assert spec.capital == Money(100.0, Currency("USD"))
    assert [leg.instrument_id for leg in spec.legs] == ["A", "B"]
    assert repr(spec.weighting_method) == 'WeightingMethod(kind="fixed_quantity")'
    assert repr(spec.rebalance_rule) == 'RebalanceRule(kind="manual")'
    leg = spec.legs[0]
    assert repr(leg) == "CompositeLegSpec(instrument_id='A', instrument_type='equity', score=1)"
    assert leg.instrument_dict()["instrument"] == json.loads(leg.to_json())["instrument"]
    resolved = spec.initialize(MarketContext(), dt.date(2025, 1, 1)).instrument
    assert repr(resolved) == "CompositeInstrument(id='A-B', effective_date='2025-01-01', legs=2)"
    assert repr(resolved.state) == "CompositeState(effective_date='2025-01-01', legs=2)"
    assert isinstance(CompositeInstrument.from_json(resolved.to_json()), CompositeInstrument)


def test_builderless_instruments_preserve_canonical_envelopes() -> None:
    composite = _fixed_spec().initialize(MarketContext(), dt.date(2025, 1, 1)).instrument
    note = StructuredCreditTranche.example()
    for instrument, tag in ((composite, "composite"), (note, "structured_credit_tranche")):
        wire = instrument.to_json()
        payload = json.loads(wire)
        assert payload["schema"] == "finstack_quant.instrument/1"
        assert payload["instrument"]["type"] == tag
        assert instrument.to_dict() == payload["instrument"]["spec"]
        assert type(instrument).from_json(wire).to_json() == wire
        assert pickle.loads(pickle.dumps(instrument)).to_json() == wire  # noqa: S301
        assert not hasattr(instrument, "builder")
        assert not hasattr(instrument, "to_builder")

    with pytest.raises(ValueError, match="expected instrument type `composite`"):
        CompositeInstrument.from_json(note.to_json())
    with pytest.raises(ValueError, match="expected instrument type `structured_credit_tranche`"):
        StructuredCreditTranche.from_json(composite.to_json())
    assert composite.default_model == "discounting"
    assert composite.attributes.tags == []
    assert composite.market_dependencies()["curves"]["discount_curves"] == ["USD"]


@pytest.mark.parametrize("kind", ["state", "rebalance", "exposure", "leg", "weighting", "rebalance_rule", "spec"])
def test_composite_wire_methods_preserve_bytes_errors_and_pickle(kind: str) -> None:
    spec = _fixed_spec()
    market = MarketContext()
    as_of = dt.date(2025, 1, 1)
    result = spec.initialize(market, as_of)
    values = {
        "state": result.instrument.state,
        "rebalance": result,
        "exposure": result.instrument.primitive_exposures(market, as_of),
        "leg": spec.legs[0],
        "weighting": spec.weighting_method,
        "rebalance_rule": spec.rebalance_rule,
        "spec": spec,
    }
    value = values[kind]
    cls = type(value)
    wire = value.to_json()
    assert cls.from_json(wire).to_json() == wire
    assert pickle.loads(pickle.dumps(value)).to_json() == wire  # noqa: S301
    with pytest.raises(ValueError, match=f"invalid {cls.__name__} JSON") as error:
        cls.from_json("{")
    assert str(error.value) == (
        f"Validation error: invalid {cls.__name__} JSON: JSON parse error at line 1, column 1: "
        "EOF while parsing an object at line 1 column 1"
    )
    if kind == "weighting":
        assert wire == '{"kind":"fixed_quantity"}'


def test_validated_composite_wire_methods_reject_invalid_deserialized_values() -> None:
    with pytest.raises(ValueError, match="composite rebalance dates must be strictly increasing"):
        RebalanceRule.from_json('{"kind":"dates","dates":["2025-02-28","2025-01-31"]}')
    wire = json.loads(_fixed_spec().to_json())
    wire["legs"] = []
    with pytest.raises(ValueError, match="requires at least two legs"):
        CompositeSpec.from_json(json.dumps(wire))


# --------------------------------------------------------------------------- structured credit


def _tranche(id_: str, attach: float, detach: float, seniority: str, balance: float) -> Tranche:
    return (
        Tranche
        .builder()
        .id(id_)
        .attach_pct(attach)
        .detach_pct(detach)
        .seniority(seniority)
        .balance(Money(balance, Currency("USD")))
        .coupon({"fixed": {"rate": "0.05"}})
        .maturity("2031-01-15")
        .build()
    )


def test_tranche_value_object_contract() -> None:
    tranche = _tranche("A", 10.0, 100.0, "senior", 90.0)
    assert tranche.id == "A"
    assert tranche.attach_pct == 10.0
    assert tranche.maturity == dt.date(2031, 1, 15)
    assert tranche.original_balance == Money(90.0, Currency("USD"))
    assert isinstance(tranche.coupon, dict)
    assert tranche.pik_enabled is False
    restored = Tranche.from_json(tranche.to_json())
    assert restored.to_json() == tranche.to_json()
    assert pickle.loads(pickle.dumps(tranche)).to_json() == tranche.to_json()  # noqa: S301
    assert repr(tranche).startswith("Tranche(id='A', seniority=")
    assert "pik_enabled=False" in repr(tranche)
    builder = Tranche.builder().attach_pct(0.0)
    assert repr(builder) == "TrancheBuilder(consumed=False)"


def test_tranche_coupon_uses_tagged_rate_terms() -> None:
    assert _tranche("A", 0.0, 100.0, "senior", 100.0).coupon == {"fixed": {"rate": "0.05"}}
    with pytest.raises(TypeError):
        Tranche.builder().coupon(0.05)
    with pytest.raises(ValueError, match="coupon"):
        Tranche.builder().coupon({"unknown": {}})


def test_tranche_wire_requires_positive_balance_and_paired_points() -> None:
    wire = json.loads(_tranche("A", 0.0, 100.0, "senior", 100.0).to_json())
    balance = wire["original_balance"]
    for amount in ("0", "-100"):
        invalid = {**wire, "original_balance": {**balance, "amount": amount}}
        with pytest.raises(ValueError, match="original_balance must be positive"):
            Tranche.from_json(json.dumps(invalid))
        with pytest.raises(ValueError, match="original_balance must be positive"):
            TrancheStructure.from_json(json.dumps({"tranches": [invalid]}))

    del wire["detach_pct"]
    with pytest.raises(ValueError, match="must be set together"):
        Tranche.from_json(json.dumps(wire))
    del wire["attach_pct"]
    structure = TrancheStructure([Tranche.from_json(json.dumps(wire))])
    assert structure.tranches[0].attach_pct == 0.0
    assert structure.tranches[0].detach_pct == 100.0


def test_tranche_structure_rep_line_and_asset_pool_contracts() -> None:
    structure = TrancheStructure([_tranche("A", 10.0, 100.0, "senior", 90.0), _tranche("E", 0.0, 10.0, "equity", 10.0)])
    assert [t.id for t in structure.tranches] == ["A", "E"]
    assert structure.total_size == Money(100.0, Currency("USD"))
    assert TrancheStructure.from_json(structure.to_json()).to_json() == structure.to_json()
    assert pickle.loads(pickle.dumps(structure)).to_json() == structure.to_json()  # noqa: S301

    line = RepLine(
        id="LINE-1",
        balance=Money(80.0, Currency("USD")),
        rate=0.07,
        maturity="2031-01-15",
        seasoning_months=12,
        day_count=DayCount.ACT_360,
        asset_type={"type": "first_lien_loan"},
        spread_bp=150.0,
    )
    assert line.maturity == dt.date(2031, 1, 15)
    assert line.spread_bp == 150.0
    assert line.balance == Money(80.0, Currency("USD"))
    assert RepLine.from_json(line.to_json()).to_json() == line.to_json()
    assert pickle.loads(pickle.dumps(line)).to_json() == line.to_json()  # noqa: S301
    assert repr(line).startswith("RepLine(id='LINE-1', balance=80")

    pool = AssetPool("POOL-1", "abs", "USD").with_rep_lines([line])
    assert pool.currency == "USD"
    assert pool.deal_type == "abs"
    assert [rl.id for rl in pool.rep_lines] == ["LINE-1"]
    assert pool.cumulative_defaults == Money(0.0, Currency("USD"))
    assert AssetPool.from_json(pool.to_json()).to_json() == pool.to_json()
    assert pickle.loads(pickle.dumps(pool)).to_json() == pool.to_json()  # noqa: S301
    assert pool.with_assets([]).assets == []
    assert pool.assets == []
    assert pool.with_assets(()).to_json() == pool.with_assets([]).to_json()


def _market() -> MarketContext:
    as_of = dt.date(2024, 1, 1)
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        .insert(projection_curve("SOFR-3M", as_of, [(10.0, 0.04)]))
    )
    market.insert_series(ScalarTimeSeries("FIXING:SOFR-3M", [(dt.date(2023, 12, 28), 0.04)], "step", "error"))
    return market


def test_structured_credit_getters_and_dict_inputs() -> None:
    deal = StructuredCredit.from_json(canonical_structured_credit_json())
    assert deal.deal_type in {"clo", "cbo", "abs", "rmbs", "cmbs", "auto", "card"}
    assert isinstance(deal.pool, AssetPool)
    assert isinstance(deal.tranches, TrancheStructure)
    assert isinstance(deal.closing_date, dt.date)
    assert isinstance(deal.maturity, dt.date)
    assert deal.to_dict()["id"] == deal.id
    rebuilt = (
        StructuredCredit
        .builder()
        .id(deal.id)
        .deal_type(deal.deal_type)
        .pool(deal.pool)
        .tranches(deal.tranches)
        .closing_date(deal.closing_date.isoformat())
        .first_payment_date(deal.first_payment_date)
        .maturity(deal.maturity)
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .discount_curve_id(deal.discount_curve_id)
        .credit_model(deal.credit_model)
        .build()
    )
    assert deal.market_conditions is None
    assert rebuilt.id == deal.id
    assert "consumed=" in repr(StructuredCredit.builder())


def test_unknown_tranche_raises_key_error_and_grid_accepts_dict() -> None:
    deal = StructuredCredit.from_json(canonical_structured_credit_json())
    with pytest.raises(KeyError):
        tranche_metrics(deal, "NOPE", _market(), "2024-01-01")
    tranche_id = deal.tranches.tranches[0].id
    grid = {"cprs": [0.10], "cdrs": [0.02], "severities": [0.40]}
    via_dict = tranche_scenario_table(deal, tranche_id, _market(), "2024-01-01", grid)
    via_json = tranche_scenario_table(
        instrument=deal, tranche_id=tranche_id, market=_market(), as_of="2024-01-01", grid=json.loads(json.dumps(grid))
    )
    assert via_dict.to_json() == via_json.to_json()
    with pytest.raises(ValueError, match="invalid type: string"):
        tranche_scenario_table(deal, tranche_id, _market(), "2024-01-01", json.dumps(grid))
    assert via_dict._repr_html_() == via_dict.to_arrow()._repr_html_()


# --------------------------------------------------------------------------- market conventions


def test_convention_registry_lookups_return_typed_records() -> None:
    registry = ConventionRegistry()
    sofr = registry.require_rate_index("USD-SOFR")
    assert isinstance(sofr, RateIndexConventions)
    assert sofr.currency == "USD"
    assert sofr.default_reset_lag_days >= 0
    assert sofr.day_count == "act_360"
    assert RateIndexConventions.from_json(sofr.to_json()) == sofr
    assert pickle.loads(pickle.dumps(sofr)) == sofr  # noqa: S301
    assert repr(sofr).startswith("RateIndexConventions(currency='USD'")
    assert isinstance(sofr.ois_compounding, dict)
    assert sofr.tenor is None

    euribor = registry.require_rate_index("EUR-EURIBOR-3M")
    assert euribor.tenor == "3M"
    assert euribor.ois_compounding is None

    cds = registry.resolve_cds("USD", "cr14")
    assert isinstance(cds, CdsConventionSpec)
    assert cds.family == "isda_na"
    assert cds.frequency == "3M"
    assert registry.primary_cds_family("USD") == "isda_na"
    assert registry.primary_cds_family("EUR") == "isda_eu"

    assert registry.require_swaption("USD").float_leg_index
    assert registry.require_inflation_swap("USD-CPI").inflation_lag
    sr3 = registry.require_ir_future("CME:SR3")
    assert sr3.index_id == "USD-SOFR"
    assert sr3.face_value > 0
    assert isinstance(sr3.compounding, dict)
    euribor_fut = registry.require_ir_future("ICE:ER")
    assert euribor_fut.compounding == "simple"
    xccy = registry.require_xccy("EUR/USD-XCCY")
    assert {xccy.base_currency, xccy.quote_currency} == {"EUR", "USD"}
    assert xccy.notional_exchange == {"mtm_resetting": {"resetting_side": "leg2"}}
    assert xccy.payment_lag_days == 2


def test_convention_registry_errors() -> None:
    registry = ConventionRegistry()
    with pytest.raises(KeyError):
        registry.require_rate_index("NOPE")
    with pytest.raises(KeyError):
        registry.require_xccy("NOPE")
    with pytest.raises(ValueError, match=r"CDS doc clause"):
        registry.resolve_cds("USD", "snac")
    with pytest.raises(ValueError, match=r'Invalid currency code "XXX"'):
        registry.primary_cds_family("XXX")
