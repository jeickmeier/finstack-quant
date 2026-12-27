"""The charts an object draws of itself, reached as ``obj.plot``.

``obj.plot`` returns the helper class for that object's type. Calling the
helper, as ``obj.plot(...)``, draws the main chart. Its methods draw the
others. A class without one obvious chart has methods only.

Every chart draws into one Matplotlib axes and returns it. Pass ``ax`` to add
to an existing panel, or omit it for a new figure. Theme, units and overlays
follow :mod:`~finstack_quant.reporting.plots`, which holds the charts that take
several objects.

Examples:
--------
>>> from matplotlib.figure import Figure
>>> from finstack_quant.core.market_data import DiscountCurve
>>> curve = DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f")
>>> left, right = Figure().subplots(1, 2)
>>> curve.plot(ax=left) is left
True
>>> curve.plot.discount_factors(ax=right) is right
True
"""

from .plots._analytics import DatedSeriesPlots, LookbackReturnsPlots
from .plots._attribution import PnlAttributionPlots, PortfolioAttributionPlots, ReturnContributionResultPlots
from .plots._benchmark import MultiFactorResultPlots, RollingGreeksPlots
from .plots._capital import (
    LboResultPlots,
    RecoveryWaterfallReportPlots,
    RecoveryWaterfallResultPlots,
    RelativeValueDimensionPlots,
    RelativeValueReportPlots,
    WeightedEclResultPlots,
)
from .plots._cashflows import CashFlowSchedulePlots, InstrumentCashflowEnvelopePlots
from .plots._covenants import CovenantForecastPlots, MonteCarloBreachResultPlots, StatementCovenantAssessmentPlots
from .plots._curves import (
    DiagnosticsPlots,
    ForwardCurvePlots,
    InflationCurvePlots,
    PriceCurvePlots,
    PublishedCurvePlots,
    YieldForecastPlots,
    YieldPcaPlots,
)
from .plots._dcf import CorporateValuationResultPlots, DcfDistributionResultPlots, DcfSensitivityGridResultPlots
from .plots._derivatives import DeltaHedgeLedgerPlots, OptionMarketParamsPlots
from .plots._dynamics import PathDatasetPlots, PathSummaryPlots, SimulatedPathsPlots
from .plots._exposure import ExposureProfilePlots, ImProfilePlots, XvaResultPlots
from .plots._factor import FactorPnlProfilePlots, RiskBudgetResultPlots, RiskDecompositionPlots, SensitivityMatrixPlots
from .plots._features import PanelTransformResultPlots
from .plots._fixed_income import BondBreakevenLadderPlots, BondWorkoutLadderPlots, ConvertibleSpotLadderPlots
from .plots._fundamentals import (
    CapitalStructureCashflowsPlots,
    CapitalStructureSummaryPlots,
    CheckReportPlots,
    CreditAssessmentPlots,
    CreditContextReportPlots,
    NormalizationResultPlots,
    StatementResultPlots,
    VarianceReportPlots,
)
from .plots._holdings import (
    BrinsonPeriodResultPlots,
    CarinoLinkedAttributionPlots,
    FiAttributionResultPlots,
    FiCarinoLinkedResultPlots,
    PortfolioCashflowsPlots,
    PortfolioMetricsPlots,
    PortfolioOptimizationResultPlots,
    PortfolioValuationPlots,
    ReplayResultPlots,
    WeightAllocationResultPlots,
)
from .plots._instruments import BaseCorrelationCurvePlots, HazardCurvePlots, SculptedDebtResultPlots
from .plots._margin import (
    EadResultPlots,
    FrtbSbaResultPlots,
    FrtbSensitivitiesPlots,
    ImResultPlots,
    PortfolioMarginResultPlots,
)
from .plots._markets import CalibrationReportPlots, DiscountCurvePlots, SabrSmilePlots, VolSurfacePlots
from .plots._option_diagnostics import FxDeltaVolSurfacePlots, TreeDatasetPlots
from .plots._payments import AccrualIndexPlots
from .plots._performance import PerformancePlots
from .plots._portfolio import (
    CorrelationResultPlots,
    PortfolioLossResultPlots,
    PositionRiskDecompositionPlots,
    StressAttributionPlots,
    VarResultPlots,
)
from .plots._pricing import EquityOptionPlots
from .plots._private_markets import BasketPlots, PrivateMarketsFundPlots, RealEstateAssetPlots
from .plots._rates import VolCubeExpirySlicePlots, VolCubePlots
from .plots._scenarios import (
    BridgeChartPlots,
    DcfShockReportPlots,
    HorizonResultPlots,
    MonteCarloResultsPlots,
    ScenarioPnlPlots,
)
from .plots._securitized import DefaultModelSpecPlots, FacilityProjectionPlots
from .plots._simulation import LsmcResultPlots
from .plots._structured import PoolReportPlots, ScenarioTablePlots, SimulationDiagnosticsPlots, TrancheCashflowsPlots
from .plots._valuation import ValuationResultPlots

__all__ = [
    "AccrualIndexPlots",
    "BaseCorrelationCurvePlots",
    "BasketPlots",
    "BondBreakevenLadderPlots",
    "BondWorkoutLadderPlots",
    "BridgeChartPlots",
    "BrinsonPeriodResultPlots",
    "CalibrationReportPlots",
    "CapitalStructureCashflowsPlots",
    "CapitalStructureSummaryPlots",
    "CarinoLinkedAttributionPlots",
    "CashFlowSchedulePlots",
    "CheckReportPlots",
    "ConvertibleSpotLadderPlots",
    "CorporateValuationResultPlots",
    "CorrelationResultPlots",
    "CovenantForecastPlots",
    "CreditAssessmentPlots",
    "CreditContextReportPlots",
    "DatedSeriesPlots",
    "DcfDistributionResultPlots",
    "DcfSensitivityGridResultPlots",
    "DcfShockReportPlots",
    "DefaultModelSpecPlots",
    "DeltaHedgeLedgerPlots",
    "DiagnosticsPlots",
    "DiscountCurvePlots",
    "EadResultPlots",
    "EquityOptionPlots",
    "ExposureProfilePlots",
    "FacilityProjectionPlots",
    "FactorPnlProfilePlots",
    "FiAttributionResultPlots",
    "FiCarinoLinkedResultPlots",
    "ForwardCurvePlots",
    "FrtbSbaResultPlots",
    "FrtbSensitivitiesPlots",
    "FxDeltaVolSurfacePlots",
    "HazardCurvePlots",
    "HorizonResultPlots",
    "ImProfilePlots",
    "ImResultPlots",
    "InflationCurvePlots",
    "InstrumentCashflowEnvelopePlots",
    "LboResultPlots",
    "LookbackReturnsPlots",
    "LsmcResultPlots",
    "MonteCarloBreachResultPlots",
    "MonteCarloResultsPlots",
    "MultiFactorResultPlots",
    "NormalizationResultPlots",
    "OptionMarketParamsPlots",
    "PanelTransformResultPlots",
    "PathDatasetPlots",
    "PathSummaryPlots",
    "PerformancePlots",
    "PnlAttributionPlots",
    "PoolReportPlots",
    "PortfolioAttributionPlots",
    "PortfolioCashflowsPlots",
    "PortfolioLossResultPlots",
    "PortfolioMarginResultPlots",
    "PortfolioMetricsPlots",
    "PortfolioOptimizationResultPlots",
    "PortfolioValuationPlots",
    "PositionRiskDecompositionPlots",
    "PriceCurvePlots",
    "PrivateMarketsFundPlots",
    "PublishedCurvePlots",
    "RealEstateAssetPlots",
    "RecoveryWaterfallReportPlots",
    "RecoveryWaterfallResultPlots",
    "RelativeValueDimensionPlots",
    "RelativeValueReportPlots",
    "ReplayResultPlots",
    "ReturnContributionResultPlots",
    "RiskBudgetResultPlots",
    "RiskDecompositionPlots",
    "RollingGreeksPlots",
    "SabrSmilePlots",
    "ScenarioPnlPlots",
    "ScenarioTablePlots",
    "SculptedDebtResultPlots",
    "SensitivityMatrixPlots",
    "SimulatedPathsPlots",
    "SimulationDiagnosticsPlots",
    "StatementCovenantAssessmentPlots",
    "StatementResultPlots",
    "StressAttributionPlots",
    "TrancheCashflowsPlots",
    "TreeDatasetPlots",
    "ValuationResultPlots",
    "VarResultPlots",
    "VarianceReportPlots",
    "VolCubeExpirySlicePlots",
    "VolCubePlots",
    "VolSurfacePlots",
    "WeightAllocationResultPlots",
    "WeightedEclResultPlots",
    "XvaResultPlots",
    "YieldForecastPlots",
    "YieldPcaPlots",
]
