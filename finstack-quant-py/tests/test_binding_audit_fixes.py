"""Regression tests for the 2026-08 binding-audit fixes.

Covers strict metric-name parsing, core validation taxonomy for liquidity
entry points, the ``measure`` getter wire form, ``OptimizationStatus``
equality, residual-contribution parity on ``decompose_factors``, new
result fields (``specific_return``, ``degraded_positions``,
``unaggregated_metrics``), non-finite risk-budget utilization, and the
``Portfolio.validate_materialization`` twin.
"""

from __future__ import annotations

from datetime import date
import json
import math

import pytest

from finstack_quant.attribution import ReturnContributionResult
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.models.factor.risk import decompose_factors, evaluate_risk_budget
from finstack_quant.models.liquidity import lvar_bangia
from finstack_quant.portfolio import (
    OptimizationStatus,
    PerPositionMetric,
    Portfolio,
    PortfolioMetrics,
    compute_factor_sensitivities,
    value_portfolio,
)

AS_OF = "2025-01-15"


def _portfolio_json() -> str:
    return json.dumps({
        "id": "AUDIT-FIXES",
        "as_of": AS_OF,
        "base_currency": "USD",
        "entities": {"FUND": {"id": "FUND"}},
        "positions": [
            {
                "position_id": "USD-POS",
                "entity_id": "FUND",
                "instrument_id": "USD-DEP",
                "instrument_spec": {
                    "type": "deposit",
                    "spec": {
                        "id": "USD-DEP",
                        "notional": {"amount": "1000000", "currency": "USD"},
                        "start_date": AS_OF,
                        "maturity": "2025-07-15",
                        "day_count": "act_360",
                        "business_day_convention": "modified_following",
                        "fixed_rate": "0.04",
                        "discount_curve_id": "USD-OIS",
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    })


def _market() -> MarketContext:
    market = MarketContext()
    market.insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(AS_OF),
            [(0.0, 1.0), (0.5, 0.98), (1.0, 0.95)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return market


# M3: strict metric parsing in value_portfolio


def test_value_portfolio_rejects_unknown_metric_name() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())
    market = _market()

    with pytest.raises(ValueError, match="dv011"):
        value_portfolio(portfolio, market, metrics=["dv011"])


# S12 (F391): the portfolio metric menu resolves names like price_instrument


def test_value_portfolio_accepts_every_listed_standard_metric() -> None:
    from finstack_quant.valuations.instruments import list_standard_metrics

    portfolio = Portfolio.from_json(_portfolio_json())
    listed = list_standard_metrics()
    # A registry-only id (not a standard ``MetricId``) used to be rejected here
    # while ``price_instrument`` accepted it.
    assert "available_capacity" in listed
    for name in listed:
        value_portfolio(portfolio, _market(), strict_risk=False, metrics=[name])


# S12 (F204): omitted boolean options resolve against the Rust defaults


def test_value_portfolio_strict_risk_defaults_to_rust_options() -> None:
    portfolio = Portfolio.from_json(_portfolio_json())

    def outcome(**kwargs: object) -> tuple[object, ...]:
        wire = json.loads(value_portfolio(portfolio, _market(), **kwargs).to_json())
        measures = wire["position_values"]["USD-POS"]["valuation_result"]["measures"]
        return (wire["total_base_currency"], wire.get("degraded_positions", []), measures)

    default = outcome()
    assert outcome(strict_risk=None) == default
    assert outcome(strict_risk=True) == default


# S12 (F203): replay_portfolio takes one canonical ReplayConfig


def test_replay_portfolio_requires_the_canonical_config() -> None:
    from finstack_quant.portfolio import replay_portfolio

    portfolio = Portfolio.from_json(_portfolio_json())
    with pytest.raises(TypeError):
        replay_portfolio(portfolio, [])  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        replay_portfolio(portfolio, [], mode="pv_only")  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="missing field `mode`"):
        replay_portfolio(portfolio, [], {})


# M4: strict metric parsing in PerPositionMetric.metric


def test_per_position_metric_rejects_unknown_metric_name() -> None:
    with pytest.raises(ValueError, match="dvo1"):
        PerPositionMetric.metric("dvo1")


def test_per_position_metric_accepts_standard_and_custom_paths() -> None:
    assert PerPositionMetric.metric("dv01").kind == "metric"
    assert PerPositionMetric.custom_key("my_measure").kind == "custom_key"


# M5: measure getter returns the canonical serde form (a string for unit
# variants), the same value as to_json() and the WASM decomposeFactors


def _variance_decomposition():  # noqa: ANN202
    book = Portfolio.builder("book", "USD", AS_OF).build()
    matrix = compute_factor_sensitivities(book, [], MarketContext(), AS_OF)
    return decompose_factors(
        matrix,
        {"factor_ids": [], "n": 0, "data": []},
        "variance",
        {"reporting_currency": "USD", "horizon_years": 1.0, "sensitivity_units": [], "covariance_units": []},
    )


def test_decompose_factors_measure_is_canonical_serde_form() -> None:
    decomp = _variance_decomposition()
    assert decomp.measure.kind == "variance"
    assert json.loads(decomp.to_json())["measure"] == json.loads(decomp.measure.to_json())


# MD5: position_residual_contributions exposed on RiskDecomposition


def test_decompose_factors_exposes_position_residual_contributions() -> None:
    decomp = _variance_decomposition()
    assert decomp.position_residual_contributions == []


# MD9: models liquidity errors use the canonical validation taxonomy


def test_lvar_bangia_validation_failure_is_value_error() -> None:
    with pytest.raises(ValueError, match="stressed_spread"):
        lvar_bangia(-100.0, 1_000_000.0, -0.01)


# MD10: OptimizationStatus equality and hashing


def test_optimization_status_equality_and_hash() -> None:
    optimal, same_optimal = OptimizationStatus.optimal(), OptimizationStatus.optimal()
    assert optimal == same_optimal
    assert hash(optimal) == hash(same_optimal)
    assert optimal != OptimizationStatus.unbounded()
    infeasible, same_infeasible = OptimizationStatus.infeasible(), OptimizationStatus.infeasible()
    assert infeasible == same_infeasible
    assert hash(infeasible) == hash(same_infeasible)
    assert infeasible != OptimizationStatus.error("b")


# MD11: Portfolio.validate_materialization Python twin


def _empty_bundle() -> dict[str, object]:
    return {
        "schema": "finstack_quant.portfolio_materialization/1",
        "portfolio": {
            "id": "AUDIT-EMPTY",
            "as_of": AS_OF,
            "base_currency": "USD",
            "entities": {},
        },
        "instruments": [],
        "positions": [],
    }


def test_validate_materialization_returns_report_for_valid_bundle() -> None:
    report = Portfolio.validate_materialization(json.dumps(_empty_bundle()))
    assert report.positions == 0
    assert report.unique_instruments == 0
    assert report.truncated is False


def test_validate_materialization_returns_diagnostics_for_invalid_bundle() -> None:
    bundle = _empty_bundle()
    bundle["positions"] = [
        {
            "id": "P1",
            "entity_id": "MISSING",
            "instrument_id": "I1",
            "artifact_id": "sha256:deadbeef",
            "quantity": 1.0,
            "unit": "units",
        }
    ]
    outcome = Portfolio.validate_materialization(json.dumps(bundle))
    assert isinstance(outcome, dict)
    assert outcome["diagnostics"], "expected at least one diagnostic"
    assert all("code" in item for item in outcome["diagnostics"])
    # S12 (F356): the serde form of the Rust ValidationReport, as in WASM.
    assert set(outcome) == {"diagnostics", "truncated", "has_errors", "max_diagnostics"}
    assert outcome["has_errors"] is True
    assert len(outcome["diagnostics"]) <= outcome["max_diagnostics"]
    assert set(outcome["diagnostics"][0]) == {
        "code",
        "phase",
        "severity",
        "pointer",
        "message",
        "contract",
        "expected_version",
        "actual_version",
        "artifact_hash",
        "revision_id",
        "instrument_id",
        "position_id",
    }
    assert outcome["diagnostics"][0]["severity"] == "error"


# Item 13a: ReturnContributionResult.specific_return


def test_return_contribution_result_exposes_specific_return() -> None:
    doc = json.dumps({
        "portfolio_return": 0.01,
        "instrument_contribution": [],
        "group_contribution": {},
        "factor_contribution": [],
        "specific_return": 0.004,
        "benchmark_relative": None,
    })
    result = ReturnContributionResult.from_json(doc)
    assert result.specific_return == pytest.approx(0.004)

    no_factors = json.dumps({
        "portfolio_return": 0.01,
        "instrument_contribution": [],
        "group_contribution": {},
        "factor_contribution": [],
        "benchmark_relative": None,
    })
    assert ReturnContributionResult.from_json(no_factors).specific_return is None


# Item 13c: PortfolioMetrics.degraded_positions / unaggregated_metrics


def test_portfolio_metrics_exposes_degradation_fields() -> None:
    doc = json.dumps({
        "aggregated": {},
        "by_position": {},
        "degraded_positions": ["P-1"],
        "unaggregated_metrics": ["ytm"],
    })
    metrics = PortfolioMetrics.from_json(doc)
    assert metrics.degraded_positions == ["P-1"]
    assert metrics.unaggregated_metrics == ["ytm"]


# Item 13e: non-finite risk-budget utilization survives every exit


def test_zero_target_breach_reports_infinite_utilization_everywhere() -> None:
    result = evaluate_risk_budget(
        position_ids=["A", "B"],
        actual_var=[-50.0, -50.0],
        target_var_share=[0.0, 1.0],
        portfolio_var=-100.0,
        utilization_threshold=1.2,
    )
    entry = result.positions[0]
    assert math.isinf(entry.utilization)

    single_row = entry.to_pandas()
    cell = single_row["utilization"].iloc[0]
    assert isinstance(cell, float), f"expected numeric utilization, got {type(cell)}"
    assert math.isinf(cell)

    frame = result.to_pandas()
    assert math.isinf(float(frame["utilization"].iloc[0]))

    payload = json.loads(result.to_json())
    wire_value = payload["positions"][0]["utilization"]
    assert wire_value in ("inf", "-inf")


# Minor (b): days_to_liquidate keywords follow the Rust share-space contract


def test_days_to_liquidate_uses_rust_share_space_keywords() -> None:
    from finstack_quant.models.liquidity import days_to_liquidate

    horizon = days_to_liquidate(position_quantity=1000.0, adv=100.0, participation_rate=0.1)
    assert (horizon.kind, horizon.days) == ("finite", 100.0)


# Minor (g): NumPy column-mismatch message no longer claims "row 0"


def test_square_matrix_column_mismatch_message_has_no_fake_row_index() -> None:
    np = pytest.importorskip("numpy")
    from finstack_quant.models.correlation import validate_correlation_matrix

    with pytest.raises(ValueError, match="columns") as excinfo:
        validate_correlation_matrix(np.zeros((2, 3), dtype=np.float64), 2, 1e-10)
    message = str(excinfo.value)
    assert "row 0" not in message
    assert "columns" in message


# H5 / H10: ReplayConfig structured attribution_method and non-destructive sequence sniffing


def test_replay_config_accepts_and_exposes_structured_attribution_method() -> None:
    from finstack_quant.portfolio import ReplayConfig

    structured = {"waterfall": ["carry", "rates_curves"]}
    cfg = ReplayConfig("full_attribution", attribution_method=structured)
    assert cfg.attribution_method == structured
    restored = ReplayConfig.from_json(cfg.to_json())
    assert restored.attribution_method == structured

    unit = ReplayConfig("full_attribution", attribution_method="parallel")
    assert unit.attribution_method == "parallel"


def test_mwr_xirr_generator_of_dicts_does_not_drop_first_item() -> None:
    from finstack_quant.portfolio import mwr_xirr

    rows = [
        {"date": "2025-01-01", "amount": -1000.0},
        {"date": "2026-01-01", "amount": 1100.0},
    ]
    from_list = mwr_xirr(rows)
    from_gen = mwr_xirr(row for row in rows)
    assert from_gen == pytest.approx(from_list)


# H6: Reject bool and numpy.bool_ numeric coercions; accept numpy real scalars in curve time points


def test_numpy_bool_rejected_and_numpy_scalars_accepted_on_curve_time_points() -> None:
    np = pytest.importorskip("numpy")
    pd = pytest.importorskip("pandas")
    from finstack_quant.core.market_data import DiscountCurve, FxMatrix
    from finstack_quant.core.money import Money
    from finstack_quant.core.types import Bps, Rate
    from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType
    from finstack_quant.statements import ModelBuilder
    from finstack_quant.statements_analytics import CompanyMetrics

    for flag in (True, np.bool_(True)):
        with pytest.raises(TypeError):
            Money(flag, "USD")  # type: ignore[arg-type]
        with pytest.raises(TypeError):
            Rate(flag)  # type: ignore[arg-type]
        with pytest.raises(TypeError):
            Bps(flag)  # type: ignore[arg-type]
        with pytest.raises(TypeError):
            FxMatrix("USD").set_quotes([("EUR", "USD", flag)])
        with pytest.raises(ValueError, match="must be a number"):
            CompanyMetrics("ACME", {"ebitda": flag})
        with pytest.raises(TypeError):
            DiscountCurve.from_dates(
                "USD-OIS",
                "2025-01-01",
                [("2025-01-01", 1.0), ("2026-01-01", flag)],
                "act_365f",
                "log_linear",
                "extend",
            )
        with pytest.raises(TypeError):
            ModelBuilder("M").periods("2025Q1..2025Q1").value("rev", [("2025Q1", flag)])
        with pytest.raises(ValueError, match="not numeric"):
            ModelBuilder("M").periods("2025Q1..2025Q1").from_dataframe(pd.DataFrame({"2025Q1": [flag]}, index=["rev"]))
        engine = CovenantEngine()
        engine.add_spec(
            CovenantSpec.with_metric(
                Covenant(CovenantType.max_debt_to_ebitda(4.0), "max_lev", "maintenance", "3M", True, None),
                "debt_to_ebitda",
            ).with_denominator_metric("ebitda")
        )
        with pytest.raises(TypeError, match="bool"):
            engine.evaluate({"debt_to_ebitda": flag, "ebitda": 100.0}, "2025-03-31", "maintenance")

    curve = DiscountCurve.flat("USD-OIS", "2025-01-01", 0.05, "act_365f")
    assert curve.df(np.float64(1.0)) == pytest.approx(curve.df(1.0))
    assert curve.df(np.int64(1)) == pytest.approx(curve.df(1.0))
    assert curve.df(np.datetime64("2026-01-01", "ns")) == pytest.approx(curve.df("2026-01-01"))
    with pytest.raises(TypeError, match="bool"):
        curve.df(True)
    with pytest.raises(TypeError, match="bool"):
        curve.df(np.bool_(True))


# H8 / H9: Error-hierarchy, NaT/UTF-8 propagation, duplicate/unknown rejection, overflow safety


def test_analytics_error_hierarchy_and_negative_ticker_index() -> None:
    pd = pytest.importorskip("pandas")
    from finstack_quant.analytics import AnalyticsError, Performance

    dates = pd.to_datetime(["2025-01-01", "2025-01-02", "2025-01-03"])
    perf = Performance(pd.DataFrame({"A": [100.0, 102.0, 105.0]}, index=dates))
    with pytest.raises(AnalyticsError, match="out of range"):
        perf.get_returns_for_ticker(-1)
    with pytest.raises(TypeError, match="ticker_idx"):
        perf.get_returns_for_ticker(True)
    bad_factors = pd.DataFrame({"MKT": [0.01]}, index=pd.to_datetime(["2030-01-01"]))
    with pytest.raises(KeyError, match="missing active date"):
        perf.multi_factor_greeks(0, bad_factors, 0.0)
    dup_factors = pd.DataFrame({"MKT": [0.01, 0.02]}, index=pd.to_datetime(["2025-01-02", "2025-01-02"]))
    with pytest.raises(AnalyticsError):
        perf.multi_factor_greeks(0, dup_factors, 0.0)


def test_pillar_nat_surrogate_json_duplicate_subject_and_unknown_parent() -> None:
    pd = pytest.importorskip("pandas")
    from finstack_quant.calibration import RateQuote
    from finstack_quant.models.credit.migration import GeneratorMatrix, MigrationSimulator, RatingScale
    from finstack_quant.statements_analytics import PeerSet, ScenarioSet
    from finstack_quant.valuations.instruments import validate_instrument_json

    with pytest.raises(ValueError, match="NaT"):
        RateQuote.deposit("DEP-1", "USD-SOFR", pd.NaT, 0.05)
    with pytest.raises(UnicodeEncodeError):
        validate_instrument_json("\ud800")

    dup_peers = pd.DataFrame({"company": ["SUBJ", "SUBJ", "P1"], "revenue": [100.0, 110.0, 90.0]})
    with pytest.raises(ValueError, match="duplicate subject_id"):
        PeerSet.from_dataframe(dup_peers, "SUBJ", "ltm", id_column="company")

    with pytest.raises(ValueError, match="unknown scenario 'ghost' in parents"):
        ScenarioSet({"base": {}}, parents={"ghost": "base"})

    scale = RatingScale.custom(["A", "D"], "D")
    gen = GeneratorMatrix(scale, [[-0.1, 0.1], [0.0, 0.0]])
    paths = MigrationSimulator(gen, 1.0).simulate(0, 4, 1, 0, 10000)
    with pytest.raises(IndexError, match="out of range"):
        _ = paths[-(1 << 63)]


# Slice 18: H3 Money/Decimal preservation in NodeSpec.values & typed getter surface


def test_node_spec_values_preserves_exact_money_and_scalar_distinction() -> None:
    from decimal import Decimal

    from finstack_quant.core.money import Money
    from finstack_quant.statements import ModelBuilder

    exact = Decimal("10000000000000000.01")
    model = (
        ModelBuilder("h3-precision")
        .periods("2025Q1..Q1")
        .currency("USD")
        .value_money("revenue", [("2025Q1", Money.from_decimal(exact, "USD"))])
        .value_scalar("ratio", [("2025Q1", 1.25)])
        .build()
    )
    rev_values = model.get_node("revenue").values
    assert rev_values is not None
    rev_q1 = rev_values["2025Q1"]
    assert isinstance(rev_q1, Money)
    assert rev_q1.amount_decimal == exact
    assert str(rev_q1.currency) == "USD"

    ratio_values = model.get_node("ratio").values
    assert ratio_values is not None
    assert isinstance(ratio_values["2025Q1"], float)
    assert ratio_values["2025Q1"] == pytest.approx(1.25)


def test_slice18_typed_getters_and_representations() -> None:
    from finstack_quant.core.dates import StubKind, Tenor
    from finstack_quant.models.factor import FactorDefinition, MarketMapping
    from finstack_quant.models.factor.risk import (
        PositionRiskBudget,
        PositionRiskRequest,
        PositionRiskSource,
        RiskMeasure,
    )
    from finstack_quant.statements_analytics import FreeRentWindowSpec, LeaseSpec, RentStepSpec
    from finstack_quant.valuations.instruments import (
        CmsOption,
        InflationLinkedBond,
        Tarn,
        VarianceSwap,
    )

    mapping = MarketMapping.curve_parallel(["USD-OIS"], "rate_bp")
    assert mapping.kind == "curve_parallel"
    factor = FactorDefinition("rates_usd", "rates", mapping, description="USD OIS")
    assert factor.id == "rates_usd"
    assert factor.factor_type == "rates"
    assert factor.market_mapping.kind == "curve_parallel"
    assert factor.description == "USD OIS"

    var_measure = RiskMeasure.var(0.99)
    assert var_measure.kind == "var"
    assert var_measure.confidence == pytest.approx(0.99)
    assert RiskMeasure.volatility().confidence is None

    source = PositionRiskSource.parametric([100.0], [[0.04]])
    budget = PositionRiskBudget({"P1": 1.0}, utilization_threshold=1.1)
    req = PositionRiskRequest(["P1"], source, horizon_years=1.0, units="USD", confidence=0.95, budget=budget)
    assert source.kind == "parametric"
    assert budget.targets == {"P1": 1.0}
    assert budget.utilization_threshold == pytest.approx(1.1)
    assert req.position_ids == ["P1"]
    assert req.source.kind == "parametric"
    assert req.confidence == pytest.approx(0.95)
    assert req.budget is not None
    assert req.budget.targets == {"P1": 1.0}

    lease = LeaseSpec(
        node_id="lease_a",
        start="2025Q1",
        base_rent=100.0,
        rent_steps=[RentStepSpec("2026Q1", 120.0)],
        free_rent_windows=[FreeRentWindowSpec("2025Q2", 1)],
    )
    assert [step.rent for step in lease.rent_steps] == [120.0]
    assert [window.periods for window in lease.free_rent_windows] == [1]

    assert isinstance(CmsOption.example().cms_tenor, Tenor)
    assert isinstance(InflationLinkedBond.example().stub, StubKind)
    assert isinstance(Tarn.example().index_tenor, Tenor)
    assert isinstance(VarianceSwap.example().observation_frequency, Tenor)


def test_slice1_determinism_bool_rejection_wire_wrappers_hash_and_repr() -> None:
    from datetime import date
    import json

    from finstack_quant.core.market_data import DiscountCurve, HazardCurve, VolCube
    from finstack_quant.core.types import Bps, Rate
    from finstack_quant.features import CrossSectionalOp, transform_panel
    from finstack_quant.margin import FrtbSensitivities
    from finstack_quant.portfolio import Portfolio
    from finstack_quant.valuations.instruments import BarrierCrossing, CoverageRules

    # PortfolioBuilder.entity preserves deterministic tag order (IndexMap).
    portfolio = (
        Portfolio
        .builder("p1", "USD", date(2025, 1, 15))
        .entity("E1", tags={"z": "last", "a": "first", "m": "mid"})
        .build()
    )
    tags = json.loads(portfolio.to_json())["entities"]["E1"]["tags"]
    assert list(tags.items()) == [("z", "last"), ("a", "first"), ("m", "mid")]

    # FrtbSensitivities.__repr__ counts equity_repo_delta.
    raw_sens = json.loads(FrtbSensitivities("USD").to_json())
    raw_sens["equity_repo_delta"] = [["AAPL", 1, 100.0]]
    sens = FrtbSensitivities.from_json(json.dumps(raw_sens))
    assert "delta=1" in repr(sens)

    # label_enum! wrappers serialize inside nested dicts via wire_of_wrapper!.
    panel = transform_panel({
        "values": [10.0, 20.0],
        "time_key": ["1", "1"],
        "operations": [{"name": "r", "family": "cross_sectional", "op": CrossSectionalOp.RANK}],
    })
    assert panel.get_column("r") == [0.0, 1.0]

    # Bool coercion rejected on curve knot/grid extractors and Rate/Bps extractors.
    with pytest.raises(TypeError, match="bool"):
        DiscountCurve(
            "C",
            date(2025, 1, 1),
            [(0.0, 1.0), (1.0, True)],
            day_count="act_365f",
            interp="log_linear",
            extrapolation="extend",
        )
    with pytest.raises(TypeError, match="bool"):
        HazardCurve.from_survival_probs("H", date(2025, 1, 1), [(1.0, True)], 0.4, "act_365f")
    with pytest.raises(TypeError, match="bool"):
        VolCube("V", [True], [1.0], [], [0.04])
    with pytest.raises(TypeError):
        Rate(True)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        Bps(True)  # type: ignore[arg-type]

    # BarrierCrossing is hashable like sibling label_enum! wrappers.
    assert len({BarrierCrossing.DISCRETE, BarrierCrossing.BROWNIAN_BRIDGE}) == 2

    # Python-style reprs without Rust Debug formatting (Some(...), lowercase true/false).
    rules_repr = repr(CoverageRules())
    assert rules_repr.startswith("CoverageRules(")
    assert "Some(" not in rules_repr
    assert "false" not in rules_repr
