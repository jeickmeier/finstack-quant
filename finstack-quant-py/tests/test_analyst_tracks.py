"""Native economic checks for the two independent analyst track fixtures."""

from __future__ import annotations

from datetime import date
import importlib
import json
import math
from pathlib import Path
from types import ModuleType

import pytest

from finstack_quant.core.market_data import DiscountCurve
from finstack_quant.models.correlation import CorrelatedBernoulli
from finstack_quant.portfolio import value_portfolio
from finstack_quant.valuations.instruments import FutureOptionTerms, price_instrument, tranche_metrics


@pytest.fixture(scope="module")
def tracks() -> ModuleType:
    with pytest.MonkeyPatch.context() as patch:
        patch.syspath_prepend(str(Path(__file__).parents[1] / "examples" / "notebooks"))
        return importlib.import_module("_shared.analyst_tracks")


def test_tracks_are_independent_fresh_native_books(tracks: ModuleType) -> None:
    base_ids = ("USD-CORP", "EUR-GOVT", "USD-CASH", "EUR-CASH", "USD-PAYER-IRS", "SPX-CALL", "ACME-CDS")
    common_ids = (*base_ids, "BORROWER-TL")
    credit_ids = (*common_ids, "ANALYST-PIK-CALLABLE", "ANALYST-REVOLVER", "CDX-PAYER", "ANALYST-CONVERT")
    vol_ids = (*base_ids, "UST-FUTURE", "SPX-VARIANCE", "WTI-BRENT-SPREAD")
    vol_capstone_ids = (*common_ids, "UST-FUTURE", "SPX-VARIANCE", "WTI-BRENT-SPREAD")

    books = {
        "base": tracks.common.build_book("base"),
        "common": tracks.common.build_book("common"),
        "credit": tracks.build_book("credit"),
        "vol": tracks.build_book("vol"),
        "vol_capstone": tracks.build_book("vol", core_stage="common"),
    }
    expected_ids = {
        "base": base_ids,
        "common": common_ids,
        "credit": credit_ids,
        "vol": vol_ids,
        "vol_capstone": vol_capstone_ids,
    }
    positions = {name: json.loads(book.to_json())["positions"] for name, book in books.items()}

    assert {name: tuple(book.position_ids) for name, book in books.items()} == expected_ids
    assert positions["vol"][: len(base_ids)] == positions["base"]
    assert positions["credit"][: len(common_ids)] == positions["common"]
    assert positions["vol_capstone"][: len(common_ids)] == positions["common"]
    assert "BORROWER-TL" not in vol_ids
    assert not set(tracks.credit_extension()).intersection(vol_ids)
    assert not set(tracks.vol_extension()).intersection(credit_ids)
    assert "structured_credit" not in set(books["credit"].positions_table().to_pandas().instrument_type)

    for stage in tracks.TRACKS:
        book, market = tracks.build_book(stage), tracks.build_market(stage)
        value = value_portfolio(book, market, metrics=[])
        assert tuple(book.position_ids) == (credit_ids if stage == "credit" else vol_ids)
        assert math.isfinite(value.total_value)
        assert value.total_value > 0
        assert tuple(value.position_values) == expected_ids[stage]
        assert value.degraded_positions == []
        assert value.by_entity["FUND"].amount == pytest.approx(value.total_value, abs=0.01)
    capstone_book = tracks.build_book("vol", core_stage="common")
    capstone_market = tracks.build_market("vol", core_stage="common")
    assert tuple(capstone_book.position_ids) == vol_capstone_ids
    assert capstone_market.get_price_curve("WTI-FORWARD").id == "WTI-FORWARD"
    assert tracks._resolve_core_stage("credit", None) == "common"
    assert tracks._resolve_core_stage("vol", None) == "base"
    assert tracks._resolve_core_stage("vol", "common") == "common"


def test_track_core_stage_rejects_inconsistent_inputs(tracks: ModuleType) -> None:
    with pytest.raises(ValueError, match="credit track requires core_stage='common'"):
        tracks.build_book("credit", core_stage="base")
    with pytest.raises(ValueError, match="core_stage must be one of"):
        tracks.build_book("vol", core_stage="foundations")


def test_structured_helpers_use_the_base_stage(tracks: ModuleType) -> None:
    inputs = tracks.structured_index_inputs()
    market = tracks.build_structured_market()
    tranche = price_instrument(inputs["CDX-0-3"], market, tracks.AS_OF, model="hazard_rate")

    assert sorted(inputs) == ["ANALYST-CDX", "CDX-0-3"]
    assert inputs["CDX-0-3"].detach_pct == 3.0
    assert market.to_json() == tracks.build_structured_market(core_stage="base").to_json()
    with pytest.raises(ValueError, match="core_stage must be one of"):
        tracks.build_structured_market(core_stage="foundations")
    assert market.get_credit_index("CDX-INDEX-DATA").num_constituents == 125
    assert market.get_base_correlation("CDX-BASE-CORR").get_correlation(3.0) == pytest.approx(0.25)
    assert math.isfinite(tranche.value.amount)


def test_real_clo_one_payment_cash_conservation_and_separate_bbb(tracks: ModuleType) -> None:
    deal = tracks.clo_deal(one_period=True)
    assets = deal.pool.assets
    assert len(assets) == 5
    assert [asset.balance.amount for asset in assets] == [20_000_000.0] * 5
    market = tracks.build_market("credit")
    # Offline 90/360 waterfall, USD 102m total proceeds. T+2 deposit bootstrap
    # at 5.25% and 5.20% with log-linear discount factors gives DF 0.9871607637222581.
    receipts = {
        "AAA": (80_800_000, 79_762_589.70875846),
        "BBB": (15_225_000, 15_029_522.62767138),
        "EQUITY": (5_975_000, 5_898_285.563240493),
    }
    tranches = deal.run_simulation(market, tracks.AS_OF).tranches
    assert tranches.keys() == receipts.keys()
    for iid, (cash, pv) in receipts.items():
        (payment,) = tranches[iid].cashflows
        assert payment[0] == date(2025, 4, 15)
        assert payment[1].amount == pytest.approx(cash, abs=0.01)
        assert tranche_metrics(deal, iid, market, tracks.AS_OF).pv == pytest.approx(pv, abs=0.01)
    assert price_instrument(deal, market, tracks.AS_OF).price == pytest.approx(100_690_397.89967033, abs=0.01)
    holding = tracks.clo_bbb_holding()
    assert holding["tranche_id"] == "BBB"
    assert holding["quantity"] == 1


def test_oc_breach_changes_priority_and_does_not_invent_a_bbb_instrument(tracks: ModuleType) -> None:
    market = tracks.build_market("credit")
    base, breach = tracks.clo_deal(), tracks.clo_deal(oc_trigger=1.30)
    metrics = [
        {iid: tranche_metrics(payload, iid, market, tracks.AS_OF) for iid in ("AAA", "BBB", "EQUITY")}
        for payload in (base, breach)
    ]
    assert metrics[1]["AAA"].wal < metrics[0]["AAA"].wal
    assert metrics[1]["BBB"].pv < metrics[0]["BBB"].pv
    assert all(result.pv > 0 for group in metrics for result in group.values())


def test_index_payer_front_end_protection(tracks: ModuleType) -> None:
    market = tracks.build_market("credit")
    payer = tracks.credit_index_inputs()["CDX-PAYER"]
    knockout = payer.to_builder().knockout(True).build()
    nonko = price_instrument(payer, market, tracks.AS_OF, model="cds_spread_quadrature").value.amount
    ko = price_instrument(knockout, market, tracks.AS_OF, model="cds_spread_quadrature").value.amount
    assert nonko > ko > 0


def test_wrong_way_risk_keeps_marginal_utilization_fixed() -> None:
    # High utilization and default retain the same marginals; only dependence changes.
    independent, dependent = (CorrelatedBernoulli(0.25, 0.10, rho) for rho in (0.0, 0.3))
    for distribution in (independent, dependent):
        assert distribution.p1 == 0.25
        assert distribution.p2 == 0.10
    # Bernoulli joint table with Pearson correlations 0 and 0.3.
    assert independent.conditional_p1_given_x2() == pytest.approx(0.25)
    assert dependent.conditional_p1_given_x2() == pytest.approx(0.6397114317029974)


def test_future_delivery_choice_switches_and_american_value_is_not_lower(tracks: ModuleType) -> None:
    inputs = tracks.futures_inputs()
    for rate, cheaper, dearer in (
        (0.04, "UST-DELIVERABLE-A", "UST-DELIVERABLE-B"),
        (0.055, "UST-DELIVERABLE-B", "UST-DELIVERABLE-A"),
    ):
        market = tracks.build_market("vol")
        market.insert(
            DiscountCurve.from_zero_rates(
                "USD-TREASURY",
                tracks.AS_OF,
                [(1.0, rate), (5.0, rate), (10.0, rate), (20.0, rate)],
                compounding="continuous",
                day_count="act_365f",
                interp="monotone_convex",
                extrapolation="extend",
            )
        )
        prices = {}
        for iid in ("UST-DELIVERABLE-A", "UST-DELIVERABLE-B"):
            future = inputs["UST-FUTURE"].to_builder().ctd_bond_id(iid).ctd_bond(inputs[iid]).build()
            result = price_instrument(
                future,
                market,
                tracks.AS_OF,
                model="bond_future_clean_price_proxy",
                metrics=["futures_price"],
            )
            assert result.metric_units()["futures_price"] == "price_points"
            prices[iid] = result.metrics["futures_price"]
        assert prices[cheaper] < prices[dearer]
    option = inputs["SPX-FUTURE-CALL"]
    market = tracks.build_market("vol")
    european = price_instrument(option, market, tracks.AS_OF).value.amount
    american_terms = FutureOptionTerms(**{**option.to_dict()["terms"], "exercise_style": "american"})
    american_option = option.to_builder().terms(american_terms).build()
    american = price_instrument(american_option, market, tracks.AS_OF).value.amount
    assert american >= european > 0


def test_variance_units_ohlc_and_kirk_reference(tracks: ModuleType) -> None:
    market = tracks.build_market("vol")
    variance = price_instrument(
        tracks.variance_inputs()["SPX-VARIANCE"],
        market,
        tracks.AS_OF,
        metrics=["variance_expected", "variance_realized"],
    )
    assert variance.metrics["variance_realized"] == 0.0
    # Independent 121-strike Black log-strip quadrature with a 1Y OIS
    # discount factor of 0.9508213230032266 and USD 1m per unit variance.
    assert variance.metrics["variance_expected"] == pytest.approx(0.040449053377777884, abs=1e-12)
    assert variance.value.amount == pytest.approx(426.9695267578346, abs=0.01)
    observations = tracks.ohlc_observations()
    assert all(
        [day for day, _ in rows] == [day for day, _ in observations["SPX-CLOSE"]] for rows in observations.values()
    )
    spread = tracks.commodity_inputs()["WTI-BRENT-SPREAD"]
    kirk = price_instrument(spread, market, tracks.AS_OF, model="black76").value.amount
    # Offline Kirk reference for 243 days, WTI 73.3369863, Brent 76.3369863,
    # strike -3, effective volatility 0.16218474738912492 and DF 0.9667695241959078.
    assert kirk == pytest.approx(37_402.96180519119, abs=0.01)
