"""Regression tests for factor-model risk binding edge-cases.

Covers:
- decompose_factors returns a clean zero-risk decomposition for zero factors.
"""

from __future__ import annotations

from datetime import date
import json
import pickle

import numpy as np
import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.models.factor import FactorModelConfig, SensitivityMatrix
from finstack_quant.models.factor.risk import decompose_factors
from finstack_quant.portfolio import (
    FactorModel,
    Portfolio,
    compute_factor_sensitivities,
    compute_pnl_profiles,
)

# Shared helpers


def _market_and_portfolio() -> tuple[MarketContext, Portfolio]:
    """Minimal single-position portfolio against a flat USD-OIS curve."""
    mc = MarketContext()
    mc.insert(
        DiscountCurve(
            "USD-OIS",
            date(2025, 1, 15),
            [(0.0, 1.0), (0.5, 0.975), (1.0, 0.95), (5.0, 0.75), (10.0, 0.55)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    bond = {
        "type": "bond",
        "spec": {
            "id": "BOND-5Y",
            "notional": {"amount": "1000000", "currency": "USD"},
            "issue_date": "2025-01-15",
            "maturity": "2030-01-15",
            "discount_curve_id": "USD-OIS",
            "cashflow_spec": {
                "fixed": {
                    "coupon_type": "cash",
                    "rate": "0.05",
                    "schedule": {
                        "frequency": {"count": 6, "unit": "months"},
                        "day_count": "30_360",
                        "business_day_convention": "following",
                        "calendar_id": "weekends_only",
                        "stub": "none",
                        "grid": "natural",
                        "payment_lag_days": 0,
                        "adjust_accrual_dates": False,
                    },
                }
            },
            "quote_compounding": {"periodic": 2},
            "attributes": {},
        },
    }
    portfolio = Portfolio.from_json(
        json.dumps({
            "id": "BOOK",
            "as_of": "2025-01-15",
            "base_currency": "USD",
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [
                {
                    "position_id": "bond_5y",
                    "entity_id": "FUND",
                    "instrument_id": "BOND-5Y",
                    "instrument_spec": bond,
                    "quantity": 1.0,
                    "unit": "units",
                }
            ],
        })
    )
    return mc, portfolio


_CREDIT_HIERARCHY_FACTOR = {
    "id": "credit::generic",
    "factor_type": "credit",
    "market_mapping": {"curve_parallel": {"curve_ids": [], "units": "rate_bp"}},
}


# C20 — zero-factor matrix must not abort


def test_decompose_factors_zero_factors_returns_zero_risk() -> None:
    """Regression: decompose_factors must handle zero factors cleanly.

    when the sensitivity matrix has n_factors == 0.

    Before the fix, chunks_exact(0) panicked across the PyO3 boundary. The
    canonical Rust/WASM behavior is now an empty zero-risk decomposition.
    """
    market, portfolio = _market_and_portfolio()

    # Build a zero-factor sensitivity matrix via the public API.
    zero_factor_matrix = compute_factor_sensitivities(
        portfolio,
        [],  # empty factor list → n_factors == 0
        market,
        "2025-01-15",
    )
    assert zero_factor_matrix.n_factors == 0, "Precondition: matrix must have n_factors == 0 for this regression test"

    # Dummy covariance for a zero-factor model.
    covariance = {"factor_ids": [], "n": 0, "data": []}

    decomposition = decompose_factors(
        zero_factor_matrix,
        covariance,
        "variance",
        {"reporting_currency": "USD", "horizon_years": 1.0, "sensitivity_units": [], "covariance_units": []},
    )

    assert decomposition.total_risk == 0.0
    assert decomposition.residual_risk == 0.0
    assert decomposition.factor_contributions == []
    assert decomposition.position_factor_contributions == []


def test_sensitivity_reporting_currency_is_the_portfolio_base_currency() -> None:
    market = MarketContext()
    book = Portfolio.builder("book", "EUR", "2025-01-15").build()
    matrix = compute_factor_sensitivities(book, [], market, "2025-01-15")
    assert matrix.base_currency == "EUR"
    assert json.loads(matrix.to_json())["base_currency"] == "EUR"
    assert SensitivityMatrix.from_json(matrix.to_json()).base_currency == "EUR"
    assert pickle.loads(pickle.dumps(matrix)).base_currency == "EUR"  # noqa: S301 - trusted local roundtrip
    assert compute_pnl_profiles(book, [], market, "2025-01-15") == []


def test_free_sensitivities_match_factor_model_and_reject_credit_hierarchy_factors() -> None:
    market, portfolio = _market_and_portfolio()
    rates = {
        "id": "usd_rates",
        "factor_type": "rates",
        "market_mapping": {"curve_parallel": {"curve_ids": ["USD-OIS"], "units": "rate_bp"}},
    }
    model = FactorModel.from_config(
        FactorModelConfig.from_json(
            json.dumps({
                "factors": [rates],
                "covariance": {"factor_ids": ["usd_rates"], "n": 1, "data": [0.0001]},
                "matching": {
                    "mapping_table": [{"dependency_filter": {}, "attribute_filter": {}, "factor_id": "usd_rates"}]
                },
                "risk_measure": "variance",
                "horizon_years": 1.0,
                "bump_config": {"rates_bp": 1.0},
            })
        )
    )
    free = compute_factor_sensitivities(portfolio, [rates], market, "2025-01-15", bump_config={"rates_bp": 1.0})
    from_model = model.compute_sensitivities(portfolio, market, "2025-01-15")
    assert free.to_json() == from_model.to_json()
    assert free.delta(0, 0) != 0.0
    profiles = compute_pnl_profiles(portfolio, [rates], market, "2025-01-15", n_points=3, bump_config={"rates_bp": 1.0})
    assert profiles[0].shifts == [-1.0, 0.0, 1.0]
    wide = compute_pnl_profiles(portfolio, [rates], market, "2025-01-15", n_points=3, bump_config={"rates_bp": 25.0})
    # The profile reports its bump, and its table reads the market move in bp.
    assert wide[0].coordinate == "rates_bp"
    assert (wide[0].bump_size, wide[0].bump_units) == (25.0, "rate_bp")
    assert wide[0].to_pandas().index.tolist() == [-25.0, 0.0, 25.0]
    for call in (compute_factor_sensitivities, compute_pnl_profiles):
        with pytest.raises(ValueError, match="credit::generic"):
            call(portfolio, [_CREDIT_HIERARCHY_FACTOR], market, "2025-01-15")
        assignment = {**_CREDIT_HIERARCHY_FACTOR, "market_mapping": "assignment_credit"}
        with pytest.raises(ValueError, match="credit::generic"):
            call(portfolio, [assignment], market, "2025-01-15", bump_config={"credit_bp": 1.0})


def test_canonical_nested_sensitivity_json_roundtrips_and_reconciles_risk() -> None:
    payload = {
        "base_currency": "EUR",
        "position_ids": ["A", "B"],
        "factor_ids": ["F"],
        "data": [[2.0], [3.0]],
    }
    matrix = SensitivityMatrix.from_json(json.dumps(payload))
    assert json.loads(matrix.to_json()) == payload
    assert (matrix.n_positions, matrix.n_factors) == (2, 1)
    assert matrix.delta(1, 0) == 3.0
    assert matrix.delta(position_idx="B", factor_idx="F") == 3.0
    assert matrix.delta("A", 0) == 2.0
    assert matrix.delta(1, "F") == 3.0
    with pytest.raises(KeyError, match="unknown"):
        matrix.delta("unknown", "F")
    with pytest.raises(KeyError, match="unknown"):
        matrix.delta("B", "unknown")
    with pytest.raises(ValueError, match="out of bounds"):
        matrix.delta(2, "F")
    assert matrix.position_deltas(0) == [2.0]
    assert matrix.factor_deltas(0) == [2.0, 3.0]
    assert matrix.position_deltas(np.int64(1)) == [3.0]
    assert matrix.factor_deltas(np.int64(0)) == [2.0, 3.0]
    for invalid in (True, False, np.bool_(True), np.bool_(False)):
        with pytest.raises(TypeError, match="bool"):
            matrix.delta(invalid, "F")
        with pytest.raises(TypeError, match="bool"):
            matrix.delta("A", invalid)
        with pytest.raises(TypeError, match="bool"):
            matrix.position_deltas(invalid)
        with pytest.raises(TypeError, match="bool"):
            matrix.factor_deltas(invalid)
    assert json.loads(pickle.loads(pickle.dumps(matrix)).to_json()) == payload  # noqa: S301
    decomposition = decompose_factors(
        matrix,
        {"factor_ids": ["F"], "n": 1, "data": [0.04]},
        "variance",
        {
            "reporting_currency": "EUR",
            "horizon_years": 1.0,
            "sensitivity_units": ["rates_bp"],
            "covariance_units": ["rates_bp"],
        },
    )
    assert decomposition.total_risk == pytest.approx(1.0)
    contributions = decomposition.position_factor_contributions
    assert [row.risk_contribution for row in contributions] == pytest.approx([0.4, 0.6], abs=1e-14)
    assert decomposition.to_position_factor_table().to_pandas()["position_id"].tolist() == ["A", "B"]
    assert decomposition.to_factor_table().to_pandas()["factor_id"].tolist() == ["F"]


@pytest.mark.parametrize("data", [[], [[], []], [[]], [[2.0, 3.0]], [2.0], [[None]]])
def test_malformed_sensitivity_storage_is_rejected_before_access_or_risk(data: object) -> None:
    payload = {"base_currency": "USD", "position_ids": ["P"], "factor_ids": ["F"], "data": data}
    with pytest.raises(ValueError, match=r"sensitivity data|invalid type"):
        SensitivityMatrix.from_json(json.dumps(payload))


@pytest.mark.parametrize("extra", [{"n_factors": 1}, {"unexpected": True}])
def test_sensitivity_json_rejects_obsolete_and_unknown_fields(extra: dict[str, object]) -> None:
    payload = {
        "base_currency": "USD",
        "position_ids": ["P"],
        "factor_ids": ["F"],
        "data": [[2.0]],
        **extra,
    }
    with pytest.raises(ValueError, match="unknown field"):
        SensitivityMatrix.from_json(json.dumps(payload))


def test_sensitivity_json_requires_currency_and_preserves_zero_factor_rows() -> None:
    payload = {"position_ids": ["P"], "factor_ids": [], "data": [[]]}
    with pytest.raises(ValueError, match="base_currency"):
        SensitivityMatrix.from_json(json.dumps(payload))
    payload["base_currency"] = "USD"
    matrix = SensitivityMatrix.from_json(json.dumps(payload))
    assert matrix.position_deltas(0) == []
    assert json.loads(matrix.to_json()) == payload


def test_typed_position_risk_matches_wire_with_budget() -> None:
    from finstack_quant.models.factor.risk import (
        PositionRiskBudget,
        PositionRiskRequest,
        PositionRiskSource,
        position_risk_report,
    )

    covariance = [[0.04, 0.01], [0.01, 0.09]]
    weights = [100.0, 200.0]
    source = PositionRiskSource.parametric(weights, covariance, compute_incremental=True)
    budget = PositionRiskBudget({"A": 0.4, "B": 0.6}, utilization_threshold=1.2)
    typed = PositionRiskRequest(["A", "B"], source, horizon_years=1.0, units="USD", confidence=0.975, budget=budget)
    wire = {
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["A", "B"],
        "source": {
            "kind": "parametric",
            "weights": weights,
            "covariance": covariance,
            "compute_incremental": True,
        },
        "confidence": 0.975,
        "budget": {"targets": {"A": 0.4, "B": 0.6}, "utilization_threshold": 1.2},
    }
    # Gaussian 97.5% left tail from NormalDist and variance 4400.
    direct = position_risk_report(typed)
    decoded = position_risk_report(wire)
    assert direct.to_json() == decoded.to_json()
    assert direct.horizon_years == 1.0
    assert direct.units == "USD"
    assert direct.budget.positions[0].target_var_share == 0.4
    for report in (direct, decoded):
        assert report.decomposition.portfolio_var == pytest.approx(-130.00930278658578, abs=1e-10)
        assert report.decomposition.portfolio_es == pytest.approx(-155.07229391154596, abs=1e-10)

    invalid = PositionRiskRequest(["A", "B"], source, horizon_years=1.0, units="USD", confidence=0.5)
    with pytest.raises(ValueError, match="confidence"):
        position_risk_report(invalid)


def test_position_risk_preserves_representable_volatility_below_variance_range() -> None:
    from finstack_quant.models.factor.risk import position_risk_report

    report = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["A"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [1e-200], "covariance": [[1.0]]},
        "budget": {"targets": {"A": 1.0}, "utilization_threshold": 1.2},
    })
    assert report.decomposition.portfolio_var == pytest.approx(-1.6448536269514722e-200, rel=1e-12, abs=0.0)
    assert report.decomposition.portfolio_es == pytest.approx(-2.062712807507426e-200, rel=1e-12, abs=0.0)
    assert report.decomposition.var_contributions[0].relative_var == pytest.approx(1.0)
    assert report.budget.positions[0].utilization == pytest.approx(1.0)


def test_parametric_risk_cancellation_zero_hedged_and_signed_allocations() -> None:
    import itertools

    from finstack_quant.models.factor.risk import position_risk_report

    all_ones = [[1.0, 1.0, 1.0]] * 3
    for w in itertools.permutations([1.0e16, 1.0, -1.0e16]):
        report = position_risk_report({
            "horizon_years": 1.0,
            "units": "USD",
            "position_ids": ["P1", "P2", "P3"],
            "confidence": 0.95,
            "source": {"kind": "parametric", "weights": list(w), "covariance": all_ones},
        })
        assert report.decomposition.portfolio_var == pytest.approx(-1.6448536269514724, rel=1e-12)
        assert report.decomposition.portfolio_es == pytest.approx(-2.062712807507425, rel=1e-12)

    hedged = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["LONG", "SHORT"],
        "confidence": 0.95,
        "source": {
            "kind": "parametric",
            "weights": [1.0, -1.0],
            "covariance": [[1.0, 1.0], [1.0, 1.0]],
            "compute_incremental": True,
        },
    })
    assert hedged.decomposition.portfolio_var == 0.0
    assert hedged.decomposition.portfolio_es == 0.0
    assert hedged.decomposition.var_contributions[0].relative_var is None
    assert hedged.decomposition.var_contributions[0].marginal_var is None
    assert hedged.decomposition.var_contributions[0].incremental_var == pytest.approx(1.6448536269514724, rel=1e-12)
