"""Regression tests for Layer 4c Python bindings (rates, fixed income, and shared builders)."""

from __future__ import annotations

import datetime
import json

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AgencyCmo,
    AgencyMbsPassthrough,
    Bond,
    BondBreakevenLadder,
    BondBreakevenRow,
    BondFuture,
    CapFloor,
    ConvertibleBond,
    InterestRateFuture,
    InterestRateSwap,
    RevolvingCredit,
    Swaption,
    TermLoan,
    bond_breakeven_ladder,
)
from tests._bond_factory import make_fixed_bond


def test_h26_agency_cmo_and_mbs_plain_string_ids() -> None:
    cmo = AgencyCmo.example()
    assert isinstance(cmo.deal_name, str)
    edited_cmo = cmo.to_builder().deal_name("FNMA-TEST").build()
    assert edited_cmo.deal_name == "FNMA-TEST"

    mbs = AgencyMbsPassthrough.example()
    assert isinstance(mbs.pool_id, str)
    edited_mbs = mbs.to_builder().pool_id("POOL-TEST").build()
    assert edited_mbs.pool_id == "POOL-TEST"


def test_h28_bond_breakeven_ladder_wire_and_config() -> None:
    bond = Bond.example()
    market = MarketContext().insert(
        DiscountCurve(
            bond.discount_curve_id,
            bond.issue_date,
            [(0.0, 1.0), (10.0, 0.70)],
            interp="log_linear",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    cfg = {"target": "z_spread", "mode": "linear"}
    ladder_dict = bond_breakeven_ladder(bond, market, bond.issue_date, ["3M", "1Y"], cfg)
    ladder_json = bond_breakeven_ladder(bond, market, bond.issue_date, ["3M", "1Y"], json.loads(json.dumps(cfg)))
    with pytest.raises(ValueError, match="invalid breakeven config: invalid type: string"):
        bond_breakeven_ladder(bond, market, bond.issue_date, ["3M", "1Y"], json.dumps(cfg))

    assert ladder_dict.config == cfg
    assert ladder_json.config == cfg
    assert ladder_dict.to_json() == ladder_json.to_json()
    assert json.loads(BondBreakevenLadder.from_json(ladder_dict.to_json()).to_json()) == json.loads(
        ladder_dict.to_json()
    )
    assert "BondBreakevenLadder(" in repr(ladder_dict)

    reducer, args = ladder_dict.__reduce__()
    assert json.loads(reducer(*args).to_json()) == json.loads(ladder_dict.to_json())

    row = ladder_dict.rows[0]
    row_reducer, row_args = row.__reduce__()
    assert json.loads(row_reducer(*row_args).to_json()) == json.loads(row.to_json())
    assert json.loads(BondBreakevenRow.from_json(row.to_json()).to_json()) == json.loads(row.to_json())
    assert "BondBreakevenRow(" in repr(row)


def test_quoted_bond_breakeven_holds_its_implied_spread() -> None:
    """USD 1m 5% of January 2035 at 98.1 on a flat 4% curve, over one and twelve months.

    Reference: QuantLib payment dates and a bisection solve
    (.plans/notebook-analyst-remediation/o4-references/quoted_bond_breakeven.py).
    """
    as_of = datetime.date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    bond = (
        make_fixed_bond(
            "NOTE-2035",
            Money(1_000_000, "USD"),
            0.05,
            as_of,
            datetime.date(2035, 1, 15),
            "none",
            "USD-OIS",
        )
        .to_builder()
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": 98.1}})
        .build()
    )
    # VALUATIONS-BONDS-15 §2 & -19: quoted-bond carry holds valuation-origin
    # Periodic(2) OAS (120.199813 bp) on the rolled curve, while ZSpread shock
    # slope bumps in bond.quote_compounding (Periodic(2)) from base Z-spread.
    # Offline 60-digit Python Decimal references (breakeven_ladder.rs).
    for mode, expected in (
        ("linear", [5.711397562243, 73.182967850397]),
        ("iterative", [5.726711872564, 75.585518386661]),
    ):
        ladder = bond_breakeven_ladder(bond, market, as_of, ["1M", "12M"], {"target": "z_spread", "mode": mode})
        assert [row.breakeven_bp for row in ladder.rows] == pytest.approx(expected, abs=1e-5)
        assert [row.carry for row in ladder.rows] == pytest.approx([4321.106618535628, 51441.53748934493], abs=1e-3)


def test_h29_term_loan_builder_currency_accepts_currency_and_str() -> None:
    loan_from_ccy = TermLoan.example().to_builder().currency(Currency("USD")).build()
    loan_from_str = TermLoan.example().to_builder().currency("USD").build()
    assert loan_from_ccy.currency == "USD"
    assert loan_from_str.currency == "USD"


def test_h30_futures_expose_full_contract_getters() -> None:
    bf = BondFuture.example()
    assert isinstance(bf.delivery_start, datetime.date)
    assert bf.repo_day_count == "act_360"
    assert [entry["bond"].id for entry in bf.deliverable_basket] == ["91282CHT1", "91282CJJ1"]
    assert bf.to_builder().deliverable_basket(bf.deliverable_basket).build().to_json() == bf.to_json()
    assert isinstance(bf.discount_curve_id, str)
    assert bf.repo_curve_id is None or isinstance(bf.repo_curve_id, str)

    irf = InterestRateFuture.example()
    assert irf.fixing_date is None or isinstance(irf.fixing_date, datetime.date)
    assert irf.period_start is None or isinstance(irf.period_start, datetime.date)
    assert irf.period_end is None or isinstance(irf.period_end, datetime.date)
    assert irf.day_count is not None
    assert isinstance(irf.contract_specs, dict)
    assert isinstance(irf.discount_curve_id, str)
    assert isinstance(irf.forward_curve_id, str)
    assert irf.compounding is not None
    assert irf.index_id is None or isinstance(irf.index_id, str)
    assert irf.fixing_calendar_id is None or isinstance(irf.fixing_calendar_id, str)
    assert irf.vol_surface_id is None or isinstance(irf.vol_surface_id, str)


def test_m1_core_instruments_to_builder_round_trip() -> None:
    for cls, new_id in [
        (Bond, "BOND-EDIT"),
        (TermLoan, "TL-EDIT"),
        (RevolvingCredit, "RC-EDIT"),
        (ConvertibleBond, "CB-EDIT"),
        (InterestRateSwap, "IRS-EDIT"),
        (Swaption, "SW-EDIT"),
        (CapFloor, "CF-EDIT"),
    ]:
        rebuilt = cls.example().to_builder().id(new_id).build()
        assert rebuilt.id == new_id
