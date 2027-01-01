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
    "var_allocation",
    "var_contributions",
]

HISTORICAL_PNLS = [
    [-10.0, -9.0, -8.0, -7.0, -6.0, -5.0, -4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0],
    [-5.0, -4.5, -4.0, -3.5, -3.0, -2.5, -2.0, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5],
]
LONG_HISTORY = [
    [
        -20.0,
        -19.0,
        -18.0,
        -17.0,
        -16.0,
        -15.0,
        -14.0,
        -13.0,
        -12.0,
        -11.0,
        *HISTORICAL_PNLS[0],
        10.0,
        11.0,
        12.0,
        13.0,
        14.0,
        15.0,
        16.0,
        17.0,
        18.0,
        19.0,
    ],
    [
        -10.0,
        -9.5,
        -9.0,
        -8.5,
        -8.0,
        -7.5,
        -7.0,
        -6.5,
        -6.0,
        -5.5,
        *HISTORICAL_PNLS[1],
        5.0,
        5.5,
        6.0,
        6.5,
        7.0,
        7.5,
        8.0,
        8.5,
        9.0,
        9.5,
    ],
]


def test_parametric_var_decomposition_wire_shape_matches_wasm() -> None:
    result = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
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
    assert result.var_allocation == "euler"
    # Gaussian quantile and lower-tail mean with variance 0.0336.
    assert doc["portfolio_var"] == pytest.approx(PARAMETRIC_VAR_95, abs=1e-12)
    assert doc["portfolio_es"] == pytest.approx(-0.3781015030943066, abs=1e-12)
    assert doc["var_contributions"][0]["incremental_var"] is None

    explicit = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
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
    assert explicit.portfolio_var == pytest.approx(-0.42642660902366986, abs=1e-12)
    assert explicit.portfolio_es == pytest.approx(-0.4885418363202947, abs=1e-12)
    # Removing either leg leaves volatility 0.12.
    for row in explicit.var_contributions:
        assert row.incremental_var == pytest.approx(-0.147264864138769, abs=1e-12)


def test_position_risk_request_rejects_unknown_fields() -> None:
    source = {"kind": "parametric", "weights": VAR_WEIGHTS, "covariance": VAR_COVARIANCE}
    with pytest.raises(ValueError, match="unknown field"):
        position_risk_report({
            "horizon_years": 1.0,
            "units": "USD",
            "position_ids": VAR_IDS,
            "source": source,
            "confidence": 0.95,
            "config": {},
        })


def test_historical_decomposition_has_es_rows_and_explicit_confidence() -> None:
    pnls = HISTORICAL_PNLS
    result = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": VAR_IDS,
        "confidence": 0.9,
        "source": {"kind": "historical", "pnls": pnls},
    }).decomposition
    doc = json.loads(result.to_json())
    assert sorted(doc) == DECOMPOSITION_KEYS
    assert doc["method"] == "historical"
    assert result.var_allocation == "es_proportional"
    assert len(doc["es_contributions"]) == 2
    assert doc["euler_residual"] is None
    # The first two observations fall in the tail at each confidence.
    assert doc["portfolio_var"] == -13.5
    assert doc["portfolio_es"] == -14.25
    assert [row["component_es"] for row in doc["es_contributions"]] == [-9.5, -4.75]
    longer = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": VAR_IDS,
        "confidence": 0.95,
        "source": {"kind": "historical", "pnls": LONG_HISTORY},
    }).decomposition
    assert longer.confidence == 0.95
    assert longer.portfolio_var == -28.5
    assert longer.portfolio_es == -29.25
    assert [row.component_es for row in longer.es_contributions] == [-19.5, -9.75]


def test_tied_tail_preserves_offsetting_position_means() -> None:
    flat = [0.0] * 38
    a = [1e16, -9_999_999_999_999_998.0, *flat]
    b = [-1e16, 9_999_999_999_999_998.0, *flat]
    risk = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["a", "fee", "b"],
        "confidence": 0.95,
        "source": {"kind": "historical", "pnls": [a, [-1.0] * 40, b]},
    }).decomposition
    assert risk.portfolio_var == risk.portfolio_es == -1.0
    assert [row.component_es for row in risk.es_contributions] == [0.05, -1.0, -0.05]


def test_scenario_major_pnls_are_rejected_like_wasm() -> None:
    """Only the Rust position-major layout is read; no orientation guessing."""
    pnls = HISTORICAL_PNLS
    scenario_major = [[a, b] for a, b in zip(pnls[0], pnls[1], strict=True)]
    with pytest.raises(ValueError, match="must have 2 rows, got 20"):
        position_risk_report({
            "horizon_years": 1.0,
            "units": "USD",
            "position_ids": VAR_IDS,
            "confidence": 0.9,
            "source": {"kind": "historical", "pnls": scenario_major},
        })
    with pytest.raises(ValueError, match="must have 2 rows, got 20"):
        build_stress_attribution(VAR_IDS, scenario_major, 0.9)


def test_stress_attribution_requires_confidence() -> None:
    pnls = LONG_HISTORY
    with pytest.raises(TypeError, match="confidence"):
        build_stress_attribution(VAR_IDS, pnls)


def test_risk_budget_wire_shape_matches_wasm() -> None:
    with pytest.raises(ValueError, match="nonpositive"):
        evaluate_risk_budget(VAR_IDS, [60.0, 40.0], [0.5, 0.5], 100.0, 1.1)
    # FACTOR-010. Signed losses consume 60 and 40 against equal targets of 50.
    budget = evaluate_risk_budget(VAR_IDS, [-60.0, -40.0], [0.5, 0.5], -100.0, 1.1)
    doc = json.loads(budget.to_json())
    assert sorted(doc) == ["has_breach", "portfolio_var", "positions", "total_overbudget", "utilization_threshold"]
    assert sorted(doc["positions"][0]) == [
        "actual_component_var",
        "breach",
        "excess",
        "position_id",
        "target_component_var",
        "target_var_share",
        "utilization",
    ]
    assert [row["breach"] for row in doc["positions"]] == [True, False]
    assert [row.breach for row in type(budget).from_json(budget.to_json()).positions] == [True, False]
    assert doc["has_breach"] is True
    assert doc["total_overbudget"] == pytest.approx(10.0)
    assert doc["utilization_threshold"] == 1.1
    assert budget.utilization_threshold == 1.1


def test_portfolio_loss_result_from_losses_matches_wasm() -> None:
    result = PortfolioLossResult.from_losses([0.0, 1.0, 2.0, 5.0, 10.0], 0.75)
    assert result.var == 5.0
    assert result.expected_shortfall == pytest.approx(9.0)
    assert result.expected_loss == pytest.approx(3.6)
    assert PortfolioLossResult.from_json(result.to_json()).to_json() == result.to_json()
    doc = json.loads(result.to_json())
    with pytest.raises(ValueError, match=r"unknown field.*var"):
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
        "horizon_years": 1.0,
        "units": "USD",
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
        "horizon_years": 1.0,
        "units": "USD",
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
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["A", bad_id],
        "confidence": 0.9,
        "source": (
            {"kind": "historical", "pnls": HISTORICAL_PNLS}
            if method == "historical"
            else {"kind": "parametric", "weights": [1, 2], "covariance": [[1, 0], [0, 1]]}
        ),
    }
    if budgeted:
        request["budget"] = {"targets": {"A": 0.5, "B": 0.5}, "utilization_threshold": 1.2}
    with pytest.raises(ValueError, match="position_id"):
        position_risk_report(request)
    with pytest.raises(ValueError, match="position_id"):
        PositionRiskRequest.from_json(json.dumps(request))


def test_corrupt_decomposition_rejects_ambiguous_lookup() -> None:
    from finstack_quant.models.factor.risk import PositionRiskDecomposition

    result = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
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
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": VAR_IDS,
        "confidence": 0.9,
        "source": {"kind": "historical", "pnls": HISTORICAL_PNLS[::-1]},
        "budget": {"targets": {"A": 0.5, "B": 0.5}, "utilization_threshold": 1.2},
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

    source = PositionRiskSource.historical(HISTORICAL_PNLS)
    budget = PositionRiskBudget({"A": 0.5, "B": 0.5}, utilization_threshold=1.2)
    request = PositionRiskRequest(VAR_IDS, source, horizon_years=1.0, units="USD", confidence=0.9, budget=budget)
    restored = pickle.loads(pickle.dumps(request))  # noqa: S301
    assert restored.to_json() == request.to_json()
    assert PositionRiskRequest.from_json(request.to_json()).to_json() == request.to_json()
    for construct in (
        lambda: PositionRiskRequest(VAR_IDS, source, horizon_years=1.0, units="USD", confidence=invalid),
        lambda: PositionRiskBudget({"A": 0.5, "B": 0.5}, utilization_threshold=invalid),
        lambda: PositionRiskBudget({"A": invalid}, utilization_threshold=1.2),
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

    request = {
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": VAR_IDS,
        "source": {"kind": "historical", "pnls": HISTORICAL_PNLS},
    }
    with pytest.raises(ValueError, match="confidence"):
        position_risk_report(request)
    with pytest.raises(ValueError, match="utilization_threshold"):
        PositionRiskRequest.from_json(
            json.dumps({**request, "confidence": 0.9, "budget": {"targets": {"A": 0.5, "B": 0.5}}})
        )


def test_factor_covariance_factory_validates_the_inferred_shape() -> None:
    from finstack_quant.models.factor import FactorCovarianceMatrix

    matrix = FactorCovarianceMatrix(VAR_IDS, [[1.0, 0.0], [0.0, 1.0]])
    wire = json.loads(matrix.to_json())
    assert wire["n"] == 2
    assert wire["data"] == [1.0, 0.0, 0.0, 1.0]
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix(VAR_IDS, [[1.0, 2.0], [2.0, 1.0]])


def test_stress_publishes_fractional_weights_and_boundary_ties() -> None:
    quiet = [1.0] * 246
    pnls = [[-6.0, -8.0, 0.0, -2.0, *quiet], [-4.0, 0.0, -2.0, 0.0, *quiet]]
    result = build_stress_attribution(VAR_IDS, pnls, 0.99)
    assert result.tail_mass == 2.5
    assert result.n_tail_scenarios == 4
    assert [row.weight for row in result.tail_scenarios] == [1.0, 1.0, 0.25, 0.25]
    assert [row.avg_tail_pnl for row in result.position_contributions] == [-5.8, -1.8]


def test_stress_restore_rejects_ambiguous_contributions() -> None:
    from finstack_quant.models.factor.risk import StressAttribution

    result = build_stress_attribution(VAR_IDS, HISTORICAL_PNLS, 0.9)
    wire = json.loads(result.to_json())
    wire["position_contributions"][1]["position_id"] = wire["position_contributions"][0]["position_id"]
    with pytest.raises(ValueError, match="duplicate position_id"):
        StressAttribution.from_json(json.dumps(wire))


@pytest.mark.parametrize(
    ("pnls", "var", "es", "var_by_position", "es_by_position"),
    [
        (
            [[-6e-18, -8e-18, 0.0, -2e-18, *([1e-18] * 246)], [-4e-18, 0.0, -2e-18, 0.0, *([1e-18] * 246)]],
            -2e-18,
            -7.6e-18,
            [-1.5263157894736843e-18, -4.736842105263158e-19],
            [-5.8e-18, -1.8e-18],
        ),
        (
            [[-6e307, -8e307, 0.0, -2e307, *([1e307] * 246)], [-4e307, 0.0, -2e307, 0.0, *([1e307] * 246)]],
            -2e307,
            -7.6e307,
            [-1.5263157894736843e307, -4.736842105263158e306],
            [-5.8e307, -1.8e307],
        ),
    ],
)
def test_historical_shares_preserve_the_tail_across_monetary_scales(
    pnls: list[list[float]],
    var: float,
    es: float,
    var_by_position: list[float],
    es_by_position: list[float],
) -> None:
    report = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": VAR_IDS,
        "confidence": 0.99,
        "source": {"kind": "historical", "pnls": pnls},
    })
    result = report.decomposition
    # Two full losses and quarter shares of the two tied losses give 29:9
    # position contributions. VaR allocates the boundary loss in the same ratio.
    shares = [0.7631578947368421, 0.2368421052631579]
    assert result.portfolio_var == pytest.approx(var, rel=1e-12, abs=0.0)
    assert result.portfolio_es == pytest.approx(es, rel=1e-12, abs=0.0)
    assert [c.component_var for c in result.var_contributions] == pytest.approx(var_by_position, rel=1e-12, abs=0.0)
    assert [c.component_es for c in result.es_contributions] == pytest.approx(es_by_position, rel=1e-12, abs=0.0)
    assert report.stress is not None
    assert [p.avg_tail_pnl for p in report.stress.position_contributions] == pytest.approx(
        es_by_position, rel=1e-12, abs=0.0
    )
    assert [c.relative_var for c in result.var_contributions] == pytest.approx(shares)
    assert [c.relative_es for c in result.es_contributions] == pytest.approx(shares)
    assert [p.tail_loss_share for p in report.stress.position_contributions] == pytest.approx(shares)


def test_tiny_nonzero_parametric_risk_retains_attribution_and_budget() -> None:
    report = position_risk_report({
        "horizon_years": 1.0,
        "units": "USD",
        "position_ids": ["A"],
        "confidence": 0.95,
        "source": {"kind": "parametric", "weights": [1e-18], "covariance": [[1.0]]},
        "budget": {"targets": {"A": 1.0}, "utilization_threshold": 1.2},
    })
    assert report.decomposition.portfolio_var == pytest.approx(-1.6448536269514715e-18, rel=1e-12, abs=0.0)
    assert report.decomposition.portfolio_es == pytest.approx(-2.0627128075074305e-18, rel=1e-12, abs=0.0)
    assert report.decomposition.var_contributions[0].relative_var == pytest.approx(1.0)
    assert report.decomposition.es_contributions[0].relative_es == pytest.approx(1.0)
    assert report.budget is not None
    assert report.budget.positions[0].utilization == pytest.approx(1.0)


def test_fractional_tail_identity_and_gain_provenance() -> None:
    # FACTOR-009. Two complete losses and two quarter losses give -220 / 2.5.
    result = position_risk_report({
        "position_ids": ["A"],
        "confidence": 0.6875,
        "horizon_years": 0.25,
        "units": "EUR",
        "source": {
            "kind": "historical",
            "pnls": [[-120, -80, -40, -40, 1, 2, 3, 4]],
            "scenario_ids": ["d", "c", "z", "a", "e", "f", "g", "h"],
        },
    })
    assert result.units == "EUR"
    assert result.horizon_years == 0.25
    assert result.decomposition.var_allocation == "es_proportional"
    assert result.decomposition.raw_portfolio_es == -88.0
    assert result.stress is not None
    assert result.stress.confidence == 0.6875
    assert result.stress.n_scenarios == 8
    assert result.stress.portfolio_tail_mean == -88.0
    assert [r.scenario_id for r in result.stress.tail_scenarios] == ["d", "c", "a", "z"]
    assert [r.weight for r in result.stress.tail_scenarios] == [1, 1, 0.25, 0.25]
    gain = build_stress_attribution(["A"], [[1, 2, 3, 4, 5, 6, 7, 8]], 0.75)
    assert gain.portfolio_tail_mean == 1.5
    assert gain.position_contributions[0].tail_loss_share is None


def test_budget_binds_exact_position_ids_and_decimal_shares() -> None:
    from finstack_quant.models.factor.risk import evaluate_risk_budget_from_decomposition

    # VaR and ES both equal -100, with component VaRs -80, -40 and +20.
    report = position_risk_report({
        "position_ids": ["A", "B", "H"],
        "confidence": 0.75,
        "horizon_years": 0.25,
        "units": "USD",
        "source": {"kind": "historical", "pnls": [[-80] * 8, [-40] * 8, [20] * 8]},
        "budget": {"targets": {"B": 0.4, "H": 0.1, "A": 0.5}, "utilization_threshold": 1.2},
    })
    assert report.budget is not None
    assert [r.utilization for r in report.budget.positions] == [1.6, 1.0, -2.0]
    assert report.budget.portfolio_var == -100
    assert report.budget.total_overbudget == 30.0
    assert [r.breach for r in report.budget.positions] == [True, False, False]
    with pytest.raises(ValueError, match="position_id"):
        evaluate_risk_budget_from_decomposition(report.decomposition, {"A": 0.5, "B": 0.4, "unknown": 0.1}, 1.2)
    with pytest.raises(ValueError, match="sum"):
        evaluate_risk_budget_from_decomposition(report.decomposition, {"A": 0.5, "B": 0.4, "H": 0.09}, 1.2)
    from finstack_quant.models.factor.risk import PositionRiskBudget

    with pytest.raises(TypeError, match="bool"):
        PositionRiskBudget({"A": True, "B": False}, utilization_threshold=1.2)
    with pytest.raises(TypeError, match="bool"):
        evaluate_risk_budget_from_decomposition(report.decomposition, {"A": True, "B": False, "H": False}, 1.2)
    with pytest.raises(TypeError, match="bool"):
        evaluate_risk_budget(["A", "B"], [-10, 0], [True, False], -10, 1.2)
    with pytest.raises(TypeError, match="target IDs"):
        position_risk_report({
            "position_ids": ["1"],
            "confidence": 0.75,
            "horizon_years": 0.25,
            "units": "USD",
            "source": {"kind": "historical", "pnls": [[-80] * 8]},
            "budget": {"targets": {1: 1.0}, "utilization_threshold": 1.2},
        })
    zero = evaluate_risk_budget(["A", "B"], [0.0, 0.0], [1.0, 0.0], 0.0, 0.5)
    assert math.isnan(zero.positions[1].utilization)
    assert not zero.positions[1].breach
