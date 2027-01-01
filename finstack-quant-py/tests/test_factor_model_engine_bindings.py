"""Behavioral tests for portfolio factor-model engine binding helpers."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.models.factor.credit import CreditFactorModel
from finstack_quant.models.factor.risk import (
    RiskDecomposition,
    StressAttribution,
    build_stress_attribution,
)
from finstack_quant.portfolio import (
    CreditVolReport,
    build_credit_vol_report,
)


def test_build_stress_attribution_from_position_pnls() -> None:
    # Python input shape is positions x scenarios; binding transposes to the
    # Rust row-major scenarios x positions engine layout.
    position_ids = ["A", "B"]
    pnls_a = [-8.0, -2.0] + [0.5] * 38
    pnls_b = [-2.0, -4.0] + [0.5] * 38

    attr = build_stress_attribution(position_ids, [pnls_a, pnls_b], confidence=0.95)

    assert isinstance(attr, StressAttribution)
    assert attr.n_tail_scenarios == 2
    # Losses-negative convention: threshold is the signed P&L of the
    # least-bad tail scenario (matches Rust decompose_from_pnls).
    assert attr.var_threshold == pytest.approx(-6.0)
    assert [scenario.scenario_index for scenario in attr.tail_scenarios] == [0, 1]

    # Position ids are carried once on the parent; each tail scenario's
    # position_pnls is a plain float list index-aligned to position_ids.
    assert attr.position_ids == ["A", "B"]
    assert attr.tail_scenarios[0].position_pnls == pytest.approx([-8.0, -2.0])
    assert attr.tail_scenarios[1].position_pnls == pytest.approx([-2.0, -4.0])

    by_id = {entry.position_id: entry for entry in attr.position_contributions}
    assert by_id["A"].avg_tail_pnl == pytest.approx(-5.0)
    assert by_id["B"].avg_tail_pnl == pytest.approx(-3.0)
    assert by_id["A"].tail_loss_share == pytest.approx(0.625)
    assert by_id["B"].tail_loss_share == pytest.approx(0.375)


def test_build_stress_attribution_rejects_bad_shape() -> None:
    with pytest.raises(ValueError, match="position_pnls row"):
        build_stress_attribution(["A", "B"], [[1.0, 2.0], [1.0]], confidence=0.95)


def _two_level_model() -> CreditFactorModel:
    """A credit factor model with a rating/region hierarchy and no calibrated factors."""
    return CreditFactorModel.from_json(
        json.dumps({
            "schema": "finstack_quant.credit_factor_model/1",
            "source": "supplied",
            "as_of": "2024-03-29",
            "calibration_window": {"start": "2022-03-29", "end": "2024-03-29"},
            "policy": "globally_off",
            "generic_factor": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
            "hierarchy": {"levels": ["rating", "region"]},
            "panel_frequency": "monthly",
            "use_returns_or_levels": "returns",
            "bucket_weighting": "equal",
            "config": {
                "horizon_years": 1.0,
                "risk_measure": "variance",
                "factors": [],
                "covariance": {"n": 0, "factor_ids": [], "data": []},
                "matching": {"mapping_table": []},
            },
            "issuer_betas": [],
            "anchor_state": {"pc": 0.0, "by_level": []},
            "static_correlation": {"factor_ids": [], "data": []},
            "vol_state": {"factors": {}, "idiosyncratic": {}},
            "factor_histories": None,
            "diagnostics": {
                "mode_counts": {},
                "bucket_sizes_per_level": [],
                "fold_ups": [],
                "r_squared_histogram": None,
                "tag_taxonomy": {},
            },
        })
    )


def test_build_credit_vol_report_from_typed_inputs() -> None:
    model = _two_level_model()
    # FACTOR-005/006: unit exposures [1,1,0], [0,0,1], diagonal [0.1,0.2,0.3].
    # The region risk belongs to POS2. POS1 alone has a 0.4 residual overlay.
    path = Path(__file__).parents[2] / "finstack-quant/portfolio/tests/fixtures/host_parity.json"
    wire = json.loads(path.read_text())["inputs"]["credit_decomposition"]
    decomposition = RiskDecomposition.from_json(json.dumps(wire))
    # Reject the earlier partial allocation, even though the factor totals add up.
    with pytest.raises(ValueError, match="position-factor"):
        RiskDecomposition.from_json(
            json.dumps({**wire, "position_factor_contributions": wire["position_factor_contributions"][:2]})
        )

    report = build_credit_vol_report(decomposition, model, by_position=True)

    assert isinstance(report, CreditVolReport)
    assert report.total == pytest.approx(1.0)
    assert report.generic == pytest.approx(0.10)
    assert report.idiosyncratic_total == pytest.approx(0.40)
    assert [level.level_name for level in report.by_level] == ["rating", "region"]
    assert report.by_level[0].total == pytest.approx(0.20)
    assert report.by_level[0].by_bucket["IG"] == pytest.approx(0.20)
    assert report.by_level[1].total == pytest.approx(0.30)
    assert report.by_position is not None
    assert report.by_position[0].position_id == "POS1"
    assert report.by_position[0].factor_total == pytest.approx(0.30)
    assert report.by_position[0].idiosyncratic == pytest.approx(0.40)
    assert report.by_position[0].total == pytest.approx(0.70)
    assert report.by_position[1].position_id == "POS2"
    assert report.by_position[1].total == pytest.approx(0.30)
    assert report.reporting_currency == "USD"
    assert report.horizon_years == 1.0


def test_build_credit_vol_report_rejects_missing_position_residuals_when_by_position() -> None:
    # Restoration now enforces source coverage before a report can consume this state.
    with pytest.raises(ValueError, match="residual"):
        RiskDecomposition.from_json(
            json.dumps({
                "basis": {
                    "reporting_currency": "USD",
                    "horizon_years": 1.0,
                    "sensitivity_units": ["credit_bp"],
                    "covariance_units": ["credit_bp"],
                },
                "position_ids": ["POS1"],
                "systematic_variance": 0.10,
                "residual_variance": 0.40,
                "residual_sources": [{"source": {"kind": "other"}, "variance": 0.40}],
                "total_risk": 0.50,
                "measure": "variance",
                "factor_contributions": [
                    {
                        "factor_id": "credit::generic",
                        "absolute_risk": 0.10,
                        "relative_risk": 0.20,
                        "marginal_risk": 0.20,
                        "variance_derivative": 0.20,
                        "variance_contribution": 0.10,
                    }
                ],
                "residual_risk": 0.40,
                "position_factor_contributions": [
                    {
                        "position_id": "POS1",
                        "factor_id": "credit::generic",
                        "risk_contribution": 0.10,
                        "variance_contribution": 0.10,
                    }
                ],
                "position_residual_contributions": [],
            })
        )


@pytest.mark.parametrize("factor_id", ["usd_rates", "credit::level2::a.b.c::x.y.z"])
def test_build_credit_vol_report_rejects_unattributable_factors(factor_id: str) -> None:
    from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
    from finstack_quant.models.factor.risk import decompose_factors

    matrix = SensitivityMatrix.from_json(
        json.dumps({"position_ids": ["POS1"], "factor_ids": [factor_id], "data": [[1.0]], "base_currency": "USD"})
    )
    decomposition = decompose_factors(
        matrix,
        FactorCovarianceMatrix([factor_id], [[1.0]]),
        "variance",
        {
            "reporting_currency": "USD",
            "horizon_years": 1.0,
            "sensitivity_units": ["credit_bp"],
            "covariance_units": ["credit_bp"],
        },
    )

    with pytest.raises(ValueError, match=factor_id.replace(".", r"\.")):
        build_credit_vol_report(decomposition, _two_level_model(), by_position=False)
