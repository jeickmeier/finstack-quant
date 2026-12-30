"""
Portfolio construction, valuation, optimization, cashflows, scenarios, and metrics.

Examples
--------
>>> from finstack_quant.portfolio import Portfolio
>>> spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
>>> (Portfolio.from_json(spec).id, len(Portfolio.from_json(spec)))
('empty', 0)
"""

from __future__ import annotations

from typing import Any
from finstack_quant.core import FinstackError
from finstack_quant.portfolio import schema as schema
from finstack_quant.portfolio._materialization import (
    InstrumentArtifactCache as InstrumentArtifactCache,
    MaterializationReport as MaterializationReport,
)
from finstack_quant.portfolio._container import (
    Portfolio as Portfolio,
    PortfolioBuilder as PortfolioBuilder,
    Position as Position,
)
from finstack_quant.portfolio._valuation import (
    PortfolioValuation as PortfolioValuation,
    PositionValue as PositionValue,
    aggregate_by_book as aggregate_by_book,
    revalue_affected as revalue_affected,
    value_portfolio as value_portfolio,
)
from finstack_quant.portfolio._attribution import (
    PortfolioAttribution as PortfolioAttribution,
    ReconciliationReport as ReconciliationReport,
    ReportingBasis as ReportingBasis,
    attribute_portfolio_pnl as attribute_portfolio_pnl,
)
from finstack_quant.portfolio._cashflows import (
    PortfolioCashflowPositionSummary as PortfolioCashflowPositionSummary,
    PortfolioCashflows as PortfolioCashflows,
    aggregate_full_cashflows as aggregate_full_cashflows,
)
from finstack_quant.portfolio._exposure import (
    ExposureCashVm as ExposureCashVm,
    ExposureSimulationConfig as ExposureSimulationConfig,
    instrument_exposure_profile as instrument_exposure_profile,
    portfolio_exposure_profile as portfolio_exposure_profile,
)
from finstack_quant.portfolio._margin import (
    NettingSetMargin as NettingSetMargin,
    CsrQuoteClassification as CsrQuoteClassification,
    CsrQuoteSource as CsrQuoteSource,
    PortfolioFrtbConfig as PortfolioFrtbConfig,
    PortfolioFrtbSensitivitiesResult as PortfolioFrtbSensitivitiesResult,
    portfolio_frtb_sensitivities as portfolio_frtb_sensitivities,
    CsrQuoteDelta as CsrQuoteDelta,
    csr_quote_delta as csr_quote_delta,
    GirrQuoteDelta as GirrQuoteDelta,
    GirrQuoteTarget as GirrQuoteTarget,
    girr_quote_delta as girr_quote_delta,
    PortfolioMarginResult as PortfolioMarginResult,
    portfolio_margin as portfolio_margin,
)
from finstack_quant.portfolio._results import PortfolioResult as PortfolioResult
from finstack_quant.portfolio._metrics import (
    PortfolioMetrics as PortfolioMetrics,
    aggregate_metrics as aggregate_metrics,
)
from finstack_quant.portfolio._scenarios import (
    ScenarioAttributionView as ScenarioAttributionView,
    ScenarioPnl as ScenarioPnl,
    ScenarioPnlBatchItem as ScenarioPnlBatchItem,
    ScenarioRevalueView as ScenarioRevalueView,
    apply_scenario_and_revalue as apply_scenario_and_revalue,
    attribute_scenario_pnl as attribute_scenario_pnl,
    historical_risk_source as historical_risk_source,
    scenario_pnl as scenario_pnl,
)
from finstack_quant.portfolio._allocation import (
    StrategyAllocationInput as StrategyAllocationInput,
    WeightAllocationResult as WeightAllocationResult,
    WeightAllocationSpec as WeightAllocationSpec,
    allocate_weights as allocate_weights,
)
from finstack_quant.portfolio._credit_allocation import CreditAllocation as CreditAllocation
from finstack_quant.portfolio._credit_allocation import credit_allocation as credit_allocation
from finstack_quant.portfolio._credit_allocation import credit_policies as credit_policies
from finstack_quant.portfolio._replay import (
    ReplayConfig as ReplayConfig,
    ReplayResult as ReplayResult,
    ReplayStep as ReplayStep,
    ReplaySummary as ReplaySummary,
    replay_portfolio as replay_portfolio,
)
from finstack_quant.portfolio._brinson import (
    BrinsonPeriodResult as BrinsonPeriodResult,
    CarinoLinkedAttribution as CarinoLinkedAttribution,
    brinson_fachler as brinson_fachler,
    brinson_linked as brinson_linked,
    carino_link as carino_link,
)
from finstack_quant.portfolio._fi_attribution import (
    FiAttributionResult as FiAttributionResult,
    FiAttributionConfig as FiAttributionConfig,
    FiPositionSnapshot as FiPositionSnapshot,
    FiQuote as FiQuote,
    FiQuoteLeg as FiQuoteLeg,
    FiCarinoLinkedResult as FiCarinoLinkedResult,
    campisi_attribution as campisi_attribution,
    campisi_carino_link as campisi_carino_link,
)
from finstack_quant.portfolio._excess_return import (
    DurationCellTable as DurationCellTable,
    ExcessReturnResult as ExcessReturnResult,
    cell_returns_from_curves as cell_returns_from_curves,
    cell_returns_from_reference as cell_returns_from_reference,
    excess_returns as excess_returns,
)
from finstack_quant.portfolio._grid_attribution import (
    GridAttributionResult as GridAttributionResult,
    GridCarinoLinkedResult as GridCarinoLinkedResult,
    grid_attribution as grid_attribution,
    grid_carino_link as grid_carino_link,
)
from finstack_quant.portfolio._factor_brinson import (
    FactorBrinsonResult as FactorBrinsonResult,
    factor_brinson_attribution as factor_brinson_attribution,
)
from finstack_quant.portfolio._performance import (
    LinkedReturn as LinkedReturn,
    mwr_xirr as mwr_xirr,
    mwr_xirr_from_period as mwr_xirr_from_period,
    twrr_linked as twrr_linked,
    twrr_modified_dietz as twrr_modified_dietz,
)
from finstack_quant.portfolio._factor_model.whatif import (
    FactorContributionDelta as FactorContributionDelta,
    StressPnl as StressPnl,
    StressResult as StressResult,
    WhatIfResult as WhatIfResult,
)
from finstack_quant.portfolio._factor_model.model import FactorModel as FactorModel
from finstack_quant.portfolio._primitive import (
    PortfolioPrimitiveExposureReport as PortfolioPrimitiveExposureReport,
    primitive_exposures as primitive_exposures,
)
from finstack_quant.portfolio._factor_model.assignment import (
    FactorAssignmentReport as FactorAssignmentReport,
    PositionAssignment as PositionAssignment,
    UnmatchedEntry as UnmatchedEntry,
)
from finstack_quant.portfolio._factor_model.credit_vol_report import (
    CreditVolReport as CreditVolReport,
    LevelVolContribution as LevelVolContribution,
    PositionVolContribution as PositionVolContribution,
    build_credit_vol_report as build_credit_vol_report,
)
from finstack_quant.portfolio._optimization.enums import (
    Inequality as Inequality,
    MissingMetricPolicy as MissingMetricPolicy,
    TradeDirection as TradeDirection,
    TradeType as TradeType,
    WeightingScheme as WeightingScheme,
)
from finstack_quant.portfolio._optimization.expressions import (
    Constraint as Constraint,
    MetricExpr as MetricExpr,
    Objective as Objective,
    PerPositionMetric as PerPositionMetric,
    PositionFilter as PositionFilter,
)
from finstack_quant.portfolio._optimization.spec_result import (
    CandidatePosition as CandidatePosition,
    PortfolioOptimizationResult as PortfolioOptimizationResult,
    PortfolioOptimizationSpec as PortfolioOptimizationSpec,
    TradeUniverse as TradeUniverse,
)
from finstack_quant.portfolio._optimization.status_trade import (
    OptimizationStatus as OptimizationStatus,
    TradeSpec as TradeSpec,
)
from finstack_quant.portfolio._optimization.optimize import (
    optimize_portfolio as optimize_portfolio,
    rebalance_from_spec as rebalance_from_spec,
)
from finstack_quant.portfolio._sensitivity import (
    FactorPnlProfile as FactorPnlProfile,
    compute_factor_sensitivities as compute_factor_sensitivities,
    compute_pnl_profiles as compute_pnl_profiles,
)

__all__ = [
    "BrinsonPeriodResult",
    "CandidatePosition",
    "CarinoLinkedAttribution",
    "Constraint",
    "ContractLimitExceededError",
    "ContractValidationError",
    "CreditVolReport",
    "DurationCellTable",
    "ExcessReturnResult",
    "FactorAssignmentReport",
    "FactorBrinsonResult",
    "FactorContributionDelta",
    "FactorModel",
    "FactorPnlProfile",
    "FiAttributionResult",
    "FiAttributionConfig",
    "FiPositionSnapshot",
    "FiQuote",
    "FiQuoteLeg",
    "ReportingBasis",
    "FiCarinoLinkedResult",
    "GridAttributionResult",
    "GridCarinoLinkedResult",
    "Inequality",
    "InstrumentArtifactCache",
    "LevelVolContribution",
    "LinkedReturn",
    "MalformedContractSchemaError",
    "MaterializationReport",
    "MetricExpr",
    "MissingContractVersionError",
    "MissingMetricPolicy",
    "NettingSetMargin",
    "Objective",
    "OptimizationStatus",
    "PerPositionMetric",
    "Portfolio",
    "PortfolioAttribution",
    "PortfolioBuilder",
    "CreditAllocation",
    "PortfolioCashflowPositionSummary",
    "PortfolioCashflows",
    "PortfolioError",
    "CsrQuoteClassification",
    "CsrQuoteSource",
    "PortfolioFrtbConfig",
    "PortfolioFrtbSensitivitiesResult",
    "ExposureCashVm",
    "ExposureSimulationConfig",
    "CsrQuoteDelta",
    "portfolio_frtb_sensitivities",
    "portfolio_exposure_profile",
    "instrument_exposure_profile",
    "csr_quote_delta",
    "GirrQuoteDelta",
    "GirrQuoteTarget",
    "girr_quote_delta",
    "PortfolioMarginResult",
    "PortfolioMetrics",
    "PortfolioOptimizationResult",
    "PortfolioOptimizationSpec",
    "PortfolioPrimitiveExposureReport",
    "PortfolioResult",
    "PortfolioValuation",
    "PositionAssignment",
    "PositionFilter",
    "Position",
    "PositionValue",
    "PositionVolContribution",
    "ReconciliationReport",
    "ReplayConfig",
    "ReplayResult",
    "ReplayStep",
    "ReplaySummary",
    "ScenarioAttributionView",
    "ScenarioPnl",
    "ScenarioPnlBatchItem",
    "ScenarioRevalueView",
    "StrategyAllocationInput",
    "StressPnl",
    "StressResult",
    "TradeDirection",
    "TradeSpec",
    "TradeType",
    "TradeUniverse",
    "UnmatchedEntry",
    "UnsupportedContractVersionError",
    "WeightAllocationResult",
    "WeightAllocationSpec",
    "WeightingScheme",
    "WhatIfResult",
    "aggregate_full_cashflows",
    "aggregate_metrics",
    "allocate_weights",
    "credit_allocation",
    "credit_policies",
    "apply_scenario_and_revalue",
    "attribute_portfolio_pnl",
    "attribute_scenario_pnl",
    "brinson_fachler",
    "brinson_linked",
    "build_credit_vol_report",
    "campisi_attribution",
    "campisi_carino_link",
    "carino_link",
    "cell_returns_from_curves",
    "cell_returns_from_reference",
    "compute_factor_sensitivities",
    "compute_pnl_profiles",
    "excess_returns",
    "factor_brinson_attribution",
    "grid_attribution",
    "grid_carino_link",
    "mwr_xirr",
    "mwr_xirr_from_period",
    "optimize_portfolio",
    "portfolio_margin",
    "primitive_exposures",
    "rebalance_from_spec",
    "replay_portfolio",
    "scenario_pnl",
    "historical_risk_source",
    "schema",
    "twrr_linked",
    "twrr_modified_dietz",
    "aggregate_by_book",
    "revalue_affected",
    "value_portfolio",
]

class PortfolioError(FinstackError):
    """
    Portfolio validation failure (a ``ValueError``).

    Portfolio errors are classified by their Rust-owned kind: validation
    failures raise ``PortfolioError``, not-found failures (unknown entity,
    missing market data or FX rate, a valuation that failed on missing data)
    raise ``KeyError``, and computation failures raise ``RuntimeError``.

    Examples
    --------
    >>> from finstack_quant.portfolio import PortfolioError
    >>> str(PortfolioError("invalid portfolio"))
    'invalid portfolio'
    """

class ContractValidationError(FinstackError):
    """
    Persisted contract validation failure with structured diagnostics.

    ``code`` identifies the contract failure mode when supplied by the loader.
    ``report`` is a dictionary containing ``has_errors``, ``max_diagnostics``,
    ``truncated`` and an ordered ``diagnostics`` list with stable codes and optional
    RFC 6901 pointers. It is ``None`` when no report is available.

    Examples
    --------
    >>> from finstack_quant.portfolio import ContractValidationError
    >>> issubclass(ContractValidationError, ValueError)
    True
    """

    code: str | None
    report: dict[str, Any] | None

class UnsupportedContractVersionError(ContractValidationError):
    """
    Persisted payload uses an unsupported positive contract version.

    Examples
    --------
    >>> from finstack_quant.portfolio import ContractValidationError, UnsupportedContractVersionError
    >>> issubclass(UnsupportedContractVersionError, ContractValidationError)
    True
    """

class MissingContractVersionError(ContractValidationError):
    """
    Strict persisted payload omits its required contract version.

    Examples
    --------
    >>> from finstack_quant.portfolio import ContractValidationError, MissingContractVersionError
    >>> issubclass(MissingContractVersionError, ContractValidationError)
    True
    """

class MalformedContractSchemaError(ContractValidationError):
    """
    Persisted payload has a malformed or mismatched schema marker.

    Examples
    --------
    >>> from finstack_quant.portfolio import ContractValidationError, MalformedContractSchemaError
    >>> issubclass(MalformedContractSchemaError, ContractValidationError)
    True
    """

class ContractLimitExceededError(ContractValidationError):
    """
    Persisted payload exceeds a configured byte, count, or depth bound.

    Examples
    --------
    >>> from finstack_quant.portfolio import ContractValidationError, ContractLimitExceededError
    >>> issubclass(ContractLimitExceededError, ContractValidationError)
    True
    """
