"""Cross-host fixtures for the portfolio entry points bound in both hosts.

``finstack-quant/portfolio/tests/fixtures/host_parity.json`` holds one set of
inputs and the expected outputs. This module asserts the Python results; the
WASM facade test ``tests/facade/portfolio_parity.test.mjs`` asserts the same
file, so both hosts are pinned to the same numbers.

These historical pins detect serialization and dispatch drift. Independent
allocation, credit and linked-return cases live in the corresponding owner suites.
"""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.core.market_data import FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models.factor import FactorModelConfig, SensitivityMatrix
from finstack_quant.models.factor.credit import CreditFactorModel
from finstack_quant.models.factor.risk import RiskDecomposition
from finstack_quant.portfolio import (
    CreditVolReport,
    FactorAssignmentReport,
    FactorModel,
    Portfolio,
    PortfolioError,
    PortfolioValuation,
    Position,
    ScenarioPnl,
    ScenarioPnlBatchItem,
    StressPnl,
    aggregate_metrics,
    allocate_weights,
    apply_scenario_and_revalue,
    attribute_portfolio_pnl,
    brinson_linked,
    build_credit_vol_report,
    historical_risk_source,
    scenario_pnl,
    twrr_linked,
    value_portfolio,
)
from finstack_quant.scenarios import ScenarioSpec
from tests._bond_factory import make_fixed_bond

FIXTURE = Path(__file__).parents[2] / "finstack-quant/portfolio/tests/fixtures/host_parity.json"
AS_OF_T0 = "2025-01-15"
AS_OF_T1 = "2025-01-16"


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
    if isinstance(expected, (str, bool, int)) or expected is None or expected == 0.0:
        assert actual == expected, path
    elif isinstance(expected, float):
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
    fixture = json.loads(FIXTURE.read_text())
    _assert_close(_compute(fixture["inputs"]), fixture["expected"])


def test_credit_vol_report_restore_requires_complete_levels() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    report = build_credit_vol_report(
        RiskDecomposition.from_json(json.dumps(inputs["credit_decomposition"])),
        CreditFactorModel.from_json(json.dumps(inputs["credit_model"])),
        by_position=False,
    )
    restored = CreditVolReport.from_json(report.to_json())
    assert restored.by_position is None
    assert restored.total == 1.0
    assert restored.generic == 0.1
    assert [(row.level_name, row.total) for row in restored.by_level] == [("rating", 0.2), ("region", 0.3)]
    assert restored.by_level[1].by_bucket == {"IG.EU": 0.3}
    assert restored.idiosyncratic_total == 0.4

    # Omitting the region allocation leaves only 0.70 USD² of the 1.00 USD² total.
    incomplete = json.loads(report.to_json())
    incomplete["by_level"].pop()
    with pytest.raises(ValueError, match="credit portfolio risk"):
        CreditVolReport.from_json(json.dumps(incomplete))


def test_scenario_preserves_direct_risk_and_fixed_coupon_eligibility() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    bond = make_fixed_bond(
        "BOND-1", Money(1_000_000, "USD"), 0.05, date(2024, 1, 15), date(2034, 1, 15), "none", "USD-OIS"
    )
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

    systematic = model.analyze_systematic(portfolio, market, as_of)
    _assert_close(json.loads(systematic.to_json()), expected["position_what_if"]["before"])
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
    for assignment in report.assignments:
        assert assignment.evidence == [
            (
                {"curve": {"id": "USD-OIS", "curve_type": "discount"}},
                {"cascade": [], "selection": {"mapping_table": {"rule": 0, "overlaps": []}}},
            )
        ]

    matrix = model.compute_sensitivities(portfolio, market, as_of)
    assert isinstance(matrix, SensitivityMatrix)
    assert json.loads(matrix.to_json())["position_ids"] == ["POS-0", "POS-1"]
    assert json.loads(matrix.to_json())["sensitivity_units"] == ["rates_bp"]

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


def test_scenario_batch_checks_marks_and_common_opening() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    book = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    scenarios = [ScenarioSpec.from_json(json.dumps(spec)) for spec in inputs["scenarios"]]
    batch = scenario_pnl(book, scenarios, market)
    evidence = batch[0].reconciliation
    assert evidence["opening_date"] == "2025-01-15"
    assert evidence["stressed_date"] == "2025-01-15"
    assert [row["position_id"] for row in evidence["holdings"]] == ["POS-0", "POS-1"]
    assert [row["instrument_id"] for row in evidence["holdings"]] == ["DEP-0", "DEP-1"]

    missing = json.loads(batch[0].to_json())
    del missing["reconciliation"]
    with pytest.raises(ValueError, match="reconciliation"):
        ScenarioPnlBatchItem.from_json(json.dumps(missing))
    for path, replacement, reason in [
        (("pnl", "base_value", "amount"), "0", "NAV"),
        (("pnl", "total", "currency"), "EUR", "currency disagrees"),
        (("pnl", "by_position", "POS-0", "amount"), "0", "endpoint marks"),
        (("reconciliation", "holdings", 0, "opening", "value_native", "amount"), "0", "signed native mark"),
        (("reconciliation", "holdings", 1, "stressed", "value_base", "amount"), "0", "translated mark"),
        (("reconciliation", "holdings", 0, "scale"), "3", "signed native mark"),
        (("reconciliation", "holdings", 0, "position_id"), "POS-1", "position identity"),
        (("reconciliation", "difference", "amount"), "1", "difference"),
        (("reconciliation", "stressed_date"), "2025-01-16", "dates disagree"),
    ]:
        doc = json.loads(batch[0].to_json())
        parent = doc
        for key in path[:-1]:
            parent = parent[key]
        parent[path[-1]] = replacement
        with pytest.raises(ValueError, match=reason):
            ScenarioPnlBatchItem.from_json(json.dumps(doc))

    standalone = json.loads(batch[0].pnl.to_json())
    standalone["base_value"]["currency"] = "EUR"
    with pytest.raises(ValueError, match=r"(?i)currency"):
        ScenarioPnl.from_json(json.dumps(standalone))
    with pytest.raises(PortfolioError, match="position identifiers must be unique"):
        historical_risk_source(batch, ["POS-0", "POS-0"])

    inputs["portfolio_spec"]["positions"][0]["quantity"] = 3.0
    resized = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    [other] = scenario_pnl(resized, [scenarios[1]], market)
    with pytest.raises(PortfolioError, match=r"(?i)opening"):
        historical_risk_source([batch[0], other], ["POS-0", "POS-1"])


def test_scenario_holdings_survive_javascript_integer_key_enumeration() -> None:
    inputs = json.loads(FIXTURE.read_text())["inputs"]
    inputs["portfolio_spec"]["positions"][0]["position_id"] = "10"
    inputs["portfolio_spec"]["positions"][1]["position_id"] = "2"
    book = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    scenarios = [ScenarioSpec.from_json(json.dumps(spec)) for spec in inputs["scenarios"]]
    restored = []
    for item in scenario_pnl(book, scenarios, market):
        assert [row["position_id"] for row in item.reconciliation["holdings"]] == ["10", "2"]
        doc = json.loads(item.to_json())
        # Native JavaScript object enumeration puts "2" before "10".
        marks = doc["pnl"]["by_position"]
        doc["pnl"]["by_position"] = {"2": marks["2"], "10": marks["10"]}
        restored.append(ScenarioPnlBatchItem.from_json(json.dumps(doc)))
    source = historical_risk_source(restored, ["10", "2"])
    first, second = json.loads(source.to_json())["pnls"]
    # SCENARIOS-014's independently derived 181-day deposit amounts.
    # USD 1e-12 allows at most five binary64 spacings near USD 1,488.
    assert first == pytest.approx([-495.80512634664626, 744.1688388477864], abs=1e-12)
    assert second == pytest.approx([-991.6102526932925, 1488.337677695573], abs=1e-12)


def test_native_hazard_profiles_distinguish_cds_quote_replay() -> None:
    from finstack_quant.core.market_data import HazardCurve
    from finstack_quant.models.factor import FactorDefinition, MarketMapping
    from finstack_quant.portfolio import compute_pnl_profiles

    inputs = json.loads(FIXTURE.read_text())["inputs"]
    book = Portfolio.from_json(json.dumps(inputs["portfolio_spec"]))
    market = MarketContext.from_json(json.dumps(inputs["market_t0"]))
    day = inputs["as_of_t0"]
    market.insert(HazardCurve.flat("ACME-CDS", day, 0.02, 0.4, "act_365f"))
    native = FactorDefinition("hazard", "credit", MarketMapping.curve_parallel(["ACME-CDS"], "rate_bp"))
    profile = compute_pnl_profiles(book, [native], market, day, bump_config={"credit_bp": 1.0}, n_points=3)[0]
    assert profile.coordinate == "hazard_bp"
    # The USD deposits depend only on their discount curve.
    assert profile.position_pnls == [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]
    spread = FactorDefinition("spread", "credit", MarketMapping.credit_spread(["ACME-CDS"]))
    assert spread.market_mapping.kind == "credit_spread"
    with pytest.raises(PortfolioError, match="calibration recipe"):
        compute_pnl_profiles(book, [spread], market, day, bump_config={"credit_bp": 1.0}, n_points=3)
