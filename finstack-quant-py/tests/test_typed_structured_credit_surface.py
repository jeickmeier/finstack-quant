"""Typed-only structured-credit surface.

Builders, collateral rows, deal terms, projections and analytics without any
JSON hand-editing.

The CLO regression pin is rebuilt from typed calls alone and must reproduce
both the canonical wire form and the recorded NPV.
"""

from __future__ import annotations

import datetime
import json
import math
from pathlib import Path
import pickle

import pytest

from finstack_quant.calibration import calibrate
from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, Tenor
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.math import Compounding
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AssetPool,
    CallAssumption,
    CoverageRules,
    EquityMetrics,
    HedgeSwap,
    InterestRateSwap,
    PoolAsset,
    StandardDealParams,
    StructuredCredit,
    Tranche,
    TrancheCashflows,
    TrancheStructure,
    Waterfall,
    price_instrument,
    tranche_metrics,
    validate_instrument_json,
)

USD = Currency("USD")
CLOSE = datetime.date(2024, 1, 1)
MATURITY = datetime.date(2032, 1, 1)
PIN = (
    Path(__file__).resolve().parents[2]
    / "finstack-quant"
    / "valuations"
    / "tests"
    / "data"
    / "pins"
    / "structured_credit"
    / "clo_mezzanine_base_case.json"
)


INSTRUMENTS = Path(__file__).resolve().parents[2] / "finstack-quant" / "valuations" / "tests" / "instruments"
CLO_PATH_PINS = json.loads((INSTRUMENTS.parent / "fixtures/random_path_pins.json").read_text())["clo_per_name"]


def usd(amount: float) -> Money:
    return Money(amount, USD)


def _retired_senior_clo() -> StructuredCredit:
    """The example CLO cut to three years, with a 5% senior note that retires early."""
    envelope = json.loads((INSTRUMENTS / "json_examples" / "structured_credit.json").read_text())
    spec = envelope["instrument"]["spec"]
    example = spec["tranches"]["tranches"][0]

    def tranche(
        id_: str, seniority: str, attach: float, detach: float, amount: int, rate: str, priority: int
    ) -> dict[str, object]:
        balance = {"amount": str(amount), "currency": "USD"}
        return {
            **example,
            "id": id_,
            "seniority": seniority,
            "attach_pct": attach,
            "detach_pct": detach,
            "original_balance": balance,
            "current_balance": balance,
            "payment_priority": priority,
            "coupon": {"fixed": {"rate": rate}},
        }

    spec["maturity"] = "2027-01-01"
    spec["prepayment_spec"] = {"curve": "constant", "cpr": 0.03}
    spec["default_spec"] = {"curve": "constant", "cdr": 0.06}
    spec["recovery_spec"] = {"curve": "constant", "rate": 0.5, "lag_months": 0}
    spec["tranches"]["tranches"] = [
        tranche("SENIOR", "senior", 95, 100, 5_000_000, "0.05", 1),
        tranche("MEZZ", "mezzanine", 15, 95, 80_000_000, "0.08", 2),
        {
            **tranche("EQUITY", "equity", 0, 15, 15_000_000, "0", 3),
            "oc_trigger": {
                "trigger_level": 0.95,
                "cure_level": None,
                "breach_date": None,
                "consequence": "trap_excess_spread",
            },
        },
    ]
    spec["coverage_triggers"] = [
        {"id": "OC_SENIOR", "kind": "oc", "tranche_id": "SENIOR", "trigger_level": 1.1},
        {"id": "IC_SENIOR", "kind": "ic", "tranche_id": "SENIOR", "trigger_level": 1.05},
        {"id": "OC_MEZZ", "kind": "oc", "tranche_id": "MEZZ", "trigger_level": 1.01},
    ]
    return StructuredCredit.from_json(validate_instrument_json(json.dumps(envelope)))


def _tranche(id_: str, attach: float, detach: float, seniority: str, balance: float, coupon: str) -> Tranche:
    return (
        Tranche
        .builder()
        .id(id_)
        .attach_pct(attach)
        .detach_pct(detach)
        .seniority(seniority)
        .balance(usd(balance))
        .coupon({"fixed": {"rate": coupon}})
        .maturity(MATURITY)
        .build()
    )


def _loans() -> list[PoolAsset]:
    return [PoolAsset.fixed_rate_bond(f"L{i}", usd(10_000_000.0), 0.08, MATURITY, DayCount.ACT_360) for i in range(10)]


def _market() -> MarketContext:
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", CLOSE, 0.04, "act_365f"))


def _clo() -> StructuredCredit:
    """A 60/30/10 CLO with an OC test, standard coverage rules and a 2028 call."""
    pool = AssetPool("P", "clo", USD).with_assets(_loans())
    tranches = TrancheStructure([
        _tranche("A", 40.0, 100.0, "senior", 60_000_000.0, "0.05"),
        _tranche("B", 10.0, 40.0, "mezzanine", 30_000_000.0, "0.07"),
        _tranche("E", 0.0, 10.0, "equity", 10_000_000.0, "0"),
    ])
    return (
        StructuredCredit
        .builder()
        .id("CLO-TYPED")
        .deal_type("clo")
        .pool(pool)
        .tranches(tranches)
        .closing_date(CLOSE)
        .first_payment_date(datetime.date(2024, 4, 1))
        .maturity(MATURITY)
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .loss_recognition("at_default")
        .loss_allocation("par_preserving")
        .prepayment_spec(PrepaymentModelSpec.constant_cpr(0.10))
        .default_spec(DefaultModelSpec.constant_cdr(0.02))
        .recovery_spec(RecoveryModelSpec.constant(0.4, 12))
        .coverage_triggers([{"id": "OC_A", "tranche_id": "A", "kind": "oc", "trigger_level": 1.2}])
        .coverage_rules(CoverageRules.clo_standard())
        .call_assumption(CallAssumption(datetime.date(2028, 1, 1), 100.0))
        .cleanup_call_decimal(0.1)
        .liquidation_price_pct(99.0)
        .loss_allocation("par_preserving")
        .principal_covers_senior_interest(True)
        .attributes({"meta": {"desk": "abs"}})
        .build()
    )


def _with_clo_stochastic(deal: StructuredCredit) -> StructuredCredit:
    credit_model = {
        **deal.credit_model,
        "stochastic_prepay_spec": {
            "model": "factor_correlated",
            "base_spec": {"curve": "constant", "cpr": 0.2},
            "log_loading": 0.0375,
        },
        "stochastic_default_spec": {
            "model": "copula",
            "copula_spec": {"type": "gaussian"},
            "base_cdr": 0.02,
            "correlation": 0.2,
        },
        "factor_mean_reversion": 0.0,
    }
    return (
        deal
        .to_builder()
        .instrument_pricing_overrides({"model_config": {"structured_credit_pool_granularity": "per_name"}})
        .credit_model(credit_model)
        .stochastic_seed(16461712379803975443)
        .build()
    )


def test_pool_assets_and_hedge_swaps_take_rows_not_a_json_array_string() -> None:
    loans = _loans()
    rows_text = json.dumps([json.loads(loan.to_json()) for loan in loans])
    pool = AssetPool("P", "clo", USD).with_assets(json.loads(rows_text))
    assert [json.loads(asset.to_json()) for asset in pool.assets] == [json.loads(loan.to_json()) for loan in loans]
    with pytest.raises(ValueError, match="assets: expected a sequence of PoolAsset objects or dicts, got str"):
        AssetPool("P", "clo", USD).with_assets(rows_text)

    hedge = HedgeSwap(InterestRateSwap.example(), notional={"tranche_par": "A"})
    deal = (
        StructuredCredit
        .builder()
        .id("CLO-HEDGED")
        .deal_type("clo")
        .pool(pool)
        .tranches(TrancheStructure([_tranche("A", 0.0, 100.0, "senior", 100_000_000.0, "0.05")]))
        .closing_date(CLOSE)
        .first_payment_date(datetime.date(2024, 4, 1))
        .maturity(MATURITY)
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .discount_curve_id("USD-OIS")
        .credit_model(StructuredCredit.example().credit_model)
        .hedge_swaps([json.loads(hedge.to_json())])
        .build()
    )
    assert [json.loads(h.to_json()) for h in deal.hedge_swaps] == [json.loads(hedge.to_json())]
    with pytest.raises(ValueError, match="hedge_swaps: expected a sequence of HedgeSwap objects or dicts, got str"):
        StructuredCredit.builder().hedge_swaps(json.dumps([json.loads(hedge.to_json())]))

    with pytest.raises(ValueError, match="assets"):
        AssetPool("P", "clo", USD).with_assets("[{")
    with pytest.raises(ValueError, match="hedge_swaps"):
        StructuredCredit.builder().hedge_swaps("[{")


def test_pool_asset_rows_round_trip_through_the_typed_pool() -> None:
    loan = PoolAsset(
        id="L0",
        asset_type={"type": "first_lien_loan"},
        balance=usd(10_000_000.0),
        rate=0.08,
        maturity=MATURITY,
        day_count=DayCount.THIRTY_360,
        rating="B",
        industry="Software",
        obligor_id="OBL-1",
        purchase_price=usd(9_800_000.0),
        market_price_pct=98.0,
        balloon={"extension_prob": 0.3, "extension_months": 24, "extension_rate": 0.07},
        prepayment_penalty={"kind": "fixed", "pct": 3.0, "through": "2026-01-01"},
        special_servicing={"appraisal_reduction_pct": 40.0},
        noi=usd(1_200_000.0),
        liquidation={
            "months_to_resolution": 24,
            "proceeds_pct": 55.0,
            "carry_cost_pct": 5.0,
            "reperformance_prob": 0.2,
        },
    )
    assert loan.rating == "B"
    assert loan.liquidation is not None
    assert loan.liquidation.months_to_resolution == 24
    assert loan.liquidation.proceeds_pct == 55.0
    assert loan.liquidation.carry_cost_pct == 5.0
    assert loan.liquidation.reperformance_prob == 0.2
    assert loan.day_count == DayCount.THIRTY_360
    assert loan.balloon is not None
    assert loan.balloon.extension_prob == 0.3
    assert loan.balloon.extension_months == 24
    assert loan.balloon.extension_rate == 0.07
    assert loan.balloon.loss_prob == 0.0
    assert loan.balloon.severity_pct == 0.0
    assert loan.balloon.workout_months == 0
    assert loan.prepayment_penalty is not None
    assert loan.prepayment_penalty.through == datetime.date(2026, 1, 1)
    assert loan.special_servicing is not None
    assert loan.special_servicing.appraisal_reduction_pct == 40.0
    assert loan.noi == usd(1_200_000.0)
    assert PoolAsset.from_json(loan.to_json()).to_json() == loan.to_json()
    assert pickle.loads(pickle.dumps(loan)).to_json() == loan.to_json()  # noqa: S301

    pool = AssetPool("P", "cmbs", USD).with_assets([
        loan,
        json.loads(PoolAsset.fixed_rate_bond("B1", usd(1.0), 0.05, MATURITY, DayCount.ACT_360).to_json()),
    ])
    assert [row.id for row in pool.assets] == ["L0", "B1"]
    assert pool.assets[0].noi == usd(1_200_000.0)
    with pytest.raises(ValueError, match="assets"):
        AssetPool("P", "cmbs", USD).with_assets(42)
    with pytest.raises(ValueError, match="rating"):
        PoolAsset(
            id="X",
            asset_type={"type": "high_yield_bond"},
            balance=usd(1.0),
            rate=0.05,
            maturity=MATURITY,
            day_count=DayCount.ACT_360,
            rating="not-a-rating",
        )

    seasoned = pool.with_accounts(cumulative_defaults=usd(8_000_000.0), collection_account=usd(250_000.0))
    assert seasoned.cumulative_defaults == usd(8_000_000.0)
    assert seasoned.collection_account == usd(250_000.0)
    assert pool.cumulative_defaults == usd(0.0)


def test_npl_liquidation_terms_replace_the_default_flag() -> None:
    npl = json.loads(
        PoolAsset.fixed_rate_bond("NPL-1", usd(100_000_000.0), 0.06, MATURITY, DayCount.THIRTY_360).to_json()
    )
    npl["liquidation"] = {
        "months_to_resolution": 24,
        "proceeds_pct": 55.0,
        "reperformance_prob": 0.2,
        "modified_rate": 0.04,
    }
    pool = AssetPool("P", "rmbs", USD).with_assets([npl])
    deal = StructuredCredit.new_standard(
        "rmbs",
        StandardDealParams(
            id="NPL-1",
            pool=pool,
            tranches=TrancheStructure.from_balances([_tranche("A", 0.0, 100.0, "senior", 100_000_000.0, "0.05")]),
            closing_date=CLOSE,
            maturity=MATURITY,
            discount_curve_id="USD-OIS",
            calendar_id="nyse",
        ),
    )
    assert deal.pool.assets[0].liquidation is not None
    assert deal.pool.assets[0].liquidation.modified_rate == 0.04
    periods = deal.run_simulation(_market(), CLOSE).diagnostics.periods
    resolved = next(period for period in periods if period["payment_date"] >= "2026-01-01")
    assert float(resolved["defaults"]["amount"]) == pytest.approx(80_000_000.0)

    npl["defaulted"] = True
    npl["default_date"] = "2023-06-01"
    npl["recovery_amount"] = {"amount": "40000000", "currency": "USD"}
    with pytest.raises(ValueError, match="liquidation"):
        StructuredCredit.new_standard(
            "rmbs",
            StandardDealParams(
                id="NPL-2",
                pool=AssetPool("P", "rmbs", USD).with_assets([npl]),
                tranches=TrancheStructure.from_balances([_tranche("A", 0.0, 100.0, "senior", 100_000_000.0, "0.05")]),
                closing_date=CLOSE,
                maturity=MATURITY,
                discount_curve_id="USD-OIS",
                calendar_id="nyse",
            ),
        )


def test_tranche_builder_sets_every_seasoned_field() -> None:
    tranche = (
        Tranche
        .builder()
        .id("B")
        .attach_pct(10.0)
        .detach_pct(40.0)
        .seniority("mezzanine")
        .balance(usd(30_000_000.0))
        .current_balance(usd(25_000_000.0))
        .deferred_interest(usd(100_000.0))
        .coupon({"fixed": {"rate": "0.07"}})
        .maturity(MATURITY)
        .rating("BBB")
        .pik_enabled(True)
        .oc_trigger({"trigger_level": 1.15, "consequence": "divert_cash_flow"})
        .ic_trigger({"trigger_level": 1.05, "cure_level": 1.10, "consequence": "divert_cash_flow"})
        .attributes({"tags": ["mezz"], "meta": {"desk": "alts"}})
        .build()
    )
    assert tranche.current_balance == usd(25_000_000.0)
    assert tranche.deferred_interest == usd(100_000.0)
    assert tranche.rating == "BBB"
    assert tranche.pik_enabled is True
    assert tranche.oc_trigger["trigger_level"] == 1.15
    assert tranche.ic_trigger["cure_level"] == 1.10
    assert tranche.attributes.tags == ["mezz"]
    with pytest.raises(ValueError, match="rating"):
        Tranche.builder().rating("junk")


def test_deal_builder_setters_land_in_the_wire_form_and_getters() -> None:
    deal = _clo()
    spec = json.loads(deal.to_json())["instrument"]["spec"]
    assert spec["prepayment_spec"] == {"cpr": 0.1, "curve": "constant"}
    assert spec["coverage_triggers"][0]["kind"] == "oc"
    assert spec["coverage_rules"]["ccc_bucket"]["threshold_pct"] == 7.5
    assert spec["call_assumption"] == {"date": "2028-01-01", "price_pct": 100.0, "scope": "deal"}
    assert spec["cleanup_call_decimal"] == 0.1
    assert spec["liquidation_price_pct"] == 99.0
    assert spec["loss_allocation"] == "par_preserving"
    assert spec["principal_covers_senior_interest"] is True

    assert json.loads(deal.prepayment_spec.to_json())["cpr"] == 0.1
    assert json.loads(deal.default_spec.to_json())["cdr"] == 0.02
    assert deal.recovery_spec.get_lag_months() == 12
    assert deal.credit_model["recovery_spec"]["rate"] == 0.4
    assert deal.stochastic_prepay_spec is None
    assert deal.delinquency is None
    assert deal.card is None
    assert deal.call_assumption.scope == "deal"
    assert deal.call_assumption.tranche_id is None
    assert deal.coverage_rules.discount_obligation["price_threshold_pct"] == 80.0
    assert deal.coverage_triggers[0]["tranche_id"] == "A"
    assert deal.cleanup_call_decimal == 0.1
    assert deal.liquidation_price_pct == 99.0
    assert deal.loss_allocation == "par_preserving"
    assert deal.principal_covers_senior_interest is True
    assert deal.frequency == Tenor.quarterly()
    assert deal.calendar_id == "nyse"
    assert deal.attributes.items() == [("desk", "abs")]
    assert deal.fees is None
    assert deal.waterfall is None
    assert deal.hedge_swaps == []
    assert deal.with_standard_fees().fees["special_servicer_fee_bp"] is None
    assert _with_clo_stochastic(deal).stochastic_prepay_spec is not None
    assert StructuredCredit.from_json(deal.to_json()).to_dict() == deal.to_dict()


def test_credit_model_can_be_replaced_whole_and_then_refined() -> None:
    whole = {
        "prepayment_spec": {"cpr": 0.05, "curve": "constant"},
        "default_spec": {"cdr": 0.01, "curve": "constant"},
        "recovery_spec": {"curve": "constant", "rate": 0.5, "lag_months": 6},
    }
    pool = AssetPool("P", "abs", USD).with_assets(_loans()).with_accounts(original_balance=Money(100_000_000.0, USD))
    deal = (
        StructuredCredit
        .builder()
        .id("ABS-CM")
        .deal_type("abs")
        .pool(pool)
        .tranches(TrancheStructure([_tranche("A", 0.0, 100.0, "senior", 100_000_000.0, "0.05")]))
        .closing_date(CLOSE)
        .first_payment_date(datetime.date(2024, 2, 1))
        .maturity(MATURITY)
        .frequency(Tenor.monthly())
        .quote_compounding("semi_annual")
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .loss_recognition("at_default")
        .loss_allocation("par_preserving")
        .credit_model(whole)
        .default_spec(DefaultModelSpec.cumulative_loss([0.5, 1.0, 1.5], 0.6))
        .delinquency({"roll_rates": [0.5, 0.6, 1.0], "cure_rates": [0.2, 0.1, 0.0], "advancing": {"policy": "none"}})
        .build()
    )
    assert json.loads(deal.prepayment_spec.to_json())["cpr"] == 0.05
    assert json.loads(deal.default_spec.to_json())["curve"] == "cumulative_loss"
    assert deal.recovery_spec.get_lag_months() == 6
    assert deal.delinquency["roll_rates"] == [0.5, 0.6, 1.0]


def test_credit_model_setter_takes_the_getters_dict_and_refuses_an_unknown_key() -> None:
    stochastic = _with_clo_stochastic(StructuredCredit.example()).credit_model
    assert {"prepayment_spec", "stochastic_prepay_spec", "factor_mean_reversion"} <= stochastic.keys()
    builder = StructuredCredit.builder()
    assert builder.credit_model(stochastic) is builder
    with pytest.raises(ValueError, match="missing field `prepayment_spec`"):
        builder.credit_model({})
    with pytest.raises(ValueError, match="missing field `prepayment_spec`"):
        builder.credit_model({"recovery_spec": RecoveryModelSpec.constant(rate=0.4, lag_months=12), "card": None})
    assert (
        builder.credit_model({
            "prepayment_spec": PrepaymentModelSpec.constant_cpr(0.10),
            "default_spec": DefaultModelSpec.constant_cdr(0.02),
            "recovery_spec": RecoveryModelSpec.constant(rate=0.4, lag_months=12),
            "card": None,
        })
        is builder
    )
    with pytest.raises(ValueError, match="unknown field `prepayment_spce`"):
        builder.credit_model({"prepayment_spce": {"cpr": 0.05, "curve": "constant"}})


@pytest.mark.parametrize(("base_cdr", "correlation"), [(-0.1, 0.3), (0.02, 1.1)])
def test_credit_model_rejects_invalid_copula_inputs(base_cdr: float, correlation: float) -> None:
    with pytest.raises(ValueError, match=r"finite number in \[0, 1\]"):
        StructuredCredit.builder().credit_model({
            "prepayment_spec": PrepaymentModelSpec.constant_cpr(0.10),
            "default_spec": DefaultModelSpec.constant_cdr(0.02),
            "recovery_spec": RecoveryModelSpec.constant(rate=0.4, lag_months=12),
            "stochastic_default_spec": {
                "model": "copula",
                "copula_spec": {"type": "gaussian"},
                "base_cdr": base_cdr,
                "correlation": correlation,
            },
        })


def test_diagnostics_carry_the_period_record_and_coverage_tests() -> None:
    deal = _clo()
    diagnostics = deal.run_simulation(_market(), CLOSE).diagnostics
    periods = diagnostics.periods
    assert periods
    assert periods[0]["coverage_tests"][0]["test_id"] == "OC_A"
    frame = diagnostics.to_pandas()
    assert len(frame) == len(periods)
    assert frame["pool_factor"].iloc[0] == pytest.approx(periods[0]["pool_factor"])
    tests = diagnostics.coverage_tests_table().to_pandas()
    assert list(tests.columns) == ["date", "test_id", "ratio", "trigger_level", "cushion", "passing"]
    assert len(tests) == len(periods)
    for column in ("ratio", "trigger_level", "cushion", "passing"):
        assert tests[column].tolist() == [period["coverage_tests"][0][column] for period in periods]
    # The deal call redeems everything in 2028.
    assert frame["date"].iloc[-1] <= "2028-04-01"


def test_tranche_cashflows_and_equity_metrics_are_typed_results() -> None:
    deal = _clo()
    market = _market()
    tranches = deal.run_simulation(market, CLOSE).tranches
    flows = tranches["A"]
    assert isinstance(flows, TrancheCashflows)
    frame = flows.to_pandas()
    assert frame["interest"].sum() == pytest.approx(flows.total_interest.amount, rel=0, abs=1e-6)
    assert frame["principal"].sum() == pytest.approx(flows.total_principal.amount, rel=0, abs=1e-6)
    assert flows.total_principal.amount == pytest.approx(60_000_000.0, rel=0, abs=1e-6)
    assert len(flows.accrual_periods) == len(flows.interest_flows)
    assert TrancheCashflows.from_json(flows.to_json()).to_json() == flows.to_json()
    with pytest.raises(KeyError, match="Z"):
        tranches["Z"]

    equity = deal.equity_metrics("E", market, CLOSE, 100.0)
    assert isinstance(equity, EquityMetrics)
    assert equity.tranche_id == "E"
    assert equity.currency == "USD"
    assert equity.invested == 10_000_000.0
    assert equity.irr is not None
    assert math.isfinite(equity.irr)
    assert len(equity.to_pandas()) == len(equity.cash_on_cash)
    assert equity.to_arrow().num_rows == len(equity.cash_on_cash)
    assert equity.to_polars().height == len(equity.cash_on_cash)
    cheaper = deal.equity_metrics("E", market, CLOSE, 80.0)
    assert cheaper.invested == 8_000_000.0
    assert cheaper.irr > equity.irr
    assert EquityMetrics.from_json(equity.to_json()).moic == equity.moic


def test_waterfall_introspection_and_custom_waterfall_round_trip() -> None:
    deal = _clo()
    waterfall = deal.create_waterfall()
    assert isinstance(waterfall, Waterfall)
    assert waterfall.currency == "USD"
    assert [test["id"] for test in waterfall.coverage_tests()] == ["OC_A"]
    assert waterfall.coverage_rules.ccc_bucket["threshold_pct"] == 7.5
    assert Waterfall.from_json(waterfall.to_json()).to_json() == waterfall.to_json()

    custom = StructuredCredit.from_json(
        json.dumps({
            **json.loads(deal.to_json()),
        })
    )
    rebuilt = (
        StructuredCredit
        .builder()
        .id("CLO-CUSTOM")
        .deal_type("clo")
        .pool(custom.pool)
        .tranches(custom.tranches)
        .closing_date(CLOSE)
        .first_payment_date(datetime.date(2024, 4, 1))
        .maturity(MATURITY)
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .loss_recognition("at_default")
        .loss_allocation("par_preserving")
        .credit_model(custom.credit_model)
        .waterfall(waterfall)
        .build()
    )
    assert rebuilt.waterfall.to_json() == waterfall.to_json()
    assert rebuilt.create_waterfall().to_json() == waterfall.to_json()


def test_tranche_metrics_report_the_to_call_twins() -> None:
    deal = _clo()
    metrics = tranche_metrics(deal, "A", _market(), "2024-01-01")
    assert metrics.wal_to_call is not None
    assert metrics.wal is not None
    assert metrics.wal_to_call < metrics.wal
    assert metrics.z_spread_to_call_bp is not None
    assert metrics.dm_to_call_bp is None
    frame = metrics.to_pandas()
    assert list(frame.columns)[-4:] == [
        "wal_to_call",
        "z_spread_to_call_bp",
        "dm_to_call_bp",
        "dm_bp",
    ]
    assert frame["dm_to_call_bp"].isna().iloc[0]
    assert metrics.dm_bp is None
    assert frame["dm_bp"].isna().iloc[0]
    assert metrics.spread_convexity > 0.0
    assert frame["spread_convexity"].iloc[0] == metrics.spread_convexity
    payload = json.loads(metrics.to_json())
    assert "wal_to_call" in payload
    assert "dm_to_call_bp" not in payload
    assert "dm_bp" not in payload


def test_hedge_swaps_and_call_assumptions_are_typed_and_round_trip() -> None:
    swap = InterestRateSwap.example()
    hedge = HedgeSwap(swap, notional={"tranche_par": "A"}, priority="junior_fee")
    assert hedge.swap.id == swap.id
    assert hedge.notional == {"tranche_par": "A"}
    assert hedge.priority == "junior_fee"
    assert HedgeSwap(swap).notional == "contractual"
    assert HedgeSwap(swap).priority == "senior_fee"
    assert HedgeSwap.from_json(hedge.to_json()).to_json() == hedge.to_json()
    with pytest.raises(ValueError, match="priority"):
        HedgeSwap(swap, priority="first")

    tranche_call = CallAssumption(datetime.date(2027, 1, 15), 101.0, tranche_id="B")
    assert tranche_call.scope == "tranche"
    assert tranche_call.tranche_id == "B"
    assert tranche_call.scope_spec == {"tranche": "B"}
    assert CallAssumption.from_json(tranche_call.to_json()).price_pct == 101.0
    rules = CoverageRules(rating_haircuts={"NR": 0.5}, defaulted_valuation={"market_value": {"pct": 60.0}})
    assert rules.defaulted_valuation == {"market_value": {"pct": 60.0}}
    with pytest.raises(ValueError, match="haircut"):
        CoverageRules(rating_haircuts={"NR": 1.5})


def test_typed_constructors_accept_the_payment_calendar() -> None:
    pool = AssetPool("P", "clo", USD).with_assets(_loans())
    deal = StructuredCredit.new_standard(
        "clo",
        StandardDealParams(
            id="CLO-CAL",
            pool=pool,
            tranches=TrancheStructure([_tranche("A", 0.0, 100.0, "senior", 100_000_000.0, "0.05")]),
            closing_date=CLOSE,
            maturity=MATURITY,
            discount_curve_id="USD-OIS",
            calendar_id="nyse",
        ),
    )
    assert deal.calendar_id == "nyse"
    flows = deal.run_simulation(_market(), CLOSE).tranches["A"]
    # Offline Decimal principal projection, 32 quarters with 2% CDR, then
    # 20% CPR on survivors. Recover 60% after four quarters, including the tail.
    assert flows.total_principal.amount == pytest.approx(97_073_102.227_770_75, rel=0, abs=1e-6)
    assert len(flows.principal_flows) == 36
    assert flows.principal_flows[-1][0] == datetime.date(2033, 1, 3)
    assert flows.to_pandas()["principal"].tolist() == [m.amount for _, m in flows.principal_flows]


def test_attachment_points_are_derived_from_balances() -> None:
    def note(id_: str, seniority: str, balance: float, coupon: str = "0.05") -> Tranche:
        return (
            Tranche
            .builder()
            .id(id_)
            .seniority(seniority)
            .balance(usd(balance))
            .coupon({"fixed": {"rate": coupon}})
            .maturity(MATURITY)
            .build()
        )

    alone = note("A", "senior", 60_000_000.0)
    assert alone.attach_pct is None
    assert alone.detach_pct is None
    with pytest.raises(ValueError, match="together"):
        Tranche.builder().id("X").attach_pct(0.0).seniority("equity").balance(usd(1.0)).coupon({
            "fixed": {"rate": "0"}
        }).maturity(MATURITY).build()

    derived = TrancheStructure([
        note("A", "senior", 60_000_000.0),
        note("B", "mezzanine", 30_000_000.0),
        note("E", "equity", 10_000_000.0),
    ])
    assert [(t.id, t.attach_pct, t.detach_pct) for t in derived.tranches] == [
        ("A", 40.0, 100.0),
        ("B", 10.0, 40.0),
        ("E", 0.0, 10.0),
    ]
    # Declared points that disagree with the balances are rejected; from_balances discards them.
    declared = [
        _tranche("A", 50.0, 100.0, "senior", 60_000_000.0, "0.05"),
        _tranche("E", 0.0, 50.0, "equity", 40_000_000.0, "0"),
    ]
    with pytest.raises(ValueError, match="balance shares"):
        TrancheStructure(declared)
    rebuilt = TrancheStructure.from_balances(declared)
    assert [(t.id, t.attach_pct, t.detach_pct) for t in rebuilt.tranches] == [
        ("A", 40.0, 100.0),
        ("E", 0.0, 40.0),
    ]
    assert TrancheStructure.from_json(rebuilt.to_json()).to_json() == rebuilt.to_json()

    # A deal on the derived structure projects like the declared twin.
    explicit = _clo()
    pool = AssetPool("P", "clo", USD).with_assets(_loans())
    twin = (
        StructuredCredit
        .builder()
        .id("CLO-TYPED")
        .deal_type("clo")
        .pool(pool)
        .tranches(
            TrancheStructure([
                note("A", "senior", 60_000_000.0),
                note("B", "mezzanine", 30_000_000.0, "0.07"),
                note("E", "equity", 10_000_000.0, "0"),
            ])
        )
        .closing_date(CLOSE)
        .first_payment_date(datetime.date(2024, 4, 1))
        .maturity(MATURITY)
        .frequency(Tenor.quarterly())
        .quote_compounding("semi_annual")
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .loss_recognition("at_default")
        .loss_allocation("par_preserving")
        .prepayment_spec(PrepaymentModelSpec.constant_cpr(0.10))
        .default_spec(DefaultModelSpec.constant_cdr(0.02))
        .recovery_spec(RecoveryModelSpec.constant(0.4, 12))
        .build()
    )
    market = _market()
    explicit_tranches = explicit.run_simulation(market, CLOSE).tranches
    twin_tranches = twin.run_simulation(market, CLOSE).tranches
    for tranche_id in ("A", "B", "E"):
        left = explicit_tranches[tranche_id].to_pandas()
        right = twin_tranches[tranche_id].to_pandas()
        # The explicit deal also carries coverage tests and a call, so compare the
        # first payment only, where neither has acted yet.
        assert left.iloc[0]["interest"] == pytest.approx(right.iloc[0]["interest"])


def test_curve_shape_constructors_match_their_rust_shapes() -> None:
    assert json.loads(PrepaymentModelSpec.abs(0.015).to_json()) == {"curve": "abs", "speed": 0.015}
    assert json.loads(PrepaymentModelSpec.vector([0.05, 0.1]).to_json()) == {
        "curve": "vector",
        "annual_cpr": [0.05, 0.1],
    }
    assert json.loads(DefaultModelSpec.vector([0.01]).to_json()) == {"curve": "vector", "annual_cdr": [0.01]}
    timing = DefaultModelSpec.timing(0.1, [20.0, 30.0, 50.0])
    assert json.loads(timing.to_json())["annual_weights"] == [20.0, 30.0, 50.0]
    timing.validate()
    assert DefaultModelSpec.timing(0.24, [1.0, 3.0]).get_target(12) == pytest.approx(0.06)
    with pytest.raises(ValueError, match="positive total"):
        DefaultModelSpec.timing(0.1, [0.0, 0.0])
    with pytest.raises(ValueError, match=r"annual_pct|annual_weights"):
        DefaultModelSpec.from_json('{"curve":"timing","cumulative_default_rate":0.1,"annual_pct":[100]}')
    with pytest.raises(ValueError, match="annual_pct"):
        DefaultModelSpec.from_json(
            '{"curve":"timing","cumulative_default_rate":0.1,"annual_weights":[1],"annual_pct":[100]}'
        )
    with pytest.raises(ValueError, match="speed"):
        PrepaymentModelSpec.abs(1.5).validate()
    recovery = RecoveryModelSpec.vector([0.5, 0.7], 12)
    assert recovery.get_severity(2) == 0.7
    with pytest.raises(ValueError, match="month"):
        recovery.get_rate(0)
    assert recovery.get_rate(1) == 0.5
    assert recovery.get_rate(5) == pytest.approx(0.3)
    assert RecoveryModelSpec.constant(0.4, 12).get_rate(5) == 0.4


def _money(value: dict) -> Money:
    return Money(float(value["amount"]), Currency(value["currency"]))


def _date(value: str) -> datetime.date:
    return datetime.date.fromisoformat(value)


def _tenor(value: dict) -> Tenor:
    unit = {"days": "D", "weeks": "W", "months": "M", "years": "Y"}[value["unit"]]
    return Tenor(value["count"], unit)


def _typed_deal_from_pin(spec: dict) -> StructuredCredit:
    """Rebuild the pin's deal from typed calls only (no ``from_json``)."""
    pool_spec = spec["pool"]
    assets = [
        (
            PoolAsset(
                id=row["id"],
                asset_type=row["asset_type"],
                balance=_money(row["balance"]),
                rate=row["rate"],
                maturity=_date(row["maturity"]),
                day_count=DayCount.from_name(row["day_count"]),
                spread_bp=row.get("spread_bp"),
                forward_curve_id=row.get("forward_curve_id"),
                reset_lag_days=row.get("reset_lag_days"),
                rating=row.get("rating"),
                industry=row.get("industry"),
                obligor_id=row.get("obligor_id"),
                defaulted=row.get("defaulted", False),
                recovery_amount=_money(row["recovery_amount"]) if row.get("recovery_amount") else None,
                default_date=_date(row["default_date"]) if row.get("default_date") else None,
                purchase_price=_money(row["purchase_price"]) if row.get("purchase_price") else None,
                acquisition_date=_date(row["acquisition_date"]) if row.get("acquisition_date") else None,
                smm_override=row.get("smm_override"),
                mdr_override=row.get("mdr_override"),
                recovery_rate=row.get("recovery_rate"),
                commitment=_money(row["commitment"]) if row.get("commitment") else None,
                contractual_payment=_money(row["contractual_payment"]) if row.get("contractual_payment") else None,
                market_price_pct=row.get("market_price_pct"),
            )
        )
        for row in pool_spec["assets"]
    ]
    pool = (
        AssetPool(pool_spec["id"], pool_spec["deal_type"], Currency(pool_spec["currency"]))
        .with_assets(assets)
        .with_accounts(
            cumulative_defaults=_money(pool_spec["cumulative_defaults"]),
            cumulative_recoveries=_money(pool_spec["cumulative_recoveries"]),
            cumulative_prepayments=_money(pool_spec["cumulative_prepayments"]),
            cumulative_scheduled_amortization=_money(pool_spec["cumulative_scheduled_amortization"]),
            collection_account=_money(pool_spec["collection_account"]),
            excess_spread_account=_money(pool_spec["excess_spread_account"]),
        )
        .with_reserve(_money(pool_spec["reserve_account"]))
        .with_reinvestment_period(pool_spec["reinvestment_period"])
    )
    tranches = []
    for row in spec["tranches"]["tranches"]:
        builder = (
            Tranche
            .builder()
            .id(row["id"])
            .attach_pct(row["attach_pct"])
            .detach_pct(row["detach_pct"])
            .seniority(row["seniority"])
            .balance(_money(row["original_balance"]))
            .current_balance(_money(row["current_balance"]))
            .deferred_interest(_money(row["deferred_interest"]))
            .coupon(row["coupon"])
            .maturity(_date(row["maturity"]))
            .frequency(_tenor(row["frequency"]))
            .day_count(DayCount.from_name(row["day_count"]))
            .pik_enabled(row.get("pik_enabled", False))
            .attributes(row["attributes"])
        )
        if row.get("rating"):
            builder = builder.rating(row["rating"])
        if row.get("oc_trigger"):
            builder = builder.oc_trigger(row["oc_trigger"])
        if row.get("ic_trigger"):
            builder = builder.ic_trigger(row["ic_trigger"])
        tranches.append(builder.build())
    builder = (
        StructuredCredit
        .builder()
        .id(spec["id"])
        .deal_type(spec["deal_type"])
        .pool(pool)
        .tranches(TrancheStructure(tranches))
        .closing_date(_date(spec["closing_date"]))
        .first_payment_date(_date(spec["first_payment_date"]))
        .maturity(_date(spec["maturity"]))
        .frequency(_tenor(spec["frequency"]))
        .quote_compounding(Compounding.periodic(spec["quote_compounding"]["periodic"]))
        .discount_curve_id(spec["discount_curve_id"])
        .calendar_id(spec["calendar_id"])
        .business_day_convention(spec["business_day_convention"])
        .attributes(spec["attributes"])
        .prepayment_spec(PrepaymentModelSpec.from_json(json.dumps(spec["prepayment_spec"])))
        .default_spec(DefaultModelSpec.from_json(json.dumps(spec["default_spec"])))
        .recovery_spec(RecoveryModelSpec.from_json(json.dumps(spec["recovery_spec"])))
        .loss_recognition(spec["loss_recognition"])
        .loss_allocation(spec["loss_allocation"])
        .market_conditions(spec["market_conditions"])
        .deal_metadata(spec["deal_metadata"])
        .hedge_swaps(spec["hedge_swaps"])
    )
    return builder.build()


def test_typed_only_clo_reproduces_the_regression_pin() -> None:
    pin = json.loads(PIN.read_text())
    spec = pin["instrument"]["instrument"]["spec"]

    deal = _typed_deal_from_pin(spec)
    # Everything except the Rust-only pricing-override bags must match the
    # canonical deal field for field (both sides rendered by the same Rust
    # serializer, so serde defaults the fixture omits compare equal).
    overrides = {"instrument_pricing_overrides", "metric_pricing_overrides", "scenario_pricing_overrides"}
    typed_spec = {k: v for k, v in deal.to_dict().items() if k not in overrides}
    canonical = StructuredCredit.from_json(json.dumps(pin["instrument"]))
    expected_spec = {k: v for k, v in canonical.to_dict().items() if k not in overrides}
    assert typed_spec == expected_spec

    market = calibrate(pin["market"]["envelope"]).market
    result = price_instrument(
        deal,
        market,
        pin["metadata"]["valuation_date"],
        model=pin["model"],
        extras={"instrument_pricing_overrides": spec["instrument_pricing_overrides"]},
    )
    tolerance = pin["tolerances"]["npv"]
    assert float(result.price) == pytest.approx(
        pin["expected"]["npv"], abs=tolerance.get("abs"), rel=tolerance.get("rel")
    )


def _diversified_pool() -> AssetPool:
    """Three loans: two obligors in two industries, one of them defaulted."""

    def loan(id_: str, balance: float, rate: float, obligor: str, industry: str, **kwargs: object) -> PoolAsset:
        return PoolAsset(
            id=id_,
            asset_type={"type": "first_lien_loan"},
            balance=usd(balance),
            rate=rate,
            maturity=MATURITY,
            day_count=DayCount.ACT_360,
            obligor_id=obligor,
            industry=industry,
            **kwargs,
        )

    return AssetPool("P", "clo", USD).with_assets([
        loan("L1", 40_000_000.0, 0.06, "OB-1", "Utilities"),
        loan("L2", 40_000_000.0, 0.08, "OB-2", "Media"),
        loan("L3", 20_000_000.0, 0.10, "OB-2", "Media", defaulted=True),
    ])


def test_standard_deal_families_build_what_they_list() -> None:
    from finstack_quant.valuations.instruments import standard_deal_families

    families = standard_deal_families()
    assert [(family["deal_type"], family["profile_id"]) for family in families] == [
        ("abs", "abs_auto_standard"),
        ("clo", "clo_standard"),
        ("cmbs", "cmbs_standard"),
        ("rmbs", "rmbs_standard"),
    ]
    for family in families:
        params = StandardDealParams.from_json(json.dumps(family["example"]))
        assert StructuredCredit.new_standard(family["deal_type"], params).id == f"{family['deal_type'].upper()}-EXAMPLE"
    clo = StandardDealParams.from_json(json.dumps(families[1]["example"]))
    with pytest.raises(ValueError, match="contradicts the abs family"):
        StructuredCredit.new_standard("abs", clo)


def test_absent_values_are_none_not_zero_or_infinity() -> None:
    """A retired note has no ratio; nothing invested has no MOIC; an empty pool has no averages."""
    from finstack_quant.valuations.instruments import (
        AssetPool,
        EquityMetrics,
        SimulationDiagnostics,
        calculate_pool_stats,
        pool_report,
    )

    empty = AssetPool("P", "clo", USD)
    assert [
        empty.wac(),
        empty.weighted_avg_spread_bp(),
        empty.weighted_avg_maturity(CLOSE),
        empty.diversity_score(),
    ] == [
        None,
        None,
        None,
        None,
    ]
    stats = calculate_pool_stats(empty, CLOSE)
    assert [stats.wac, stats.weighted_avg_spread_bp, stats.weighted_avg_maturity, stats.diversity_score] == [
        None,
        None,
        None,
        None,
    ]
    assert pool_report(empty, CLOSE).warf is None

    metrics = EquityMetrics.from_json(
        '{"tranche_id": "E", "currency": "USD", "invested": 0.0, "irr": null,'
        ' "moic": null, "nav": {"amount": "0", "currency": "USD"}, "nav_pct": 90.0,'
        ' "cash_on_cash": [["2025-01-15", null]]}'
    )
    assert metrics.moic is None
    assert metrics.cash_on_cash[0][1] is None
    assert metrics.to_pandas()["cash_on_cash"].isna().all()

    # A note paid off mid-deal: its coverage tests then have no claim outstanding.
    market = MarketContext.from_json((INSTRUMENTS / "pricing-market.json").read_text())
    run = _retired_senior_clo().run_simulation(market, CLOSE)
    diagnostics = SimulationDiagnostics.from_json(run.diagnostics.to_json())
    frame = diagnostics.coverage_tests_table().to_pandas()
    senior = frame[frame["test_id"] == "OC_SENIOR"]
    assert senior["ratio"].isna().any()
    assert senior["ratio"].notna().any()
    assert (senior["ratio"].isna() == senior["cushion"].isna()).all()
    assert senior["passing"].all()


def test_asset_pool_exposes_the_rust_collateral_analytics() -> None:
    """VALB-005: pool balances, WAC/WAS/WAM, diversity and lookups come from Rust."""
    from finstack_quant.valuations.instruments import PoolStats, calculate_pool_stats

    pool = _diversified_pool()
    assert pool.total_balance().amount == pytest.approx(100_000_000.0)
    assert pool.performing_balance().amount == pytest.approx(80_000_000.0)
    # Defaulted collateral is excluded from the coupon average.
    assert pool.wac() == pytest.approx(0.07)
    # All fixed-rate: no spread-bearing collateral, so no average, not zero.
    assert pool.weighted_avg_spread_bp() is None
    assert pool.weighted_avg_maturity(CLOSE) == pytest.approx(8.0, abs=0.02)
    assert pool.diversity_score() > 0.0
    assert [a.id for a in pool.assets_by_obligor("OB-2")] == ["L2", "L3"]
    assert [a.id for a in pool.assets_by_industry("Utilities")] == ["L1"]
    assert pool.assets_by_obligor("NOBODY") == []

    stats = calculate_pool_stats(pool, CLOSE)
    assert isinstance(stats, PoolStats)
    assert (stats.num_obligors, stats.num_industries) == (2, 2)
    assert stats.wac == pool.wac()
    assert stats.diversity_score == pool.diversity_score()
    assert stats.weighted_avg_maturity == pool.weighted_avg_maturity(CLOSE)
    assert stats.defaulted_balance_pct == pytest.approx(20.0)
    assert PoolStats.from_json(stats.to_json()).to_json() == stats.to_json()
    assert stats.to_pandas().columns[0] == "wac"
    assert stats.to_arrow().column_names()[0] == "wac"
    assert stats.to_polars().columns[0] == "wac"


def test_structured_credit_has_the_typed_instrument_surface() -> None:
    """VALB-006: a deal carries the surface of every sibling typed instrument."""
    example = StructuredCredit.example()
    assert example.id == "CLO-EXAMPLE"
    deal = _clo()
    market = _market()
    assert deal.default_model == "discounting"
    assert deal.expiry is None or isinstance(deal.expiry, datetime.date)
    assert "USD-OIS" in json.dumps(deal.market_dependencies())

    typed = price_instrument(deal, market, CLOSE, metrics=["wal"])
    wire = price_instrument(json.loads(deal.to_json()), market, CLOSE, metrics=["wal"])
    assert typed.value.amount == wire.value.amount
    assert typed.get_metric("wal") == wire.get_metric("wal")


def test_stochastic_capture_keeps_the_enabled_deal_order_and_every_path_pv() -> None:
    deal = _with_clo_stochastic(_clo())
    result = deal.price_stochastic(
        _market(),
        CLOSE,
        num_paths=8,
        antithetic=True,
        capture={"paths": {"mode": "all", "states": False, "events": False, "cashflows": False}},
    )
    expected = CLO_PATH_PINS
    assert [t["tranche_id"] for t in result.tranche_results] == ["A", "B", "E"]
    assert result.num_paths == 16
    assert result.npv.amount == pytest.approx(expected["npv"], rel=0, abs=1e-5)
    assert result.capture is not None
    assert result.capture.error is None
    paths = result.capture.paths
    assert paths is not None
    assert paths.is_complete()
    outcomes = paths.outcomes_table().to_pandas()
    assert outcomes["path_id"].tolist() == list(range(16))
    assert outcomes["pv"].tolist() == pytest.approx(expected["path_pvs"], rel=0, abs=1e-5)
    distribution = paths.distribution
    assert distribution is not None
    assert distribution["count"] == 16
    assert distribution["min"] == pytest.approx(expected["minimum"], rel=0, abs=1e-5)
    assert distribution["max"] == pytest.approx(expected["maximum"], rel=0, abs=1e-5)


def test_structured_credit_reports_the_effective_policies() -> None:
    """Explicit loss policies are populated by standard constructors and required."""
    clo = StructuredCredit.example()
    assert clo.loss_allocation == "par_preserving"
    assert clo.loss_recognition == "at_default"
    assert clo.effective_loss_recognition == "at_default"
    assert clo.effective_principal_covers_senior_interest is True
    assert clo.effective_loss_allocation == "par_preserving"
    assert _clo().effective_loss_allocation == "par_preserving"

    with pytest.raises(TypeError):
        clo.to_builder().loss_allocation(None)
    with pytest.raises(TypeError):
        clo.to_builder().loss_recognition(None)

    assert not clo.is_stochastic
    stochastic = _with_clo_stochastic(clo)
    assert stochastic.is_stochastic
    assert not stochastic.disable_stochastic().is_stochastic


def test_cashflow_frame_rejects_mixed_currency_components() -> None:
    document = json.loads(_clo().run_simulation(_market(), CLOSE).tranches["A"].to_json())
    document["interest_flows"][0][1]["currency"] = "EUR"
    mixed = TrancheCashflows.from_json(json.dumps(document))
    with pytest.raises(ValueError, match="Currency mismatch"):
        mixed.to_pandas()


@pytest.mark.parametrize(
    "recovery",
    [
        {"type": "constant", "rate": 0.4},
        {"type": "logistic_normal", "center": 0.4, "logit_scale": 0.25, "systematic_loading": 0.4},
    ],
)
def test_recovery_only_configuration_is_reported_and_fully_disabled(recovery: dict[str, object]) -> None:
    document = json.loads(StructuredCredit.example().to_json())
    document["instrument"]["spec"]["stochastic_recovery_spec"] = recovery
    deal = StructuredCredit.from_json(json.dumps(document))
    assert deal.is_stochastic
    assert deal.stochastic_recovery_spec == recovery
    disabled = deal.disable_stochastic()
    for _ in range(2):
        assert not disabled.is_stochastic
        assert disabled.stochastic_recovery_spec is None
        assert disabled.stochastic_prepay_spec is None
        assert disabled.stochastic_default_spec is None
        assert disabled.correlation_structure is None
        assert disabled.recovery_spec.to_json() == deal.recovery_spec.to_json()
        disabled = disabled.disable_stochastic()
    assert deal.is_stochastic
    assert deal.stochastic_recovery_spec == recovery


def test_period_detail_reconciles_with_tranche_flows_on_a_called_deal() -> None:
    """The 2028 redemption and post-call recovery releases sit outside the waterfall."""
    run = json.loads(_clo().run_simulation(_market(), CLOSE).to_json())
    periods = run["diagnostics"]["periods"]
    assert all(not period["non_waterfall_payments"] for period in periods[:-1])
    outside = periods[-1]["non_waterfall_payments"]
    redemptions = [p for p in outside if p["source"] == "redemption"]
    releases = [p for p in outside if p["source"] == "recovery_release"]
    assert [p["tranche_id"] for p in redemptions] == ["A", "B", "E"]
    assert releases
    assert {p["tranche_id"] for p in releases} == {"E"}
    assert {p["source"] for p in outside} == {"redemption", "recovery_release"}
    recipients = {"A": {"tranche": "A"}, "B": {"tranche": "B"}, "E": "equity"}
    for tranche_id in ("A", "B", "E"):
        flows = run["tranches"][tranche_id]
        outside_tranche = [p for p in outside if p["tranche_id"] == tranche_id]
        assert all(p["interest"] == {"amount": "0", "currency": "USD"} for p in outside_tranche)
        outside_principal = [[p["payment_date"], p["principal"]] for p in outside_tranche]
        waterfall_principal = [
            [period["payment_date"], record["paid_amount"]]
            for period in periods
            for record in period["waterfall"]["payment_records"]
            if record["recipient"] == recipients[tranche_id]
            and record["is_principal"]
            and float(record["paid_amount"]["amount"]) != 0.0
        ]
        assert flows["principal_flows"] == waterfall_principal + outside_principal
        assert flows["interest_flows"] == [
            [period["payment_date"], record["paid_amount"]]
            for period in periods
            for record in period["waterfall"]["payment_records"]
            if record["recipient"] == recipients[tranche_id]
            and not record["is_principal"]
            and float(record["paid_amount"]["amount"]) != 0.0
        ]


def test_first_breaches_and_credit_enhancement_come_from_run_simulation() -> None:
    diagnostics = _clo().run_simulation(_market(), CLOSE).diagnostics
    assert [entry["test_id"] for entry in diagnostics.first_breaches] == ["OC_A"]
    assert diagnostics.first_breaches[0]["first_breach"] is None
    assert all(period["coverage_tests"][0]["passing"] for period in diagnostics.periods)
    first = diagnostics.periods[0]["credit_enhancement"]
    assert [entry["tranche_id"] for entry in first] == ["A", "B", "E"]
    assert first[0]["credit_enhancement"] > first[1]["credit_enhancement"] > first[2]["credit_enhancement"]


def test_pool_warf_requires_an_explicit_table_and_rated_performing_par() -> None:
    """Equal par at the selected synthetic BB and B factors gives 2,035."""
    from finstack_quant.models.credit import RatingFactorTable
    from finstack_quant.valuations.instruments import pool_report

    fixture = Path(__file__).resolve().parents[2] / "finstack-quant/models/tests/data/rating_factors.json"
    table = RatingFactorTable.from_json(fixture.read_text())
    spec = json.loads(PoolAsset.fixed_rate_bond("T", usd(100.0), 0.05, MATURITY, DayCount.ACT_360).to_json())
    pool = AssetPool("P", "clo", USD).with_assets([
        {**spec, "id": "A", "rating": "BB"},
        {**spec, "id": "B", "rating": "B"},
    ])
    selected = pool.with_rating_factor_table(table)
    assert pool.rating_factor_table is None
    assert pool_report(pool, CLOSE).warf is None
    assert selected.rating_factor_table is not None
    assert selected.rating_factor_table.to_json() == table.to_json()
    assert pool_report(selected, CLOSE).warf == 2035.0
    for rating in (None, "NR", "D"):
        incomplete = selected.with_assets([{**spec, "rating": rating}])
        assert pool_report(incomplete, CLOSE).warf is None


def test_pool_report_is_one_native_call_over_the_pool_analytics() -> None:
    """Concentration, WARF and statistics of a hand-checkable pool."""
    from finstack_quant.valuations.instruments import (
        PoolConcentrationEntry,
        PoolReport,
        PoolStats,
        calculate_pool_stats,
        pool_report,
    )

    rows = [
        ("A", 300.0, "X", "Tech", "BB", False),
        ("B", 300.0, "Y", "Tech", "B", False),
        ("C", 100.0, "X", "Retail", "BB", False),
        ("D", 200.0, "Z", "Retail", "CCC", True),
        ("E", 100.0, None, None, None, False),
    ]
    spec = json.loads(PoolAsset.fixed_rate_bond("T", usd(1.0), 0.05, MATURITY, DayCount.ACT_360).to_json())
    assets = [
        {
            **spec,
            "id": id_,
            "balance": {"amount": str(balance), "currency": "USD"},
            "obligor_id": obligor,
            "industry": industry,
            "rating": rating,
            "defaulted": defaulted,
        }
        for id_, balance, obligor, industry, rating, defaulted in rows
    ]
    pool = AssetPool("P", "clo", USD).with_assets(assets)

    report = pool_report(pool, CLOSE)

    assert isinstance(report, PoolReport)
    assert report.total_balance.amount == 1000.0
    assert isinstance(report.stats, PoolStats)
    assert report.stats.to_json() == calculate_pool_stats(pool, CLOSE).to_json()
    assert report.warf is None

    assert all(isinstance(row, PoolConcentrationEntry) for row in report.by_obligor)
    assert [row.key for row in report.by_obligor] == ["X", "Y", "Z", None]
    assert [row.balance_pct for row in report.by_obligor] == [40.0, 30.0, 20.0, 10.0]
    assert [row.asset_count for row in report.by_obligor] == [2, 1, 1, 1]
    assert report.by_obligor[0].balance.amount == 400.0
    assert [row.key for row in report.by_rating] == ["BB", "B", "CCC", None]

    frame = report.to_pandas()
    assert list(frame.columns) == ["dimension", "key", "balance", "currency", "balance_pct", "asset_count"]
    assert frame["balance_pct"].tolist() == [
        40.0,
        30.0,
        20.0,
        10.0,  # obligor
        60.0,
        30.0,
        10.0,  # industry
        40.0,
        30.0,
        20.0,
        10.0,  # rating
    ]
    assert report.to_arrow().num_rows == len(frame)
    assert report.to_polars().height == len(frame)

    assert PoolReport.from_json(report.to_json()).to_json() == report.to_json()
    assert pickle.loads(pickle.dumps(report)).to_json() == report.to_json()  # noqa: S301


def test_standalone_tranche_prices_the_same_cashflows_inside_a_portfolio() -> None:
    from finstack_quant.portfolio import Portfolio, Position, value_portfolio
    from finstack_quant.valuations.instruments import StructuredCreditTranche

    deal = _clo()
    market = _market()
    note = StructuredCreditTranche.from_deal(deal, "B")
    assert note.id != deal.id
    assert note.tranche_id == "B"
    price = price_instrument(note, market, CLOSE, metrics=["wal", "dv01"])
    standalone = tranche_metrics(deal, "B", market, CLOSE, metrics=["wal", "dv01"])
    # Independently discounted 16 ACT/360 coupons at 7% on USD 30m and
    # par redemption at the call. Unadjusted quarter accruals, NYSE following
    # payments through Jan 3, 2028, continuous 4% ACT/365F from Jan 1, 2024.
    # Both monetary checks allow a cent for summation and currency rounding.
    flows = deal.run_simulation(market, CLOSE).tranches["B"].cashflows
    assert len(flows) == 17
    assert flows[-1] == (datetime.date(2028, 1, 3), usd(30_000_000))
    assert price.value.amount == pytest.approx(33_391_437.904924095, abs=0.01)
    assert price.value.amount < standalone.pv  # The active call shortens the selected note.
    assert price.metrics["wal"] == pytest.approx(standalone.metrics["wal"])
    assert price_instrument(json.loads(note.to_json()), market, CLOSE).value == price.value
    book = Portfolio.builder("NOTE", USD, CLOSE).build().with_position(Position("B", note, -2.0))
    priced = value_portfolio(book, market, metrics=[])
    assert priced.total_value == pytest.approx(-66_782_875.80984819, abs=0.01)
    with pytest.raises(KeyError):
        StructuredCreditTranche.from_deal(deal, "unknown")
