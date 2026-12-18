"""Cross-host factor-risk and liquidity cases shared with the WASM facade.

The same inputs and assertions live in
``finstack-quant-wasm/tests/facade/portfolio.test.mjs`` (factor risk),
``finstack-quant-wasm/tests/facade/models_liquidity.test.mjs`` (liquidity tiers)
and ``finstack-quant-wasm/tests/facade/models_audit.test.mjs`` (portfolio loss):
both hosts return the canonical Rust result types for explicit risk controls.
"""

from __future__ import annotations

import datetime
import json
import math

import pandas as pd
import pytest

from finstack_quant.analytics import Performance
from finstack_quant.models.correlation import PortfolioLossResult
from finstack_quant.models.factor.risk import (
    build_stress_attribution,
    evaluate_risk_budget,
    position_risk_report,
)

VAR_IDS = ["A", "B"]
VAR_WEIGHTS = [0.6, 0.4]
VAR_COVARIANCE = [[0.04, 0.01], [0.01, 0.09]]
PARAMETRIC_VAR_95 = -0.30150665010511113
DECOMPOSITION_KEYS = [
    "confidence",
    "es_contributions",
    "euler_residual",
    "method",
    "n_positions",
    "portfolio_es",
    "portfolio_var",
    "raw_portfolio_es",
    "raw_portfolio_var",
    "tail_mass",
    "var_contributions",
]


def _scenario_pnls(n_scenarios: int = 20) -> list[list[float]]:
    return [
        [float(i - n_scenarios // 2) for i in range(n_scenarios)],
        [(i - n_scenarios // 2) / 2.0 for i in range(n_scenarios)],
    ]


def test_parametric_var_decomposition_wire_shape_matches_wasm() -> None:
    result = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": VAR_WEIGHTS, "covariance": VAR_COVARIANCE},
    }).decomposition
    doc = json.loads(result.to_json())
    assert sorted(doc) == DECOMPOSITION_KEYS
    assert sorted(doc["var_contributions"][0]) == [
        "component_var",
        "incremental_var",
        "marginal_var",
        "position_id",
        "relative_var",
    ]
    assert sorted(doc["es_contributions"][0]) == ["component_es", "marginal_es", "position_id", "relative_es"]
    assert doc["confidence"] == 0.95
    assert doc["method"] == "parametric"
    assert doc["portfolio_var"] == pytest.approx(PARAMETRIC_VAR_95, abs=1e-12)
    assert doc["var_contributions"][0]["incremental_var"] is None

    explicit = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.99,
        "source": {
            "kind": "parametric",
            "weights": VAR_WEIGHTS,
            "covariance": VAR_COVARIANCE,
            "compute_incremental": True,
        },
    }).decomposition
    assert explicit.confidence == 0.99
    assert explicit.var_contributions[0].incremental_var is not None


def test_position_risk_request_rejects_unknown_fields() -> None:
    source = {"kind": "parametric", "weights": VAR_WEIGHTS, "covariance": VAR_COVARIANCE}
    with pytest.raises(ValueError, match="unknown field"):
        position_risk_report({"position_ids": VAR_IDS, "source": source, "confidence": 0.95, "config": {}})


def test_historical_decomposition_has_es_rows_and_explicit_confidence() -> None:
    pnls = _scenario_pnls()
    result = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.9,
        "source": {"kind": "historical", "pnls": pnls},
    }).decomposition
    doc = json.loads(result.to_json())
    assert sorted(doc) == DECOMPOSITION_KEYS
    assert doc["method"] == "historical"
    assert len(doc["es_contributions"]) == 2
    assert doc["euler_residual"] is None
    # Two tail scenarios at 95% need at least 40 scenarios.
    longer = _scenario_pnls(40)
    assert (
        position_risk_report({
            "position_ids": VAR_IDS,
            "confidence": 0.95,
            "source": {"kind": "historical", "pnls": longer},
        }).decomposition.confidence
        == 0.95
    )


def test_tied_tail_preserves_offsetting_position_means() -> None:
    a = [1e16, -1e16 + 2.0] + [0.0] * 38
    risk = position_risk_report({
        "position_ids": ["a", "fee", "b"],
        "confidence": 0.95,
        "source": {"kind": "historical", "pnls": [a, [-1.0] * 40, [-x for x in a]]},
    }).decomposition
    assert risk.portfolio_var == risk.portfolio_es == -1.0
    assert [row.component_es for row in risk.es_contributions] == [0.05, -1.0, -0.05]


def test_scenario_major_pnls_are_rejected_like_wasm() -> None:
    """Only the Rust position-major layout is read; no orientation guessing."""
    pnls = _scenario_pnls()
    scenario_major = [[a, b] for a, b in zip(pnls[0], pnls[1], strict=True)]
    with pytest.raises(ValueError, match="must have 2 rows, got 20"):
        position_risk_report({
            "position_ids": VAR_IDS,
            "confidence": 0.9,
            "source": {"kind": "historical", "pnls": scenario_major},
        })
    with pytest.raises(ValueError, match="must have 2 rows, got 20"):
        build_stress_attribution(VAR_IDS, scenario_major, 0.9)


def test_stress_attribution_requires_confidence() -> None:
    pnls = _scenario_pnls(40)
    with pytest.raises(TypeError, match="confidence"):
        build_stress_attribution(VAR_IDS, pnls)


def test_risk_budget_wire_shape_matches_wasm() -> None:
    budget = evaluate_risk_budget(VAR_IDS, [60.0, 40.0], [0.5, 0.5], 100.0, 1.1)
    doc = json.loads(budget.to_json())
    assert sorted(doc) == ["has_breach", "positions", "total_overbudget"]
    assert sorted(doc["positions"][0]) == [
        "actual_component_var",
        "breach",
        "excess",
        "position_id",
        "target_component_var",
        "utilization",
    ]
    assert [row["breach"] for row in doc["positions"]] == [True, False]
    assert [row.breach for row in type(budget).from_json(budget.to_json()).positions] == [True, False]
    assert doc["has_breach"] is True
    assert doc["total_overbudget"] == pytest.approx(10.0)


def test_portfolio_loss_result_from_losses_matches_wasm() -> None:
    result = PortfolioLossResult.from_losses([0.0, 1.0, 2.0, 5.0, 10.0], 0.75)
    assert result.var == 5.0
    assert result.expected_shortfall == pytest.approx(9.0)
    assert result.expected_loss == pytest.approx(3.6)
    assert PortfolioLossResult.from_json(result.to_json()).to_json() == result.to_json()
    doc = json.loads(result.to_json())
    with pytest.raises(ValueError, match="do not match the losses"):
        PortfolioLossResult.from_json(json.dumps({**doc, "var": 99.0}))
    with pytest.raises(ValueError, match="must be finite and non-negative"):
        PortfolioLossResult.from_json(json.dumps({**doc, "losses": [-1.0, 2.0, 3.0, 4.0, 5.0]}))
    assert PortfolioLossResult.from_losses([0.0, 0.0, 10.0, 20.0], 0.75).var == 10.0
    assert PortfolioLossResult.from_losses([0.0, 0.0, 10.0, 20.0], 0.75).expected_shortfall == 20.0
    # binary64 0.9 * 10 > 9, so rank ceil(10 * 0.9) = 10; nextafter(0.9, 0) selects rank 9.
    ten = [float(i) for i in range(1, 11)]
    assert PortfolioLossResult.from_losses(ten, 0.9).var == 10.0
    assert PortfolioLossResult.from_losses(ten, math.nextafter(0.9, 0.0)).var == 9.0

    # Factor worst [-100, -50, -10] at mass 2.5 preserves raw VaR -10 and raw ES -62.
    eight = [-100.0, -50.0, -10.0] + [0.0] * 5
    raw_decomp = position_risk_report({
        "position_ids": ["P"],
        "confidence": 0.6875,
        "source": {"kind": "historical", "pnls": [eight]},
    }).decomposition
    assert raw_decomp.raw_portfolio_var == -10.0
    assert raw_decomp.raw_portfolio_es == pytest.approx(-62.0)
    assert raw_decomp.tail_mass == 2.5

    # Analytics vs Factor conventions on [-0.03, -0.02] + [0.05] * 38 at 0.95.
    series40 = [-0.03, -0.02] + [0.05] * 38
    factor40 = position_risk_report({
        "position_ids": ["P"],
        "confidence": 0.95,
        "source": {"kind": "historical", "pnls": [series40]},
    }).decomposition
    assert factor40.portfolio_var == -0.02
    assert factor40.portfolio_es == pytest.approx(-0.025)
    grid40 = [datetime.date(2024, 1, 1) + datetime.timedelta(days=i) for i in range(40)]
    perf40 = Performance.from_returns(
        pd.DataFrame({"P": series40}, index=grid40),
        initial_date=datetime.date(2023, 12, 31),
        frequency="daily",
    )
    assert perf40.value_at_risk(0.95)["P"] == pytest.approx(0.0465)

    with pytest.raises(ValueError, match="must not be empty"):
        PortfolioLossResult.from_losses([], 0.75)


@pytest.mark.parametrize("budgeted", [True, False])
@pytest.mark.parametrize("method", ["historical", "parametric"])
@pytest.mark.parametrize("bad_id", ["A", "", " \t"])
def test_duplicate_position_ids_are_rejected(method: str, budgeted: bool, bad_id: str) -> None:
    from finstack_quant.models.factor.risk import PositionRiskRequest

    request = {
        "position_ids": ["A", bad_id],
        "confidence": 0.9,
        "source": (
            {"kind": "historical", "pnls": _scenario_pnls()}
            if method == "historical"
            else {"kind": "parametric", "weights": [1, 2], "covariance": [[1, 0], [0, 1]]}
        ),
    }
    if budgeted:
        request["budget"] = {"targets": [0.5, 0.5], "utilization_threshold": 1.2}
    with pytest.raises(ValueError, match="position_id"):
        position_risk_report(request)
    with pytest.raises(ValueError, match="position_id"):
        PositionRiskRequest.from_json(json.dumps(request))


def test_corrupt_decomposition_rejects_ambiguous_lookup() -> None:
    from finstack_quant.models.factor.risk import PositionRiskDecomposition

    result = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": VAR_WEIGHTS, "covariance": VAR_COVARIANCE},
    }).decomposition
    for key in ("var_contributions", "es_contributions"):
        for bad_id in ("A", " ", "unknown"):
            wire = json.loads(result.to_json())
            wire[key][1]["position_id"] = bad_id
            with pytest.raises(ValueError, match="position_id"):
                PositionRiskDecomposition.from_json(json.dumps(wire))


def test_restore_requires_one_position_axis_across_budget_stress_and_decomposition() -> None:
    from finstack_quant.models.factor.risk import PositionRiskReport, RiskBudgetResult, StressAttribution

    report = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.9,
        "source": {"kind": "historical", "pnls": _scenario_pnls()[::-1]},
        "budget": {"targets": [0.5, 0.5], "utilization_threshold": 1.2},
    })
    # Contributions are ranked by magnitude and need not have the P&L column order.
    wire = json.loads(report.to_json())
    assert wire["stress"]["position_contributions"][0]["position_id"] == "B"
    assert PositionRiskReport.from_json(report.to_json()).to_json() == report.to_json()
    for bad_id in ("A", " "):
        budget = json.loads(report.to_json())["budget"]
        budget["positions"][1]["position_id"] = bad_id
        with pytest.raises(ValueError, match="position_id"):
            RiskBudgetResult.from_json(json.dumps(budget))
    wire["stress"]["position_contributions"][0]["position_id"] = "C"
    with pytest.raises(ValueError, match="position_id"):
        StressAttribution.from_json(json.dumps(wire["stress"]))
    wire["stress"]["position_ids"][1] = "C"
    with pytest.raises(ValueError, match="position_id"):
        PositionRiskReport.from_json(json.dumps(wire))
    wire = json.loads(report.to_json())
    wire["budget"]["positions"].reverse()
    with pytest.raises(ValueError, match="position_id"):
        PositionRiskReport.from_json(json.dumps(wire))


@pytest.mark.parametrize("invalid", [float("nan"), float("inf"), -float("inf")])
def test_nonfinite_risk_authoring_is_rejected(invalid: float) -> None:
    import pickle

    from finstack_quant.models.factor.risk import PositionRiskBudget, PositionRiskRequest, PositionRiskSource

    source = PositionRiskSource.historical(_scenario_pnls())
    budget = PositionRiskBudget([0.5, 0.5], utilization_threshold=1.2)
    request = PositionRiskRequest(VAR_IDS, source, confidence=0.9, budget=budget)
    restored = pickle.loads(pickle.dumps(request))  # noqa: S301
    assert restored.to_json() == request.to_json()
    assert PositionRiskRequest.from_json(request.to_json()).to_json() == request.to_json()
    for construct in (
        lambda: PositionRiskRequest(VAR_IDS, source, confidence=invalid),
        lambda: PositionRiskBudget([0.5, 0.5], utilization_threshold=invalid),
        lambda: PositionRiskBudget([invalid], utilization_threshold=1.2),
        lambda: PositionRiskSource.historical([[invalid]]),
        lambda: PositionRiskSource.parametric([invalid], [[1.0]]),
        lambda: PositionRiskSource.parametric([1.0], [[invalid]]),
    ):
        with pytest.raises(ValueError, match="finite"):
            construct()
    wire = json.loads(request.to_json())
    wire["confidence"] = invalid
    with pytest.raises(ValueError, match="finite"):
        position_risk_report(wire)


def test_report_requires_explicit_confidence_and_budget_threshold() -> None:
    from finstack_quant.models.factor.risk import PositionRiskRequest

    request = {"position_ids": VAR_IDS, "source": {"kind": "historical", "pnls": _scenario_pnls()}}
    with pytest.raises(ValueError, match="confidence"):
        position_risk_report(request)
    with pytest.raises(ValueError, match="utilization_threshold"):
        PositionRiskRequest.from_json(json.dumps({**request, "confidence": 0.9, "budget": {"targets": [0.5, 0.5]}}))


def test_factor_covariance_factory_validates_the_inferred_shape() -> None:
    from finstack_quant.models.factor import FactorCovarianceMatrix

    matrix = FactorCovarianceMatrix(VAR_IDS, [[1.0, 0.0], [0.0, 1.0]])
    wire = json.loads(matrix.to_json())
    assert wire["n"] == 2
    assert wire["data"] == [1.0, 0.0, 0.0, 1.0]
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix(VAR_IDS, [[1.0, 2.0], [2.0, 1.0]])


def test_stress_publishes_fractional_weights_and_boundary_ties() -> None:
    pnls = [[-6.0, -8.0, 0.0, -2.0] + [1.0] * 246, [-4.0, 0.0, -2.0, 0.0] + [1.0] * 246]
    result = build_stress_attribution(VAR_IDS, pnls, 0.99)
    assert result.tail_mass == 2.5
    assert result.n_tail_scenarios == 4
    assert [row.weight for row in result.tail_scenarios] == [1.0, 1.0, 0.25, 0.25]
    assert [row.avg_tail_pnl for row in result.position_contributions] == [-5.8, -1.8]


def test_stress_restore_rejects_ambiguous_contributions() -> None:
    from finstack_quant.models.factor.risk import StressAttribution

    result = build_stress_attribution(VAR_IDS, _scenario_pnls(), 0.9)
    wire = json.loads(result.to_json())
    wire["position_contributions"][1]["position_id"] = wire["position_contributions"][0]["position_id"]
    with pytest.raises(ValueError, match="duplicate position_id"):
        StressAttribution.from_json(json.dumps(wire))


@pytest.mark.parametrize("scale", [1e-18, 1e307])
def test_historical_shares_preserve_the_tail_across_monetary_scales(scale: float) -> None:
    pnls = [[x * scale for x in row] + [scale] * 246 for row in ([-6, -8, 0, -2], [-4, 0, -2, 0])]
    report = position_risk_report({
        "position_ids": VAR_IDS,
        "confidence": 0.99,
        "source": {"kind": "historical", "pnls": pnls},
    })
    result = report.decomposition
    assert result.portfolio_es / scale == pytest.approx(-7.6)
    assert sum(c.component_var for c in result.var_contributions) / scale == pytest.approx(-2.0)
    shares = [5.8 / 7.6, 1.8 / 7.6]
    assert [c.relative_var for c in result.var_contributions] == pytest.approx(shares)
    assert [c.relative_es for c in result.es_contributions] == pytest.approx(shares)
    assert [p.tail_loss_share for p in report.stress.position_contributions] == pytest.approx(shares)


def test_tiny_nonzero_parametric_risk_retains_attribution_and_budget() -> None:
    report = position_risk_report({
        "position_ids": ["A"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [1e-18], "covariance": [[1.0]]},
        "budget": {"targets": [1.0], "utilization_threshold": 1.2},
    })
    assert report.decomposition.var_contributions[0].relative_var == pytest.approx(1.0)
    assert report.decomposition.es_contributions[0].relative_es == pytest.approx(1.0)
    assert report.budget.positions[0].utilization == pytest.approx(1.0)
