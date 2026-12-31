"""Behavioral tests for the typed finstack_quant.cashflows bindings."""

from __future__ import annotations

import datetime as dt
import json
import math
import pickle
from typing import TYPE_CHECKING, Any

import pytest

import finstack_quant.cashflows.builder as cfb
from finstack_quant.cashflows.builder import FloatingLegCompounding, FloatingRateSpec, ScheduleParams
from finstack_quant.core.dates import DayCountContext, Tenor
from finstack_quant.core.money import Money

if TYPE_CHECKING:
    from finstack_quant.cashflows.builder import CashFlowBuilder, CashFlowSchedule


def _quarterly_act360() -> ScheduleParams:
    return ScheduleParams(
        stub="short_front",
        grid="natural",
        adjust_accrual_dates=False,
        frequency=Tenor.parse("3M"),
        day_count="act_360",
        calendar_id="weekends_only",
        business_day_convention="modified_following",
    )


def _semiannual_30360() -> ScheduleParams:
    return ScheduleParams(
        stub="short_front",
        grid="natural",
        adjust_accrual_dates=False,
        frequency=Tenor.parse("6M"),
        day_count="30_360",
        calendar_id="weekends_only",
        business_day_convention="modified_following",
    )


def _sofr_rate(spread_bp: Any) -> FloatingRateSpec:
    return FloatingRateSpec(
        index_id="USD-SOFR",
        forward_curve_id="USD-SOFR",
        spread_bp=spread_bp,
        gearing="1",
        gearing_includes_spread=True,
        overnight_index_constraints="daily",
        reset_lag_days=0,
        fixing_calendar_id="sofr",
        compounding=FloatingLegCompounding.compounded_in_arrears(0),
        overnight_basis="act_360",
    )


def test_cashflow_enums_pickle_through_class_constants() -> None:
    from finstack_quant.cashflows.builder import (
        FeeAccrualBasis,
        OvernightIndexConstraintApplication,
        PrincipalExchange,
    )
    from finstack_quant.core.cashflow import CFKind

    for cls in (
        CFKind,
        FeeAccrualBasis,
        OvernightIndexConstraintApplication,
        PrincipalExchange,
    ):
        constants = {name: value for name, value in vars(cls).items() if isinstance(value, cls)}
        assert constants
        for name, value in constants.items():
            reduce = value.__reduce__()
            assert reduce == (getattr, (cls, name))
            assert repr(value) == f"{cls.__name__}.{name}"
            assert pickle.loads(pickle.dumps(value)) is value  # noqa: S301 - locally generated pickle


class TestPrimitives:
    def test_cfkind_classattrs_parse_and_display(self) -> None:
        from finstack_quant.core.cashflow import CFKind

        assert CFKind.from_name("fixed") == CFKind.FIXED
        assert str(CFKind.FLOATING) == "floating"
        assert str(CFKind.AMORTIZATION) == "amortization"
        assert CFKind.PIK != CFKind.FIXED
        assert CFKind.FIXED.is_coupon()
        assert not CFKind.FEE.is_coupon()
        assert CFKind.NOTIONAL.is_principal_like()
        assert not CFKind.FIXED.is_principal_like()
        assert CFKind.from_name("lc_fee") == CFKind.LC_FEE
        assert CFKind.from_name("fronting_fee") == CFKind.FRONTING_FEE
        assert CFKind.from_name("pre_payment") == CFKind.PRE_PAYMENT
        assert str(CFKind.PRE_PAYMENT) == "pre_payment"
        with pytest.raises(ValueError, match="unknown cashflow kind"):
            CFKind.from_name("amort")
        with pytest.raises(ValueError, match="unknown cashflow kind"):
            CFKind.from_name("prepayment")
        with pytest.raises(ValueError, match="unknown cashflow kind"):
            CFKind.from_name("not_a_kind")

    def test_cashflow_construction_getters_and_validate(self) -> None:
        from finstack_quant.core.cashflow import CashFlow, CFKind

        cf = CashFlow(
            date=dt.date(2025, 6, 15),
            amount=Money(50_000.0, "USD"),
            kind=CFKind.FIXED,
            accrual_factor=0.5,
            rate=0.05,
        )
        assert cf.date == dt.date(2025, 6, 15)
        assert cf.reset_date is None
        assert cf.amount.amount == pytest.approx(50_000.0)
        assert cf.kind == CFKind.FIXED
        assert cf.accrual_factor == pytest.approx(0.5)
        assert cf.rate == pytest.approx(0.05)
        cf.validate()  # must not raise

    def test_cashflow_validate_rejects_negative_accrual_factor(self) -> None:
        from finstack_quant.core.cashflow import CashFlow, CFKind

        with pytest.raises(ValueError, match="accrual_factor"):
            CashFlow(
                date=dt.date(2025, 6, 15),
                amount=Money(1.0, "USD"),
                kind=CFKind.FIXED,
                accrual_factor=-0.1,
            )

    def test_is_cash_settlement(self) -> None:
        from finstack_quant.core.cashflow import CFKind

        assert CFKind.FIXED.is_cash_settlement()
        assert CFKind.AMORTIZATION.is_cash_settlement()
        assert not CFKind.PIK.is_cash_settlement()
        assert not CFKind.DEFAULTED_NOTIONAL.is_cash_settlement()
        assert not CFKind.from_name("pik").is_cash_settlement()


class TestBuilderSpecs:
    def test_mortality_exact_benchmark_boundaries(self) -> None:
        from finstack_quant.cashflows.builder import PrepaymentModelSpec, abs_to_smm

        # CASHFLOWS-010 exact binary64 survival and loan-count references.
        psa = PrepaymentModelSpec.psa(45.45454545454545)
        assert psa.smm(month=11) == pytest.approx(0.9582037309389736, abs=2e-15, rel=0)
        assert abs_to_smm(2.3283064370807974e-10, 4_294_967_295) == 0.9999999997671694
        with pytest.raises(ValueError, match="month"):
            psa.smm(month=0)
        with pytest.raises(RuntimeError, match="mortality"):
            PrepaymentModelSpec.constant_cpr(5e-324).smm(1)

    def test_credit_models_validate_complete_curves_on_construction_and_restore(self) -> None:
        from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec

        with pytest.raises(ValueError, match="annual"):
            PrepaymentModelSpec.lockout(60, 1.2)
        for rates in ([], [0.1, -0.1]):
            with pytest.raises(ValueError, match="annual_cpr"):
                PrepaymentModelSpec.vector(rates)
            with pytest.raises(ValueError, match="annual_cdr"):
                DefaultModelSpec.vector(rates)
            with pytest.raises(ValueError, match="severity_by_month"):
                RecoveryModelSpec.vector(rates, 6)
            with pytest.raises(ValueError, match="annual_cdr"):
                DefaultModelSpec.from_json(json.dumps({"curve": "vector", "annual_cdr": rates}))
            with pytest.raises(ValueError, match="annual_cpr"):
                PrepaymentModelSpec.from_json(json.dumps({"curve": "vector", "annual_cpr": rates}))

    def test_floating_leg_compounding_observation_conventions_come_from_rust(self) -> None:
        """Explicit observation mechanics and overnight classification use Rust."""
        from finstack_quant.cashflows.builder import FloatingLegCompounding as C

        assert C.rate_cutoff(3).is_overnight()
        assert [c.is_overnight() for c in (C.SIMPLE, C.SIMPLE_AVERAGE, C.compounded_in_arrears(0))] == [
            False,
            True,
            True,
        ]
        with pytest.raises(TypeError):
            C.compounded_in_arrears()  # type: ignore[call-arg]

    def test_default_model_survival_helpers_come_from_rust(self) -> None:
        """CFCC-010: DefaultModelSpec.mdr / get_target are bound."""
        from finstack_quant.cashflows.builder import DefaultModelSpec

        timing = DefaultModelSpec.timing(0.10, [50.0, 50.0])
        assert timing.get_target(12) == pytest.approx(0.05, abs=1e-12)
        assert timing.get_target(0) == 0.0
        assert DefaultModelSpec.constant_cdr(0.02).get_target(12) is None
        # Timing curve: 50% of a 10% lifetime default in year 1, spread monthly.
        assert timing.mdr(6, 1.0) == pytest.approx(0.004166666666666667, abs=1e-15)
        assert timing.mdr(6, 0.5) == pytest.approx(0.008333333333333333, abs=1e-15)
        constant = DefaultModelSpec.constant_cdr(0.02)
        with pytest.raises(ValueError, match="available_fraction"):
            constant.mdr(6, 0.5)
        assert constant.mdr(6, None) == pytest.approx(0.0016821425527395345, abs=1e-15)
        with pytest.raises(ValueError, match="available_fraction"):
            timing.mdr(6, -1.0)

    def test_explicit_target_and_primary_recovery(self) -> None:
        from finstack_quant.cashflows.builder import DefaultModelSpec, RecoveryModelSpec

        # CASHFLOWS-011 bounded binary64 examples, using the smallest subnormal.
        target = DefaultModelSpec.timing(1.0, [5e-324, 1.0])
        with pytest.raises(ValueError, match="binary64"):
            target.get_target(1)
        with pytest.raises(ValueError, match="available_fraction"):
            target.mdr(1, None)
        assert target.mdr(1, 5e-324) == 0.08333333333333333
        with pytest.raises(ValueError, match="infeasible"):
            target.mdr(1, 0.0)
        recovery = RecoveryModelSpec.vector([1e-17, 0.75], 4294967295)
        assert recovery.get_severity(1) == 1e-17
        assert recovery.get_rate(1) == 1.0
        assert recovery.get_lag_months() == 4294967295
        assert recovery.get_rate(12) == 0.25
        with pytest.raises(ValueError, match="rate"):
            RecoveryModelSpec.from_json('{"curve":"vector","rate":0.5,"severity_by_month":[0.7],"lag_months":1}')

    def test_decimal_text_parses_with_core_parser(self) -> None:
        """CORE-009: str and Decimal inputs share Rust ``decimal::parse_decimal``."""
        from decimal import Decimal

        long_text = "1.23456789012345678901234567890123"
        for value in (long_text, Decimal(long_text), "1e-30", Decimal("1e-30")):
            with pytest.raises(ValueError, match="exactly representable as Decimal"):
                _sofr_rate(value)
        assert _sofr_rate(" 25 ").to_json() == _sofr_rate(Decimal("25")).to_json()
        assert _sofr_rate("2.5e1").to_json() == _sofr_rate(Decimal("25")).to_json()

    def test_schedule_params_constructor(self) -> None:
        from finstack_quant.cashflows.builder import ScheduleParams
        from finstack_quant.core.dates import DayCount, Tenor

        p = ScheduleParams(
            stub="short_front",
            grid="natural",
            adjust_accrual_dates=False,
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            calendar_id="weekends_only",
            business_day_convention="modified_following",
        )
        assert p.calendar_id == "weekends_only"
        assert str(p.grid) == "natural"

    def test_fixed_coupon_spec_decimal_rate(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import FixedCouponSpec

        spec = FixedCouponSpec(rate=Decimal("0.05"), schedule=_semiannual_30360(), coupon_type=cfb.CouponType.CASH)
        assert spec.rate == Decimal("0.05")

    def test_coupon_type_and_exchange(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import CouponType, PrincipalExchange

        assert CouponType.CASH is not None
        assert CouponType.PIK is not None
        assert CouponType.split(Decimal("0.5")) is not None
        for cash in (50, "1.0000000000000000000000000001", "-0.5"):
            with pytest.raises(ValueError, match="fraction"):
                CouponType.split(cash)
        assert PrincipalExchange.NONE != PrincipalExchange.INITIAL_AND_FINAL

    def test_amortization_and_notional(self) -> None:
        from finstack_quant.cashflows.builder import AmortizationSpec, Notional

        # Fieldless variant: class-attribute singleton (consistent with
        # CouponType.CASH), not a snake_case staticmethod.
        assert AmortizationSpec.NONE is not None
        n = Notional(Money(1_000_000.0, "USD"), "2025-01-15", AmortizationSpec.NONE)
        assert n.opening_date == dt.date(2025, 1, 15)
        with pytest.raises(TypeError, match="amort"):
            Notional(Money(100, "USD"), "2025-01-15")  # type: ignore[call-arg]
        with pytest.raises(ValueError, match="opening_date"):
            Notional.from_json('{"initial":{"amount":"100","currency":"USD"},"amort":"none"}')
        assert n.initial.amount == pytest.approx(1_000_000.0)
        assert str(n.currency()) == "USD"
        n.validate()
        spec = AmortizationSpec.linear_to(Money(0.0, "USD"))
        n2 = Notional(Money(1_000_000.0, "USD"), n.opening_date, amort=spec)
        n2.validate()
        with pytest.raises(ValueError, match="cannot exceed"):
            # LinearTo target above initial notional is invalid
            Notional(
                Money(100.0, "USD"),
                n.opening_date,
                amort=AmortizationSpec.linear_to(Money(200.0, "USD")),
            ).validate()

    def test_amortization_spec_hash_matches_equality(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import AmortizationSpec

        pos_zero = AmortizationSpec.percent_of_original_per_period("0.0")
        neg_zero = AmortizationSpec.percent_of_original_per_period(Decimal("-0.00"))
        assert pos_zero == neg_zero
        assert hash(pos_zero) == hash(neg_zero)

        scale_a = AmortizationSpec.linear_to(Money.from_decimal(Decimal("1.0"), "USD"))
        scale_b = AmortizationSpec.linear_to(Money.from_decimal(Decimal("1.00"), "USD"))
        assert scale_a == scale_b
        assert hash(scale_a) == hash(scale_b)

    def test_funded_balloon_round_trip_and_exact_standalone_validation(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            AmortizationSpec,
            CashFlowSchedule,
            FixedCouponSpec,
            Notional,
        )
        from finstack_quant.core.cashflow import CFKind

        with pytest.raises(ValueError, match="non-negative"):
            Notional(Money(-1, "USD"), "2025-01-15", AmortizationSpec.NONE)
        with pytest.raises(ValueError, match="cannot exceed"):
            Notional(
                Money.from_decimal(Decimal("9007199254740992"), "USD"),
                "2025-01-15",
                AmortizationSpec.linear_to(Money.from_decimal(Decimal("9007199254740993"), "USD")),
            )

        def funded(target: int) -> CashFlowSchedule:
            return (
                CashFlowSchedule
                .builder()
                .principal(Money(100, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2025, 7, 15))
                .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
                .add_principal_event({
                    "date": dt.date(2025, 3, 15),
                    "payment_date": dt.date(2025, 3, 17),
                    "delta": Money(1, "USD"),
                    "cash": Money(-1, "USD"),
                    "kind": CFKind.NOTIONAL,
                })
                .fixed_cf(
                    FixedCouponSpec(rate=Decimal("0.05"), schedule=_semiannual_30360(), coupon_type=cfb.CouponType.CASH)
                )
                .amortization(AmortizationSpec.weighted_schedule([1.0], final_notional=Money(target, "USD")))
                .build(None)
            )

        schedule = funded(101)
        terms = Notional(
            Money(100, "USD"),
            "2025-01-15",
            AmortizationSpec.weighted_schedule([1.0], final_notional=Money(101, "USD")),
        )
        assert Notional.from_json(terms.to_json()).to_json() == terms.to_json()
        restored = pickle.loads(pickle.dumps(terms))  # noqa: S301 - locally generated pickle
        assert restored.to_json() == terms.to_json()
        assert CashFlowSchedule.from_json(schedule.to_json()).to_json() == schedule.to_json()
        with pytest.raises(ValueError, match="final_notional"):
            funded(200)

    @pytest.mark.parametrize("variant", ["percent_of_original_per_period", "percent_of_remaining_per_period"])
    def test_exact_per_period_fraction(self, variant: str) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import AmortizationSpec

        factory = getattr(AmortizationSpec, variant)
        text = "0.1234567890123456789012345678"
        rule = factory(fraction=Decimal(text))
        assert rule.fraction == Decimal(text)
        assert rule == factory(text)
        assert json.loads(rule.to_json()) == {variant: {"fraction": text}}
        assert AmortizationSpec.from_json(rule.to_json()) == rule
        assert factory(0).fraction == Decimal(0)
        assert factory(1).fraction == Decimal(1)
        assert AmortizationSpec.NONE.fraction is None
        with pytest.raises(TypeError):
            factory(pct="0.05")
        for invalid in (True, 0.05, math.nan, math.inf):
            with pytest.raises(TypeError):
                factory(invalid)
        for invalid in ("5%", "-1e-28", "1e-29", 5, Decimal("1.0000000000000000000000000001")):
            with pytest.raises(ValueError, match=r"(?i)fraction|decimal|amortization"):
                factory(invalid)
        for payload in ({"fraction": 0.05}, {"pct": 0.05}, {"fraction": text, "pct": 0.05}):
            with pytest.raises(ValueError, match=r"(?i)fraction|decimal|pct|string"):
                AmortizationSpec.from_json(json.dumps({variant: payload}))

    @pytest.mark.parametrize("value", [math.nan, math.inf, -math.inf])
    def test_nonfinite_amortization_weights_cannot_be_serialized(self, value: float) -> None:
        from finstack_quant.cashflows.builder import AmortizationSpec

        rule = AmortizationSpec.weighted_schedule([1.0, value])
        with pytest.raises(ValueError, match="finite"):
            rule.to_json()
        with pytest.raises(ValueError, match="finite"):
            pickle.dumps(rule)

    def test_fee_spec_factories(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import FeeAccrualBasis, FeeBase, FeeSpec
        from finstack_quant.core.dates import DayCount, Tenor
        from finstack_quant.core.types import Rate

        # Fieldless variant: class-attribute singleton (consistent with
        # CouponType.CASH), not a snake_case staticmethod.
        assert FeeBase.DRAWN is not None
        fixed = FeeSpec.fixed(dt.date(2025, 1, 15), Money(-5_000.0, "USD"))
        assert fixed is not None
        periodic = FeeSpec.periodic_bp(
            base=FeeBase.undrawn(commitment=Money(10_000_000.0, "USD")),
            bp=Rate(0.0025125),
            frequency=Tenor.quarterly(),
            day_count=DayCount.ACT_360,
            business_day_convention="modified_following",
            calendar_id="weekends_only",
            accrual_basis=FeeAccrualBasis.INTEGRATED,
            stub="short_front",
        )
        assert periodic.bp == Decimal("25.125")

    def test_floating_rate_spec_validate(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import FloatingRateSpec
        from finstack_quant.core.types import Bps, Rate

        spec = FloatingRateSpec(
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp=Decimal("200"),
            gearing_includes_spread=True,
            reset_lag_days=2,
            compounding="simple",
            gearing=1.25,
            index_floor_bp=Bps(0),
            index_cap_bp=100.125,
            all_in_floor_bp=Rate(0.0025125),
            all_in_cap_bp=None,
        )
        spec.validate()
        assert spec.gearing == Decimal("1.25")
        assert spec.index_floor_bp == Decimal(0)
        assert spec.index_cap_bp == Decimal("100.125")
        assert spec.all_in_floor_bp == Decimal("25.125")
        assert spec.all_in_cap_bp is None
        with pytest.raises(ValueError, match="index_floor_bp"):
            FloatingRateSpec(
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp=Decimal("200"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=2,
                compounding="simple",
                index_floor_bp=Decimal("100"),
                index_cap_bp=Decimal("50"),
            )

    def test_schedule_params_and_fixed_coupon_defaults_match_json(self) -> None:
        """Typed constructors must not hand-re-encode private Rust serde defaults.

        `ScheduleParams.new` and `FixedCouponSpec.new` re-derive several
        defaults (business_day_convention, stub, grid) that live in Rust's
        private `serde_defaults.rs` / `Default` impls rather than a shared
        public constant. Build the same schedule through the typed path
        (all optional fields omitted) and through the JSON path (same
        fields omitted from the wire payload) and assert the results are
        byte-for-byte identical, so a future change to a Rust default either
        flows through automatically or fails here.

        The 13-month horizon (2025-01-15 -> 2026-02-15) is deliberately not
        an exact multiple of the 3M frequency, so the default `stub`
        (ShortFront) actually produces a short front period instead of an
        exact grid -- a 12-month horizon would make the stub default inert.
        The quarterly anchors this produces (2025-02-15, 2025-11-15,
        2026-02-15) land on a Saturday/Saturday/Sunday, so the default
        `business_day_convention` (ModifiedFollowing) actually rolls those payment dates
        forward -- an all-weekday horizon would make `business_day_convention` (and, since
        `adjust_accrual_dates` defaults to `false`, the fact that accrual
        boundaries stay unadjusted while payment dates roll) inert too.
        """
        from decimal import Decimal
        import json

        from finstack_quant.cashflows import build_cashflow_schedule
        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FixedCouponSpec,
            ScheduleParams,
        )
        from finstack_quant.core.dates import DayCount

        issue = dt.date(2025, 1, 15)
        maturity = dt.date(2026, 2, 15)

        typed_schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), issue, issue, maturity)
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .fixed_cf(
                FixedCouponSpec(
                    rate=Decimal("0.05"),
                    schedule=ScheduleParams(
                        stub="short_front",
                        grid="natural",
                        adjust_accrual_dates=False,
                        frequency=Tenor.parse("3M"),
                        day_count=DayCount.ACT_360,
                        calendar_id="weekends_only",
                        business_day_convention="modified_following",
                    ),
                    coupon_type=cfb.CouponType.CASH,
                )
            )
            .build(None)
        )

        json_spec = json.dumps({
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-02-15",
            "coupon_program": [
                {
                    "kind": "fixed",
                    "spec": {
                        "rate": "0.05",
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 3, "unit": "months"},
                            "day_count": "act_360",
                            "calendar_id": "weekends_only",
                            "business_day_convention": "modified_following",
                            "stub": "short_front",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        })
        json_schedule = build_cashflow_schedule(json.loads(json_spec)).to_json()

        # Sanity check that this fixture genuinely exercises the defaults it
        # claims to: a short front stub (5 coupons, not the 4 an exact
        # 12-month/3M grid would produce) and at least one payment date
        # rolled off a weekend by the default ModifiedFollowing business_day_convention.
        typed_coupons = typed_schedule.coupons()
        assert len(typed_coupons) == 5  # stub + 4 regular quarters
        coupon_dates = [cf.date for cf in typed_coupons]
        assert dt.date(2025, 2, 17) in coupon_dates  # rolled off Sat 2025-02-15
        assert dt.date(2025, 2, 15) not in coupon_dates

        assert json.loads(typed_schedule.to_json()) == json.loads(json_schedule)

    def test_explicit_term_rate_spec_matches_json(self) -> None:
        """Explicit term-rate controls and schedules agree through both host paths."""
        from decimal import Decimal
        import json

        from finstack_quant.cashflows import build_cashflow_schedule
        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingRateSpec,
            ScheduleParams,
        )
        from finstack_quant.core.dates import DayCount
        from finstack_quant.core.market_data import ForwardCurve, MarketContext

        # base_date must be on/before every reset date; the first reset
        # trails the issue date by the contractual 2-business-day reset lag.
        curve = ForwardCurve.flat("USD-SOFR-3M", dt.date(2025, 1, 1), 0.04, "act_360")
        market = MarketContext().insert(curve)

        typed_schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(
                FloatingCouponSpec(
                    rate_spec=FloatingRateSpec(
                        index_id="USD-SOFR-3M",
                        forward_curve_id="USD-SOFR-3M",
                        spread_bp=Decimal("150"),
                        gearing="1",
                        gearing_includes_spread=True,
                        reset_lag_days=2,
                        compounding="simple",
                    ),
                    schedule=ScheduleParams(
                        stub="short_front",
                        grid="natural",
                        adjust_accrual_dates=False,
                        frequency=Tenor.parse("3M"),
                        day_count=DayCount.ACT_360,
                        calendar_id="weekends_only",
                        business_day_convention="modified_following",
                    ),
                    coupon_type=cfb.CouponType.CASH,
                )
            )
            .build(market, dt.date(2025, 1, 1))
        )

        json_spec = json.dumps({
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "coupon_program": [
                {
                    "kind": "floating",
                    "spec": {
                        "rate_spec": {
                            "index_id": "USD-SOFR-3M",
                            "forward_curve_id": "USD-SOFR-3M",
                            "spread_bp": "150",
                            "gearing": "1",
                            "gearing_includes_spread": True,
                            "reset_lag_days": 2,
                            "compounding": "simple",
                        },
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 3, "unit": "months"},
                            "day_count": "act_360",
                            "calendar_id": "weekends_only",
                            "business_day_convention": "modified_following",
                            "stub": "short_front",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        })
        json_schedule = build_cashflow_schedule(json.loads(json_spec), market, dt.date(2025, 1, 1)).to_json()

        assert json.loads(typed_schedule.to_json()) == json.loads(json_schedule)

    def test_explicit_overnight_index_constraints_match_json(self) -> None:
        """A forward crossing the 3% floor distinguishes daily and period controls."""
        from decimal import Decimal
        import json

        from finstack_quant.cashflows import build_cashflow_schedule
        from finstack_quant.cashflows.builder import (
            CashFlowMeta,
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingLegCompounding,
            FloatingRateSpec,
            OvernightIndexConstraintApplication,
            ScheduleParams,
        )
        from finstack_quant.core.dates import DayCount
        from finstack_quant.core.market_data import ForwardCurve, MarketContext

        # Log-linear factors give piecewise-flat instantaneous forwards: 0.1%
        # to t = 0.05, a 0.01y bridge at their 15.05% average, then 30%.
        curve = ForwardCurve(
            id="USD-SOFR",
            base_date=dt.date(2025, 1, 1),
            knots=[(0.05, 0.9999500012499791), (0.06, 0.998446208386072), (1.0, 0.7531017004074549)],
            interp="log_linear",
            extrapolation="extend",
            day_count="act_360",
        )
        market = MarketContext().insert(curve)

        def build_schedule(overnight_index_constraints: OvernightIndexConstraintApplication) -> CashFlowSchedule:
            rate_spec = FloatingRateSpec(
                index_id="USD-SOFR",
                forward_curve_id="USD-SOFR",
                spread_bp=Decimal("0"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=0,
                index_floor_bp=Decimal("300"),
                compounding=FloatingLegCompounding.compounded_in_arrears(0),
                overnight_basis=DayCount.ACT_360,
                overnight_index_constraints=overnight_index_constraints,
            )
            return (
                CashFlowSchedule
                .builder()
                .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
                .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
                .amortization(cfb.AmortizationSpec.NONE)
                .floating_cf(
                    FloatingCouponSpec(
                        rate_spec=rate_spec,
                        schedule=ScheduleParams(
                            stub="short_front",
                            grid="natural",
                            adjust_accrual_dates=False,
                            frequency=Tenor.parse("3M"),
                            day_count=DayCount.ACT_360,
                            calendar_id="weekends_only",
                            business_day_convention="modified_following",
                        ),
                        coupon_type=cfb.CouponType.CASH,
                    )
                )
                .build(market, dt.date(2025, 1, 1))
            )

        typed_schedule = build_schedule(OvernightIndexConstraintApplication.DAILY)
        parents = typed_schedule.get_meta().overnight_coupons
        assert len(parents) == 4
        assert parents[0]["currency"] == "USD"
        assert CashFlowMeta(representation="projected", overnight_coupons=parents).overnight_coupons == parents

        json_spec = json.dumps({
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "coupon_program": [
                {
                    "kind": "floating",
                    "spec": {
                        "rate_spec": {
                            "index_id": "USD-SOFR",
                            "forward_curve_id": "USD-SOFR",
                            "spread_bp": "0",
                            "gearing": "1",
                            "gearing_includes_spread": True,
                            "reset_lag_days": 0,
                            "overnight_index_constraints": "daily",
                            "index_floor_bp": "300",
                            "compounding": {"compounded_in_arrears": {"lookback_days": 0}},
                            "overnight_basis": "act_360",
                        },
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 3, "unit": "months"},
                            "day_count": "act_360",
                            "calendar_id": "weekends_only",
                            "business_day_convention": "modified_following",
                            "stub": "short_front",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        })
        json_schedule = build_cashflow_schedule(json.loads(json_spec), market, dt.date(2025, 1, 1)).to_json()

        # Both methods use the same raw observations and differ in when the floor binds.
        period_schedule = build_schedule(OvernightIndexConstraintApplication.PERIOD)
        assert json.loads(typed_schedule.to_json()) != json.loads(period_schedule.to_json())

        assert json.loads(typed_schedule.to_json()) == json.loads(json_schedule)

    def test_floating_projection_requires_curve_in_both_builders(self) -> None:
        """A missing projection source raises the same error through the typed and JSON builders."""
        from decimal import Decimal
        import json

        from finstack_quant.cashflows import build_cashflow_schedule
        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingRateSpec,
            ScheduleParams,
        )
        from finstack_quant.core.dates import DayCount

        typed_builder = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(
                FloatingCouponSpec(
                    rate_spec=FloatingRateSpec(
                        index_id="USD-SOFR-3M",
                        forward_curve_id="USD-SOFR-3M",
                        spread_bp=Decimal("150"),
                        gearing="1",
                        gearing_includes_spread=True,
                        reset_lag_days=2,
                        compounding="simple",
                    ),
                    schedule=ScheduleParams(
                        stub="short_front",
                        grid="natural",
                        adjust_accrual_dates=False,
                        frequency=Tenor.parse("3M"),
                        day_count=DayCount.ACT_360,
                        calendar_id="weekends_only",
                        business_day_convention="modified_following",
                    ),
                    coupon_type=cfb.CouponType.CASH,
                )
            )
        )
        with pytest.raises(ValueError, match="needs a market and an as_of date") as typed_exc:
            typed_builder.build(None)

        json_spec = json.dumps({
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "coupon_program": [
                {
                    "kind": "floating",
                    "spec": {
                        "rate_spec": {
                            "index_id": "USD-SOFR-3M",
                            "forward_curve_id": "USD-SOFR-3M",
                            "spread_bp": "150",
                            "gearing": "1",
                            "gearing_includes_spread": True,
                            "reset_lag_days": 2,
                            "compounding": "simple",
                        },
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 3, "unit": "months"},
                            "day_count": "act_360",
                            "calendar_id": "weekends_only",
                            "business_day_convention": "modified_following",
                            "stub": "short_front",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        })
        with pytest.raises(ValueError, match="needs a market and an as_of date") as json_exc:
            build_cashflow_schedule(json.loads(json_spec))

        assert type(typed_exc.value) is type(json_exc.value)
        assert str(typed_exc.value) == str(json_exc.value)

    def test_credit_model_specs(self) -> None:
        from finstack_quant.cashflows.builder import (
            DefaultModelSpec,
            PrepaymentModelSpec,
            RecoveryModelSpec,
        )

        psa = PrepaymentModelSpec.psa(1.0)
        assert psa.smm(30) > psa.smm(1)
        assert json.loads(PrepaymentModelSpec.constant_cpr(0.06).to_json())["cpr"] == pytest.approx(0.06)
        sda = DefaultModelSpec.sda_age(1.0)
        assert sda.mdr(30, None) > sda.mdr(1, None)
        assert json.loads(DefaultModelSpec.constant_cdr(0.02).to_json())["cdr"] == pytest.approx(0.02)
        rec = RecoveryModelSpec.constant(rate=0.40, lag_months=12)
        rec.validate()
        assert rec.get_lag_months() == 12
        with pytest.raises(ValueError, match="recovery rate"):
            RecoveryModelSpec.constant(rate=1.5, lag_months=0).validate()


class TestCashFlowBuilder:
    @staticmethod
    def _quarterly_bond() -> CashFlowSchedule:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FixedCouponSpec,
        )

        return (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .fixed_cf(
                FixedCouponSpec(rate=Decimal("0.05"), schedule=_quarterly_act360(), coupon_type=cfb.CouponType.CASH)
            )
            .build(None)
        )

    def test_fixed_quarterly_bond_flows(self) -> None:
        from finstack_quant.core.cashflow import CFKind

        schedule = self._quarterly_bond()
        flows = schedule.get_flows()
        assert len(flows) == 6

        # Initial funding: -1MM notional at issue.
        assert flows[0].date == dt.date(2025, 1, 15)
        assert flows[0].kind == CFKind.NOTIONAL
        assert flows[0].amount.amount == pytest.approx(-1_000_000.0)

        # Four Act/360 coupons: 90/91/92/92 day accrual periods.
        expected_coupons = [
            (dt.date(2025, 4, 15), 12_500.0),
            (dt.date(2025, 7, 15), 12_638.888888888889),
            (dt.date(2025, 10, 15), 12_777.777777777777),
            (dt.date(2026, 1, 15), 12_777.777777777777),
        ]
        coupon_flows = [f for f in flows if f.kind == CFKind.FIXED]
        assert len(coupon_flows) == 4
        for flow, (date, amount) in zip(coupon_flows, expected_coupons, strict=True):
            assert flow.date == date
            assert flow.amount.amount == pytest.approx(amount, abs=1e-6)
            assert str(flow.amount.currency) == "USD"
            assert flow.rate == pytest.approx(0.05)

        # Redemption at maturity, after the same-date final coupon.
        assert flows[5].date == dt.date(2026, 1, 15)
        assert flows[5].kind == CFKind.NOTIONAL
        assert flows[5].amount.amount == pytest.approx(1_000_000.0)

    def test_build_requires_principal(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FixedCouponSpec,
        )

        builder = CashFlowSchedule.builder().fixed_cf(
            FixedCouponSpec(rate=Decimal("0.05"), schedule=_quarterly_act360(), coupon_type=cfb.CouponType.CASH)
        )
        with pytest.raises(KeyError):
            # Missing principal maps to InputError::NotFound -> KeyError.
            builder.build(None)

    def test_floating_without_curve_raises(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingRateSpec,
        )

        spec = FloatingCouponSpec(
            rate_spec=FloatingRateSpec(
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp=Decimal("200"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=2,
                compounding="simple",
            ),
            schedule=_quarterly_act360(),
            coupon_type=cfb.CouponType.CASH,
        )
        builder = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(spec)
        )
        with pytest.raises((KeyError, ValueError)):
            builder.build(None)

    def test_floating_with_market_context_builds(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingRateSpec,
        )
        from finstack_quant.core.cashflow import CFKind
        from finstack_quant.core.market_data import ForwardCurve, MarketContext

        # base_date must be on/before every reset date; the first reset
        # trails the issue date by the contractual 2-business-day reset lag.
        curve = ForwardCurve.flat("USD-SOFR-3M", dt.date(2025, 1, 1), 0.04, "act_360")
        market = MarketContext().insert(curve)
        spec = FloatingCouponSpec(
            rate_spec=FloatingRateSpec(
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp=Decimal("0"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=2,
                compounding="simple",
            ),
            schedule=_quarterly_act360(),
            coupon_type=cfb.CouponType.CASH,
        )
        schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(spec)
            .build(market, dt.date(2025, 1, 1))
        )
        floats = [f for f in schedule.get_flows() if f.kind == CFKind.FLOATING]
        assert len(floats) == 4
        # USNY T+2 resets, flat continuous 4% to simple ACT/360, sub-cent tolerance.
        assert [f.amount.amount for f in floats] == pytest.approx(
            [10050.167084168059, 10162.401115619245, 10274.6476182112, 10274.6476182112], abs=1e-8
        )

    def test_fixed_to_float_builds(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FixedCouponSpec,
            FloatingCouponSpec,
            FloatingRateSpec,
        )
        from finstack_quant.core.cashflow import CFKind
        from finstack_quant.core.market_data import ForwardCurve, MarketContext

        market = MarketContext().insert(ForwardCurve.flat("USD-SOFR-3M", dt.date(2025, 1, 1), 0.04, "act_360"))

        floating = FloatingCouponSpec(
            rate_spec=FloatingRateSpec(
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp=Decimal("200"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=2,
                compounding="simple",
            ),
            schedule=_quarterly_act360(),
            coupon_type=cfb.CouponType.CASH,
        )
        schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2027, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .fixed_to_float(
                dt.date(2026, 1, 15),
                FixedCouponSpec(Decimal("0.04"), _semiannual_30360(), coupon_type=cfb.CouponType.CASH),
                floating,
            )
            .build(market, dt.date(2025, 1, 1))
        )
        kinds = {f.kind for f in schedule.get_flows()}
        assert CFKind.FIXED in kinds
        assert CFKind.FLOATING in kinds

    def test_float_margin_steps_are_effective_from(self) -> None:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FloatingCouponSpec,
            FloatingRateSpec,
        )
        from finstack_quant.core.cashflow import CFKind
        from finstack_quant.core.market_data import ForwardCurve, MarketContext

        market = MarketContext().insert(ForwardCurve.flat("USD-SOFR-3M", dt.date(2025, 1, 1), 0.0, "act_360"))

        spec = FloatingCouponSpec(
            rate_spec=FloatingRateSpec(
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp=Decimal("200"),
                gearing="1",
                gearing_includes_spread=True,
                reset_lag_days=2,
                compounding="simple",
            ),
            schedule=_quarterly_act360(),
            coupon_type=cfb.CouponType.CASH,
        )
        schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .float_margin_steps([(dt.date(2025, 7, 15), Decimal("250"))], spec)
            .build(market, dt.date(2025, 1, 1))
        )
        floats = sorted(
            (f for f in schedule.get_flows() if f.kind == CFKind.FLOATING),
            key=lambda f: f.date,
        )
        # With a zero forward curve, each coupon equals 1M × spread × days/360.
        # The base 200 bp applies before the 2025-07-15 step, 250 bp from it.
        expected = [
            5_000.0,
            5_055.555555555556,
            6_388.888888888889,
            6_388.888888888889,
        ]
        assert [f.amount.amount for f in floats] == pytest.approx(expected, rel=1e-12)

    def test_add_principal_event_requires_kind(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowSchedule

        builder = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
        )
        with pytest.raises(ValueError, match="missing field `kind`"):
            builder.add_principal_event({
                "date": "2025-06-15",
                "payment_date": "2025-06-17",
                "delta": Money(-100_000.0, "USD"),
                "cash": Money(100_000.0, "USD"),
            })

    def test_add_principal_event_repayment_with_explicit_kind(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowSchedule
        from finstack_quant.core.cashflow import CFKind

        schedule = (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .add_principal_event({
                "date": dt.date(2025, 6, 15),
                "payment_date": dt.date(2025, 6, 17),
                "delta": Money(-100_000.0, "USD"),
                "cash": Money(100_000.0, "USD"),
                "kind": CFKind.AMORTIZATION,
            })
            .build(None)
        )
        flows = schedule.get_flows()
        repayment = next(f for f in flows if f.date == dt.date(2025, 6, 17))
        assert repayment.balance_date == dt.date(2025, 6, 15)
        assert repayment.kind == CFKind.AMORTIZATION
        assert repayment.amount.amount == pytest.approx(100_000.0)


class TestCashFlowSchedule:
    @staticmethod
    def _bond() -> CashFlowSchedule:
        return TestCashFlowBuilder._quarterly_bond()

    def test_accessors(self) -> None:
        from finstack_quant.core.dates import DayCount

        schedule = self._bond()
        assert len(schedule.coupons()) == 4
        assert schedule.dates()[0] == dt.date(2025, 1, 15)
        opening = schedule.get_opening()
        assert opening["opening_date"] == "2025-01-15"
        assert opening["balance"] == {"amount": "1000000", "currency": "USD"}
        assert schedule.coupons()[0].accrual.day_count == DayCount.ACT_360
        meta = schedule.get_meta()
        assert meta.issue_date == dt.date(2025, 1, 15)
        assert meta.maturity == dt.date(2026, 1, 15)
        assert "weekends_only" in meta.calendar_ids
        schedule.validate()

    def test_calendar_year_ladder_keeps_currencies_apart(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
        from finstack_quant.core.cashflow import CashFlow, CFKind

        rows = [CashFlow("2025-06-01", Money(100, currency), CFKind.FIXED, 0.0) for currency in ("USD", "EUR")]
        schedule = CashFlowSchedule.from_flows(rows, None, CashFlowMeta(representation="contractual"))
        ladder = schedule.calendar_year_ladder().to_records()
        assert [(row["currency"], row["other_cash"]) for row in ladder] == [("EUR", "100"), ("USD", "100")]

    def test_outstanding_by_date(self) -> None:
        schedule = self._bond()
        path = schedule.outstanding_by_date()
        first_date, first_balance = path[0]
        last_date, last_balance = path[-1]
        assert first_date == dt.date(2025, 1, 15)
        assert first_balance.amount == pytest.approx(1_000_000.0)
        assert last_date == dt.date(2026, 1, 15)
        assert last_balance.amount == pytest.approx(0.0, abs=1e-9)

    def test_to_dataframe(self) -> None:
        pd = pytest.importorskip("pandas")
        pl = pytest.importorskip("polars")

        schedule = self._bond()
        df = schedule.to_pandas()
        assert list(df.columns) == [
            "date",
            "reset_date",
            "kind",
            "amount",
            "currency",
            "accrual_factor",
            "rate",
            "accrual",
            "principal_delta",
            "principal_date",
            "settlement_source",
        ]
        assert isinstance(df["date"].iloc[0], dt.date)
        pl_df = schedule.to_polars()
        assert pl_df["date"].dtype == pl.Date
        assert "closing_outstanding" in schedule.to_pandas(outstanding=True).columns
        assert "closing_outstanding" in schedule.to_arrow(outstanding=True).column_names()
        assert len(df) == 6
        assert set(df["kind"]) == {"fixed", "notional"}
        assert set(df["currency"]) == {"USD"}
        # Funding, quarterly 5% ACT/360 coupons, redemption. Allow sub-cent conversion noise.
        amounts = [-1_000_000.0, 12500.0, 12638.888888888889, 12777.777777777777, 12777.777777777777, 1_000_000.0]
        assert df["amount"].tolist() == pytest.approx(amounts, abs=1e-9)
        assert pl_df["amount"].to_list() == pytest.approx(amounts, abs=1e-9)
        assert [f.amount.amount for f in schedule.get_flows()] == pytest.approx(amounts, abs=1e-9)
        assert isinstance(df, pd.DataFrame)

    def test_dataframe_outstanding_uses_economic_dates_and_initial_notional(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
        from finstack_quant.core.cashflow import CashFlow, CFKind

        rows = [
            CashFlow("2025-01-02", Money(1, "USD"), CFKind.FIXED, 0.0),
            CashFlow("2025-01-05", Money(1, "USD"), CFKind.FIXED, 0.0),
            CashFlow("2025-01-06", Money(20, "USD"), CFKind.NOTIONAL, 0.0, principal=(Money(-20, "USD"), "2025-01-05")),
        ]
        schedule = CashFlowSchedule.from_flows(
            rows,
            {"opening_date": "2025-01-01", "balance": Money(100, "USD"), "through_date": "2025-01-06"},
            CashFlowMeta(representation="contractual", issue_date="2025-01-01"),
        )
        assert schedule.to_pandas(outstanding=True)["closing_outstanding"].tolist() == [100.0, 80.0, 80.0]

    def test_json_round_trip_matches_json_bridge(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowSchedule

        schedule = self._bond()
        payload = schedule.to_json()
        round_tripped = CashFlowSchedule.from_json(payload)
        assert len(round_tripped.get_flows()) == len(schedule.get_flows())

    def test_merge_cashflow_schedules(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule, merge_cashflow_schedules

        tracked = self._bond()
        with pytest.raises(ValueError, match="untracked"):
            merge_cashflow_schedules([tracked])
        meta = CashFlowMeta(representation="contractual")
        native = CashFlowSchedule.from_flows(tracked.get_flows(), None, meta)
        merged = merge_cashflow_schedules([native, native])
        assert merged.get_opening() is None
        assert len(merged.get_flows()) == 12
        # Two distinct funding, coupon and principal rows at their contractual dates.
        expected = [
            -1_000_000.0,
            -1_000_000.0,
            12500.0,
            12500.0,
            12638.888888888889,
            12638.888888888889,
            12777.777777777777,
            12777.777777777777,
            12777.777777777777,
            12777.777777777777,
            1_000_000.0,
            1_000_000.0,
        ]
        assert [f.amount.amount for f in merged.get_flows()] == pytest.approx(expected, abs=1e-9)


class TestAccrual:
    @staticmethod
    def _semiannual_bond() -> CashFlowSchedule:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import (
            CashFlowSchedule,
            FixedCouponSpec,
        )

        return (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .fixed_cf(
                FixedCouponSpec(rate=Decimal("0.05"), schedule=_semiannual_30360(), coupon_type=cfb.CouponType.CASH)
            )
            .build(None)
        )

    def test_accrued_interest_value(self) -> None:
        from finstack_quant.cashflows.accrual import accrued_interest

        schedule = self._semiannual_bond()
        # Hand-computed: coupon 25,000 per period; 30/360 elapsed 90/360 = 0.25 of a
        # 0.5-year period -> 25,000 * 0.5 = 12,500.00 exactly (see plan Task 5).
        accrued = accrued_interest(schedule, dt.date(2025, 4, 15), "USD", [])
        assert str(accrued.currency) == "USD"
        assert accrued.amount == pytest.approx(12_500.0, abs=1e-6)

    def test_accrued_interest_requires_the_coupon_accrual_period(self) -> None:
        from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest
        from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
        from finstack_quant.core.cashflow import CashFlow

        schedule = CashFlowSchedule.from_flows(
            [CashFlow("2025-07-15", Money(25_000, "USD"), "fixed", 0.5)],
            None,
            CashFlowMeta(representation="contractual"),
        )
        with pytest.raises(ValueError, match="accrual"):
            AccrualIndex.build(schedule, "USD", [])
        with pytest.raises(ValueError, match="accrual"):
            accrued_interest(schedule, "2025-04-15", "USD", [])

    def test_original_coupon_period_survives_accrual_slice_roundtrip(self) -> None:
        from finstack_quant.core.cashflow import CashFlowAccrual
        from finstack_quant.core.dates import DayCount

        context = DayCountContext("weekends_only", end_is_termination_date=False)
        parent = CashFlowAccrual("2025-01-01", "2025-07-01", DayCount.ACT_360, context)
        part = CashFlowAccrual("2025-04-01", "2025-07-01", DayCount.ACT_360, context)
        restored = CashFlowAccrual.from_json(part.with_coupon_period(parent).to_json())
        assert restored.coupon_period is not None
        assert restored.coupon_period.start == dt.date(2025, 1, 1)
        assert restored.start == dt.date(2025, 4, 1)
        with pytest.raises(ValueError, match="coupon quotation period"):
            parent.with_coupon_period(part)

    def test_accrued_zero_outside_periods(self) -> None:
        from finstack_quant.cashflows.accrual import accrued_interest

        schedule = self._semiannual_bond()
        assert accrued_interest(schedule, dt.date(2024, 12, 31), "USD", []).amount == pytest.approx(0.0)

    def test_accrual_rejects_mismatched_quotation_inputs(self) -> None:
        from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest

        schedule = self._semiannual_bond()
        with pytest.raises(ValueError, match=r"(?i)currency"):
            accrued_interest(schedule, "2025-04-15", "EUR", [])
        with pytest.raises(ValueError, match="first ex date"):
            AccrualIndex.build(schedule, "USD", [None])
        with pytest.raises(ValueError, match="first ex date"):
            AccrualIndex.build(schedule, "USD", ["2025-07-16", None])

    def test_accrual_index_and_one_shot_apply_inclusive_first_ex(self) -> None:
        from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest

        schedule = self._semiannual_bond()
        first_ex_dates = [dt.date(2025, 7, 8), None]
        index = AccrualIndex.build(schedule, "USD", first_ex_dates)
        assert index.get_accrued_after_payments("2025-07-08", "2025-07-15") == Money(0, "USD")
        # USD 25,000 semiannual coupons. The 30/360 clock reads 172 and 173
        # days immediately before and on detachment, then resets on payment.
        for as_of, expected in [
            ("2025-07-07", 23888.88888888889),
            ("2025-07-08", -972.2222222222222),
            ("2025-07-15", 0),
            ("2025-10-15", 12500),
        ]:
            assert index.get_accrued(as_of).amount == pytest.approx(expected, abs=1e-9)
            assert accrued_interest(schedule, as_of, "USD", first_ex_dates).amount == pytest.approx(expected, abs=1e-9)

    def test_accrual_index_build_keyword_args(self) -> None:
        """Regression test: AccrualIndex.build accepts 'schedule=' keyword argument.

        This ensures the parameter name matches the advertised text_signature and .pyi.
        """
        from finstack_quant.cashflows.accrual import AccrualIndex

        schedule = self._semiannual_bond()

        # Test keyword form (regression test for signature/text_signature mismatch)
        index_kw = AccrualIndex.build(schedule=schedule, currency="USD", first_ex_dates=[])

        # Test positional form still works
        index_pos = AccrualIndex.build(schedule, "USD", [])

        # Both forms produce equivalent results
        as_of = dt.date(2025, 4, 15)
        assert index_kw.get_accrued(as_of).amount == pytest.approx(12_500.0, abs=1e-9)
        assert index_pos.get_accrued(as_of).amount == pytest.approx(12_500.0, abs=1e-9)


class TestAggregation:
    def test_cash_total(self) -> None:
        from finstack_quant.cashflows.aggregation import cash_total

        flows = [
            (dt.date(2025, 1, 15), Money(50_000.0, "USD")),
            (dt.date(2025, 7, 15), Money(50_000.0, "USD")),
        ]
        total = cash_total(flows, "USD")
        assert total.amount == pytest.approx(100_000.0)
        assert str(total.currency) == "USD"
        # Currency mismatch is rejected, never silently converted.
        with pytest.raises(ValueError, match="Currency mismatch"):
            cash_total(flows, "EUR")

    def test_cash_total_empty(self) -> None:
        from finstack_quant.cashflows.aggregation import cash_total

        total = cash_total([], "USD")
        assert total.amount == pytest.approx(0.0)

    def test_aggregate_by_period(self) -> None:
        from finstack_quant.cashflows.aggregation import aggregate_by_period
        from finstack_quant.core.dates import build_periods

        flows = [
            (dt.date(2025, 3, 15), Money(100.0, "USD")),
            (dt.date(2025, 8, 1), Money(25.0, "USD")),
            (dt.date(2025, 8, 2), Money(25.0, "EUR")),
        ]
        periods = build_periods("2025Q1..Q4")
        out = aggregate_by_period(flows, periods)
        assert out["2025Q1"]["USD"].amount == pytest.approx(100.0)
        assert out["2025Q3"]["USD"].amount == pytest.approx(25.0)
        assert out["2025Q3"]["EUR"].amount == pytest.approx(25.0)
        # Periods with no flows are omitted.
        assert "2025Q2" not in out
        assert out.periods == ["2025Q1", "2025Q3"]
        frame = out.to_pandas()
        assert list(frame.columns) == ["period", "currency", "amount"]
        assert len(frame) == 3
        assert out.to_polars().height == 3
        assert out.to_arrow().num_rows == 3

    def test_calendar_year_ladder(self) -> None:
        from finstack_quant.cashflows.aggregation import calendar_year_ladder
        from finstack_quant.core.cashflow import CashFlow, CFKind

        maturity = dt.date(2034, 3, 15)
        repaid = (Money(-1000.0, "USD"), maturity)
        ladder = calendar_year_ladder([
            CashFlow(maturity, Money(1000.0, "USD"), CFKind.NOTIONAL, 0.0, principal=repaid),
            CashFlow(dt.date(2027, 3, 15), Money(100.0, "USD"), CFKind.FIXED, 0.5),
            CashFlow(dt.date(2027, 9, 15), Money(50.0, "USD"), CFKind.FIXED, 0.5),
        ])
        assert ladder.to_records() == [
            {"year": 2027, "currency": "USD", "principal_cash": "0", "other_cash": "150"},
            {"year": 2034, "currency": "USD", "principal_cash": "1000", "other_cash": "0"},
        ]

    def test_calendar_year_ladder_rejects_non_cash_rows(self) -> None:
        from finstack_quant.cashflows.aggregation import calendar_year_ladder
        from finstack_quant.core.cashflow import CashFlow, CFKind

        day = dt.date(2027, 3, 15)
        pik = CashFlow(day, Money(0.0, "USD"), CFKind.PIK, 0.5, principal=(Money(50.0, "USD"), day))
        with pytest.raises(ValueError, match="takes cash rows"):
            calendar_year_ladder([pik])

    def test_aggregate_by_period_keyword_args(self) -> None:
        """Regression test: aggregate_by_period accepts keyword arguments.

        This ensures the parameter names match the advertised text_signature
        and .pyi (see the AccrualIndex.build lesson from task 5).
        """
        from finstack_quant.cashflows.aggregation import aggregate_by_period
        from finstack_quant.core.dates import build_periods

        flows = [(dt.date(2025, 3, 15), Money(100.0, "USD"))]
        periods = build_periods("2025Q1..Q4")
        out = aggregate_by_period(flows=flows, periods=periods)
        assert out["2025Q1"]["USD"].amount == pytest.approx(100.0)

    def test_cash_total_keyword_args(self) -> None:
        """Regression test: cash_total accepts keyword arguments."""
        from finstack_quant.cashflows.aggregation import cash_total

        flows = [(dt.date(2025, 1, 15), Money(50_000.0, "USD"))]
        total = cash_total(flows=flows, currency="USD")
        assert total.amount == pytest.approx(50_000.0)


class TestTypedJsonEquivalence:
    def test_typed_accrual_survives_schedule_json_roundtrip(self) -> None:
        from finstack_quant.cashflows.accrual import accrued_interest
        from finstack_quant.cashflows.builder import CashFlowSchedule

        schedule = TestAccrual._semiannual_bond()
        typed = accrued_interest(schedule, dt.date(2025, 4, 15), "USD", [])
        roundtrip = accrued_interest(CashFlowSchedule.from_json(schedule.to_json()), "2025-04-15", "USD", [])
        assert typed.amount == pytest.approx(roundtrip.amount, abs=1e-9)
        assert str(typed.currency) == "USD"
        assert typed.amount == pytest.approx(12_500.0, abs=1e-6)

    def test_dated_flows_are_the_cash_settlement_rows(self) -> None:
        schedule = TestCashFlowBuilder._quarterly_bond()
        typed_cash = [f for f in schedule.get_flows() if f.kind.is_cash_settlement()]
        assert len(schedule.get_settlements(dt.date(2025, 1, 1), True)) == len(typed_cash)


class TestTypedTwinsAndWire:
    """Typed twins, spec wire round-trips, presets and DataFrame exits added by the parity remediation."""

    def _schedule(self) -> object:
        from decimal import Decimal

        from finstack_quant.cashflows.builder import CashFlowSchedule, FixedCouponSpec

        return (
            CashFlowSchedule
            .builder()
            .principal(Money(1_000_000.0, "USD"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .fixed_cf(
                FixedCouponSpec(rate=Decimal("0.05"), schedule=_semiannual_30360(), coupon_type=cfb.CouponType.CASH)
            )
            .build(None)
        )

    def test_build_cashflow_schedule_from_a_dict_spec(self) -> None:
        import json

        from finstack_quant.cashflows import build_cashflow_schedule
        from finstack_quant.cashflows.builder import CashFlowSchedule

        spec = {
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "coupon_program": [
                {
                    "kind": "fixed",
                    "spec": {
                        "rate": "0.05",
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 6, "unit": "months"},
                            "day_count": "30_360",
                            "calendar_id": "weekends_only",
                            "business_day_convention": "modified_following",
                            "stub": "short_front",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        }
        typed = build_cashflow_schedule(spec)
        assert len(typed.get_flows()) == len(json.loads(typed.to_json())["flows"])
        flows = typed.get_settlements(dt.date(2025, 1, 1), True)
        assert flows
        assert isinstance(flows[0][1], Money)
        assert CashFlowSchedule.from_json(typed.to_json()).get_settlements(dt.date(2025, 1, 1), True) == flows

    def test_schedule_from_flows_and_meta(self) -> None:
        import pickle

        from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
        from finstack_quant.core.cashflow import CashFlow, CFKind

        # A PIK row is a noncash balance event: zero cash, explicit capitalization.
        flow = CashFlow(
            dt.date(2025, 6, 15),
            Money(0.0, "USD"),
            CFKind.PIK,
            0.0,
            principal=(Money(100.0, "USD"), dt.date(2025, 6, 15)),
        )
        opening = {"opening_date": "2025-01-01", "balance": Money(500, "USD"), "through_date": "2025-06-15"}
        tracked = CashFlowSchedule.from_flows([flow], opening, CashFlowMeta(representation="projected"))
        assert tracked.get_opening()["balance"] == {"amount": "500", "currency": "USD"}
        assert tracked.get_meta().representation == "projected"
        assert tracked.outstanding_by_date()[-1] == (dt.date(2025, 6, 15), Money(600, "USD"))
        native = CashFlowSchedule.from_flows([flow], None, CashFlowMeta(representation="contractual"))
        assert pickle.loads(pickle.dumps(native.get_meta())).representation == "contractual"  # noqa: S301
        assert native.get_flows()[0].amount.amount == 0.0
        assert native.get_flows()[0].principal_delta.amount == 100.0

    def test_from_flows_requires_classified_rows(self) -> None:
        from finstack_quant.cashflows.builder import CashFlowSchedule

        original = self._schedule()
        for table in (original.to_pandas(), original.to_polars(), original.to_arrow()):
            with pytest.raises(TypeError):
                CashFlowSchedule.from_flows(table, original.get_opening(), original.get_meta())
        rebuilt = CashFlowSchedule.from_flows(original.get_flows(), original.get_opening(), original.get_meta())
        assert rebuilt.to_json() == original.to_json()

    @pytest.mark.parametrize(
        ("accrual_factor", "reset_date", "message"),
        [
            (-1.0, None, "accrual_factor must be non-negative"),
            (0.25, dt.date(2025, 6, 16), "reset_date must not be after payment date"),
        ],
    )
    def test_typed_rows_reject_invalid_accrual_inputs(
        self, accrual_factor: float, reset_date: dt.date | None, message: str
    ) -> None:
        from finstack_quant.core.cashflow import CashFlow, CFKind

        with pytest.raises(ValueError, match=message):
            CashFlow(dt.date(2025, 6, 15), Money(10.0, "USD"), CFKind.FIXED, accrual_factor, reset_date=reset_date)

    def test_from_flows_requires_accrual_factor(self) -> None:
        from finstack_quant.core.cashflow import CashFlow, CFKind

        with pytest.raises(TypeError):
            CashFlow(dt.date(2025, 6, 15), Money(10.0, "USD"), CFKind.FIXED)  # type: ignore[call-arg]

    def test_calendar_year_ladder_dataframe(self) -> None:
        pytest.importorskip("pandas")
        schedule = self._schedule()
        ladder_tbl = schedule.calendar_year_ladder()
        ladder = ladder_tbl.to_pandas()
        columns = ["year", "currency", "principal_cash", "other_cash"]
        assert ladder_tbl.column_names() == columns
        assert list(ladder.columns) == columns
        assert ladder["year"].tolist() == [2025, 2026]
        assert ladder["principal_cash"].tolist() == ["-1000000", "1000000"]
        assert ladder_tbl.to_polars()["principal_cash"].to_list() == ["-1000000", "1000000"]

    def test_spec_wire_round_trips_and_pickle(self) -> None:
        from decimal import Decimal
        import pickle

        from finstack_quant.cashflows.builder import (
            AmortizationSpec,
            FeeBase,
            FeeSpec,
            FixedCouponSpec,
            FloatingCouponSpec,
            Notional,
            PrepaymentModelSpec,
            RecoveryModelSpec,
            ScheduleParams,
            StepUpCouponSpec,
        )
        from finstack_quant.core.dates import DayCount

        params = ScheduleParams(
            stub="short_front",
            grid="natural",
            adjust_accrual_dates=False,
            frequency=Tenor.parse("3M"),
            day_count=DayCount.ACT_360,
            calendar_id="weekends_only",
            business_day_convention="modified_following",
        )
        assert params.business_day_convention is not None
        assert params.stub is not None
        assert str(params.grid) == "natural"
        specs = [
            params,
            FixedCouponSpec(Decimal("0.05"), params, coupon_type=cfb.CouponType.CASH),
            _sofr_rate(50),
            FloatingCouponSpec(_sofr_rate("100"), params, coupon_type=cfb.CouponType.CASH),
            StepUpCouponSpec(0.05, [(dt.date(2026, 1, 15), 0.06)], params, coupon_type=cfb.CouponType.CASH),
            AmortizationSpec.linear_to(Money(0.0, "USD")),
            Notional(Money(1.0, "USD"), "2025-01-15", AmortizationSpec.NONE),
            FeeBase.undrawn(Money(10.0, "USD")),
            FeeSpec.periodic_bp(
                base=FeeBase.DRAWN,
                bp="25",
                frequency=Tenor.parse("3M"),
                day_count=DayCount.ACT_360,
                calendar_id="weekends_only",
                business_day_convention="modified_following",
                stub="short_front",
                accrual_basis="opening",
            ),
            PrepaymentModelSpec.psa(1.0),
            RecoveryModelSpec.constant(0.4, 12),
        ]
        for spec in specs:
            restored = type(spec).from_json(spec.to_json())
            assert restored.to_json() == spec.to_json()
            assert pickle.loads(pickle.dumps(spec)).to_json() == spec.to_json()  # noqa: S301 - trusted in-process round trip
            assert "Debug" not in repr(spec)

    def test_getters(self) -> None:
        from finstack_quant.cashflows.builder import (
            AmortizationSpec,
            FeeBase,
            FeeSpec,
            FloatingLegCompounding,
            FloatingRateSpec,
            Notional,
        )
        from finstack_quant.core.dates import DayCount

        sofr = FloatingRateSpec(
            index_id="USD-SOFR",
            forward_curve_id="USD-SOFR",
            spread_bp=50,
            gearing="1",
            gearing_includes_spread=True,
            overnight_index_constraints="daily",
            reset_lag_days=0,
            fixing_calendar_id="sofr",
            compounding=FloatingLegCompounding.compounded_in_arrears(0),
            overnight_basis=DayCount.ACT_360,
        )
        assert sofr.forward_curve_id == "USD-SOFR"
        assert sofr.compounding == FloatingLegCompounding.compounded_in_arrears(0)
        assert sofr.overnight_basis == DayCount.ACT_360
        assert sofr.reset_lag_days == 0
        assert sofr.index_day_count is None
        assert sofr.gearing_includes_spread is True
        assert Notional(Money(5.0, "USD"), "2025-01-15", AmortizationSpec.NONE).amort.kind == "none"
        fee = FeeSpec.periodic_bp(
            base=FeeBase.DRAWN,
            bp="25",
            frequency=Tenor.parse("3M"),
            day_count=DayCount.ACT_360,
            calendar_id="weekends_only",
            business_day_convention="modified_following",
            stub="short_front",
            accrual_basis="opening",
        )
        assert fee.kind == "periodic_bp"
        assert fee.business_day_convention is not None
        assert fee.stub is not None
        assert fee.date is None
        assert FeeBase.DRAWN.kind == "drawn"

    def test_schedule_params_validation_and_str_decimals(self) -> None:
        from finstack_quant.cashflows.builder import FixedCouponSpec, ScheduleParams
        from finstack_quant.core.dates import DayCount

        with pytest.raises(ValueError, match="unknown calendar_id"):
            ScheduleParams(
                stub="short_front",
                grid="natural",
                adjust_accrual_dates=False,
                frequency=Tenor.parse("3M"),
                day_count=DayCount.ACT_360,
                calendar_id="not-a-calendar",
                business_day_convention="modified_following",
            )
        with pytest.raises(ValueError, match="payment_lag_days"):
            ScheduleParams(
                stub="short_front",
                grid="natural",
                adjust_accrual_dates=False,
                frequency=Tenor.parse("3M"),
                day_count=DayCount.ACT_360,
                calendar_id="weekends_only",
                payment_lag_days=-1,
                business_day_convention="modified_following",
            )
        params = ScheduleParams(
            stub="short_front",
            grid="natural",
            adjust_accrual_dates=False,
            frequency=Tenor.parse("3M"),
            day_count=DayCount.ACT_360,
            calendar_id="weekends_only",
            business_day_convention="modified_following",
        )
        assert str(FixedCouponSpec("0.05", params, coupon_type=cfb.CouponType.CASH).rate) == "0.05"

    def test_credit_rate_error_text(self) -> None:
        from finstack_quant.cashflows.builder import annual_to_monthly

        with pytest.raises(ValueError, match=r"must be a decimal in \[0,1\]"):
            annual_to_monthly(-0.05)

    def test_period_aggregation_wire(self) -> None:
        import pickle

        from finstack_quant.cashflows.aggregation import PeriodAggregation, aggregate_by_period
        from finstack_quant.core.dates import build_periods

        agg = aggregate_by_period([(dt.date(2025, 3, 15), Money(100.0, "USD"))], build_periods("2025Q1..Q4"))
        assert isinstance(agg, PeriodAggregation)
        assert agg.get_amount("2025Q1", "USD").amount == pytest.approx(100.0)
        assert agg.get_amount("2025Q1", "EUR") is None
        assert len(agg) == 1
        restored = pickle.loads(pickle.dumps(agg))  # noqa: S301 - trusted in-process round trip
        assert restored.to_json() == agg.to_json()
        assert agg["2025Q1"]["USD"].amount == pytest.approx(100.0)


def test_cashflow_metadata_typed_roundtrip() -> None:
    import json

    from finstack_quant.cashflows import build_cashflow_schedule
    from finstack_quant.cashflows.builder import CashFlowSchedule
    from finstack_quant.core.cashflow import CashFlow, CashFlowAccrual, CFKind
    from finstack_quant.core.dates import DayCount

    spec = {
        "notional": {
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none",
            "opening_date": "2025-01-01",
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-01",
        "maturity": "2025-07-01",
        "coupon_program": [
            {
                "kind": "fixed",
                "spec": {
                    "rate": "0.1",
                    "coupon_type": "cash",
                    "schedule": {
                        "frequency": {"count": 3, "unit": "months"},
                        "day_count": "act_360",
                        "business_day_convention": "unadjusted",
                        "calendar_id": "weekends_only",
                        "stub": "short_back",
                        "payment_lag_days": 2,
                        "grid": "natural",
                        "adjust_accrual_dates": False,
                    },
                },
            }
        ],
        "principal_events": [
            {
                "date": "2025-02-01",
                "payment_date": "2025-02-03",
                "kind": "notional",
                "delta": {"amount": "100", "currency": "USD"},
                "cash": {"amount": "-98", "currency": "USD"},
            }
        ],
    }
    original = build_cashflow_schedule(spec)
    original_doc = json.loads(original.to_json())
    rebuilt = CashFlowSchedule.from_flows(original.get_flows(), original.get_opening(), original.get_meta())
    assert json.loads(rebuilt.to_json()) == original_doc
    # The February draw creates two balance contributions to one payment.
    # Only the complete parent can describe that composite accrual.
    composite, single = rebuilt.coupons()
    assert composite.accrual is None
    parent = rebuilt.get_meta().coupon_calculations[0]
    assert parent["accrual"]["start"] == "2025-01-01"
    assert parent["accrual"]["context"]["calendar_id"] == "weekends_only"
    assert [part["end"] for part in parent["contributions"]] == ["2025-02-01", "2025-04-01"]
    assert single.accrual.start == dt.date(2025, 4, 1)
    assert single.accrual.context.calendar_id == "weekends_only"
    metadata = CashFlowAccrual(
        "2025-01-01",
        "2025-04-01",
        DayCount.ACT_360,
        DayCountContext("weekends_only", end_is_termination_date=False),
        projected_index_rate=0.03,
    )
    row = CashFlow("2025-04-03", Money(25, "USD"), CFKind.FIXED, 0.0).with_accrual(metadata)
    assert row.accrual.projected_index_rate == 0.03
    # A principal row states its delta and balance date (record CORE-CONVENTIONS-015 #4).
    draw = CashFlow("2025-02-01", Money(-98, "USD"), CFKind.NOTIONAL, 0.0, principal=(Money(100, "USD"), "2025-02-01"))
    draw.validate()
    assert CashFlow.from_json(draw.to_json()).principal_delta.amount == 100
    delayed = draw.with_principal(Money(100, "USD"), "2025-01-31")
    assert draw.balance_date == dt.date(2025, 2, 1)
    # Record CORE-CONVENTIONS-015 #10: an invalid row or update never exists.
    with pytest.raises(ValueError, match="requires an explicit principal_delta"):
        CashFlow("2025-02-01", Money(-98, "USD"), CFKind.NOTIONAL, 0.0)
    with pytest.raises(ValueError, match="principal"):
        row.with_principal(Money(1, "USD"), "2025-04-03")
    with pytest.raises(ValueError, match=r"(?i)currency"):
        draw.with_principal(Money(1, "EUR"), "2025-02-01")
    assert delayed.date == dt.date(2025, 2, 1)
    assert delayed.balance_date == dt.date(2025, 1, 31)
    assert json.loads(delayed.to_json())["principal_date"] == "2025-01-31"
    assert CashFlow.from_json(delayed.to_json()).balance_date == dt.date(2025, 1, 31)


def test_build_uses_fixings_after_curve_anchor() -> None:
    from decimal import Decimal

    from finstack_quant.cashflows.builder import CashFlowSchedule, FloatingCouponSpec, FloatingRateSpec
    from finstack_quant.core.cashflow import CFKind
    from finstack_quant.core.market_data import ForwardCurve, MarketContext, ScalarTimeSeries

    market = MarketContext().insert(ForwardCurve.flat("USD-SOFR-3M", dt.date(2025, 1, 1), 0.04, "act_360"))
    spec = FloatingCouponSpec(
        rate_spec=FloatingRateSpec(
            index_id="USD-SOFR-3M",
            forward_curve_id="USD-SOFR-3M",
            spread_bp=Decimal("0"),
            gearing="1",
            gearing_includes_spread=True,
            reset_lag_days=2,
            compounding="simple",
        ),
        schedule=_quarterly_act360(),
        coupon_type=cfb.CouponType.CASH,
    )

    def builder() -> CashFlowBuilder:
        return (
            CashFlowSchedule
            .builder()
            .principal(
                Money(1_000_000.0, "USD"),
                dt.date(2025, 1, 15),
                dt.date(2025, 1, 15),
                dt.date(2026, 1, 15),
            )
            .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
            .amortization(cfb.AmortizationSpec.NONE)
            .floating_cf(spec)
        )

    with pytest.raises((KeyError, ValueError), match=r"fixing|FIXING"):
        builder().build(market, dt.date(2025, 2, 1))
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", [(dt.date(2025, 1, 13), 0.06)], "step", "error"))
    release = dt.date(2025, 1, 13)
    projected = builder().build(market, release)
    published = builder().build(market.with_published_fixings(release, ["USD-SOFR-3M"]), release)
    assert next(flow.rate for flow in projected.get_flows() if flow.kind == CFKind.FLOATING) != pytest.approx(0.06)
    assert next(flow.rate for flow in published.get_flows() if flow.kind == CFKind.FLOATING) == pytest.approx(0.06)
    schedule = builder().build(market, dt.date(2025, 2, 1))
    coupon = next(flow for flow in schedule.get_flows() if flow.kind == CFKind.FLOATING)
    assert coupon.rate == pytest.approx(0.06, abs=1e-12)
    assert coupon.amount.amount == pytest.approx(15_000.0, abs=1e-8)


# 65-digit Decimal survival roots, compared in original decimal-rate units.
@pytest.mark.parametrize(
    ("rate", "monthly"),
    [(0.0, 0.0), (0.02, 0.0016821425527395345), (0.06, 0.005143012831822946), (0.5, 0.05612568731830651), (1.0, 1.0)],
)
def test_credit_rate_conversions(rate: float, monthly: float) -> None:
    from finstack_quant.cashflows.builder import annual_to_monthly, monthly_to_annual

    assert annual_to_monthly(annual=rate) == pytest.approx(monthly, abs=1e-15)
    assert monthly_to_annual(monthly=monthly) == pytest.approx(rate, abs=1e-14)


def test_credit_rate_conversion_boundaries_and_errors() -> None:
    import math

    from finstack_quant.cashflows.builder import annual_to_monthly, monthly_to_annual

    for annual, monthly in [
        (5e-11, 4.166666666762153e-12),
        (1e-15, 8.333333333333338e-17),
        (1e-20, 8.333333333333333e-22),
    ]:
        assert annual_to_monthly(annual) == pytest.approx(monthly, rel=1e-15, abs=0.0)
        assert monthly_to_annual(monthly) == pytest.approx(annual, rel=1e-15, abs=0.0)
    with pytest.raises(RuntimeError):
        annual_to_monthly(math.ulp(0.0))
    for convert, name in [(annual_to_monthly, "annual"), (monthly_to_annual, "monthly")]:
        assert math.copysign(1.0, convert(-0.0)) == 1.0
        for invalid in [-0.01, 1.01, float("nan"), float("inf"), -float("inf")]:
            with pytest.raises(ValueError, match=rf"{name} must be a decimal in \[0,1\]"):
                convert(invalid)


@pytest.mark.parametrize(
    ("fields", "message"),
    [
        ({"reset_lag_days": -1}, "reset_lag_days"),
        ({"index_floor_bp": "100", "index_cap_bp": "50"}, "index_floor_bp"),
        ({"all_in_floor_bp": "100", "all_in_cap_bp": "50"}, "all_in_floor_bp"),
    ],
)
def test_floating_rate_constructor_and_json_reject_invalid_fields(fields: dict[str, int | str], message: str) -> None:
    import json

    from finstack_quant.cashflows.builder import FloatingRateSpec

    params = {
        "index_id": "USD-SOFR-3M",
        "forward_curve_id": "USD-SOFR-3M",
        "spread_bp": "0",
        "gearing": "1",
        "gearing_includes_spread": True,
        "reset_lag_days": 2,
        "compounding": "simple",
    }
    with pytest.raises(ValueError, match=message):
        FloatingRateSpec(**{**params, **fields})
    payload = json.loads(FloatingRateSpec(**params).to_json())
    payload.update(fields)
    with pytest.raises(ValueError, match=message):
        FloatingRateSpec.from_json(json.dumps(payload))


def test_floating_rate_valid_equal_bounds_preserve_json_and_pickle() -> None:
    import pickle

    from finstack_quant.cashflows.builder import FloatingRateSpec

    spec = FloatingRateSpec(
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="0",
        gearing="1",
        gearing_includes_spread=True,
        compounding="simple",
        reset_lag_days=0,
        index_floor_bp="50",
        index_cap_bp="50",
        all_in_floor_bp="75",
        all_in_cap_bp="75",
    )
    spec.validate()
    assert FloatingRateSpec.from_json(spec.to_json()).to_json() == spec.to_json()
    restored = pickle.loads(pickle.dumps(spec))  # noqa: S301 - locally serialized test fixture
    assert restored.to_json() == spec.to_json()


class TestValidationAndLabels:
    def test_spec_constructors_reject_invalid_inputs(self) -> None:
        from finstack_quant.cashflows.builder import AmortizationSpec, Notional, RecoveryModelSpec

        # Construction validates the same way unpickling does, so an invalid
        # spec never reaches a pickle round trip.
        with pytest.raises(ValueError, match="rate"):
            RecoveryModelSpec.constant(1.5, 0)
        with pytest.raises(ValueError, match="notional"):
            Notional(Money(-1.0, "USD"), "2025-01-15", AmortizationSpec.NONE)


def test_accrual_config_defaults_and_index_currency() -> None:
    from decimal import Decimal

    from finstack_quant.cashflows.accrual import AccrualIndex, accrued_interest
    from finstack_quant.cashflows.builder import (
        CashFlowSchedule,
        CouponType,
        FixedCouponSpec,
    )
    from finstack_quant.core.money import Money

    pik_schedule = (
        CashFlowSchedule
        .builder()
        .principal(Money(1_000_000.0, "EUR"), dt.date(2025, 1, 15), dt.date(2025, 1, 15), dt.date(2026, 1, 15))
        .principal_exchange(cfb.PrincipalExchange.INITIAL_AND_FINAL)
        .amortization(cfb.AmortizationSpec.NONE)
        .fixed_cf(
            FixedCouponSpec(
                rate=Decimal("0.05"),
                coupon_type=CouponType.PIK,
                schedule=_semiannual_30360(),
            )
        )
        .build(None)
    )
    default_index = AccrualIndex.build(pik_schedule, "EUR", [])
    assert default_index.get_currency() == "EUR"
    assert default_index.get_accrued("2025-04-15") == Money(0.0, "EUR")
    assert accrued_interest(pik_schedule, "2025-04-15", "EUR", []) == Money(0.0, "EUR")


def test_from_flows_preserves_exact_decimal() -> None:
    from decimal import Decimal

    from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
    from finstack_quant.core.cashflow import CashFlow

    exact = Decimal("10000000000000000.01")
    row = CashFlow("2025-07-15", Money.from_decimal(exact, "USD"), "fixed", 0.5)
    schedule = CashFlowSchedule.from_flows([row], None, CashFlowMeta(representation="contractual"))
    rebuilt = CashFlowSchedule.from_json(schedule.to_json())
    assert rebuilt.get_flows()[0].amount.amount_decimal == exact


def test_from_flows_keeps_the_settlement_source() -> None:
    from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule
    from finstack_quant.core.cashflow import CashFlow

    source = {
        "id": "VAR-SPX",
        "authority": {"source": "CBOE", "version": "v1", "basis": "raw"},
        "cutoff": "2025-07-14",
    }
    settlement = CashFlow.from_json(
        json.dumps({
            "date": "2025-07-15",
            "reset_date": None,
            "amount": {"amount": "12345.67", "currency": "USD"},
            "kind": "derivative_settlement",
            "accrual_factor": 0.0,
            "rate": None,
            "settlement_source": source,
        })
    )
    original = CashFlowSchedule.from_flows([settlement], None, CashFlowMeta(representation="contractual"))
    rebuilt = CashFlowSchedule.from_json(original.to_json())
    assert rebuilt.get_flows()[0].settlement_source == source


def test_dict_requests_refuse_bps() -> None:
    """A bare number in a dict cannot say whether its field takes a decimal or basis points."""
    from finstack_quant.cashflows import build_cashflow_schedule
    from finstack_quant.core.types import Bps

    def request(rate: object) -> dict[str, object]:
        return {
            "notional": {
                "initial": {"amount": "1000000", "currency": "USD"},
                "amort": "none",
                "opening_date": "2025-01-15",
            },
            "principal_exchange": "initial_and_final",
            "issue_date": "2025-01-15",
            "maturity": "2026-01-15",
            "coupon_program": [
                {
                    "kind": "fixed",
                    "spec": {
                        "rate": rate,
                        "coupon_type": "cash",
                        "schedule": {
                            "frequency": {"count": 12, "unit": "months"},
                            "day_count": "30_360",
                            "business_day_convention": "unadjusted",
                            "calendar_id": "weekends_only",
                            "stub": "none",
                            "grid": "natural",
                            "adjust_accrual_dates": False,
                        },
                    },
                }
            ],
        }

    with pytest.raises(TypeError, match="Bps is ambiguous"):
        build_cashflow_schedule(request(Bps(600)))  # type: ignore[arg-type]
    (coupon,) = build_cashflow_schedule(request("0.06")).coupons()  # type: ignore[arg-type]
    assert coupon.amount.amount == pytest.approx(60_000.0, abs=1e-9)


def test_numeric_arguments_refuse_money_and_booleans() -> None:
    from finstack_quant.cashflows import builder as b
    from finstack_quant.cashflows.fixings import ProjectedFixing

    five = Money(5, "USD")
    for build in (
        lambda: b.PrepaymentModelSpec.constant_cpr(True),
        lambda: b.PrepaymentModelSpec.constant_cpr(five),
        lambda: b.PrepaymentModelSpec.vector([0.1, five]),
        lambda: b.DefaultModelSpec.constant_cdr(True),
        lambda: b.DefaultModelSpec.constant_cdr(five),
        lambda: b.RecoveryModelSpec.constant(five, 6),
        lambda: b.RecoveryModelSpec.constant(0.4, True),
        lambda: b.AmortizationSpec.weighted_schedule([1.0, five]),
        lambda: b.AmortizationSpec.level_payment(amortization_periods=True),
        lambda: b.FloatingLegCompounding.compounded_in_arrears(True),
        lambda: b.FloatingLegCompounding.compounded_with_observation_shift(True),
        lambda: b.FloatingLegCompounding.rate_cutoff(True),
        lambda: ProjectedFixing("USD-SOFR", "2025-03-04", five, "2025-01-02", "USD-OIS"),
    ):
        with pytest.raises(TypeError):
            build()


def test_recovery_rate_rejects_zero_seasoning() -> None:
    from finstack_quant.cashflows.builder import RecoveryModelSpec

    with pytest.raises(ValueError, match="month"):
        RecoveryModelSpec.constant(0.4, 6).get_rate(0)


def test_serde_backed_cashflow_values_round_trip() -> None:
    from finstack_quant.cashflows.builder import (
        CashFlowMeta,
        CouponType,
        FloatingLegCompounding,
    )
    from finstack_quant.cashflows.fixings import ProjectedFixing

    fixing = ProjectedFixing("USD-SOFR", "2025-03-04", 0.0325, "2025-01-02", "USD-OIS")
    meta = CashFlowMeta(representation="projected", projected_fixings=[fixing])
    values = (
        fixing,
        ProjectedFixing("USD-SOFR", "2025-03-04", -0.001, "2025-01-02", "USD-OIS"),
        meta,
        CashFlowMeta(representation="contractual"),
        CouponType.split("0.1234567890123456789"),
        FloatingLegCompounding.compounded_with_observation_shift(2),
    )
    for value in values:
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(restored) is type(value)
        assert restored.to_json() == value.to_json()
    restored_meta = CashFlowMeta.from_json(meta.to_json())
    assert restored_meta.projected_fixings[0].value == pytest.approx(0.0325)


def test_nonfinite_projected_fixing_cannot_be_saved_as_absent() -> None:
    from finstack_quant.cashflows.fixings import ProjectedFixing

    for value in [float("nan"), float("inf"), float("-inf")]:
        with pytest.raises(ValueError, match="must be finite"):
            ProjectedFixing("USD-SOFR", "2025-03-04", value, "2025-01-02", "USD-OIS")
    with pytest.raises(ValueError, match="unknown field"):
        ProjectedFixing.from_json('{"index_id":"X","date":"2025-03-04","unknown":true}')
    with pytest.raises(ValueError, match="null"):
        ProjectedFixing.from_json(
            '{"index_id":"X","date":"2025-03-04","value":null,"as_of":"2025-01-02","source":"OIS"}'
        )


def test_overnight_fixings_match_wasm() -> None:
    from finstack_quant.cashflows.builder import FloatingRateSpec
    from finstack_quant.core.market_data import MarketContext, ScalarTimeSeries

    days = [(6, 0.039), (7, 0.0405), (8, 0.042), (9, 0.0435), (10, 0.045)]
    market = MarketContext()
    market.insert_series(
        ScalarTimeSeries("FIXING:USD-SOFR", [(dt.date(2025, 1, day), rate) for day, rate in days], "step", "error")
    )
    spec = _sofr_rate("0")
    table = spec.overnight_fixings("2025-01-06", "2025-01-13", market, "2025-01-14").to_pandas()
    assert table["weight_days"].tolist() == [1, 1, 1, 1, 3]
    assert table["published"].all()
    assert table["raw_rate"].tolist() == [0.039, 0.0405, 0.042, 0.0435, 0.045]
    # Offline 40-digit Decimal replay.
    assert table["raw_growth"].iloc[-1] == pytest.approx(0.0008335839765070544, abs=1e-15)
    assert table["accrued_return"].iloc[-1] == pytest.approx(0.0008335839765070544, abs=1e-15)
    term = FloatingRateSpec(
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="0",
        gearing="1",
        gearing_includes_spread=True,
        reset_lag_days=2,
        compounding="simple",
    )
    with pytest.raises(ValueError, match="overnight compounding"):
        term.overnight_fixings("2025-01-06", "2025-01-13", market, "2025-01-14")
