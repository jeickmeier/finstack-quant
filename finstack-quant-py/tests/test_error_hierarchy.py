"""Tests for the shared ``FinstackError`` exception base.

The hierarchy checks assert the base class of every named error.
``TestRealFailuresRaiseTheMappedClass`` also checks exception mapping for
representative failures raised by the extension.
"""

from __future__ import annotations

from datetime import date
import json

import pytest

from finstack_quant.analytics import AnalyticsError, constrained_least_squares
from finstack_quant.calibration import CalibrationEnvelopeError
from finstack_quant.core import FinstackError
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.math import linalg
from finstack_quant.core.money import Money
from finstack_quant.portfolio import (
    ContractLimitExceededError,
    ContractValidationError,
    MalformedContractSchemaError,
    MissingContractVersionError,
    Portfolio,
    PortfolioError,
    PortfolioMetrics,
    PortfolioResult,
    UnsupportedContractVersionError,
    aggregate_full_cashflows,
    apply_scenario_and_revalue,
    attribute_portfolio_pnl,
    scenario_pnl,
    value_portfolio,
)
from finstack_quant.scenarios import ScenarioSpec

REPARENTED_ERRORS = [
    AnalyticsError,
    CalibrationEnvelopeError,
    PortfolioError,
    ContractValidationError,
    UnsupportedContractVersionError,
    MissingContractVersionError,
    MalformedContractSchemaError,
    ContractLimitExceededError,
    linalg.CholeskyError,
]

# A distinctive, non-round total so an accessor that returns a hard-coded or
# defaulted zero is visible. `"0"` would make every equality below `0.0 == 0.0`.
TOTAL_BASE_AMOUNT = 12_345.67

AS_OF = "2025-01-15"


def _result_json() -> str:
    """Build a minimal canonical ``PortfolioResult`` envelope as JSON."""
    return json.dumps({
        "schema_version": 1,
        "valuation": {
            "as_of": "2025-01-01",
            "position_values": {},
            "total_base_currency": {"amount": "12345.67", "currency": "USD"},
            "by_entity": {},
            "fx_collapse_policy": "cashflow_date",
        },
        "metrics": {"aggregated": {}, "by_position": {}},
        "meta": {
            "numeric_mode": "f64",
            "fx_policy_applied": "cashflow_date",
            "rounding": {
                "mode": "bankers",
                "ingest_scale_by_currency": {},
                "output_scale_by_currency": {},
                "tolerances": {"generic_epsilon": 1e-10},
                "version": 1,
            },
        },
    })


def _portfolio_json(base_currency: str = "USD", discount_curve_id: str = "USD-OIS") -> str:
    """Single USD deposit position, parameterised on the two failure levers."""
    return json.dumps({
        "id": "ERR-HIERARCHY",
        "as_of": AS_OF,
        "base_currency": base_currency,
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
                        "fixed_rate": "0.04",
                        "discount_curve_id": discount_curve_id,
                        "attributes": {},
                    },
                },
                "quantity": 1.0,
                "unit": "units",
            }
        ],
    })


def _usd_market() -> MarketContext:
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


def _materialization_bundle(schema: str) -> str:
    """Materialization bundle whose only variable is its contract marker."""
    return json.dumps({
        "schema": schema,
        "portfolio": {
            "id": "materialized",
            "base_currency": "USD",
            "as_of": "2025-01-01",
            "entities": {"entity": {"id": "entity", "name": None}},
        },
        "instruments": [],
        "positions": [],
    })


class TestFinstackErrorBase:
    """``FinstackError`` exists and sits above the named exception families."""

    def test_is_exception_subclass(self) -> None:
        """The base is a real exception type, usable in an ``except`` clause."""
        assert isinstance(FinstackError, type)
        assert issubclass(FinstackError, Exception)

    def test_is_raisable_and_catchable(self) -> None:
        """A bare ``FinstackError`` can be raised and caught."""
        with pytest.raises(FinstackError, match="boom"):
            raise FinstackError("boom")

    def test_derives_from_value_error(self) -> None:
        """The shared base puts ``ValueError`` in every named exception's MRO."""
        assert issubclass(FinstackError, ValueError)

    @pytest.mark.parametrize("error_type", REPARENTED_ERRORS, ids=lambda t: t.__name__)
    def test_named_errors_are_finstack_errors(self, error_type: type[Exception]) -> None:
        """Every reparented exception is caught by ``except FinstackError``."""
        assert issubclass(error_type, FinstackError)
        with pytest.raises(FinstackError):
            raise error_type("failure")

    def test_single_clause_catches_across_domains(self) -> None:
        """One ``except FinstackError`` spans the analytics and portfolio families."""
        caught: list[str] = []
        for error_type in (AnalyticsError, PortfolioError, ContractValidationError):
            try:
                raise error_type("failure")
            except FinstackError as exc:
                caught.append(type(exc).__name__)
        assert caught == ["AnalyticsError", "PortfolioError", "ContractValidationError"]


class TestRealFailuresRaiseTheMappedClass:
    """Real library failures, not hand-raised stand-ins.

    Every assertion above this class is structural: it would keep passing if the
    binding's error *mapping* were reverted to bare ``ValueError``, because the
    exceptions are raised by the test itself. The tests here call into the
    extension until it fails on its own, so they pin the mapping rather than the
    class tree.
    """

    def test_analytics_dimension_mismatch_raises_analytics_error(self) -> None:
        """Analytics input validation surfaces as ``AnalyticsError``."""
        with pytest.raises(AnalyticsError, match="Input dimensions do not match"):
            constrained_least_squares([0.0, 1.0, 1.0], 2, [0.05, 0.02, 0.01], [0.6, 0.3, 0.1])

    def test_analytics_failure_is_still_caught_by_value_error(self) -> None:
        """The same real failure keeps satisfying a pre-existing ``except ValueError``."""
        with pytest.raises(ValueError, match="Input dimensions do not match") as excinfo:
            constrained_least_squares([0.0, 1.0, 1.0], 2, [0.05, 0.02, 0.01], [0.6, 0.3, 0.1])
        assert isinstance(excinfo.value, AnalyticsError)
        assert isinstance(excinfo.value, FinstackError)

    def test_missing_curve_raises_key_error(self) -> None:
        """A position priced off an absent curve is a lookup miss: ``KeyError``.

        The portfolio error carries the kind of the pricing failure it wraps,
        so the class matches ``price_instrument`` on the same position (and the
        WASM error ``kind`` of ``not_found``).
        """
        portfolio = Portfolio.from_json(_portfolio_json(discount_curve_id="MISSING-CURVE"))
        with pytest.raises(KeyError, match="MISSING-CURVE") as excinfo:
            value_portfolio(portfolio, MarketContext())
        assert not isinstance(excinfo.value, PortfolioError)

    def test_missing_fx_matrix_raises_key_error(self) -> None:
        """Collapsing a USD position into an EUR base without FX is a missing FX rate.

        Same portfolio and market as the control, only the base currency
        differs, so the trigger is the absent rate.
        """
        portfolio = Portfolio.from_json(_portfolio_json(base_currency="EUR"))
        with pytest.raises(KeyError, match=r"(?i)fx"):
            value_portfolio(portfolio, _usd_market())

    def test_scenario_paths_raise_key_error_on_a_missing_curve(self) -> None:
        """Scenario revaluation reports a market miss as ``KeyError``, as valuation does."""
        portfolio = Portfolio.from_json(_portfolio_json(discount_curve_id="MISSING-CURVE"))
        scenario = ScenarioSpec.from_json(json.dumps({"id": "NOOP", "operations": []}))
        with pytest.raises(KeyError, match="MISSING-CURVE") as excinfo:
            apply_scenario_and_revalue(portfolio, scenario, MarketContext())
        assert not isinstance(excinfo.value, PortfolioError)
        with pytest.raises(KeyError, match="MISSING-CURVE") as excinfo:
            scenario_pnl(portfolio, [scenario], MarketContext())
        assert not isinstance(excinfo.value, PortfolioError)

    def test_attribution_raises_key_error_on_a_missing_curve(self) -> None:
        """Portfolio attribution reports a market miss as ``KeyError``."""
        portfolio = Portfolio.from_json(_portfolio_json(discount_curve_id="MISSING-CURVE"))
        with pytest.raises(KeyError, match="MISSING-CURVE") as excinfo:
            attribute_portfolio_pnl(portfolio, MarketContext(), MarketContext(), AS_OF, "2025-01-16", "parallel")
        assert not isinstance(excinfo.value, PortfolioError)

    def test_cashflow_collapse_raises_key_error_on_missing_fx(self) -> None:
        """Collapsing USD cashflows into EUR with no FX is a missing FX rate."""
        cashflows = aggregate_full_cashflows(Portfolio.from_json(_portfolio_json()), _usd_market())
        with pytest.raises(KeyError, match=r"(?i)fx") as excinfo:
            cashflows.collapse_to_base_by_date_kind(_usd_market(), "EUR", AS_OF)
        assert not isinstance(excinfo.value, PortfolioError)

    def test_the_same_market_prices_cleanly_in_the_native_base(self) -> None:
        """Control for the two portfolio triggers: neither fixture is simply broken."""
        valuation = value_portfolio(Portfolio.from_json(_portfolio_json()), _usd_market())
        assert len(valuation) == 1

    def test_bad_contract_marker_raises_contract_validation_error(self) -> None:
        """An unknown persisted-contract version is a ``ContractValidationError``."""
        bundle = _materialization_bundle("finstack_quant.portfolio_materialization/99")
        with pytest.raises(ContractValidationError, match="validation failed with") as excinfo:
            Portfolio.from_materialization(bundle)
        # The structured report is the reason this class exists at all.
        report = excinfo.value.report
        assert len(report) == 1
        assert report[0]["severity"] == "error"
        assert "finstack_quant.portfolio_materialization/99" in report[0]["message"]

    def test_contract_failure_is_still_caught_by_value_error(self) -> None:
        """The contract family stayed inside ``ValueError`` too."""
        bundle = _materialization_bundle("not-a-contract-marker")
        with pytest.raises(ValueError, match="validation failed with") as excinfo:
            Portfolio.from_materialization(bundle)
        assert isinstance(excinfo.value, ContractValidationError)
        assert isinstance(excinfo.value, FinstackError)

    def test_non_positive_definite_matrix_raises_runtime_error(self) -> None:
        """``cholesky_decomposition`` maps a non-SPD factorisation failure to ``RuntimeError``."""
        with pytest.raises(RuntimeError, match=r"(?i)positive semi-definite") as excinfo:
            linalg.cholesky_decomposition([[1.0, 2.0], [2.0, 1.0]])
        assert not isinstance(excinfo.value, linalg.CholeskyError)
        assert not isinstance(excinfo.value, ValueError)

    def test_cholesky_validation_failure_is_still_caught_by_value_error(self) -> None:
        """``CholeskyError`` on asymmetric input sits under ``ValueError`` and ``FinstackError``."""
        with pytest.raises(ValueError, match=r"(?i)symmetric") as excinfo:
            linalg.cholesky_decomposition([[1.0, 0.5], [0.4, 1.0]])
        assert isinstance(excinfo.value, linalg.CholeskyError)
        assert isinstance(excinfo.value, FinstackError)

    def test_a_positive_definite_matrix_still_factorises(self) -> None:
        """Control: the trigger above fails on the matrix, not on the call shape."""
        lower = linalg.cholesky_decomposition([[4.0, 2.0], [2.0, 5.0]])
        assert lower[0][0] == pytest.approx(2.0)

    def test_one_clause_catches_every_real_finstack_failure(self) -> None:
        """``except FinstackError`` spans real analytics and contract failures."""
        triggers = [
            lambda: constrained_least_squares([0.0, 1.0, 1.0], 2, [0.05, 0.02, 0.01], [0.6, 0.3, 0.1]),
            lambda: Portfolio.from_materialization(_materialization_bundle("bad-marker")),
        ]
        caught: list[str] = []
        for trigger in triggers:
            try:
                trigger()
            except FinstackError as exc:
                caught.append(type(exc).__name__)
        assert caught == [
            "AnalyticsError",
            "ContractValidationError",
        ]


class TestBackwardCompatibility:
    """Pre-existing ``except`` clauses must keep behaving identically."""

    def test_analytics_error_still_caught_by_value_error(self) -> None:
        """``AnalyticsError`` documented itself as a ``ValueError``; it still is."""
        assert issubclass(AnalyticsError, ValueError)
        with pytest.raises(ValueError, match="invalid analytics input"):
            raise AnalyticsError("invalid analytics input")

    @pytest.mark.parametrize("error_type", REPARENTED_ERRORS, ids=lambda t: t.__name__)
    def test_reparented_errors_still_caught_by_value_error(self, error_type: type[Exception]) -> None:
        """Inserting ``FinstackError`` kept ``ValueError`` in every MRO."""
        assert issubclass(error_type, ValueError)
        with pytest.raises(ValueError, match="failure"):
            raise error_type("failure")

    def test_contract_subclasses_keep_their_intermediate_base(self) -> None:
        """The contract family kept its own two-level shape."""
        for error_type in (
            UnsupportedContractVersionError,
            MissingContractVersionError,
            MalformedContractSchemaError,
            ContractLimitExceededError,
        ):
            assert issubclass(error_type, ContractValidationError)

    def test_currency_mismatch_still_raises_value_error(self) -> None:
        """Bare ``ValueError`` from core mapping helpers was not reclassified."""
        with pytest.raises(ValueError, match=r"(?i)currency|mismatch"):
            Money(100.0, Currency("USD")) + Money(50.0, Currency("EUR"))

    def test_unclassified_core_errors_stay_outside_the_tree(self) -> None:
        """Core still raises bare ``ValueError``, not a ``FinstackError`` subclass.

        Reclassifying these would silently change the exception type at every
        existing call site, so they were deliberately left alone.
        """
        with pytest.raises(ValueError, match=r"(?i)currency|mismatch") as exc_info:
            Money(100.0, Currency("USD")) + Money(50.0, Currency("EUR"))
        assert not isinstance(exc_info.value, FinstackError)


class TestResultAccessors:
    """Scalar accessors live on ``PortfolioResult`` itself.

    The free ``portfolio_result_*`` functions were removed as duplicates.
    """

    def test_total_value_property(self) -> None:
        result = PortfolioResult.from_json(_result_json())
        assert result.valuation.total_value == pytest.approx(TOTAL_BASE_AMOUNT)

    def test_metric_totals_through_metrics(self) -> None:
        metrics = {
            "dv01": {
                "metric_id": "dv01",
                "basis": {"aggregation": "native_money", "shock": "direct_rate"},
                "currency": "USD",
                "total": 12.5,
                "by_entity": {},
            }
        }
        totals = PortfolioMetrics.from_json(json.dumps({"aggregated": metrics, "by_position": {}}))
        assert totals.get_total("dv01") == pytest.approx(12.5)
        assert totals.require_total("dv01") == pytest.approx(12.5)
        assert totals.get_total("absent") is None
        inconsistent = json.loads(_result_json())
        inconsistent["metrics"]["aggregated"] = metrics
        with pytest.raises(ValueError, match="metrics"):
            PortfolioResult.from_json(json.dumps(inconsistent))

    def test_require_total_raises_key_error(self) -> None:
        result = PortfolioResult.from_json(_result_json())
        with pytest.raises(KeyError):
            result.metrics.require_total("absent")

    def test_typed_components_round_trip(self) -> None:
        result = PortfolioResult.from_json(_result_json())
        rebuilt = PortfolioResult(result.valuation)
        assert rebuilt.valuation.total_value == pytest.approx(result.valuation.total_value)
        assert "rounding" in rebuilt.meta
