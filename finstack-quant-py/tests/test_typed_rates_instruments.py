"""Typed InterestRateSwap / FixedLegSpec / FloatLegSpec bindings."""

from __future__ import annotations

import datetime
import json
import pickle

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    FixedLegSpec,
    FloatLegSpec,
    InterestRateSwap,
    TermLoan,
    price_instrument,
)
from tests.tests_typed_helpers import build_irs as _payer_swap

# Every serde wire value of the Rust `BusinessDayConvention` enum
# (`#[serde(rename_all = "snake_case")]` over Unadjusted/Following/
# ModifiedFollowing/Preceding/ModifiedPreceding). Kept in sync manually with
# `finstack-quant/core/src/dates/calendar/business_days.rs`; a stub `Literal`
# that drifts from this set is exactly the bug this test guards against.
_VALID_BDC_VALUES = (
    "unadjusted",
    "following",
    "modified_following",
    "preceding",
    "modified_preceding",
)

# Every canonical snake_case serde wire value of the Rust `StubKind` enum.
# Kept in sync manually with
# `finstack-quant/core/src/dates/schedule_iter.rs`; a stub `Literal` that
# drifts from this set is exactly the bug this test guards against.
_VALID_STUB_VALUES = (
    "none",
    "short_front",
    "short_back",
    "long_front",
    "long_back",
)


def _market_json() -> str:
    return json.dumps({
        "schema_version": 1,
        "curves": [
            {
                "type": "discount",
                "id": "USD-OIS",
                "base": "2024-01-01",
                "day_count": "act_360",
                "knot_points": [[0.0, 1.0], [5.0, 0.90], [10.0, 0.80]],
                "interp_style": "monotone_convex",
                "extrapolation": "extend",
            },
            {
                "type": "forward",
                "id": "USD-SOFR-3M",
                "base": "2024-01-01",
                "day_count": "act_360",
                "index_tenor": {"count": 3, "unit": "months"},
                # Forward rate rising linearly from 4% to 4.5% over 10y.
                "knot_points": [
                    [0.0, 1.0],
                    [1.0, 0.9605492718147032],
                    [2.0, 0.922193691444608],
                    [3.0, 0.884927109069083],
                    [4.0, 0.8487420218802068],
                    [5.0, 0.8136296434440143],
                    [6.0, 0.7795799733847004],
                    [7.0, 0.7465818671739359],
                    [8.0, 0.7146231058160573],
                    [9.0, 0.6836904652289411],
                    [10.0, 0.6537697851298473],
                ],
                "interp_style": "log_linear",
                "extrapolation": "extend",
            },
        ],
        "fx": None,
        "surfaces": [],
        "prices": {},
        "series": [],
        "inflation_indices": [],
        "dividends": [],
        "credit_indices": [],
        "fx_delta_vol_surfaces": [],
        "vol_cubes": [],
        "hierarchy": None,
    })


def _payer_swap_hand_written_json() -> str:
    """Hand-authored instrument envelope for the same economic swap as `_payer_swap`.

    Deliberately NOT derived from `InterestRateSwap.to_json()` — this is the
    independent side of the typed-vs-JSON comparison. If Rust's envelope
    serializer ever mis-maps a field, this literal (built directly from the
    canonical `FixedLegSpec`/`FloatLegSpec`/`InterestRateSwap` struct
    definitions and their serde wire names) will diverge from the typed path
    instead of silently matching it.
    """
    return json.dumps({
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "interest_rate_swap",
            "spec": {
                "id": "IRS-1",
                "notional": {"amount": "10000000", "currency": "USD"},
                "side": "pay",
                "fixed_leg": {
                    "discount_curve_id": "USD-OIS",
                    "rate": "0.04",
                    "frequency": {"count": 6, "unit": "months"},
                    "day_count": "30_360",
                    "business_day_convention": "modified_following",
                    "calendar_id": None,
                    "stub": "short_front",
                    "start": "2024-01-15",
                    "end": "2029-01-15",
                    "payment_lag_days": 0,
                    "end_of_month": False,
                },
                "float_leg": {
                    "discount_curve_id": "USD-OIS",
                    "index_id": "USD-SOFR-3M",
                    "forward_curve_id": "USD-SOFR-3M",
                    "spread_bp": "0",
                    "frequency": {"count": 3, "unit": "months"},
                    "day_count": "act_360",
                    "business_day_convention": "modified_following",
                    "calendar_id": None,
                    "stub": "short_front",
                    "reset_lag_days": 0,
                    "fixing_calendar_id": None,
                    "start": "2024-01-15",
                    "end": "2029-01-15",
                    "compounding": "simple",
                    "payment_lag_days": 0,
                    "end_of_month": False,
                },
                "attributes": {},
            },
        },
    })


def _without_timestamp(result: ValuationResult) -> dict[str, object]:
    parsed = json.loads(result.to_json())
    parsed["meta"].pop("timestamp", None)
    return parsed


class TestInterestRateSwapTyped:
    def test_builder_produces_swap_with_id(self) -> None:
        swap = _payer_swap()
        assert swap.id == "IRS-1"
        assert "IRS-1" in repr(swap)

    def test_to_json_is_tagged(self) -> None:
        payload = json.loads(_payer_swap().to_json())
        assert payload["instrument"]["type"] == "interest_rate_swap"
        assert payload["instrument"]["spec"]["id"] == "IRS-1"

    def test_from_json_rejects_wrong_type(self) -> None:
        with pytest.raises(ValueError, match="interest_rate_swap"):
            InterestRateSwap.from_json(TermLoan.example().to_json())

    def test_builder_missing_required_field_raises(self) -> None:
        with pytest.raises(ValueError, match="missing required field"):
            InterestRateSwap.builder().id("IRS-BAD").build()

    def test_invalid_side_raises_value_error(self) -> None:
        with pytest.raises(ValueError, match="invalid side"):
            InterestRateSwap.builder().side("sideways")

    def test_typed_pv_equals_json_pv(self) -> None:
        """Payer IRS: typed path and an independently hand-written JSON payload produce identical ValuationResult.

        The JSON side is NOT derived from ``swap.to_json()`` (that would make
        both sides call the same Rust serializer, so a bug inside
        the envelope serializer's own field mapping would be identically wrong on
        both sides and pass). See `_payer_swap_hand_written_json`.
        """
        swap = _payer_swap()
        market = MarketContext.from_json(_market_json())
        typed = price_instrument(swap, market, "2024-01-01", "discounting")
        via_json = price_instrument(json.loads(_payer_swap_hand_written_json()), market, "2024-01-01", "discounting")
        assert _without_timestamp(typed) == _without_timestamp(via_json)
        with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
            price_instrument(_payer_swap_hand_written_json(), market, "2024-01-01", "discounting")

    def test_builder_setters_accept_keyword_value(self) -> None:
        """Every builder setter's `value` parameter name must match its text_signature."""
        start = datetime.date(2024, 1, 15)
        end = datetime.date(2029, 1, 15)
        fixed = FixedLegSpec(
            discount_curve_id="USD-OIS",
            rate="0.04",
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            business_day_convention="modified_following",
            start=start,
            end=end,
        )
        float_leg = FloatLegSpec(
            discount_curve_id="USD-OIS",
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp="0",
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            start=start,
            end=end,
        )
        swap = (
            InterestRateSwap
            .builder()
            .id(value="IRS-KW")
            .notional(value=Money(10_000_000.0, Currency("USD")))
            .side(value="pay")
            .fixed_leg(value=fixed)
            .float_leg(value=float_leg)
            .build()
        )
        assert swap.id == "IRS-KW"


class TestFixedLegSpecTyped:
    def test_keyword_arguments(self) -> None:
        """Every keyword-only parameter name must match its text_signature."""
        leg = FixedLegSpec(
            discount_curve_id="USD-OIS",
            rate="0.04",
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            business_day_convention="modified_following",
            calendar_id=None,
            stub="short_front",
            payment_lag_days=0,
            end_of_month=False,
        )
        assert "0.04" in repr(leg)

    @pytest.mark.parametrize("business_day_convention", _VALID_BDC_VALUES)
    def test_every_business_day_convention_literal_value_accepted(self, business_day_convention: str) -> None:
        """Every value in the `business_day_convention` stub Literal must be a real accepted wire value."""
        leg = FixedLegSpec(
            discount_curve_id="USD-OIS",
            rate="0.04",
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            business_day_convention=business_day_convention,
        )
        assert "0.04" in repr(leg)

    @pytest.mark.parametrize("stub", _VALID_STUB_VALUES)
    def test_every_stub_literal_value_accepted(self, stub: str) -> None:
        """Every value in the `stub` Literal (including `"none"`) must be a real accepted wire value."""
        leg = FixedLegSpec(
            discount_curve_id="USD-OIS",
            rate="0.04",
            frequency=Tenor.semi_annual(),
            day_count=DayCount.THIRTY_360,
            business_day_convention="modified_following",
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            stub=stub,
        )
        assert "0.04" in repr(leg)


class TestFloatLegSpecTyped:
    @pytest.mark.parametrize("business_day_convention", _VALID_BDC_VALUES)
    def test_every_business_day_convention_literal_value_accepted(self, business_day_convention: str) -> None:
        """Every value in the `business_day_convention` stub Literal must be a real accepted wire value."""
        leg = FloatLegSpec(
            discount_curve_id="USD-OIS",
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp="0",
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            business_day_convention=business_day_convention,
        )
        assert "spread_bp=0" in repr(leg)

    @pytest.mark.parametrize("stub", _VALID_STUB_VALUES)
    def test_every_stub_literal_value_accepted(self, stub: str) -> None:
        """Every value in the `stub` Literal (including `"none"`) must be a real accepted wire value."""
        leg = FloatLegSpec(
            discount_curve_id="USD-OIS",
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp="0",
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            stub=stub,
        )
        assert "spread_bp=0" in repr(leg)

    def test_keyword_arguments(self) -> None:
        """Every keyword-only parameter name must match its text_signature."""
        leg = FloatLegSpec(
            discount_curve_id="USD-OIS",
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp="0",
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            start=datetime.date(2024, 1, 15),
            end=datetime.date(2029, 1, 15),
            business_day_convention="modified_following",
            calendar_id=None,
            stub="short_front",
            reset_lag_days=2,
            fixing_calendar_id=None,
            payment_lag_days=0,
            end_of_month=False,
        )
        assert "spread_bp=0" in repr(leg)


def test_irs_accrual_flags_round_trip_and_builder() -> None:
    from tests.tests_typed_helpers import irs_legs

    original = _payer_swap()
    assert original.adjust_fixed_accrual_dates is False
    assert original.adjust_float_accrual_dates is False
    fixed, floating = irs_legs()
    adjusted = (
        InterestRateSwap
        .builder()
        .id("IRS-ACCRUAL-FLAGS")
        .notional(original.notional)
        .side(original.side)
        .fixed_leg(fixed)
        .float_leg(floating)
        .adjust_fixed_accrual_dates(True)
        .adjust_float_accrual_dates(False)
        .build()
    )
    restored = InterestRateSwap.from_json(adjusted.to_json())
    assert restored.adjust_fixed_accrual_dates is True
    assert restored.adjust_float_accrual_dates is False


def test_inflation_linked_bond_preserves_exact_contract_during_edits() -> None:
    from decimal import Decimal

    from finstack_quant.valuations.instruments import InflationLinkedBond

    source = InflationLinkedBond.example()
    coupon = Decimal("0.025000000000000000000000001")
    changed = source.to_builder().id("TIPS-EDITED").real_coupon(coupon).lag("90D").build()
    assert changed.id == "TIPS-EDITED"
    assert changed.real_coupon == coupon
    assert changed.lag == "90D"
    assert source.lag == "3M"
    restored = InflationLinkedBond.from_json(changed.to_json())
    assert restored.real_coupon == coupon
    assert restored.to_json() == changed.to_json()


def test_bond_future_uses_typed_terms_and_live_and_final_marks() -> None:
    import json
    import pickle

    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.valuations.instruments import BondFuture, ListedFutureTerms

    initial = BondFuture.example()
    terms = ListedFutureTerms(2, 1000, "USD", 112.25, "2025-09-19", "2025-09-30", "long")
    edited = initial.to_builder().terms(terms.with_marks(112.75, 112.50)).build()
    assert price_instrument(edited, MarketContext(), "2025-09-01").value.amount == 1000.0
    assert price_instrument(edited, MarketContext(), "2025-09-23").value.amount == 500.0
    assert json.loads(initial.terms.to_json())["contracts"] == 10.0
    assert BondFuture.from_json(edited.to_json()).to_json() == edited.to_json()
    assert pickle.loads(pickle.dumps(edited.terms)).to_json() == edited.terms.to_json()  # noqa: S301
    with pytest.raises(ValueError, match="must be finite"):
        terms.with_marks(float("nan"), None)


def test_listed_future_terms_expose_every_wire_field_as_a_property() -> None:
    from finstack_quant.valuations.instruments import BondFuture, ListedFutureTerms

    terms = ListedFutureTerms(2, 1000, "USD", 112.25, "2025-09-19", "2025-09-30", "short")
    assert (terms.contracts, terms.multiplier, terms.entry_price) == (2.0, 1000.0, 112.25)
    assert terms.currency == Currency("USD")
    assert (terms.quoted_price, terms.settlement_price) == (None, None)
    assert terms.last_trading_date == datetime.date(2025, 9, 19)
    assert terms.settlement_date == datetime.date(2025, 9, 30)
    assert terms.position == "short"
    assert terms.settlement == {"type": "cash"}

    marked = terms.with_marks(112.75, 112.5)
    assert (marked.quoted_price, marked.settlement_price) == (112.75, 112.5)
    assert terms.with_contracts(5).contracts == 5.0
    physical = terms.with_settlement({"type": "physical", "asset": "UST-10Y", "quantity_per_contract": 100_000.0})
    assert physical.settlement == {"type": "physical", "asset": "UST-10Y", "quantity_per_contract": 100_000.0}

    # Each property is the value of the wire field of the same name.
    wire = json.loads(BondFuture.example().terms.to_json())
    held = BondFuture.example().terms
    assert wire["contracts"] == held.contracts
    assert wire["multiplier"] == held.multiplier
    assert wire["currency"] == str(held.currency)
    assert wire["entry_price"] == held.entry_price
    assert wire.get("quoted_price") == held.quoted_price
    assert wire.get("settlement_price") == held.settlement_price
    assert wire["last_trading_date"] == held.last_trading_date.isoformat()
    assert wire["settlement_date"] == held.settlement_date.isoformat()
    assert wire["position"] == held.position
    assert wire["settlement"] == held.settlement


def test_listed_options_use_native_typed_terms_and_preserve_price() -> None:
    from finstack_quant.core.market_data import DiscountCurve, MarketContext
    from finstack_quant.valuations.instruments import (
        EquityFutureOption,
        FutureOptionTerms,
        FxFutureOption,
        InterestRateFutureOption,
        VolatilityIndexFutureOption,
    )

    as_of = datetime.date(2026, 10, 1)
    market = MarketContext()
    for curve_id in ("USD-OIS", "EUR-OIS"):
        market.insert(
            DiscountCurve(
                curve_id,
                as_of,
                [(0.0, 1.0), (1.0, 0.96), (2.0, 0.92)],
                interp="log_linear",
                extrapolation="extend",
                day_count=DayCount.ACT_365F,
            )
        )

    for instrument in (EquityFutureOption, FxFutureOption, InterestRateFutureOption, VolatilityIndexFutureOption):
        option = instrument.example()
        terms = FutureOptionTerms(**json.loads(option.terms.to_json()))
        edited = option.to_builder().id("EDITED").terms(terms).build()
        assert option.id != edited.id
        assert json.loads(option.terms.to_json()) == json.loads(edited.terms.to_json())
        price = price_instrument(edited, market, as_of).value
        wire_price = price_instrument(json.loads(edited.to_json()), market, as_of).value
        assert price == wire_price == price_instrument(option, market, as_of).value


def test_future_option_terms_json_validates_contract_economics() -> None:
    import pickle

    from finstack_quant.valuations.instruments import FutureOptionTerms

    terms = FutureOptionTerms.example()
    restored = pickle.loads(pickle.dumps(terms))  # noqa: S301
    assert restored.to_json() == terms.to_json()
    fields = json.loads(terms.to_json())
    fields["contracts"] = 0.0
    with pytest.raises(ValueError, match="contracts and multiplier must be positive"):
        FutureOptionTerms.from_json(json.dumps(fields))


def test_other_listed_futures_roundtrip_typed_terms_at_exchange_marks() -> None:
    from finstack_quant.core.market_data import DiscountCurve, FxMatrix, MarketContext
    from finstack_quant.valuations.instruments import (
        EquityFuture,
        FxFuture,
        InterestRateFuture,
        VolatilityIndexFuture,
    )

    as_of = datetime.date(2025, 1, 2)
    fx = FxMatrix(None)
    fx.set_quotes([("EUR", "USD", 1.1)])
    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        .insert(DiscountCurve.flat("EUR-OIS", as_of, 0.03, "act_365f"))
        .insert_fx(fx)
    )
    for cls in (EquityFuture, FxFuture, InterestRateFuture, VolatilityIndexFuture):
        original = cls.example()
        terms = original.terms.with_marks(99.0, None)
        edited = original.to_builder().id("EDITED").terms(terms).build()
        assert original.id != edited.id
        assert edited.terms.to_json() == terms.to_json()
        wire_value = price_instrument(json.loads(edited.to_json()), market, as_of).value
        assert price_instrument(edited, market, as_of).value == wire_value


@pytest.mark.parametrize(
    ("rate", "cheapest", "price", "dv01"),
    [
        (0.04, "2.5S-32", 111.5877460844515, -662.429250603509),
        (0.07, "4.5S-34", 90.70873617172401, -630.2483463887474),
    ],
)
def test_bond_future_cheapest_deliverable_switches_with_the_yield_level(
    rate: float, cheapest: str, price: float, dv01: float
) -> None:
    """The longer note becomes cheapest to deliver once yields are high, and price and DV01 follow it.

    Reference values: QuantLib dates and closed-form flat curves, repo at 4.2%,
    with T+1 settlement carry on the deliverable bonds (Rec 01)
    (.plans/notebook-analyst-remediation/o4-references/bond_future_basis.py).
    """
    from finstack_quant.core.market_data import DiscountCurve
    from finstack_quant.valuations.instruments import (
        BondFuture,
        ListedFutureTerms,
        bond_future_basis,
        ust_conversion_factor,
    )
    from tests._bond_factory import make_convention_bond

    as_of = datetime.date(2025, 1, 15)
    face, issued = Money(100_000, "USD"), datetime.date(2024, 2, 15)
    notes = [
        make_convention_bond("2.5S-32", face, 0.025, issued, datetime.date(2032, 2, 15), "us_treasury", "USD-TREASURY"),
        make_convention_bond("4.5S-34", face, 0.045, issued, datetime.date(2034, 2, 15), "us_treasury", "USD-TREASURY"),
    ]
    factors = [ust_conversion_factor(contract="ZN", bond=note, delivery_month="2025-09-01") for note in notes]
    assert factors == [0.8198, 0.9034]
    future = (
        BondFuture
        .builder()
        .id("UST-FUTURE")
        .terms(ListedFutureTerms(10, 1000, "USD", 108.0, "2025-09-22", "2025-09-30", "long"))
        .delivery_start("2025-09-22")
        .repo_day_count("act_360")
        .deliverable_basket([
            {"bond": note, "conversion_factor": factor} for note, factor in zip(notes, factors, strict=True)
        ])
        .discount_curve_id("USD-TREASURY")
        .repo_curve_id("USD-REPO")
        .build()
    )
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-TREASURY", as_of, rate, "act_365f"))
    market.insert(DiscountCurve.flat("USD-REPO", as_of, 0.042, "act_365f"))

    result = price_instrument(
        future, market, as_of, metrics=["futures_price", "conversion_factor", "net_basis", "implied_repo", "dv01"]
    )
    assert result["futures_price"] == pytest.approx(price, abs=1e-9)
    assert result["dv01"] == pytest.approx(dv01, abs=1e-6)
    assert result["net_basis"] == pytest.approx(0.0, abs=1e-9)
    assert result.metric_units()["net_basis"] == "price_points"

    basis = bond_future_basis(future=future, market=market, as_of=as_of)
    assert basis.ctd_bond_id == cheapest
    assert basis.futures_price == result["futures_price"]
    assert basis.delivery_date == datetime.date(2025, 9, 22)
    table = basis.to_pandas().set_index("bond_id")
    assert table["implied_repo"].idxmax() == cheapest
    assert table.loc[cheapest, "implied_repo"] == result["implied_repo"]
    assert table.loc[cheapest, "conversion_factor"] == result["conversion_factor"]
    restored = pickle.loads(pickle.dumps(basis))  # noqa: S301 - trusted in-process round trip
    assert restored.to_json() == basis.to_json()


def test_ust_conversion_factor_rejects_an_unknown_contract() -> None:
    from finstack_quant.valuations.instruments import Bond, ust_conversion_factor

    with pytest.raises(ValueError, match=r"unknown U\.S\. Treasury futures code 'TY'"):
        ust_conversion_factor("TY", Bond.example(), "2025-09-01")  # type: ignore[arg-type]


def test_bond_xirr_measures_a_purchase_at_the_quoted_price() -> None:
    """USD 2m 5.5% of January 2030 bought at 99 on 15 January 2025, settling the next day.

    Reference: QuantLib payment dates and an ACT/365F root
    (.plans/notebook-analyst-remediation/o4-references/bond_xirr.py). `mwr_xirr` on the same flows agrees.
    """
    from finstack_quant.core.market_data import DiscountCurve
    from finstack_quant.portfolio import mwr_xirr
    from finstack_quant.valuations.instruments import instrument_cashflows
    from tests._bond_factory import make_convention_bond

    as_of, settle = datetime.date(2025, 1, 15), datetime.date(2025, 1, 16)
    bond = make_convention_bond(
        "USD-CORP",
        Money(2_000_000, "USD"),
        0.055,
        datetime.date(2024, 1, 15),
        datetime.date(2030, 1, 15),
        "us_corporate",
        "USD-OIS",
    )
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    extras = {"instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": 99.0}}}
    result = price_instrument(bond, market, as_of, metrics=["xirr", "xirr_to_worst", "dirty_price"], extras=extras)
    assert result["xirr"] == pytest.approx(0.05811987596456569, abs=1e-10)
    assert result["xirr_to_worst"] == result["xirr"]

    flows = instrument_cashflows(bond, market, as_of, "discounting").to_pandas()
    received = flows.loc[flows["date"].dt.date > settle, ["date", "amount"]]
    by_hand = mwr_xirr([(settle, -result["dirty_price"]), *received.itertuples(index=False)])
    assert result["xirr"] == pytest.approx(by_hand, abs=1e-12)
