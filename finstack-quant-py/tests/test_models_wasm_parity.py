"""Cross-host fixtures for the ``finstack_quant.models`` namespaces.

Each case computes one result through the Python binding and compares it with
``tests/data/models_wasm_parity.json``. The WASM facade test
``finstack-quant-wasm/tests/facade/models_parity.test.mjs`` computes the same
cases through the JavaScript binding and compares with the same file.
When a financial convention changes, update the affected rows from independent
references prepared outside the tests. The seeded simulation references in
``models_pins.json`` document the sampling law and numerical budgets.
"""

from __future__ import annotations

from collections.abc import Callable
from datetime import date
from itertools import pairwise
import json
import math
from pathlib import Path
from typing import Any

import pytest

from finstack_quant import models
from finstack_quant.core.market_data import (
    DiscountCurve,
    FxDeltaVolSurface,
    VolCube,
    VolCubeExpirySlice,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.models import correlation, factor as factor_model, liquidity, monte_carlo, volatility
from finstack_quant.models.credit import (
    AssetDynamics,
    CreditState,
    DynamicRecoverySpec,
    EndogenousHazardSpec,
    MertonBarrierType,
    MertonModel,
    RatingFactorTable,
    ToggleExerciseModel,
    entity_recovery,
    lgd,
    liability_management,
    lme_recovery,
    migration,
    pd as pd_models,
    scoring,
)
from finstack_quant.models.factor import credit as factor_credit, risk as factor_risk
from finstack_quant.models.rates import dtsm, hull_white
from tests.models.credit_snapshots import BASIS, FACTOR_TABLE, SCALE_A, SCALE_B, SOURCE

ROOT = Path(__file__).parents[2]
PARITY = Path(__file__).parent / "data" / "models_wasm_parity.json"
INPUTS = json.loads(PARITY.with_name("models_parity_inputs.json").read_text())
CANONICAL_MODEL = ROOT / "finstack-quant/factor/tests/data/canonical/credit_factor_model.json"

# Monte Carlo and iterative results go through libm on each target; everything
# else is closed form. See INVARIANTS.md section 2.1.
REL_TOL = 1e-9
ABS_TOL = 1e-12

MERTON = (100.0, 0.25, 80.0, 0.05)
PATH_GRID = {"time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4}, "num_paths": 3, "seed": "42"}
ROUGH_BERGOMI = {
    "type": "rough_bergomi",
    "r": 0.03,
    "q": 0.01,
    "hurst": {"h": 0.1},
    "eta": 1.2,
    "rho": -0.7,
    "xi": {"interpolation": "linear", "times": [0.0, 1.0], "values": [0.04, 0.05]},
}
# One `PathSimulationSpec` per process family; the same objects are in
# `models_parity.test.mjs`, and each case compares the whole `PathSummary`.
PATH_SPECS = {
    "gbm": {
        "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        **PATH_GRID,
    },
    "local_vol": {
        "process": {
            "type": "local_vol",
            "boundary": "flat",
            "r": 0.04,
            "q": 0.01,
            "surface": {
                "expiries": [0.25, 1.0],
                "strikes": [80.0, 100.0, 120.0],
                "kind": "explicit",
                "local_vols": [0.30, 0.22, 0.18, 0.26, 0.20, 0.17],
            },
        },
        "scheme": "log_euler",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0],
        **PATH_GRID,
    },
    "heston": {
        "process": {
            "type": "heston",
            "r": 0.04,
            "q": 0.01,
            "kappa": 2.0,
            "theta": 0.05,
            "vol_of_vol": 0.3,
            "rho": -0.7,
            "v0": 0.03,
        },
        "scheme": "qe_m",
        "use_parallel": False,
        "initial_state": [100.0],
        "antithetic": True,
        **PATH_GRID,
    },
    "hull_white_1f": {
        "process": {
            "type": "hull_white_1f",
            "kappa": 0.8,
            "volatility": {"times": [0.0], "values": [0.01]},
            "theta_curve": [0.05],
            "theta_times": [0.0],
        },
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [0.02],
        **PATH_GRID,
    },
    "multi_gbm": {
        "process": {
            "type": "multi_gbm",
            "assets": [{"r": 0.04, "q": 0.01, "sigma": 0.25}, {"r": 0.04, "q": 0.03, "sigma": 0.15}],
            "pivot_tolerance": 0.0,
            "correlation": [1.0, 0.6, 0.6, 1.0],
        },
        "scheme": "exact",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [100.0, 50.0],
        **PATH_GRID,
    },
    "cir_plus_plus": {
        "process": {
            "type": "cir_plus_plus",
            "params": {"kappa": 0.5, "theta": 0.04, "sigma": 0.1},
            "shift_curve": [0.01, 0.02],
            "shift_times": [0.0, 0.5],
        },
        "scheme": "qe",
        "use_parallel": False,
        "antithetic": False,
        "initial_state": [0.04],
        "time_grid": {"type": "times", "times": [0.0, 0.25, 0.5, 1.0]},
        "num_paths": 3,
        "seed": "42",
    },
    "rough_bergomi": {
        "process": ROUGH_BERGOMI,
        "scheme": "rough_bergomi_euler",
        "use_parallel": False,
        "initial_state": [100.0],
        "antithetic": True,
        **PATH_GRID,
    },
}
GBM = (100.0, 100.0, 0.05, 0.0, 0.2, 1.0)


def _asian(option_type: str, averaging: str, schedule: str) -> dict[str, Any]:
    """Flat carry at the monthly or terminal observations of the parity fixture."""
    return {
        **INPUTS["asian"],
        "option_type": option_type,
        "averaging": averaging,
        "projected_fixings": INPUTS[schedule],
    }


def _gbm(option_type: str) -> dict[str, Any]:
    """``GBM`` as the serde ``OptionMarketParams`` of the closed-form and Monte Carlo pricers."""
    spot, strike, rate, div_yield, vol, expiry = GBM
    return {
        "spot": spot,
        "strike": strike,
        "rate": rate,
        "dividend_yield": div_yield,
        "volatility": vol,
        "time_to_expiry": expiry,
        "option_type": option_type,
    }


GRADES = [("A", 0.01, 0.005), ("B", 0.10, 0.04), ("C", 1.0, 0.30)]
TRANSITIONS = [[0.90, 0.08, 0.02], [0.10, 0.80, 0.10], [0.0, 0.0, 1.0]]
GENERATOR = [[-0.10, 0.08, 0.02], [0.10, -0.20, 0.10], [0.0, 0.0, 0.0]]


def _usd(amount: str) -> dict[str, str]:
    return {"amount": amount, "currency": "USD"}


# A term loan with a pledged plant and a guarantee, notes at the holding company
# and an intercompany loan. The same structure is in `models_parity.test.mjs`.
RECOVERY_STRUCTURE = {
    "entities": [
        {"id": "HoldCo", "assets": _usd("10")},
        {"id": "OpCo", "assets": _usd("60"), "administrative_cost": _usd("5"), "owner": "HoldCo"},
    ],
    "pools": [{"id": "plant", "entity": "OpCo", "value": _usd("50"), "haircut": 0.2}],
    "claims": [
        {
            "id": "term loan",
            "amount": _usd("100"),
            "liens": [{"pool": "plant", "rank": 1}],
            "obligors": [{"entity": "OpCo", "rank": 1}, {"entity": "HoldCo", "rank": 1, "cap": _usd("50")}],
        },
        {"id": "notes", "amount": _usd("50"), "obligors": [{"entity": "HoldCo", "rank": 1}]},
    ],
    "intercompany": [{"id": "upstream", "lender": "HoldCo", "borrower": "OpCo", "amount": _usd("40"), "rank": 1}],
}
LME_STEPS = [
    {"kind": "drop_down", "from": "OpCo", "to": "UnSub", "assets": _usd("10"), "pools": ["plant"]},
    {
        "kind": "uptier",
        "exchanges": [{"claim": "term loan", "participation": 0.6, "exchange_rate": 0.9, "new_claim": "first-out"}],
    },
    {
        "kind": "double_dip",
        "claim": "new notes",
        "amount": _usd("20"),
        "finance_entity": "Finance",
        "owner": "HoldCo",
        "borrower": "OpCo",
        "loan_rank": 1,
        "guarantors": [{"entity": "OpCo", "rank": 1}],
        "cash_kept": _usd("20"),
    },
]
# The same workout model and scoring inputs are in `models_parity.test.mjs`.
WORKOUT = {
    "collateral": [{"id": 1, "collateral_type": "real_estate", "book_value": 800_000.0, "haircut": 0.3}],
    "costs": {"direct_cost_rate": 0.05, "indirect_cost_rate": 0.03},
    "workout_years": 2.0,
    "discount_rate": 0.05,
}
ALTMAN_Z = {
    "working_capital_to_total_assets": 0.1,
    "retained_earnings_to_total_assets": 0.2,
    "ebit_to_total_assets": 0.15,
    "market_equity_to_total_liabilities": 1.5,
    "sales_to_total_assets": 1.1,
}
ALTMAN_Z_PRIME = {
    "working_capital_to_total_assets": 0.1,
    "retained_earnings_to_total_assets": 0.2,
    "ebit_to_total_assets": 0.15,
    "book_equity_to_total_liabilities": 0.9,
    "sales_to_total_assets": 1.1,
}
ALTMAN_Z_DOUBLE_PRIME = {
    "working_capital_to_total_assets": 0.1,
    "retained_earnings_to_total_assets": 0.2,
    "ebit_to_total_assets": 0.15,
    "book_equity_to_total_liabilities": 0.9,
}
OHLSON = {
    "log_total_assets_adjusted": 5.0,
    "total_liabilities_to_total_assets": 0.6,
    "working_capital_to_total_assets": 0.1,
    "current_liabilities_to_current_assets": 0.8,
    "liabilities_exceed_assets": 0.0,
    "net_income_to_total_assets": 0.05,
    "funds_from_operations_to_total_liabilities": 0.2,
    "negative_net_income_two_years": 0.0,
    "net_income_change": 0.1,
}
ZMIJEWSKI = {
    "net_income_to_total_assets": 0.05,
    "total_debt_to_total_assets": 0.6,
    "current_assets_to_current_liabilities": 1.5,
}
EXPOSURES = [
    ("A", 100.0, 0.02, 0.6, [0.4]),
    ("B", 150.0, 0.05, 0.5, [0.5]),
    ("C", 80.0, 0.10, 0.7, [0.3]),
]
PNLS = [
    [1.0, -2.0, 0.5, -4.0, 2.0, -1.0, 0.2, -3.0, 1.5, -0.5],
    [-0.5, -1.0, 1.0, -2.5, 0.3, 0.8, -0.7, -1.5, 0.4, 0.1],
]
PROFILE = {
    "instrument_id": "ACME",
    "observation_days": 20,
    "bid": 99.95,
    "ask": 100.05,
    "avg_daily_volume": 1_000_000.0,
    "spread_volatility": {"kind": "relative", "value": 0.0002},
}
TENORS = [1.0, 2.0, 5.0, 10.0]
YIELDS = [
    [0.030, 0.032, 0.036, 0.040],
    [0.031, 0.033, 0.036, 0.041],
    [0.029, 0.031, 0.035, 0.039],
    [0.032, 0.034, 0.038, 0.041],
    [0.033, 0.034, 0.037, 0.042],
    [0.031, 0.032, 0.036, 0.040],
    [0.030, 0.033, 0.037, 0.041],
    [0.034, 0.035, 0.039, 0.043],
]
STRIKES = [80.0, 90.0, 100.0, 110.0, 120.0]
EXPIRIES = [0.5, 1.0]
VOLS = [[0.28, 0.24, 0.20, 0.21, 0.23], [0.27, 0.235, 0.21, 0.215, 0.23]]
SVI = (0.04, 0.4, -0.4, 0.0, 0.2)
# Implied skew, flat in expiry by cash strike, and one forward per expiry.
LV_EXPIRIES = [0.25, 0.5, 1.0, 2.0]
LV_SMILE = [0.24, 0.22, 0.20, 0.19, 0.185]
LV_FORWARDS = [100.5, 101.0, 102.0, 104.0]
CAP_PERIODS = [(0.25, 0.25, 0.5, 0.5, 0.25), (0.5, 0.5, 0.75, 0.75, 0.25), (0.75, 0.75, 1.0, 1.0, 0.25)]


def _merton() -> MertonModel:
    return MertonModel(*MERTON, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())


def _state() -> CreditState:
    return CreditState({"type": "feature", "variable": "leverage", "basis": "debt / assets", "value": 0.8})


def _scale() -> migration.RatingScale:
    return migration.RatingScale.custom(["A", "B", "D"], "D")


def _generator() -> migration.GeneratorMatrix:
    return migration.GeneratorMatrix(_scale(), GENERATOR)


def _master_scale() -> pd_models.MasterScale:
    return pd_models.MasterScale(SOURCE, BASIS, [pd_models.MasterScaleGrade(*grade) for grade in GRADES])


def _profile() -> liquidity.LiquidityProfile:
    return liquidity.LiquidityProfile(
        instrument_id=PROFILE["instrument_id"],
        observation_days=PROFILE["observation_days"],
        bid=PROFILE["bid"],
        ask=PROFILE["ask"],
        avg_daily_volume=PROFILE["avg_daily_volume"],
        spread_volatility=PROFILE["spread_volatility"],
    )


def _trade() -> liquidity.TradeParams:
    return liquidity.TradeParams(50_000.0, 5.0, 0.02, 100.0)


def _panel() -> dtsm.YieldPanel:
    return dtsm.YieldPanel(TENORS, YIELDS)


def _changes() -> list[list[float]]:
    return [[b - a for a, b in zip(prev, row, strict=True)] for prev, row in pairwise(YIELDS)]


def _money(estimate: Any) -> list[float]:
    return [estimate.mean.amount, estimate.stderr]


def _numeric_amounts(value: Any) -> Any:
    """Parse every ``Money`` wire amount (a decimal string) into a float.

    The two hosts link different ``exp``/``ln`` implementations, so simulated
    amounts can differ in the last digit; as numbers they are compared with
    the same tolerance as every other value.
    """
    if isinstance(value, dict):
        if set(value) == {"amount", "currency"}:
            return {"amount": float(value["amount"]), "currency": value["currency"]}
        return {key: _numeric_amounts(item) for key, item in value.items()}
    if isinstance(value, list):
        return [_numeric_amounts(item) for item in value]
    return value


def _cube() -> VolCube:
    return VolCube(
        "CUBE",
        [1.0, 2.0],
        [5.0],
        [
            {"alpha": 0.02, "beta": 0.5, "rho": -0.2, "nu": 0.4},
            {"alpha": 0.03, "beta": 0.5, "rho": -0.1, "nu": 0.3},
        ],
        [0.03, 0.035],
    )


def _surface_vols(surface: Any) -> list[float]:
    return json.loads(surface.to_json())["vols_row_major"]


def _json(value: Any) -> Any:
    return json.loads(value.to_json())


def _merton_cases() -> dict[str, Callable[[], Any]]:
    model = _merton
    return {
        "merton.default_probability": lambda: model().default_probability(1.0),
        "merton.default_probabilities": lambda: model().default_probabilities([1.0, 3.0, 5.0]).to_list(),
        "merton.distance_to_default": lambda: [
            model().distance_to_default(1.0),
            model().distance_to_default_with_drift(0.08, 1.0),
            model().default_probability_with_drift(0.08, 1.0),
        ],
        "merton.spreads": lambda: [
            model().implied_spread(5.0, 0.4),
            model().debt_spread(5.0),
            model().cds_proxy_spread(5.0, 0.4, 20, "terminal_proxy"),
        ],
        "merton.implied_equity": lambda: list(model().implied_equity(1.0)),
        "merton.kmv_default_point": lambda: MertonModel.kmv_default_point(40.0, 60.0),
        "merton.hazard_curve_sp": lambda: (
            model()
            .to_hazard_curve(
                "ACME", date(2025, 1, 15), [1.0, 3.0, 5.0], 0.4, "act_365f", {"survival_basis": "terminal_proxy"}
            )[0]
            .sp(5.0)
        ),
        "merton.simulate_paths": lambda: list(model().simulate_paths(2, 4, 1.0, 7, 0, True).asset_values),
        "merton.from_equity": lambda: [
            MertonModel.from_equity(
                30.0, 0.6, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
            )[0].asset_value,
            MertonModel.from_equity(
                30.0, 0.6, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
            )[0].asset_vol,
        ],
        "merton.from_cds_proxy_spread": lambda: (
            MertonModel.from_cds_proxy_spread({
                "quote_bp": 250.0,
                "quote_tolerance_bp": 1e-08,
                "debt_barrier": 80.0,
                "asset_value": 100.0,
                "recovery": 0.4,
                "risk_free_rate": 0.05,
                "payout_rate": 0.0,
                "maturity": 5.0,
                "intervals": 20,
                "bracket": [0.15, 0.4],
                "vol_tolerance": 1e-13,
                "max_iterations": 100,
            })[0].asset_vol
        ),
        "merton.from_target_pd": lambda: (
            MertonModel.from_target_pd(
                100.0, 0.25, 0.05, 0.03, 0.05, 1.0, {"measure": "risk_neutral", "log_tail_tolerance": 1e-11}
            )[0].debt_barrier
        ),
        "merton.credit_grades": lambda: MertonModel.credit_grades(40.0, 0.4, 60.0, 0.03, 0.3, 0.5).default_probability(
            5.0
        ),
        "merton.new_with_dynamics": lambda: MertonModel(
            100.0,
            0.25,
            80.0,
            0.05,
            0.01,
            MertonBarrierType.first_passage(0.02),
            AssetDynamics.geometric_brownian(),
        ).default_probability(1.0),
        "merton.jump_diffusion": lambda: MertonModel(
            100.0,
            0.25,
            80.0,
            0.05,
            0.0,
            MertonBarrierType.terminal(),
            AssetDynamics.jump_diffusion(0.5, -0.05, 0.1, 1e-16, 1_000_000),
        ).default_probability(1.0),
        "dynamic_recovery.recovery_at_notional": lambda: [
            DynamicRecoverySpec.constant(0.4).recovery_at_notional(250.0),
            DynamicRecoverySpec.inverse_linear(0.4, 100.0).recovery_at_notional(250.0),
            DynamicRecoverySpec.inverse_power(0.4, 100.0, 0.5).recovery_at_notional(250.0),
            DynamicRecoverySpec.floored_inverse(0.4, 100.0, 0.25).recovery_at_notional(250.0),
            DynamicRecoverySpec.linear_decline(0.4, 100.0, 0.1, 0.05).recovery_at_notional(250.0),
        ],
        "endogenous_hazard.hazard": lambda: [
            EndogenousHazardSpec.power_law(0.10, 1.5, 2.5).hazard_at_leverage(1.8),
            EndogenousHazardSpec.exponential(0.10, 1.5, 2.0).hazard_at_leverage(1.8),
            EndogenousHazardSpec.tabular([1.0, 2.0], [0.05, 0.15]).hazard_at_leverage(1.8),
            EndogenousHazardSpec.power_law(0.10, 1.5, 2.5).hazard_after_pik_accrual(120.0, 80.0),
        ],
        "toggle.should_pik": lambda: [
            ToggleExerciseModel.threshold("leverage", 0.7, "above").should_pik(_state(), 0.5),
            ToggleExerciseModel.stochastic("leverage", -2.0, 4.0).should_pik(_state(), 0.5),
            ToggleExerciseModel.stochastic("leverage", -2.0, 4.0).should_pik(_state(), 0.9),
            ToggleExerciseModel.equity_comparison({
                "paths": 8,
                "steps": 2,
                "horizon": 1.0,
                "asset_vol": 0.0,
                "risk_free_rate": 0.03,
                "seed": "42",
                "stream": "7",
                "work_budget": 16,
            }).should_pik(
                CreditState({
                    "type": "equity_comparison",
                    "asset_value": 125.0,
                    "debt": 100.0,
                    "cash_outflow": 2.0,
                    "pik_addition": 2.0,
                })
            ),
        ],
        "rating_factors": lambda: [
            RatingFactorTable.from_json(FACTOR_TABLE).get_factor("B2"),
            RatingFactorTable.from_json(FACTOR_TABLE).get_factor("Baa3"),
            RatingFactorTable.from_json(FACTOR_TABLE).rating_from_warf(485.0),
        ],
        "liability_management.exchange_offer": lambda: json.loads(
            liability_management.analyze_exchange_offer(
                liability_management.ExchangeOffer(
                    position_id="loan-42",
                    valuation_date=date(2026, 3, 31),
                    exchange_type="discount",
                    holdout_pv=Money(60, "USD"),
                    replacement_claims_pv=Money(75, "USD"),
                    tender_cash_pv=Money(2, "USD"),
                    equity_pv=Money(3, "USD"),
                    minimum_gain=Money(20, "USD"),
                    old_par=Money(50, "USD"),
                )
            ).to_json()
        ),
    }


def _credit_cases() -> dict[str, Callable[[], Any]]:
    beta = lambda: lgd.BetaRecovery(0.4, 0.2)  # noqa: E731
    workout = lambda: (  # noqa: E731
        lgd.WorkoutLgd
        .builder()
        .collateral(lgd.CollateralPiece(1, "real_estate", 800_000.0, 0.3))
        .collateral_pieces([lgd.CollateralPiece(2, "cash", 50_000.0, 0.0)])
        .workout_years(2.0)
        .discount_rate(0.05)
        .costs(lgd.WorkoutCosts(0.05, 0.03))
        .build()
    )
    matrix = lambda: migration.TransitionMatrix(_scale(), TRANSITIONS, 1.0)  # noqa: E731
    simulator = lambda: migration.MigrationSimulator(_generator(), 5.0)  # noqa: E731
    return {
        "lgd.beta_recovery": lambda: [
            beta().alpha,
            beta().beta_param,
            beta().variance,
            beta().mean_lgd,
            beta().quantile(0.05),
            lgd.BetaRecovery(0.4, 0.2).quantile(0.95),
        ],
        "lgd.beta_recovery_samples": lambda: [
            list(beta().sample_seeded(4, 42, 0)),
            list(lgd.BetaRecovery(0.4, 0.2).sample_seeded(4, 42, 0)),
        ],
        "lgd.seniority_calibration_ids": lgd.seniority_calibration_ids,
        "lgd.seniority_recovery_stats": lambda: [
            lgd.seniority_recovery_stats("senior_unsecured", "illustrative_recovery_a_v1").mean,
            lgd.seniority_recovery_stats("senior_unsecured", "illustrative_recovery_a_v1").std_dev,
            lgd.seniority_recovery_stats("senior_secured", "illustrative_recovery_b_v1").mean,
        ],
        "lgd.workout": lambda: [
            _json(workout().evaluate(1_000_000.0)),
            workout().evaluate(1_000_000.0).net_recovery,
            _json(lgd.WorkoutLgd.from_json(json.dumps(WORKOUT)).evaluate(1_000_000.0)),
            lgd.WorkoutCosts(0.05, 0.03).total_rate,
        ],
        "lgd.downturn": lambda: [
            lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).adjust(0.35),
            lgd.DownturnLgd.add_on_and_floor(0.08, 0.1).adjust(0.35),
            lgd.DownturnLgd.stressed(0.15, 0.3, 0.999).adjust(0.35),
            lgd.DownturnLgd.add_on_and_floor(0.08, 0.1).adjust(0.35),
            lgd.DownturnLgd.add_on_and_floor(0.08, 0.10).adjust(0.2),
            lgd.DownturnLgd.add_on_and_floor(0.05, 0.25).adjust(0.2),
        ],
        "lgd.ead": lambda: [
            lgd.EadCalculator(600.0, 400.0, 0.75).ead,
            lgd.EadCalculator(600.0, 400.0, 0.75).utilization,
            lgd.EadCalculator(600.0, 400.0, 0.75).total_commitment,
            lgd.EadCalculator(600.0, 400.0, 0.75).leq_from_observed_ead(800.0),
            lgd.EadCalculator(600.0, 400.0, 0.40).ead,
            lgd.EadCalculator.term_loan(500.0).ead,
            lgd.EadCalculator.term_loan(500.0).ead,
            lgd.EadCalculator(600.0, 400.0, 0.75).ead,
        ],
        "pd.cycle": lambda: [
            pd_models.pit_to_ttc(0.02, 0.15, -1.0),
            pd_models.ttc_to_pit(0.02, 0.15, -1.0),
            pd_models.central_tendency([0.01, 0.02, 0.015]),
        ],
        "pd.master_scale": lambda: [
            _json(_master_scale().map_pd(0.02, BASIS)),
            list(_master_scale().map_pds([0.5, 0.001, 0.05], BASIS).to_pandas()["grade"]),
            pd_models.MasterScale.from_json(SCALE_A).n_grades,
            pd_models.MasterScale.from_json(SCALE_B).n_grades,
        ],
        "scoring": lambda: [
            _json(scoring.altman_z_score(scoring.AltmanZScoreInput(**ALTMAN_Z))),
            _json(scoring.altman_z_prime(scoring.AltmanZPrimeInput(**ALTMAN_Z_PRIME))),
            _json(scoring.altman_z_double_prime(scoring.AltmanZDoublePrimeInput(**ALTMAN_Z_DOUBLE_PRIME))),
            _json(scoring.altman_em_score(scoring.AltmanZDoublePrimeInput(**ALTMAN_Z_DOUBLE_PRIME))),
            _json(scoring.ohlson_o_score(scoring.OhlsonOScoreInput(**OHLSON))),
            _json(scoring.zmijewski_score(scoring.ZmijewskiInput(**ZMIJEWSKI))),
            _json(scoring.credit_score({"model": "zmijewski_score", "input": ZMIJEWSKI})),
            _json(scoring.credit_score({"model": "altman_z_score", "input": ALTMAN_Z})),
        ],
        "entity_recovery": lambda: _json(entity_recovery.entity_recovery(RECOVERY_STRUCTURE)),
        "lme_recovery": lambda: _json(lme_recovery.lme_recovery(RECOVERY_STRUCTURE, LME_STEPS)),
        "migration.scale": lambda: [
            migration.RatingScale.standard().n_states,
            migration.RatingScale.notched().n_states,
            migration.RatingScale.standard_with_nr().labels(),
            migration.RatingScale.standard().index_of("BBB"),
            RatingFactorTable.from_json(FACTOR_TABLE).get_factor("B"),
            RatingFactorTable.from_json(FACTOR_TABLE).rating_from_warf(610.0),
            _scale().default_state(),
        ],
        "migration.transition_matrix": lambda: [
            matrix().probability("A", "D"),
            matrix().probability_by_index(1, 2),
            list(matrix().row("B")),
            matrix().compose(matrix()).to_rows(),
            list(matrix().default_probabilities()),
        ],
        "migration.generator": lambda: [
            _generator().exit_rate("A"),
            _generator().intensity("A", "B"),
            migration.project(_generator(), 2.0).to_rows(),
            migration.GeneratorMatrix.from_transition_matrix(matrix(), "diagonal_adjustment", 1e-2, 1e-2).to_rows(),
        ],
        "migration.simulate": lambda: [
            simulator().simulate(0, 50, 7, 0, 10000).default_frequency,
            len(simulator().simulate(0, 50, 7, 0, 10000)),
            [list(event) for event in simulator().simulate(0, 50, 7, 0, 10000).paths[0].transitions()],
            simulator().simulate(0, 50, 7, 0, 10000).paths[3].label_at(5.0),
            simulator().simulated_transition_matrix(200, 7, 0, 10000).to_rows(),
        ],
    }


def _correlation_cases() -> dict[str, Callable[[], Any]]:
    exposures = lambda: [correlation.CreditExposure(*row) for row in EXPOSURES]  # noqa: E731

    def config(recovery_factor_index: int | None = None) -> correlation.PortfolioLossConfig:
        return correlation.PortfolioLossConfig(2000, 42, 0.99, correlation.CopulaSpec.gaussian(), recovery_factor_index)

    loss = lambda result: [result.expected_loss, result.var, result.expected_shortfall]  # noqa: E731
    pair = lambda: correlation.CorrelatedBernoulli(0.1, 0.2, 0.3)  # noqa: E731
    return {
        "correlation.recovery": lambda: [
            correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.4).build().expected_recovery,
            *[
                correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.4).build().conditional_recovery(z)
                for z in [-2.0, 0.0, 2.0]
            ],
            *[
                correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.4).build().sample_recovery(z, e)
                for z, e in [(-2.0, 1.0), (0.0, 0.0), (2.0, -0.5)]
            ],
            correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.0).build().has_idiosyncratic_dispersion,
            correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 1.0).build().has_idiosyncratic_dispersion,
        ],
        "correlation.bernoulli": lambda: [
            list(pair().get_joint()),
            pair().get_p2_given_x1(),
            pair().get_p1_given_x2(),
            list(pair().sample(0.5)),
            pair().get_correlation(),
        ],
        "correlation.latent": lambda: [
            list(correlation.LatentFactorSpec.two_factor(0.2, 0.25, -0.3).build().correlation_matrix),
            list(correlation.LatentFactorSpec.two_factor(0.2, 0.25, -0.3).build().volatilities),
            list(
                correlation.LatentFactorSpec.two_factor(0.2, 0.25, -0.3).build().generate_correlated_factors([0.0, 0.5])
            ),
            correlation.LatentFactorSpec.single_factor(0.25).build().model_name,
            correlation.LatentTwoFactor(0.20, 0.25, -0.30).cholesky_l11,
            correlation.LatentTwoFactor(0.15, 0.30, -0.20).correlation,
            correlation.LatentTwoFactor(0.2, 0.25, -0.3).cholesky_l10,
            correlation.LatentSingleFactor(0.25).volatility,
            list(
                correlation.LatentMultiFactor(
                    ["A", "B"], 1e-10, [0.2, 0.3], [1.0, 0.5, 0.5, 1.0]
                ).generate_correlated_factors([
                    1.0,
                    -1.0,
                ])
            ),
            list(correlation.LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [0.2, 0.3]).correlation_matrix),
            list(
                correlation.LatentFactorSpec
                .two_factor(0.2, 0.25, -0.3)
                .build()
                .generate_correlated_factors([1.0, -1.0])
            ),
        ],
        "correlation.cholesky_psd": lambda: correlation.cholesky_psd([1.0, 0.5, 0.5, 1.0], 2, 0.0),
        "correlation.simulate_portfolio_loss": lambda: [
            loss(correlation.simulate_portfolio_loss(exposures(), config())),
            loss(
                correlation.simulate_portfolio_loss(
                    [
                        correlation.CreditExposure(name, amount, pd, None, beta)
                        for name, amount, pd, _, beta in EXPOSURES
                    ],
                    config(0),
                    correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.4),
                )
            ),
            correlation.MAX_PORTFOLIO_LOSS_PATHS,
        ],
        "correlation.spec_json": lambda: [
            _json(correlation.CopulaSpec.student_t(5.0)),
            _json(correlation.RecoverySpec.logistic_normal(0.4, 1.0416666666666667, 0.4)),
        ],
    }


def _factor_cases() -> dict[str, Callable[[], Any]]:
    matrix = lambda: factor_model.FactorCovarianceMatrix(["rates", "credit"], [0.04, 0.01, 0.01, 0.09])  # noqa: E731
    model = lambda: factor_credit.CreditFactorModel.from_json(CANONICAL_MODEL.read_text())  # noqa: E731
    parametric = {"kind": "parametric", "weights": [1.0, 2.0], "covariance": [[0.04, 0.01], [0.01, 0.09]]}
    decomposition = lambda: (  # noqa: E731
        factor_risk.position_risk_report({
            "horizon_years": 1.0,
            "units": "USD",
            "position_ids": ["A", "B"],
            "confidence": 0.95,
            "source": parametric,
        }).decomposition
    )
    return {
        "factor.forecast_years": lambda: [
            factor_credit.FactorCovarianceForecast(model()).covariance_at(0.25).data[0],
            factor_credit.FactorCovarianceForecast(model()).idiosyncratic_vol("ISSUER-A", 0.25),
        ],
        "factor.covariance_matrix": lambda: [
            matrix().variance("rates"),
            matrix().covariance("rates", "credit"),
            matrix().correlation("rates", "credit"),
            matrix().to_numpy().tolist(),
        ],
        "factor.credit_factor_model": lambda: [
            model().as_of,
            [d.isoformat() for d in model().calibration_window],
            model().policy,
            model().panel_frequency,
            model().bucket_weighting,
            model().n_levels,
            model().n_issuers,
            model().n_factors,
            model().level_names(),
            model().issuer_ids(),
            model().factor_ids(),
            model().covariance.n_factors,
            model().config.n_factors,
        ],
        "factor.stress_attribution": lambda: _json(factor_risk.build_stress_attribution(["A", "B"], PNLS, 0.8)),
        "factor.position_component_var": lambda: [
            factor_risk.position_component_var(decomposition(), "A"),
        ],
    }


def _liquidity_cases() -> dict[str, Callable[[], Any]]:
    almgren = lambda: liquidity.AlmgrenChrissModel(1e-7, 1e-6, 1.0)  # noqa: E731
    kyle = lambda: liquidity.KyleLambdaModel(1e-7)  # noqa: E731
    return {
        "liquidity.inputs_and_risk": lambda: [
            _json(_profile()),
            _json(_trade()),
            _profile().spread,
            _profile().relative_spread,
            _profile().half_spread,
            _json(liquidity.days_to_liquidate(-1.0, 0.0, 0.1)),
            _json(liquidity.days_to_liquidate(1.0, 100.0, 0.5)),
            liquidity.liquidity_tier(2.0, (2.0, 5.0, 20.0, 60.0)),
            _json(liquidity.lvar_bangia(-1000.0, -100_000.0, 0.02)),
            _json(liquidity.lvar_bangia(0.0, 100.0, 0.02)),
            _json(kyle().estimate_cost(liquidity.TradeParams(0.0, 1.0, 0.0, 1.0))),
            liquidity.roll_effective_spread([0.01, -0.01]),
            liquidity.kyle_volume_proxy([0.01, -0.02], [100.0, 200.0], 50.0),
            liquidity.amihud_illiquidity([0.01, -0.02], [100.0, 200.0]),
        ],
        "liquidity.almgren_chriss": lambda: [
            _json(almgren().estimate_cost(_trade())),
            _json(almgren().optimal_trajectory(_trade(), 5, 1e-6)),
            [_profile().mid, _profile().relative_spread_volatility],
        ],
        "liquidity.kyle": lambda: [
            kyle().lambda_,
            _json(kyle().estimate_cost(_trade())),
            _json(kyle().uniform_trajectory(_trade(), 4)),
        ],
    }


def _monte_carlo_cases() -> dict[str, Callable[[], Any]]:
    european = lambda: monte_carlo.EuropeanPricer(2000, 42, False, False)  # noqa: E731
    asian = lambda: monte_carlo.PathDependentPricer(2000, 42, False, False)  # noqa: E731
    lsmc = monte_carlo.LsmcPricer({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 20},
        "exercise_at_start": True,
        "training_paths": 2000,
        "num_paths": 2000,
        "seed": "42",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 2,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    })
    grid = {"type": "uniform", "expiry": 1.0, "num_steps": 252}
    settings = {
        "time_grid": {**grid, "num_steps": 12},
        "averaging": "arithmetic",
        "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
        "history": [],
    }
    fd = {
        "num_paths": 2000,
        "seed": "42",
        "use_parallel": False,
        "antithetic": True,
        "bump_fraction": 0.01,
        "currency": "USD",
    }
    return {
        "monte_carlo.european": lambda: [
            _money(european().price_gbm(_gbm("call"), grid, currency="USD").estimate),
            _money(european().price_gbm(_gbm("put"), {**grid, "num_steps": 16}, "EUR").estimate),
        ],
        "monte_carlo.gbm_capture": lambda: _numeric_amounts(
            json.loads(
                monte_carlo
                .EuropeanPricer(10, 42, False, False)
                .price_gbm(
                    _gbm("call"),
                    {**grid, "num_steps": 3},
                    "USD",
                    capture={"mode": "sample", "count": 3, "seed": "17", "payoffs": True},
                )
                .capture.to_json()
            )
        ),
        "monte_carlo.asian": lambda: [
            _money(asian().price_asian(_gbm("call"), settings, currency="USD").estimate),
            _money(asian().price_asian(_gbm("put"), settings, currency="USD").estimate),
        ],
        "monte_carlo.lrm_greeks": lambda: [
            _numeric_amounts(json.loads(asian().price_with_lrm_greeks(_gbm("call"), settings, "USD").to_json())),
            _numeric_amounts(json.loads(asian().price_with_lrm_greeks(_gbm("put"), settings, "EUR").to_json())),
        ],
        "monte_carlo.lsmc": lambda: [
            _money(lsmc.price_american(_gbm("put")).estimate),
            _money(lsmc.price_american(_gbm("call")).estimate),
            _money(lsmc.price_american_unbiased(_gbm("put"), 4000).estimate),
            _money(lsmc.price_american_unbiased(_gbm("call"), 4000).estimate),
            lsmc.training_paths,
            lsmc.basis_degree,
        ],
        "monte_carlo.finite_diff": lambda: [
            json.loads(monte_carlo.finite_diff_delta(_gbm("call") | fd).to_json()),
            json.loads(monte_carlo.finite_diff_gamma(_gbm("put") | fd).to_json()),
        ],
        **{
            f"monte_carlo.simulate_paths.{name}": (
                lambda spec=spec: json.loads(monte_carlo.simulate_paths(spec).to_json())
            )
            for name, spec in PATH_SPECS.items()
        },
        "heston_params.satisfies_feller": lambda: [
            models.HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7).satisfies_feller(),
            models.HestonParams(v0=0.04, kappa=0.5, theta=0.04, vol_of_vol=0.5, rho=-0.7).satisfies_feller(),
        ],
        "monte_carlo.relative_stderr": european()
        .price_gbm(_gbm("call"), grid, currency="USD")
        .estimate.relative_stderr,
    }


def _rates_cases() -> dict[str, Callable[[], Any]]:
    params = lambda: hull_white.HullWhiteParams.piecewise(0.05, [0.0, 2.5], [0.01, 0.012])  # noqa: E731
    curve = lambda role: DiscountCurve(  # noqa: E731
        "USD-OIS",
        date(2025, 1, 15),
        [(t, df) for t, df in INPUTS[role]],
        day_count="act_365f",
        interp="monotone_convex",
        extrapolation="extend",
    )
    model = lambda: dtsm.DieboldLi(0.7308).fit(_panel(), "indexed")  # noqa: E731
    pca = lambda: dtsm.YieldPca.fit(_panel(), "indexed")  # noqa: E731
    return {
        "hull_white.params": lambda: [
            params().get_sigma(3.0),
            params().state_variance(2.0),
            params().state_covariance(1.0, 2.0),
            params().bond_vol(0.0, 1.0, 5.0),
            hull_white.HullWhiteParams(0.05, 0.01).state_variance(2.0),
        ],
        "hull_white.functions": lambda: [
            hull_white.hw1f_convexity_adjustment(params(), 0.0, 1.0, 1.25, 0.25, 0.06),
            hull_white.HullWhiteParams(0.05, 0.01).bond_vol(0.0, 1.0, 5.0),
            hull_white.hw1f_zcb_option_price(0.95, 0.80, 0.84, 0.02, True),
            hull_white.hw1f_caplet_forward_rate_normal_vol(
                params(), (1.0, 1.0, 1.25, 1.25, 0.25), (1.01, 1.0, 0.96), 1e-14, 1e-12
            ),
            hull_white.hw1f_cap_floor_price(
                hull_white.HullWhiteParams(0.05, 0.01), CAP_PERIODS, 0.03, True, curve("discount"), curve("discount")
            ),
            hull_white.hw1f_cap_floor_price(
                hull_white.HullWhiteParams(0.05, 0.01), CAP_PERIODS, 0.03, False, curve("discount"), curve("projection")
            ),
        ],
        "dtsm.yield_panel": lambda: [
            _panel().num_dates,
            _panel().num_tenors,
            _panel().yield_changes(),
        ],
        "dtsm.diebold_li": lambda: [
            list(model().forecast(1).yields),
            model().loading_matrix(),
            model().phi,
            list(model().long_run_mean),
            model().factors.r_squared_avg,
            dtsm.DieboldLi(0.7308).extract_factors(_panel()).factors.r_squared_avg,
            list(model().forecast(2).yields),
        ],
        "dtsm.yield_pca": lambda: [
            list(pca().variance_explained),
            list(pca().eigenvalues),
            pca().components_for_threshold(0.9),
            list(pca().scenario([1.0])),
            list(pca().apply_scenario(TENORS, [0.03, 0.032, 0.036, 0.04], [1.0, -0.5])),
            list(dtsm.YieldPca.fit_yield_changes(_changes(), TENORS, "indexed").truncated(2).eigenvalues),
            list(dtsm.YieldPca.fit_yield_changes(_changes(), TENORS, "indexed").scenario([1.0, 0.0])),
            list(dtsm.YieldPca.fit_yield_changes(_changes(), TENORS, "indexed").cumulative_variance),
        ],
    }


def _volatility_cases() -> dict[str, Callable[[], Any]]:
    svi = lambda: volatility.SviParams(*SVI)  # noqa: E731

    def tenor_slice() -> Any:
        return volatility.materialize_cube_tenor_slice(
            _cube(), 5.0, [0.02, 0.03, 0.04], "black_lognormal", "vol", "SABR-TENOR"
        )

    def expiry_slice() -> Any:
        return volatility.materialize_cube_expiry_slice(
            _cube(), 1.0, [0.02, 0.03, 0.04], "black_lognormal", "vol", "SABR-EXPIRY"
        )

    grid_slice = lambda: VolCubeExpirySlice(  # noqa: E731
        "GRID", 1.0, [2.0, 5.0], [0.02, 0.03, 0.04], [0.3, 0.25, 0.27, 0.28, 0.24, 0.26], quote_type="black_lognormal"
    )

    def fx() -> FxDeltaVolSurface:
        return FxDeltaVolSurface(
            "EURUSD",
            "EUR/USD",
            [0.5, 1.0],
            [0.10, 0.11],
            [0.01, 0.012],
            [0.002, 0.003],
        )

    greeks = lambda: models.bs_greeks(_gbm("call"))  # noqa: E731
    smile = lambda: volatility.SabrSmile(volatility.SabrParameters(0.2, 1.0, 0.3, -0.2), 100.0, 1.5, "lognormal")  # noqa: E731
    implied = lambda: VolSurface(  # noqa: E731
        "SKEW",
        LV_EXPIRIES,
        STRIKES,
        [LV_SMILE] * 4,
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
    )
    local_vol = lambda: volatility.LocalVolSurface.from_implied_vol(implied(), LV_FORWARDS, "flat", None, None)  # noqa: E731
    return {
        "volatility.local_vol": lambda: [
            json.loads(local_vol().to_json()),
            local_vol().value(0.75, 95.0, "flat"),
            local_vol().value(5.0, 60.0, "flat"),
            json.loads(
                volatility.LocalVolSurface.from_implied_vol(implied(), LV_FORWARDS, "flat", None, 10.0).to_json()
            ),
        ],
        "volatility.svi": lambda: [
            svi().total_variance(0.1),
            svi().durrleman_g(0.1),
            svi().implied_vol(0.1, 1.0),
        ],
        "volatility.arbitrage": lambda: _json(
            volatility.check_surface(
                VolSurface(
                    "ARBITRAGE",
                    EXPIRIES,
                    STRIKES,
                    VOLS,
                    secondary_axis="strike",
                    quote_type="black_lognormal",
                    interpolation_mode="vol",
                ),
                {
                    "forward_prices": [100.0, 100.0],
                    "total_variance_abs_tol": 1e-10,
                    "check_butterfly": True,
                    "check_local_vol_density": True,
                },
            )
        ),
        "volatility.cube_slices": lambda: [
            _surface_vols(tenor_slice()),
            _surface_vols(
                volatility.materialize_cube_tenor_slice(_cube(), 5.0, [0.02, 0.03, 0.04], "normal", "vol", "SABR-TENOR")
            ),
            _surface_vols(
                volatility.materialize_cube_expiry_slice(
                    _cube(), 1.0, [0.02, 0.03, 0.04], "black_lognormal", "vol", "SABR-EXPIRY"
                )
            ),
            _surface_vols(
                volatility.materialize_cube_expiry_slice(
                    _cube(), 1.0, [0.02, 0.03, 0.04], "normal", "vol", "SABR-EXPIRY"
                )
            ),
            volatility.get_surface_vol(tenor_slice(), 1.5, 0.025),
            volatility.get_surface_vol_clamped(tenor_slice(), 9.0, 0.5),
        ],
        "volatility.cube_expiry_slice": lambda: [
            json.loads(expiry_slice().to_json()),
            volatility.get_cube_expiry_slice_vol(expiry_slice(), 5.0, 0.025),
            volatility.get_cube_expiry_slice_vol_clamped(expiry_slice(), 9.0, 0.5),
            volatility.get_cube_expiry_slice_vol(grid_slice(), 3.0, 0.025),
            volatility.get_cube_expiry_slice_vol_clamped(grid_slice(), 0.5, 0.01),
            volatility.get_cube_expiry_slice_vol_clamped(grid_slice(), 9.0, 0.035),
        ],
        "volatility.fx_delta_surface": lambda: _surface_vols(
            volatility.materialize_fx_delta_surface(fx(), INPUTS["fx_forwards"], "vol", "FX-STRIKES", 1e-3)
        ),
        "volatility.sabr_smile": lambda: [smile().forward, smile().time_to_expiry],
        "models.bs_greeks_is_valid": lambda: greeks().is_valid(),
    }


def _analytic_cases() -> dict[str, Callable[[], Any]]:
    """Closed-form, COS and SVI kernels (audit finding F128)."""
    return {
        "closed_form.forward_greeks": lambda: [
            _json(models.black76_greeks(0.03, 0.035, 0.25, 2.0, True)),
            _json(models.black76_greeks(0.03, 0.035, 0.25, 2.0, False)),
            _json(models.bachelier_greeks(0.03, 0.035, 0.0075, 2.0, True)),
            _json(models.bachelier_greeks(-0.002, 0.001, 0.0075, 2.0, False)),
            models.black_shifted_greeks(-0.002, 0.001, 0.3, 2.0, 0.03, True).vega,
        ],
        "closed_form.barrier_option_price": lambda: [
            models.barrier_option_price(
                {
                    "spot": 100.0,
                    "strike": 100.0,
                    "rate": 0.05,
                    "dividend_yield": 0.01,
                    "volatility": 0.2,
                    "time_to_expiry": 1.0,
                    "option_type": "call",
                },
                barrier,
                direction,
                knock,
            )
            for barrier, direction in ((120.0, "up"), (85.0, "down"))
            for knock in ("in", "out")
        ],
        "closed_form.asian": lambda: [
            models.asian_option_price(_asian("call", "arithmetic", "monthly")),
            models.asian_option_price(_asian("put", "geometric", "monthly")),
            models.asian_option_price(_asian("call", "arithmetic", "terminal")),
        ],
        "closed_form.quanto": lambda: [
            models.quanto_option_price(
                {
                    "spot": 100.0,
                    "strike": 105.0,
                    "payment_df": 0.9417645335842487,
                    "foreign_log_carry": -0.015,
                    "fx_volatility": 0.1,
                    "correlation": -0.3,
                    "volatility": 0.25,
                    "time": 1.5,
                    "option_type": "call",
                },
            ),
            models.quanto_option_price(
                {
                    "spot": 100.0,
                    "strike": 105.0,
                    "payment_df": 0.9417645335842487,
                    "foreign_log_carry": -0.015,
                    "fx_volatility": 0.1,
                    "correlation": -0.3,
                    "volatility": 0.25,
                    "time": 1.5,
                    "option_type": "put",
                },
            ),
        ],
        "fourier.heston": lambda: [
            models.heston_price(
                {
                    "spot": 100.0,
                    "strike": 100.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "call",
                },
                {"v0": 0.04, "kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7},
            ),
            models.heston_price(
                {
                    "spot": 100.0,
                    "strike": 110.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "put",
                },
                {"v0": 0.04, "kappa": 2.0, "theta": 0.04, "vol_of_vol": 0.3, "rho": -0.7},
            ),
        ],
        "fourier.cos": lambda: [
            models.vg_cos_price(
                {
                    "spot": 100.0,
                    "strike": 100.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "call",
                },
                0.2,
                -0.14,
                0.2,
                {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
            ),
            models.vg_cos_price(
                {
                    "spot": 100.0,
                    "strike": 95.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "put",
                },
                0.2,
                -0.14,
                0.2,
                {"initial_terms": 512, "initial_l": 10.0, "price_abs_tol": 1e-8},
            ),
            models.merton_jump_cos_price(
                {
                    "spot": 100.0,
                    "strike": 100.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "call",
                },
                0.2,
                -0.1,
                0.15,
                0.5,
                {"initial_terms": 128, "initial_l": 10.0, "price_abs_tol": 1e-8},
            ),
            models.merton_jump_cos_price(
                {
                    "spot": 100.0,
                    "strike": 95.0,
                    "rate": 0.05,
                    "dividend_yield": 0.0,
                    "time_to_expiry": 1.0,
                    "option_type": "put",
                },
                0.2,
                -0.1,
                0.15,
                0.5,
                {"initial_terms": 512, "initial_l": 10.0, "price_abs_tol": 1e-8},
            ),
        ],
        "volatility.convert_atm": lambda: [
            volatility.convert_atm_volatility(0.2, "lognormal", "normal", 0.03, 2.0, 1e-12, 1e-9),
            volatility.convert_atm_volatility(0.006, "normal", "lognormal", 0.03, 2.0, 1e-12, 1e-9),
            volatility.convert_atm_volatility(
                0.2, {"shifted_lognormal": {"shift": 0.02}}, "normal", 0.03, 2.0, 1e-12, 1e-9
            ),
        ],
        "volatility.calibrate_svi": lambda: volatility.calibrate_svi(
            STRIKES,
            INPUTS["svi_quotes"],
            100.0,
            1.0,
            0.001,
            {
                "seed": {"a": 0.04, "b": 0.1, "rho": 0.0, "m": 0.0, "sigma": 0.1},
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 300,
                "density_points": [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
                "density_tolerance": 1e-10,
            },
        )["parameters"],
    }


def cases() -> dict[str, Callable[[], Any]]:
    out: dict[str, Callable[[], Any]] = {}
    for group in (
        _merton_cases,
        _credit_cases,
        _correlation_cases,
        _factor_cases,
        _liquidity_cases,
        _monte_carlo_cases,
        _rates_cases,
        _volatility_cases,
        _analytic_cases,
    ):
        out.update(group())
    return out


CASES = cases()


def _plain(value: Any) -> Any:
    """Reduce a result to JSON-compatible data (tuples become lists)."""
    return json.loads(json.dumps(value))


def _assert_close(actual: Any, expected: Any, where: str) -> None:
    if isinstance(expected, bool) or expected is None:
        assert actual is expected, where
    elif isinstance(expected, str):
        assert actual == expected, where
    elif isinstance(expected, (int, float)):
        assert isinstance(actual, (int, float)), where
        assert not isinstance(actual, bool), where
        assert math.isclose(actual, expected, rel_tol=REL_TOL, abs_tol=ABS_TOL), f"{where}: {actual} vs {expected}"
    elif isinstance(expected, list):
        assert isinstance(actual, list), where
        assert len(actual) == len(expected), where
        for index, (a, e) in enumerate(zip(actual, expected, strict=True)):
            _assert_close(a, e, f"{where}[{index}]")
    else:
        assert isinstance(actual, dict), where
        assert sorted(actual) == sorted(expected), where
        for key in expected:
            _assert_close(actual[key], expected[key], f"{where}.{key}")


def test_fixture_file_lists_exactly_these_cases() -> None:
    assert sorted(json.loads(PARITY.read_text())) == sorted(CASES)


@pytest.mark.parametrize("name", sorted(CASES))
def test_python_matches_the_cross_host_fixture(name: str) -> None:
    expected = json.loads(PARITY.read_text())[name]
    _assert_close(_plain(CASES[name]()), expected, name)


def test_bs_batch_pairs_strided_axes_and_broadcasts_scalar() -> None:
    import numpy as np

    from finstack_quant.models import bs_greeks, bs_greeks_many, bs_price, bs_price_many

    market = {
        "spot": 100.0,
        "strike": 95.0,
        "rate": 0.025,
        "volatility": 0.21,
        "time_to_expiry": 1.3,
        "dividend_yield": 0.015,
        "option_type": "put",
    }
    spots = np.asarray([71.0, 99.0, 118.0, 37.0, 135.0])[::2]
    strikes = [80.0, 98.0, 121.0]
    expected = [bs_price({**market, "spot": s, "strike": k}) for s, k in zip(spots, strikes, strict=True)]
    np.testing.assert_array_equal(bs_price_many(market, spots, strikes), expected)
    np.testing.assert_array_equal(
        bs_price_many(market, spots, 115.0),
        [bs_price({**market, "spot": s, "strike": 115.0}) for s in spots],
    )
    rows = bs_greeks_many(market, spots, strikes)
    assert [row.to_json() for row in rows] == [
        bs_greeks({**market, "spot": s, "strike": k}).to_json() for s, k in zip(spots, strikes, strict=True)
    ]
    with pytest.raises(ValueError, match="equal lengths"):
        bs_price_many(market, spots, strikes[:2])
    with pytest.raises(ValueError, match="equal lengths"):
        bs_greeks_many(market, spots, strikes[:2])
    for zero in ("time_to_expiry", "volatility"):
        boundary = {**market, zero: 0.0}
        assert bs_greeks_many(boundary, strikes=strikes) == [None] * len(strikes)
        np.testing.assert_array_equal(
            bs_price_many(boundary, strikes=strikes),
            [bs_price({**boundary, "strike": k}) for k in strikes],
        )
    np.testing.assert_array_equal(
        bs_price_many(market, np.array(71.0), 115.0),
        [bs_price({**market, "spot": 71.0, "strike": 115.0})],
    )
    for invalid_spots in (True, [True, 100.0], np.array(True), np.array([True]), ["100"]):
        with pytest.raises(TypeError, match="spots"):
            bs_price_many(market, invalid_spots)  # type: ignore[arg-type]


def test_boolean_control_cannot_force_a_toggle_election() -> None:
    import numpy as np

    rule = ToggleExerciseModel.stochastic("leverage", -1000.0, 0.0)
    assert rule.should_pik(_state(), 0.0)
    for flag in (False, np.bool_(False)):
        with pytest.raises(TypeError, match="bool"):
            rule.should_pik(_state(), flag)


def test_boolean_control_cannot_be_an_arrival_price() -> None:
    import numpy as np

    for flag in (True, np.bool_(True)):
        with pytest.raises(TypeError, match="bool"):
            liquidity.TradeParams(10.0, 1.0, 0.02, flag)
        with pytest.raises(TypeError, match="bool"):
            liquidity.kyle_volume_proxy([0.01], [100.0], flag)


def test_boolean_control_cannot_set_a_budget_threshold() -> None:
    import numpy as np

    decomposition = factor_risk.position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["A"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [1.0], "covariance": [[0.04]]},
    }).decomposition
    for flag in (True, np.bool_(True)):
        with pytest.raises(TypeError, match="bool"):
            factor_risk.PositionRiskBudget({"A": 1.0}, utilization_threshold=flag)
        with pytest.raises(TypeError, match="bool"):
            factor_risk.evaluate_risk_budget(["A"], [1.0], [1.0], 1.0, flag)
        with pytest.raises(TypeError, match="bool"):
            factor_risk.evaluate_risk_budget(["A"], [-1.0], [1.0], -1.0, flag)
        with pytest.raises(TypeError, match="bool"):
            factor_risk.evaluate_risk_budget_from_decomposition(decomposition, {"A": 1.0}, flag)
    # A numeric 1.0 threshold accepts exact equality at full consumption.
    control = factor_risk.evaluate_risk_budget(["A"], [-1.0], [1.0], -1.0, 1.0)
    assert control.positions[0].utilization == 1.0
    assert control.has_breach is False


def test_direct_svi_requires_a_nonnegative_quote_error_budget() -> None:
    with pytest.raises(ValueError, match="maximum annual volatility error"):
        volatility.calibrate_svi(
            STRIKES,
            LV_SMILE,
            100.0,
            1.0,
            -0.01,
            {
                "seed": {"a": 0.04, "b": 0.1, "rho": 0.0, "m": 0.0, "sigma": 0.1},
                "residual_tolerance": 1e-12,
                "step_tolerance": 1e-12,
                "max_iterations": 300,
                "density_points": [-2.0, -1.0, -0.5, -0.3, -0.1, 0.0, 0.1, 0.3, 0.5, 1.0, 2.0],
                "density_tolerance": 1e-10,
            },
        )


@pytest.mark.parametrize("bad", [math.nan, math.inf, -math.inf])
def test_credit_authoring_rejects_nonfinite_fields_before_json(bad: float) -> None:
    import pickle

    with pytest.raises(ValueError, match="finite"):
        correlation.CreditExposure("firm", 100.0, 0.05, 0.4, [0.1, bad])
    with pytest.raises(ValueError, match="finite"):
        correlation.CreditExposure("firm", bad, 0.05, 0.4, [0.1])
    with pytest.raises(ValueError, match="finite"):
        correlation.PortfolioLossConfig(100, 42, bad, correlation.CopulaSpec.gaussian())
    with pytest.raises(ValueError, match="finite"):
        pd_models.MasterScaleGrade("BBB", 0.01, bad)
    for make, fields in [
        (scoring.AltmanZScoreInput, ALTMAN_Z),
        (scoring.AltmanZPrimeInput, ALTMAN_Z_PRIME),
        (scoring.AltmanZDoublePrimeInput, ALTMAN_Z_DOUBLE_PRIME),
        (scoring.OhlsonOScoreInput, OHLSON),
        (scoring.ZmijewskiInput, ZMIJEWSKI),
    ]:
        with pytest.raises(ValueError, match="finite"):
            make(**{**fields, next(iter(fields)): bad})
    for value in (
        correlation.CreditExposure("firm", 100.0, 0.05, 0.4, [0.1]),
        correlation.PortfolioLossConfig(100, 42, 0.99, correlation.CopulaSpec.gaussian()),
        pd_models.MasterScaleGrade("BBB", 0.01, 0.005),
        scoring.ZmijewskiInput(**ZMIJEWSKI),
    ):
        assert pickle.loads(pickle.dumps(value)).to_json() == value.to_json()  # noqa: S301 - local round trip
        assert type(value).from_json(value.to_json()).to_json() == value.to_json()
