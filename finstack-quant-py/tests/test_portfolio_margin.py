"""Portfolio margin aggregation binding.

Covers the typed surface over the Rust ``margin::portfolio_margin``:
the ``portfolio_margin`` function, the ``PortfolioMarginResult`` and
``NettingSetMargin`` getters, and their JSON, pickle and DataFrame exits.
"""

from __future__ import annotations

from datetime import date
import json
import pickle
from typing import Any

import pandas as pd
import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, FxMatrix, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.margin import CsaSpec, ImMethodology, NettingSetId
from finstack_quant.portfolio import (
    CsrQuoteClassification,
    CsrQuoteSource,
    GirrQuoteTarget,
    NettingSetMargin,
    Portfolio,
    PortfolioFrtbConfig,
    PortfolioMarginResult,
    portfolio_frtb_sensitivities,
    portfolio_margin,
)
from finstack_quant.valuations.instruments import InterestRateSwap

AS_OF = "2025-01-15"

NETTING_SET_COLUMNS = [
    "netting_set_id",
    "csa_id",
    "is_cleared",
    "initial_margin",
    "variation_margin",
    "total_margin",
    "currency",
    "position_count",
    "im_methodology",
    "is_approximate",
    "is_partial",
]


def _usd(amount: str) -> dict[str, str]:
    return {"amount": amount, "currency": "USD"}


def _netting_set_doc(
    netting_set_id: dict[str, str],
    csa_id: str | None,
    initial: str,
    variation: str,
    total: str,
    positions: int,
    methodology: str,
) -> dict[str, object]:
    return {
        "netting_set_id": netting_set_id,
        "csa_id": csa_id,
        "as_of": AS_OF,
        "initial_margin": _usd(initial),
        "variation_margin": _usd(variation),
        "total_margin": _usd(total),
        "position_count": positions,
        "im_methodology": methodology,
        "is_approximate": False,
        "sensitivities": None,
        "im_breakdown": {},
    }


def _result_doc() -> dict[str, object]:
    """Two netting sets; the cleared one collects VM, so it adds no VM to its total."""
    bilateral = _netting_set_doc(
        {"kind": "bilateral", "counterparty_id": "BANK_A", "csa_id": "CSA_01"},
        None,
        "100",
        "25",
        "125",
        2,
        "schedule",
    )
    cleared = _netting_set_doc({"kind": "cleared", "ccp_id": "LCH"}, None, "40", "-10", "40", 3, "clearing_house")
    return {
        "as_of": AS_OF,
        "base_currency": "USD",
        "total_initial_margin": _usd("140"),
        "by_csa": {},
        "total_required_im_collateral": _usd("0"),
        "total_im_transfer": _usd("0"),
        "total_segregated_im": _usd("0"),
        "total_variation_margin": _usd("15"),
        "total_margin": _usd("165"),
        "netting_sets": [cleared, bilateral],
        "total_positions": 5,
        "positions_without_margin": 1,
        "degraded_positions": [{"position_id": "POS-X", "message": "no sensitivities"}],
    }


def _unmargined_portfolio() -> Portfolio:
    """One deposit; deposits carry no margin specification."""
    return Portfolio.from_json(
        json.dumps({
            "id": "MARGIN-BOOK",
            "as_of": AS_OF,
            "base_currency": "USD",
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [
                {
                    "position_id": "USD-POS",
                    "entity_id": "FUND",
                    "instrument_id": "USD-DEP",
                    "instrument_spec": {
                        "type": "deposit",
                        "spec": {
                            "id": "USD-DEP",
                            "notional": {"amount": "1000000", "currency": "USD"},
                            "start_date": AS_OF,
                            "maturity": "2025-07-15",
                            "day_count": "act_360",
                            "business_day_convention": "modified_following",
                            "fixed_rate": "0.04",
                            "discount_curve_id": "USD-OIS",
                            "attributes": {},
                        },
                    },
                    "quantity": 1.0,
                    "unit": "units",
                }
            ],
        })
    )


def _market() -> MarketContext:
    context = MarketContext()
    context.insert(
        DiscountCurve(
            "USD-OIS",
            date.fromisoformat(AS_OF),
            [(0.0, 1.0), (0.5, 0.98), (1.0, 0.95)],
            day_count="act_365f",
            interp="monotone_convex",
            extrapolation="extend",
        )
    )
    return context


def test_calculate_on_an_unmargined_portfolio_reports_no_netting_sets() -> None:
    portfolio = _unmargined_portfolio()
    result = portfolio_margin(portfolio, _market(), AS_OF)

    assert isinstance(result, PortfolioMarginResult)
    assert result.as_of == date.fromisoformat(AS_OF)
    assert result.base_currency == "USD"
    assert result.by_netting_set == {}
    assert result.by_csa == {}
    assert result.total_positions == 0
    assert result.positions_without_margin == 1
    assert result.degraded_positions == []
    for total in (
        result.total_initial_margin,
        result.total_variation_margin,
        result.total_margin,
        result.total_required_im_collateral,
        result.total_im_transfer,
        result.total_segregated_im,
    ):
        assert isinstance(total, Money)
        assert total.amount == 0.0

    frame = result.to_pandas()
    assert isinstance(frame, pd.DataFrame)
    assert list(frame.columns) == NETTING_SET_COLUMNS
    assert len(frame) == 0

    # A repeated run is identical, and accepts a date object and a market loaded from JSON.
    again = portfolio_margin(
        portfolio,
        MarketContext.from_json(_market().to_json()),
        date.fromisoformat(AS_OF),
        current_im_collateral={},
    )
    assert again.to_json() == result.to_json()
    # Market JSON text is not a market: it goes through the loader.
    with pytest.raises(TypeError, match="MarketContext"):
        portfolio_margin(portfolio, _market().to_json(), date.fromisoformat(AS_OF), current_im_collateral={})


def test_calculate_rejects_collateral_for_an_unknown_csa() -> None:
    portfolio = _unmargined_portfolio()
    with pytest.raises(ValueError, match="Unknown IM collateral CSA"):
        portfolio_margin(portfolio, _market(), AS_OF, current_im_collateral={"NO-SUCH-CSA": Money(1.0, "USD")})
    with pytest.raises(TypeError):
        portfolio_margin(portfolio, _market(), 20250115)


def test_result_getters_reconcile_with_netting_set_rows() -> None:
    result = PortfolioMarginResult.from_json(json.dumps(_result_doc()))

    by_netting_set = result.by_netting_set
    bilateral_id = NettingSetId.bilateral("BANK_A", "CSA_01")
    cleared_id = NettingSetId.cleared("LCH")
    # Ascending identifier-string order, independent of the input order.
    assert list(by_netting_set) == [bilateral_id, cleared_id]
    bilateral = by_netting_set[bilateral_id]
    cleared = by_netting_set[cleared_id]
    assert isinstance(bilateral, NettingSetMargin)
    assert bilateral.netting_set_id == bilateral_id
    assert not bilateral.is_cleared
    assert cleared.is_cleared
    assert bilateral.im_methodology == ImMethodology.SCHEDULE
    assert cleared.im_methodology == ImMethodology.CLEARING_HOUSE
    assert bilateral.as_of == date.fromisoformat(AS_OF)
    assert bilateral.csa_id is None
    assert bilateral.sensitivities is None
    assert bilateral.im_breakdown == {}
    assert bilateral.is_approximate is False
    assert (bilateral.position_count, cleared.position_count) == (2, 3)

    # Compare the typed getters to the two authored rows and stated portfolio totals.
    assert bilateral.initial_margin == Money(100, "USD")
    assert bilateral.variation_margin == Money(25, "USD")
    assert bilateral.total_margin == Money(125, "USD")
    assert cleared.initial_margin == Money(40, "USD")
    assert cleared.variation_margin == Money(-10, "USD")
    assert cleared.total_margin == Money(40, "USD")
    assert result.total_initial_margin == Money(140, "USD")
    assert result.total_variation_margin == Money(15, "USD")
    assert result.total_margin == Money(165, "USD")
    assert result.total_positions == 5
    assert result.positions_without_margin == 1
    assert result.degraded_positions == [("POS-X", "no sensitivities")]

    frame = result.to_pandas()
    assert list(frame.columns) == NETTING_SET_COLUMNS
    assert list(frame["netting_set_id"]) == ["BANK_A:CSA_01", "CCP:LCH"]
    assert list(frame["is_cleared"]) == [False, True]
    assert list(frame["im_methodology"]) == ["schedule", "clearing_house"]
    assert list(frame["currency"]) == ["USD", "USD"]
    assert list(frame["initial_margin"]) == [100, 40]
    assert list(frame["variation_margin"]) == [25, -10]
    assert list(frame["total_margin"]) == [125, 40]
    assert list(frame["position_count"]) == [2, 3]

    breakdown = bilateral.to_pandas()
    assert list(breakdown.columns) == ["netting_set_id", "risk_class", "initial_margin", "currency"]
    assert len(breakdown) == 0


def test_results_round_trip_through_json_and_pickle() -> None:
    result = PortfolioMarginResult.from_json(json.dumps(_result_doc()))
    assert PortfolioMarginResult.from_json(result.to_json()).to_json() == result.to_json()
    assert pickle.loads(pickle.dumps(result)).to_json() == result.to_json()  # noqa: S301
    # Canonical order on the wire is ascending identifier, whatever the input order.
    assert [ns["netting_set_id"]["kind"] for ns in json.loads(result.to_json())["netting_sets"]] == [
        "bilateral",
        "cleared",
    ]

    margin = next(iter(result.by_netting_set.values()))
    assert NettingSetMargin.from_json(margin.to_json()).to_json() == margin.to_json()
    assert pickle.loads(pickle.dumps(margin)).to_json() == margin.to_json()  # noqa: S301
    assert "BANK_A:CSA_01" in repr(margin)
    assert "netting_sets=2" in repr(result)


def test_inconsistent_totals_are_rejected() -> None:
    doc = _result_doc()
    doc["total_initial_margin"] = _usd("999")
    with pytest.raises(ValueError, match="totals do not equal netting-set sums"):
        PortfolioMarginResult.from_json(json.dumps(doc))


def test_frtb_wire_roundtrip_preserves_nested_types_and_quote_coordinates() -> None:
    """Reconstruct admitted quote sources and computed risk evidence as typed values."""
    target = GirrQuoteTarget(
        risk_currency="USD",
        risk_curve_id="USD-OIS",
        vertex="1Y",
        source={"kind": "discount", "curve_id": "USD-OIS"},
        quote={"quote_id": "USD-OIS-1Y", "pillar_date": "2026-01-05"},
    )
    classification = CsrQuoteClassification(
        issuer="CORP", currency="USD", seniority="senior", bucket=5, source_id="issuer-review", as_of=AS_OF
    )
    source = CsrQuoteSource(
        curve_id="CORP-HAZARD",
        classification=classification,
        vertices={"1Y": {"quote_id": "CORP-1Y", "pillar_date": "2026-01-05"}},
    )
    authored = PortfolioFrtbConfig(girr_targets=[target], csr_sources=[source])
    book = Portfolio.builder("empty-frtb", "USD", AS_OF).build()
    report = portfolio_frtb_sensitivities(
        book, MarketContext(), FinstackConfig(), PortfolioFrtbConfig(girr_targets=[], csr_sources=[])
    )

    for value in (target, classification, source, authored, report, report.girr, report.csr):
        wire = json.loads(value.to_json())
        decoded = type(value).from_json(value.to_json())
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(decoded) is type(restored) is type(value)
        assert json.loads(decoded.to_json()) == wire
        assert json.loads(restored.to_json()) == wire

    assert target.risk_currency == "USD"
    assert target.risk_curve_id == "USD-OIS"
    assert target.vertex == "1Y"
    assert target.source == {"kind": "discount", "curve_id": "USD-OIS"}
    assert target.quote == {"quote_id": "USD-OIS-1Y", "pillar_date": "2026-01-05"}

    assert classification.issuer == "CORP"
    assert classification.currency == "USD"
    assert classification.seniority == "senior"
    assert classification.bucket == 5
    assert classification.source_id == "issuer-review"
    assert classification.as_of == date.fromisoformat(AS_OF)

    assert source.curve_id == "CORP-HAZARD"
    assert source.classification.to_json() == classification.to_json()
    assert source.vertices == {"1Y": {"quote_id": "CORP-1Y", "pillar_date": "2026-01-05"}}

    assert len(authored.girr_targets) == 1
    assert authored.girr_targets[0].to_json() == target.to_json()
    assert len(authored.csr_sources) == 1
    assert authored.csr_sources[0].to_json() == source.to_json()

    expected_cols = report.sensitivities.to_arrow().column_names()
    for delta in (report.girr, report.csr):
        assert delta.portfolio_id == "empty-frtb"
        assert isinstance(delta.market_hash, str)
        assert len(delta.market_hash) > 0
        assert isinstance(delta.pricing_hash, str)
        assert len(delta.pricing_hash) > 0
        assert delta.quote_risk == []
    assert report.csr.sources == []
    for tabular in (report, report.girr, report.csr):
        assert tabular.to_arrow().column_names() == expected_cols
        assert list(tabular.to_pandas().columns) == expected_cols
        assert tabular.to_polars().columns == expected_cols
        assert tabular.to_pyarrow().column_names == expected_cols


# A margined position, priced and converted to base


SWAP_AS_OF = "2023-12-01"  # before the example swap's first fixing, so no fixings are needed


def _margined_swap_envelope() -> dict[str, Any]:
    """The 10M USD pay-fixed example swap under the USD regulatory CSA, VM only.

    The CSA makes no IM election: SIMM refuses a non-USD base, and this book's
    base is EUR.
    """
    csa = json.loads(CsaSpec.usd_regulatory("USD-OIS").to_json())
    csa["im_params"] = None
    payload = json.loads(InterestRateSwap.example().to_json())
    payload["instrument"]["spec"]["margin_spec"] = {
        "csa": csa,
        "clearing_status": "bilateral",
        "counterparty_id": "BANK_A",
    }
    return payload


def _swap_market(*, with_fx: bool = True) -> MarketContext:
    as_of = date.fromisoformat(SWAP_AS_OF)
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    market.insert(ForwardCurve.flat("USD-SOFR-3M", as_of, 0.06, "act_360"))
    if with_fx:
        fx = FxMatrix(None)
        fx.set_quotes([("EUR", "USD", 1.25)])
        market.insert_fx(fx)
    return market


def _eur_book(quantity: float) -> Portfolio:
    swap = _margined_swap_envelope()["instrument"]
    return Portfolio.from_json(
        json.dumps({
            "id": "MARGINED",
            "as_of": SWAP_AS_OF,
            "base_currency": "EUR",
            "entities": {"FUND": {"id": "FUND"}},
            "positions": [
                {
                    "position_id": "IRS",
                    "entity_id": "FUND",
                    "instrument_id": swap["spec"]["id"],
                    "instrument_spec": swap,
                    "quantity": quantity,
                    "unit": "units",
                }
            ],
        })
    )


@pytest.mark.parametrize(("quantity", "expected_vm_eur"), [(1.0, -776_000.0), (2.0, -1_552_000.0)])
def test_margined_position_scales_by_quantity_and_converts_to_base(quantity: float, expected_vm_eur: float) -> None:
    """Check the EUR calls against an independent schedule and CSA calculation.

    A QuantLib US settlement schedule places one swap inside the USD 960k to
    970k call band and two swaps inside USD 1.93m to 1.94m. Both exceed the
    USD 500k minimum transfer. Calls round up to USD 10k, collateral received
    is negative, and EUR/USD is 1.25.
    """
    result = portfolio_margin(_eur_book(quantity), _swap_market(), SWAP_AS_OF)

    assert result.degraded_positions == []
    assert result.positions_without_margin == 0
    assert result.total_positions == 1
    assert str(result.total_variation_margin.currency) == "EUR"
    assert result.total_variation_margin.amount == pytest.approx(expected_vm_eur, abs=1e-6)
    assert result.total_initial_margin.amount == 0.0


def test_margined_position_without_the_fx_rate_raises_key_error() -> None:
    """Converting the USD netting set into the EUR base needs EUR/USD."""
    with pytest.raises(KeyError, match=r"(?i)fx|EUR|USD"):
        portfolio_margin(_eur_book(1.0), _swap_market(with_fx=False), SWAP_AS_OF)
