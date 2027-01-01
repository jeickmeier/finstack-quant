"""Behavioural pins for the portfolio binding-parity fixes.

Covers typed portfolio construction (``Portfolio.builder``), typed scenario
inputs on the pipeline functions, the ``PV + dv01`` standard metric plan,
``PortfolioResult`` assembly, ``PortfolioCashflows`` typed accessors, the
``ComparisonOp`` / ``Inequality`` string spellings, the serde wire shape of
what-if position changes, and the optimization trade universe.
"""

from __future__ import annotations

import datetime as dt
import json
import math
import pickle

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.portfolio import (
    CandidatePosition,
    Constraint,
    Inequality,
    MetricExpr,
    Objective,
    PerPositionMetric,
    Portfolio,
    PortfolioBuilder,
    PortfolioCashflows,
    PortfolioError,
    PortfolioMetrics,
    PortfolioOptimizationSpec,
    PortfolioResult,
    PortfolioValuation,
    Position,
    PositionFilter,
    PositionValue,
    ReconciliationReport,
    TradeUniverse,
    aggregate_full_cashflows,
    aggregate_metrics,
    apply_scenario_and_revalue,
    mwr_xirr,
    scenario_pnl,
    twrr_modified_dietz,
    value_portfolio,
)
from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec
from finstack_quant.valuations.instruments import Bond
from tests._bond_factory import make_fixed_bond

AS_OF = dt.date(2025, 1, 15)


def _bond(bond_id: str = "B1") -> Bond:
    return make_fixed_bond(
        bond_id, Money(1_000_000.0, "USD"), 0.05, dt.date(2024, 1, 15), dt.date(2034, 1, 15), "none", "USD-OIS"
    )


def _market() -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))


def _portfolio() -> Portfolio:
    return (
        Portfolio
        .builder("book", "USD", AS_OF)
        .name("Desk book")
        .entity("ACME")
        .position(Position("P1", _bond(), 1.0, entity_id="ACME", unit="face_value"))
        .tag("desk", "rates")
        .build()
    )


class TestPortfolioBuilder:
    def test_builder_returns_typed_builder_and_portfolio(self) -> None:
        builder = Portfolio.builder("book", "USD", "2025-01-15")
        assert isinstance(builder, PortfolioBuilder)
        pf = builder.build()
        assert (pf.id, pf.base_currency, pf.as_of, len(pf)) == ("book", "USD", AS_OF, 0)
        assert pf.name is None
        assert pf.tags == {}
        assert pf.meta == {}

    def test_builder_with_position_and_metadata(self) -> None:
        pf = _portfolio()
        assert pf.name == "Desk book"
        assert pf.entity_ids == ["ACME"]
        assert pf.position_ids == ["P1"]
        assert pf.tags == {"desk": "rates"}
        frame = pf.to_positions_table().to_pandas()
        assert list(frame.columns) == [
            "position_id",
            "entity_id",
            "instrument_id",
            "instrument_type",
            "quantity",
            "unit",
            "book_id",
        ]
        assert frame.iloc[0]["unit"] == "face_value"
        assert frame.iloc[0]["instrument_id"] == "B1"

    def test_builder_is_consumed_by_build(self) -> None:
        builder = Portfolio.builder("book", "USD", AS_OF)
        builder.build()
        with pytest.raises(ValueError, match=r"already been consumed"):
            builder.build()

    def test_position_without_entity_uses_standalone_entity(self) -> None:
        pf = Portfolio.builder("book", "USD", AS_OF).position(Position("P1", _bond(), 1.0)).build()
        assert len(pf.entity_ids) == 1

    def test_invalid_currency_and_unit_raise(self) -> None:
        with pytest.raises(ValueError, match=r"Invalid currency code"):
            Portfolio.builder("book", "XXX", AS_OF)
        with pytest.raises(ValueError, match=r"unknown position unit"):
            Portfolio.builder("book", "USD", AS_OF).position(Position("P1", _bond(), 1.0, unit="lots"))

    def test_portfolio_equality_and_pickle(self) -> None:
        pf = _portfolio()
        assert pf == Portfolio.from_json(pf.to_json())
        assert pf != Portfolio.builder("other", "USD", AS_OF).build()
        assert pickle.loads(pickle.dumps(pf)) == pf  # noqa: S301


class TestValuationAndResult:
    def test_default_plan_is_pv_plus_dv01(self) -> None:
        valuation = value_portfolio(_portfolio(), _market())
        assert isinstance(valuation, PortfolioValuation)
        assert valuation.as_of == AS_OF
        assert valuation.degraded_positions == []
        metrics = aggregate_metrics(valuation)
        # Offline Decimal valuation at 2025-01-15, USD 25,000 semiannual coupons
        # and USD 1m redemption on the USNY modified-following Jan/Jul 15 dates.
        # Flat continuous ACT/365F at 4%, with central 3.99% and 4.01% repricing.
        # The absolute bounds allow for discount interpolation and cancellation.
        assert valuation.total_value == pytest.approx(1_071_479.758325571, abs=1e-6, rel=0)
        assert metrics.get_total("dv01") == pytest.approx(-796.1139061841716, abs=1e-6, rel=0)
        assert metrics.get_total("theta") is None
        assert metrics.get_metric("dv01")["metric_id"] == "dv01"
        assert metrics.get_position_metrics("P1")["currency"] == "USD"

    def test_position_values_and_lookups(self) -> None:
        valuation = value_portfolio(_portfolio(), _market())
        values = valuation.position_values
        assert set(values) == {"P1"}
        assert isinstance(values["P1"], PositionValue)
        assert valuation.get_position_value("P1").risk_metrics_complete
        assert str(valuation.get_entity_value("ACME").currency) == "USD"
        assert valuation.fx_collapse_policy == "cashflow_date"
        # A miss returns None, as the Rust accessor and WASM (undefined) do.
        assert valuation.get_position_value("nope") is None
        assert valuation.get_entity_value("nope") is None
        frame = valuation.to_pandas()
        assert "risk_metrics_complete" in frame.columns
        assert "risk_error" in frame.columns

    def test_portfolio_result_assembly(self) -> None:
        valuation = value_portfolio(_portfolio(), _market())
        metrics = aggregate_metrics(valuation)
        result = PortfolioResult(valuation)
        assert result.valuation.total_value == pytest.approx(1_071_479.758325571, abs=1e-6)
        assert isinstance(result.valuation, PortfolioValuation)
        assert isinstance(result.metrics, PortfolioMetrics)
        assert "rounding_applied" not in result.meta
        assert metrics.get_total("dv01") == pytest.approx(-796.1139061841716, abs=1e-6)
        assert result.metrics.require_total("dv01") == pytest.approx(-796.1139061841716, abs=1e-6)


class TestScenarioInputs:
    def test_scenario_functions_accept_typed_spec(self) -> None:
        spec = ScenarioSpec.from_json('{"id":"s","name":"S","operations":[]}')
        pf, mkt = _portfolio(), _market()
        report = apply_scenario_and_revalue(pf, spec, mkt).report
        assert report.operations_applied == 0
        [item] = scenario_pnl(pf, [spec], mkt)
        assert item.scenario_id == "s"
        assert item.pnl.total == pytest.approx(0.0)
        batch = scenario_pnl(pf, [spec, spec], mkt)
        assert [item.scenario_id for item in batch] == ["s", "s"]
        assert scenario_pnl(pf, [], mkt) == []

    def test_pv_only_revaluation_uses_options_and_keeps_market_unchanged(self) -> None:
        shock = OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 37.0)
        spec = ScenarioSpec("rates-up", [shock])
        pf, market = _portfolio(), _market()
        snapshot = market.to_json()
        result = apply_scenario_and_revalue(pf, spec, market, options={"metrics": {"mode": "only", "metrics": []}})
        assert result.report.operations_applied == 1
        # USD 1m face, 18 semiannual 2.5% coupons on USNY adjusted
        # dates and redemption. Flat continuous 4% and 4.37%, ACT/365F.
        assert value_portfolio(pf, market).total_value == pytest.approx(1_071_479.75832557, abs=1e-8)
        assert result.valuation.total_value == pytest.approx(1_042_474.92063663, abs=1e-8)
        assert all(
            pos.valuation_result is None or not pos.valuation_result.metrics
            for pos in result.valuation.position_values.values()
        )
        assert market.to_json() == snapshot

    def test_scenario_rejects_non_spec(self) -> None:
        with pytest.raises(TypeError):
            scenario_pnl(_portfolio(), 42, _market())
        with pytest.raises(TypeError, match="ScenarioSpec"):
            scenario_pnl(_portfolio(), [42], _market())

    def test_a_single_scenario_goes_in_a_list(self) -> None:
        """The name is kept and the shape is new: a bare spec must fail loudly, not run."""
        spec = ScenarioSpec.from_json('{"id":"s","name":"S","operations":[]}')
        with pytest.raises(TypeError):
            scenario_pnl(_portfolio(), spec, _market())
        assert [item.scenario_id for item in scenario_pnl(_portfolio(), [spec], _market())] == ["s"]


class TestCashflows:
    def test_typed_accessors_and_collapse_frame(self) -> None:
        cfs = aggregate_full_cashflows(_portfolio(), _market(), AS_OF, True)
        assert isinstance(cfs, PortfolioCashflows)
        assert len(cfs.by_position) == 1
        assert cfs.events
        assert cfs.by_position["P1"]
        assert cfs.issues == []
        assert cfs.to_issues_table().num_rows == 0
        net = cfs.net_in_currency_by_date("USD")
        assert net == PortfolioCashflows.from_json(cfs.to_json()).net_in_currency_by_date("USD")
        frame = cfs.collapse_to_base_by_date_kind(_market(), "USD", AS_OF, {"USD": "USD-OIS"}).to_pandas()
        assert list(frame.columns) == ["date", "kind", "amount", "currency"]
        assert str(frame["amount"].dtype) == "float64"
        # QuantLib US settlement calendar, modified following Jan/Jul 15.
        # Full cashflows include the as-of payment. Redemption and final
        # interest share one date but remain distinct rows in the kind view.
        coupons = [
            ("2025-01-15", 25_000.0),
            ("2025-07-15", 25_000.0),
            ("2026-01-15", 25_000.0),
            ("2026-07-15", 25_000.0),
            ("2027-01-15", 25_000.0),
            ("2027-07-15", 25_000.0),
            ("2028-01-18", 25_000.0),
            ("2028-07-17", 25_000.0),
            ("2029-01-16", 25_000.0),
            ("2029-07-16", 25_000.0),
            ("2030-01-15", 25_000.0),
            ("2030-07-15", 25_000.0),
            ("2031-01-15", 25_000.0),
            ("2031-07-15", 25_000.0),
            ("2032-01-15", 25_000.0),
            ("2032-07-15", 25_000.0),
            ("2033-01-18", 25_000.0),
            ("2033-07-15", 25_000.0),
        ]
        assert net == [*coupons, ("2034-01-17", 1_025_000.0)]
        assert list(zip(frame["date"].astype(str), frame["amount"], strict=True)) == [
            *coupons,
            ("2034-01-17", 25_000.0),
            ("2034-01-17", 1_000_000.0),
        ]
        assert frame["kind"].tolist() == ["fixed"] * 19 + ["notional"]
        assert frame["currency"].tolist() == ["USD"] * 20

    def test_cashflow_cutoff_is_independent_of_the_portfolio_date(self) -> None:
        cutoff = dt.date(2034, 1, 17)
        due = aggregate_full_cashflows(_portfolio(), _market(), cutoff, True)
        assert due.net_in_currency_by_date("USD") == [("2034-01-17", 1_025_000.0)]
        later = aggregate_full_cashflows(_portfolio(), _market(), cutoff, False)
        assert later.by_position["P1"] == []
        assert later.issues == []

    @pytest.mark.parametrize("payment_date", ["wrong-date", "2025-02-30"])
    def test_cashflow_wire_loader_rejects_invalid_payment_dates(self, payment_date: str) -> None:
        report = json.loads(aggregate_full_cashflows(_portfolio(), _market(), AS_OF, True).to_json())
        report["by_date"] = {
            payment_date: {"USD": {"fixed": {"amount": "100", "currency": "USD"}}},
        }
        with pytest.raises(ValueError, match=r"component could not be parsed|not in range"):
            PortfolioCashflows.from_json(json.dumps(report))

    @pytest.mark.parametrize("amount", ["oops", "NaN", "inf", 100])
    def test_cashflow_wire_loader_rejects_invalid_money(self, amount: str | int) -> None:
        report = json.loads(aggregate_full_cashflows(_portfolio(), _market(), AS_OF, True).to_json())
        buckets = next(iter(report["by_date"].values()))
        buckets["EUR"] = {"fixed": {"amount": amount, "currency": "EUR"}}
        with pytest.raises(ValueError, match=r"invalid decimal|expected an exact decimal string"):
            PortfolioCashflows.from_json(json.dumps(report))

    def test_typed_netting_rejects_a_mislabeled_amount_in_another_currency_bucket(self) -> None:
        report = json.loads(aggregate_full_cashflows(_portfolio(), _market(), AS_OF, True).to_json())
        buckets = next(iter(report["by_date"].values()))
        buckets["EUR"] = {"fixed": {"amount": "7", "currency": "GBP"}}
        cashflows = PortfolioCashflows.from_json(json.dumps(report))
        with pytest.raises(PortfolioError, match="has currency GBP, expected EUR"):
            cashflows.net_in_currency_by_date("USD")


class TestOptimizationInputs:
    def test_inequality_strings(self) -> None:
        assert Inequality.from_name("<=") == Inequality.LE
        assert Inequality.from_name("ge") == Inequality.GE
        with pytest.raises(ValueError, match=r"Unknown inequality"):
            Inequality.from_name("=>")
        expr = MetricExpr.weighted_sum(PerPositionMetric.pv_base())
        constraint = Constraint.metric_bound(expr, "<=", 1.0)
        assert constraint.to_json() == Constraint.metric_bound(expr, Inequality.LE, 1.0).to_json()

    def test_comparison_op_symbols(self) -> None:
        by_symbol = PositionFilter.by_attribute("rating", ">=", number=3.0)
        by_name = PositionFilter.by_attribute("rating", "ge", number=3.0)
        assert by_symbol.to_json() == by_name.to_json()

    def test_trade_universe_round_trip(self) -> None:
        candidate = CandidatePosition("C1", "ACME", _bond("B2"), unit="face_value", max_weight=0.5)
        assert candidate.instrument_id == "B2"
        universe = TradeUniverse.filtered(PositionFilter.all()).with_candidate(candidate).allow_shorting_candidates()
        rebuilt = TradeUniverse.from_json(universe.to_json())
        assert [c.id for c in rebuilt.candidates] == ["C1"]
        assert rebuilt.allow_short_candidates
        portfolio = _portfolio()
        objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
        spec = PortfolioOptimizationSpec(portfolio, objective).with_trade_universe(universe)
        assert spec.portfolio_spec == json.loads(portfolio.to_json())
        assert spec.trade_universe is not None
        assert json.loads(spec.to_json())["trade_universe"]["allow_short_candidates"] is True


class TestPerformanceInputs:
    def test_twrr_modified_dietz_takes_one_rust_owned_period(self) -> None:
        # Rust owns the omitted-cashflows meaning (no flows) and rejects
        # unknown keys; the same JSON is accepted by WASM twrrModifiedDietz.
        bare = {
            "start": "2024-01-01",
            "end": "2024-01-11",
            "beginning_market_value": 100.0,
            "ending_market_value": 110.0,
        }
        assert twrr_modified_dietz(bare) == pytest.approx(0.1)
        assert twrr_modified_dietz({**bare, "cashflows": []}) == twrr_modified_dietz(bare)
        with pytest.raises(ValueError, match=r"unknown field `bogus`"):
            twrr_modified_dietz({**bare, "bogus": 1})
        with pytest.raises(TypeError):
            twrr_modified_dietz(beginning_market_value=100.0, ending_market_value=110.0)  # type: ignore[call-arg]

    def test_mwr_xirr_accepts_tuples(self) -> None:
        pairs = [(dt.date(2025, 1, 1), -100.0), ("2026-01-01", 110.0)]
        assert mwr_xirr(pairs) == pytest.approx(0.1, abs=1e-6)


class TestReconciliationReport:
    def test_from_json(self) -> None:
        report = ReconciliationReport.from_json('{"closure_error":0.0,"is_reconciled":true,"tolerance":0.01}')
        assert report.is_reconciled
        assert report.tolerance == 0.01
        assert pickle.loads(pickle.dumps(report)).to_json() == report.to_json()  # noqa: S301


class TestOptimizationAndResultsAudit:
    """Regressions for the Python-binding audit PR 9 (PORT-003/006/010/011/027)."""

    def test_optimization_result_dicts_keep_wire_order(self) -> None:
        # PORT-003: the six dict getters used to collect into a HashMap, so key
        # order was random per process and disagreed with to_json().
        from finstack_quant.portfolio import PortfolioOptimizationResult

        keys = [f"K-{i}" for i in (7, 2, 5, 0, 3, 6, 1, 4)]
        values = {k: float(i) for i, k in enumerate(keys)}
        fields = [
            "current_weights",
            "optimal_weights",
            "weight_deltas",
            "implied_quantities",
            "constraint_slacks",
        ]
        wire = {
            "meta": {
                "numeric_mode": "f64",
            },
            "schema_version": 1,
            "status": "optimal",
            "objective_value": 0.0,
            "turnover": 0.0,
            "trades": [],
            "binding_constraints": [],
            **dict.fromkeys(fields, values),
        }
        result = PortfolioOptimizationResult.from_json(json.dumps(wire))
        back = json.loads(result.to_json())
        for field in fields:
            assert list(getattr(result, field)) == keys, field
            assert list(back[field]) == keys, field

    def test_infeasible_optimization_result_round_trips_and_pickles(self) -> None:
        # PORT-011: NaN objective_value/turnover were written as null and then
        # rejected by from_json, so pickle failed for every infeasible result.

        from finstack_quant.portfolio import (
            PortfolioOptimizationResult,
            PortfolioOptimizationSpec,
            optimize_portfolio,
        )

        spec = (
            PortfolioOptimizationSpec(
                _portfolio(), Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
            )
            .with_constraint(Constraint.budget(1.0))
            .with_constraint(Constraint.weight_bounds(PositionFilter.all(), 0.0, 0.1))
        )
        result = optimize_portfolio(spec, _market())
        assert not result.is_feasible
        assert math.isnan(result.objective_value)
        assert math.isnan(result.turnover)
        wire = json.loads(result.to_json())
        assert (wire["objective_value"], wire["turnover"]) == ("nan", "nan")
        assert wire["meta"] == result.meta
        rebuilt = PortfolioOptimizationResult.from_json(result.to_json())
        assert rebuilt.meta == result.meta
        assert rebuilt.to_json() == result.to_json()
        # Undefined constraint diagnostics use the same Rust sentinel as the objective.
        wire["constraint_slacks"]["undefined"] = "nan"
        with_slack = PortfolioOptimizationResult.from_json(json.dumps(wire))
        assert math.isnan(with_slack.constraint_slacks["undefined"])
        assert json.loads(with_slack.to_json())["constraint_slacks"]["undefined"] == "nan"
        assert math.isnan(rebuilt.objective_value)
        unpickled = pickle.loads(pickle.dumps(result))  # noqa: S301
        assert unpickled.to_json() == result.to_json()
        assert unpickled.status.kind == "infeasible"

    def test_position_unit_strings_parse_in_rust_on_every_path(self) -> None:
        # PORT-010: the builder and CandidatePosition accepted a bare "notional"
        # that Portfolio.from_json rejects; both now call PositionUnit::from_str.
        for unit in ("units", "face_value", "percentage"):
            builder = Portfolio.builder("book", "USD", AS_OF).position(Position("P1", _bond(), 1.0, unit=unit))
            assert builder.build().to_positions_table().to_pandas().iloc[0]["unit"] == unit
            assert CandidatePosition("C1", "ACME", _bond("B2"), unit=unit).to_json()
        message = r'unknown position unit "notional"; expected one of units, face_value, percentage'
        with pytest.raises(PortfolioError, match=message):
            Portfolio.builder("book", "USD", AS_OF).position(Position("P1", _bond(), 1.0, unit="notional"))
        with pytest.raises(PortfolioError, match=message):
            CandidatePosition("C1", "ACME", _bond("B2"), unit="notional")
        spec = json.loads(_portfolio().to_json())
        spec["positions"][0]["unit"] = "notional"
        with pytest.raises(ValueError, match=r"invalid type: unit variant"):
            Portfolio.from_json(json.dumps(spec))
        for unit in ({"notional": "USD"}, {"notional": None}):
            pf = Portfolio.builder("book", "USD", AS_OF).position(Position("P1", _bond(), 1.0, unit=unit)).build()
            assert json.loads(pf.to_positions_table().to_pandas().iloc[0]["unit"]) == unit
            assert CandidatePosition("C1", "ACME", _bond("B2"), unit=unit).to_json()

    def test_portfolio_result_meta_is_derived_from_the_valuation(self) -> None:
        # PORT-027: meta used a wall-clock timestamp and fx_policy_applied=None.

        valuation = value_portfolio(_portfolio(), _market())
        first = PortfolioResult(valuation)
        assert first.meta["fx_policy_applied"] == valuation.fx_collapse_policy == "cashflow_date"
        assert "timestamp" not in first.meta
        assert first.to_json() == PortfolioResult(valuation).to_json()

        stamp = dt.datetime(2025, 1, 15, 17, 30, tzinfo=dt.UTC)
        stamped = PortfolioResult(valuation, timestamp=stamp)
        assert "rounding_applied" not in stamped.meta
        assert stamped.meta["timestamp"].endswith("2025-01-15T17:30:00.000000000Z")
        assert PortfolioResult.from_json(stamped.to_json()).to_json() == stamped.to_json()
        with pytest.raises(TypeError):
            PortfolioResult(valuation, timestamp=dt.datetime(2025, 1, 15))

    def test_attribution_chaining_accepts_typed_results(self) -> None:
        # PORT-006: typed results had to be round-tripped through to_json()
        # before the next Rust step; FiAttributionResult had no method form.
        from finstack_quant import portfolio as pf

        def period(start: str, end: str) -> pf.FiAttributionResult:
            from finstack_quant.core.money import Money

            mark = Money(100, "USD")
            coupon = Money(5, "USD")
            basis = pf.ReportingBasis("portfolio", "benchmark", "reinvested", "dirty settlement", "native USD", "net")
            config = pf.FiAttributionConfig(start, end, "USD", basis, ["CORP"])
            portfolio = [pf.FiPositionSnapshot("P", "CORP", "1", 0.02, mark, coupon)]
            benchmark = [pf.FiPositionSnapshot("B", "CORP", "1", 0.015, mark, coupon)]
            return pf.campisi_attribution(portfolio, benchmark, config)

        fi = period("2025-01-01", "2025-03-15")
        later = period("2025-03-15", "2025-05-01")
        report = fi.reconciliation_check(1e-9)
        assert report.is_reconciled
        assert isinstance(report, pf.ReconciliationReport)
        rebuilt = pf.FiAttributionResult.from_json(fi.to_json())
        assert report.to_json() == rebuilt.reconciliation_check(1e-9).to_json()
        linked = pf.campisi_carino_link([fi, later])
        assert (
            linked.to_json()
            == pf.campisi_carino_link([rebuilt, pf.FiAttributionResult.from_json(later.to_json())]).to_json()
        )

        ref = [{"duration": d, "total_return": r} for d, r in ((0.5, 0.01), (1.5, 0.02), (2.5, 0.03))]
        table = pf.cell_returns_from_reference(ref, "UST", {"width": 1.0})
        positions = [{"id": "X", "duration": 1.0, "total_return": 0.025, "weight": "1.0"}]
        table_wire = json.loads(table.to_json())
        assert pf.excess_returns(positions, table).to_json() == pf.excess_returns(positions, table_wire).to_json()
        with pytest.raises(TypeError, match="table must be a list, a dict or a DataFrame, not a string"):
            pf.excess_returns(positions, table.to_json())

        grid_cfg1 = {
            "start": "2025-01-01",
            "end": "2025-04-01",
            "currency": "USD",
            "basis": {
                "portfolio_series_id": "PORT",
                "benchmark_series_id": "BENCH",
                "return_policy": "total_return",
                "valuation": "eod",
                "fx": "USD",
                "fees": "gross",
            },
        }
        grid_cfg2 = {**grid_cfg1, "start": "2025-04-01", "end": "2025-07-01"}
        grid_p = [
            {"cell": "0-3", "sector": "GOVT", "weight": "0.5", "total_return": 0.02},
            {"cell": "3-7", "sector": "CORP", "weight": "0.5", "total_return": 0.03},
        ]
        grid_b = [
            {"cell": "0-3", "sector": "GOVT", "weight": "0.6", "total_return": 0.01},
            {"cell": "3-7", "sector": "CORP", "weight": "0.4", "total_return": 0.02},
        ]
        grid1 = pf.grid_attribution(grid_p, grid_b, grid_cfg1)
        grid2 = pf.grid_attribution(grid_p, grid_b, grid_cfg2)
        assert (
            pf.grid_carino_link([grid1, grid2]).to_json()
            == pf.grid_carino_link([json.loads(grid1.to_json()), json.loads(grid2.to_json())]).to_json()
        )
        with pytest.raises(ValueError, match="is not JSON serializable"):
            pf.grid_carino_link([object()])
