"""Cross-host goldens for the portfolio entry points bound in both hosts.

``finstack-quant/portfolio/tests/fixtures/host_parity.json`` holds one set of
inputs and the expected outputs. This module asserts the Python results; the
WASM facade test ``tests/facade/portfolio_parity.test.mjs`` asserts the same
file, so both hosts are pinned to the same numbers.

Regenerate the fixture (inputs and expected outputs) from the Python host with
``UPDATE_HOST_PARITY=1 uv run --no-sync pytest finstack-quant-py/tests/test_portfolio_host_parity.py``.
"""

from __future__ import annotations

from datetime import date
import json
import math
import os
from pathlib import Path
import re
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models.factor import FactorModelConfig, SensitivityMatrix
from finstack_quant.models.factor.credit import CreditFactorModel
from finstack_quant.models.factor.risk import RiskDecomposition
from finstack_quant.portfolio import (
    FactorAssignmentReport,
    FactorModel,
    Portfolio,
    PortfolioError,
    PortfolioValuation,
    Position,
    StressPnl,
    aggregate_metrics,
    allocate_weights,
    apply_scenario_and_revalue,
    attribute_portfolio_pnl,
    brinson_linked,
    build_credit_vol_report,
    scenario_pnl,
    twrr_linked,
    value_portfolio,
)
from finstack_quant.scenarios import ScenarioSpec
from finstack_quant.valuations.instruments import Bond

FIXTURE = Path(__file__).parents[2] / "finstack-quant/portfolio/tests/fixtures/host_parity.json"
AS_OF_T0 = "2025-01-15"
AS_OF_T1 = "2025-01-16"
_DECIMAL = re.compile(r"-?\d+(\.\d+)?")


def _position(index: int) -> dict[str, Any]:
    instrument_id = f"DEP-{index}"
    return {
        "position_id": f"POS-{index}",
        "entity_id": "FUND",
        "instrument_id": instrument_id,
        "instrument_spec": {
            "type": "deposit",
            "spec": {
                "id": instrument_id,
                "notional": {"amount": str(1_000_000 * (index + 1)), "currency": "USD"},
                "start_date": AS_OF_T0,
                "maturity": "2025-07-15",
                "day_count": "act_360",
                "fixed_rate": "0.04",
                "discount_curve_id": "USD-OIS",
                "attributes": {},
            },
        },
        "quantity": 1.0,
        "unit": "units",
    }


def _market_json(as_of: str, rate: float) -> dict[str, Any]:
    knots = [(year, math.exp(-rate * year)) for year in (0.0, 0.5, 1.0, 2.0)]
    market = MarketContext().insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(as_of),
            knots,
            interp="monotone_convex",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    return json.loads(market.to_json())


def _inputs() -> dict[str, Any]:
    return {
        "as_of_t0": AS_OF_T0,
        "as_of_t1": AS_OF_T1,
        "portfolio_spec": {
            "id": "HOST-PARITY",
            "as_of": AS_OF_T0,
            "base_currency": "USD",
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [_position(0), _position(1)],
        },
        "market_t0": _market_json(AS_OF_T0, 0.04),
        "market_t1": _market_json(AS_OF_T1, 0.041),
        "attribution_method": "parallel",
        "reconciliation_tolerance": 1.0e-6,
        "factor_model_config": {
            "factors": [
                {
                    "id": "usd_rates",
                    "factor_type": "rates",
                    "market_mapping": {"curve_parallel": {"curve_ids": ["USD-OIS"], "units": "rate_bp"}},
                    "description": "Parallel USD rates shift",
                }
            ],
            "covariance": {"factor_ids": ["usd_rates"], "n": 1, "data": [0.0001]},
            "matching": {
                "mapping_table": [{"dependency_filter": {}, "attribute_filter": {}, "factor_id": "usd_rates"}]
            },
            "risk_measure": "variance",
        },
        "stresses": [["usd_rates", 1.0]],
        "changes": [{"kind": "remove", "position_id": "POS-1"}],
        "scenarios": [
            {
                "id": scenario_id,
                "operations": [
                    {
                        "kind": "curve_parallel_bp",
                        "curve_kind": "discount",
                        "curve_id": "USD-OIS",
                        "discount_curve_id": None,
                        "bp": bp,
                    }
                ],
            }
            for scenario_id, bp in (("up_10bp", 10.0), ("down_15bp", -15.0))
        ],
        "allocation_spec": {
            "scheme": "inverse_volatility",
            "total_capital": "1000000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "S1", "returns": [0.01, -0.02, 0.015, 0.005]},
                {"id": "S2", "returns": [0.002, -0.001, 0.003, 0.001]},
            ],
            "sample": {
                "dates": ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04", "2025-01-05"],
                "return_basis": "daily_simple_total_return",
                "currency": "USD",
            },
        },
        "credit_model": {
            "schema": "finstack_quant.credit_factor_model/1",
            "as_of": "2024-03-29",
            "calibration_window": {"start": "2022-03-29", "end": "2024-03-29"},
            "policy": "globally_off",
            "generic_factor": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
            "hierarchy": {"levels": ["rating", "region"]},
            "panel_frequency": "monthly",
            "use_returns_or_levels": "returns",
            "bucket_weighting": "equal",
            "config": {
                "factors": [],
                "covariance": {"n": 0, "factor_ids": [], "data": []},
                "matching": {"mapping_table": []},
            },
            "issuer_betas": [],
            "anchor_state": {"pc": 0.0, "by_level": []},
            "static_correlation": {"factor_ids": [], "data": []},
            "vol_state": {"factors": {}, "idiosyncratic": {}},
            "factor_histories": None,
            "diagnostics": {
                "mode_counts": {},
                "bucket_sizes_per_level": [],
                "fold_ups": [],
                "r_squared_histogram": None,
                "tag_taxonomy": {},
            },
        },
        "brinson_periods": [
            [
                {
                    "sector": sector,
                    "portfolio_weight": wp,
                    "benchmark_weight": wb,
                    "portfolio_return": rp,
                    "benchmark_return": rb,
                }
                for sector, wp, wb, rp, rb in rows
            ]
            for rows in (
                (("Tech", 0.7, 0.5, 0.10, 0.06), ("Energy", 0.3, 0.4, 0.04, 0.05), ("Cash", 0.0, 0.1, 0.0, 0.01)),
                (("Tech", 0.6, 0.5, 0.02, 0.03), ("Energy", 0.4, 0.4, -0.01, 0.00), ("Cash", 0.0, 0.1, 0.0, 0.01)),
                (("Tech", 0.4, 0.5, -0.03, -0.02), ("Energy", 0.5, 0.4, 0.05, 0.01), ("Cash", 0.1, 0.1, 0.01, 0.01)),
            )
        ],
        "credit_decomposition": {
            "total_risk": 1.0,
            "measure": "variance",
            "factor_contributions": [
                {"factor_id": "credit::generic", "absolute_risk": 0.10, "relative_risk": 0.10, "marginal_risk": 0.0},
                {
                    "factor_id": "credit::level0::rating::IG",
                    "absolute_risk": 0.20,
                    "relative_risk": 0.20,
                    "marginal_risk": 0.0,
                },
                {
                    "factor_id": "credit::level1::rating.region::IG.EU",
                    "absolute_risk": 0.30,
                    "relative_risk": 0.30,
                    "marginal_risk": 0.0,
                },
            ],
            "residual_risk": 0.40,
            "position_factor_contributions": [
                {"position_id": "POS1", "factor_id": "credit::generic", "risk_contribution": 0.10},
                {"position_id": "POS1", "factor_id": "credit::level0::rating::IG", "risk_contribution": 0.20},
            ],
            "position_residual_contributions": [],
        },
        "twrr_returns": [0.05, 0.03, -0.02],
        "twrr_horizons": [2.0, 0.5],
    }


def _compute(inputs: dict[str, Any]) -> dict[str, Any]:
    """Every host-shared portfolio computation, as JSON-shaped values."""
    portfolio = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market_t0 = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    market_t1 = MarketContext.from_json(json.dumps(inputs["market_t1"]))
    config = FactorModelConfig.from_json(json.dumps(inputs["factor_model_config"]))
    allocation = inputs["allocation_spec"]

    attribution = attribute_portfolio_pnl(
        portfolio, market_t0, market_t1, inputs["as_of_t0"], inputs["as_of_t1"], inputs["attribution_method"]
    )
    model = FactorModel.from_config(config)
    stress = model.factor_stress(portfolio, market_t0, inputs["as_of_t0"], [tuple(pair) for pair in inputs["stresses"]])
    what_if = model.position_what_if(portfolio, market_t0, inputs["as_of_t0"], inputs["changes"])
    report = build_credit_vol_report(
        RiskDecomposition.from_json(json.dumps(inputs["credit_decomposition"])),
        CreditFactorModel.from_json(json.dumps(inputs["credit_model"])),
        by_position=True,
    )
    valuation = value_portfolio(portfolio, market_t0, metrics=["dv01"])
    metrics = aggregate_metrics(valuation)
    position_metrics = metrics.get_position_metrics("POS-1")
    return {
        "allocate_weights": json.loads(allocate_weights(allocation).to_json()),
        "scenario_pnl": [
            json.loads(item.to_json())
            for item in scenario_pnl(
                portfolio, [ScenarioSpec.from_json(json.dumps(spec)) for spec in inputs["scenarios"]], market_t0
            )
        ],
        "attribute_portfolio_pnl": json.loads(attribution.to_json()),
        "attribution_explain": attribution.explain(),
        "attribution_pct_of_total_by_bucket": attribution.pct_of_total_by_bucket(),
        "attribution_reconciliation_check": json.loads(
            attribution.reconciliation_check(inputs["reconciliation_tolerance"]).to_json()
        ),
        "factor_stress": json.loads(stress.to_json()),
        "position_what_if": json.loads(what_if.to_json()),
        "build_credit_vol_report": json.loads(report.to_json()),
        "valuation_position_value_base": valuation.get_position_value("POS-1").value_base.amount,
        "valuation_entity_value": valuation.get_entity_value("FUND").amount,
        "metrics_total_dv01": metrics.get_total("dv01"),
        "metrics_position_dv01": None if position_metrics is None else position_metrics["metrics"]["dv01"],
        "builder_spec": json.loads(_built_portfolio(inputs).to_json()),
        "brinson_linked": json.loads(brinson_linked(inputs["brinson_periods"]).to_json()),
        "twrr_linked": [
            json.loads(twrr_linked(inputs["twrr_returns"], grid).to_json()) for grid in inputs["twrr_date_grids"]
        ],
    }


def _built_portfolio(inputs: dict[str, Any]) -> Portfolio:
    """The fixture portfolio assembled through the fluent builder."""
    spec = inputs["portfolio_spec"]
    builder = Portfolio.builder(spec["id"], spec["base_currency"], spec["as_of"]).name("Desk book").entity("FUND")
    for position in spec["positions"]:
        builder = builder.position(
            Position(
                position["position_id"],
                {"schema": "finstack_quant.instrument/1", "instrument": position["instrument_spec"]},
                position["quantity"],
                entity_id=position["entity_id"],
                unit=position["unit"],
            )
        )
    return builder.tag("desk", "rates").meta("owner", {"team": "rates"}).build()


def _assert_close(actual: Any, expected: Any, path: str = "$") -> None:
    """Structural equality with a tolerance for native-vs-wasm32 float drift."""
    if isinstance(expected, str) and _DECIMAL.fullmatch(expected) and isinstance(actual, str):
        # Money amounts are decimal strings; compare them as numbers.
        assert float(actual) == pytest.approx(float(expected), rel=1e-9, abs=1e-9), path
    elif isinstance(expected, bool) or expected is None or isinstance(expected, str):
        assert actual == expected, path
    elif isinstance(expected, (int, float)):
        assert isinstance(actual, (int, float)), path
        assert actual == pytest.approx(expected, rel=1e-9, abs=1e-9), path
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), path
        for index, (left, right) in enumerate(zip(actual, expected, strict=True)):
            _assert_close(left, right, f"{path}[{index}]")
    else:
        assert isinstance(actual, dict), path
        assert sorted(actual) == sorted(expected), path
        for key in expected:
            _assert_close(actual[key], expected[key], f"{path}.{key}")


def test_python_matches_the_shared_host_parity_fixture() -> None:
    if os.environ.get("UPDATE_HOST_PARITY"):
        inputs = _inputs()
        FIXTURE.parent.mkdir(parents=True, exist_ok=True)
        FIXTURE.write_text(json.dumps({"inputs": inputs, "expected": _compute(inputs)}, indent=2) + "\n")
    fixture = json.loads(FIXTURE.read_text())
    _assert_close(_compute(fixture["inputs"]), fixture["expected"])


def test_scenario_preserves_direct_risk_and_fixed_coupon_eligibility() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    bond = Bond.fixed("BOND-1", Money(1_000_000, "USD"), 0.05, date(2024, 1, 15), date(2034, 1, 15), "none", "USD-OIS")
    book = Portfolio.builder("book", "USD", AS_OF_T0).position(Position("holding", bond, 1.0)).build()
    menu = ["dv01", "discount_margin"]
    base = value_portfolio(book, market, strict_risk=True, metrics=menu)
    scenario = ScenarioSpec.from_json(json.dumps(inputs["scenarios"][0]))
    stressed = apply_scenario_and_revalue(
        book, scenario, market, options={"strict_risk": True, "metrics": {"mode": "only", "metrics": menu}}
    ).valuation
    assert base.total_value == pytest.approx(1_071_479.7583255707, abs=0.01)
    assert stressed.total_value == pytest.approx(1_063_551.8488836857, abs=0.01)
    for valuation in (base, stressed):
        metrics = aggregate_metrics(valuation)
        assert not metrics.degraded_positions
        assert metrics.inapplicable_positions == {"discount_margin": ["holding"]}
        assert metrics.aggregated["dv01"]["basis"]["shock"] == "direct_rate"
        assert metrics.require_total("dv01") < 0
        with pytest.raises(ValueError, match="unavailable"):
            metrics.require_total("discount_margin")


def test_monetary_risk_uses_the_frozen_conversion_even_at_zero_pv() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    spec = inputs["portfolio_spec"]
    spec["positions"] = spec["positions"][:1]
    spec["positions"][0]["instrument_spec"]["spec"]["notional"]["currency"] = "EUR"
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.25)])
    market.insert_fx(fx)
    book = Portfolio.from_json(json.dumps(spec))
    valuation = value_portfolio(book, market, metrics=["dv01"])
    fx.set_quotes([("EUR", "USD", 1.10)])
    assert value_portfolio(book, market).position_values["POS-0"].fx_rate == pytest.approx(1.10)
    wire = json.loads(valuation.to_json())
    row = wire["position_values"]["POS-0"]
    assert row["fx_rate"] == 1.25
    # Isolate the conversion contract from the particular deposit price.
    for amount in (
        row["value_native"],
        row["value_base"],
        row["valuation_result"]["value"],
        wire["total_base_currency"],
        wire["by_entity"]["FUND"],
    ):
        amount["amount"] = "0"
    row["valuation_result"]["measures"]["dv01"] = 10.0
    result = aggregate_metrics(PortfolioValuation.from_json(json.dumps(wire)))
    assert result.require_total("dv01") == 12.50
    assert result.aggregated["dv01"]["currency"] == "USD"
    del row["fx_rate"]
    with pytest.raises(KeyError, match="FX conversion"):
        aggregate_metrics(PortfolioValuation.from_json(json.dumps(wire)))


def test_require_metric_and_what_if_errors_come_from_rust() -> None:
    fixture = json.loads(FIXTURE.read_text())["inputs"]
    portfolio = Portfolio.from_json(json.dumps(fixture["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(fixture["market_t0"]))
    with pytest.raises(PortfolioError):
        FactorModel.from_config(
            FactorModelConfig.from_json(json.dumps(fixture["factor_model_config"]))
        ).position_what_if(portfolio, market, fixture["as_of_t0"], [{"kind": "remove", "position_id": "NOPE"}])


def test_factor_model_handle_matches_the_shared_host_parity_fixture() -> None:
    """PORT-007: one FactorModel handle serves every engine method in Rust."""
    fixture = json.loads(FIXTURE.read_text())
    inputs, expected = fixture["inputs"], fixture["expected"]
    portfolio = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    as_of = inputs["as_of_t0"]
    stresses = [tuple(pair) for pair in inputs["stresses"]]

    config = FactorModelConfig.from_json(json.dumps(inputs["factor_model_config"]))
    model = FactorModel.from_config(config)
    typed = FactorModel.from_config(config)
    with pytest.raises(TypeError, match="FactorModelConfig"):
        FactorModel.from_config(json.dumps(inputs["factor_model_config"]))

    what_if = model.position_what_if(portfolio, market, as_of, inputs["changes"])
    _assert_close(json.loads(what_if.to_json()), expected["position_what_if"])
    stress = typed.factor_stress(portfolio, market, as_of, stresses)
    _assert_close(json.loads(stress.to_json()), expected["factor_stress"])

    decomposition = model.analyze(portfolio, market, as_of)
    _assert_close(json.loads(decomposition.to_json()), expected["position_what_if"]["before"])

    pnl = model.factor_stress_pnl(portfolio, market, as_of, stresses)
    assert isinstance(pnl, StressPnl)
    _assert_close(
        json.loads(pnl.to_json()),
        {
            "total_pnl": expected["factor_stress"]["total_pnl"],
            "position_pnl": expected["factor_stress"]["position_pnl"],
        },
    )
    assert StressPnl.from_json(pnl.to_json()).position_pnl == pnl.position_pnl
    assert list(pnl.to_pandas().columns) == ["position_id", "pnl"]
    pa = pytest.importorskip("pyarrow")
    what_if_arrow = pa.table(what_if.to_arrow())
    what_if_schema = pa.schema([
        pa.field("factor_id", pa.string(), nullable=False),
        pa.field("absolute_change", pa.float64(), nullable=False),
        pa.field("relative_change", pa.float64(), nullable=True),
    ])
    assert what_if_arrow.schema.equals(what_if_schema, check_metadata=True)
    _assert_close(what_if_arrow.to_pylist(), expected["position_what_if"]["delta"])
    pnl_arrow = pa.table(pnl.to_arrow())
    pnl_schema = pa.schema([
        pa.field("position_id", pa.string(), nullable=False),
        pa.field("pnl", pa.float64(), nullable=False),
    ])
    assert pnl_arrow.schema.equals(pnl_schema, check_metadata=True)
    assert pa.table(stress.to_arrow()).equals(pnl_arrow, check_metadata=True)

    report = model.assign_factors(portfolio, market)
    assert isinstance(report, FactorAssignmentReport)
    assert [row.position_id for row in report.assignments] == ["POS-0", "POS-1"]
    assert report.unmatched == []

    matrix = model.compute_sensitivities(portfolio, market, as_of)
    assert isinstance(matrix, SensitivityMatrix)
    assert json.loads(matrix.to_json())["position_ids"] == ["POS-0", "POS-1"]

    with pytest.raises(PortfolioError, match="Unknown factor"):
        model.factor_stress_pnl(portfolio, market, as_of, [("nope", 1.0)])
    bad = dict(inputs["factor_model_config"])
    bad["matching"] = {"mapping_table": [{"dependency_filter": {}, "attribute_filter": {}, "factor_id": "missing"}]}
    with pytest.raises(ValueError, match="missing"):
        FactorModel.from_config(FactorModelConfig.from_json(json.dumps(bad)))
    with pytest.raises(ValueError, match="invalid FactorModelConfig JSON"):
        FactorModelConfig.from_json("{")
    with pytest.raises(TypeError, match="FactorModelConfig"):
        FactorModel.from_config("{")


def test_factor_stress_inputs_share_numeric_validation() -> None:
    """The same valid, Boolean, and missing shocks behave identically across input forms."""
    pd = pytest.importorskip("pandas")
    pl = pytest.importorskip("polars")
    pa = pytest.importorskip("pyarrow")
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    portfolio = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    model = FactorModel.from_config(FactorModelConfig.from_json(json.dumps(inputs["factor_model_config"])))
    [[factor_id, shift]] = inputs["stresses"]
    as_of = inputs["as_of_t0"]
    expected = model.factor_stress_pnl(portfolio, market, as_of, [(factor_id, shift)]).to_json()
    representations = (
        lambda value: [(factor_id, value)],
        lambda value: {factor_id: value},
        lambda value: pd.Series([value], index=[factor_id]),
        lambda value: pd.DataFrame({"factor_id": [factor_id], "shift": [value]}),
        lambda value: pl.DataFrame({"factor_id": [factor_id], "shift": [value]}),
        lambda value: pa.table({"factor_id": [factor_id], "shift": [value]}),
    )
    for make_stresses in representations:
        actual = model.factor_stress_pnl(portfolio, market, as_of, make_stresses(shift))
        assert actual.to_json() == expected
        with pytest.raises(TypeError, match="numeric"):
            model.factor_stress_pnl(portfolio, market, as_of, make_stresses(True))
        with pytest.raises(PortfolioError, match="must be finite"):
            model.factor_stress_pnl(portfolio, market, as_of, make_stresses(None))


def test_typed_position_authoring_copies_portfolio_and_preserves_units() -> None:
    import pytest

    from finstack_quant.valuations.instruments import Deposit

    empty = Portfolio.builder("book", "USD", "2025-01-01").tag("desk", "rates").build()
    deposit = Deposit.example()
    position = Position("DEP-LOT", deposit, -2, unit={"notional": "USD"}, attributes={"sector": "cash"})
    loaded = Position.from_json(position.to_json())
    assert (loaded.position_id, loaded.instrument_id, loaded.quantity) == ("DEP-LOT", deposit.id, -2)
    assert loaded.unit == {"notional": "USD"}
    assert loaded.attributes == {"sector": "cash"}
    book = empty.with_position(loaded)
    assert not empty.positions
    assert book.positions[0].to_json() == loaded.to_json()
    assert book.tags == empty.tags
    extra = Position("DEP-LOT-2", deposit, 1)
    assert book.to_builder().position(extra).build().position_ids == ["DEP-LOT", "DEP-LOT-2"]
    with pytest.raises(PortfolioError, match="Duplicate position ID"):
        book.with_position(loaded)


def test_position_instrument_reads_back_every_instrument_type() -> None:
    """A position returns what it holds, in the form its constructor takes."""
    from finstack_quant.valuations import instruments, schema as valuations_schema
    from finstack_quant.valuations.instruments import validate_instrument_json

    classes: dict[str, str] = {}
    envelopes: list[str] = []
    for instrument_type in valuations_schema.instrument_types():
        envelope = json.loads(valuations_schema.get(f"{instrument_type}.schema.json"))["examples"][0]
        canonical = validate_instrument_json(envelope)
        position = Position("P", envelope, 1.0)
        held = position.instrument

        if isinstance(held, dict):
            # A registered type with no typed class comes back as its canonical envelope.
            assert held == json.loads(canonical)
            envelopes.append(instrument_type)
        else:
            assert held.to_json() == canonical
            classes[instrument_type] = type(held).__name__
        # Either form rebuilds the same holding.
        assert Position("P", held, 1.0).to_json() == position.to_json()

    # One class per typed instrument type, and only the DCF travels as an envelope.
    assert envelopes == ["discounted_cash_flow"]
    assert len(set(classes.values())) == len(classes)
    # Every class that has a builder is reached, and nothing outside the public classes is returned.
    with_builder = {
        name
        for name in instruments.__all__
        if isinstance(getattr(instruments, name), type) and hasattr(getattr(instruments, name), "to_builder")
    }
    assert with_builder <= set(classes.values()) <= set(instruments.__all__) | {"CompositeInstrument"}


def test_position_instrument_is_a_copy_whatever_built_the_position() -> None:
    from finstack_quant.valuations.instruments import Deposit

    deposit = Deposit.example()
    typed_built = Position("DEP-LOT", deposit, 2.0)
    dict_built = Position("DEP-LOT", json.loads(deposit.to_json()), 2.0)
    loaded = Position.from_json(typed_built.to_json())

    for position in (typed_built, dict_built, loaded):
        held = position.instrument
        assert type(held) is Deposit
        assert held.to_json() == deposit.to_json()
        assert position.instrument is not held

    book = Portfolio.builder("book", "USD", "2025-01-15").position(typed_built).build()
    assert [type(position.instrument) for position in book.positions] == [Deposit]
