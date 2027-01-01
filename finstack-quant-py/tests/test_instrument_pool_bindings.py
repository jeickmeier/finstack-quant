"""Pools of real instruments through the typed structured-credit bindings.

Covers the ``AssetPool`` instrument-collateral and reserve accessors, the
deterministic simulation diagnostics and the stochastic pricing result with
its draw option cost distribution.
"""

from __future__ import annotations

import datetime
import json
from pathlib import Path
import pickle
import subprocess
import sys

import pytest

from finstack_quant.cashflows.builder import DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AssetPool,
    Bond,
    RevolvingCredit,
    SimulationDiagnostics,
    StandardDealParams,
    StochasticPricingResult,
    StructuredCredit,
    TermLoan,
    Tranche,
    TrancheStructure,
    price_instrument,
)
from tests.test_typed_revolving_credit import (
    AS_OF,
    builder,
    market,
    market_anchored,
    stochastic_spec,
)

MATURITY = datetime.date(2034, 1, 15)


def tranches(senior: float, equity: float) -> TrancheStructure:
    equity_tranche = (
        Tranche
        .builder()
        .id("EQ")
        .attach_pct(0.0)
        .detach_pct(10.0)
        .seniority("equity")
        .balance(Money(equity, Currency("USD")))
        .coupon({"fixed": {"rate": "0"}})
        .maturity(MATURITY)
        .build()
    )
    senior_tranche = (
        Tranche
        .builder()
        .id("A")
        .attach_pct(10.0)
        .detach_pct(100.0)
        .seniority("senior")
        .balance(Money(senior, Currency("USD")))
        .coupon({"fixed": {"rate": "0.05"}})
        .maturity(MATURITY)
        .build()
    )
    return TrancheStructure([equity_tranche, senior_tranche])


def pool_deal(
    revolver: RevolvingCredit, *, reserve: float, destination: str | dict[str, object] = "waterfall"
) -> StructuredCredit:
    pool = (
        AssetPool("POOL-PY", "clo", Currency("USD"))
        .with_instruments(
            bonds=[Bond.example(), Bond.example_floating()],
            term_loans=[TermLoan.example_floating_with_ddtl()],
            revolvers=[revolver],
            call_exercise="first_call",
        )
        .with_reserve(
            Money(reserve, Currency("USD")),
            reserve_account_rate=0.03,
            reserve_target=Money(reserve, Currency("USD")),
            reserve_interest_destination=destination,
        )
    )
    return (
        StructuredCredit
        .builder()
        .id("POOL-DEAL")
        .deal_type("clo")
        .pool(pool)
        .tranches(tranches(48_600_000.0, 5_400_000.0))
        .closing_date(AS_OF)
        .first_payment_date(datetime.date(2024, 4, 15))
        .maturity(MATURITY)
        .frequency("3M")
        .quote_compounding("semi_annual")
        .calendar_id("nyse")
        .discount_curve_id("USD-OIS")
        .prepayment_spec(PrepaymentModelSpec.constant_cpr(0.0))
        .default_spec(DefaultModelSpec.constant_cdr(0.0))
        .recovery_spec(RecoveryModelSpec.constant(0.6, 12))
        .loss_recognition("at_default")
        .loss_allocation("par_preserving")
        .correlation_structure({"structure": "flat", "asset_correlation": 0.20})
        .compute_draw_spread_attribution(True)
        .stochastic_seed(42)
        .build()
    )


def test_pool_accessors_report_the_collateral_and_reserve() -> None:
    pool = (
        AssetPool("POOL-PY", "clo", Currency("USD"))
        .with_instruments(
            bonds=[Bond.example()],
            revolvers=[RevolvingCredit.example()],
            call_exercise={"policy": "refinancing_incentive", "threshold_bp": 50.0},
            put_exercise=" first_put ",
            overrides=[{"id": "US912828XG33", "call": {"policy": "first_call"}}],
        )
        .with_reserve(
            Money(5_000_000.0, "USD"),
            reserve_account_rate=0.02,
            reserve_target=Money(6_000_000.0, "USD"),
            reserve_interest_destination={"kind": "tranche", "tranche_id": "EQ"},
        )
    )
    collateral = pool.instruments
    assert collateral is not None
    assert [b["id"] for b in collateral["bonds"]] == ["US912828XG33"]
    assert [r["id"] for r in collateral["revolvers"]] == ["RCF-USD-3Y"]
    assert collateral["call_exercise"] == {"policy": "refinancing_incentive", "threshold_bp": 50.0}
    assert collateral["put_exercise"] == {"policy": "first_put"}
    assert collateral["overrides"][0]["call"] == {"policy": "first_call"}
    assert pool.reserve_account == Money(5_000_000.0, Currency("USD"))
    assert pool.reserve_account_rate == 0.02
    assert pool.reserve_target == Money(6_000_000.0, Currency("USD"))
    assert pool.reserve_interest_destination == {"kind": "tranche", "tranche_id": "EQ"}
    assert "instruments=2" in repr(pool)
    # The typed pool round-trips with the collateral intact.
    again = AssetPool.from_json(pool.to_json())
    assert again.instruments == collateral
    assert AssetPool("P", "clo", Currency("USD")).instruments is None
    with pytest.raises(ValueError, match="call_exercise"):
        AssetPool("P", "clo", Currency("USD")).with_instruments(call_exercise="not_a_policy")


def test_reinvestment_incentive_put_policy_round_trips_through_the_pool() -> None:
    policy = {"policy": "reinvestment_incentive", "threshold_bp": 75.0}
    pool = AssetPool("POOL-PY", "clo", Currency("USD")).with_instruments(bonds=[Bond.example()], put_exercise=policy)
    collateral = pool.instruments
    assert collateral is not None
    assert collateral["put_exercise"] == policy
    assert AssetPool.from_json(pool.to_json()).instruments["put_exercise"] == policy
    empty_pool = AssetPool("P", "clo", Currency("USD"))
    with pytest.raises(ValueError, match="put_exercise"):
        empty_pool.with_instruments(put_exercise={"policy": "reinvestment_incentive"})
    with pytest.raises(ValueError, match="put_exercise"):
        empty_pool.with_instruments(put_exercise="reinvestment_incentive")


def test_deterministic_pool_prices_and_reports_the_reserve_path() -> None:
    deal = pool_deal(
        RevolvingCredit.example(), reserve=40_000_000.0, destination={"kind": "tranche", "tranche_id": "EQ"}
    )
    ctx = market()
    valuation = price_instrument(deal, ctx, AS_OF, "default")
    assert valuation.value.amount > 0.0

    diagnostics = deal.run_simulation(ctx, AS_OF).diagnostics
    assert isinstance(diagnostics, SimulationDiagnostics)
    # The revolver draws 5M and the delayed-draw loan 15M, all from the reserve.
    assert diagnostics.draws_from_reserve == Money(20_000_000.0, Currency("USD"))
    assert diagnostics.unfunded_draws == Money(0.0, Currency("USD"))
    assert diagnostics.reserve_replenished.amount > 0.0
    path = diagnostics.reserve_balance_path
    assert path
    assert all(isinstance(d, datetime.date) for d, _ in path)
    interest = diagnostics.reserve_interest_paid
    # USD 40m at 3% ACT/360 over the 91-day opening period, before draws.
    assert interest[0][0] == datetime.date(2024, 4, 15)
    assert interest[0][1].amount == pytest.approx(303_333.333_333_333_3, abs=1e-8, rel=0)
    frame = diagnostics.to_pandas()
    assert list(frame.columns)[:3] == ["date", "pool_balance", "pool_factor"]
    assert {"reserve_balance", "reserve_interest", "funding_account"} <= set(frame.columns)
    assert len(frame) == len(diagnostics.periods) == len(path)
    assert frame["reserve_interest"].tolist() == [m.amount for _, m in interest]
    assert list(frame["reserve_balance"]) == pytest.approx([m.amount for _, m in path])
    again = SimulationDiagnostics.from_json(diagnostics.to_json())
    assert again.draws_from_reserve == diagnostics.draws_from_reserve
    restored = pickle.loads(pickle.dumps(diagnostics))  # noqa: S301 - trusted in-process round trip
    assert restored.to_json() == diagnostics.to_json()
    assert "SimulationDiagnostics" in repr(diagnostics)


def test_unfundable_draw_calendar_is_reported_as_a_value_error() -> None:
    deal = pool_deal(RevolvingCredit.example(), reserve=1_000_000.0)
    with pytest.raises(ValueError, match="exceeds the reserve"):
        deal.run_simulation(market(), AS_OF)


def test_stochastic_pool_reports_draws_and_the_option_cost_by_tranche() -> None:
    revolver = builder(stochastic_spec(0.25, market_anchored(), credit=True), credit=True).build()
    deal = pool_deal(revolver, reserve=40_000_000.0)
    ctx = market()
    result = deal.price_stochastic(ctx, AS_OF, num_paths=16, antithetic=True, capture={"paths": {"mode": "all"}})
    ordinary = deal.price_stochastic(ctx, AS_OF, num_paths=16, antithetic=True)
    assert ordinary.capture is None
    assert ordinary.npv == result.npv
    assert ordinary.draw_spread_attribution == result.draw_spread_attribution
    assert isinstance(result, StochasticPricingResult)
    # 16 antithetic estimators simulate 32 mirrored paths.
    assert result.num_paths == 32
    assert result.pricing_mode == {"monte_carlo": {"num_paths": 16, "antithetic": True}}
    # Deterministic 32-path (16 antithetic pairs) Philox4x32-10 weekly OU grid +
    # 2-tranche sequential CLO waterfall regression pin (USD; Record 08 two-tier
    # mandatory-before-discretionary draw priority / Wave 10A-1).
    assert result.npv.currency == Currency("USD")
    assert result.expected_collateral_draws.amount == pytest.approx(45_407_647.58392257, abs=1e-6, rel=0)
    assert result.unfunded_draw_path_fraction == pytest.approx(0.4375, abs=1e-12, rel=0)
    assert result.draw_spread_attribution is not None
    assert result.draw_spread_attribution.amount == pytest.approx(-682_442.2227253229, abs=1e-6, rel=0)
    assert result.npv.amount == pytest.approx(54_372_072.877060376, abs=1e-6, rel=0)
    assert result.pv_confidence_interval[0] <= result.npv.amount <= result.pv_confidence_interval[1]
    assert 0.0 < result.es_confidence < 1.0
    assert result.dirty_price is not None
    assert result.dirty_price > 0.0
    assert result.expected_loss.amount >= 0.0
    assert result.unexpected_loss.amount >= 0.0
    assert result.expected_shortfall.amount >= 0.0

    # Check the tranche results, table, and captured path distribution against fixed USD references.
    tranche_costs = [Money.from_json(json.dumps(t["draw_spread_attribution"])) for t in result.tranche_results]
    tranche_npvs = [Money.from_json(json.dumps(t["npv"])) for t in result.tranche_results]
    assert [m.amount for m in tranche_npvs] == pytest.approx(
        [1_770_546.8660405613, 52_601_526.01101982], abs=1e-6, rel=0
    )
    assert [m.amount for m in tranche_costs] == pytest.approx([-682_442.2227253229, 0.0], abs=1e-6, rel=0)
    assert sum(m.amount for m in tranche_npvs) == pytest.approx(result.npv.amount, rel=1e-12)
    assert sum(m.amount for m in tranche_costs) == pytest.approx(result.draw_spread_attribution.amount, rel=1e-12)

    frame = result.to_pandas()
    assert list(frame["tranche_id"]) == ["EQ", "A"]
    assert frame["draw_spread_attribution"].tolist() == pytest.approx([-682_442.2227253229, 0.0], abs=1e-6, rel=0)
    assert result.capture is not None
    assert result.capture.error is None
    paths = result.capture.paths
    assert paths is not None
    assert paths.is_complete()
    distribution = paths.outcomes_table().to_pandas()
    assert list(distribution["path_id"]) == list(range(32))
    costs = list(distribution["draw_spread_attribution"])
    assert costs[:3] == pytest.approx([-454_492.4678809212, -888_040.712573248, -449_198.42260557413], abs=1e-6, rel=0)
    assert costs[-1] == pytest.approx(-1_772_767.6439675307, abs=1e-6, rel=0)
    assert distribution["draw_spread_attribution"].mean() == pytest.approx(
        result.draw_spread_attribution.amount, rel=1e-12
    )
    assert distribution["pv"].mean() == pytest.approx(result.npv.amount, rel=1e-12)
    assert result.to_arrow().num_rows == 2
    assert result.to_polars().height == 2

    again = StochasticPricingResult.from_json(result.to_json())
    assert again.draw_spread_attribution == result.draw_spread_attribution
    restored = pickle.loads(pickle.dumps(result))  # noqa: S301 - trusted in-process round trip
    assert restored.npv == result.npv
    assert "StochasticPricingResult" in repr(result)
    for num_paths in (0, 1):
        with pytest.raises(ValueError, match="at least 2 independent estimators"):
            deal.price_stochastic(ctx, AS_OF, num_paths=num_paths, antithetic=True)


def test_reinvestment_period_round_trips_but_is_rejected_for_instrument_collateral() -> None:
    period = {
        "end": "2028-01-15",
        "is_active": True,
        "criteria": {"max_price_pct": 100.0, "min_yield": 0.0},
        "amortizing_tranches": ["A"],
        "assumptions": None,
    }
    pool = (
        AssetPool("POOL-PY", "clo", Currency("USD"))
        .with_instruments(bonds=[Bond.example()])
        .with_reinvestment_period(period)
    )
    assert pool.reinvestment_period == period
    assert AssetPool.from_json(pool.to_json()).reinvestment_period == period
    assert AssetPool("P", "clo", Currency("USD")).reinvestment_period is None
    # Recycled principal cannot be placed into schedule-driven instruments, so
    # the deal is rejected before it is simulated.
    with pytest.raises(ValueError, match="reinvestment_period is not supported for instrument collateral"):
        StructuredCredit.new_standard(
            "clo",
            StandardDealParams(
                id="POOL-DEAL",
                pool=pool,
                tranches=tranches(48_600_000.0, 5_400_000.0),
                closing_date=AS_OF,
                maturity=MATURITY,
                discount_curve_id="USD-OIS",
            ),
        )
    with pytest.raises(ValueError, match="reinvestment_period"):
        AssetPool("P", "clo", Currency("USD")).with_reinvestment_period({"end": "2028-01-15"})


@pytest.mark.parametrize("empty", [False, True])
def test_diagnostics_dataframe_preserves_join_order_values_and_empty_dtypes(empty: bool) -> None:
    import pandas as pd

    def money(amount: float, currency: str = "USD") -> dict[str, str]:
        return {"amount": str(amount), "currency": currency}

    # Rust's record of a period that moved no waterfall cash.
    no_waterfall = {
        "total_available": money(0.0),
        "tier_allocations": [],
        "payment_records": [],
        "coverage_tests": [],
        "diverted_amounts": [],
        "diverted_cash": money(0.0),
        "remaining_cash": money(0.0),
        "had_diversions": False,
        "remaining_interest": money(0.0),
        "remaining_principal": money(0.0),
        "principal_used_for_interest": money(0.0),
        "recovery_proceeds": money(0.0),
    }
    values = {
        "pool_factor": 0.8,
        "interest_collections": 2.0,
        "principal_collections": 3.0,
        "defaults": 4.0,
        "recoveries": 5.0,
        "reinvested_par": 6.0,
        "fees_paid": 7.0,
        "reserve_balance": 8.0,
        "spread_account": 9.0,
        "funding_account": 10.0,
        "delinquent_balance": 11.0,
        "servicer_advances_outstanding": 12.0,
        "excess_spread": 0.02,
    }
    # Averages are nullable: this period's floating population is empty.
    averages = {"wac": 0.06, "weighted_avg_spread_bp": None, "warf": 250.0}
    scalars = {"pool_factor", "excess_spread"}
    dates = [] if empty else ["2024-02-15", "2024-01-15", "2024-02-15", "2024-03-15"]
    balances = [] if empty else [101.0, 102.0, 103.0, 104.0]
    periods = []
    for date, balance in zip(dates, balances, strict=True):
        period = {key: value if key in scalars else money(value) for key, value in values.items()}
        periods.append({
            "payment_date": date,
            "pool_balance": money(balance),
            "coverage_tests": [],
            "waterfall": {**no_waterfall, "payment_date": date},
            "non_waterfall_payments": [],
            "credit_enhancement": [],
            **averages,
            **period,
        })
    diagnostics = SimulationDiagnostics.from_json(
        json.dumps({
            "periods": periods,
            "reserve_balance_path": [],
            "reserve_interest_paid": [
                ["2024-02-15", money(21.0, "EUR")],
                ["2024-01-15", money(22.0)],
                ["2024-02-15", money(999.0)],
                ["2030-01-01", money(888.0)],
            ],
            "draws_from_reserve": money(0.0),
            "draws_from_principal": money(0.0),
            "unfunded_draws": money(0.0),
            "reserve_replenished": money(0.0),
            "early_amortization_date": None,
            "tranche_draws": [],
            "first_breaches": [],
        })
    )
    expected = {"date": pd.Series(dates, dtype="string[python]"), "pool_balance": pd.Series(balances, dtype="float64")}
    for key, value in values.items():
        expected[key] = pd.Series([value] * len(dates), dtype="float64")
    for key, value in averages.items():
        dtype = "Float64" if value is None and dates else "float64"
        expected[key] = pd.Series([value] * len(dates), dtype=dtype)
    expected["reserve_interest"] = pd.Series([] if empty else [21.0, 22.0, 21.0, 0.0], dtype="float64")
    columns = [
        "date",
        "pool_balance",
        "pool_factor",
        "wac",
        "weighted_avg_spread_bp",
        "warf",
        "interest_collections",
        "principal_collections",
        "defaults",
        "recoveries",
        "reinvested_par",
        "fees_paid",
        "reserve_balance",
        "reserve_interest",
        "spread_account",
        "funding_account",
        "delinquent_balance",
        "servicer_advances_outstanding",
        "excess_spread",
    ]
    pd.testing.assert_frame_equal(
        diagnostics.to_pandas(), pd.DataFrame(expected, columns=pd.Index(columns, dtype=object))
    )


@pytest.mark.parametrize("empty", [False, True])
def test_diagnostics_dataframe_without_pyarrow(empty: bool) -> None:
    code = """
import runpy
import sys

# Block PyArrow before pandas is imported, as in a base installation.
sys.modules["pyarrow"] = None
tests = runpy.run_path(sys.argv[1])
tests["test_diagnostics_dataframe_preserves_join_order_values_and_empty_dtypes"](sys.argv[2] == "True")
assert sys.modules["pyarrow"] is None
"""
    result = subprocess.run(  # noqa: S603 - fixed interpreter and repository-owned test file.
        [sys.executable, "-c", code, str(Path(__file__).resolve()), str(empty)],
        cwd=Path(__file__).resolve().parent.parent,
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 0, result.stdout + result.stderr
