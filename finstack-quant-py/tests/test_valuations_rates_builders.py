"""Typed rates / fixed-income builder ergonomics.

Covers the B1a remediation slice: ``InterestRateSwap.from_conventions``,
``FloatLegSpec.reset_lag_days`` defaulting to ``0`` (spot fixing) so a swap
starting on the valuation date prices off forwards without fixings, the
``compounding`` keyword, ``Bond.builder`` with a credit curve priced under
``hazard_rate`` / ``rates_credit``, typed getters, leg-spec pickling, ``float | Rate`` and
ISO-string date acceptance, and builder ``__repr__``.
"""

from __future__ import annotations

import datetime
from decimal import Decimal
import inspect
import json
import pickle

import pandas as pd
import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.market_data import (
    DiscountCurve,
    HazardCurve,
    MarketContext,
)
from finstack_quant.core.money import Money
from finstack_quant.core.types import Attributes, Rate
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import (
    Bond,
    BondBuilder,
    CapFloor,
    CapFloorBuilder,
    Deposit,
    FixedLegSpec,
    FloatLegSpec,
    InterestRateSwap,
    InterestRateSwapBuilder,
    MetricPricingOverrides,
    PremiumLegSpec,
    ProtectionLegSpec,
    Swaption,
    SwaptionBuilder,
    TermLoan,
    TermLoanBuilder,
    list_models_grouped,
    price_instrument,
)
from tests._bond_factory import make_convention_bond, make_fixed_bond
from tests.tests_typed_helpers import projection_curve

AS_OF = datetime.date(2025, 1, 15)
END = datetime.date(2030, 1, 15)


def _market() -> MarketContext:
    knots = [(0.0, 0.04), (10.0, 0.045)]
    mc = MarketContext()
    mc.insert(DiscountCurve.flat("USD-OIS", AS_OF, 0.04, "act_365f"))
    mc.insert(projection_curve("USD-SOFR-3M", AS_OF, knots))
    mc.insert(projection_curve("USD-SOFR", AS_OF, knots, index_tenor="1D"))
    mc.insert(HazardCurve("ACME-HZD", AS_OF, [(1.0, 0.02), (5.0, 0.025)], recovery_rate=0.4, day_count="act_365f"))
    return mc


def _fixed_leg(**overrides: object) -> FixedLegSpec:
    kwargs: dict[str, object] = {
        "discount_curve_id": "USD-OIS",
        "rate": "0.04",
        "frequency": Tenor.semi_annual(),
        "day_count": DayCount.THIRTY_360,
        "business_day_convention": "modified_following",
        "start": AS_OF,
        "end": END,
    }
    kwargs.update(overrides)
    return FixedLegSpec(**kwargs)  # type: ignore[arg-type]


def _float_leg(**overrides: object) -> FloatLegSpec:
    kwargs: dict[str, object] = {
        "discount_curve_id": "USD-OIS",
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "0",
        "frequency": Tenor.quarterly(),
        "day_count": DayCount.ACT_360,
        "business_day_convention": "modified_following",
        "start": AS_OF,
        "end": END,
    }
    kwargs.update(overrides)
    return FloatLegSpec(**kwargs)  # type: ignore[arg-type]


# --------------------------------------------------------------------------- swaps


def test_swap_from_legs_prices_on_start_date_without_fixings() -> None:
    swap = (
        InterestRateSwap
        .builder()
        .id("IRS-SPOT")
        .notional(Money(10_000_000.0, "USD"))
        .side("pay")
        .fixed_leg(_fixed_leg())
        .float_leg(_float_leg())
        .build()
    )
    assert swap.float_leg.reset_lag_days == 0
    result = price_instrument(swap, _market(), AS_OF, metrics=["dv01"])
    assert isinstance(result, ValuationResult)
    assert result.currency == "USD"
    assert result.get_metric("dv01") is not None


def test_swap_from_conventions_prices_on_start_date_without_fixings() -> None:
    swap = InterestRateSwap.from_conventions({
        "id": "IRS-5Y-CONV",
        "notional": Money(10_000_000.0, "USD"),
        "side": "pay",
        "fixed_rate": 0.035,
        "start_date": AS_OF,
        "maturity": END,
        "index_id": "USD-SOFR",
        "discount_curve_id": "USD-OIS",
        "forward_curve_id": "USD-SOFR",
    })
    assert swap.side == "pay"
    assert swap.float_leg.reset_lag_days == 0
    assert swap.float_leg.compounding != "simple"
    assert swap.fixed_leg.rate == pytest.approx(0.035)
    result = price_instrument(swap, _market(), AS_OF)
    assert result.currency == "USD"


def test_reset_lag_days_defaults_to_zero_and_round_trips() -> None:
    leg = _float_leg()
    assert leg.reset_lag_days == 0
    assert FloatLegSpec.from_json(leg.to_json()).reset_lag_days == 0
    assert "reset_lag_days" in json.loads(leg.to_json())
    lagged = _float_leg(reset_lag_days=2)
    assert lagged.reset_lag_days == 2


def test_compounding_keyword_accepts_string_and_dict() -> None:
    simple = _float_leg(compounding="simple")
    assert simple.compounding == "simple"
    ois = _float_leg(
        forward_curve_id="USD-SOFR",
        compounding={"compounded_in_arrears": {"lookback_days": 0}},
    )
    assert ois.compounding == {"compounded_in_arrears": {"lookback_days": 0}}
    assert json.loads(ois.to_json())["compounding"] == {"compounded_in_arrears": {"lookback_days": 0}}
    with pytest.raises(ValueError, match=r"unknown variant `not_a_variant`"):
        _float_leg(compounding="not_a_variant")


def test_removed_par_method_keyword_is_rejected() -> None:
    with pytest.raises(ValueError, match="unknown field `par_method`"):
        _fixed_leg(par_method="discount_ratio")


def test_swap_getters_return_typed_values() -> None:
    swap = InterestRateSwap.example()
    assert isinstance(swap.notional, Money)
    assert swap.notional.amount == pytest.approx(10_000_000.0)
    assert swap.side == "pay"
    assert isinstance(swap.fixed_leg, FixedLegSpec)
    assert isinstance(swap.float_leg, FloatLegSpec)
    assert isinstance(swap.fixed_leg.start, datetime.date)
    assert isinstance(swap.fixed_leg.frequency, Tenor)
    assert isinstance(swap.fixed_leg.day_count, DayCount)
    assert isinstance(swap.fixed_leg.stub, StubKind)
    assert swap.float_leg.reset_lag_days == 2
    assert swap.margin_spec is None
    assert isinstance(swap.attributes, Attributes)
    assert swap.default_model == "discounting"
    deps = swap.market_dependencies()
    assert "curves" in deps
    spec = swap.to_dict()
    assert spec["id"] == swap.id
    assert "IRS-5Y-USD-STD" in repr(swap)


def test_swap_builder_margin_spec_and_attributes() -> None:
    swap = (
        InterestRateSwap
        .builder()
        .id("IRS-ATTR")
        .notional(Money(1_000_000.0, Currency("USD")))
        .side("receive")
        .fixed_leg(_fixed_leg())
        .float_leg(_float_leg())
        .attributes({"tags": ["hedge"], "meta": {"desk": "rates"}})
        .build()
    )
    assert swap.attributes.get_meta("desk") == "rates"
    assert swap.attributes.has_tag("hedge")


def test_builder_build_does_not_run_pricing_validation() -> None:
    """``build()`` mirrors Rust: structural invariants only."""
    swap = (
        InterestRateSwap
        .builder()
        .id("IRS-NO-PRICING-CHECK")
        .notional(Money(1_000_000.0, "USD"))
        .side("pay")
        .fixed_leg(_fixed_leg())
        .float_leg(_float_leg())
        .build()
    )
    assert swap.id == "IRS-NO-PRICING-CHECK"


def test_money_inputs_take_only_money() -> None:
    with pytest.raises(TypeError, match=r"'float' object is not an instance of 'Money'"):
        InterestRateSwap.builder().notional(1_000_000.0)
    with pytest.raises(TypeError, match=r"'float' object is not an instance of 'Money'"):
        Bond.zero_coupon("ZC", 1_000_000.0, "2024-01-01", "2029-01-01", "periodic(1)", "USD-OIS")


def test_builder_repr_reports_consumption() -> None:
    builder = InterestRateSwap.example().to_builder().id("IRS-REPR").side("pay")
    assert isinstance(builder, InterestRateSwapBuilder)
    assert repr(builder) == "InterestRateSwapBuilder(consumed=False)"
    assert builder.build().id == "IRS-REPR"
    assert repr(builder) == "InterestRateSwapBuilder(consumed=True)"
    assert repr(Swaption.builder().id("S")) == "SwaptionBuilder(consumed=False)"
    assert repr(CapFloor.builder().id("C")) == "CapFloorBuilder(consumed=False)"
    assert repr(Bond.builder().id("B")) == "BondBuilder(consumed=False)"
    assert repr(TermLoan.builder().id("T")) == "TermLoanBuilder(consumed=False)"
    assert isinstance(Swaption.builder(), SwaptionBuilder)
    assert isinstance(CapFloor.builder(), CapFloorBuilder)
    assert isinstance(Bond.builder(), BondBuilder)
    assert isinstance(TermLoan.builder(), TermLoanBuilder)


# --------------------------------------------------------------------------- leg specs


def test_leg_specs_pickle_round_trip() -> None:
    fixed = _fixed_leg(calendar_id="usny", stub="none")
    floating = _float_leg(reset_lag_days=2, fixing_calendar_id="usny")
    premium = PremiumLegSpec(
        start="2024-03-20",
        end="2029-06-20",
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        business_day_convention="modified_following",
        coupon_bp="100",
        discount_curve_id="USD-OIS",
        date_regime="standard",
    )
    protection = ProtectionLegSpec("ACME-HZD", 0.4, 3)
    for leg in (fixed, floating, premium, protection):
        clone = pickle.loads(pickle.dumps(leg))  # noqa: S301
        assert clone.to_json() == leg.to_json()
        assert repr(clone) == repr(leg)
    assert pickle.loads(pickle.dumps(fixed)).calendar_id == "usny"  # noqa: S301
    assert pickle.loads(pickle.dumps(floating)).reset_lag_days == 2  # noqa: S301
    assert pickle.loads(pickle.dumps(premium)).coupon_bp == pytest.approx(100.0)  # noqa: S301
    assert pickle.loads(pickle.dumps(protection)).settlement_delay == 3  # noqa: S301


def test_leg_spec_decimal_fields_take_exact_decimal_strings() -> None:
    fixed = _fixed_leg(rate=Decimal("0.04"))
    assert fixed.rate == pytest.approx(0.04)
    floating = _float_leg(spread_bp="25")
    assert floating.spread_bp == pytest.approx(25.0)
    premium = PremiumLegSpec(
        start=AS_OF,
        end=END,
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        business_day_convention="modified_following",
        coupon_bp="100",
        discount_curve_id="USD-OIS",
        date_regime="standard",
    )
    assert premium.coupon_bp == pytest.approx(100.0)
    for rate in (0.04, Rate(0.04)):
        assert _fixed_leg(rate=rate).rate == pytest.approx(0.04)
    with pytest.raises(ValueError, match="invalid decimal"):
        _fixed_leg(rate="4%")


def test_leg_specs_accept_iso_string_dates_and_stub_names() -> None:
    fixed = _fixed_leg(start="2025-01-15", end="2030-01-15", stub="none")
    assert fixed.start == AS_OF
    assert fixed.end == END
    assert fixed.stub == StubKind.NONE
    floating = _float_leg(start="2025-01-15", end="2030-01-15", stub=StubKind.SHORT_FRONT)
    assert floating.start == AS_OF
    assert floating.stub == StubKind.SHORT_FRONT


def test_leg_spec_repr_is_python_style() -> None:
    text = repr(_fixed_leg())
    assert text.startswith("FixedLegSpec(")
    assert "end_of_month=False" in text
    assert "calendar_id=None" in text
    assert 'discount_curve_id="USD-OIS"' in text
    assert "0.04" in text
    assert "spread_bp=0" in repr(_float_leg())


# --------------------------------------------------------------------------- bonds


def test_bond_fixed_accepts_floats_strings_and_with_convention_takes_a_stub() -> None:
    bond = make_fixed_bond("BOND-STR", Money(1_000_000.0, "USD"), 0.05, "2024-01-15", "2034-01-15", "none", "USD-OIS")
    assert bond.issue_date == datetime.date(2024, 1, 15)
    assert bond.maturity == datetime.date(2034, 1, 15)
    assert bond.notional.amount == pytest.approx(1_000_000.0)
    assert bond.settlement_days == 1
    typed = make_fixed_bond(
        "BOND-TYPED",
        Money(1_000_000.0, Currency("USD")),
        Rate(0.05),
        datetime.date(2024, 1, 15),
        datetime.date(2034, 1, 15),
        StubKind.NONE,
        "USD-OIS",
    )
    assert typed.to_dict()["cashflow_spec"] == bond.to_dict()["cashflow_spec"]
    bund = make_convention_bond(
        "BUND", Money(1_000_000.0, "EUR"), 0.025, "2024-01-15", "2034-01-15", "german_bund", "EUR-OIS"
    ).with_stub("long_back")
    assert bund.settlement_days == 2
    assert bund.to_dict()["cashflow_spec"]["fixed"]["schedule"]["stub"] == "long_back"
    with pytest.raises(TypeError, match=r"Money"):
        Bond.builder().notional(1.0)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match=r"unknown variant `martian`"):
        Bond.floating_with_convention(
            {
                "id": "X",
                "notional": Money(1.0, "USD"),
                "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "0",
                "issue_date": "2024-01-15",
                "maturity": "2034-01-15",
                "frequency": Tenor.quarterly(),
                "day_count": DayCount.ACT_360,
                "quote_compounding": {"periodic": 4},
                "discount_curve_id": "USD-OIS",
            },
            "martian",
        )


def test_bond_constructors_and_examples() -> None:
    assert (
        Bond.zero_coupon(
            "ZC", Money(1_000_000.0, "USD"), "2024-01-01", "2029-01-01", "periodic(1)", "USD-OIS"
        ).has_floating_coupons
        is False
    )
    gilt = make_convention_bond(
        "GILT", Money(1_000_000.0, "GBP"), 0.04, "2024-01-01", "2034-01-01", "uk_gilt", "GBP-OIS"
    )
    assert gilt.settlement_days == 1
    assert gilt.settlement_convention is not None
    assert gilt.settlement_convention["ex_coupon_after_record"] is True
    frn = Bond.floating_with_convention(
        {
            "id": "FRN",
            "notional": Money(1000.0, "USD"),
            "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "125",
            "issue_date": "2024-01-01",
            "maturity": "2029-01-01",
            "frequency": Tenor.quarterly(),
            "day_count": DayCount.ACT_360,
            "quote_compounding": {"periodic": 4},
            "discount_curve_id": "USD-OIS",
        },
        "us_corporate",
    )
    assert frn.has_floating_coupons
    assert frn.cashflow_spec["floating"]["rate_spec"]["forward_curve_id"] == "USD-SOFR-3M"
    frn_eur = Bond.floating_with_convention(
        {
            "id": "FRN-EUR",
            "notional": Money(1000.0, "EUR"),
            "forward_curve_id": "EUR-EURIBOR-3M",
            "spread_bp": "80",
            "issue_date": "2024-01-01",
            "maturity": "2029-01-01",
            "frequency": Tenor.quarterly(),
            "day_count": DayCount.ACT_360,
            "quote_compounding": {"periodic": 4},
            "discount_curve_id": "EUR-OIS",
        },
        "eur_corporate",
    )
    assert frn_eur.settlement_days == 2
    assert Bond.example().discount_curve_id == "USD-TREASURY"
    assert Bond.example_floating().has_floating_coupons
    assert Bond.example_callable().call_put is not None
    assert "amortizing" in Bond.example_amortizing().cashflow_spec
    assert not hasattr(Bond, "min_moic")
    assert not hasattr(Bond, "min_xirr")
    assert (
        Bond
        .example_callable()
        .to_builder()
        .return_floor({"kind": {"moic": 1.25}, "issue_price": "par", "window": "full"})
        .build()
        .return_floor
        is not None
    )
    assert (
        Bond
        .example_callable()
        .to_builder()
        .return_floor({"kind": {"xirr": 0.12}, "issue_price": "par", "window": "full"})
        .build()
        .return_floor
        is not None
    )


def test_bond_builder_credit_models_preserve_explicit_model_contract() -> None:
    base = Bond.example().to_dict()

    def build_credit_bond(bond_id: str, call_put: dict[str, object] | None = None) -> Bond:
        builder = (
            Bond
            .builder()
            .id(bond_id)
            .notional(Money(1_000_000.0, "USD"))
            .issue_date("2024-01-15")
            .maturity("2034-01-15")
            .cashflow_spec(base["cashflow_spec"])
            .quote_compounding("semi_annual")
            .discount_curve_id("USD-OIS")
            .credit_curve_id("ACME-HZD")
            .settlement_convention({"settlement_days": 1, "settlement_calendar_id": "usny"})
            .attributes({"meta": {"issuer": "ACME"}})
        )
        if call_put is not None:
            builder = builder.call_put(call_put)
        return builder.build()

    bullet = build_credit_bond("BULLET-CREDIT")
    callable_bond = build_credit_bond(
        "CALLABLE-CREDIT",
        {
            "calls": [
                {
                    "start": AS_OF.isoformat(),
                    "end": AS_OF.isoformat(),
                    "price_pct_of_par": 80.0,
                }
            ],
            "puts": [],
        },
    )
    puttable_bond = build_credit_bond(
        "PUTTABLE-CREDIT",
        {
            "calls": [],
            "puts": [
                {
                    "start": AS_OF.isoformat(),
                    "end": AS_OF.isoformat(),
                    "price_pct_of_par": 120.0,
                }
            ],
        },
    )
    assert callable_bond.credit_curve_id == "ACME-HZD"
    assert callable_bond.call_put is not None
    assert callable_bond.call_put.calls[0]["price_pct_of_par"] == pytest.approx(80.0)
    assert callable_bond.attributes.get_meta("issuer") == "ACME"

    market = _market()
    bond_models = set(list_models_grouped()["bond"])
    assert {"discounting", "hazard_rate", "tree", "rates_credit"} <= bond_models

    def with_model_config(bond: Bond, model_config: dict[str, object]) -> dict[str, object]:
        doc = json.loads(bond.to_json())
        doc["instrument"]["spec"]["instrument_pricing_overrides"] = {"model_config": model_config}
        return doc

    bullet_rc = with_model_config(
        bullet,
        {
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.0,
            "mc_paths": 2_000,
            "mc_antithetic": True,
            "mc_seed_scenario": "base",
        },
    )
    callable_rc = with_model_config(
        callable_bond,
        {
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.0,
            "mc_paths": 2_000,
            "mc_antithetic": True,
            "mc_seed_scenario": "base",
        },
    )
    puttable_rc = with_model_config(
        puttable_bond,
        {
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.0,
            "mc_paths": 2_000,
            "mc_antithetic": True,
            "mc_seed_scenario": "base",
        },
    )
    bullet_result = price_instrument(bullet_rc, market, AS_OF, model="rates_credit")
    callable_result = price_instrument(callable_rc, market, AS_OF, model="rates_credit")
    puttable_result = price_instrument(puttable_rc, market, AS_OF, model="rates_credit")
    hazard_result = price_instrument(bullet, market, AS_OF, model="hazard_rate")
    # The rates-only tree needs an explicit Hull-White pair, tree_steps, and tree model.
    tree_document = with_model_config(
        callable_bond, {"tree_model": "hull_white", "hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01, "tree_steps": 100}
    )
    tree_result = price_instrument(tree_document, market, AS_OF, model="tree")
    assert bullet_result.currency == "USD"
    assert 0.0 < callable_result.price < bullet_result.price < puttable_result.price < 1_500_000.0
    assert 0.0 < hazard_result.price < 1_500_000.0
    assert 0.0 < tree_result.price < 1_500_000.0
    captured = price_instrument(
        tree_document, market, AS_OF, model="tree", extras={"capture": {"tree": {"levels": 3}}, "explain": True}
    )
    assert captured.price == tree_result.price
    assert tree_result.capture is None
    assert captured.capture.error is None
    tree = captured.capture.tree
    del captured
    assert tree is not None
    assert tree.truncated
    assert (tree.start_step, tree.end_step) == (0, 2)
    nodes = tree.nodes_table().to_pandas()
    edges = tree.edges_table().to_pandas()
    assert {"cash_discount_factor", "recovery", "call_friction", "call_probability"} <= set(nodes)
    assert "log_probability" in edges
    fields = json.loads(tree.to_json())
    assert tree.settlement_discount_factor == fields.get("settlement_discount_factor")
    assert tree.pre_settlement_pv == fields.get("pre_settlement_pv")
    assert f"nodes={len(nodes)}, edges={len(edges)}" in repr(tree)
    assert nodes["step"].max() == 2
    assert edges["step"].max() == 1
    assert nodes["value"].iloc[0] == tree.root_value
    # Independent trinomial transition weights at 3% mean reversion
    # for six equal intervals in the first 181-day ACT/365F coupon.
    # The 42-digit OU calculation uses 1 - exp(-0.03 * 181 / 2190)
    # for the inward drift in node units, replacing the Euler increment.
    center = [0.16666666666666666, 0.6666666666666667, 0.16666666666666666]
    assert list(edges["probability"]) == pytest.approx(
        [
            *center,
            0.16543154252125463,
            0.6666605342050355,
            0.16790792327370983,
            *center,
            0.16790792327370983,
            0.6666605342050355,
            0.16543154252125463,
        ],
        abs=1e-12,
    )
    assert type(tree).from_json(tree.to_json()).to_json() == tree.to_json()
    restored_tree = pickle.loads(pickle.dumps(tree))  # noqa: S301 - trusted in-process round trip
    assert restored_tree.nodes_table().to_pandas().equals(nodes)
    with pytest.raises(ValueError, match="non-callable"):
        price_instrument(callable_bond, market, AS_OF, model="hazard_rate")

    # Explicit discounting is rates-only even when the bond carries a credit
    # curve identifier; it must not silently switch to the hazard kernel.
    risk_free = price_instrument(bullet, market, AS_OF, model="discounting")
    assert hazard_result.price < risk_free.price
    assert bullet_result.price < risk_free.price

    stochastic_document = json.loads(bullet.to_json())
    stochastic_spec = stochastic_document["instrument"]["spec"]
    # A nonzero hazard volatility selects the stochastic credit pricer.
    stochastic_spec["instrument_pricing_overrides"] = {
        "model_config": {
            "hw1f_mean_reversion": 0.03,
            "hw1f_sigma": 0.01,
            "hazard_mean_reversion": 0.0,
            "hazard_sigma": 0.01,
            "rate_credit_correlation": 0.0,
            "mc_paths": 20_000,
            "mc_antithetic": True,
            "mc_seed_scenario": "base",
        }
    }
    stochastic_result = price_instrument(stochastic_document, market, AS_OF, model="rates_credit")
    assert stochastic_result.details is not None
    assert stochastic_result.details["type"] == "monte_carlo"
    diagnostics = stochastic_result.details["data"]
    assert diagnostics["model_key"] == "rates_credit"
    assert diagnostics["training_paths"] == 0
    assert diagnostics["training_simulated_paths"] == 0
    assert diagnostics["make_whole_training_paths"] == 0
    assert diagnostics["make_whole_training_simulated_paths"] == 0
    assert diagnostics["estimator_paths"] == 20_000
    assert diagnostics["simulated_paths"] == 40_000
    assert int(diagnostics["seed"]) > 9_007_199_254_740_991


def test_bond_getters_and_pricing_helpers() -> None:
    bond = make_fixed_bond(
        "BOND-GETTERS", Money(1_000_000.0, "USD"), 0.05, "2024-01-15", "2034-01-15", "none", "USD-OIS"
    )
    assert isinstance(bond.notional, Money)
    assert isinstance(bond.issue_date, datetime.date)
    assert bond.credit_curve_id is None
    assert isinstance(bond.attributes, Attributes)
    assert bond.default_model == "discounting"
    assert "curves" in bond.market_dependencies()
    result = price_instrument(
        bond,
        _market(),
        AS_OF,
        metrics=["ytm", "dv01"],
        extras={"metric_pricing_overrides": {"theta_period": {"count": 1, "unit": "days"}}},
    )
    assert result.get_metric("ytm") is not None
    assert repr(bond).startswith('Bond(id="BOND-GETTERS",')
    assert bond.notional == Money(1_000_000.0, "USD")


def test_bond_builder_missing_field_is_named() -> None:
    with pytest.raises(ValueError, match=r"BondBuilder.*missing required field"):
        Bond.builder().id("B").build()


def test_builder_names_every_missing_required_field() -> None:
    notional = Money(1_000_000.0, "USD")
    with pytest.raises(
        ValueError,
        match=r"InterestRateSwapBuilder: missing required field 'id' \(also missing: 'side', 'fixed_leg', 'float_leg'\)$",
    ):
        InterestRateSwap.builder().notional(notional).build()
    # One missing field keeps the message with no suffix.
    with pytest.raises(ValueError, match=r"InterestRateSwapBuilder: missing required field 'float_leg'$"):
        InterestRateSwap.builder().id("IRS").notional(notional).side("pay").fixed_leg(_fixed_leg()).build()


def test_bond_builder_requires_contractual_issue_date() -> None:
    base = Bond.example().to_dict()
    builder = (
        Bond
        .builder()
        .id("MISSING-ISSUE")
        .notional(Money(1_000_000.0, "USD"))
        .maturity("2034-01-15")
        .cashflow_spec(base["cashflow_spec"])
        .quote_compounding("semi_annual")
        .discount_curve_id("USD-OIS")
    )
    with pytest.raises(ValueError, match=r"BondBuilder.*missing required field 'issue_date'"):
        builder.build()


# --------------------------------------------------------------------------- term loans


def test_term_loan_builder_and_getters() -> None:
    loan = (
        TermLoan
        .builder()
        .id("TL-1")
        .currency("USD")
        .notional_limit(Money(10_000_000.0, "USD"))
        .issue_date("2024-01-01")
        .maturity("2029-01-01")
        .rate(0.06)
        .frequency(Tenor.quarterly())
        .quote_compounding("quarterly")
        .day_count(DayCount.ACT_360)
        .business_day_convention("modified_following")
        .yield_basis("act_360")
        .stub("none")
        .discount_curve_id("USD-OIS")
        .amortization({"percent_of_remaining_per_period": {"fraction": "0.025"}})
        .build()
    )
    assert loan.rate == Decimal("0.06")
    assert loan.currency == "USD"
    assert loan.notional_limit.amount == pytest.approx(10_000_000.0)
    assert loan.stub == StubKind.NONE
    assert loan.settlement_days == 2
    assert loan.amortization == {"percent_of_remaining_per_period": {"fraction": "0.025"}}
    example = TermLoan.example()
    assert loan.to_dict()["rate"] == example.to_dict()["rate"]
    assert TermLoan.example_floating_with_ddtl().ddtl is not None
    assert TermLoan.example_callable().call_schedule is not None
    result = price_instrument(example, _market(), AS_OF)
    assert result.currency == "USD"
    floating = (
        TermLoan
        .builder()
        .id("TL-FLT")
        .currency("USD")
        .notional_limit(Money(5_000_000.0, Currency("USD")))
        .issue_date("2024-01-01")
        .maturity("2029-01-01")
        .rate(TermLoan.example_floating_with_ddtl().rate)
        .frequency(Tenor.quarterly())
        .quote_compounding("quarterly")
        .day_count(DayCount.ACT_360)
        .business_day_convention("modified_following")
        .yield_basis("act_360")
        .discount_curve_id("USD-OIS")
        .amortization("none")
        .build()
    )
    assert type(floating.rate).__name__ == "FloatingRateSpec"


def test_term_loan_selects_its_call_rule_in_the_model_inputs() -> None:
    document = json.loads(TermLoan.example_callable().to_json())
    spec = document["instrument"]["spec"]
    spec["credit_curve_id"] = "ACME-HZD"
    call_rate = {
        "base_rate": 0.22,
        "premium_scale_points": 0.5,
        "discount_halving_points": 1.25,
        "maturity_refinanced_share": 0.9,
    }

    def nodes(**model_config: object) -> pd.DataFrame:
        spec["instrument_pricing_overrides"] = {
            "model_config": {
                "substeps_per_day": 1,
                "hw1f_mean_reversion": 0.03,
                "hw1f_sigma": 0.0,
                "hazard_mean_reversion": 0.0,
                "hazard_sigma": 0.0,
                **model_config,
            }
        }
        result = price_instrument(
            document, _market(), AS_OF, model="tree", extras={"capture": {"tree": {"start_step": 730, "levels": 2}}}
        )
        return result.capture.tree.nodes_table().to_pandas()

    rate = nodes(call_rate=call_rate)
    assert rate["call_probability"].between(0.0, 1.0).all()
    assert rate["call_friction"].isna().all()
    friction = nodes(call_friction_cents=50.0)
    assert friction["call_probability"].isna().all()
    assert (friction["call_friction"] > 0.0).all()
    with pytest.raises(ValueError, match="not both"):
        nodes(call_rate=call_rate, call_friction_cents=50.0)


# --------------------------------------------------------------------------- swaptions / caps


def test_swaption_examples_getters_and_accessors() -> None:
    swpn = Swaption.example()
    assert swpn.option_type == "call"
    assert swpn.get_strike() == pytest.approx(0.03)
    assert swpn.get_underlying_start_date() == datetime.date(2027, 1, 17)
    assert swpn.get_underlying_maturity() == datetime.date(2032, 1, 17)
    assert isinstance(swpn.underlying_fixed_leg, FixedLegSpec)
    assert swpn.sabr_params is None
    assert isinstance(swpn.expiry, datetime.date)
    rate = swpn.forward_swap_rate(_market(), AS_OF)
    assert 0.0 < rate < 0.2
    built = (
        Swaption
        .builder()
        .id("SWPT-ATTR")
        .option_type("put")
        .notional(Money(1_000_000.0, "USD"))
        .expiry("2025-01-13")
        .settlement("physical")
        .cash_settlement_method("par_yield")
        .vol_model("normal")
        .vol_surface_id("USD-SWPT-VOL")
        .underlying_fixed_leg(_fixed_leg())
        .underlying_float_leg(_float_leg())
        .sabr_params({"alpha": 0.025, "beta": 0.5, "nu": 0.4, "rho": -0.3, "shift": None})
        .attributes({"meta": {"book": "vol"}})
        .build()
    )
    assert built.sabr_params is not None
    assert built.attributes.get_meta("book") == "vol"


def test_cap_floor_example_getters_and_new_setters() -> None:
    cap = CapFloor.example()
    assert cap.rate_option_type == "cap"
    assert cap.strike == pytest.approx(0.03)
    assert cap.vol_type == "lognormal"
    assert cap.premium is None
    assert cap.stub == StubKind.SHORT_FRONT
    assert isinstance(cap.start_date, datetime.date)
    built = (
        CapFloor
        .builder()
        .id("CAP-KW")
        .rate_option_type("floor")
        .notional(Money(5_000_000.0, "USD"))
        .strike(Rate(0.02))
        .spread_bp(0.0)
        .premium("2025-01-20", Money(10_000.0, "USD"))
        .start_date("2025-01-15")
        .maturity("2028-01-15")
        .frequency(Tenor.quarterly())
        .day_count(DayCount.ACT_360)
        .stub("none")
        .business_day_convention("following")
        .calendar_id("usny")
        .discount_curve_id("USD-OIS")
        .forward_curve_id("USD-SOFR-3M")
        .vol_surface_id("USD-CAP-VOL")
        .vol_type("lognormal")
        .attributes({"meta": {"desk": "options"}})
        .build()
    )
    assert built.strike == pytest.approx(0.02)
    assert built.stub == StubKind.NONE
    assert built.business_day_convention == "following"
    premium = built.premium
    assert premium is not None
    assert premium[0] == datetime.date(2025, 1, 20)
    assert premium[1].amount == pytest.approx(10_000.0)
    assert built.vol_type == "lognormal"
    assert built.attributes.get_meta("desk") == "options"


def test_metric_keys_are_human_readable_not_escaped() -> None:
    """Composite metric keys reach Python decoded: no ``_x2d`` / ``_x5f`` escapes.

    Curve ids such as ``USD-OIS`` used to surface as ``pv01::USD_x2dOIS`` on
    every Python-facing metric surface. The canonical Rust codec now writes
    ordinary identifiers literally, so the ``metrics``
    mapping, ``metric_series`` / ``to_long_dataframe`` components and the wide
    ``to_dataframe()`` columns must all be free of escape markers, and
    ``get_metric`` / ``__getitem__`` must accept the decoded spelling.
    """
    swap = (
        InterestRateSwap
        .builder()
        .id("IRS-KEYS")
        .notional(Money(10_000_000.0, "USD"))
        .side("pay")
        .fixed_leg(_fixed_leg())
        .float_leg(_float_leg())
        .build()
    )
    result = price_instrument(swap, _market(), AS_OF, metrics=["pv01", "bucketed_dv01"])

    keys = list(result.metrics)
    assert keys, "expected pv01 / bucketed_dv01 measures"
    composite = [k for k in keys if "::" in k]
    assert composite, f"expected composite metric keys, got {keys}"
    for key in keys:
        assert "_x2d" not in key, key
        assert "_x5f" not in key, key
    assert set(result.metrics) == set(keys)

    for key in composite:
        assert result.get_metric(key) is not None
        assert result[key] == result.get_metric(key)
        assert key in result

    # A curve id with a hyphen round-trips literally through the key.
    assert any("USD-OIS" in k for k in composite), composite

    for components, _value in result.metric_series("bucketed_dv01"):
        for component in components:
            assert "_x2d" not in component, component
            assert "_x5f" not in component, component

    frame = result.to_pandas()
    for column in frame.columns:
        assert "_x2d" not in column, column
        assert "_x5f" not in column, column

    long_frame = result.to_long_table().to_pandas()
    for value in long_frame["curve"].dropna().tolist():
        assert "_x2d" not in value, value
        assert "_x5f" not in value, value


# --------------------------------------------------------------------------- pricing-override bags

_OVERRIDE_BAG_TYPES = [
    "AssetBackedFacility",
    "Bond",
    "CapFloor",
    "CdsIndex",
    "CdsTranche",
    "ConvertibleBond",
    "CreditDefaultSwap",
    "EquityOption",
    "FxForward",
    "FxOption",
    "InterestRateSwap",
    "RevolvingCredit",
    "StructuredCredit",
    "Swaption",
    "TermLoan",
]


@pytest.mark.parametrize("name", _OVERRIDE_BAG_TYPES)
def test_typed_builders_set_the_three_pricing_override_bags(name: str) -> None:
    from finstack_quant.valuations import instruments
    from finstack_quant.valuations.instruments import MetricPricingOverrides

    cls = getattr(instruments, name)
    builder = cls.builder()
    assert builder.instrument_pricing_overrides({"model_config": {"tree_steps": 50}}) is builder
    assert builder.metric_pricing_overrides(MetricPricingOverrides(theta_period="1W")) is builder
    assert builder.metric_pricing_overrides({"theta_period": {"count": 1, "unit": "weeks"}}) is builder
    with pytest.raises(ValueError, match="invalid type: string"):
        cls.builder().metric_pricing_overrides('{"theta_period": {"count": 1, "unit": "weeks"}}')
    assert builder.scenario_pricing_overrides({"scenario_price_shock_decimal": -0.02}) is builder
    with pytest.raises(ValueError, match="unknown field"):
        cls.builder().instrument_pricing_overrides({"model_cfg": {}})
    with pytest.raises(ValueError, match="unknown field"):
        cls.builder().metric_pricing_overrides({"market_quotes": {}})
    for attr in ("instrument_pricing_overrides", "metric_pricing_overrides", "scenario_pricing_overrides"):
        assert inspect.isdatadescriptor(getattr(cls, attr)), attr


def test_bond_builder_quoted_price_drives_ytm_like_the_wire_field() -> None:
    """VALA-001: a quoted clean price set on the builder reaches pricing and the getter."""
    spec = Bond.example().to_dict()
    market = _market()
    market.insert(DiscountCurve.flat(spec["discount_curve_id"], AS_OF, 0.04, "act_365f"))
    quote = {"market_quotes": {"quoted_clean_price_pct": 99.0}}

    def builder() -> BondBuilder:
        return (
            Bond
            .builder()
            .id(spec["id"])
            .notional(Money(float(spec["notional"]["amount"]), spec["notional"]["currency"]))
            .issue_date(spec["issue_date"])
            .maturity(spec["maturity"])
            .cashflow_spec(spec["cashflow_spec"])
            .quote_compounding("semi_annual")
            .discount_curve_id(spec["discount_curve_id"])
            .settlement_convention({"settlement_days": 0, "settlement_calendar_id": "usny"})
        )

    plain = builder().build()
    quoted = builder().instrument_pricing_overrides(quote).build()
    shocked = builder().scenario_pricing_overrides({"scenario_price_shock_decimal": -0.02}).build()
    assert quoted.instrument_pricing_overrides == quote
    assert shocked.scenario_pricing_overrides == {"scenario_price_shock_decimal": -0.02}
    assert quoted.metric_pricing_overrides == json.loads(MetricPricingOverrides().to_json())
    assert plain.instrument_pricing_overrides == {}

    envelope = json.loads(plain.to_json())
    envelope["instrument"]["spec"]["instrument_pricing_overrides"] = quote
    wire = Bond.from_json(json.dumps(envelope))
    ytm_quoted = price_instrument(quoted, market, AS_OF, metrics=["ytm"]).metrics["ytm"]
    ytm_wire = price_instrument(wire, market, AS_OF, metrics=["ytm"]).metrics["ytm"]
    ytm_plain = price_instrument(plain, market, AS_OF, metrics=["ytm"]).metrics["ytm"]
    # Independent semiannual IRRs for 18 remaining 4.25% coupons, priced
    # at 99 clean or 101.53633789328877 on the 4% continuous ACT/365F curve.
    assert ytm_quoted == pytest.approx(0.04385676694333296, abs=1e-11)
    assert ytm_wire == pytest.approx(0.04385676694333296, abs=1e-11)
    assert ytm_plain == pytest.approx(0.04044643605549347, abs=1e-11)


def test_deposit_builder_retains_exact_rate_and_matches_wire_pricing() -> None:
    rate = Decimal("0.050500123456789123")
    deposit = (
        Deposit
        .builder()
        .id("DEP")
        .notional(Money(1_000_000, "USD"))
        .start_date("2025-01-15")
        .maturity("2025-04-15")
        .day_count("act_360")
        .business_day_convention("modified_following")
        .fixed_rate(rate)
        .discount_curve_id("USD-OIS")
        .build()
    )
    assert deposit.fixed_rate == rate
    assert Deposit.from_json(deposit.to_json()).fixed_rate == rate
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.05, day_count="act_365f"))
    direct = price_instrument(deposit, market, "2025-01-15", metrics=["dv01"])
    wire = price_instrument(json.loads(deposit.to_json()), market, "2025-01-15", metrics=["dv01"])
    # 60-digit Decimal reference. The holder owns only the April cash,
    # 90 days of ACT/360 interest discounted continuously on ACT/365F.
    assert direct.value.amount == pytest.approx(1_000_217.2561213186, abs=1e-8, rel=0)
    assert direct.value == wire.value
    assert direct.metrics == wire.metrics

    moved = deposit.to_builder().maturity("2025-07-15").build()
    assert moved.maturity.isoformat() == "2025-07-15"
    assert moved.fixed_rate == rate
    assert deposit.maturity.isoformat() == "2025-04-15"


def test_forward_rate_agreement_builder_preserves_fixing_and_exact_rate() -> None:
    from decimal import Decimal

    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    from finstack_quant.valuations.instruments import ForwardRateAgreement, price_instrument

    base = "2024-01-01"
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", base, 0.04, "act_365f"))
    market.insert(ForwardCurve.flat("USD-SOFR-3M", base, 0.05, "act_360"))
    fra = ForwardRateAgreement.example().to_builder().id("FRA").fixed_rate(Decimal("0.047505")).build()
    assert fra.fixed_rate == Decimal("0.047505")
    assert fra.fixing_date == ForwardRateAgreement.example().fixing_date
    assert fra.forward_curve_id == "USD-SOFR-3M"
    wire_value = price_instrument(json.loads(fra.to_json()), market, base).value
    assert price_instrument(fra, market, base).value == wire_value
    assert fra.to_builder().build().to_json() == fra.to_json()


def test_quarterly_term_loan_resets_settle_on_the_semiannual_date() -> None:
    from pathlib import Path

    from finstack_quant.valuations.instruments import instrument_cashflows

    path = (
        Path(__file__).resolve().parents[2]
        / "finstack-quant/valuations/fixed-income/tests/term_loan/quarterly_resets.json"
    )
    case = json.loads(path.read_text())
    loan = TermLoan.from_json(json.dumps(case["instrument"]))
    assert loan.reset_frequency == Tenor.quarterly()
    assert loan.to_builder().reset_frequency("3M").build().to_json() == loan.to_json()
    market = MarketContext.from_json(json.dumps(case["market"]))
    result = instrument_cashflows(loan, market, case["as_of"], "discounting")
    coupons = [row for row in json.loads(result.to_json())["flows"] if row["kind"] == "floating"]
    assert {row["date"] for row in coupons} == {"2025-07-02"}
    # Separate 30/360 quarters on USD 100m at 2% and 6%.
    assert [row["amount"] for row in coupons] == pytest.approx([500_000, 1_500_000], abs=0.01)
