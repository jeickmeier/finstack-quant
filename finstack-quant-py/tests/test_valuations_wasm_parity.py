"""Cross-host fixtures for the valuations surface bound to WASM by slice P7.

Every case is computed here by the Python binding and compared with
``finstack-quant-wasm/tests/facade/valuations_parity.json``. The facade
test ``finstack-quant-wasm/tests/facade/valuations_parity.test.mjs`` computes
the same cases through the WASM binding from the inputs stored in that file
and asserts the same values, so both hosts are pinned to one Rust result.

The snapshot checks cross-host agreement. Numerical checks use separate
references prepared outside the test suite.
"""

from __future__ import annotations

import datetime
from decimal import Decimal
import json
import math
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.market_data import (
    DiscountCurve,
    ForwardCurve,
    HazardCurve,
    MarketContext,
    ScalarTimeSeries,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.core.types import Bps, Rate
from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
from finstack_quant.valuations import ValuationResult, composite, instruments as ins, market as conventions, schema
from tests import (
    test_typed_rates_instruments as rates_cases,
    test_typed_structured_credit_surface as sc_cases,
    test_valuations_credit_equity_fx as cef_cases,
)
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import TRANCHE_SCHEDULE, TRANCHE_SETTLEMENT, build_irs, structured_credit_pool

PARITY = Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/valuations_parity.json"
PATH_PINS = Path(__file__).parents[2] / "finstack-quant/valuations/tests/fixtures/random_path_pins.json"
USD = Currency("USD")
AS_OF = "2024-06-20"

EXAMPLE_CLASSES = [
    "Bond",
    "TermLoan",
    "RevolvingCredit",
    "AssetBackedFacility",
    "FxForward",
    "FxOption",
    "InterestRateSwap",
    "Swaption",
    "CapFloor",
    "CreditDefaultSwap",
    "CdsIndex",
    "CdsTranche",
    "ConvertibleBond",
    "EquityOption",
    "StructuredCredit",
]


def _json(value: Any) -> Any:
    """A ``to_json()`` payload as parsed JSON."""
    return json.loads(value.to_json())


def _metric(instrument: Any, market: MarketContext, as_of: datetime.date | str, metric_id: str) -> float:
    """One metric of a typed instrument, read off ``price_instrument``."""
    return ins.price_instrument(instrument, market, as_of, metrics=[metric_id])[metric_id]


def _pinned_timestamp(result_json: str) -> str:
    """A valuation result with its wall-clock stamp replaced by a fixed one."""
    document = json.loads(result_json)
    document["meta"]["timestamp"] = "2024-01-15T00:00:00.000000000Z"
    return ValuationResult.from_json(json.dumps(document)).to_json()


def _pool_report_case(pool: ins.AssetPool, close: datetime.date) -> dict[str, Any]:
    """The report on a pool with named obligors, a default, a tie and a missing row."""
    spec = json.loads(pool.to_json())
    template = spec["assets"][0]
    spec["assets"] = [
        {
            **template,
            "id": asset_id,
            "balance": {"amount": balance, "currency": "USD"},
            "obligor_id": obligor,
            "industry": industry,
            "rating": rating,
            "defaulted": defaulted,
        }
        for asset_id, balance, obligor, industry, rating, defaulted in [
            ("A", "300", "X", "Tech", "BB", False),
            ("B", "300", "Y", "Tech", "B", False),
            ("C", "100", "X", "Retail", "BB+", False),
            ("D", "200", "Z", "Retail", "CCC", True),
            ("E", "100", None, None, None, False),
        ]
    ]
    pool_json = json.dumps(spec)
    return {
        "pool": pool_json,
        "report": json.loads(ins.pool_report(ins.AssetPool.from_json(pool_json), close).to_json()),
    }


def _bond_workout_ladder_case() -> dict[str, Any]:
    """Ladders of a callable at a premium, and of one with a call on the quote date."""
    as_of = datetime.date(2025, 1, 15)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    spec = json.loads(ins.Bond.example_callable().to_json())
    spec["instrument"]["spec"]["instrument_pricing_overrides"] = {"market_quotes": {"quoted_clean_price_pct": 108.0}}
    callable_json = json.dumps(spec)
    calls = spec["instrument"]["spec"]["call_put"]["calls"]
    calls.insert(0, {**calls[0], "start": "2025-01-17", "end": "2025-01-17"})
    quote_date_call_json = json.dumps(spec)
    return {
        "market": market.to_json(),
        "as_of": as_of.isoformat(),
        "cases": [
            {
                "bond": bond,
                "ladder": json.loads(ins.bond_workout_ladder(ins.Bond.from_json(bond), market, as_of).to_json()),
            }
            for bond in (callable_json, quote_date_call_json)
        ],
    }


def _bond_future_basis_case() -> dict[str, Any]:
    """Basis of the example Treasury future before delivery and inside the delivery window."""
    future = ins.BondFuture.example()
    note = future.deliverable_basket[1]["bond"]
    cases = []
    for as_of in (datetime.date(2025, 7, 15), datetime.date(2025, 9, 22)):
        market = MarketContext().insert(DiscountCurve.flat("USD-TREASURY", as_of, 0.04, "act_365f"))
        # The contract is out of trading by the second date and needs its official price.
        terms = future.terms.with_marks(quoted_price=None, settlement_price=111.0)
        marked = future.to_builder().terms(terms).build()
        cases.append({
            "future": marked.to_json(),
            "market": market.to_json(),
            "as_of": as_of.isoformat(),
            "basis": json.loads(ins.bond_future_basis(marked, market, as_of).to_json()),
        })
    return {
        "cases": cases,
        "bond": note.to_json(),
        "delivery_month": "2025-09-01",
        "conversion_factors": {
            code: ins.ust_conversion_factor(code, note, "2025-09-01")
            for code in ("ZT", "Z3N", "ZF", "ZN", "TN", "TWE", "ZB", "UB")
        },
    }


def _compute_quotes_case() -> dict[str, Any]:
    """Quote sets of a bullet, a callable from each of two kinds, and an FRN, with a rejected kind."""
    # Shared callable references in valuations_parity.json replace Euler
    # OAS -0.0127081957227087 and dirty USD 968283.3173141051. Offline
    # NumPy moment solves used exact OU transitions, five intervals per
    # coupon to Jan 16, 2034 and a semiannual spread on the 4% curve.
    # Bisection at 108 clean and rollback at 100 bp give the two controls.
    # The second quote works out at maturity, with 178/180 of the first
    # coupon remaining. Independent Brent on adjusted cash at the specified
    # 1e-10 decimal stopping width gives Z 0.013724538173904325, within
    # 2e-11 of the converged root. Its swap proxy is 0.04043401482259416.
    as_of = datetime.date(2024, 1, 15)
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-TREASURY", as_of, 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", datetime.date(2024, 1, 2), 0.03, "act_360"))
    )
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", [(datetime.date(2024, 1, 11), 0.03)], "step", "error"))
    callable_spec = json.loads(ins.Bond.example_callable().to_json())
    callable_spec["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {
            "tree_model": "hull_white",
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "tree_steps": 100,
            "asw_forward_curve_id": "USD-SOFR-3M",
            "asw_index_id": "USD-SOFR-3M",
        }
    }
    bullet_spec = json.loads(ins.Bond.example().to_json())
    bullet_spec["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {
            "asw_forward_curve_id": "USD-SOFR-3M",
            "asw_index_id": "USD-SOFR-3M",
        }
    }
    bullet_json = json.dumps(bullet_spec)
    callable_json = json.dumps(callable_spec)
    frn_json = ins.Bond.example_floating().to_json()
    return {
        "market": market.to_json(),
        "as_of": as_of.isoformat(),
        "cases": [
            {
                "bond": bond,
                "quote_input": quote_input,
                "quotes": json.loads(
                    ins.compute_quotes(ins.Bond.from_json(bond), market, as_of, quote_input).to_json()
                ),
            }
            for bond, quote_input in (
                (bullet_json, {"clean_price_pct": 98.5}),
                (bullet_json, {"ytm": 0.05}),
                (callable_json, {"clean_price_pct": 108.0}),
                (callable_json, {"oas": 0.01}),
                (frn_json, {"discount_margin": 0.01}),
            )
        ],
        "rejected": {"bond": bullet_json, "quote_input": {"discount_margin": 0.01}},
    }


def _g_spread_case() -> dict[str, Any]:
    """G-spread by metric id: over another curve, over the bond's discount curve, and with no curve named."""
    as_of = datetime.date(2024, 1, 15)
    plain = ins.Bond.example()
    spec = json.loads(plain.to_json())
    discount_curve_id = spec["instrument"]["spec"]["discount_curve_id"]
    market = (
        MarketContext()
        .insert(DiscountCurve.flat(discount_curve_id, as_of, 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-GOVT", as_of, 0.035, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", as_of, 0.04, "act_365f"))
    )

    def naming(curve_id: str) -> ins.Bond:
        spec["instrument"]["spec"]["instrument_pricing_overrides"] = {
            "model_config": {
                "government_curve_id": curve_id,
                "asw_forward_curve_id": "USD-SOFR-3M",
                "asw_index_id": "USD-SOFR-3M",
            }
        }
        return ins.Bond.from_json(json.dumps(spec))

    govt = naming("USD-GOVT")
    own_curve = naming(discount_curve_id)
    return {
        "market": market.to_json(),
        "as_of": as_of.isoformat(),
        "bond": govt.to_json(),
        "plain_bond": plain.to_json(),
        "own_curve_bond": own_curve.to_json(),
        "g_spread": _metric(govt, market, as_of, "g_spread"),
        "g_spread_over_own_curve": _metric(own_curve, market, as_of, "g_spread"),
        "i_spread": _metric(own_curve, market, as_of, "i_spread"),
    }


def _default_risk_case() -> dict[str, Any]:
    """Recovery01 and jump to default by metric id on a bond, term loan, revolver and CDS option on a hazard curve."""
    as_of = datetime.date(2024, 1, 15)
    examples = {
        "Bond": ins.Bond.example(),
        "TermLoan": ins.TermLoan.example(),
        "RevolvingCredit": ins.RevolvingCredit.example(),
        "CdsOption": ins.CdsOption.example(),
    }
    specs = {name: json.loads(example.to_json()) for name, example in examples.items()}
    specs["RevolvingCredit"]["instrument"]["spec"]["rate"] = {"fixed": {"rate": "0.05"}}
    specs["TermLoan"]["instrument"]["spec"]["instrument_pricing_overrides"] = {
        "model_config": {
            "substeps_per_day": 1,
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.0,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.0,
        }
    }
    # Recovery01 holds the par quotes and recalibrates, so the hazard curve has
    # to carry them: a directly built curve is an error.
    envelope = json.loads(
        (
            Path(__file__).parents[2]
            / "finstack-quant/calibration/examples/market_bootstrap/03_single_name_hazard.json"
        ).read_text()
    )
    envelope.pop("$schema", None)
    for step in envelope["plan"]["steps"]:
        step["base_date"] = as_of.isoformat()
        if step["kind"] == "hazard":
            step.update({"id": "HY-CREDIT", "curve_id": "HY-CREDIT"})
    market = calibrate(envelope).market
    vol_id = specs["CdsOption"]["instrument"]["spec"]["vol_surface_id"]
    market = market.insert(VolSurface.flat(vol_id, 0.30, secondary_axis="strike", quote_type="black_lognormal"))
    for spec in specs.values():
        spec["instrument"]["spec"]["credit_curve_id"] = "HY-CREDIT"
        # The replay discounts on the curve the quotes were bootstrapped on.
        # The example's own curve stays for the bond that is not hazard-priced.
        curve_id = spec["instrument"]["spec"]["discount_curve_id"]
        if curve_id != "USD-OIS":
            market = market.insert(DiscountCurve.flat(curve_id, as_of, 0.04, "act_365f"))
        spec["instrument"]["spec"]["discount_curve_id"] = "USD-OIS"
    cases = {}
    for name, spec in specs.items():
        instrument = getattr(ins, name).from_json(json.dumps(spec))
        cases[name] = {
            "json": json.dumps(spec),
            "recovery01": _metric(instrument, market, as_of, "recovery01"),
            "jump_to_default": _metric(instrument, market, as_of, "jump_to_default"),
        }
    return {
        "market": market.to_json(),
        "as_of": as_of.isoformat(),
        "cases": cases,
        "not_hazard_priced": examples["Bond"].to_json(),
    }


def _convertible_spot_ladder_case() -> dict[str, Any]:
    """Convertible spot ladders: supplied spots through every regime, and the default grid."""
    # Independent Decimal rollback at 34 and 45 digits on 1,461 ACT/365F
    # steps with the Euler–Maclaurin crossing correction gives the USD 25
    # row a delta of 574.27877961257427. The bumped values at 25.25 and
    # 24.75 are 843353.20306555260 and 843066.06367574632.
    as_of = datetime.date(2025, 1, 15)
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-IG", as_of, 0.04, "act_365f"))
        .insert(HazardCurve("USD-CREDIT-BBB", as_of, [(1.0, 0.025)], recovery_rate=0.0, day_count="act_365f"))
        .insert_price("TECH", 100.0, "USD")
        .insert_price("TECH-VOL", 0.30)
    )
    spec = json.loads(ins.ConvertibleBond.example().to_json())
    spec["instrument"]["spec"]["conversion"]["ratio"] = 10_000.0
    bond_json = json.dumps(spec)
    bond = ins.ConvertibleBond.from_json(bond_json)
    return {
        "market": market.to_json(),
        "as_of": as_of.isoformat(),
        "bond": bond_json,
        "spots": [50.0, 100.0, 300.0],
        "supplied": json.loads(ins.convertible_spot_ladder(bond, market, as_of, [50.0, 100.0, 300.0]).to_json()),
    }


def _money(value: Money) -> dict[str, Any]:
    return {"amount": value.amount, "currency": str(value.currency)}


def _schema_summary(text: str) -> dict[str, Any]:
    """Identity of a schema document: enough to tell both hosts read the same one."""
    document = json.loads(text)
    return {
        "id": document.get("$id"),
        "title": document.get("title"),
        "keys": sorted(document),
        "definitions": sorted(document.get("$defs", {})),
    }


def _merton_bond() -> ins.Bond:
    bond = make_fixed_bond(
        "PIK-1",
        Money(100.0, USD),
        Rate(0.08),
        datetime.date(2024, 1, 15),
        datetime.date(2029, 1, 15),
        StubKind.SHORT_FRONT,
        "USD-OIS",
    )
    envelope = json.loads(bond.to_json())
    envelope["instrument"]["spec"].setdefault("instrument_pricing_overrides", {}).setdefault(
        "model_config", {}
    ).update({
        "mc_paths": 64,
        "mc_antithetic": True,
        "mc_seed_scenario": "base",
    })
    return ins.Bond.from_json(json.dumps(envelope))


def build_cases() -> dict[str, Any]:
    cases: dict[str, Any] = {}

    # -- typed instrument examples ---------------------------------------
    examples = {name: getattr(ins, name).example() for name in EXAMPLE_CLASSES}
    cases["examples"] = {name: instrument.to_json() for name, instrument in examples.items()}
    cases["to_dict"] = {name: instrument.to_dict() for name, instrument in examples.items()}
    cases["market_dependencies"] = {name: instrument.market_dependencies() for name, instrument in examples.items()}
    cases["default_model"] = {name: instrument.default_model for name, instrument in examples.items()}
    cases["expiry"] = {
        name: (instrument.expiry.isoformat() if instrument.expiry else None)
        for name, instrument in examples.items()
        if hasattr(instrument, "expiry")
    }

    # -- rates -------------------------------------------------------------
    swap = build_irs()
    rates_market_json = rates_cases._market_json()
    rates_market = MarketContext.from_json(rates_market_json)
    swap_result = ins.price_instrument(swap, rates_market, "2024-01-15", metrics=["dv01"])
    conventions_swap = ins.InterestRateSwap.from_conventions({
        "id": "IRS-CONV",
        "notional": Money(10_000_000.0, USD),
        "side": "pay",
        "fixed_rate": 0.035,
        "start_date": "2025-01-15",
        "maturity": "2030-01-15",
        "index_id": "USD-SOFR",
        "discount_curve_id": "USD-OIS",
        "forward_curve_id": "USD-SOFR",
    })
    swaption = ins.Swaption.example()
    cases["rates"] = {
        "market": rates_market_json,
        "swap": swap.to_json(),
        "price": swap_result.price,
        "dv01": _metric(swap, rates_market, "2024-01-15", "dv01"),
        "result_json": _pinned_timestamp(swap_result.to_json()),
        "get_metric": swap_result.get_metric("dv01"),
        "metric_units": swap_result.metric_units(),
        "from_conventions": conventions_swap.to_json(),
        "swaption_forward_swap_rate": swaption.forward_swap_rate(rates_market, "2024-01-15"),
        "swaption_strike": swaption.get_strike(),
        "swaption_underlying_start": swaption.get_underlying_start_date().isoformat(),
        "swaption_underlying_maturity": swaption.get_underlying_maturity().isoformat(),
    }

    # -- credit ------------------------------------------------------------
    credit_market = cef_cases._credit_market()
    cds = ins.CreditDefaultSwap.example()
    convention_cds = ins.CreditDefaultSwap.from_convention(
        "isda_eu",
        Bps(100.0),
        {
            "id": "CDS-EU-5Y",
            "notional": Money(10_000_000.0, Currency("EUR")),
            "side": "receive",
            "start": "2024-03-20",
            "end": "2029-06-20",
            "recovery_rate": 0.4,
            "discount_curve_id": "EUR-OIS",
            "include_valuation_date_cashflows": False,
            "credit_curve_id": "CORP-HAZARD",
        },
    )
    index = ins.CdsIndex.from_preset(
        ins.CdsIndexParams.cdx_na_ig(42, 1, Bps(100.0)),
        {
            "id": "CDX-IG-42",
            "notional": Money(10_000_000.0, USD),
            "side": "pay",
            "start": "2024-03-20",
            "end": "2029-06-20",
            "recovery_rate": 0.4,
            "discount_curve_id": "USD-OIS",
            "include_valuation_date_cashflows": False,
            "credit_curve_id": "CDX.NA.IG.HAZARD",
        },
    )
    index = index.to_builder().settlement({"as_of": AS_OF, "events": [], "earned": []}).build()
    tranche_params = ins.CdsTrancheParams.gaussian_mezzanine_tranche(
        "CDX.NA.IG", 42, Money(10_000_000.0, USD), "2029-12-20", Bps(100.0)
    )
    tranche = ins.CdsTranche.new(
        "CDX-42-3X7",
        tranche_params,
        TRANCHE_SCHEDULE,
        {"first_covered_day": AS_OF, "settlement": TRANCHE_SETTLEMENT},
        "USD-OIS",
        "CDX.NA.IG.HAZARD",
        "pay",
    )
    cds_result = ins.price_instrument(cds, credit_market, AS_OF, "hazard_rate", metrics=["par_spread"])
    index_result = ins.price_instrument(index, credit_market, AS_OF, metrics=["par_spread", "risky_pv01", "cs01"])
    cases["credit"] = {
        "market": credit_market.to_json(),
        "cds_price": cds_result.price,
        "cds_par_spread": cds_result["par_spread"],
        "cds_from_convention": convention_cds.to_json(),
        "index": index.to_json(),
        "index_par_spread": index_result["par_spread"],
        "index_risky_pv01": index_result["risky_pv01"],
        "index_cs01": index_result["cs01"],
        "tranche": tranche.to_json(),
    }

    # -- equity ------------------------------------------------------------
    equity_market = cef_cases._equity_market()
    option = ins.EquityOption.example()
    option_price = ins.price_instrument(option, equity_market, "2024-01-15").price
    european = ins.EquityOption.european({
        "id": "SPX-CALL",
        "ticker": "SPX",
        "strike": 4500.0,
        "expiry": "2024-06-21",
        "quantity": 100.0,
        "currency": USD,
        "option_type": "call",
        "discount_curve_id": "USD-OIS",
    })
    convertible = ins.ConvertibleBond.example()
    # MODELS-ANALYTIC-01, independent binary64 Black-Scholes repricing.
    # CPython erfc, log1p relative moneyness, fused d1/d2 numerators and
    # exp(-0.04 * 158/365) discounting give USD 31173.9589401569,
    # 32309.871346251704 and 33449.564224732516 at 19%, 20% and 21%.
    # The one-point volga control therefore keeps the native stencil units.
    cases["equity"] = {
        "market": equity_market.to_json(),
        "price": option_price,
        "greeks": ins.standard_option_greeks(option, equity_market, "2024-01-15"),
        "delta": _metric(option, equity_market, "2024-01-15", "delta"),
        # Independent 20% QuantLib BlackCalculator premium, 31% initial surface.
        "implied_vol": option.implied_vol(
            cef_cases._equity_market(vol=0.31),
            "2024-01-15",
            32_309.871346251657,
            {"max_vol": 5.0, "vol_tol": 1e-12, "price_abs_tol": 1e-8, "price_rel_tol": 1e-10, "max_iterations": 100},
        ),
        "european": european.to_json(),
    }
    convertible_market = cef_cases._equity_market()
    convertible_market.insert_price("TECH", 45.0, currency="USD")
    convertible_market.insert(cef_cases._discount("USD-IG", 0.04))
    convertible_market.insert(
        VolSurface(
            "TECH-VOL",
            [0.25, 1.0, 5.0],
            [20.0, 40.0, 40_000.0],
            [[0.3, 0.3, 0.3]] * 3,
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )
    )
    convertible_market.insert(HazardCurve.flat("USD-CREDIT-BBB", cef_cases.BASE, 0.02, 0.4, "act_365f"))
    # The 25-share conversion of USD 1m at spot 45 is so far out of the
    # money that its option value is below a cent by many orders of magnitude.
    # Independent 54-digit discounting of the ten USD 10,000 coupons on
    # Following dates and principal at 4% plus 2% hazard gives 847254.678100719.
    # Central +/-1 bp risk-free shifts give rho -366.8916465631226.
    cases["convertible"] = {
        "market": convertible_market.to_json(),
        "parity": convertible.parity(convertible_market),
        "conversion_premium": convertible.conversion_premium(convertible_market, 1_100_000.0),
        "conversion_ratio": convertible.conversion_ratio,
        "greeks": convertible.greeks(convertible_market, AS_OF),
    }

    # -- structured credit -------------------------------------------------
    # CASHFLOWS-011's independent recovery ledger documents the posted USD
    # amounts, including the principal and redemption strings in this fixture.
    deal = sc_cases._clo()
    sc_market = sc_cases._market()
    close = sc_cases.CLOSE.isoformat()
    stochastic = sc_cases._with_clo_stochastic(deal)
    stochastic_result = stochastic.price_stochastic(sc_market, close, num_paths=8, antithetic=True)
    assert [t["tranche_id"] for t in stochastic_result.tranche_results] == ["A", "B", "E"]
    assert stochastic_result.npv.amount == pytest.approx(sc_cases.CLO_PATH_PINS["npv"], rel=0, abs=1e-5)
    equity = deal.equity_metrics("E", sc_market, close, 100.0)
    simulation = deal.run_simulation(sc_market, close)
    flows = simulation.tranches["A"]
    cases["structured"] = {
        "market": sc_market.to_json(),
        "as_of": close,
        "deal": deal.to_json(),
        "to_dict": deal.to_dict(),
        "tranche_cashflows": _json(flows),
        "tranche_cashflows_table": flows.to_pandas().to_dict("list"),
        "equity_metrics": _json(equity),
        "diagnostics": _json(simulation.diagnostics),
        "create_waterfall": _json(deal.create_waterfall()),
        "with_standard_fees": deal.with_standard_fees().to_json(),
        "stochastic_deal": stochastic.to_json(),
        "stochastic_npv": stochastic_result.npv.amount,
        "stochastic_paths": stochastic_result.num_paths,
        "coverage_tests": deal.create_waterfall().coverage_tests(),
        "price": ins.price_instrument(deal, sc_market, close, metrics=["wal"]).value.amount,
        "wal": _metric(deal, sc_market, close, "wal"),
        "effective": {
            "loss_allocation": deal.effective_loss_allocation,
            "loss_recognition": deal.effective_loss_recognition,
            "principal_covers_senior_interest": deal.effective_principal_covers_senior_interest,
            "is_stochastic": [deal.is_stochastic, stochastic.is_stochastic],
        },
        "disable_stochastic": stochastic.disable_stochastic().to_json(),
        "pool": deal.pool.to_json(),
        "pool_analytics": {
            "total_balance": _money(deal.pool.total_balance()),
            "performing_balance": _money(deal.pool.performing_balance()),
            "wac": deal.pool.wac(),
            "weighted_avg_spread_bp": deal.pool.weighted_avg_spread_bp(),
            "weighted_avg_maturity": deal.pool.weighted_avg_maturity(close),
            "diversity_score": deal.pool.diversity_score(),
            "assets_by_obligor": [json.loads(asset.to_json()) for asset in deal.pool.assets_by_obligor("NOBODY")],
            "assets_by_industry": [json.loads(asset.to_json()) for asset in deal.pool.assets_by_industry("NOBODY")],
            "pool_stats": json.loads(ins.calculate_pool_stats(deal.pool, close).to_json()),
        },
        "pool_report": _pool_report_case(deal.pool, close),
        "standard_deal_families": ins.standard_deal_families(),
    }

    cases["bond_workout_ladder"] = _bond_workout_ladder_case()
    cases["bond_future_basis"] = _bond_future_basis_case()
    cases["convertible_spot_ladder"] = _convertible_spot_ladder_case()
    cases["compute_quotes"] = _compute_quotes_case()
    cases["g_spread"] = _g_spread_case()
    cases["default_risk"] = _default_risk_case()

    # -- Merton Monte Carlo ------------------------------------------------
    merton = MertonModel(100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian())
    config = (
        ins
        .MertonMcConfig(merton, 0.40, 12)
        .pik_schedule(ins.PikSchedule.uniform(ins.PikMode.pik()))
        .barrier_crossing(ins.BarrierCrossing.DISCRETE)
        .effective_spread_bracket(-0.1, 1.0)
    )
    bond = _merton_bond()
    merton_result = bond.price_merton_mc(config, 0.04, datetime.date(2024, 1, 15))
    cases["merton"] = {
        "model": json.loads(merton.to_json()),
        "bond": bond.to_json(),
        "config": _json(config),
        "clean_price_pct": merton_result.clean_price_pct,
        "dirty_price_pct": merton_result.dirty_price_pct,
        "expected_loss": merton_result.expected_loss,
        "expected_shortfall_95": merton_result.expected_shortfall_95,
        "path_pv_dispersion_fraction": merton_result.path_pv_dispersion_fraction,
        "num_paths": merton_result.num_paths,
        "num_simulated_paths": merton_result.num_simulated_paths,
        "default_rate": merton_result.path_statistics.default_rate,
        "calibrated_config": json.loads(
            config
            .calibration(
                ins.MertonMcCalibrationSpec(
                    {"z_spread": 0.03}, "asset_vol", low_paths=500, max_iterations=40, tolerance_pv=1e-4
                )
            )
            .calibration_validation_tolerance_pv(0.5)
            .cashflow_dfs([(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
            .to_json()
        ),
    }

    # -- data-type constructors ---------------------------------------------
    stepped = ins.PikSchedule.stepped([(0.0, ins.PikMode.pik()), (2.0, ins.PikMode.cash())])
    senior = (
        ins.Tranche
        .builder()
        .id("A")
        .seniority("senior")
        .balance(Money(72_000_000.0, USD))
        .coupon({"fixed": {"rate": "0.05"}})
        .maturity(datetime.date(2031, 1, 15))
        .build()
    )
    junior = (
        ins.Tranche
        .builder()
        .id("E")
        .seniority("equity")
        .balance(Money(8_000_000.0, USD))
        .coupon({"fixed": {"rate": "0"}})
        .maturity(datetime.date(2031, 1, 15))
        .build()
    )
    bond_asset = ins.PoolAsset.fixed_rate_bond("B1", Money(1_000_000.0, USD), 0.07, "2030-01-15", DayCount.THIRTY_360)
    loan_asset = ins.PoolAsset.floating_rate_loan(
        "L1", Money(2_000_000.0, USD), "USD-SOFR-3M", 350.0, "2030-01-15", DayCount.ACT_360, 2
    )
    pool = ins.AssetPool("POOL", "clo", USD)
    reinvestment_period = {
        "end": "2028-01-15",
        "is_active": True,
        "criteria": {"max_price_pct": 100.0, "min_yield": 0.0},
        "amortizing_tranches": ["A"],
        "assumptions": None,
    }
    scenario_table = {
        "tranche_id": "A",
        "currency": "USD",
        "affected_exposure": {
            "total_pool_balance": 100_000_000.0,
            "cpr_affected_fraction": 1.0,
            "cdr_affected_fraction": 1.0,
            "severity_affected_fraction": 1.0,
        },
        "cells": [{"cpr": 0.1, "cdr": 0.02, "severity": 0.4, "price": 99.5, "wal": 4.2, "writedown": 0.0}],
    }
    index_params = ins.CdsIndexParams.cdx_na_hy(42, 1, Bps(500.0))
    cases["data"] = {
        "barrier_crossing": [_json(ins.BarrierCrossing.DISCRETE), _json(ins.BarrierCrossing.BROWNIAN_BRIDGE)],
        "pik_mode": [
            _json(ins.PikMode.cash()),
            _json(ins.PikMode.pik()),
            _json(ins.PikMode.split(Decimal("0.6"))),
            _json(ins.PikMode.toggle(0.08, 0.10)),
        ],
        "pik_schedule_uniform": _json(ins.PikSchedule.uniform(ins.PikMode.pik())),
        "pik_schedule_stepped": _json(stepped),
        "pik_schedule_mode_at": [_json(stepped.mode_at(1.0)), _json(stepped.mode_at(3.0))],
        "tranches": [_json(senior), _json(junior)],
        "tranche_structure": _json(ins.TrancheStructure.from_balances([senior, junior])),
        "pool_assets": [_json(bond_asset), _json(loan_asset)],
        "pool": _json(pool),
        "pool_with_assets": _json(pool.with_assets([bond_asset, loan_asset])),
        "pool_with_rep_lines": _json(pool.with_rep_lines(structured_credit_pool().rep_lines)),
        "pool_with_instruments": _json(pool.with_instruments(bonds=[ins.Bond.example()])),
        "reinvestment_period": reinvestment_period,
        "pool_with_reinvestment_period": _json(pool.with_reinvestment_period(reinvestment_period)),
        "scenario_table": scenario_table,
        "scenario_table_cells": ins.ScenarioTable.from_json(json.dumps(scenario_table)).cells,
        "pool_with_reserve": _json(
            pool.with_reserve(Money(500_000.0, USD), 0.02, reserve_target=Money(750_000.0, USD))
        ),
        "pool_with_accounts": _json(
            pool.with_accounts(collection_account=Money(125_000.0, USD), original_balance=Money(3_000_000.0, USD))
        ),
        "prepayment_penalty": [
            _json(ins.PrepaymentPenalty.lockout("2026-01-15")),
            _json(ins.PrepaymentPenalty.fixed(3.0)),
            _json(ins.PrepaymentPenalty.step_down([("2026-01-15", 3.0), ("2027-01-15", 1.0)])),
            _json(
                ins.PrepaymentPenalty.yield_maintenance(
                    day_count=DayCount.ACT_365F, reinvestment_rate=0.03, floor_pct=1.0
                )
            ),
        ],
        "coverage_rules": _json(ins.CoverageRules.clo_standard()),
        "amortization_event": [
            _json(ins.AmortizationEvent.date("2026-01-15")),
            _json(ins.AmortizationEvent.cumulative_loss(0.05)),
            _json(ins.AmortizationEvent.excess_spread(0.01)),
        ],
        "equity_tranche_attachment": [
            ins.CdsTrancheParams.gaussian_equity_tranche(
                "CDX.NA.IG", 42, Money(10_000_000.0, USD), "2029-12-20", Bps(500.0)
            ).attach_pct,
            ins.CdsTrancheParams.gaussian_equity_tranche(
                "CDX.NA.IG", 42, Money(10_000_000.0, USD), "2029-12-20", Bps(500.0)
            ).detach_pct,
        ],
        "itraxx_index_name": ins.CdsIndexParams.itraxx_europe(40, 1, Bps(100.0)).index_name,
        "cds_index_params": {
            "index_name": index_params.index_name,
            "series": index_params.series,
            "version": index_params.version,
            "coupon_bp": index_params.coupon_bp,
            "convention": index_params.convention,
            "num_constituents": index_params.num_constituents,
        },
        "cds_tranche_params": {
            "index_name": tranche_params.index_name,
            "series": tranche_params.series,
            "attach_pct": tranche_params.attach_pct,
            "detach_pct": tranche_params.detach_pct,
            "coupon_bp": tranche_params.coupon_bp,
            "index_version": tranche_params.index_version,
            "copula": tranche_params.copula,
            "credit_events": tranche_params.credit_events,
            "maturity": tranche_params.maturity.isoformat(),
            "notional": _money(tranche_params.notional),
        },
    }

    # -- composite -----------------------------------------------------------
    leg = composite.CompositeLegSpec("LEG-A", ins.Bond.example(), 1.0)
    cases["composite"] = {
        "leg": _json(leg),
        "leg_instrument_dict": leg.instrument_dict(),
        "weighting": [
            _json(composite.WeightingMethod.fixed_quantity()),
            _json(composite.WeightingMethod.notional_weighted(Money(1_000_000.0, USD))),
            _json(composite.WeightingMethod.metric_weighted("dv01", "LEG-A", 1.0, neutralize=True)),
            _json(composite.WeightingMethod.dv01_neutral("LEG-A", 1.0)),
            _json(composite.WeightingMethod.delta_neutral("LEG-A", 2.0)),
            _json(composite.WeightingMethod.duration_weighted("LEG-A", 3.0)),
            _json(composite.WeightingMethod.volatility_weighted("LEG-A", 1.0, 60, 20, 252.0)),
        ],
        "rebalance": [
            _json(composite.RebalanceRule.manual()),
            _json(composite.RebalanceRule.dates([datetime.date(2024, 3, 29), datetime.date(2024, 6, 28)])),
            _json(
                composite.RebalanceRule.calendar(
                    datetime.date(2024, 1, 31), Tenor.monthly(), "nyse", "modified_following", "2025-01-31"
                )
            ),
        ],
    }

    # -- conventions and schemas ----------------------------------------------
    registry = conventions.ConventionRegistry()
    cases["conventions"] = {
        "rate_index": json.loads(registry.require_rate_index("USD-SOFR-OIS").to_json()),
        "cds": json.loads(registry.resolve_cds("USD", "isda_na").to_json()),
        "swaption": json.loads(registry.require_swaption("USD").to_json()),
        "inflation_swap": json.loads(registry.require_inflation_swap("USD-CPI").to_json()),
        "ir_future": json.loads(registry.require_ir_future("CME:SR3").to_json()),
        "xccy": json.loads(registry.require_xccy("EUR/USD-XCCY").to_json()),
    }
    cases["schema"] = {
        "instrument_types": schema.instrument_types(),
        "instrument_envelope": _schema_summary(schema.get("instrument.schema.json")),
        "bond": _schema_summary(schema.get("bond.schema.json")),
        "valuation_result": _schema_summary(schema.get("valuation_result.schema.json")),
    }
    return json.loads(json.dumps(cases))


def _assert_close(actual: Any, expected: Any, path: str) -> None:
    if isinstance(expected, str) and expected.lstrip().startswith(("{", "[")):
        # Serialized market/instrument documents contain the same floating-point
        # outputs as ordinary objects. Apply the existing numerical tolerance
        # inside them too; native platforms need not serialize identical bits.
        assert isinstance(actual, str), path
        _assert_close(json.loads(actual), json.loads(expected), path)
    elif isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert sorted(actual) == sorted(expected), path
        for key, value in expected.items():
            _assert_close(actual[key], value, f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), path
        for index, value in enumerate(expected):
            _assert_close(actual[index], value, f"{path}[{index}]")
    elif isinstance(expected, float) and isinstance(actual, (int, float)) and not isinstance(actual, bool):
        # Recovery01 subtracts two repriced PVs. Allow a few ULPs of those
        # multimillion-dollar PVs, not just of their much smaller difference.
        recovery01 = path.startswith("parity.default_risk.cases.") and path.endswith(".recovery01")
        abs_tol = 1e-8 if recovery01 else 1e-12
        if path == "parity.convertible.greeks.theta":
            # Daily theta subtracts two USD 847k PVs. Bound roundoff at
            # their binary64 scale rather than at the scale of the difference.
            abs_tol = 8 * math.ulp(1_000_000.0)
        assert math.isclose(actual, expected, rel_tol=1e-12, abs_tol=abs_tol), f"{path}: {actual} != {expected}"
    else:
        assert actual == expected, path


def test_cross_host_comparison_accepts_roundoff_inside_json() -> None:
    # Actual Linux CI and macOS fixture discount factors from the credit market.
    expected = '{"id":"USD-OIS","knot_points":[[5.016438356164383,0.8002608829570502]]}'
    actual = '{"id":"USD-OIS","knot_points":[[5.016438356164383,0.8002608829570532]]}'
    _assert_close(actual, expected, "parity.credit.market")


def test_cross_host_recovery01_accepts_pv_roundoff_only() -> None:
    # Linux CI and the macOS fixture differ by one ULP of the $1m bond notional.
    actual, expected = 116.27898572722904, 116.27898572711263
    path = "parity.default_risk.cases.Bond.recovery01"
    _assert_close(actual, expected, path)
    with pytest.raises(AssertionError, match="recovery01"):
        _assert_close(116.27898672711263, expected, path)
    with pytest.raises(AssertionError, match="jump_to_default"):
        _assert_close(actual, expected, "parity.default_risk.cases.Bond.jump_to_default")


def test_cross_host_convertible_theta_accepts_pv_roundoff_only() -> None:
    # Linux CI and the macOS fixture differ by three ULPs of the original PV.
    actual, expected = 139.28618947102223, 139.28618947137147
    path = "parity.convertible.greeks.theta"
    _assert_close(actual, expected, path)
    with pytest.raises(AssertionError, match="theta"):
        _assert_close(139.286189469, expected, path)
    with pytest.raises(AssertionError, match="rho"):
        _assert_close(actual, expected, "parity.convertible.greeks.rho")


@pytest.mark.parametrize(
    "actual",
    [
        '{"id":"USD-OIS","knot_points":[[5.0,0.800001]]}',
        '{"id":"EUR-OIS","knot_points":[[5.0,0.8]]}',
        '{"id":"USD-OIS","knot_points":[]}',
        '{"id":"USD-OIS","knot_points":[[5.0,0.8]],"extra":true}',
        '{"id":"USD-OIS","knot_points":[[5.0,"0.8"]]}',
    ],
)
def test_cross_host_comparison_rejects_json_mismatches(actual: str) -> None:
    expected = '{"id":"USD-OIS","knot_points":[[5.0,0.8]]}'
    with pytest.raises(AssertionError, match=r"parity\.credit\.market"):
        _assert_close(actual, expected, "parity.credit.market")


def test_quarterly_pool_cashflows_match_decimal_survival() -> None:
    """Check the interest-only pool independently of the shared host fixture."""
    simulation = sc_cases._clo().run_simulation(sc_cases._market(), sc_cases.CLOSE)
    periods = _json(simulation.diagnostics)["periods"]
    assert len(periods) == 16
    # Offline 60-digit Decimal projection of USD 100m at 2% annual CDR then
    # 10% annual CPR on survivors. Each row is defaults, prepaid principal
    # and closing balance. The absolute bounds allow accumulated rounding.
    expected = [
        ("503794.360731196064", "2586528.591519249871", "96909677.047749554065"),
        ("488225.487969376505", "2506596.504789010311", "93914855.054991167249"),
        ("473137.743655922123", "2429134.577681208077", "91012582.733654037049"),
        ("458516.259367963284", "2354066.474286073765", "88200000.000000000000"),
        ("444346.626164914929", "2281318.217719978386", "85474335.156115106685"),
        ("430614.880388990077", "2210818.117223907094", "82832902.158502209514"),
        ("417307.489904523313", "2142496.697514825524", "80273097.971082860677"),
        ("404411.340762543616", "2076286.630320317061", "77792400.000000000000"),
        ("391913.724277454967", "2012122.668029020936", "75388363.607693524096"),
        ("379802.324503089248", "1949941.579391486057", "73058619.703798948791"),
        ("368065.206095789562", "1889682.087208076112", "70800872.410495083117"),
        ("356690.802552563470", "1831284.807942519648", "68612896.800000000000"),
        ("345667.904812715281", "1774692.193201596466", "66492536.701985688253"),
        ("334985.650211724717", "1719848.473023290702", "64437702.578750672834"),
        ("324633.511776486393", "1666699.600917523131", "62446369.466056663310"),
        ("314601.287851360980", "1615193.200605302329", "60516574.977600000000"),
    ]
    for period, (defaults, prepaid, balance) in zip(periods, expected, strict=True):
        assert abs(Decimal(period["defaults"]["amount"]) - Decimal(defaults)) < Decimal("1e-9")
        assert abs(Decimal(period["principal_collections"]["amount"]) - Decimal(prepaid)) < Decimal("5e-8")
        assert abs(Decimal(period["pool_balance"]["amount"]) - Decimal(balance)) < Decimal("1e-7")


def test_python_matches_the_cross_host_fixture() -> None:
    cases = build_cases()

    # Check the seeded count separately from the two-state PIK cash values.
    # The fixture documents the conditional calculation. Tight tolerances
    # allow only the last digits of rounding in the path reduction.
    merton = cases["merton"]
    expected = json.loads(PATH_PINS.read_text())["merton"]
    assert merton["num_paths"] == 64
    assert merton["num_simulated_paths"] == 128
    assert merton["default_rate"] == 0.125
    assert merton["clean_price_pct"] is None
    assert merton["dirty_price_pct"] == pytest.approx(expected["clean_price_pct"], abs=1e-12)
    for metric in ("expected_loss", "expected_shortfall_95", "path_pv_dispersion_fraction"):
        assert merton[metric] == pytest.approx(expected[metric], abs=1e-14)

    _assert_close(cases, json.loads(PARITY.read_text()), "parity")


def test_valuation_result_methods_match_the_typed_wrapper() -> None:
    rates = json.loads(PARITY.read_text())["rates"]
    result = ValuationResult.from_json(rates["result_json"])
    wire = json.loads(rates["result_json"])
    assert str(result.value.amount_decimal) == wire["value"]["amount"]
    assert list(result.metrics) == list(wire["measures"])
    assert result.get_metric("not_a_metric") is None


def test_g_spread_with_no_government_curve_is_a_value_error() -> None:
    case = _g_spread_case()
    assert math.isfinite(case["g_spread_over_own_curve"])
    assert math.isfinite(case["i_spread"])
    assert abs(case["g_spread_over_own_curve"] - case["i_spread"]) < 1e-4
    bond = ins.Bond.from_json(case["plain_bond"])
    market = MarketContext.from_json(case["market"])
    with pytest.raises(ValueError, match="government_curve_id"):
        _metric(bond, market, case["as_of"], "g_spread")


def test_default_risk_off_a_hazard_curve_is_a_value_error() -> None:
    case = _default_risk_case()
    bond = ins.Bond.from_json(case["not_hazard_priced"])
    market = MarketContext.from_json(case["market"])
    for metric in ("recovery01", "jump_to_default"):
        with pytest.raises(ValueError, match="requires hazard pricing"):
            _metric(bond, market, case["as_of"], metric)


def test_unknown_tranche_is_a_lookup_miss() -> None:
    deal = sc_cases._clo()
    with pytest.raises(KeyError, match="Z"):
        deal.run_simulation(sc_cases._market(), sc_cases.CLOSE).tranches["Z"]


def test_tranche_builder_requires_both_points() -> None:
    builder = ins.Tranche.builder().id("A").seniority("senior").attach_pct(10.0)
    builder = builder.balance(Money(1.0, USD)).coupon({"fixed": {"rate": "0.05"}}).maturity(datetime.date(2031, 1, 15))
    with pytest.raises(ValueError, match="attach_pct and detach_pct must be set together"):
        builder.build()


def test_tranche_loss_metrics_report_missing_index_data_as_a_lookup_miss() -> None:
    tranche = ins.CdsTranche.example()
    market = cef_cases._equity_market()
    with pytest.raises(KeyError):
        _metric(tranche, market, AS_OF, "expected_loss")
    with pytest.raises(KeyError):
        _metric(tranche, market, AS_OF, "jump_to_default")
