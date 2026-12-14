"""Construct representative Python values for pickle coverage."""

from __future__ import annotations

from collections.abc import Callable

from finstack_quant.attribution import ReturnContributionResult, attribute_return_contribution
from finstack_quant.core.market_data import FxPairConvention
from finstack_quant.covenants import FutureBreach
from finstack_quant.models.correlation import CorrelatedBernoulli, LatentSingleFactor, LatentTwoFactor
from finstack_quant.models.monte_carlo import Estimate, ExerciseBoundaryPoint, LsmcPricer
from finstack_quant.portfolio import CandidatePosition, PositionVolContribution
from finstack_quant.valuations.instruments import Deposit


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
    return FutureBreach.from_json(
        '{"covenant_id":"min_dscr","covenant_description":"DSCR >= 1.20x","breach_date":"2026-06-30",'
        '"projected_value":1.1,"threshold":1.2,"headroom_raw":-0.1,"headroom":-0.0833,"breach_probability":1.0}'
    )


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


EXTRA_PICKLE_FACTORIES: dict[type, Callable[[], object]] = {
    ReturnContributionResult: _return_contribution_result,
    FxPairConvention: lambda: FxPairConvention("USD", "JPY", 0.01),
    CorrelatedBernoulli: lambda: CorrelatedBernoulli(0.2, 0.35, 0.4),
    LatentSingleFactor: lambda: LatentSingleFactor(0.25, 0.1),
    LatentTwoFactor: LatentTwoFactor.rmbs_standard,
    FutureBreach: _future_breach,
    Estimate: _estimate,
    ExerciseBoundaryPoint: _exercise_boundary_point,
    CandidatePosition: _candidate_position,
    PositionVolContribution: _position_vol_contribution,
}
