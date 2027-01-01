"""JSON text is refused by every parameter that has another form.

A ``str`` argument is a value: a label, a code, a date, an id. It is not read
as a JSON document. A holder of JSON text calls a named loader first
(``T.from_json``, or ``json.loads`` where the
parameter takes a ``dict``). Every case in ``CASES`` names one parameter that
once read JSON text and pins two things: the function raises ``rejects_text``
for the text, valid or malformed, and the loader route still works.

The ``scenario_spec_validator`` case pins the text contract of
``validate_scenario_spec_json`` in ``differs`` (ruling J).

The ``market_datum_*_class_loader`` cases pin a loader that does not apply. A
datum class ``from_json`` does not read the ``kind``-tagged document that
``market_data`` takes, so both routes raise there and ``json.loads`` is the
loader (ruling E).

The last section probes every builder in the package rather than a chosen
list: no one-argument builder setter may tell JSON text from text that is not
JSON.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
import datetime as dt
import importlib
import json
import pkgutil
import re
import types
from typing import Any

import pytest

from finstack_quant import cashflows, covenants, features
from finstack_quant.attribution import AttributionInputs, attribute_pnl
from finstack_quant.calibration import (
    CalibrationConfig,
    CalibrationEnvelope,
    CalibrationPlan,
    CalibrationResultEnvelope,
    CalibrationStep,
    CdsQuote,
    CdsTrancheQuote,
    DiscountCurveParams,
    FxSpotDatum,
    InflationQuote,
    PriceDatum,
    RateQuote,
    VolQuote,
    XccyQuote,
    calibrate,
    dry_run,
    validate_calibration,
)
from finstack_quant.cashflows import build_cashflow_schedule
from finstack_quant.cashflows.builder import CashFlowSchedule
from finstack_quant.core import dates as core_dates
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.covenants import (
    CovenantEngine,
    CovenantTemplate,
    covenant_template,
)
from finstack_quant.features import PanelTransformSpec, transform_panel
from finstack_quant.margin import CsaSpec, OtcMarginSpec
from finstack_quant.models import HestonParams, bs_price, heston_price
from finstack_quant.models.factor import FactorCovarianceMatrix, FactorModelConfig, SensitivityMatrix
from finstack_quant.models.factor.risk import decompose_factors, position_risk_report
from finstack_quant.portfolio import (
    DurationCellTable,
    FactorModel,
    MetricExpr,
    Objective,
    PerPositionMetric,
    Portfolio,
    PortfolioAttribution,
    PortfolioCashflows,
    PortfolioOptimizationSpec,
    PortfolioValuation,
    Position,
    aggregate_full_cashflows,
    aggregate_metrics,
    allocate_weights,
    attribute_portfolio_pnl,
    brinson_fachler,
    cell_returns_from_reference,
    excess_returns,
    replay_portfolio,
    twrr_linked,
    value_portfolio,
)
from finstack_quant.scenarios import (
    HierarchyTarget,
    OperationSpec,
    ScenarioSpec,
    apply_scenario,
    validate_scenario_spec_json,
)
from finstack_quant.statements import (
    CheckReport,
    CheckSuiteSpec,
    Evaluator,
    FinancialModelSpec,
    ModelBuilder,
    MonteCarloConfig,
    RollupSpec,
    StatementResult,
)
from finstack_quant.statements_analytics import (
    CompanyMetrics,
    CorkscrewReport,
    CorporateDcfRequest,
    CreditPolicy,
    DcfInputs,
    DcfOptions,
    DcfProjection,
    ParameterSpec,
    PeerSet,
    ScenarioSet,
    ScoringDimension,
    SensitivityConfig,
    SensitivityResult,
    StatementValuationCut,
    TerminalFcffBasis,
    TerminalValueSpec,
    ThreeStatementPolicy,
    VarianceConfig,
    capital_structure_summary,
    evaluate_dcf,
    evaluate_scenario_set,
    generate_tornado_entries,
    relative_value_report,
    render_check_report_text,
    run_checks,
    run_credit_underwriting_checks,
    run_sensitivity,
    run_three_statement_checks,
    run_variance,
    score_relative_value,
)
from finstack_quant.valuations import calculate_var
from finstack_quant.valuations.composite import (
    CompositeHistoryResult,
    CompositeLegSpec,
    CompositeSpec,
    RebalanceRule,
    WeightingMethod,
    history_from_spec,
)
from finstack_quant.valuations.instruments import (
    AssetPool,
    Bond,
    CallPutSchedule,
    CdsIndex,
    CdsIndexConstituent,
    CdsOption,
    ConversionSpec,
    ConvertibleBond,
    HedgeSwap,
    InterestRateSwap,
    MarketHistory,
    MetricPricingOverrides,
    PremiumLegSpec,
    ProtectionLegSpec,
    RevolvingCredit,
    StructuredCredit,
    TermLoan,
    price_instrument,
    tranche_metrics,
    validate_instrument_json,
)

AS_OF = dt.date(2025, 1, 15)
QUARTERS = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]

# Text that is not JSON, then valid JSON of four wrong shapes.
MALFORMED: Mapping[str, str] = {
    "not-json": "{",
    "empty-object": "{}",
    "empty-array": "[]",
    "number": "1",
    "unknown-field": '{"__probe__": 1}',
}


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------


def _market() -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))


def _bond(bond_id: str = "B1") -> Bond:
    from tests._bond_factory import make_fixed_bond

    return make_fixed_bond(
        bond_id, Money(1_000_000.0, "USD"), 0.05, dt.date(2024, 1, 15), dt.date(2034, 1, 15), "none", "USD-OIS"
    )


def _built_bond(setter: str, value: Any) -> Bond:
    """A complete bond from ``Bond.builder()`` with one setter given ``value``."""
    builder = (
        Bond
        .builder()
        .id("B1")
        .notional(Money(1_000_000.0, "USD"))
        .issue_date(dt.date(2024, 1, 15))
        .maturity(dt.date(2034, 1, 15))
        .discount_curve_id("USD-OIS")
        .quote_compounding("semi_annual")
    )
    if setter != "cashflow_spec":
        builder = builder.cashflow_spec(_bond().cashflow_spec)
    return getattr(builder, setter)(value).build()


def _cashflow_spec_text() -> str:
    spec = _bond().cashflow_spec
    spec["fixed"]["rate"] = "0.0625"
    return json.dumps(spec)


def _portfolio() -> Portfolio:
    return (
        Portfolio
        .builder("book", "USD", AS_OF)
        .entity("ACME")
        .position(Position("P1", _bond(), 1.0, entity_id="ACME", unit="face_value"))
        .tag("desk", "rates")
        .build()
    )


def _portfolio_text_with_unknown_entity() -> str:
    """A spec that parses and then fails to build: the two stages map errors separately."""
    spec = json.loads(_portfolio().to_json())
    spec["positions"][0]["entity_id"] = "NOPE"
    return json.dumps(spec)


def _scenario() -> ScenarioSpec:
    return ScenarioSpec("up25", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", 25.0)])


def _hierarchy_target() -> HierarchyTarget:
    tag_filter = {"predicates": [{"equals": {"key": "sector", "value": "financials"}}, {"exists": {"key": "region"}}]}
    return HierarchyTarget(["Credit", "US"], tag_filter)


def _model() -> FinancialModelSpec:
    builder = ModelBuilder("borrower")
    builder.periods("2025Q1..Q4", None)
    builder.value("ebitda", list(zip(QUARTERS, [100_000.0, 110_000.0, 120_000.0, 130_000.0], strict=True)))
    builder.value("cash", [(quarter, 150_000.0) for quarter in QUARTERS])
    builder.add_debt("SR", _bond("SR"))
    return builder.build()


def _results() -> StatementResult:
    return Evaluator().evaluate(_model())


def _results_text_with_schema_version(version: int) -> str:
    wire = json.loads(_results().to_json())
    wire["schema_version"] = version
    return json.dumps(wire)


def _capital_structure(results: Any, model: Any) -> Any:
    return capital_structure_summary(results, model, {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"})


def _company(name: str, **metrics: float) -> CompanyMetrics:
    return CompanyMetrics(name, metrics, meta={"gics_sector": "energy"})


def _relative_value(subject: Any) -> Any:
    universe = [
        _company("P1", leverage=1.0, oas_bp=100.0, enterprise_value=800.0, ebitda=100.0),
        _company("P2", leverage=2.0, oas_bp=200.0, enterprise_value=900.0, ebitda=100.0),
        _company("P3", leverage=3.0, oas_bp=310.0, enterprise_value=1200.0, ebitda=100.0),
        _company("P4", leverage=4.0, oas_bp=380.0, enterprise_value=500.0),
    ]
    config = {
        "filter": {
            "gics_sectors": ["energy"],
            "gics_industries": [],
            "countries": [],
            "market_cap_min": None,
            "market_cap_max": None,
            "ratings": [],
            "required_tags": [],
            "excluded_tags": [],
            "selectors": [],
        },
        "period_basis": "ltm",
        "dimensions": [
            {
                "label": "Spread vs Leverage",
                "y_extractor": {"named": "oas_bp"},
                "x_extractor": {"named": "leverage"},
                "weight": 0.7,
            },
            {
                "label": "EV/EBITDA",
                "y_extractor": {"multiple": "ev_ebitda"},
                "weight": 0.3,
                "direction": "higher_is_rich",
            },
        ],
        "multiples": ["ev_ebitda"],
    }
    return relative_value_report(subject, universe, config)


def _calibration_envelope(quote_set: str = "shared") -> str:
    """A one-deposit discount calibration; any ``quote_set`` but ``"shared"`` is undefined."""
    return json.dumps({
        "schema": "finstack_quant.calibration/1",
        "plan": {
            "id": "plan",
            "description": None,
            "quote_sets": {"shared": ["D"]},
            "steps": [
                {
                    "id": "USD-OIS",
                    "quote_set": quote_set,
                    "kind": "discount",
                    "curve_id": "USD-OIS",
                    "currency": "USD",
                    "base_date": "2026-05-08",
                }
            ],
            "settings": {},
        },
        "market_data": [
            {
                "kind": "rate_quote",
                "type": "deposit",
                "id": "D",
                "index": "USD-Deposit",
                "pillar": {"tenor": {"count": 1, "unit": "years"}},
                "rate": 0.03,
            }
        ],
    })


def _market_history_text() -> str:
    def shift(size: float) -> list[dict[str, Any]]:
        factor = {"type": "discount_rate", "curve_id": "USD-OIS", "tenor_years": 5.0, "grid_years": [3.0, 5.0, 7.0]}
        return [{"factor": factor, "shift": size}]

    scenarios = [
        {"date": "2024-01-12", "shifts": shift(0.0010)},
        {"date": "2024-01-11", "shifts": shift(-0.0005)},
        {"date": "2024-01-10", "shifts": shift(0.0020)},
    ]
    return MarketHistory(AS_OF, scenarios).to_json()


HESTON_CONTRACT = {
    "spot": 100.0,
    "strike": 100.0,
    "rate": 0.05,
    "dividend_yield": 0.02,
    "time_to_expiry": 1.0,
    "option_type": "call",
}
HESTON_PARAMS = {"v0": 0.04, "kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7}
OPTION_MARKET = {
    "spot": 100.0,
    "strike": 110.0,
    "rate": 0.03,
    "dividend_yield": 0.01,
    "volatility": 0.25,
    "time_to_expiry": 0.75,
    "option_type": "call",
}
BRINSON_CONFIG = {
    "start": "2025-01-01",
    "end": "2025-04-01",
    "currency": "USD",
    "basis": {
        "portfolio_series_id": "PORT",
        "benchmark_series_id": "BENCH",
        "return_policy": "total_return",
        "valuation": "dirty settlement",
        "fx": "native USD",
        "fees": "net of fees",
    },
}

BRINSON_SECTORS = [
    {
        "sector": "TECH",
        "portfolio_weight": "0.60",
        "benchmark_weight": "0.40",
        "portfolio_return": 0.08,
        "benchmark_return": 0.06,
    },
    {
        "sector": "ENERGY",
        "portfolio_weight": "0.40",
        "benchmark_weight": "0.60",
        "portfolio_return": 0.01,
        "benchmark_return": 0.03,
    },
]
# The only tranche of `StructuredCredit.example()`.
TRANCHE_ID = "CLONOTES-A"


# ---------------------------------------------------------------------------
# Fixtures for the classes found by reading the bindings, not the stubs
# ---------------------------------------------------------------------------


# Value nodes of `_analysis_model`: the lines the built-in check suites map.
ANALYSIS_VALUES = {
    "revenue": (100.0, 110.0),
    "cost": (60.0, 65.0),
    "cash": (10.0, 15.0),
    "assets": (100.0, 105.0),
    "liabilities": (60.0, 60.0),
    "equity": (40.0, 45.0),
    "retained_earnings": (5.0, 10.0),
    "net_income": (5.0, 5.0),
    "total_debt": (60.0, 60.0),
    "ebitda": (20.0, 22.0),
    "interest_expense": (2.0, 2.0),
}


def _analysis_model(revenue_q1: float = 100.0) -> FinancialModelSpec:
    """Two quarters of `ANALYSIS_VALUES` and one computed line, ``profit``."""
    builder = ModelBuilder("analysis")
    builder.periods("2025Q1..Q2", "2025Q1")
    for node, (first, second) in ANALYSIS_VALUES.items():
        builder.value(node, [("2025Q1", revenue_q1 if node == "revenue" else first), ("2025Q2", second)])
    builder.compute("profit", "revenue - cost")
    return builder.build()


def _sensitivity_config() -> SensitivityConfig:
    return SensitivityConfig("diagonal", [ParameterSpec("revenue", "2025Q2", 110.0, [100.0, 110.0, 120.0])], ["profit"])


def _variance(config: Any) -> Any:
    return run_variance(Evaluator().evaluate(_analysis_model()), Evaluator().evaluate(_analysis_model(105.0)), config)


CHECK_SUITE = {
    "name": "s",
    "builtin_checks": [],
    "formula_checks": [
        {
            "id": "pos",
            "name": "positive",
            "category": "internal_consistency",
            "severity": "error",
            "mode": "predicate",
            "scope": "all_periods",
            "formula": "revenue > 100",
            "message_template": "bad {period}",
        }
    ],
}
SCORING_DIMENSION = {
    "label": "Spread vs Leverage",
    "y_extractor": {"named": "oas_bp"},
    "x_extractor": {"named": "leverage"},
    "weight": 1.0,
}


def _peer_set() -> dict[str, Any]:
    peers = [("P1", 1.0, 100.0), ("P2", 2.0, 210.0), ("P3", 3.0, 300.0)]
    return {
        "subject": json.loads(_company("SUBJ", leverage=2.0, oas_bp=250.0).to_json()),
        "peers": [json.loads(_company(name, leverage=lev, oas_bp=oas).to_json()) for name, lev, oas in peers],
        "period_basis": "ltm",
    }


def _dcf_model() -> FinancialModelSpec:
    builder = ModelBuilder("dcf")
    builder.periods("2025..2026", None).source_snapshot("dcf-test-forecast")
    builder.value_money("ufcf", {"2025": Money(100.0, "USD"), "2026": Money(110.0, "USD")})
    builder.with_meta("currency", "USD")
    return builder.build()


def _dcf_request(terminal_value: TerminalValueSpec, options: DcfOptions | None = None) -> CorporateDcfRequest:
    return CorporateDcfRequest(
        cut=StatementValuationCut("2025-01-01", "2025-01-01", "USD"),
        inputs=DcfInputs(wacc=0.10, terminal_value=terminal_value, net_debt_override=0.0),
        projection=DcfProjection(
            terminal_date="2026-12-31",
            normalized_annual_fcff=TerminalFcffBasis.trailing_additive(),
        ),
        options=options,
    )


def _calibration_plan(settings: Any = None) -> CalibrationPlan:
    step = CalibrationStep("USD-OIS", DiscountCurveParams(currency="USD", base_date="2026-05-08"), quote_set="shared")
    return CalibrationPlan([step], quote_sets={"shared": ["D"]}, settings=settings)


def _envelope_with_datum(datum: Any) -> CalibrationEnvelope:
    return CalibrationEnvelope(_calibration_plan(), market_data=[datum])


def _datum_text(make: Callable[[], Any]) -> str:
    """A datum as an envelope writes it and as ``market_data`` reads it: tagged with ``kind``."""
    return json.dumps(_envelope_with_datum(make()).market_data[0])


def _prior_curve_text() -> str:
    """A calibrated discount curve as a ``prior_market`` object: tagged with ``kind``."""
    curve = json.loads(calibrate(json.loads(_calibration_envelope())).market.to_json())["curves"][0]
    del curve["type"]
    return json.dumps({"kind": "discount_curve", **curve})


# Each calibration datum class with a valid instance.
MARKET_DATUMS: dict[str, tuple[Any, Callable[[], Any]]] = {
    "rate_quote": (RateQuote, lambda: RateQuote.deposit("D", "USD-Deposit", "1Y", 0.03)),
    "cds_quote": (CdsQuote, lambda: CdsQuote.par_spread("c5y", "ACME", "USD", "xr14", "5Y", 125.0, 0.4)),
    "vol_quote": (VolQuote, lambda: VolQuote.option_vol("v1", "SPX", "2026-01-15", 100.0, 0.2)),
    "inflation_quote": (
        InflationQuote,
        lambda: InflationQuote.inflation_swap("zc5y", "2031-05-08", 0.025, "USA-CPI-U", "USD"),
    ),
    "xccy_quote": (XccyQuote, lambda: XccyQuote("x5y", "EUR-USD", "5Y", -12.5, spot_fx=1.1)),
    "cds_tranche_quote": (
        CdsTrancheQuote,
        lambda: CdsTrancheQuote({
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
    ),
    "fx_spot_datum": (FxSpotDatum, lambda: FxSpotDatum("EURUSD", "EUR", "USD", 1.1)),
    "price_datum": (PriceDatum, lambda: PriceDatum("AAPL", 187.5)),
}

PANEL_TRANSFORM = {
    "values": [10.0, 12.0, 20.0, 21.0],
    "time_key": ["1", "2", "1", "2"],
    "operations": [{"name": "rank", "family": "cross_sectional", "op": "rank"}],
}
POSITION_RISK_REQUEST = {
    "horizon_years": 1.0,
    "units": "USD",
    "position_ids": ["A", "B"],
    "source": {
        "kind": "parametric",
        "weights": [100.0, 200.0],
        "covariance": [[0.04, 0.01], [0.01, 0.09]],
        "compute_incremental": True,
    },
    "confidence": 0.975,
    "budget": {"targets": {"A": 0.4, "B": 0.6}, "utilization_threshold": 1.2},
}
FACTOR_BASIS = {
    "reporting_currency": "EUR",
    "horizon_years": 1.0,
    "sensitivity_units": ["rates_bp", "equity_pct"],
    "covariance_units": ["rates_bp", "equity_pct"],
}
FACTOR_COVARIANCE = {"factor_ids": ["F", "G"], "n": 2, "data": [0.04, 0.01, 0.01, 0.09]}
FACTOR_MODEL = {
    "factors": [
        {
            "id": "usd_rates",
            "factor_type": "rates",
            "market_mapping": {"curve_parallel": {"curve_ids": ["USD-OIS"], "units": "rate_bp"}},
            "description": "Parallel USD rates shift",
        }
    ],
    "covariance": {"factor_ids": ["usd_rates"], "n": 1, "data": [0.0001]},
    "matching": {"mapping_table": [{"dependency_filter": {}, "attribute_filter": {}, "factor_id": "usd_rates"}]},
    "risk_measure": "variance",
    "horizon_years": 1.0,
    "bump_config": {"rates_bp": 1.0},
}
WEIGHT_ALLOCATION = {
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
        "sampling": "daily",
        "cutoff": "2025-01-05",
        "fees": "net",
        "flows": "external flows removed",
        "currency": "USD",
    },
}
EXCESS_RETURN_POSITIONS = [
    {"id": "B1", "weight": "0.5", "duration": 0.5, "total_return": 0.03},
    {"id": "B2", "weight": "0.5", "duration": 1.5, "total_return": 0.025},
]


def _swap_with_margin(margin_spec: Any) -> InterestRateSwap:
    trade = InterestRateSwap.example()
    return (
        InterestRateSwap
        .builder()
        .id("IRS")
        .notional(trade.notional)
        .fixed_leg(trade.fixed_leg)
        .float_leg(trade.float_leg)
        .side(trade.to_dict()["side"])
        .margin_spec(margin_spec)
        .build()
    )


def _sensitivities() -> SensitivityMatrix:
    wire = {
        "base_currency": "EUR",
        "position_ids": ["A", "B"],
        "factor_ids": ["F", "G"],
        "data": [[2.0, 1.0], [3.0, -1.0]],
    }
    return SensitivityMatrix.from_json(json.dumps(wire))


def _attribution_inputs_text() -> str:
    next_day = AS_OF + dt.timedelta(days=1)
    later = MarketContext().insert(DiscountCurve.flat("USD-OIS", next_day, 0.042, "act_365f"))
    return json.dumps({
        "market_t0": json.loads(_market().to_json()),
        "market_t1": json.loads(later.to_json()),
        "as_of_t0": AS_OF.isoformat(),
        "as_of_t1": next_day.isoformat(),
        "method": "parallel",
    })


def _cell_table_text() -> str:
    reference = [
        {"duration": 0.5, "total_return": 0.01},
        {"duration": 1.5, "total_return": 0.02},
        {"duration": 2.5, "total_return": 0.03},
    ]
    return cell_returns_from_reference(reference, "UST", {"width": 1.0}).to_json()


def _factor_stress(config: Any) -> Any:
    return FactorModel.from_config(config).factor_stress(_portfolio(), _market(), AS_OF, [("usd_rates", 1.0)])


def _snapshots_text() -> str:
    next_day = AS_OF + dt.timedelta(days=1)
    later = MarketContext().insert(DiscountCurve.flat("USD-OIS", next_day, 0.041, "act_365f"))
    return json.dumps([
        {"date": AS_OF.isoformat(), "market": json.loads(_market().to_json())},
        {"date": next_day.isoformat(), "market": json.loads(later.to_json())},
    ])


def _optimization_spec(portfolio: Any) -> PortfolioOptimizationSpec:
    objective = Objective.maximize(MetricExpr.weighted_sum(PerPositionMetric.pv_base()))
    return PortfolioOptimizationSpec(portfolio, objective)


def _asset_pool() -> AssetPool:
    return AssetPool("P", "clo", "USD")


def _deal_with_hedges(hedges: Any) -> StructuredCredit:
    example = StructuredCredit.example()
    return (
        StructuredCredit
        .builder()
        .id("CLO-HEDGED")
        .deal_type("clo")
        .pool(example.pool)
        .tranches(example.tranches)
        .closing_date(dt.date(2024, 1, 1))
        .first_payment_date(dt.date(2024, 4, 1))
        .maturity(dt.date(2034, 1, 1))
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .discount_curve_id("USD-OIS")
        .credit_model(example.credit_model)
        .hedge_swaps(hedges)
        .build()
    )


def _index_with_constituents(constituents: Any) -> CdsIndex:
    premium = PremiumLegSpec(
        start=dt.date(2024, 3, 20),
        end=dt.date(2029, 6, 20),
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        coupon_bp="100",
        discount_curve_id="USD-OIS",
        business_day_convention="following",
        date_regime="standard",
    )
    return (
        CdsIndex
        .builder()
        .include_valuation_date_cashflows(False)
        .id("CDX-CONS")
        .index_name("CDX.NA.IG")
        .series(42)
        .version(1)
        .notional(Money(10_000_000.0, "USD"))
        .index_factor(1.0)
        .side("pay")
        .convention("isda_na")
        .premium_leg(premium)
        .protection_leg(ProtectionLegSpec("CORP-HAZARD", 0.4, 3))
        .pricing("constituents")
        .constituents(constituents)
        .build()
    )


def _constituents_text() -> str:
    row = json.loads(CdsIndexConstituent("ACME-CORP", 0.4, "CORP-HAZARD", 0.5).to_json())
    other = json.loads(CdsIndexConstituent("BETA-CORP", 0.4, "BETA-HAZARD", 0.5).to_json())
    return json.dumps([row, other])


def _covenant_reports(metrics: Any) -> dict[str, str]:
    from decimal import Decimal

    from finstack_quant.covenants import ConsequenceConflictPolicy

    terms = lambda label: {  # noqa: E731
        "label": label,
        "scope": "maintenance",
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": None,
        "consequences": [],
    }
    policy = ConsequenceConflictPolicy(
        rate_increase="cumulative",
        cash_sweep="max_fraction",
        cash_trap="max_fraction",
        accelerate_maturity="earliest_date",
    )
    template = CovenantTemplate.lbo_standard(
        debt_to_ebitda={
            "terms": terms("max_debt_ebitda"),
            "threshold": 6.0,
            "metric_id": "debt_to_ebitda",
            "denominator_metric_id": "ebitda",
        },
        interest_coverage={
            "terms": terms("min_interest_coverage"),
            "threshold": 2.0,
            "metric_id": "interest_coverage",
            "denominator_metric_id": "interest_expense",
        },
        fixed_charge_coverage={
            "terms": terms("min_fcc"),
            "threshold": 1.1,
            "metric_id": "fixed_charge_coverage",
            "denominator_metric_id": "fixed_charges",
        },
        max_capex={"terms": terms("max_capex"), "threshold": Decimal("50000000"), "metric_id": "capex"},
        conflict_policy=policy,
    )
    engine = {
        "specs": [json.loads(covenant_template(template)[0].to_json())],
        "breach_history": [],
        "windows": [],
        "waivers": [],
    }
    reports = CovenantEngine.from_json(json.dumps(engine)).evaluate(metrics, "2026-03-31", "maintenance")
    return {key: report.to_json() for key, report in reports.items()}


def _validation_report(scenario: Any) -> tuple[Any, ...]:
    report = validate_scenario_spec_json(scenario)
    return (report.valid, report.errors, report.operation_count)


# ---------------------------------------------------------------------------
# The table
# ---------------------------------------------------------------------------


def _to_json(result: Any) -> str:
    return result.to_json()


def _itself(result: Any) -> Any:
    return result


def _json_without_eval_time(result: Any) -> Any:
    """Parsed ``to_json()`` without ``eval_time_ms``, the wall-clock time an evaluation took."""

    def drop(node: dict[str, Any]) -> dict[str, Any]:
        return {key: value for key, value in node.items() if key != "eval_time_ms"}

    return json.loads(result.to_json(), object_hook=drop)


@dataclass(frozen=True)
class Case:
    """One parameter that once read JSON text, and the loader a holder of text calls first."""

    id: str
    # The function under test, as a function of the one parameter under test.
    call: Callable[[Any], Any]
    # What a holder of JSON text calls first.
    loader: Callable[[str], Any]
    # Valid JSON text for the parameter.
    text: Callable[[], str]
    # Exact comparable form of a result. The one run-time field in any result
    # compared here is `eval_time_ms`, which `_json_without_eval_time` removes.
    stable: Callable[[Any], Any] = _to_json
    malformed: Mapping[str, str] = field(default_factory=lambda: MALFORMED)
    # Labels in `malformed` that are a valid (empty) value for this parameter on
    # both routes; every other label must raise on both.
    accepted: frozenset[str] = frozenset()
    # The exception the function raises for JSON text, valid or malformed. Where
    # the parameter is an enum, a label string is still a value. `None` where
    # the outcome of the text route is pinned in `differs`: the three cases
    # that keep their text form, and the datum class loaders.
    rejects_text: type[Exception] | None = None
    # Where the two routes are compared: a label of `malformed`, or `"valid"`
    # for the valid text, to what each route does, as
    # `(via the loader, via the text)`. Each is `"accepted"` or the name of the
    # exception type raised. The owner ruled on every entry on 2026-11-26.
    differs: Mapping[str, tuple[str, str]] = field(default_factory=dict)
    # The ruling that covers `differs`.
    ruling: str = ""


# The owner's rulings of 2026-11-26 that still apply: the three cases that keep
# their text form, and the datum loader. The other differences the sweep found
# (C, D, G, I) belonged to text arms that are now removed.
RULING_E = (
    "E: `market_data` takes the `kind`-tagged datum, which the class loader does not read; `json.loads` is its loader."
)
RULING_J = (
    "J: `validate_scenario_spec_json` keeps its text form; it reports on a spec that `ScenarioSpec.from_json` rejects."
)

CASES = [
    # --- One case per typed class: each class has its own loader. ---
    Case(
        "market_context",
        lambda market: price_instrument(_bond(), market, AS_OF, metrics=["dv01", "ytm"]),
        MarketContext.from_json,
        lambda: _market().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "financial_model_spec",
        lambda model: _capital_structure(_results(), model),
        FinancialModelSpec.from_json,
        lambda: _model().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "financial_model_spec_in_scenario",
        lambda model: apply_scenario(_scenario(), _market(), AS_OF, model=model),
        FinancialModelSpec.from_json,
        lambda: _model().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "statement_result",
        lambda results: _capital_structure(results, _model()),
        StatementResult.from_json,
        lambda: _results().to_json(),
        malformed={**MALFORMED, "unsupported-schema-version": _results_text_with_schema_version(999)},
        rejects_text=TypeError,
    ),
    Case(
        "portfolio",
        lambda portfolio: value_portfolio(portfolio, _market()),
        Portfolio.from_json,
        lambda: _portfolio().to_json(),
        malformed={**MALFORMED, "unknown-entity": _portfolio_text_with_unknown_entity()},
        rejects_text=TypeError,
    ),
    Case(
        "portfolio_valuation",
        aggregate_metrics,
        PortfolioValuation.from_json,
        lambda: value_portfolio(_portfolio(), _market()).to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "scenario_spec",
        lambda scenario: apply_scenario(scenario, _market(), AS_OF),
        ScenarioSpec.from_json,
        lambda: _scenario().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "hierarchy_target",
        lambda target: OperationSpec.hierarchy_curve_parallel_bp("par_cds", target, 50.0, "USD-OIS"),
        HierarchyTarget.from_json,
        lambda: _hierarchy_target().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "structured_credit",
        lambda deal: tranche_metrics(deal, TRANCHE_ID, _market(), AS_OF),
        StructuredCredit.from_json,
        lambda: StructuredCredit.example().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "finstack_config",
        lambda config: apply_scenario(_scenario(), _market(), AS_OF, config=config),
        FinstackConfig.from_json,
        lambda: FinstackConfig().with_output_scale("USD", 4).to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "calibration_envelope_calibrate",
        calibrate,
        CalibrationEnvelope.from_json,
        _calibration_envelope,
        malformed={**MALFORMED, "undefined-quote-set": _calibration_envelope("missing")},
        rejects_text=TypeError,
    ),
    Case(
        "calibration_envelope_validate_calibration",
        validate_calibration,
        CalibrationEnvelope.from_json,
        _calibration_envelope,
        malformed={**MALFORMED, "undefined-quote-set": _calibration_envelope("missing")},
        rejects_text=TypeError,
    ),
    Case(
        "calibration_envelope_dry_run",
        dry_run,
        CalibrationEnvelope.from_json,
        _calibration_envelope,
        malformed={**MALFORMED, "undefined-quote-set": _calibration_envelope("missing")},
        # `dry_run` reports an undefined quote set in its result; it does not raise.
        accepted=frozenset({"undefined-quote-set"}),
        rejects_text=TypeError,
    ),
    Case(
        "metric_pricing_overrides_builder",
        lambda overrides: _built_bond("metric_pricing_overrides", overrides),
        MetricPricingOverrides.from_json,
        lambda: MetricPricingOverrides(
            theta_period="1W", theta_day_basis="trading_252", bump_config={"rate_bump_bp": 2.0}
        ).to_json(),
        # Every field is optional, and serde reads a struct from an array too.
        accepted=frozenset({"empty-object", "empty-array"}),
        rejects_text=ValueError,
    ),
    Case(
        "metric_pricing_overrides_validate",
        lambda overrides: validate_instrument_json(_bond().to_json(), metric_pricing_overrides=overrides),
        json.loads,
        lambda: MetricPricingOverrides(
            theta_period="1W", theta_day_basis="trading_252", bump_config={"rate_bump_bp": 2.0}
        ).to_json(),
        stable=_itself,
        accepted=frozenset({"empty-object"}),
        rejects_text=TypeError,
    ),
    Case(
        "heston_params",
        lambda heston: heston_price(HESTON_CONTRACT, heston),
        HestonParams.from_json,
        lambda: json.dumps(HESTON_PARAMS),
        stable=_itself,
        rejects_text=ValueError,
    ),
    Case(
        "market_history",
        lambda history: calculate_var(
            [_bond()], _market(), history, AS_OF, {"confidence_level": 0.95, "method": "full_revaluation"}
        ),
        MarketHistory.from_json,
        _market_history_text,
        rejects_text=ValueError,
    ),
    Case(
        "company_metrics",
        _relative_value,
        CompanyMetrics.from_json,
        lambda: _company("SUBJ", leverage=2.5, oas_bp=300.0, enterprise_value=1000.0, ebitda=100.0).to_json(),
        rejects_text=ValueError,
    ),
    Case(
        "typed_instrument",
        lambda bond: price_instrument(bond, _market(), AS_OF, metrics=["dv01", "ytm"]),
        Bond.from_json,
        lambda: _bond().to_json(),
        rejects_text=TypeError,
    ),
    # --- Parameters with no typed class: the loader is `json.loads`. ---
    Case(
        "dict_builder_struct",
        lambda overrides: _built_bond("instrument_pricing_overrides", overrides),
        json.loads,
        lambda: json.dumps({"market_quotes": {"quoted_clean_price_pct": 99.5}}),
        # Every field is optional, and serde reads a struct from an array too.
        accepted=frozenset({"empty-object", "empty-array"}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_builder_enum",
        lambda spec: _built_bond("cashflow_spec", spec),
        json.loads,
        _cashflow_spec_text,
        rejects_text=ValueError,
    ),
    Case(
        "dict_instrument_envelope",
        lambda envelope: price_instrument(envelope, _market(), AS_OF, metrics=["dv01", "ytm"]),
        json.loads,
        lambda: _bond().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "dict_records_returns",
        lambda returns: twrr_linked(
            returns,
            ["2024-01-01", "2024-05-01", "2024-09-01", "2025-01-01"],
        ),
        json.loads,
        lambda: json.dumps([0.01, -0.02, 0.015]),
        rejects_text=TypeError,
    ),
    Case(
        "dict_records_sectors",
        lambda sectors: brinson_fachler(sectors, BRINSON_CONFIG),
        json.loads,
        lambda: json.dumps(BRINSON_SECTORS),
        rejects_text=TypeError,
    ),
    Case(
        "dict_params_object",
        bs_price,
        json.loads,
        lambda: json.dumps(OPTION_MARKET),
        stable=_itself,
        rejects_text=ValueError,
    ),
    # --- Statements: typed classes with `from_json`. Most stubs annotate these `Any`. ---
    Case(
        "sensitivity_config",
        lambda config: run_sensitivity(_analysis_model(), config),
        SensitivityConfig.from_json,
        lambda: _sensitivity_config().to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "sensitivity_result",
        lambda result: [entry.to_json() for entry in generate_tornado_entries(result, "profit", "2025Q2")],
        SensitivityResult.from_json,
        lambda: run_sensitivity(_analysis_model(), _sensitivity_config()).to_json(),
        stable=_itself,
        rejects_text=TypeError,
    ),
    Case(
        "variance_config",
        _variance,
        VarianceConfig.from_json,
        lambda: VarianceConfig("base", "comparison", ["profit"], ["2025Q1", "2025Q2"]).to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "scenario_set",
        lambda scenarios: evaluate_scenario_set(_analysis_model(), scenarios),
        ScenarioSet.from_json,
        lambda: ScenarioSet({"base": {}, "downside": {"revenue": 90.0}}, {"downside": "base"}).to_json(),
        stable=_json_without_eval_time,
        rejects_text=TypeError,
    ),
    Case(
        "monte_carlo_config",
        lambda config: Evaluator().evaluate_monte_carlo(_analysis_model(), config),
        MonteCarloConfig.from_json,
        lambda: MonteCarloConfig(4, 123, ["revenue"], [0.5]).to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "rollup_spec",
        lambda spec: Evaluator().evaluate(_analysis_model()).rollup(_analysis_model(), spec),
        RollupSpec.from_json,
        lambda: RollupSpec("semi_annual", dict.fromkeys([*ANALYSIS_VALUES, "profit"], "sum")).to_json(),
        rejects_text=TypeError,
    ),
    Case(
        "check_suite_spec",
        lambda suite: run_checks(_analysis_model(), "full_snapshot", suite),
        CheckSuiteSpec.from_json,
        lambda: json.dumps(CHECK_SUITE),
        rejects_text=ValueError,
    ),
    Case(
        "check_report",
        render_check_report_text,
        CheckReport.from_json,
        lambda: run_checks(_analysis_model(), "full_snapshot", CHECK_SUITE).to_json(),
        stable=_itself,
        rejects_text=ValueError,
    ),
    Case(
        "three_statement_policy",
        lambda policy: run_three_statement_checks(_analysis_model(), "full_snapshot", policy),
        ThreeStatementPolicy.from_json,
        lambda: ThreeStatementPolicy(opening_cash={"date": "2025-01-01", "value": 80.0}).to_json(),
        rejects_text=ValueError,
    ),
    Case(
        "credit_policy",
        lambda policy: run_credit_underwriting_checks(_analysis_model(), "full_snapshot", policy),
        CreditPolicy.from_json,
        lambda: CreditPolicy(leverage_warn=(4.0, 6.0)).to_json(),
        rejects_text=ValueError,
    ),
    Case(
        "peer_set",
        lambda peer_set: score_relative_value(peer_set, [SCORING_DIMENSION]),
        PeerSet.from_json,
        lambda: json.dumps(_peer_set()),
        rejects_text=ValueError,
    ),
    Case(
        "scoring_dimension",
        lambda dimension: score_relative_value(_peer_set(), [dimension]),
        ScoringDimension.from_json,
        lambda: json.dumps(SCORING_DIMENSION),
        rejects_text=ValueError,
    ),
    Case(
        "terminal_value_spec",
        lambda terminal_value: evaluate_dcf(_dcf_model(), _dcf_request(terminal_value)),
        TerminalValueSpec.from_json,
        lambda: TerminalValueSpec.gordon_growth(0.02).to_json(),
        rejects_text=TypeError,
    ),
    # --- Calibration. ---
    Case(
        "calibration_config",
        _calibration_plan,
        CalibrationConfig.from_json,
        lambda: json.dumps({"solver": {"max_iterations": 64}, "use_parallel": True}),
        # No override is a valid patch.
        accepted=frozenset({"empty-object"}),
        rejects_text=TypeError,
    ),
    # `market_data` reads a datum as the envelope writes it, `{"kind": ..., ...}`,
    # from a `dict`. No datum class reads that document: its own `to_json()`
    # carries no `kind`, and its `from_json` rejects one. So the class loader
    # raises on the text, and so does `market_data`.
    *[
        Case(
            f"dict_market_datum_{name}",
            _envelope_with_datum,
            json.loads,
            lambda make=make: _datum_text(make),
            rejects_text=ValueError,
        )
        for name, (_, make) in MARKET_DATUMS.items()
    ],
    *[
        Case(
            f"market_datum_{name}_class_loader",
            _envelope_with_datum,
            datum.from_json,
            lambda make=make: _datum_text(make),
            malformed={},
            differs={"valid": ("ValueError", "ValueError")},
            ruling=RULING_E,
        )
        for name, (datum, make) in MARKET_DATUMS.items()
    ],
    Case(
        "dict_prior_market_object",
        lambda prior: CalibrationEnvelope(_calibration_plan(), [], prior_market=[prior]),
        json.loads,
        _prior_curve_text,
        rejects_text=ValueError,
    ),
    # --- Features, models, portfolio, valuations: typed classes with `from_json`. ---
    Case(
        "panel_transform_spec",
        transform_panel,
        PanelTransformSpec.from_json,
        lambda: json.dumps(PANEL_TRANSFORM),
        rejects_text=TypeError,
    ),
    Case(
        "factor_covariance_matrix",
        lambda covariance: decompose_factors(_sensitivities(), covariance, "variance", FACTOR_BASIS),
        FactorCovarianceMatrix.from_json,
        lambda: json.dumps(FACTOR_COVARIANCE),
        rejects_text=ValueError,
    ),
    Case(
        "duration_cell_table",
        lambda table: excess_returns(EXCESS_RETURN_POSITIONS, table),
        DurationCellTable.from_json,
        _cell_table_text,
        rejects_text=TypeError,
    ),
    Case(
        "factor_model_config",
        _factor_stress,
        FactorModelConfig.from_json,
        lambda: json.dumps(FACTOR_MODEL),
        rejects_text=TypeError,
    ),
    Case(
        "portfolio_in_optimization_spec",
        _optimization_spec,
        Portfolio.from_json,
        lambda: _portfolio().to_json(),
        malformed={**MALFORMED, "unknown-entity": _portfolio_text_with_unknown_entity()},
        rejects_text=TypeError,
    ),
    Case(
        "conversion_spec",
        lambda conversion: ConvertibleBond.example().to_builder().conversion(conversion).build(),
        ConversionSpec.from_json,
        lambda: ConversionSpec(
            ratio=20.0, policy="voluntary", anti_dilution="full_ratchet", dividend_adjustment="none"
        ).to_json(),
        rejects_text=ValueError,
    ),
    Case(
        "call_put_schedule",
        lambda schedule: ConvertibleBond.example().to_builder().call_put(schedule).build(),
        CallPutSchedule.from_json,
        lambda: CallPutSchedule(
            calls=[{"start": "2026-03-15", "end": "2027-03-15", "price_pct_of_par": 101.0}]
        ).to_json(),
        rejects_text=ValueError,
    ),
    # `validate_scenario_spec_json` reports on a spec that parses but is invalid; the
    # loader raises on the same text, so such a spec cannot be held as an object.
    Case(
        "scenario_spec_validator",
        _validation_report,
        lambda text: ScenarioSpec.from_json(text).to_json(),
        lambda: _scenario().to_json(),
        stable=_itself,
        malformed={**MALFORMED, "empty-id": '{"id": "", "operations": []}'},
        differs={"empty-id": ("ValueError", "accepted")},
        ruling=RULING_J,
    ),
    # --- Typed classes without a text loader: the parameter also takes a `dict`. ---
    Case(
        "dict_scoring_dimensions",
        lambda dimensions: score_relative_value(_peer_set(), dimensions),
        json.loads,
        lambda: json.dumps([SCORING_DIMENSION]),
        rejects_text=ValueError,
    ),
    Case(
        "dict_otc_margin_spec",
        _swap_with_margin,
        json.loads,
        lambda: OtcMarginSpec.bilateral_simm(CsaSpec.usd_regulatory("USD-OIS")).to_json(),
        rejects_text=ValueError,
    ),
    Case(
        "dict_option_contract_params",
        lambda contract: heston_price(contract, HESTON_PARAMS),
        json.loads,
        lambda: json.dumps(HESTON_CONTRACT),
        stable=_itself,
        rejects_text=ValueError,
    ),
    Case(
        "dict_risk_measure",
        lambda measure: decompose_factors(_sensitivities(), FACTOR_COVARIANCE, measure, FACTOR_BASIS),
        json.loads,
        lambda: json.dumps({"var": {"confidence": 0.99}}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_position_risk_request",
        position_risk_report,
        json.loads,
        lambda: json.dumps(POSITION_RISK_REQUEST),
        rejects_text=ValueError,
    ),
    Case(
        "attribution_inputs",
        lambda inputs: attribute_pnl(_bond(), inputs),
        AttributionInputs.from_json,
        _attribution_inputs_text,
        rejects_text=TypeError,
    ),
    Case(
        "dict_weight_allocation_spec",
        allocate_weights,
        json.loads,
        lambda: json.dumps(WEIGHT_ALLOCATION),
        rejects_text=TypeError,
    ),
    Case(
        "dict_replay_config",
        lambda config: replay_portfolio(_portfolio(), json.loads(_snapshots_text()), config),
        json.loads,
        lambda: json.dumps({"mode": "pv_and_pnl"}),
        rejects_text=TypeError,
    ),
    Case(
        "dict_replay_snapshots",
        lambda snapshots: replay_portfolio(_portfolio(), snapshots, {"mode": "pv_and_pnl"}),
        json.loads,
        _snapshots_text,
        rejects_text=TypeError,
    ),
    Case(
        "dict_price_extras",
        lambda extras: price_instrument(_bond(), _market(), AS_OF, metrics=["dv01", "ytm"], extras=extras),
        json.loads,
        lambda: json.dumps({"instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": 99.5}}}),
        accepted=frozenset({"empty-object"}),
        rejects_text=TypeError,
    ),
    # Lists of rows read by `typed_list_from_py`.
    Case(
        "dict_list_pool_assets",
        lambda rows: _asset_pool().with_assets(rows),
        json.loads,
        lambda: json.dumps([json.loads(asset.to_json()) for asset in StructuredCredit.example().pool.assets]),
        # No rows is a valid list.
        accepted=frozenset({"empty-array"}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_list_hedge_swaps",
        _deal_with_hedges,
        json.loads,
        lambda: json.dumps([
            json.loads(HedgeSwap(InterestRateSwap.example(), notional={"tranche_par": TRANCHE_ID}).to_json())
        ]),
        # No rows is a valid list.
        accepted=frozenset({"empty-array"}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_list_index_constituents",
        _index_with_constituents,
        json.loads,
        _constituents_text,
        rejects_text=ValueError,
    ),
    # Pool policies accept a bare label or a canonical dict.
    Case(
        "dict_tagged_enum_call_exercise",
        lambda policy: _asset_pool().with_instruments(bonds=[Bond.example()], call_exercise=policy),
        json.loads,
        lambda: json.dumps({"policy": "refinancing_incentive", "threshold_bp": 50.0}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_tagged_enum_reserve_destination",
        lambda destination: _asset_pool().with_reserve(
            Money(5_000_000.0, "USD"),
            reserve_account_rate=0.02,
            reserve_target=Money(6_000_000.0, "USD"),
            reserve_interest_destination=destination,
        ),
        json.loads,
        lambda: json.dumps({"kind": "tranche", "tranche_id": "EQ"}),
        rejects_text=ValueError,
    ),
    Case(
        "dict_covenant_metrics",
        _covenant_reports,
        json.loads,
        lambda: json.dumps({"debt_to_ebitda": 4.0}),
        stable=_itself,
        rejects_text=TypeError,
    ),
]


def _shape(outcome: tuple[Any, ...]) -> str:
    """``"accepted"``, or the name of the exception type an outcome raised."""
    return "accepted" if outcome[0] == "accepted" else outcome[1].__name__


def _outcome(thunk: Callable[[], Any]) -> tuple[Any, ...]:
    """``("accepted", value)``, or ``("raises", type, kind)`` where ``kind`` is the error's own code."""
    try:
        return ("accepted", thunk())
    except Exception as error:  # noqa: BLE001 - the exception type is the result under test
        return ("raises", type(error), getattr(error, "kind", None))


# ---------------------------------------------------------------------------
# Tests
# ---------------------------------------------------------------------------


@pytest.mark.parametrize("case", CASES, ids=lambda case: case.id)
def test_loader_matches_text_route(case: Case) -> None:
    text = case.text()
    if case.rejects_text is None and "valid" in case.differs:
        via_loader = _outcome(lambda: case.stable(case.call(case.loader(text))))
        via_text = _outcome(lambda: case.stable(case.call(text)))
        assert (_shape(via_loader), _shape(via_text)) == case.differs["valid"], case.ruling
        return
    via_loader = case.stable(case.call(case.loader(text)))
    if case.rejects_text is not None:
        with pytest.raises(case.rejects_text):
            case.call(text)
        return
    via_text = case.stable(case.call(text))
    # The premise of an exact comparison: one route repeats itself exactly.
    assert case.stable(case.call(text)) == via_text, "the text route does not repeat itself"
    assert via_loader == via_text


@pytest.mark.parametrize(
    ("case", "label"),
    [pytest.param(case, label, id=f"{case.id}-{label}") for case in CASES for label in case.malformed],
)
def test_malformed_text_raises_same_type(case: Case, label: str) -> None:
    text = case.malformed[label]
    if case.rejects_text is not None:
        with pytest.raises(case.rejects_text):
            case.call(text)
        return
    via_loader = _outcome(lambda: case.stable(case.call(case.loader(text))))
    via_text = _outcome(lambda: case.stable(case.call(text)))
    if label in case.differs:
        assert (_shape(via_loader), _shape(via_text)) == case.differs[label], case.ruling
        return
    if label in case.accepted:
        assert via_text[0] == "accepted", f"the text route rejects {text!r}"
        assert via_loader == via_text
        return
    assert via_text[0] == "raises", f"the text route accepts {text!r}"
    assert via_loader[0] == "raises", f"the loader route accepts {text!r}; the text route raises {via_text[1]}"
    if case.loader is json.loads and via_loader[1] is json.JSONDecodeError:
        # `json.loads` rejects text that is not JSON before the function sees it.
        # Its error is a `ValueError` subclass, so a handler written for the text
        # route's error still catches it; the two types are not equal.
        assert issubclass(via_loader[1], via_text[1])
        return
    assert via_loader == via_text


def test_every_known_difference_names_its_ruling() -> None:
    for case in CASES:
        assert bool(case.differs) == bool(case.ruling), case.id
        assert set(case.differs) <= {"valid", *case.malformed}, case.id


# Builder setters whose target is an enum. A string there is a label. It is not
# read as JSON text, so a string that is also valid JSON (`1`, `true`, `null`,
# a quoted variant name) is an unknown label. Each row: the class, the setter,
# one variant name of the enum, and the inputs accepted (every other input
# raises `ValueError`). Only `AmortizationSpec` has a variant without data
# (`none`); for the other enums no bare string is a value.
ENUM_SETTERS: list[tuple[type, str, str, frozenset[str]]] = [
    (Bond, "cashflow_spec", "fixed", frozenset()),
    (ConvertibleBond, "cashflow_spec", "fixed", frozenset()),
    (TermLoan, "amortization", "none", frozenset({"none"})),
    (TermLoan, "upfront_fee", "amount", frozenset()),
    (CdsOption, "strike", "spread", frozenset()),
    (RevolvingCredit, "draw_repay_spec", "deterministic", frozenset()),
]


@pytest.mark.parametrize(
    ("instrument", "setter", "text", "accepted"),
    [
        pytest.param(instrument, setter, text, text in accepted, id=f"{instrument.__name__}Builder.{setter}-{text}")
        for instrument, setter, variant, accepted in ENUM_SETTERS
        for text in ("1", "true", "null", variant, f'"{variant}"')
    ],
)
def test_a_string_is_a_value_not_json_text(instrument: Any, setter: str, text: str, accepted: bool) -> None:
    outcome = _outcome(lambda: getattr(instrument.builder(), setter)(text))
    if accepted:
        assert outcome[0] == "accepted"
    else:
        assert outcome[:2] == ("raises", ValueError)


@pytest.mark.parametrize("instrument", [TermLoan, RevolvingCredit], ids=lambda cls: cls.__name__)
@pytest.mark.parametrize("text", ["1", "true", "null", "fixed", '"fixed"', '{"fixed":{"rate":0.06}}'])
def test_rate_setter_rejects_text(instrument: type[TermLoan] | type[RevolvingCredit], text: str) -> None:
    """The shared rate setter requires a decimal rate or a tagged rate dictionary."""
    with pytest.raises(TypeError, match=r"rate: expected a decimal rate.*got str") as error:
        instrument.builder().rate(text)
    assert error.type is TypeError


# ---------------------------------------------------------------------------
# Every builder setter
# ---------------------------------------------------------------------------

# A setter that treats a string as a value cannot tell JSON text from the same
# text with its last character removed: both are accepted, or both raise the
# same error. A setter that parses the string answers the two differently.
_JSON_TEXT = '{"__probe__": 1}'
_NOT_JSON_TEXT = _JSON_TEXT[:-1]

# The three builders whose constructor takes more than an id.
_BUILDER_ARGUMENTS: dict[str, tuple[Any, ...]] = {
    "CsaSpec": ("PROBE", "USD", "USD-OIS"),
    "Portfolio": ("PROBE", "USD", "2025-01-15"),
    "Schedule": ("2025-01-15", "2026-01-15"),
}


def _builder_classes() -> dict[str, type]:
    """Every class in the package that has a ``builder`` constructor, by qualified name."""
    import finstack_quant

    modules: dict[str, types.ModuleType] = {}

    def walk(module: types.ModuleType) -> None:
        if module.__name__ in modules:
            return
        modules[module.__name__] = module
        for value in vars(module).values():
            if isinstance(value, types.ModuleType) and value.__name__.startswith("finstack_quant"):
                walk(value)

    walk(finstack_quant)
    for info in pkgutil.walk_packages(finstack_quant.__path__, "finstack_quant."):
        walk(importlib.import_module(info.name))
    classes: dict[str, type] = {}
    for module in modules.values():
        for value in vars(module).values():
            if (
                isinstance(value, type)
                and value.__module__.startswith("finstack_quant")
                and callable(getattr(value, "builder", None))
            ):
                classes.setdefault(f"{value.__module__}.{value.__qualname__}", value)
    return classes


def _new_builder(cls: type) -> Any:
    if cls.__name__ in _BUILDER_ARGUMENTS:
        return cls.builder(*_BUILDER_ARGUMENTS[cls.__name__])
    try:
        return cls.builder()
    except TypeError:
        return cls.builder("PROBE")


def _answer(call: Callable[[str], Any], text: str) -> tuple[str, str]:
    """The exception type and message of ``call(text)`` with the echoed input removed, or ``("accepted", "")``."""
    try:
        call(text)
    except Exception as error:  # noqa: BLE001 - the error is the result under test
        message = str(error)
        for echoed in (text, text.replace('"', '\\"'), repr(text)):
            message = message.replace(echoed, "<input>")
        return type(error).__name__, re.sub(r"(line \d+ )?column \d+", "column N", message)
    return "accepted", ""


def _reads_json_text(call: Callable[[str], Any]) -> bool:
    """Whether ``call`` tells JSON text from text that is not JSON, or looks inside the document."""
    valid = _answer(call, _JSON_TEXT)
    return valid != _answer(call, _NOT_JSON_TEXT) or "__probe__" in valid[1]


def _one_argument_setters(cls: type) -> list[str]:
    """Public methods of the class's builder that accept one positional argument."""
    setters = []
    for name in sorted(vars(type(_new_builder(cls)))):
        if name.startswith("_"):
            continue
        kind, message = _answer(getattr(_new_builder(cls), name), _JSON_TEXT)
        if kind == "TypeError" and "positional argument" in message:
            continue
        setters.append(name)
    return setters


_BUILDER_CLASSES = _builder_classes()


def test_the_probe_tells_a_json_reader_from_a_value() -> None:
    assert _reads_json_text(ScenarioSpec.from_json)
    assert _reads_json_text(json.loads)
    # A label parser, a date parser and an identifier are values.
    assert not _reads_json_text(lambda text: Money(1.0, text))
    assert not _reads_json_text(lambda text: DiscountCurve.flat("USD-OIS", text, 0.03, "act_365f"))
    assert not _reads_json_text(lambda text: Bond.builder().id(text))


@pytest.mark.parametrize("name", sorted(_BUILDER_CLASSES), ids=lambda name: name.rsplit(".", 1)[-1])
def test_no_builder_setter_reads_json_text(name: str) -> None:
    cls = _BUILDER_CLASSES[name]
    readers = [
        setter
        for setter in _one_argument_setters(cls)
        if _reads_json_text(lambda text, setter=setter: getattr(_new_builder(cls), setter)(text))
    ]
    assert readers == [], f"{cls.__name__} builder setters that parse a string as JSON: {readers}"


def test_the_builder_probe_is_not_vacuous() -> None:
    probed = sum(len(_one_argument_setters(cls)) for cls in _BUILDER_CLASSES.values())
    # 82 builders and 1,467 one-argument setters when written; a large drop means the probe lost its reach.
    assert len(_BUILDER_CLASSES) >= 70
    assert probed >= 1000


# ---------------------------------------------------------------------------
# Results leave typed: the typed form of each removed JSON-text twin
# ---------------------------------------------------------------------------
#
# A function or member that returned JSON text beside a typed form of the same
# computation was a second way to do one thing, and it is removed. A
# `Replacement` is the typed form of such a pair: it pins the value and the
# exception types the typed form gives, and the removed name must be gone.


@dataclass(frozen=True)
class Replacement:
    """The typed form that replaced a removed JSON-text function."""

    id: str
    # Where the removed name lived, and the name.
    removed: tuple[Any, str]
    # The typed form on valid input; `expected` is what it must equal.
    call: Callable[[], Any]
    expected: Callable[[], Any]
    # Bad inputs: label -> (typed form, the exception type it raises).
    bad: Mapping[str, tuple[Callable[[], Any], type[Exception]]] = field(default_factory=dict)


def _fixed_schedule_spec() -> dict[str, Any]:
    return {
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2024-08-31",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-08-31",
        "maturity": "2025-08-31",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "coupon_type": "cash",
                    "rate": "0.06",
                    "schedule": {
                        "frequency": {"count": 12, "unit": "months"},
                        "day_count": "30_360",
                        "business_day_convention": "following",
                        "calendar_id": "weekends_only",
                        "stub": "none",
                        "grid": "natural",
                        "payment_lag_days": 0,
                        "adjust_accrual_dates": False,
                    },
                },
            }
        ],
    }


def _floating_schedule_spec() -> dict[str, Any]:
    spec = _fixed_schedule_spec()
    spec["issue_date"], spec["maturity"] = "2025-01-15", "2026-01-15"
    schedule = spec["coupon_program"][0]["spec"]["schedule"]
    schedule["frequency"], schedule["day_count"] = {"count": 3, "unit": "months"}, "act_360"
    rate_spec = {
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "150.0",
        "gearing": "1.0",
        "gearing_includes_spread": True,
        "index_floor_bp": None,
        "all_in_floor_bp": None,
        "all_in_cap_bp": None,
        "index_cap_bp": None,
        "reset_lag_days": 0,
        "fixing_calendar_id": None,
        "compounding": "simple",
        "overnight_basis": None,
    }
    spec["coupon_program"] = [
        {"kind": "floating", "spec": {"rate_spec": rate_spec, "coupon_type": "cash", "schedule": schedule}}
    ]
    return spec


def _schedule_market(with_forward_curve: bool) -> MarketContext:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", dt.date(2024, 1, 1), 0.04, "act_365f"))
    if with_forward_curve:
        market = market.insert(
            ForwardCurve(
                id="USD-SOFR-3M",
                base_date=dt.date(2025, 1, 15),
                # Forward discount factors for continuous 3.5% and 4.3% zero rates.
                knots=[(0.0, 1.0), (1.0, 0.9656054162575665), (5.0, 0.8065414401773269)],
                interp="log_linear",
                extrapolation="extend",
                day_count="act_360",
                index_tenor="3M",
            )
        )
    return market


def _overlapping_windows_spec() -> dict[str, Any]:
    spec = _fixed_schedule_spec()
    spec["issue_date"], spec["maturity"] = "2025-01-01", "2027-01-01"
    spec["payment_program"] = [
        {"kind": "window", "start": "2025-01-01", "end": "2026-06-01", "split": "pik"},
        {"kind": "window", "start": "2026-01-01", "end": "2027-01-01", "split": "cash"},
    ]
    return spec


def _fixed_schedule_text() -> str:
    return build_cashflow_schedule(_fixed_schedule_spec()).to_json()


def _schedule(spec: dict[str, Any], market: MarketContext | None = None) -> Callable[[], str]:
    """The typed form of the removed `build_cashflow_schedule_json(spec_json, market_json)`."""
    return lambda: build_cashflow_schedule(spec, market, dt.date(2025, 1, 15)).to_json()


def _reloaded_schedule(spec: dict[str, Any], market: MarketContext | None = None) -> Callable[[], str]:
    """The schedule text after a `from_json` / `to_json` round trip: canonical text is a fixed point."""
    return lambda: CashFlowSchedule.from_json(
        build_cashflow_schedule(spec, market, dt.date(2025, 1, 15)).to_json()
    ).to_json()


def _covenant_engine_text(**extra: Any) -> str:
    from decimal import Decimal

    from finstack_quant.covenants import ConsequenceConflictPolicy

    terms = lambda label: {  # noqa: E731
        "label": label,
        "scope": "maintenance",
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": None,
        "consequences": [],
    }
    policy = ConsequenceConflictPolicy(
        rate_increase="cumulative",
        cash_sweep="max_fraction",
        cash_trap="max_fraction",
        accelerate_maturity="earliest_date",
    )
    template = CovenantTemplate.lbo_standard(
        debt_to_ebitda={
            "terms": terms("max_debt_ebitda"),
            "threshold": 6.0,
            "metric_id": "debt_to_ebitda",
            "denominator_metric_id": "ebitda",
        },
        interest_coverage={
            "terms": terms("min_interest_coverage"),
            "threshold": 2.0,
            "metric_id": "interest_coverage",
            "denominator_metric_id": "interest_expense",
        },
        fixed_charge_coverage={
            "terms": terms("min_fcc"),
            "threshold": 1.1,
            "metric_id": "fixed_charge_coverage",
            "denominator_metric_id": "fixed_charges",
        },
        max_capex={"terms": terms("max_capex"), "threshold": Decimal("50000000"), "metric_id": "capex"},
        conflict_policy=policy,
    )
    return json.dumps({"specs": [json.loads(covenant_template(template)[0].to_json())], **extra})


def _engine_reports(engine_text: str, metrics: Any) -> Callable[[], list[tuple[str, bool | None]]]:
    """The typed form of the removed `evaluate_engine(engine_json, metrics, as_of)`."""
    return lambda: [
        (key, report.passed)
        for key, report in CovenantEngine.from_json(engine_text).evaluate(metrics, "2026-03-31", "maintenance").items()
    ]


def _panel_text(**changes: Any) -> str:
    return json.dumps({**PANEL_TRANSFORM, **changes})


def _calibration_result() -> Any:
    return calibrate(CalibrationEnvelope.from_json(_calibration_envelope()))


def _calibration_market_text() -> str:
    return _calibration_result().market.to_json()


def _portfolio_cashflows() -> PortfolioCashflows:
    return aggregate_full_cashflows(_portfolio(), _market(), AS_OF, True)


def _portfolio_attribution() -> Any:
    later = AS_OF + dt.timedelta(days=30)
    market_t1 = MarketContext().insert(DiscountCurve.flat("USD-OIS", later, 0.042, "act_365f"))
    return attribute_portfolio_pnl(_portfolio(), _market(), market_t1, AS_OF, later, "parallel")


def _corkscrew_report() -> CorkscrewReport:
    row = {"account": "debt", "type": "balance", "periods_validated": 4, "max_error": 0.5, "is_valid": True}
    return CorkscrewReport.from_json(
        json.dumps({"status": "success", "message": "ok", "data": {"validations": [row]}, "warnings": [], "errors": []})
    )


def _composite_history() -> Any:
    def equity(instrument_id: str, price: float) -> dict[str, Any]:
        spec = {
            "id": instrument_id,
            "ticker": instrument_id,
            "currency": "USD",
            "quantity": 1.0,
            "quoted_spot": price,
            "spot_id": None,
            "div_yield_id": None,
            "discrete_dividends": [],
            "discount_curve_id": "USD",
            "attributes": {"tags": [], "meta": {}},
        }
        return {"schema": "finstack_quant.instrument/1", "instrument": {"type": "equity", "spec": spec}}

    spec = CompositeSpec(
        "A-B",
        Currency("USD"),
        Money(100.0, Currency("USD")),
        [CompositeLegSpec("A", equity("A", 100.0), 1.0), CompositeLegSpec("B", equity("B", 90.0), -1.0)],
        WeightingMethod.fixed_quantity(),
        RebalanceRule.manual(),
    )
    state = json.loads(MarketContext().to_json())
    return history_from_spec(
        spec,
        [
            {"date": "2025-01-01", "state": state},
            {"date": "2025-01-02", "state": state, "settled_cashflows": {"A": [], "B": []}},
        ],
    )


REPLACEMENTS = [
    Replacement(
        "build_cashflow_schedule_json",
        (cashflows, "build_cashflow_schedule_json"),
        _schedule(_fixed_schedule_spec()),
        _reloaded_schedule(_fixed_schedule_spec()),
        bad={
            "overlapping-windows": (_schedule(_overlapping_windows_spec()), ValueError),
            "missing-forward-curve": (_schedule(_floating_schedule_spec(), _schedule_market(False)), KeyError),
            "unknown-field": (_schedule({**_fixed_schedule_spec(), "zzz": 1}), ValueError),
            "invalid-date": (_schedule({**_fixed_schedule_spec(), "maturity": "2025-02-30"}), ValueError),
            "spec-not-json": (lambda: build_cashflow_schedule(json.loads("{not json")), ValueError),
            "market-not-json": (
                lambda: build_cashflow_schedule(_floating_schedule_spec(), MarketContext.from_json("{not json")),
                ValueError,
            ),
        },
    ),
    Replacement(
        "build_cashflow_schedule_json_floating",
        (cashflows, "build_cashflow_schedule_json"),
        _schedule(_floating_schedule_spec(), _schedule_market(True)),
        _reloaded_schedule(_floating_schedule_spec(), _schedule_market(True)),
    ),
    Replacement(
        "dated_flows_json",
        (cashflows, "dated_flows_json"),
        lambda: [
            (date.isoformat(), json.loads(amount.to_json()))
            for date, amount in CashFlowSchedule.from_json(_fixed_schedule_text()).get_settlements("2024-01-01", True)
        ],
        lambda: [
            ("2024-08-31", {"amount": "-1000000", "currency": "USD"}),
            ("2025-09-01", {"amount": "60000", "currency": "USD"}),
            ("2025-09-01", {"amount": "1000000", "currency": "USD"}),
        ],
        bad={
            "not-json": (
                lambda: CashFlowSchedule.from_json("{not json").get_settlements("2024-01-01", True),
                ValueError,
            ),
            "not-a-schedule": (
                lambda: CashFlowSchedule.from_json('{"zzz": 1}').get_settlements("2024-01-01", True),
                ValueError,
            ),
        },
    ),
    Replacement(
        "transform_panel_json",
        (features, "transform_panel_json"),
        lambda: json.loads(transform_panel(PanelTransformSpec.from_json(_panel_text())).to_json()),
        lambda: {"columns": [{"name": "rank", "values": [0.0, 0.0, 1.0, 1.0]}]},
        bad={
            "not-json": (lambda: transform_panel(PanelTransformSpec.from_json("{not json")), ValueError),
            "unknown-operation": (
                lambda: transform_panel(
                    PanelTransformSpec.from_json(
                        _panel_text(operations=[{"name": "x", "family": "cross_sectional", "op": "zzz"}])
                    )
                ),
                ValueError,
            ),
            "ragged-columns": (
                lambda: transform_panel(PanelTransformSpec.from_json(_panel_text(time_key=["1"]))),
                ValueError,
            ),
        },
    ),
    Replacement(
        "evaluate_engine",
        (covenants, "evaluate_engine"),
        _engine_reports(
            _covenant_engine_text(breach_history=[], windows=[], waivers=[]),
            {"debt_to_ebitda": 4.0, "ebitda": 100.0},
        ),
        lambda: [("max_debt_ebitda", True)],
        bad={
            "invalid-bool": (_engine_reports(_covenant_engine_text(), {"debt_to_ebitda": True}), TypeError),
            "not-json": (_engine_reports("{", {"debt_to_ebitda": 4.0, "ebitda": 100.0}), ValueError),
            "unknown-field": (
                _engine_reports(_covenant_engine_text(zzz=1), {"debt_to_ebitda": 4.0, "ebitda": 100.0}),
                ValueError,
            ),
            "metrics-as-text": (_engine_reports(_covenant_engine_text(), '{"debt_to_ebitda": 4.0}'), TypeError),
        },
    ),
    # A hand-written document may carry only `specs`.
    Replacement(
        "evaluate_engine_specs_only",
        (covenants, "evaluate_engine"),
        _engine_reports(_covenant_engine_text(), {"debt_to_ebitda": 4.0, "ebitda": 100.0}),
        lambda: [("max_debt_ebitda", True)],
    ),
    Replacement(
        "create_date",
        (core_dates, "create_date"),
        lambda: dt.date(2025, 2, 28),
        lambda: dt.date(2025, 2, 28),
        bad={"invalid-day": (lambda: dt.date(2025, 2, 30), ValueError)},
    ),
    # A removed `*_json` member: the typed member holds what `to_json()` writes for that field.
    Replacement(
        "CalibrationResultEnvelope.market_json",
        (CalibrationResultEnvelope, "market_json"),
        lambda: json.loads(_calibration_market_text()),
        lambda: json.loads(_calibration_result().to_json())["result"]["final_market"],
    ),
    Replacement(
        "PortfolioCashflows.events_json",
        (PortfolioCashflows, "events_json"),
        lambda: _portfolio_cashflows().events,
        lambda: json.loads(_portfolio_cashflows().to_json())["events"],
    ),
    Replacement(
        "PortfolioCashflows.by_date_json",
        (PortfolioCashflows, "by_date_json"),
        lambda: _portfolio_cashflows().by_date,
        lambda: json.loads(_portfolio_cashflows().to_json())["by_date"],
    ),
    Replacement(
        "PortfolioCashflows.issues_json",
        (PortfolioCashflows, "issues_json"),
        lambda: _portfolio_cashflows().issues,
        lambda: json.loads(_portfolio_cashflows().to_json())["issues"],
    ),
    Replacement(
        "CorkscrewReport.data_json",
        (CorkscrewReport, "data_json"),
        lambda: _corkscrew_report().data,
        lambda: json.loads(_corkscrew_report().to_json())["data"],
    ),
    Replacement(
        "CompositeHistoryResult.row_json",
        (CompositeHistoryResult, "row_json"),
        lambda: [_composite_history().row(index) for index in range(2)],
        lambda: json.loads(_composite_history().to_json()),
        bad={"row-out-of-range": (lambda: _composite_history().row(9), IndexError)},
    ),
    Replacement(
        "PortfolioAttribution.by_position_json",
        (PortfolioAttribution, "by_position_json"),
        lambda: {key: json.loads(entry.to_json()) for key, entry in _portfolio_attribution().by_position.items()},
        lambda: json.loads(_portfolio_attribution().to_json())["by_position"],
    ),
]


@pytest.mark.parametrize("replacement", REPLACEMENTS, ids=lambda replacement: replacement.id)
def test_removed_text_form_is_gone_and_its_typed_form_works(replacement: Replacement) -> None:
    owner, name = replacement.removed
    assert not hasattr(owner, name)
    value = replacement.call()
    # Not vacuous: the form carries some data, except for the list of issues of a clean book.
    assert value or replacement.id == "PortfolioCashflows.issues_json"
    assert value == replacement.expected()


@pytest.mark.parametrize(
    ("replacement", "label"),
    [pytest.param(item, label, id=f"{item.id}-{label}") for item in REPLACEMENTS for label in item.bad],
)
def test_typed_form_rejects_bad_input(replacement: Replacement, label: str) -> None:
    call, expected = replacement.bad[label]
    with pytest.raises(expected):
        call()
