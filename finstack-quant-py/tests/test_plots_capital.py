"""Check capital charts against the signed amounts and labels from the engine."""

from __future__ import annotations

from datetime import date
import json
from pathlib import Path

from matplotlib.figure import Figure
import pytest

from finstack_quant import statements_analytics as sa
from finstack_quant.core.money import Money
from finstack_quant.reporting import plots
from finstack_quant.statements import Evaluator, FinancialModelSpec, ModelBuilder, PaymentClassSpec, WaterfallSpec
from finstack_quant.valuations.instruments import Bond


def test_ecl_profiles_keep_bucket_edges_and_scenario_weights_separate() -> None:
    loan = sa.Exposure(id="Term", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=1.2)
    scenarios = [
        sa.EclScenario(id="Base", weight="0.75", pd_schedule=[(0, 0), (1.2, 0.05)]),
        sa.EclScenario(id="Stress", weight="0.25", pd_schedule=[(0, 0), (1.2, 0.12)]),
    ]
    result = sa.compute_ecl_weighted(loan, scenarios, "stage2")
    profile, summary = Figure().subplots(1, 2)
    with pytest.raises(ValueError, match="Base"):
        plots.ecl_profile(result, ax=profile)
    for case in result.scenario_breakdown:
        assert plots.ecl_profile(result, scenario=case.id, ax=profile) is profile
        steps = profile.patches[-1].get_data()
        assert steps.edges == pytest.approx([0, 0.25, 0.5, 0.75, 1, 1.2])
        assert steps.values == pytest.approx([b.ecl for b in case.result.buckets])
    assert len(profile.patches) == 2
    assert plots.ecl_scenarios(result, ax=summary) is summary
    standalone, weighted = summary.containers
    assert standalone.datavalues == pytest.approx([case.result.ecl for case in result.scenario_breakdown])
    assert weighted.datavalues == pytest.approx([case.weighted_allowance for case in result.scenario_breakdown])


def test_ecl_missing_and_zero_weight_cases_have_no_fabricated_measures() -> None:
    loan = sa.Exposure(id="Term", currency="USD", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=1)
    result = sa.compute_ecl_weighted(
        loan,
        [sa.EclScenario(id="Missing", weight="1"), sa.EclScenario(id="Unused", weight="0")],
        "stage1",
    )
    ax = plots.ecl_scenarios(result, ax=Figure().subplots())
    assert "unavailable" in ax.get_title()
    assert not ax.patches
    missing, unused = ax.get_xticklabels()
    assert "unavailable" in missing.get_text()
    assert "zero weight" in unused.get_text()
    with pytest.raises(ValueError, match="Missing"):
        plots.ecl_profile(result, scenario="Missing", ax=ax)


def test_recovery_preserves_rank_and_marks_every_pari_passu_fulcrum() -> None:
    builder = ModelBuilder("issuer").periods("2025..2025", None).value("ebitda", [("2025", 100)])
    builder.value("cash", [("2025", 0)])
    for name in ("Junior B", "Senior", "Junior A"):
        bond = Bond.fixed(name, Money(100, "USD"), 0.06, date(2024, 1, 1), date(2029, 1, 1), "short_front", "USD-OIS")
        builder.add_debt(name, bond)
    classes = [PaymentClassSpec("1L", 0, ["Senior"]), PaymentClassSpec("2L", 1, ["Junior A", "Junior B"])]
    model = builder.waterfall(WaterfallSpec(payment_classes=classes)).build()
    spec = {
        "summary_config": {"period": "2025", "ebitda_node": "ebitda"},
        "cases": [
            {"name": label, "valuation": {"kind": "ebitda_multiple", "multiple": multiple}}
            for label, multiple in [("Base", 4), ("Stress", 2)]
        ],
    }
    report = sa.recovery_waterfall(Evaluator().evaluate(model), model, spec)
    ax = Figure().subplots()
    assert plots.recovery_waterfall(report, "Stress", ax=ax) is ax
    assert ax.get_xlabel() == "Claim (USD)"
    assert ax.yaxis_inverted()
    assert ax.get_yticklabels()[0].get_text().startswith("Senior")
    assert sum("fulcrum" in tick.get_text() for tick in ax.get_yticklabels()) == 2
    recovered, shortfall = ax.containers
    assert recovered.datavalues == pytest.approx([100, 50, 50])
    assert shortfall.datavalues == pytest.approx([0, 50, 50])
    assert [bar.get_x() for bar in shortfall] == pytest.approx(recovered.datavalues)
    with pytest.raises(ValueError, match="Unknown"):
        plots.recovery_waterfall(report, "Unknown", ax=ax)


def test_buyout_bridge_keeps_a_negative_residual_even_when_proceeds_floor_at_zero() -> None:
    inputs = json.loads((Path(__file__).parent / "fixtures" / "statements_parity_inputs.json").read_text())
    model = FinancialModelSpec.from_json(json.dumps(inputs["lbo_model"]))
    request = inputs["lbo_request"]
    request["exit"]["multiple"] = "3"
    result = sa.evaluate_lbo(model, sa.LboRequest.from_json(json.dumps(request)))
    ax = Figure().subplots()
    assert plots.lbo_exit_bridge(result, ax=ax) is ax
    assert [p.get_height() for p in ax.patches] == [360, -400, 0, -40]
    assert "0.00 USD" in ax.get_title()


def test_relative_value_keeps_missing_peer_multiples_and_uses_engine_fit() -> None:
    def company(name: str, lev: float, spread: float, ev: float) -> sa.CompanyMetrics:
        return sa.CompanyMetrics(name, {"leverage": lev, "oas_bp": spread, "enterprise_value": ev, "ebitda": 100})

    peers = [company("A", 1, 100, 900), company("B", 3, 310, 1100), company("C", 2, 200, 1200)]
    peers.append(sa.CompanyMetrics("C", {"oas_bp": 250}))
    matrix = {
        "label": "OAS vs leverage",
        "y_extractor": {"named": "oas_bp"},
        "x_extractor": {"named": "leverage"},
        "weight": 1,
    }
    cfg = {"period_basis": "ltm", "dimensions": [matrix], "multiples": ["ev_ebitda", "pe"]}
    report = sa.relative_value_report(company("Subject", 2.5, 300, 1000), peers, cfg)
    scatter, dots = Figure().subplots(1, 2)
    dim = report.dimensions[0]
    assert plots.relative_value(dim, ax=scatter) is scatter
    line = scatter.lines[0]
    assert list(line.get_xdata()) == [1, 2, 2.5, 3]
    assert list(line.get_ydata()) == pytest.approx([p.fitted_y for p in sorted(dim.points, key=lambda p: p.x)])
    assert plots.peer_multiples(report, "ev_ebitda", ax=dots) is dots
    assert dots.get_yticklabels()[-1].get_text() == "C · n/a"
    assert list(dots.lines[0].get_xdata()) == [11.0, 11.0]
    with pytest.raises(ValueError, match="No company"):
        plots.peer_multiples(report, "pe", ax=dots)
    with pytest.raises(ValueError, match="No multiple"):
        plots.peer_multiples(report, "unknown", ax=dots)


def test_ecl_axes_name_the_result_currency() -> None:
    loan = sa.Exposure(id="Term", currency="EUR", ead=1000, lgd=0.45, eir=0.06, remaining_maturity_years=1)
    result = sa.compute_ecl_weighted(
        loan, [sa.EclScenario(id="Base", weight="1", pd_schedule=[(0, 0), (1, 0.02)])], "stage1"
    )
    profile, summary = Figure().subplots(1, 2)
    assert plots.ecl_profile(result, ax=profile).get_ylabel() == "Bucket ECL (EUR)"
    assert plots.ecl_scenarios(result, ax=summary).get_ylabel() == "Loss (EUR)"
