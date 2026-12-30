"""The charts an object draws of itself, reached as ``obj.plot``.

``obj.plot`` returns the helper class for that object's type. Calling the
helper, as ``obj.plot(...)``, draws the main chart. Its methods draw the
others. A class without one obvious chart has methods only.

Single-panel charts draw into one Matplotlib axes and return it. Pass ``ax`` to add
to an existing panel, or omit it for a new figure. A complete ``ExhibitFit``
returns a Matplotlib figure unless given an axes for a single panel. Theme, units and overlays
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
    EntityRecoveryPlots,
    LboResultPlots,
    RecoveryWaterfallReportPlots,
    RelativeValueDimensionPlots,
    RelativeValueReportPlots,
    WeightedEclResultPlots,
)
from .plots._cashflows import CashFlowSchedulePlots, InstrumentCashflowEnvelopePlots
from .plots._covenants import CovenantForecastPlots, MonteCarloBreachResultPlots, StatementCovenantAssessmentPlots
from .plots._credit_derivatives import CdsOptionSmilePlots, CdsSpreadCurvePlots, TrancheLossesPlots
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
from .plots._derivatives import DeltaHedgeLedgerPlots, FxForwardCurvePlots, OptionMarketParamsPlots, PriceProfilePlots
from .plots._dynamics import PathDatasetPlots, PathSummaryPlots, SimulatedPathsPlots
from .plots._econometrics import (
    ArimaFitPlots,
    DecompositionFitPlots,
    ForecastExplanationPlots,
    ForecastSummaryPlots,
    KalmanFitPlots,
    VarFitPlots,
)
from .plots._exhibit import ExhibitFitPlots
from .plots._exposure import ExposureProfilePlots, ImProfilePlots, XvaResultPlots
from .plots._factor import FactorPnlProfilePlots, RiskBudgetResultPlots, RiskDecompositionPlots, SensitivityMatrixPlots
from .plots._features import PanelTransformResultPlots
from .plots._fit_diagnostics import EvaluateSignalsFitPlots, ForecastEvaluationPlots, SignalHorizonPlots
from .plots._fixed_income import (
    BondBreakevenLadderPlots,
    BondWorkoutLadderPlots,
    ConvertibleSpotLadderPlots,
    PikTogglePlots,
    PriceSpreadPlots,
    PriceYieldPlots,
)
from .plots._fundamentals import (
    CapitalStructureCashflowsPlots,
    CapitalStructureSummaryPlots,
    CheckReportPlots,
    CreditAssessmentPlots,
    CreditContextReportPlots,
    NormalizationResultPlots,
    ScoreSeriesPlots,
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
from .plots._ladders import RiskLadderPlots
from .plots._margin import (
    EadResultPlots,
    FrtbSbaResultPlots,
    FrtbSensitivitiesPlots,
    ImResultPlots,
    MarginCallSchedulePlots,
    PortfolioMarginResultPlots,
)
from .plots._markets import CalibrationReportPlots, DiscountCurvePlots, SabrSmilePlots, VolSurfacePlots
from .plots._metrics import FuturesCurvePlots, MetricGridPlots
from .plots._models import GarchFitPlots, PcaFitPlots, RegimeFitPlots
from .plots._option_diagnostics import FxDeltaVolSurfacePlots, TreeDatasetPlots
from .plots._payments import AccrualIndexPlots
from .plots._performance import PerformancePlots
from .plots._portfolio import (
    CorrelationResultPlots,
    ExecutionCostPlots,
    PortfolioLossResultPlots,
    PositionRiskDecompositionPlots,
    StressAttributionPlots,
    VarResultPlots,
)
from .plots._pricing import EquityOptionPlots
from .plots._private_markets import BasketPlots, PrivateMarketsFundPlots, RealEstateAssetPlots
from .plots._rates import VolCubeExpirySlicePlots, VolCubePlots
from .plots._regression import (
    CorrelogramFitPlots,
    DidFitPlots,
    FeFitPlots,
    IvFitPlots,
    LinearFitPlots,
    LogitFitPlots,
    QuantileFitPlots,
    RobustFitPlots,
    RollingFitPlots,
)
from .plots._report import ReportFitPlots
from .plots._research import RiskReplayPlots, SignalStudyPlots, SpreadStudyPlots
from .plots._scenarios import (
    ArdlSimulationPlots,
    BridgeChartPlots,
    DcfShockReportPlots,
    HorizonResultPlots,
    HorizonSweepPlots,
    MonteCarloResultsPlots,
    ScenarioPnlPlots,
    SensitivityResultPlots,
)
from .plots._securitized import DefaultModelSpecPlots, FacilityProjectionPlots, PrepaymentSensitivityPlots
from .plots._simulation import EstimateProfilePlots, LsmcResultPlots, McConvergencePlots
from .plots._structured import PoolReportPlots, ScenarioTablePlots, SimulationDiagnosticsPlots, TrancheCashflowsPlots
from .plots._valuation import ValuationResultPlots

__all__ = [
    "AccrualIndexPlots",
    "ArdlSimulationPlots",
    "ArimaFitPlots",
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
    "CdsOptionSmilePlots",
    "CdsSpreadCurvePlots",
    "CheckReportPlots",
    "ConvertibleSpotLadderPlots",
    "CorporateValuationResultPlots",
    "CorrelationResultPlots",
    "CorrelogramFitPlots",
    "CovenantForecastPlots",
    "CreditAssessmentPlots",
    "CreditContextReportPlots",
    "DatedSeriesPlots",
    "DcfDistributionResultPlots",
    "DcfSensitivityGridResultPlots",
    "DcfShockReportPlots",
    "DecompositionFitPlots",
    "DefaultModelSpecPlots",
    "DeltaHedgeLedgerPlots",
    "DiagnosticsPlots",
    "DidFitPlots",
    "DiscountCurvePlots",
    "EadResultPlots",
    "EntityRecoveryPlots",
    "EquityOptionPlots",
    "EstimateProfilePlots",
    "EvaluateSignalsFitPlots",
    "ExecutionCostPlots",
    "ExhibitFitPlots",
    "ExposureProfilePlots",
    "FacilityProjectionPlots",
    "FactorPnlProfilePlots",
    "FeFitPlots",
    "FiAttributionResultPlots",
    "FiCarinoLinkedResultPlots",
    "ForecastEvaluationPlots",
    "ForecastExplanationPlots",
    "ForecastSummaryPlots",
    "ForwardCurvePlots",
    "FrtbSbaResultPlots",
    "FrtbSensitivitiesPlots",
    "FuturesCurvePlots",
    "FxDeltaVolSurfacePlots",
    "FxForwardCurvePlots",
    "GarchFitPlots",
    "HazardCurvePlots",
    "HorizonResultPlots",
    "HorizonSweepPlots",
    "ImProfilePlots",
    "ImResultPlots",
    "InflationCurvePlots",
    "InstrumentCashflowEnvelopePlots",
    "IvFitPlots",
    "KalmanFitPlots",
    "LboResultPlots",
    "LinearFitPlots",
    "LogitFitPlots",
    "LookbackReturnsPlots",
    "LsmcResultPlots",
    "MarginCallSchedulePlots",
    "McConvergencePlots",
    "MetricGridPlots",
    "MonteCarloBreachResultPlots",
    "MonteCarloResultsPlots",
    "MultiFactorResultPlots",
    "NormalizationResultPlots",
    "OptionMarketParamsPlots",
    "PanelTransformResultPlots",
    "PathDatasetPlots",
    "PathSummaryPlots",
    "PcaFitPlots",
    "PerformancePlots",
    "PikTogglePlots",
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
    "PrepaymentSensitivityPlots",
    "PriceCurvePlots",
    "PriceProfilePlots",
    "PriceSpreadPlots",
    "PriceYieldPlots",
    "PrivateMarketsFundPlots",
    "PublishedCurvePlots",
    "QuantileFitPlots",
    "RealEstateAssetPlots",
    "RecoveryWaterfallReportPlots",
    "RegimeFitPlots",
    "RelativeValueDimensionPlots",
    "RelativeValueReportPlots",
    "ReplayResultPlots",
    "ReportFitPlots",
    "ReturnContributionResultPlots",
    "RiskBudgetResultPlots",
    "RiskDecompositionPlots",
    "RiskLadderPlots",
    "RiskReplayPlots",
    "RobustFitPlots",
    "RollingFitPlots",
    "RollingGreeksPlots",
    "SabrSmilePlots",
    "ScenarioPnlPlots",
    "ScenarioTablePlots",
    "ScoreSeriesPlots",
    "SculptedDebtResultPlots",
    "SensitivityMatrixPlots",
    "SensitivityResultPlots",
    "SignalHorizonPlots",
    "SignalStudyPlots",
    "SimulatedPathsPlots",
    "SimulationDiagnosticsPlots",
    "SpreadStudyPlots",
    "StatementCovenantAssessmentPlots",
    "StatementResultPlots",
    "StressAttributionPlots",
    "TrancheCashflowsPlots",
    "TrancheLossesPlots",
    "TreeDatasetPlots",
    "ValuationResultPlots",
    "VarFitPlots",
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
