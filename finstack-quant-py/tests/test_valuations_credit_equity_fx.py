"""Typed credit / equity / FX instrument bindings: getters, presets, pricing.

Covers the B1b remediation of the valuations parity audit: every typed
wrapper exposes its Rust fields, the Rust convenience constructors and
``example()`` factories, pricing through ``price_instrument``, the
typed helper classes (``CdsIndexParams``, ``CdsIndexConstituent``,
``CdsTrancheParams``, ``ConversionSpec``, ``CallPutSchedule``) and the loose
input forms (ISO date strings, ``float | Bps``, dict-or-JSON specs).
"""

from __future__ import annotations

from collections.abc import Callable
import datetime
from decimal import Decimal
import json
import math
from pathlib import Path
import pickle
from typing import Any

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor, VolatilityClock
from finstack_quant.core.market_data import (
    DiscountCurve,
    FxMatrix,
    FxPairConvention,
    HazardCurve,
    MarketContext,
    VolSurface,
)
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Bps
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    CallPutSchedule,
    CdsIndex,
    CdsIndexConstituent,
    CdsIndexParams,
    CdsTranche,
    CdsTrancheParams,
    ConversionSpec,
    ConvertibleBond,
    CreditDefaultSwap,
    EquityOption,
    FxForward,
    FxOption,
    PremiumLegSpec,
    ProtectionLegSpec,
    price_instrument,
    standard_option_greeks,
)
from tests.tests_typed_helpers import TRANCHE_SCHEDULE, TRANCHE_SETTLEMENT

USD = Currency("USD")
EUR = Currency("EUR")
BASE = datetime.date(2024, 1, 1)


def _discount(curve_id: str, rate: float) -> DiscountCurve:
    return DiscountCurve.from_zero_rates(
        curve_id, BASE, [(1.0, rate), (5.0, rate), (10.0, rate)], "continuous", "act_365f", "monotone_convex", "extend"
    )


def _credit_market(as_of: datetime.date = BASE) -> MarketContext:
    fixture_path = (
        Path(__file__).parents[2] / "finstack-quant/calibration/examples/market_bootstrap/03_single_name_hazard.json"
    )
    template = json.loads(fixture_path.read_text())

    def calibrated_market(curve_id: str, entity: str, spread_bp: float | None = None) -> MarketContext:
        envelope = json.loads(json.dumps(template))
        envelope.pop("$schema", None)
        for step in envelope["plan"]["steps"]:
            step["base_date"] = as_of.isoformat()
            if step["kind"] == "hazard":
                step.update({"id": curve_id, "curve_id": curve_id, "entity": entity})
        for quote in envelope["market_data"]:
            if quote["kind"] == "cds_quote":
                quote["entity"] = entity
                if spread_bp is not None:
                    quote["spread_bp"] = spread_bp
        return calibrate(envelope).market

    market = calibrated_market("CORP-HAZARD", "CORP")
    index_market = calibrated_market("CDX.NA.IG.HAZARD", "CDX.NA.IG", 60.0)
    market.insert(index_market.get_hazard("CDX.NA.IG.HAZARD"))
    return market


def _equity_market(day_count: DayCount = DayCount.ACT_365F, *, vol: float = 0.2) -> MarketContext:
    market = MarketContext()
    market.insert(_discount("USD-OIS", 0.04))
    market.insert_price("EQUITY-SPOT", 4600.0, currency="USD")
    market.insert_price("EQUITY-DIVYIELD", 0.01)
    market.insert(
        VolSurface(
            "EQUITY-VOL",
            [0.25, 1.0, 2.0],
            [4000.0, 4500.0, 5000.0],
            [[vol, vol, vol]] * 3,
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
            expiry_clock=VolatilityClock(datetime.date(2024, 1, 15), day_count),
        )
    )
    return market


def _fx_market(*, vol: float = 0.1) -> MarketContext:
    market = MarketContext()
    market.insert(_discount("USD-OIS", 0.04))
    market.insert(_discount("EUR-OIS", 0.02))
    fx = FxMatrix(None)
    fx.set_quotes([(EUR, USD, 1.10)])
    market.insert_fx(fx)
    market.insert(
        VolSurface(
            "EURUSD-VOL",
            [0.25, 1.0, 2.0],
            [1.0, 1.12, 1.3],
            [[vol, vol, vol]] * 3,
            secondary_axis="strike",
            quote_type="black_lognormal",
            interpolation_mode="vol",
        )
    )
    return market


def _cds_legs() -> tuple[PremiumLegSpec, ProtectionLegSpec]:
    premium = PremiumLegSpec(
        start=datetime.date(2024, 3, 20),
        end=datetime.date(2029, 6, 20),
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        business_day_convention="following",
        coupon_bp="100",
        discount_curve_id="USD-OIS",
        calendar_id="usny",
        date_regime="standard",
    )
    return premium, ProtectionLegSpec("CORP-HAZARD", 0.4, 3)


def _cds_trade_params() -> dict[str, Any]:
    """The trade terms `CreditDefaultSwap.from_convention` takes beside the convention and the coupon."""
    return {
        "id": "CDS-CONV",
        "notional": Money(10_000_000.0, USD),
        "side": "pay",
        "start": "2024-03-20",
        "end": "2029-06-20",
        "recovery_rate": 0.4,
        "discount_curve_id": "USD-OIS",
        "include_valuation_date_cashflows": False,
        "credit_curve_id": "CORP-HAZARD",
    }


class TestCreditDefaultSwap:
    def test_example_prices_and_exposes_typed_getters(self) -> None:
        cds = CreditDefaultSwap.example()
        assert cds.id == "CDS-CORP-5Y"
        assert repr(cds).startswith(f'CreditDefaultSwap(id="{cds.id}",')
        assert cds.side == "pay"
        assert cds.convention == "isda_na"
        assert isinstance(cds.notional, Money)
        assert isinstance(cds.premium_leg, PremiumLegSpec)
        assert cds.premium_leg.coupon_bp == 100
        assert cds.premium_leg.end == datetime.date(2029, 3, 20)
        assert isinstance(cds.protection_leg, ProtectionLegSpec)
        assert cds.protection_leg.settlement_delay == 0
        assert cds.upfront is None
        assert cds.doc_clause is None
        assert cds.doc_clause_effective == "xr14"
        assert cds.protection_start == datetime.date(2024, 3, 20)
        assert cds.valuation_convention == "bloomberg_cdsw_clean"
        assert isinstance(cds.default_model, str)
        assert isinstance(cds.attributes, Attributes)
        deps = cds.market_dependencies()
        assert "curves" in deps
        assert cds.to_dict()["id"] == "CDS-CORP-5Y"

        result = price_instrument(cds, _credit_market(), "2024-06-20", "hazard_rate")
        assert isinstance(result, ValuationResult)
        assert math.isfinite(result.price)

    def test_upfront_builds_prices_and_reports_cs01(self) -> None:
        premium, protection = _cds_legs()
        upfront_date = datetime.date(2024, 6, 25)
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-UPF")
            .notional(Money(10_000_000.0, USD))
            .side("pay")
            .convention("isda_na")
            .premium_leg(premium)
            .protection_leg(protection)
            .upfront((upfront_date, Money(-250_000.0, USD)))
            .doc_clause("xr14")
            .attributes({"tags": ["ig"], "meta": {"desk": "credit"}})
            .build()
        )
        date, amount = cds.upfront
        assert cds.protection_leg.settlement_delay == 3
        assert date == upfront_date
        assert amount.amount == pytest.approx(-250_000.0)
        assert cds.attributes.get_meta("desk") == "credit"
        assert json.loads(cds.to_json())["instrument"]["spec"]["upfront"] is not None

        result = price_instrument(cds, _credit_market(), "2024-06-20", "hazard_rate", metrics=["cs01"])
        keys = list(result.metrics)
        assert any(key.startswith("cs01") for key in keys), keys
        assert math.isfinite(result["cs01"])

    def test_clean_spot_rebate_and_booked_upfront_use_separate_dates(self) -> None:
        trade = datetime.date(2024, 7, 3)
        # The 4 July holiday and the weekend push T+3 to Tuesday.
        settlement = datetime.date(2024, 7, 9)
        payment = datetime.date(2024, 7, 11)
        market = MarketContext()
        market.insert(DiscountCurve.flat("USD-OIS", trade, 0.05, "act_365f"))
        market.insert(HazardCurve.flat("CORP-HAZARD", trade, 0.0, 0.4, "act_365f"))
        params = _cds_trade_params()
        params.update(notional=Money(36_000_000, USD), start="2024-06-20", end=payment)

        # With no defaults the booked receipt offsets the only coupon on July 11.
        # The remaining trade is a receipt of the accrued rebate on July 9.
        cds = CreditDefaultSwap.from_convention("isda_na", 100.0, params)
        booked = cds.to_builder().upfront((payment, Money(-22_000.0, USD))).build()
        cash = CreditDefaultSwap.from_convention("isda_na", 0.0, params)
        rebate = cash.to_builder().upfront((settlement, Money(-14_000.0, USD))).build()
        # USD 14,000 discounted six ACT/365F days at 5% continuously compounded.
        assert price_instrument(rebate, market, trade).price == pytest.approx(13_988.497878231808, abs=1e-6)
        assert price_instrument(booked, market, trade).price == pytest.approx(13_988.497878231808, abs=1e-6)

    def test_clean_par_spread_reprices_to_zero(self) -> None:
        trade = datetime.date(2024, 7, 3)
        # The 5Y pillar in 03_single_name_hazard.json is quoted at 130bp.
        # The July trade's last quarterly roll was 20 June 2024.
        market = _credit_market(trade)
        params = _cds_trade_params()
        params["start"] = "2024-06-20"
        cds = CreditDefaultSwap.from_convention("isda_na", 100.0, params)
        result = price_instrument(cds, market, trade, metrics=["par_spread"])
        assert result["par_spread"] == pytest.approx(130.0, abs=1e-8)
        par = CreditDefaultSwap.from_convention("isda_na", 130.0, params)
        assert price_instrument(par, market, trade).price == pytest.approx(0.0, abs=1e-6)

    def test_par_spread_is_close_to_flat_hazard_spread(self) -> None:
        cds = CreditDefaultSwap.example()
        par_bp = price_instrument(cds, _credit_market(), "2024-06-20", metrics=["par_spread"])["par_spread"]
        # 2% flat hazard, 40% recovery -> ~120bp credit-triangle par spread.
        assert 90.0 < par_bp < 150.0

    def test_convention_error_lists_accepted_strings(self) -> None:
        with pytest.raises(ValueError, match="isda_na"):
            CreditDefaultSwap.builder().convention("snac")

    @pytest.mark.parametrize("coupon_bp", [100.0, 100, "100", Decimal(100), Bps(100)])
    def test_from_convention_equals_the_legs_typed_on_the_record(self, coupon_bp: object) -> None:
        cds = CreditDefaultSwap.from_convention("isda_na", coupon_bp, _cds_trade_params())
        assert (cds.convention, cds.premium_leg.coupon_bp, cds.premium_leg.date_regime) == (
            "isda_na",
            100.0,
            "standard",
        )
        assert cds.upfront is None
        assert cds.doc_clause is None
        assert cds.protection_effective_date is None
        assert cds.margin_spec is None
        assert cds.valuation_convention == "bloomberg_cdsw_clean"

        # The same contract typed leg by leg on the North American record's terms.
        typed = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-CONV")
            .notional(Money(10_000_000.0, USD))
            .side("pay")
            .convention("isda_na")
            .premium_leg(
                PremiumLegSpec(
                    start="2024-03-20",
                    end="2029-06-20",
                    frequency=Tenor.quarterly(),
                    day_count=DayCount.ACT_360,
                    coupon_bp="100",
                    discount_curve_id="USD-OIS",
                    date_regime="standard",
                    stub="short_front",
                    business_day_convention="following",
                    calendar_id="usny",
                )
            )
            .protection_leg(ProtectionLegSpec("CORP-HAZARD", 0.4, 0))
            .build()
        )
        assert cds.to_json() == typed.to_json()

        result = price_instrument(cds, _credit_market(), "2024-06-20", "hazard_rate", metrics=["par_spread"])
        assert math.isfinite(result.price)
        assert 90.0 < result["par_spread"] < 150.0

    @pytest.mark.parametrize(
        ("convention", "currency", "calendar", "rule"),
        [
            ("isda_na", "USD", "usny", "following"),
            ("isda_eu", "EUR", "target2", "modified_following"),
            ("isda_as", "JPY", "jpto", "modified_following"),
            ("isda_as", "AUD", "auce", "modified_following"),
            ("custom", "USD", "nyse", "modified_following"),
        ],
    )
    def test_from_convention_resolves_calendar_by_family_and_currency(
        self, convention: str, currency: str, calendar: str, rule: str
    ) -> None:
        params = _cds_trade_params()
        params["notional"] = Money(10_000_000.0, Currency(currency))
        cds = CreditDefaultSwap.from_convention(convention, 100.0, params)
        assert cds.convention == convention
        assert cds.premium_leg.calendar_id == calendar
        assert cds.premium_leg.business_day_convention == rule
        assert cds.protection_leg.settlement_delay == 0

    def test_from_convention_rejects_bad_inputs(self) -> None:
        params = _cds_trade_params()
        with pytest.raises(ValueError, match="isda_na"):
            CreditDefaultSwap.from_convention("snac", 100.0, params)
        with pytest.raises(TypeError, match="bool"):
            CreditDefaultSwap.from_convention("isda_na", True, params)
        with pytest.raises(TypeError):
            CreditDefaultSwap.from_convention("isda_na", None, params)
        with pytest.raises(ValueError, match=r"(?i)recovery"):
            CreditDefaultSwap.from_convention("isda_na", 100.0, {**params, "recovery_rate": 1.5})
        with pytest.raises(ValueError, match="end"):
            CreditDefaultSwap.from_convention(
                "isda_na", 100.0, {key: value for key, value in params.items() if key != "end"}
            )
        with pytest.raises(ValueError, match=r"(?i)date"):
            CreditDefaultSwap.from_convention("isda_na", 100.0, {**params, "start": "2030-03-20"})

    def test_builder_repr_reports_consumption(self) -> None:
        builder = CreditDefaultSwap.builder().id("CDS-R").notional(Money(1_000_000.0, USD)).side("pay")
        assert repr(builder) == "CreditDefaultSwapBuilder(consumed=False)"

    def test_iso_string_dates_and_margin_spec_dict(self) -> None:
        premium, protection = _cds_legs()
        cds = (
            CreditDefaultSwap
            .builder()
            .include_valuation_date_cashflows(False)
            .id("CDS-ISO")
            .notional(Money(1_000_000.0, USD))
            .side("receive")
            .convention("isda_eu")
            .premium_leg(premium)
            .protection_leg(protection)
            .protection_effective_date("2024-06-20")
            .valuation_convention("isda_dirty")
            .build()
        )
        assert cds.protection_effective_date == datetime.date(2024, 6, 20)
        assert cds.valuation_convention == "isda_dirty"
        assert cds.doc_clause_effective == "mm14"

    def test_pickle_round_trip(self) -> None:
        cds = CreditDefaultSwap.example()
        assert pickle.loads(pickle.dumps(cds)).to_json() == cds.to_json()  # noqa: S301


class TestCdsIndex:
    def test_from_preset_mirrors_rust(self) -> None:
        preset = CdsIndexParams.cdx_na_ig(42, 1, 100.0)
        assert preset == CdsIndexParams("CDX.NA.IG", 42, 1, Bps(100.0), num_constituents=125)
        index = CdsIndex.from_preset(
            preset,
            {
                "id": "CDX-IG-42-5Y",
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
        assert index.index_name == "CDX.NA.IG"
        assert index.series == 42
        assert index.version == 1
        assert index.num_constituents == 125
        assert index.index_factor == 1.0
        assert index.pricing == "single_curve"
        assert index.constituents == []
        assert index.convention == "isda_na"
        assert isinstance(index.premium_leg, PremiumLegSpec)

        index = index.to_builder().settlement({"as_of": "2024-06-20", "events": [], "earned": []}).build()
        market = _credit_market()
        result = price_instrument(index, market, "2024-06-20", metrics=["risky_pv01", "par_spread", "cs01"])
        assert math.isfinite(result.price)
        assert result["risky_pv01"] > 0.0
        assert 40.0 < result["par_spread"] < 80.0
        assert math.isfinite(result["cs01"])

    def test_example_prices(self) -> None:
        index = CdsIndex.example()
        assert index.id == "CDX-IG-42"
        index = index.to_builder().settlement({"as_of": "2024-06-20", "events": [], "earned": []}).build()
        result = price_instrument(index, _credit_market(), "2024-06-20", "hazard_rate")
        assert math.isfinite(result.price)

    def test_constituents_accept_typed_and_dict_not_json_text(self) -> None:
        row = CdsIndexConstituent("ACME-CORP", 0.4, "CORP-HAZARD", 0.5)
        other = CdsIndexConstituent("BETA-CORP", 0.4, "BETA-HAZARD", 0.5)
        as_dicts = [json.loads(row.to_json()), json.loads(other.to_json())]
        premium, protection = _cds_legs()

        def build(constituents: object) -> CdsIndex:
            return (
                CdsIndex
                .builder()
                .include_valuation_date_cashflows(False)
                .id("CDX-CONS")
                .index_name("CDX.NA.IG")
                .series(42)
                .version(1)
                .notional(Money(10_000_000.0, USD))
                .index_factor(1.0)
                .side("pay")
                .convention("isda_na")
                .premium_leg(premium)
                .protection_leg(protection)
                .pricing("constituents")
                .constituents(constituents)
                .build()
            )

        with pytest.raises(ValueError, match="lists reference entity 'ACME-CORP' more than once"):
            build([row, row])
        typed = build([row, other])
        via_dict = build(as_dicts)
        via_json = build(json.loads(json.dumps(as_dicts)))
        assert typed.to_json() == via_dict.to_json() == via_json.to_json()
        with pytest.raises(ValueError, match="expected a sequence of CdsIndexConstituent objects or dicts, got str"):
            build(json.dumps(as_dicts))
        assert len(typed.constituents) == 2
        assert typed.constituents[0].reference_entity == "ACME-CORP"
        assert typed.constituents[0].defaulted is False
        assert pickle.loads(pickle.dumps(row)).to_json() == row.to_json()  # noqa: S301

    def test_params_reject_unknown_convention(self) -> None:
        with pytest.raises(ValueError, match="isda_na"):
            CdsIndexParams("CDX.NA.IG", 42, 1, 100.0, convention="isda_2014")

    @pytest.mark.parametrize("bad_recovery", [-0.1, 1.0, 1.5, float("nan")])
    def test_constituent_validates_recovery_rate_on_init_and_from_json(self, bad_recovery: float) -> None:
        with pytest.raises(ValueError, match="Recovery rate"):
            CdsIndexConstituent("ACME-CORP", bad_recovery, "CORP-HAZARD", 0.5)
        if math.isfinite(bad_recovery):
            payload = json.loads(CdsIndexConstituent("ACME-CORP", 0.4, "CORP-HAZARD", 0.5).to_json())
            payload["credit"]["recovery_rate"] = bad_recovery
            with pytest.raises(ValueError, match="Recovery rate"):
                CdsIndexConstituent.from_json(json.dumps(payload))


class TestCdsTranche:
    def test_authored_coupon_covers_maturity_and_retains_later_payment(self) -> None:
        params = CdsTrancheParams.gaussian_equity_tranche(
            "CDX.NA.IG", 42, Money(10_000_000.0, USD), "2024-09-20", Bps(100.0)
        )
        terms = {"first_covered_day": "2024-06-20", "settlement": TRANCHE_SETTLEMENT}
        coupon = {
            "start": "2024-06-19",
            "end": "2024-09-21",
            "payment": "2024-09-23",
            "day_count": "act_360",
            "context": {},
        }
        tranche = CdsTranche.new(
            "CDX-DATED", params, {"type": "bespoke", "slices": [coupon]}, terms, "USD-OIS", "CDX", "pay"
        )
        assert tranche.first_covered_day == datetime.date(2024, 6, 20)
        assert tranche.schedule["slices"][0]["payment"] == "2024-09-23"
        with pytest.raises(ValueError, match="maturity day"):
            CdsTranche.new(
                "CDX-DATED",
                params,
                {"type": "bespoke", "slices": [{**coupon, "end": "2024-09-20"}]},
                terms,
                "USD-OIS",
                "CDX",
                "pay",
            )

    @pytest.mark.parametrize("detach_pct", [0.5, 1.0, 1e-10])
    def test_literal_subpercent_detachment(self, detach_pct: float) -> None:
        params = CdsTrancheParams(
            index_name="CDX.NA.IG",
            series=42,
            index_version=1,
            copula={"type": "explicit", "spec": {"type": "gaussian"}},
            attach_pct=0.0,
            detach_pct=detach_pct,
            notional=Money(1.0, USD),
            maturity="2029-12-20",
            coupon_bp=100.0,
            credit_events=[],
        )
        tranche = CdsTranche.new(
            "CDX-THIN",
            params,
            TRANCHE_SCHEDULE,
            {"first_covered_day": "2024-06-20", "settlement": TRANCHE_SETTLEMENT},
            "USD-OIS",
            "CDX.NA.IG.HAZARD",
            "pay",
        )
        assert CdsTranche.from_json(tranche.to_json()).detach_pct == detach_pct

    def test_new_and_example(self) -> None:
        params = CdsTrancheParams.gaussian_mezzanine_tranche(
            "CDX.NA.IG", 42, Money(10_000_000.0, USD), "2029-12-20", Bps(100.0)
        )
        assert (params.attach_pct, params.detach_pct) == (3.0, 7.0)
        assert params.coupon_bp == 100.0
        tranche = CdsTranche.new(
            "CDX-42-3X7",
            params,
            TRANCHE_SCHEDULE,
            {"first_covered_day": "2024-06-20", "settlement": TRANCHE_SETTLEMENT},
            "USD-OIS",
            "CDX.NA.IG.HAZARD",
            "pay",
        )
        assert tranche.side == "pay"
        assert tranche.schedule == TRANCHE_SCHEDULE
        assert tranche.first_covered_day == datetime.date(2024, 6, 20)
        assert tranche.settlement == TRANCHE_SETTLEMENT
        assert tranche.maturity == datetime.date(2029, 12, 20)
        assert tranche.upfront is None

        example = CdsTranche.example()
        assert (example.attach_pct, example.detach_pct) == (0.0, 3.0)
        assert example.to_dict()["index_name"] == "CDX.NA.IG"

    def test_builder_new_setters(self) -> None:
        tranche = (
            CdsTranche
            .builder()
            .id("CDX-BLD")
            .index_name("CDX.NA.IG")
            .series(42)
            .credit_events([])
            .copula({"type": "explicit", "spec": {"type": "gaussian"}})
            .attach_pct(3.0)
            .detach_pct(7.0)
            .notional(Money(10_000_000.0, USD))
            .maturity("2029-06-20")
            .coupon_bp(Bps(100.0))
            .schedule(TRANCHE_SCHEDULE)
            .first_covered_day(datetime.date(2024, 6, 20))
            .settlement(TRANCHE_SETTLEMENT)
            .discount_curve_id("USD-OIS")
            .credit_index_id("CDX-IG-42-CURVE")
            .side("pay")
            .upfront(("2024-06-25", Money(100_000.0, USD)))
            .attributes(Attributes())
            .build()
        )
        assert tranche.coupon_bp == 100.0
        assert tranche.upfront[0] == datetime.date(2024, 6, 25)
        assert tranche.schedule == TRANCHE_SCHEDULE
        assert tranche.settlement == TRANCHE_SETTLEMENT
        with pytest.raises(ValueError, match=r"loss|event|principal"):
            CdsTrancheParams(
                index_name="CDX.NA.IG",
                series=42,
                index_version=1,
                copula={"type": "explicit", "spec": {"type": "gaussian"}},
                attach_pct=0.0,
                detach_pct=3.0,
                notional=Money(1.0, USD),
                maturity="2029-12-20",
                coupon_bp=100.0,
                credit_events=[{"date": "2024-01-02", "loss": 2.0, "recovered": 0.0, "exited_issuers": []}],
            )

    @pytest.mark.parametrize(
        "preset", [CdsTrancheParams.gaussian_equity_tranche, CdsTrancheParams.gaussian_mezzanine_tranche]
    )
    def test_tranche_presets_reject_invalid_terms(
        self, preset: Callable[[str, int, Money, str, float], CdsTrancheParams]
    ) -> None:
        with pytest.raises(ValueError, match="notional"):
            preset("CDX.NA.IG", 42, Money(-1.0, USD), "2029-12-20", 100.0)
        with pytest.raises(ValueError, match="coupon_bp"):
            preset("CDX.NA.IG", 42, Money(1.0, USD), "2029-12-20", float("nan"))


class TestConvertibleBond:
    def test_example_and_accessors(self) -> None:
        bond = ConvertibleBond.example()
        assert bond.conversion_ratio == 25.0
        assert bond.effective_conversion_ratio == 25.0
        assert isinstance(bond.conversion, ConversionSpec)
        assert bond.conversion.policy == "voluntary"
        assert bond.spot_id == "TECH"
        assert bond.credit_curve_id == "USD-CREDIT-BBB"
        assert bond.call_put is None
        assert "fixed" in bond.cashflow_spec
        assert bond.issue_date == datetime.date(2024, 1, 15)
        mandatory = ConvertibleBond.example_mandatory()
        assert isinstance(mandatory.call_put, CallPutSchedule)
        assert mandatory.soft_call_trigger["threshold_pct"] == 130.0

    def test_conversion_spec_requires_the_terms_rust_requires(self) -> None:
        """Rust ``ConversionSpec`` has no default policy / anti-dilution / dividend term (VALB-003)."""
        terms = {"policy": "voluntary", "anti_dilution": "none", "dividend_adjustment": "none"}
        for missing in terms:
            partial = {key: value for key, value in terms.items() if key != missing}
            with pytest.raises(TypeError, match=missing):
                ConversionSpec(ratio=20.0, **partial)  # type: ignore[call-arg]
        spec = ConversionSpec(ratio=20.0, **terms)  # type: ignore[arg-type]
        assert ConversionSpec.from_json(spec.to_json()).to_json() == spec.to_json()

    def test_conversion_accepts_typed_and_dict_not_json_text(self) -> None:
        spec = ConversionSpec(ratio=20.0, policy="voluntary", anti_dilution="full_ratchet", dividend_adjustment="none")
        as_dict = json.loads(spec.to_json())

        def build(conversion: object) -> ConvertibleBond:
            return (
                ConvertibleBond
                .builder()
                .id("CONV-X")
                .notional(Money(1_000.0, USD))
                .issue_date("2024-01-15")
                .maturity("2029-01-15")
                .quote_compounding("semi_annual")
                .discount_curve_id("USD-OIS")
                .conversion(conversion)
                .cashflow_spec(ConvertibleBond.example().cashflow_spec)
                .spot_id("ACME")
                .vol_surface_id("ACME-VOL")
                .build()
            )

        assert build(spec).to_json() == build(as_dict).to_json() == build(json.loads(json.dumps(as_dict))).to_json()
        with pytest.raises(ValueError, match="invalid conversion: invalid type: string"):
            build(json.dumps(as_dict))
        assert build(spec).conversion.anti_dilution == "full_ratchet"

    @pytest.mark.parametrize("field", ["ratio", "price"])
    @pytest.mark.parametrize(
        "invalid", [math.nan, math.inf, -math.inf], ids=["nan", "positive_infinity", "negative_infinity"]
    )
    def test_typed_conversion_rejects_nonfinite_terms_at_construction(self, field: str, invalid: float) -> None:
        with pytest.raises(ValueError, match=f"conversion {field}"):
            ConversionSpec(
                ratio=invalid if field == "ratio" else 20.0,
                price=invalid if field == "price" else 50.0,
                policy="voluntary",
                anti_dilution="none",
                dividend_adjustment="none",
            )

    def test_conversion_policy_has_explicit_label_and_dict_forms(self) -> None:
        terms = {"anti_dilution": "none", "dividend_adjustment": "none"}
        assert ConversionSpec(ratio=20.0, policy="voluntary", **terms).policy == "voluntary"
        tagged = {"mandatory_on": "2027-03-15"}
        assert ConversionSpec(ratio=20.0, policy=tagged, **terms).policy == tagged
        for policy in [json.dumps("voluntary"), json.dumps(tagged), "{", "unknown"]:
            with pytest.raises(ValueError, match="conversion policy"):
                ConversionSpec(ratio=20.0, policy=policy, **terms)
        with pytest.raises(TypeError, match="policy"):
            ConversionSpec(ratio=20.0, policy=[], **terms)  # type: ignore[arg-type]

    def test_structured_inputs_refuse_json_text(self) -> None:
        events = [
            {
                "date": "2026-01-15",
                "new_issue_price": 10.0,
                "new_shares_issued": 100.0,
                "shares_outstanding_before": 1000.0,
            }
        ]
        terms = {"ratio": 20.0, "policy": "voluntary", "anti_dilution": "none", "dividend_adjustment": "none"}
        typed = ConversionSpec(dilution_events=events, **terms)
        from_json = ConversionSpec(dilution_events=json.loads(json.dumps(events)), **terms)
        assert typed.to_json() == from_json.to_json()
        with pytest.raises(ValueError, match="invalid dilution_events: invalid type: string"):
            ConversionSpec(dilution_events=json.dumps(events), **terms)
        for malformed in ["[", "voluntary", json.dumps("voluntary")]:
            with pytest.raises(ValueError, match="conversion"):
                ConvertibleBond.builder().conversion(malformed)
            with pytest.raises(ValueError, match="calls"):
                CallPutSchedule(calls=malformed)
        with pytest.raises(ValueError, match="dilution_events"):
            ConversionSpec(dilution_events="[", **terms)

    def test_call_put_schedule_pickles_and_round_trips(self) -> None:
        sched = CallPutSchedule(
            calls=[{"start": "2026-01-15", "end": "2029-01-15", "price_pct_of_par": 101.0}],
            puts=[{"start": "2027-01-15", "end": "2027-01-15", "price_pct_of_par": 100.0}],
        )
        assert len(sched.calls) == 1
        assert sched.puts[0]["price_pct_of_par"] == 100.0
        assert pickle.loads(pickle.dumps(sched)).to_json() == sched.to_json()  # noqa: S301
        bond = (
            ConvertibleBond
            .builder()
            .id("CONV-CP")
            .notional(Money(1_000.0, USD))
            .issue_date("2024-01-15")
            .maturity("2029-01-15")
            .quote_compounding("semi_annual")
            .discount_curve_id("USD-OIS")
            .spot_id("ACME-EQ")
            .vol_surface_id("ACME-EQ-VOL")
            .conversion(
                ConversionSpec(price=50.0, policy="voluntary", anti_dilution="none", dividend_adjustment="none")
            )
            .cashflow_spec(ConvertibleBond.example().cashflow_spec)
            .call_put(sched)
            .soft_call_trigger({"threshold_pct": 130.0, "observation_days": 30, "required_days_above": 20})
            .build()
        )
        assert bond.call_put.to_json() == sched.to_json()
        assert bond.conversion_ratio == 20.0
        assert bond.soft_call_trigger["required_days_above"] == 20

    def test_invalid_conversion_raises_value_error(self) -> None:
        with pytest.raises(ValueError, match="invalid conversion"):
            ConvertibleBond.builder().conversion({"ratio": 20.0, "policy": "Voluntary"})  # schema-rejection-test


class TestEquityOption:
    def test_example_prices_and_greeks(self) -> None:
        option = EquityOption.example()
        assert option.underlying_ticker == "SPX"
        assert option.strike == 4500.0
        assert option.expiry == datetime.date(2024, 6, 21)
        assert option.day_count == DayCount.ACT_365F
        assert option.settlement == "cash"
        assert option.exercise is None
        assert option.div_yield_id == "EQUITY-DIVYIELD"
        assert option.discrete_dividends == []
        assert option.exercise_dates is None

        market = _equity_market()
        # QuantLib 1.43 BlackCalculator, 158 ACT/365F days, rates 4%/1%
        # and SPX 4600. Compare USD premium and the full 100-share delta.
        result = price_instrument(option, market, "2024-01-15", metrics=["delta"])
        assert result.price == pytest.approx(32_309.871346251657, abs=1e-8)
        greeks = standard_option_greeks(option, market, "2024-01-15")
        assert greeks == standard_option_greeks(json.loads(option.to_json()), market, "2024-01-15")
        assert greeks["delta"] == pytest.approx(62.71508985333137, abs=1e-10)
        assert result["delta"] == pytest.approx(62.71508985333137, abs=1e-10)
        implied = option.implied_vol(
            _equity_market(vol=0.31),
            "2024-01-15",
            32_309.871346251657,
            {"max_vol": 5.0, "vol_tol": 1e-12, "price_abs_tol": 1e-8, "price_rel_tol": 1e-10, "max_iterations": 100},
        )
        assert implied == pytest.approx(0.2, abs=1e-8)

    def test_price_instrument_and_greeks_share_extras(self) -> None:
        from finstack_quant.core.config import FinstackConfig
        from finstack_quant.valuations.instruments import PriceExtras

        option = EquityOption.example()
        market = _equity_market()
        config = FinstackConfig(rounding_mode="floor")
        config = config.with_output_scale("USD", 0)
        extras = PriceExtras(
            config=config,
            metric_pricing_overrides={"theta_period": {"count": 1, "unit": "months"}},
        )
        assert extras.config.get_output_scale("USD") == 0

        theta = price_instrument(option, market, "2024-01-15", metrics=["theta"], extras=extras)["theta"]
        greeks = standard_option_greeks(option, market, "2024-01-15", extras=extras)
        assert theta == pytest.approx(greeks["theta"])
        assert theta != pytest.approx(price_instrument(option, market, "2024-01-15", metrics=["theta"])["theta"])

    # QuantLib BlackCalculator and an independent NumPy Leisen-Reimer
    # rollback on 237 ACT/360 steps with the USD 20 cash dividend at step
    # 90, Bermudan exercise at step 99 and ACT/365F discount factors.
    @pytest.mark.parametrize(
        ("style", "premium"),
        [("european", 16_729.609108329576), ("american", 17_265.15717354061), ("bermudan", 16_893.118514753678)],
    )
    def test_equity_iv_uses_active_exercise_and_day_count(self, style: str, premium: float) -> None:
        option = (
            EquityOption
            .builder()
            .id("EQ-AUDIT-IV")
            .underlying_ticker("SPX")
            .strike(4500.0)
            .option_type("put")
            .exercise_style(style)
            .expiry("2024-06-21")
            .day_count("act_360")
            .settlement("cash")
            .quantity(100.0)
            .currency("USD")
            .discount_curve_id("USD-OIS")
            .spot_id("EQUITY-SPOT")
            .vol_surface_id("EQUITY-VOL")
            .discrete_dividends([
                {
                    "event_id": "div-1",
                    "ex_date": "2024-03-15",
                    "pay_date": "2024-03-15",
                    "amount": {"amount": "20.0", "currency": "USD"},
                }
            ])
            .exercise_dates([datetime.date(2024, 3, 21), datetime.date(2024, 6, 21)])
            .build()
        )
        price = price_instrument(option, _equity_market(DayCount.ACT_360), "2024-01-15").price
        assert price == pytest.approx(premium, abs=1e-6)
        market = _equity_market(DayCount.ACT_360, vol=0.31)
        controls = {
            "max_vol": 5.0,
            "vol_tol": 1e-12,
            "price_abs_tol": 1e-8,
            "price_rel_tol": 1e-10,
            "max_iterations": 100,
        }
        if style == "european":
            assert option.implied_vol(market, "2024-01-15", premium, controls) == pytest.approx(0.2, abs=1e-7)
            with pytest.raises(ValueError, match="target_price to match the sign of quantity"):
                option.implied_vol(market, "2024-01-15", -1.0, controls)
            for non_finite in [float("nan"), float("inf")]:
                with pytest.raises(ValueError, match="finite PV and finite non-zero quantity"):
                    option.implied_vol(market, "2024-01-15", non_finite, controls)
            with pytest.raises(ValueError, match="live, unexercised"):
                option.implied_vol(market, "2024-06-21", premium, controls)
        else:
            with pytest.raises(ValueError, match="equity implied_vol requires a live European Black-Scholes option"):
                option.implied_vol(market, "2024-01-15", premium, controls)

    def test_european_defaults_match_rust(self) -> None:
        option = EquityOption.european({
            "id": "AAPL-C",
            "ticker": "AAPL",
            "strike": 200.0,
            "expiry": "2025-06-20",
            "quantity": 100.0,
            "currency": "EUR",
            "option_type": "call",
            "discount_curve_id": "EUR-OIS",
        })
        assert option.option_type == "call"
        assert option.exercise_style == "european"
        assert option.spot_id == "AAPL-SPOT"
        assert option.vol_surface_id == "AAPL-VOL"
        assert option.quantity == 100.0
        assert option.currency == "EUR"
        assert option.discount_curve_id == "EUR-OIS"
        assert option.div_yield_id is None
        market = MarketContext().insert(_discount("EUR-OIS", 0.03))
        market.insert_price("AAPL-SPOT", 205.0, currency="EUR")
        market.insert(
            VolSurface(
                "AAPL-VOL",
                [0.5, 2.0],
                [180.0, 220.0],
                [[0.2, 0.3], [0.2, 0.3]],
                secondary_axis="strike",
                quote_type="black_lognormal",
                interpolation_mode="vol",
                expiry_clock=VolatilityClock(BASE, DayCount.ACT_365F),
            )
        )
        price = price_instrument(option, market, BASE)
        assert price.currency == "EUR"
        # QuantLib BlackCalculator on 205 spot, 3% EUR and 25% strike volatility.
        assert price.price == pytest.approx(3127.8809897146816, abs=1e-8)
        with pytest.raises(ValueError, match="discount_curve_id"):
            EquityOption.european({
                "id": "AAPL-C",
                "ticker": "AAPL",
                "strike": 200.0,
                "expiry": "2025-06-20",
                "quantity": 100.0,
                "currency": "EUR",
                "option_type": "call",
            })
        put = EquityOption.european({
            "id": "AAPL-P",
            "ticker": "AAPL",
            "strike": 180.0,
            "expiry": "2025-06-20",
            "quantity": 100.0,
            "currency": "USD",
            "option_type": "put",
            "discount_curve_id": "USD-OIS",
        })
        assert put.option_type == "put"
        assert put.settlement == "cash"

    def test_builder_day_count_and_repr(self) -> None:
        builder = (
            EquityOption
            .builder()
            .id("EQ-R")
            .underlying_ticker("AAPL")
            .strike(200.0)
            .option_type("call")
            .expiry("2025-06-20")
            .day_count("act_360")
            .settlement("cash")
            .quantity(100.0)
            .currency("USD")
            .discount_curve_id("USD-OIS")
            .spot_id("AAPL")
            .vol_surface_id("AAPL-VOL")
        )
        assert repr(builder) == "EquityOptionBuilder(consumed=False)"
        option = builder.build()
        assert option.day_count == DayCount.ACT_360
        assert option.strike == 200.0
        assert repr(option).startswith('EquityOption(id="EQ-R",')


class TestFxForward:
    def test_example_prices_and_market_forward(self) -> None:
        fwd = FxForward.example()
        assert fwd.base_currency == "EUR"
        assert fwd.quote_currency == "USD"
        assert fwd.contract_rate == 1.12
        assert fwd.maturity == datetime.date(2025, 6, 15)
        assert fwd.quoted_spot is None
        market = _fx_market()
        result = price_instrument(fwd, market, "2025-01-15")
        # Covered interest parity for 151 days, cash EURUSD 1.10, 4% USD,
        # 2% EUR and EUR 1m bought at 1.12.
        assert result.price == pytest.approx(-10_682.627561995834, abs=1e-8)
        forward = fwd.market_forward_rate(market, "2025-01-15")
        assert forward == pytest.approx(1.1091391261651593, abs=1e-12)

    def test_from_trade_date_and_forward_points(self) -> None:
        params = {
            "id": "EURUSD-3M",
            "base_currency": "EUR",
            "quote_currency": "USD",
            "trade_date": "2025-01-15",
            "tenor": Tenor.parse("3M"),
            "notional": Money(1_000_000.0, "EUR"),
            "contract_rate": 1.10,
            "domestic_discount_curve_id": "USD-OIS",
            "foreign_discount_curve_id": "EUR-OIS",
            "base_calendar_id": "weekends_only",
            "quote_calendar_id": "weekends_only",
            "settlement_days": 2,
            "business_day_convention": "modified_following",
            "preserve_business_eom": False,
        }
        fwd = FxForward.from_trade_date(params)
        assert fwd.contract_rate == pytest.approx(1.10)
        assert fwd.maturity == datetime.date(2025, 4, 17)
        for key in ("settlement_days", "base_calendar_id", "business_day_convention", "preserve_business_eom"):
            missing = {name: value for name, value in params.items() if name != key}
            with pytest.raises(ValueError, match=key):
                FxForward.from_trade_date(missing)

        with_points = fwd.with_forward_points(1.10, 0.0025)
        assert with_points.contract_rate == pytest.approx(1.1025)
        with_pips = fwd.with_forward_pips(1.10, 25.0, FxPairConvention("EUR", "USD", 0.0001))
        assert with_pips.contract_rate == pytest.approx(1.1025)
        with pytest.raises(ValueError, match=r"spot_rate must be positive"):
            fwd.with_forward_points(-1.0, 0.0)


class TestFxOption:
    def test_example_getters(self) -> None:
        opt = FxOption.example()
        assert opt.option_type == "call"
        assert opt.strike == 1.12
        assert opt.delta_convention == {"premium_currency": "USD"}
        assert opt.day_count == DayCount.ACT_365F
        assert opt.notional.currency == EUR

    def test_european_and_pricing(self) -> None:
        opt = FxOption.european({
            "id": "EURUSD-CALL",
            "base_currency": "EUR",
            "quote_currency": "USD",
            "strike": 1.12,
            "expiry": "2025-06-15",
            "notional": Money(1_000_000.0, "EUR"),
            "domestic_discount_curve_id": "USD-OIS",
            "foreign_discount_curve_id": "EUR-OIS",
            "vol_surface_id": "EURUSD-VOL",
            "option_type": "call",
            "spot_basis": {"type": "cash"},
            "delivery": {"type": "cash_at_expiry"},
            "delta_convention": {"premium_currency": "USD"},
        })
        assert opt.domestic_discount_curve_id == "USD-OIS"
        assert opt.foreign_discount_curve_id == "EUR-OIS"
        with pytest.raises(ValueError, match="foreign_discount_curve_id"):
            FxOption.european({
                "id": "EURUSD-CALL",
                "base_currency": "EUR",
                "quote_currency": "USD",
                "strike": 1.12,
                "expiry": "2025-06-15",
                "notional": Money(1_000_000.0, "EUR"),
                "domestic_discount_curve_id": "USD-OIS",
                "vol_surface_id": "EURUSD-VOL",
                "option_type": "call",
                "spot_basis": {"type": "cash"},
                "delivery": {"type": "cash_at_expiry"},
                "delta_convention": {"premium_currency": "USD"},
            })
        market = _fx_market()
        # QuantLib 1.43 BlackCalculator, 151 ACT/365F days, EURUSD 1.10,
        # USD/EUR rates 4%/2%, EUR 1m notional and USD premium.
        result = price_instrument(opt, market, "2025-01-15")
        assert result.price == pytest.approx(23_106.07324729081, abs=1e-8)
        greeks = standard_option_greeks(opt, market, "2025-01-15")
        assert greeks["delta"] == pytest.approx(448_773.4593981499, abs=1e-7)
        implied = opt.implied_vol(
            _fx_market(vol=0.18),
            "2025-01-15",
            23_106.07324729081,
            {"max_vol": 5.0, "vol_tol": 1e-12, "price_abs_tol": 1e-8, "price_rel_tol": 1e-10, "max_iterations": 100},
        )
        assert implied == pytest.approx(0.1, abs=1e-8)

    def test_builder_day_count_and_attributes(self) -> None:
        opt = (
            FxOption
            .builder()
            .spot_basis({"type": "cash"})
            .delivery({"type": "cash_at_expiry"})
            .id("FXO-B")
            .base_currency("EUR")
            .quote_currency(USD)
            .strike(1.1)
            .option_type("put")
            .delta_convention({"premium_currency": "USD"})
            .expiry("2025-06-15")
            .day_count("act_360")
            .notional(Money(1_000_000.0, EUR))
            .domestic_discount_curve_id("USD-OIS")
            .foreign_discount_curve_id("EUR-OIS")
            .vol_surface_id("EURUSD-VOL")
            .attributes({"meta": {"book": "fx"}})
            .build()
        )
        assert opt.day_count == DayCount.ACT_360
        assert opt.attributes.get_meta("book") == "fx"
        assert opt.option_type == "put"

    def test_attributes_take_the_rust_serde_dict(self) -> None:
        """``.attributes`` deserializes the ``to_dict()`` form; flat dicts are rejected (VALA-005)."""

        def build(attributes: object) -> FxOption:
            return (
                FxOption
                .builder()
                .spot_basis({"type": "cash"})
                .delivery({"type": "cash_at_expiry"})
                .id("FXO-A")
                .base_currency("EUR")
                .quote_currency(USD)
                .strike(1.1)
                .option_type("call")
                .delta_convention({"premium_currency": "USD"})
                .expiry("2025-06-15")
                .day_count("act_365f")
                .notional(Money(1_000_000.0, EUR))
                .domestic_discount_curve_id("USD-OIS")
                .foreign_discount_curve_id("EUR-OIS")
                .vol_surface_id("EURUSD-VOL")
                .attributes(attributes)
                .build()
            )

        serde_form = FxForward.example().to_dict()["attributes"]
        assert serde_form == {"tags": ["fx"], "meta": {"pair": "EURUSD"}}
        assert build(serde_form).to_dict()["attributes"] == serde_form
        assert build({"meta": {"tags": "x"}}).attributes.get_meta("tags") == "x"
        with pytest.raises(ValueError, match="unknown field `desk`"):
            build({"desk": "fx"})
        with pytest.raises(ValueError, match="attributes"):
            build({"meta": {"k": 1}})
        with pytest.raises(TypeError, match="attributes"):
            build(["fx"])


@pytest.mark.parametrize("kind", ["conversion", "call_put", "constituent"])
def test_plain_spec_wire_methods_preserve_bytes_errors_and_pickle(kind: str) -> None:
    values = {
        "conversion": ConversionSpec(ratio=20.0, policy="voluntary", anti_dilution="none", dividend_adjustment="none"),
        "call_put": CallPutSchedule(calls=[], puts=[]),
        "constituent": CdsIndexConstituent("ACME-CORP", 0.4, "CORP-HAZARD", 0.5),
    }
    value = values[kind]
    cls = type(value)
    wire = value.to_json()
    assert cls.from_json(wire).to_json() == wire
    assert pickle.loads(pickle.dumps(value)).to_json() == wire  # noqa: S301
    with pytest.raises(ValueError, match=f"invalid {cls.__name__} JSON") as error:
        cls.from_json("{")
    assert str(error.value) == (
        f"Validation error: invalid {cls.__name__} JSON: JSON parse error at line 1, column 1: "
        "EOF while parsing an object at line 1 column 1"
    )
    if kind == "call_put":
        assert wire == '{"calls":[],"puts":[]}'
