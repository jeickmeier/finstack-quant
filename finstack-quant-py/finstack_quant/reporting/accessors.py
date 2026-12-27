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

from .plots._cashflows import CashFlowSchedulePlots, InstrumentCashflowEnvelopePlots
from .plots._curves import (
    DiagnosticsPlots,
    ForwardCurvePlots,
    InflationCurvePlots,
    PriceCurvePlots,
    PublishedCurvePlots,
)
from .plots._fixed_income import BondBreakevenLadderPlots, BondWorkoutLadderPlots, ConvertibleSpotLadderPlots
from .plots._instruments import BaseCorrelationCurvePlots, HazardCurvePlots, SculptedDebtResultPlots
from .plots._markets import CalibrationReportPlots, DiscountCurvePlots, VolSurfacePlots
from .plots._option_diagnostics import FxDeltaVolSurfacePlots
from .plots._payments import AccrualIndexPlots
from .plots._performance import PerformancePlots
from .plots._portfolio import VarResultPlots
from .plots._pricing import EquityOptionPlots
from .plots._private_markets import BasketPlots, PrivateMarketsFundPlots, RealEstateAssetPlots
from .plots._rates import VolCubeExpirySlicePlots, VolCubePlots
from .plots._securitized import DefaultModelSpecPlots, FacilityProjectionPlots
from .plots._structured import PoolReportPlots, ScenarioTablePlots, SimulationDiagnosticsPlots, TrancheCashflowsPlots
from .plots._valuation import ValuationResultPlots

__all__ = [
    "AccrualIndexPlots",
    "BaseCorrelationCurvePlots",
    "BasketPlots",
    "BondBreakevenLadderPlots",
    "BondWorkoutLadderPlots",
    "CalibrationReportPlots",
    "CashFlowSchedulePlots",
    "ConvertibleSpotLadderPlots",
    "DefaultModelSpecPlots",
    "DiagnosticsPlots",
    "DiscountCurvePlots",
    "EquityOptionPlots",
    "FacilityProjectionPlots",
    "ForwardCurvePlots",
    "FxDeltaVolSurfacePlots",
    "HazardCurvePlots",
    "InflationCurvePlots",
    "InstrumentCashflowEnvelopePlots",
    "PerformancePlots",
    "PoolReportPlots",
    "PriceCurvePlots",
    "PrivateMarketsFundPlots",
    "PublishedCurvePlots",
    "RealEstateAssetPlots",
    "ScenarioTablePlots",
    "SculptedDebtResultPlots",
    "SimulationDiagnosticsPlots",
    "TrancheCashflowsPlots",
    "ValuationResultPlots",
    "VarResultPlots",
    "VolCubeExpirySlicePlots",
    "VolCubePlots",
    "VolSurfacePlots",
]
