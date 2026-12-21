"""Check date, currency and sign conventions against native margin results."""

from __future__ import annotations

import json

from matplotlib.backends.backend_agg import FigureCanvasAgg
from matplotlib.figure import Figure
import numpy as np
import pytest

from finstack_quant import margin, portfolio
from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
from finstack_quant.reporting import plots


def _exposure() -> margin.ExposureProfile:
    data = json.loads(margin.schema.get("exposure_profile.schema.json"))["examples"][0]
    return margin.ExposureProfile.from_json(json.dumps(data))


def _xva(profile: margin.ExposureProfile, *, funded: bool) -> margin.XvaResult:
    discount = DiscountCurve.flat("USD", profile.as_of, 0.03, "act_365f")
    credit = HazardCurve.flat("Dealer", profile.as_of, 0.02, 0.4, "act_365f")
    if not funded:
        return margin.compute_cva(profile, credit, discount, 0.4)
    im = margin.ImProfile(
        as_of=profile.as_of,
        currency=profile.currency,
        netting_set=margin.NettingSetId.bilateral("Dealer", "CSA"),
        source_id="test",
        dates=profile.dates,
        im_values=[52_000, 41_000, 0],
    )
    funding = margin.FundingConfig(50, 30, im_profile=im, margin_funding_spread=margin.MarginFundingSpread.flat(50))
    return margin.compute_bilateral_xva(profile, credit, credit, discount, 0.4, 0.4, funding)


def test_profiles_retain_exposure_clock_ene_magnitude_and_im_currency() -> None:
    profile = _exposure()
    result = _xva(profile, funded=True)
    fig = Figure(figsize=(12, 4))
    exposure, effective, posted = fig.subplots(1, 3)
    assert plots.exposure_profile(profile, ax=exposure) is exposure
    assert exposure.get_ylabel() == profile.currency
    for line, path in zip(exposure.lines, (profile.epe, profile.ene, profile.mtm_values), strict=True):
        np.testing.assert_array_equal(line.get_xdata(), profile.times)
        np.testing.assert_array_equal(line.get_ydata(), path)
    assert plots.effective_exposure(result, unit="USD", ax=effective) is effective
    np.testing.assert_array_equal(effective.lines[1].get_ydata(), [v for _, v in result.effective_epe_profile])
    assert effective.lines[2].get_ydata()[0] == result.effective_epe
    im = result.mva_detail.im_profile
    assert plots.im_profile(im, ax=posted) is posted
    np.testing.assert_array_equal(posted.lines[0].get_xdata(), im.times)
    np.testing.assert_array_equal(posted.lines[0].get_ydata(), im.im_values)
    FigureCanvasAgg(fig).draw()


def test_adjustment_waterfall_converts_dva_to_cost_but_buckets_show_native_benefit() -> None:
    result = _xva(_exposure(), funded=True)
    ax = plots.xva_breakdown(result, unit="USD", ax=Figure().subplots())
    expected = [result.cva, -result.dva, result.fva, result.mva, result.total_xva]
    np.testing.assert_allclose([bar.get_height() for bar in ax.patches], expected)
    for leg, rows in [
        ("cva", result.cva_rows),
        ("dva", result.dva_rows),
        ("fva", result.fva_rows),
        ("mva", result.mva_detail.intervals),
    ]:
        bucket = plots.xva_buckets(result, leg=leg, unit="USD", ax=Figure().subplots())
        assert [bar.get_height() for bar in bucket.patches] == [r["contribution"] for r in rows]
    with pytest.raises(ValueError, match="currency"):
        plots.xva_buckets(result, leg="mva", unit="EUR", ax=ax)


def test_uncomputed_xva_legs_are_omitted_and_missing_buckets_never_draw_zero() -> None:
    result = _xva(_exposure(), funded=False)
    ax = plots.xva_breakdown(result, unit="USD", ax=Figure().subplots())
    assert [tick.get_text() for tick in ax.get_xticklabels()] == ["CVA", "Total XVA"]
    for leg in ("dva", "fva", "mva", "unknown"):
        with pytest.raises(ValueError, match=r"unavailable|Select"):
            plots.xva_buckets(result, leg=leg, unit="USD", ax=ax)


def test_vm_dates_and_posting_direction_follow_actual_call_schedule() -> None:
    vm = margin.VmCalculator(margin.CsaSpec.usd_regulatory("USD-OIS"))
    calls = vm.generate_margin_calls([("2024-06-17", 1e6), ("2024-06-18", 4e5)], 0.0)
    ax = plots.vm_calls(calls, ax=Figure().subplots())
    assert [tick.get_text() for tick in ax.get_xticklabels()] == calls.to_dict()["settlement_date"]
    assert [bar.get_height() for bar in ax.patches] == [-1e6, 6e5]
    assert "USD" in ax.get_ylabel()
    with pytest.raises(ValueError, match="nonempty"):
        plots.vm_calls(vm.generate_margin_calls([("2024-06-17", 1)], 0.0), ax=ax)


def test_simm_bars_retain_methodology_breakdown_without_adding_them() -> None:
    sensitivities = margin.SimmSensitivities("USD")
    sensitivities.add_ir_delta("USD", "5Y", 25_000)
    sensitivities.add_fx_delta("EUR", 15_000)
    result = margin.SimmCalculator("v2_6").calculate_from_sensitivities(sensitivities, "USD", "2025-01-15")
    ax = plots.im_breakdown(result, ax=Figure().subplots())
    assert [bar.get_width() for bar in ax.patches] == sorted(
        result.breakdown_amount(k).amount for k in result.breakdown_keys()
    )
    assert str(result.amount.currency) == ax.get_xlabel()


def test_margin_across_sets_marks_partial_results_and_retains_vm_collections() -> None:
    data = json.loads(portfolio.schema.get("portfolio_margin_result.schema.json"))["examples"][0]
    row = data["netting_sets"][0]
    row["degraded_position_ids"] = ["unsupported"]
    row["variation_margin"]["amount"] = "-1250000"
    row["total_margin"]["amount"] = "2500000"
    data["total_margin"] = row["total_margin"]
    data["total_variation_margin"] = row["variation_margin"]
    result = portfolio.PortfolioMarginResult.from_json(json.dumps(data))
    ax = plots.margin_by_netting_set(result, ax=Figure().subplots())
    assert "partial" in ax.get_yticklabels()[0].get_text()
    assert ax.containers[1][0].get_width() == -1250000
    empty = portfolio.Portfolio.builder("book", "USD", "2025-01-01").build()
    with pytest.raises(ValueError, match="no netting sets"):
        plots.margin_by_netting_set(portfolio.portfolio_margin(empty, MarketContext(), "2025-01-01"), ax=ax)


def test_frtb_marks_the_engine_selection_and_preserves_sparse_charges() -> None:
    book = margin.FrtbSensitivities("USD")
    book.add_girr_delta("USD", "USD-OIS", "5Y", 5000)
    book.add_girr_vega("USD", "1Y", "5Y", 1000)
    book.add_fx_delta("EUR", "USD", 1500)
    book.add_rrao_position("Exotic", 100000, is_exotic=True)
    result = margin.FrtbSbaEngine(scenarios=["high"]).calculate(book)
    fig = Figure()
    scenarios, classes = fig.subplots(2)
    assert plots.frtb_scenarios(result, unit="USD", ax=scenarios) is scenarios
    assert len(scenarios.patches) == 2
    assert scenarios.patches[0].get_height() == result.scenario_charges["high"] < result.total
    assert scenarios.patches[1].get_height() == result.total
    assert "binding" in scenarios.get_xticklabels()[0].get_text()
    assert plots.frtb_charges(result, unit="USD", ax=classes) is classes
    delta, vega, extras = classes.containers
    assert sorted(bar.get_width() for bar in delta) == sorted(result.delta_by_risk_class.values())
    assert [bar.get_width() for bar in vega] == list(result.vega_by_risk_class.values())
    assert [bar.get_width() for bar in extras] == [result.drc, result.rrao]
    FigureCanvasAgg(fig).draw()


@pytest.mark.parametrize("with_default_risk", [False, True])
def test_frtb_without_sensitivities_displays_actual_capital(with_default_risk: bool) -> None:
    book = margin.FrtbSensitivities("USD")
    book.add_rrao_position("EXOTIC", 1_000_000, is_exotic=True)
    if with_default_risk:
        book.add_drc_position(
            margin.DrcPosition(
                issuer="Issuer",
                jtd_amount=300_000,
                rating_bucket=3,
                sector="corporate",
                seniority="senior_unsecured",
                maturity_years=2.0,
            )
        )
    result = margin.FrtbSbaEngine().calculate(book)
    assert result.rrao == 10_000
    assert (result.drc > 0) == with_default_risk
    fig = Figure(figsize=(12, 4))
    left, right = fig.subplots(1, 2)
    plots.frtb_scenarios(result, unit="USD", ax=left)
    plots.frtb_charges(result, unit="USD", ax=right)
    assert [bar.get_height() for bar in left.patches] == [0, 0, 0, result.total]
    assert f"DRC {result.drc:z,.2f}" in left.get_xlabel()
    assert "RRAO 10,000.00" in left.get_xlabel()
    assert [tick.get_text() for tick in right.get_yticklabels()] == ["DRC", "RRAO"]
    assert [bar.get_width() for bar in right.patches] == [result.drc, result.rrao]
    assert f"Total {result.total:,.2f}" in right.get_xlabel()
    FigureCanvasAgg(fig).draw()


def test_saccr_distinguishes_addons_from_ead_and_rejects_an_empty_book() -> None:
    data = json.loads(margin.schema.get("ead_result.schema.json"))["examples"][0]
    result = margin.EadResult.from_json(json.dumps(data))
    ax = plots.saccr_addons(result, unit="USD", ax=Figure().subplots())
    assert ax.patches[0].get_width() == result.add_on_by_asset_class["interest_rate"]
    assert "EAD" in ax.get_title()
    config = margin.SaCcrNettingSetConfig.unmargined(margin.NettingSetId.bilateral("CPTY", "CSA"), 0.0, "2025-01-15")
    with pytest.raises(ValueError, match="No components"):
        plots.saccr_addons(margin.SaCcrEngine().calculate_ead([], config), unit="USD", ax=ax)


def test_dense_exposure_grids_draw_plain_lines_with_the_legend_outside() -> None:
    profile = _exposure()
    sparse = plots.exposure_profile(profile, ax=Figure().subplots())
    assert sparse.lines[0].get_marker() == "o"
    assert sparse.get_legend().get_bbox_to_anchor() is not None
    plain = plots.exposure_profile(profile, markers=False, legend_loc="upper right", ax=Figure().subplots())
    assert [line.get_marker() for line in plain.lines] == ["None", "None", "None"]
    effective = plots.effective_exposure(_xva(profile, funded=False), unit="USD", ax=Figure().subplots())
    assert effective.lines[1].get_zorder() < effective.lines[2].get_zorder()
