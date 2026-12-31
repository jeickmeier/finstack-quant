"""Inputs and representative getters for serialization tests."""

from __future__ import annotations

from collections.abc import Callable

from finstack_quant.attribution import ReturnContributionResult, attribute_return_contribution
from finstack_quant.calibration import ParametricCurveParams
from finstack_quant.core.market_data import FxPairConvention
from finstack_quant.covenants import (
    Covenant,
    CovenantEngine,
    CovenantForecastConfig,
    CovenantSpec,
    CovenantType,
    FutureBreach,
    forecast_breaches,
)
from finstack_quant.margin import CsaSpec, MarginCall, MarginCallSchedule, VmCalculator
from finstack_quant.models.correlation import CorrelatedBernoulli, LatentSingleFactor, LatentTwoFactor
from finstack_quant.models.monte_carlo import Estimate, ExerciseBoundaryPoint, LsmcPricer
from finstack_quant.portfolio import CandidatePosition, PositionVolContribution
from finstack_quant.valuations.instruments import Deposit

# Each result class must expose a public value we can read after reconstruction.
# Keep these beside the samples used by test_value_class_examples_round_trip.
RESULT_GETTERS: dict[str, str] = {
    "finstack_quant.attribution.AttributionResultEnvelope": "results_meta",
    "finstack_quant.attribution.PnlAttribution": "currency",
    "finstack_quant.attribution.ReturnContributionResult": "portfolio_return",
    "finstack_quant.scenarios.ApplicationReport": "operations_applied",
    "finstack_quant.scenarios.ScenarioSpec": "id",
    "finstack_quant.scenarios.ScenarioValidationReport": "valid",
    "finstack_quant.statements_analytics.TornadoEntry": "parameter_id",
    "finstack_quant.statements_analytics.GoalSeekResult": "achieved_value",
    "finstack_quant.statements_analytics.DependencyTree": "node_id",
    "finstack_quant.statements_analytics.ScenarioResults": "names",
    "finstack_quant.statements_analytics.LboResult": "entry_date",
    "finstack_quant.statements_analytics.StatementCovenantForecast": "reference_date",
    "finstack_quant.statements_analytics.ImpairedEclResult": "allowance",
    "finstack_quant.models.factor.FactorCovarianceMatrix": "factor_ids",
    "finstack_quant.models.factor.FactorModelConfig": "n_factors",
    "finstack_quant.scenarios.HorizonResult": "horizon_days",
    "finstack_quant.analytics.PeriodStats": "wins",
    "finstack_quant.analytics.BetaResult": "beta",
    "finstack_quant.analytics.CorrelationResult": "tickers",
    "finstack_quant.analytics.GreeksResult": "alpha",
    "finstack_quant.analytics.RollingGreeks": "dates",
    "finstack_quant.analytics.MultiFactorResult": "n_obs",
    "finstack_quant.analytics.DrawdownEpisode": "duration_days",
    "finstack_quant.analytics.LookbackReturns": "ref_date",
    "finstack_quant.analytics.DatedSeries": "value_column",
    "finstack_quant.models.monte_carlo.Estimate": "mean",
    "finstack_quant.models.monte_carlo.LrmGreeks": "price_distribution",
    "finstack_quant.models.monte_carlo.MoneyEstimate": "num_paths",
    "finstack_quant.models.monte_carlo.MonteCarloResult": "run",
    "finstack_quant.models.capture.PricingCapture": "streamed_paths",
    "finstack_quant.models.capture.PathDataset": "model",
    "finstack_quant.models.capture.TreeDataset": "total_steps",
    "finstack_quant.models.monte_carlo.PathSummary": "num_paths",
    "finstack_quant.core.math.stats.OlsResult": "coefficients",
    "finstack_quant.models.monte_carlo.ExerciseBoundaryPoint": "step",
    "finstack_quant.models.monte_carlo.LsmcResult": "pricing_start",
    "finstack_quant.models.volatility.SabrCalibrationOutcome": "winning_iterations",
    "finstack_quant.valuations.instruments.MertonMcResult": "num_paths",
    "finstack_quant.valuations.instruments.PathStatistics": "default_rate",
    "finstack_quant.valuations.instruments.RiskLadder": "shock",
    "finstack_quant.statements_analytics.ScoreSeries": "periods",
    "finstack_quant.margin.MarginCall": "settlement_date",
    "finstack_quant.margin.ImCollateralResult": "gross_initial_margin",
    "finstack_quant.margin.MvaResult": "mva",
    "finstack_quant.margin.XvaResult": "cva",
    "finstack_quant.margin.FrtbSbaResult": "binding_scenario",
    "finstack_quant.margin.EadResult": "ead",
    "finstack_quant.statements.StatementResult": "node_count",
    "finstack_quant.statements.NormalizationResult": "period",
    "finstack_quant.portfolio.BrinsonPeriodResult": "total_selection",
    "finstack_quant.portfolio.CarinoLinkedAttribution": "linked_selection",
    "finstack_quant.portfolio.DurationCellTable": "base_label",
    "finstack_quant.portfolio.ExcessReturnResult": "portfolio_excess_return",
    "finstack_quant.portfolio.FactorBrinsonResult": "benchmark_return",
    "finstack_quant.portfolio.FiAttributionResult": "portfolio_return",
    "finstack_quant.portfolio.FiCarinoLinkedResult": "linked_active_carry",
    "finstack_quant.portfolio.GridAttributionResult": "active_return",
    "finstack_quant.portfolio.GridCarinoLinkedResult": "linked_selection",
    "finstack_quant.portfolio.LinkedReturn": "cumulative",
    "finstack_quant.portfolio.ReplayResult": "summary.num_steps",
    "finstack_quant.portfolio.ScenarioPnlBatchItem": "scenario_id",
    "finstack_quant.portfolio.WeightAllocationResult": "scheme",
}


def _return_contribution_result() -> ReturnContributionResult:
    return attribute_return_contribution({
        "weighting": "gross",
        "positions": [
            {"id": "AAPL.XNAS", "market_value": 9_000.0, "return": 0.012, "groups": {"sector": "technology"}},
            {"id": "XOM.XNYS", "market_value": 1_000.0, "return": -0.004, "groups": {"sector": "energy"}},
        ],
        "factors": [{"factor": "value", "exposure": 0.10, "factor_return": 0.02}],
    })


def _future_breach() -> FutureBreach:
    import pandas as pd

    cov = Covenant(CovenantType.min_dscr(1.2), "min_dscr", "maintenance", "3M", True, 30)
    engine = CovenantEngine([CovenantSpec.with_metric(cov, "dscr").with_denominator_metric("debt_service")])
    df = pd.DataFrame({"dscr": [1.1], "debt_service": [100.0]}, index=pd.to_datetime(["2026-06-30"]))
    return forecast_breaches(engine, df, CovenantForecastConfig.deterministic("maintenance")).breaches[0]


def _estimate() -> Estimate:
    return Estimate.from_json(
        '{"mean":1.5,"stderr":0.02,"ci_95":[1.46,1.54],"num_paths":10000,"num_simulated_paths":10000}'
    )


def _exercise_boundary_point() -> ExerciseBoundaryPoint:
    result = LsmcPricer({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
        "exercise_at_start": True,
        "training_paths": 128,
        "num_paths": 128,
        "seed": "0",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 2,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    }).price_american({
        "spot": 100.0,
        "strike": 100.0,
        "rate": 0.05,
        "dividend_yield": 0.0,
        "volatility": 0.2,
        "time_to_expiry": 1.0,
        "option_type": "put",
    })
    return result.exercise_boundary[0]


def _candidate_position() -> CandidatePosition:
    return CandidatePosition("C1", "ACME", Deposit.example(), max_weight=0.5)


def _position_vol_contribution() -> PositionVolContribution:
    return PositionVolContribution.from_json('{"position_id":"p","factor_total":0.8,"idiosyncratic":0.2,"total":1.0}')


def _parametric_curve_params() -> ParametricCurveParams:
    return ParametricCurveParams(
        currency="USD",
        base_date="2026-05-08",
        model="ns",
        initial_params={
            "variant": "ns",
            "beta0": 0.03,
            "beta1": -0.02,
            "beta2": 0.01,
            "tau": 1.5,
        },
        tau_bounds={"variant": "ns", "tau": {"lower": 0.01, "upper": 30.0}},
    )


def _margin_schedule() -> MarginCallSchedule:
    vm = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
    return vm.generate_margin_calls([("2024-06-17", 1e6), ("2024-06-18", 4e5)], 0.0)


EXTRA_PICKLE_FACTORIES: dict[type, Callable[[], object]] = {
    MarginCallSchedule: _margin_schedule,
    MarginCall: lambda: _margin_schedule().calls[0],
    ReturnContributionResult: _return_contribution_result,
    FxPairConvention: lambda: FxPairConvention("USD", "JPY", 0.01),
    CorrelatedBernoulli: lambda: CorrelatedBernoulli(0.2, 0.35, 0.4),
    LatentSingleFactor: lambda: LatentSingleFactor(0.25),
    LatentTwoFactor: lambda: LatentTwoFactor(0.20, 0.25, -0.30),
    FutureBreach: _future_breach,
    Estimate: _estimate,
    ExerciseBoundaryPoint: _exercise_boundary_point,
    CandidatePosition: _candidate_position,
    PositionVolContribution: _position_vol_contribution,
    ParametricCurveParams: _parametric_curve_params,
}
