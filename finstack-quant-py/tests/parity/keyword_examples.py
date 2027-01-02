"""Supply concrete inputs where public examples omit a registered keyword.

The recorder in test_keyword_calls rewrites positional arguments to keywords,
checks rejection of a typo and only credits a successful call. Keep domain
fixtures local so focused runs don't construct unrelated pricing inputs.
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

from tests.pickle_statement_fixtures import statement_pickle_values
from tests.pickle_value_fixtures import EXTRA_PICKLE_FACTORIES

if TYPE_CHECKING:
    from tests.parity.test_keyword_calls import _Calls


def additional_examples(calls: _Calls) -> None:
    module = calls.module
    if fixture := _FIXTURES.get(module.removeprefix("finstack_quant.")):
        fixture(calls)
    for cls, make in EXTRA_PICKLE_FACTORIES.items():
        if cls.__module__ == module and calls.pending.get(getattr(cls, "from_json", None)):
            calls.restore(make())
    if module == "finstack_quant.statements_analytics":
        for value in statement_pickle_values():
            calls.restore(value)


def _analytics(calls: _Calls) -> None:
    from tests.test_analytics_parity import _build_performance, _fixture

    fixture = _fixture()
    perf = _build_performance(fixture)
    import pandas as pd

    from finstack_quant.analytics import Performance

    # Symmetric, heavy-tailed sample for a monotone Cornish-Fisher quantile curve.
    returns = pd.DataFrame({"asset": [0.02, -0.02] + [0.0] * 6}, index=pd.date_range("2025-01-02", periods=8))
    tail = Performance.from_returns(returns, initial_date="2025-01-01", frequency="daily")
    calls(tail.cornish_fisher_var, 0.95)
    calls(tail.modified_sharpe, 0.0, 0.95)
    result = calls(perf.cagr, day_count="act_365f")
    assert list(result.index) == ["TARGET", "BENCH"]
    args = {
        "annualize": True,
        "risk_free_rate": 0.0,
        "mar": 0.0,
        "confidence": 0.95,
        "threshold": 0.0,
        "n": 2,
        "ticker_idx": 0,
        "ticker": "TARGET",
        "window": 5,
        "frequency": "monthly",
        "rf": [0.0] * len(perf.get_dates()),
        "omega_threshold": 0.0,
    }
    for name, fields in calls.missing().items():
        owner, _, method = name.partition(".")
        if owner == "Performance" and not method.startswith("reset_"):
            calls(getattr(perf, method), **{k: args[k] for k in fields if k in args})
    factors = fixture["factors"]
    multi = perf.multi_factor_greeks(0, factors, risk_free_rate=0.0)
    for method in _TABLES:
        calls(getattr(multi, method), factor_names=[f"f{i}" for i in range(len(multi.betas))])
    calls(_build_performance(fixture).reset_bench_ticker, "TARGET")
    calls(_build_performance(fixture).reset_date_range, perf.get_dates()[0], perf.get_dates()[-1])


def _attribution(calls: _Calls) -> None:
    from tests.test_attribution_entry import AS_OF_T0, AS_OF_T1, CLOSING_KNOTS, _bond_json, _market

    from finstack_quant import attribution as attr

    m0, m1 = _market(AS_OF_T0), _market(AS_OF_T1, CLOSING_KNOTS)
    inputs = attr.AttributionInputs(market_t0=m0, market_t1=m1, as_of_t0=AS_OF_T0, as_of_t1=AS_OF_T1, method="parallel")
    bond = _bond_json()
    pnl = calls(attr.attribute_pnl, bond, inputs)
    calls(attr.pnl_bridge, bond, m0, m1, AS_OF_T0, AS_OF_T1, "USD")
    calls(attr.attribute_pnl_envelope, attr.AttributionEnvelope(bond, inputs))
    calls(pnl.pct_of_total, pnl.total_pnl)
    calls(pnl.residual_within_tolerance, 1.0, 0.01)
    calls(pnl.explain, False)


def _instruments(calls: _Calls) -> None:
    import ast

    from tests import test_cashflows_wasm_parity as cf
    from tests.models.credit_snapshots import FACTOR_TABLE
    from tests.test_typed_structured_credit_surface import CLOSE, _clo, _market

    from finstack_quant.core.money import Money
    from finstack_quant.margin import CsaSpec, OtcMarginSpec
    from finstack_quant.models.credit import RatingFactorTable
    from finstack_quant.models.volatility import SabrParameters
    from finstack_quant.valuations import instruments as ins

    usd = Money(100.0, "USD")
    trigger = {"trigger_level": 1.10, "consequence": "divert_cash_flow"}
    terms = {
        "return_floor": {
            "kind": {"moic": 1.25},
            "issue_price": "par",
            "window": "full",
        },
        "soft_call_trigger": {"observation_days": 30, "required_days_above": 20, "threshold_pct": 130.0},
        "resolved_settlement": {
            "cash": usd,
            "delivery_date": "2025-01-20",
            "exercise_date": "2025-01-16",
            "recovery_basis": usd,
            "shares": 10.0,
        },
        "overnight_coupon": {"compounding": "simple_average"},
        "fees": {
            "trustee_fee": usd,
            "senior_mgmt_fee_bp": 10.0,
            "subordinated_mgmt_fee_bp": 5.0,
            "servicing_fee_bp": 4.0,
        },
        "waterfall_rules": {},
        "market_conditions": {"refi_rate": 0.04},
        "stochastic_prepay_spec": {"model": "deterministic", "cpr": 0.05, "curve": "constant"},
        "stochastic_default_spec": {"model": "deterministic", "cdr": 0.01, "curve": "constant"},
        "stochastic_recovery_spec": {"type": "constant", "rate": 0.4},
        "correlation_structure": {"structure": "flat", "asset_correlation": 0.2},
        "delinquency": {"roll_rates": [0.1] * 3, "cure_rates": [0.2] * 3},
        "card": {"charge_off_rate": 0.03, "monthly_payment_rate": 0.1, "portfolio_yield": 0.15},
        "tranche_readvance": {"tranche_id": "A", "commitment": usd},
        "upfront_fee": {"fraction_of_commitment": 0.02},
        "ddtl": {
            "availability_start": "2025-01-01",
            "availability_end": "2025-12-31",
            "commitment": usd,
            "commitment_fee_bp": "20",
            "commitment_steps": [],
            "draws": [],
            "fee_base": "undrawn",
            "usage_fee_bp": "10",
        },
        "covenants": {"cash_sweeps": [], "draw_stop_dates": [], "margin_steps": [], "pik_toggles": []},
        "oid_eir": {"integral_fees": []},
        "call_schedule": {"calls": []},
        "sabr_params": SabrParameters(0.2, 1.0, 0.3, -0.2),
        "margin_spec": OtcMarginSpec.bilateral_simm(CsaSpec.usd_regulatory("USD-OIS")),
        "doc_clause": "cr14",
        "calendar_id": "nyse",
        "base_calendar_id": "nyse",
        "quote_calendar_id": "nyse",
        "fixing_calendar_id": "nyse",
        "repo_curve_id": "USD-REPO",
        "credit_curve_id": "ACME-HZ",
        "div_yield_id": "DIV",
        "index_id": "USD-SOFR",
        "floor_vol_surface_id": "FLOOR",
        "observed_fixing": 0.03,
        "quoted_spot": 1.10,
        "upfront": ("2025-01-16", usd),
        "exercise_dates": ["2026-01-15"],
        "liquidation_price_pct": 95.0,
        "payment_priority": 1,
        "strike_index_factor": 1.0,
        "num_constituents": 125,
        "settlement_days": 2,
        "coupon_bp": 100,
        "business_day_convention": "following",
        "fixing_business_day_convention": "following",
        "cleanup_call_decimal": 0.1,
        "loss_recognition": "at_default",
        "loss_allocation": "write_down",
        "principal_covers_senior_interest": True,
        "coverage_rules": ins.CoverageRules(),
        "call_assumption": ins.CallAssumption("2027-01-15", 101.0),
        "frequency": "3M",
        "day_count": "act_360",
        "current_balance": usd,
        "deferred_interest": usd,
        "pik_enabled": True,
        "non_deferrable": False,
        "rating": "BBB",
        "oc_trigger": trigger,
        "ic_trigger": trigger,
        "stochastic_seed": 42,
    }
    # Start each setter with a fresh receiver. Reuse the typed getter where
    # available and supply actual optional terms for non-nullable setters.
    samples = {}
    for name, fields in calls.missing().items():
        builder, _, setter = name.partition(".")
        if not builder.endswith("Builder") or fields != ["value"]:
            continue
        cls = getattr(ins, builder.removesuffix("Builder"))
        if cls not in samples:
            samples[cls] = cls.example() if hasattr(cls, "example") else None
        value = getattr(samples[cls], setter, None)
        if value is None:
            annotation = ast.unparse(calls.declarations[name]["value"].annotation)
            if "None" not in annotation:
                if setter in terms:
                    value = terms[setter]
                elif annotation.split(" | ")[0] in calls.samples:
                    value = calls.samples[annotation.split(" | ")[0]]
                elif setter.endswith("_date"):
                    value = "2025-01-16"
                else:
                    continue
        calls(getattr(cls.builder(), setter), value)
    calls(ins.CapFloor.builder().premium, "2025-01-16", usd)
    calls(ins.EquityOption.builder().exercise, "2025-01-16", 100.0, "2025-01-18", True)
    deal = _clo()
    calls(deal.pool.with_rating_factor_table, RatingFactorTable.from_json(FACTOR_TABLE))
    run = deal.run_simulation(_market(), CLOSE)
    calls.restore(run.diagnostics)
    calls.restore(run.tranches["A"])
    calls(deal.equity_metrics, "E", _market(), CLOSE, 100.0)
    calls(deal.pool.weighted_avg_maturity, CLOSE)
    calls(deal.pool.assets_by_obligor, "O1")
    calls(deal.pool.assets_by_industry, "healthcare")
    from tests import test_structured_credit_bindings as sc, test_valuations_rates_builders as rates

    from finstack_quant.core.market_data import FxPairConvention

    args = (sc._valid_deal_json(), "CLONOTES-A", sc._market(), "2024-01-01")
    metrics = calls(ins.tranche_metrics, *args)
    calls(ins.tranche_oas, *args, metrics.clean_price_pct, sc._DETERMINISTIC_OAS_CONFIG)
    calls(
        ins.tranche_breakeven_cdr,
        *args,
        {
            "loss_threshold": {"amount": "1.0", "currency": "USD"},
            "min_cdr": 0.0,
            "max_cdr": 0.5,
            "tolerance": 1e-4,
            "max_iterations": 50,
        },
    )
    calls(ins.tranche_scenario_table, *args, {"cprs": [0.10], "cdrs": [0.02], "severities": [0.40]})
    calls(ins.Swaption.example().forward_swap_rate, rates._market(), rates.AS_OF)
    calls(ins.FxForward.example().with_forward_points, 1.1, 0.0025)
    calls(ins.FxForward.example().with_forward_pips, 1.1, 25.0, FxPairConvention("EUR", "USD", 0.0001))
    future = ins.ListedFutureTerms(2, 1000, "USD", 112.25, "2025-09-19", "2025-09-30", "short")
    calls(future.with_contracts, 5.0)
    calls(future.with_settlement, {"type": "cash"})
    from tests import (
        test_convertible_spot_ladder as cv,
        test_typed_asset_backed_facility as abf,
        test_typed_revolving_credit as rev,
        test_valuations_credit_equity_fx as fx,
    )

    from finstack_quant.core.dates import build_periods
    from finstack_quant.models import credit

    calls(abf._facility().facility_irr, abf._market(), abf.CLOSE)
    calls(ins.RevolvingCredit.example().raw_cashflow_schedule, rev.market(), rev.AS_OF)
    calls(cv._bond().parity, cv._market(100.0))
    calls(cv._bond().conversion_premium, cv._market(100.0), 1100.0)
    calls(cv._bond().greeks, cv._market(100.0), cv.AS_OF)
    calls(ins.FxForward.example().market_forward_rate, fx._fx_market(), "2025-01-15")
    from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext

    day = "2025-01-15"
    cds_market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
        .insert(HazardCurve.flat("CORP-HAZARD", day, 0.02, 0.4, "act_365f"))
    )
    calls(ins.CdsIndex.example().to_builder().settlement, {"as_of": day, "events": [], "earned": []}).build()
    cds_option = ins.CdsOption.example()
    calls(cds_option.to_builder().outcome, {"status": "expired"}).build()
    calls(cds_option.implied_vol, cds_market, day, Money(175_000, "USD"), Money(0.01, "USD"), 0.30)
    equity_opt, equity_market, equity_day = ins.EquityOption.example(), fx._equity_market(), "2024-01-15"
    calls(
        equity_opt.implied_vol,
        equity_market,
        equity_day,
        ins.price_instrument(equity_opt, equity_market, equity_day).price,
        {"max_vol": 5.0, "vol_tol": 1e-12, "price_abs_tol": 1e-8, "price_rel_tol": 1e-10, "max_iterations": 100},
    )
    fx_opt = ins.FxOption.example().to_builder().expiry("2026-01-15").build()
    fx_market, fx_day = fx._fx_market(), "2025-01-15"
    calls(
        fx_opt.implied_vol,
        fx_market,
        fx_day,
        ins.price_instrument(fx_opt, fx_market, fx_day).price,
        {"max_vol": 5.0, "vol_tol": 1e-12, "price_abs_tol": 1e-8, "price_rel_tol": 1e-10, "max_iterations": 100},
    )
    calls(ins.EquityOption.example().option_market_params, fx._equity_market(), "2024-01-15")

    def config() -> Any:
        return ins.MertonMcConfig(
            credit.MertonModel(
                100.0,
                0.25,
                60.0,
                0.04,
                0.0,
                credit.MertonBarrierType.terminal(),
                credit.AssetDynamics.geometric_brownian(),
            ),
            0.4,
            12,
        )

    calls(config().benchmark_pik_schedule, ins.PikSchedule.uniform(ins.PikMode.cash()))
    calls(config().recovery_rate, 0.35)
    calls(config().steps_per_year, 12)
    calls(config().endogenous_hazard, credit.EndogenousHazardSpec.tabular([2.0], [0.01]))
    calls(config().dynamic_recovery, credit.DynamicRecoverySpec.constant(0.4))
    calls(config().toggle_model, credit.ToggleExerciseModel.threshold("leverage", 0.8, "above"))
    calls(
        config().calibration,
        ins.MertonMcCalibrationSpec(
            {"z_spread": 0.03}, "asset_vol", low_paths=500, max_iterations=40, tolerance_pv=0.05
        ),
    )
    calls(config().calibration_validation_tolerance_pv, 0.1)
    calls(config().effective_spread_bracket, -0.1, 1.0)
    calls(config().cashflow_dfs, [(0.0, 1.0), (1.0, 0.96), (5.0, 0.8)])
    from finstack_quant.core.market_data import ForwardCurve

    bond_as_of = "2024-06-30"
    bond_ex = (
        ins.Bond
        .example()
        .to_builder()
        .instrument_pricing_overrides({
            "model_config": {"asw_forward_curve_id": "USD-SOFR-3M", "asw_index_id": "USD-SOFR-3M"}
        })
        .build()
    )
    bond_mkt = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-TREASURY", bond_as_of, 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-OIS", bond_as_of, 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", bond_as_of, 0.041, "act_365f"))
    )
    asw_spec = calls(
        ins.AswSwapLegSpec,
        swap_discount_curve_id="USD-OIS",
        float_forward_curve_id="USD-SOFR-3M",
        float_index_id="USD-SOFR-3M",
        float_spread_bp=0.0,
    )
    calls.restore(asw_spec)
    calls(ins.asw_par_with_spec, bond_ex, bond_mkt, bond_as_of, 1_000_000.0, asw_spec)
    calls(ins.asw_market_with_spec, bond_ex, bond_mkt, bond_as_of, 980_000.0, asw_spec)
    calls(ins.asw_par_at_price_with_forward, bond_ex, bond_mkt, bond_as_of, "USD-SOFR-3M", 0.0, 990_000.0)
    calls(ins.asw_par_with_forward, bond_ex, bond_mkt, bond_as_of, "USD-SOFR-3M", 0.0, 1_000_000.0, None)
    yrisk = calls(ins.bond_yield_risk, bond_ex, bond_mkt, bond_as_of, "street")
    calls.restore(yrisk)
    calls(ins.horizon_constant_yield_value, bond_ex, bond_mkt, "2025-06-30", yrisk.yield_rate, "street")
    calls(ins.moic_with_issue_basis, bond_ex, bond_mkt, "2024-01-15", "par", None)
    calls(ins.moic_to_worst_with_issue_basis, bond_ex, bond_mkt, "2024-01-15", "par", None)
    sample_flows = [("2024-07-15", Money(21250.0, "USD")), ("2025-01-15", Money(1_021_250.0, "USD"))]
    calls(ins.price_from_moosmuller_ytm, bond_ex, sample_flows, "2024-01-15", 0.0425)
    bond_issue_mkt = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-TREASURY", "2024-01-15", 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-OIS", "2024-01-15", 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", "2024-01-15", 0.04, "act_365f"))
    )
    calls(ins.price_from_i_spread_on_path, bond_ex, bond_issue_mkt, "2024-01-15", sample_flows, "2025-01-15", 0.01)
    calls(ins.resolve_settlement_date_strict, 1, "usny", "following", "2024-01-15", "2024-06-28")
    calls(calls.samples["InstrumentCashflowEnvelope"].native_pv_by_period, build_periods("2025Q1..Q2"))
    calls.restore(calls.samples["BondBreakevenLadder"].rows[0])
    floating = sc._valid_deal_json()
    floating["instrument"]["spec"]["tranches"]["tranches"][0]["coupon"] = {
        "floating": {
            "index_id": "SOFR-3M",
            "forward_curve_id": "SOFR-3M",
            "spread_bp": "150",
            "gearing": "1",
            "gearing_includes_spread": True,
            "compounding": "simple",
            "reset_lag_days": 2,
            "fixing_calendar_id": "usny",
        }
    }
    calls(ins.tranche_discount_margin, floating, "CLONOTES-A", sc._market(), "2024-01-01", 100.0)
    import json
    from pathlib import Path

    rates_market = MarketContext.from_json(
        (Path(__file__).parents[3] / "finstack-quant/valuations/tests/instruments/pricing-market.json").read_text()
    )
    iv_controls = {
        "max_vol": 5.0,
        "vol_tol": 1e-12,
        "price_abs_tol": 1e-8,
        "price_rel_tol": 1e-10,
        "max_iterations": 100,
    }
    caplet_doc = json.loads(ins.CapFloor.example().to_json())
    caplet_doc["instrument"]["spec"].update(rate_option_type="caplet", start_date="2024-06-28", maturity="2024-09-28")
    caplet = ins.CapFloor.from_json(json.dumps(caplet_doc))
    calls(
        caplet.implied_vol,
        rates_market,
        "2023-12-28",
        ins.price_instrument(caplet, rates_market, "2023-12-28").value,
        iv_controls,
    )
    swaption = ins.Swaption.example()
    calls(
        swaption.implied_vol,
        rates_market,
        "2023-12-28",
        ins.price_instrument(swaption, rates_market, "2023-12-28").value,
        iv_controls,
    )
    from finstack_quant.cashflows.builder import CashFlowMeta, CashFlowSchedule

    loan = ins.TermLoan.example()
    empty_schedule = CashFlowSchedule.from_flows([], None, CashFlowMeta.from_json('{"representation": "projected"}'))
    calls(loan.oid_schedule, empty_schedule)
    calls(loan.prepayment_price, empty_schedule, rates_market, "2025-01-15", "ordinary")
    calls(loan.evaluate_ytw, cf.bond(), rates_market, "2025-01-15", Money(1_000_000.0, "USD"))
    rc = ins.RevolvingCredit.example()
    rc_oid = rc.oid_schedule()
    calls(rc_oid.roll, Money(100_000.0, "USD"), "2025-01-01", "2025-04-01")
    calls(rc.weighted_average_cost_over_horizon, rev.market(), rev.AS_OF, "2026-01-15")
    calls(rc.facility_fee_bp_at, rev.AS_OF)
    calls(rc.lc_fee_bp_at, rev.AS_OF)
    calls(rc.lc_outstanding_at, rev.AS_OF)

    mbs = ins.AgencyMbsPassthrough.example()
    mbs_day = "2024-01-15"
    mbs_mkt = MarketContext().insert(DiscountCurve.flat(mbs.discount_curve_id, mbs_day, 0.04, "act_365f"))
    mbs_price = ins.price_instrument(mbs, mbs_mkt, mbs_day).price
    mbs_ctrl = {
        "bracket": (-0.05, 0.20),
        "spread_tolerance": 1e-8,
        "max_iterations": 100,
        "price_residual_tolerance": 1e-2,
    }
    calls(mbs.frozen_strip_z_spread, mbs_price, mbs_mkt, mbs_day, mbs_ctrl)
    calls(mbs.frozen_strip_z_spread_from_clean, 100.0, mbs_mkt, mbs_day, mbs_ctrl)
    calls(ins.AgencyTba.example().physical_exchange, "buy")
    roll = ins.DollarRoll.example()
    roll_mkt = MarketContext().insert(DiscountCurve.flat(roll.discount_curve_id, day, 0.04, "act_365f"))
    calls(roll.surviving_face_financing_rate, roll_mkt, roll.discount_curve_id)

    cb, cb_mkt = cv._bond(), cv._market(100.0)
    calls(cb.parity_as_of, cb_mkt, cv.AS_OF)
    calls(cb.conversion_premium_as_of, cb_mkt, 1100.0, cv.AS_OF)
    calls(cb.crr_domain_lower_bound, cb_mkt, cv.AS_OF, "tree")
    calls(cb.calculate_accrued_interest_with_ex_dates, cb_mkt, cv.AS_OF, None)
    cb_px = ins.price_instrument(cb, cb_mkt, cv.AS_OF).price
    cb_quoted = (
        cb
        .to_builder()
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": cb_px / cb.notional.amount * 100.0}})
        .build()
    )
    calls(
        cb_quoted.implied_vol_with_controls,
        cb_mkt,
        cv.AS_OF,
        {"lower": 0.05, "upper": 1.5, "solver_tol": 1e-6, "max_iters": 100, "residual_tol": 1e-1},
        "tree",
    )
    calls(
        cb_quoted.implied_hazard_spread,
        cb_mkt,
        cv.AS_OF,
        {"lower_shift": -0.02, "upper_shift": 0.5, "solver_tol": 1e-6, "max_iters": 100, "residual_tol": 1e-1},
        "tree",
    )

    eq = ins.Equity.example()
    eq_mkt = (
        MarketContext()
        .insert(DiscountCurve.flat(eq.discount_curve_id, day, 0.04, "act_365f"))
        .insert_price(eq.spot_id or eq.ticker, 100.0, "USD")
        .insert_price(eq.div_yield_id or "AAPL-DIV", 0.01)
    )
    calls(eq.forward_price_per_share, eq_mkt, day, "2026-01-15")

    ilb = (
        ins.InflationLinkedBond
        .example()
        .to_builder()
        .instrument_pricing_overrides({"market_quotes": {"quoted_clean_price_pct": 100.0}})
        .build()
    )
    ilb_ctrl = {
        "lower_bound": -0.2,
        "upper_bound": 0.5,
        "yield_tolerance": 1e-10,
        "price_residual_tolerance": 1e-4,
        "max_iterations": 100,
    }
    calls(ilb.real_yield_with_convention, 100.0, day, "street", ilb_ctrl)
    calls(ilb.real_duration_with_convention, day, "street", ilb_ctrl)
    nom_bond = ins.Bond.example()
    ilb_mkt = (
        MarketContext()
        .insert(DiscountCurve.flat(ilb.discount_curve_id, day, 0.04, "act_365f"))
        .insert(DiscountCurve.flat(nom_bond.discount_curve_id, day, 0.04, "act_365f"))
    )
    calls(ilb.breakeven_inflation_vs_bond, nom_bond, 100.0, ilb_mkt, day)


_TABLES = ("to_arrow", "to_pandas", "to_polars", "to_pyarrow")


def _cashflows(calls: _Calls) -> None:
    from datetime import date
    import json

    from tests import test_cashflows_wasm_parity as cf

    from finstack_quant.cashflows import builder as b
    from finstack_quant.cashflows.aggregation import aggregate_by_period

    switch = date(2026, 1, 15)
    if calls.module.endswith(".aggregation"):
        flows = aggregate_by_period([(cf.ISSUE, cf.usd(100))], cf.periods())
        calls(flows.get_amount, "2025Q1", "USD")
        return
    schedule = cf.bond()
    if calls.module.endswith(".cashflow"):
        coupon = schedule.coupons()[0]
        accrual = coupon.accrual
        calls(accrual.with_coupon_period, accrual)
        calls(coupon.with_accrual, accrual)
        return
    amort = b.AmortizationSpec.linear_to(cf.usd(400_000))
    calls(b.Notional, cf.usd(1_000_000), cf.ISSUE, amort)
    calls(cf.builder().amortization, amort)
    calls(cf.builder().prepayment_application_order, "forward_order")
    calls(
        cf.builder().add_principal_event,
        {
            "date": "2025-10-15",
            "payment_date": "2025-10-17",
            "delta": cf.usd(-100_000),
            "cash": cf.usd(100_000),
            "kind": "amortization",
        },
    )
    calls(cf.builder().fee, b.FeeSpec.fixed(switch, cf.usd(500)))
    calls(cf.builder().floating_cf, cf.floating())
    stepped = {k: v for k, v in cf.FIXED_SPEC.items() if k != "rate"}
    stepped.update(initial_rate="0.05", step_schedule=[["2026-01-15", "0.07"]])
    calls(cf.builder().step_up_cf, b.StepUpCouponSpec.from_json(json.dumps(stepped)))
    calls(cf.builder().add_fixed_window, cf.ISSUE, cf.MATURITY, cf.fixed())
    calls(cf.builder().add_floating_window, cf.ISSUE, cf.MATURITY, cf.floating())
    calls(cf.builder().add_payment_window, cf.ISSUE, cf.MATURITY, b.CouponType.PIK)
    calls(cf.builder().payment_splits_until, [(switch, b.CouponType.PIK)])
    calls(cf.builder().fixed_to_float, switch, cf.fixed(), cf.floating())
    calls(cf.builder().float_margin_steps, [(switch, "250")], cf.floating())
    calls(cf.builder().fixed_cf(cf.fixed()).build, cf.market(), cf.ISSUE)
    calls(schedule.calendar_year_ladder)
    calls(schedule.get_settlements, cf.ISSUE, True)
    recovery = b.RecoveryModelSpec.constant(rate=0.4, lag_months=6)
    calls(recovery.get_rate, 1)
    calls(recovery.get_severity, 1)
    calls(b.DefaultModelSpec.sda_age(1.5).mdr, 6, None)
    calls(b.PrepaymentModelSpec.psa(1.5).smm, 6)
    for method in _TABLES:
        calls(getattr(schedule, method), True)


def _core(calls: _Calls) -> None:
    from tests import test_core_wasm_parity as core

    from finstack_quant.core import rating_scales
    from finstack_quant.core.dates import Schedule
    from finstack_quant.core.market_data import CreditIndexData, CreditIndexState, MarketContext
    from finstack_quant.core.money import Money
    from finstack_quant.core.table import LabeledSeries

    domain = calls.module.rsplit(".", 1)[-1]
    if domain == "config":
        calls(core._config().with_ingest_scale, "USD", 2)
        calls(core._config().with_rounding_mode, "bankers")
        calls(core._config().patch_extension, "core.example.v1", {"flag": False})
    elif domain == "rating_scales":
        registry = calls(rating_scales.registry_from_config, core._registry_config())
        calls(registry.is_known_rating_scale, "sp")
        calls(registry.entry, "sp")
    elif domain == "money":
        cash = Money(100, "USD")
        calls(cash.convert_at_rate, "EUR", "0.90")
        calls(cash.convert_at_rate_f64, "EUR", 0.9)
    elif domain == "table":
        calls(LabeledSeries(["A"], [1.0]).get, "A", None)
    elif domain == "types":
        calls(core._attributes().contains_meta_key, "sector")
        calls(core._attributes().get_meta, "sector")
    elif domain == "dates":
        calls(Schedule.builder("2025-01-01", "2026-01-01").payment_lag_days, 2)
        calls(Schedule.builder("2025-01-01", "2026-01-01").fixing_lag_business_days, 2)
    elif domain == "market_data":
        from tests.test_core_forward_period import _curve

        from finstack_quant.core.market_data import FxDeltaVolSurface, VolCube

        ctx = core._market()
        ctx.insert(
            core.PriceCurve(
                "VIX",
                "2025-01-02",
                [(0.0, 30.0), (0.25, 20.0)],
                kind="vol_index",
                interp="linear",
                day_count="act_365f",
                extrapolation="flat",
            )
        )
        calls(ctx.get_vol_index_curve, "VIX")
        ctx.insert(_curve())
        ctx.insert(FxDeltaVolSurface("F", "EUR/USD", [1.0], [0.12], [0.01], [0.002]))
        ctx.insert(VolCube("C", [1.0], [2.0], [{"alpha": 0.02, "beta": 0.5, "rho": -0.2, "nu": 0.3}], [0.03]))
        calls(ctx.get_forward, "USD-SOFR-3M")
        calls(ctx.get_fx_delta_vol_surface, "F")
        calls(ctx.get_vol_cube, "C")
        calls(ctx.insert_price, "TST", 10.0, "USD")
        calls(ctx.get_discounting("USD-OIS").df, 1.0)
        calls(ctx.get_base_correlation, "CDX-IG")
        calls(ctx.get_price_curve, "WTI")
        calls(ctx.get_price, "SPX")
        calls(ctx.get_surface, "SPX-VOL")
        calls(ctx.get_inflation_curve, "US-CPI")
        calls(ctx.get_inflation_index, "US-CPI-U")
        calls(ctx.get_series, "SOFR-FIXINGS")
        calls(ctx.get_credit_index, "CDX-IG-43")
        calls(ctx.condition, "2025-02-01")
        hazard = calls(ctx.get_hazard, "CDX-IG-HZD")
        calls(ctx.insert_credit_index, "CDX-IG-44", CreditIndexData(125, 0.4, hazard, core._base_correlation(), []))
        state = CreditIndexState(
            "CDX-IG-45",
            {"mode": "homogeneous", "num_constituents": 125, "recovery_rate": 0.4},
            hazard.id,
            core._base_correlation().id,
            [],
        )
        calls(ctx.insert_credit_index_state, state)
        calls(MarketContext().insert_series, core._series())
        calls(MarketContext().insert_inflation_index, core._index())
        fixings = calls(MarketContext().insert_fixing, "SOFR", core._series())
        published = calls(fixings.with_published_fixings, "2025-01-06", ["SOFR"])
        calls(published.get_fixing_published, "SOFR", "2025-01-06")
        calls(core._discount().zero_rate, 1.0, "semi_annual")
        calls(core._discount().df_between_dates, "2026-01-02", "2027-01-02")
        calls(core._discount().forward, 1.0, 2.0)
        calls(hazard.hazard_rate, 1.0)
        calls(hazard.default_prob, 1.0, 2.0)
        calls(hazard.survival_at_dates, ["2026-01-02"])
        calls(hazard.with_recovery_rate, 0.3)
        calls(core._price().bump_parallel_pct, 0.01)
        calls(core._series().get_value_exact, "2025-01-06")
        calls(core._index().get_observation, "2024-10-01")
        calls(core._index().get_expected_release, "2024-10-01")
        calls(core._index().with_expected_releases, [])


def _margin(calls: _Calls) -> None:
    from finstack_quant.margin import FrtbSensitivities, SimmCurvatureSensitivity, SimmSensitivities

    simm = SimmSensitivities("USD")
    calls(simm.add_ir_vega, "USD", "5Y", 4000.0)
    calls(simm.add_credit_qualifying_delta, "financial", "ACME", "5Y", 3000.0)
    calls(simm.add_credit_non_qualifying_delta, "RMBS_A", "5Y", 1500.0)
    calls(simm.add_equity_vega, "AAPL", 800.0)
    calls(simm.add_fx_delta, "EUR", 5000.0)
    calls(simm.add_fx_vega, "EUR", "USD", 300.0)
    calls(simm.add_commodity_delta, "Crude", 2000.0)
    calls(simm.add_curvature, SimmCurvatureSensitivity("equity", "residual", "AAPL", "1Y", 1000.0))
    frtb = FrtbSensitivities("USD")
    calls(frtb.add_girr_vega, "USD", "1Y", "5Y", 3000.0)
    calls(frtb.add_girr_curvature, "USD", -1500.0, -2500.0)
    calls(frtb.add_equity_vega, "AAPL", 1, "1Y", 2000.0)
    calls(frtb.add_equity_curvature, "AAPL", 1, -1000.0, -2000.0)
    calls(frtb.add_fx_vega, "EUR", "USD", "1Y", 400.0)
    calls(frtb.add_fx_curvature, "EUR", "USD", -200.0, -350.0)
    from finstack_quant import margin

    csa = margin.CsaSpec.usd_regulatory("USD-OIS")
    calls(csa.to_builder().calendar_id, "nyse")
    calls(csa.to_builder().eligible_collateral, csa.eligible_collateral)
    calls(
        csa.to_builder().vm_params,
        {
            "threshold": csa.vm_threshold,
            "mta": csa.vm_mta,
            "rounding": csa.vm_rounding,
            "independent_amount": csa.vm_independent_amount,
            "frequency": "daily",
            "settlement_lag": 1,
        },
    )
    calls(
        margin.OtcMarginSpec.bilateral_simm(csa).with_simm_credit_classification,
        margin.SimmCreditClassification.non_qualifying(),
    )
    calls(
        margin.OtcMarginSpec.bilateral_simm(csa).with_counterparty_id,
        "DEALER",
    )
    calls(margin.OtcMarginSpec.usd_bilateral, "USD-OIS")
    calls(margin.SimmCalculator().with_mpor, 20)
    calls(margin.MarginFundingSpread.flat, 50.0)
    calls(margin.MarginFundingSpread.dated, [("2025-01-01", 35.0), ("2026-01-01", 50.0)])
    calls(margin.SimmCalculator().calculate_from_sensitivities(simm, "USD", "2025-01-15").breakdown_amount, "IR_Delta")


def _portfolio(calls: _Calls) -> None:
    from tests.test_portfolio_parity_fixes import AS_OF, _bond, _market, _portfolio

    from finstack_quant import portfolio as p

    pf = _portfolio()
    builder = p.Portfolio.builder("book", "USD", AS_OF)
    calls(builder.entity, "ACME")
    calls(builder.tag, "desk", "rates")
    calls(builder.meta, "country", "US")
    calls(pf.with_position, p.Position("P2", _bond("B2"), 1.0, entity_id="ACME", unit="face_value"))
    valuation = p.value_portfolio(pf, _market())
    calls(valuation.get_entity_value, "ACME")
    calls(valuation.get_position_value, "P1")
    metrics = p.aggregate_metrics(valuation)
    calls(metrics.get_metric, "dv01")
    calls(metrics.get_total, "dv01")
    calls(metrics.require_total, "dv01")
    calls(metrics.get_position_metrics, "P1")
    calls(metrics.to_bucketed_table, "bucketed_dv01", orient="long")
    flows = p.aggregate_full_cashflows(pf, _market(), AS_OF, True)
    calls(flows.net_in_currency_by_date, "USD")
    calls(flows.collapse_to_base_by_date_kind, _market(), "USD", AS_OF, {"USD": "USD-OIS"})
    candidate = calls(p.CandidatePosition, "C1", "ACME", _bond("B2"), unit="face_value", max_weight=0.5)
    universe = calls(p.TradeUniverse.filtered(p.PositionFilter.all()).with_candidate, candidate)
    obj = p.Objective.maximize(p.MetricExpr.weighted_sum(p.PerPositionMetric.pv_base()))
    spec = p.PortfolioOptimizationSpec(pf, obj)
    calls(spec.with_trade_universe, universe)
    calls(spec.with_label, "test")
    calls(spec.with_weighting, p.WeightingScheme.VALUE_WEIGHT)
    calls(spec.with_missing_metric_policy, p.MissingMetricPolicy.ZERO)
    calls(p.Constraint.budget(1.0).with_label, "budget")
    calls(spec.with_objective, obj)
    import json

    from tests import test_portfolio_fi_attribution as fi, test_portfolio_host_parity as host

    inputs = json.loads(host.FIXTURE.read_text())["inputs"]

    def load(cls: Any, key: str) -> Any:
        return cls.from_json(json.dumps(inputs[key]))

    book = load(p.Portfolio, "portfolio_spec")
    market = load(host.MarketContext, "market_t0")
    date = inputs["as_of_t0"]
    attr = p.attribute_portfolio_pnl(
        book, market, load(host.MarketContext, "market_t1"), date, inputs["as_of_t1"], inputs["attribution_method"]
    )
    calls(attr.reconciliation_check, 0.1)
    calls(attr.pct_of_total, attr.total_pnl)
    model = p.FactorModel.from_config(load(host.FactorModelConfig, "factor_model_config"))
    calls(model.compute_sensitivities, book, market, date)
    calls(model.analyze_systematic, book, market, date)
    calls(model.factor_stress, book, market, date, [tuple(x) for x in inputs["stresses"]])
    calls(model.position_what_if, book, market, date, inputs["changes"])
    calls(
        p.build_credit_vol_report,
        load(host.RiskDecomposition, "credit_decomposition"),
        load(host.CreditFactorModel, "credit_model"),
        by_position=True,
    )
    pos = calls(
        fi._position("BOND", "Core", "1", 0.02).with_quote_legs, treasury=fi._leg("UST 5Y par", 5.0, 0.03, 0.031)
    )
    calls(
        p.campisi_attribution(
            [pos], [fi._position("CASH", "Core", "1", 0.0)], fi._config(["Core"])
        ).reconciliation_check,
        1e-13,
    )
    constrained = spec.with_weighting(p.WeightingScheme.NOTIONAL_WEIGHT).with_constraint(p.Constraint.budget(1.0))
    calls(p.rebalance_from_spec, constrained, p.optimize_portfolio(constrained, _market()))


def _statements(calls: _Calls) -> None:
    from tests.test_statements_analytics_typed import _model
    from tests.test_statements_wasm_parity import built_model

    from finstack_quant import statements as s
    from finstack_quant.core.dates import build_periods
    from finstack_quant.core.market_data import MarketContext

    model = _model()
    registry = s.Registry.with_builtins()
    calls(registry.has, "fin.gross_margin")
    calls(registry.get_dependencies, "fin.gross_margin")
    calls(model.with_meta, "source", "test")
    calls(model.with_currency, "USD")
    import json

    from tests.test_statements_wasm_parity import INPUTS

    debt = s.FinancialModelSpec.from_json(json.dumps(INPUTS["capital_structure_model"]))
    calls(debt.with_reporting_currency, "USD")
    cs = s.CapitalStructureCashflows.from_json(json.dumps(INPUTS["cs_cashflows"]))
    calls(cs.get_component, "interest_expense", "TL-A", "2025Q1")
    calls(cs.get_money, "interest_expense", "TL-A", "2025Q1")
    calls(s.ModelBuilder.from_spec(model).add_metric_from_registry, "fin.gross_margin", registry)
    calls(s.ModelBuilder("book").periods_explicit, build_periods("2025Q1..Q2"))
    builder = s.ModelBuilder.from_spec(model)
    calls(builder.with_meta, "source", "test")
    calls(s.ModelBuilder.from_spec(debt).reporting_currency, "USD")
    calls(builder.source_snapshot, "q1")
    calls(s.ModelBuilder.from_spec(debt).fx_policy, "period_end")
    calls(builder.constant, "rate", 0.05)
    calls(builder.where_clause, "profit", "revenue > 0")
    calls(builder.availability_dates, "revenue", [("2025Q1", "2025-04-01")])
    calls(builder.forecast, "revenue", s.ForecastSpec.growth(0.05))
    calls(builder.as_money, "sales", "revenue", "USD")
    mixed = builder.mixed("custom")
    calls(mixed.forecast, s.ForecastSpec.growth(0.05))
    calls(mixed.name, "Custom")
    calls(mixed.rollup, "sum")
    calls(s.ModelBuilder.from_spec(model).remove_node, "profit")
    calls(s.ModelBuilder.from_spec(model).add_available_metrics, registry)
    ev = s.Evaluator()
    calls(ev.evaluate_with_market, model, MarketContext(), "2025-01-01", "full_snapshot")
    results = ev.evaluate(built_model())
    calls(results.get_money, "cash", "2025Q1")
    calls(results.get_scalar, "revenue", "2025Q1")
    calls(results.numeric_series, "revenue")
    calls(results.to_series, "revenue")
    sim = ev.evaluate_monte_carlo(model, s.MonteCarloConfig(4, 123, ["revenue"], [0.5], include_path_data=True))
    calls(sim.breach_probability, "revenue", 105.0)
    calls(sim.evaluate_breach, {"metric": "revenue", "direction": "above", "threshold": 105.0})
    import pandas as pd

    calls(s.ModelBuilder.from_spec(model).from_dataframe, pd.DataFrame({"id": ["debt"], "2025Q1": [10.0]}), "id")
    node = s.NodeSpec(node_id="debt", node_type=s.NodeType.VALUE, values={"2025Q1": 10.0})
    nodes = s.ModelBuilder.from_spec(model)
    calls(nodes.insert_node, node)
    calls(nodes.replace_node, node)
    calls(s.ModelBuilder.from_spec(debt).waterfall, s.WaterfallSpec())
    tiers = [{"margin_delta_bp": "0"}]
    calls(
        s.ModelBuilder.from_spec(debt).pricing_grid,
        {"facilities": "all_eligible", "metric": "leverage", "tiers": tiers},
    )
    calls(s.ModelBuilder.from_spec(debt).refinancing, {"retires": "OLD", "replacement": "NEW"})
    calls(s.ModelBuilder.from_spec(debt).default_rate, {"facilities": "all_eligible", "margin_step_bp": "200"})
    calls(
        s.ModelBuilder.from_spec(debt).covenants,
        {
            "bindings": {},
            "conflict_policy": {
                "accelerate_maturity": "earliest_date",
                "cash_sweep": "max_fraction",
                "cash_trap": "max_fraction",
                "rate_increase": "cumulative",
            },
            "consequence_targets": "all_eligible",
            "specs": [],
        },
    )
    calls(s.Registry().load_from_json_str, '{"namespace":"test","schema_version":1,"metrics":[]}')
    adj = calls(s.Adjustment.fixed("savings", "Cost savings", {"2025Q1": 20.0}).with_category, "synergies")
    config = s.NormalizationConfig("ebitda", "adj_ebitda")
    config.add_adjustment(adj)
    calls(
        config.add_basket_cap,
        {
            "id": "cap",
            "name": "Synergy cap",
            "selector": {"type": "categories", "categories": ["synergies"]},
            "cap": {"type": "reference", "base_node": "ebitda", "fraction": 0.25},
        },
    )
    calls(sim.percentile_by_period, "revenue", 0.5)
    for method in _TABLES:
        calls(getattr(results, method), "long")
        calls(getattr(sim, method), "revenue")


def _statement_analytics(calls: _Calls) -> None:
    from tests.test_statements_analytics_typed import _model

    from finstack_quant import statements as s, statements_analytics as sa

    model = _model()
    results = s.Evaluator().evaluate(model)
    tracer = sa.DependencyTracer(model)
    calls(tracer.dependency_tree, "profit")
    calls(tracer.dependency_tree_text, "profit")
    calls(tracer.dependency_tree_detailed, results, "profit", "2025Q2")
    calls(tracer.all_dependencies, "profit")
    calls(tracer.dependents, "revenue")
    scenarios = sa.ScenarioSet({"base": {}, "down": {"revenue": 90.0}}, {"down": "base"})
    calls(scenarios.trace, "down")
    output = sa.evaluate_scenario_set(model, scenarios)
    calls(output.get, "base")
    param = calls(sa.ParameterSpec, "revenue", "2025Q2", 110.0, [100.0, 120.0])
    sensitivity = sa.run_sensitivity(model, sa.SensitivityConfig("diagonal", [param], ["profit"]))
    calls(sensitivity.get_parameter_value, 0, "revenue@2025Q2")
    calls(sensitivity.get_value, 0, "profit", "2025Q2")
    for method in _TABLES:
        calls(getattr(sensitivity, method), ["profit"])
        calls(getattr(output, method), ["profit"])
    peers = [sa.CompanyMetrics(f"P{i}", {"pe": float(i)}) for i in range(1, 4)]
    subject = sa.CompanyMetrics("SUBJ", {"pe": 2.0})
    selection = sa.PeerFilter()
    calls(selection.accepts, subject)
    calls(sa.PeerSet.from_universe, subject, peers, selection, "ltm")
    calls(
        sa.Exposure,
        id="loan",
        currency="USD",
        ead=100.0,
        lgd=0.45,
        eir=0.06,
        remaining_maturity_years=2.0,
        qualitative_flags=sa.QualitativeFlags(),
    )
    calls(sa.PropertyTemplateNodes, rent_roll=sa.RentRollOutputNodes())
    suite = s.CheckSuiteSpec("s", builtin_checks=[{"type": "non_finite", "nodes": "all"}])
    calls(sa.render_check_report_text, sa.run_checks(model, "full_snapshot", suite))
    import json

    from tests.test_statements_wasm_parity import INPUTS, MODEL

    config = sa.ScorecardConfig.from_json(json.dumps(INPUTS["scorecard_config"]))
    calls(sa.ScorecardConfig, config.template, "2025Q1", config.analyst_scores, config.adjustments, "A")
    sourced = s.ModelBuilder.from_spec(MODEL).source_snapshot("accounts-2025").build()
    calls(sa.CreditScorecardExtension(config).execute, sourced, s.Evaluator().evaluate(sourced))
    cork = s.ModelBuilder("cork").periods("2025Q1..Q2", None)
    cork.value_scalar("cash", {"2025Q1": 100.0, "2025Q2": 120.0})
    cork.value_scalar("inflow", {"2025Q1": 0.0, "2025Q2": 20.0})
    data = cork.build()
    extension = sa.CorkscrewExtension(sa.CorkscrewConfig.from_json(json.dumps(INPUTS["corkscrew_config"])))
    calls(extension.execute, data, s.Evaluator().evaluate(data))
    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.core.money import Money

    debt = s.FinancialModelSpec.from_json(
        json.dumps({**INPUTS["capital_structure_model"], "source_snapshot": "approved-borrower-forecast"})
    )
    market = MarketContext.from_json(json.dumps(INPUTS["capital_structure_market"]))
    cutoff = INPUTS["capital_structure_as_of"]
    debt_result = s.Evaluator().evaluate_with_market(debt, market, cutoff, cutoff)
    request = sa.CreditContextSpec(
        borrowing_id="SR-A",
        run_id=debt_result.provenance["run_id"],
        currency="USD",
        periods=["2025Q4"],
        measures=["loan_to_value"],
        reference_values=[
            {
                "measure": "loan_to_value",
                "date": "2025-12-31",
                "amount": Money(1_000_000, "USD"),
                "source_id": "appraisal",
            }
        ],
    )
    calls(sa.evaluate_credit_context, debt_result, request)
    from tests.test_statements_analytics_credit_assessment import _results

    calls.restore(sa.credit_assessment(_results(), "2025Q4").series[0])


def _credit(calls: _Calls) -> None:
    from finstack_quant.core.dates import DayCount
    from finstack_quant.models import credit as c
    from finstack_quant.models.credit import migration as m

    domain = calls.module.rsplit(".", 1)[-1]
    if domain == "credit":
        from tests.models.credit_snapshots import FACTOR_TABLE
        from tests.test_models_credit_rust_owned import _actions, _comparison

        model = c.MertonModel(
            100.0, 0.25, 80.0, 0.05, 0.0, c.MertonBarrierType.terminal(), c.AssetDynamics.geometric_brownian()
        )
        calls(model.default_probabilities, [1.0, 2.0])
        calls(model.jump_truncation, 1.0)
        calls(c.RatingFactorTable.from_json(FACTOR_TABLE).rating_from_warf, 10.0)
        calls(model.implied_equity, 1.0)
        calls(
            model.to_hazard_curve,
            "ACME",
            "2025-01-15",
            [1.0, 5.0],
            0.4,
            DayCount.ACT_365F,
            {"survival_basis": "terminal_proxy", "calendar_id": None},
        )
        calls(model.simulate_paths(2, 4, 1.0, 7, 0, True).path, 0)
        calls(c.EndogenousHazardSpec.tabular([2.0], [0.01]).hazard_after_pik_accrual, 80.0, 100.0)
        calls(_comparison().compare_equity, _actions(104.0, 5.0))
    elif domain == "migration":
        scale = m.RatingScale.custom(["AAA", "D"], "D")
        transition = m.TransitionMatrix(scale, [0.9, 0.1, 0.0, 1.0], 1.0)
        calls(scale.index_of_required, "AAA")
        calls(scale.label_of, 0)
        calls(transition.probability_by_index, 0, 1)
        calls(transition.row, "AAA")
        calls(transition.compose, transition)
        sim = m.MigrationSimulator(m.GeneratorMatrix(scale, [-0.05, 0.05, 0.0, 0.0]), 1.0)
        calls(sim.simulated_transition_matrix, 10, 7, 0, 10000)
        calls(sim.simulate(0, 2, 7, 0, 10000)[0].state_at, 0.5)
    elif domain == "pd":
        from tests.models.credit_snapshots import BASIS, SCALE_A, SOURCE

        scale = calls(c.pd.MasterScale, SOURCE, BASIS, c.pd.MasterScale.from_json(SCALE_A).grades)
        calls(scale.map_pds, [0.003], BASIS)
    elif domain == "liability_management":
        from finstack_quant.core.money import Money

        calls(
            c.liability_management.LmeTerms,
            lme_type="amend_and_extend",
            notional=Money(500, "USD"),
            participation_fraction="0.75",
            fee_fraction="0.02",
            gross_debt=Money(600, "USD"),
            ebitda=Money(100, "USD"),
        )
        calls(
            c.liability_management.LmeTerms,
            lme_type="dropdown",
            currency="USD",
            asset_basis="IP rights",
            transfer_fraction="0.35",
        )
    elif domain == "lgd":
        beta = c.lgd.BetaRecovery(0.4, 0.1)
        calls(beta.quantile, 0.5)
        calls(beta.sample_seeded, 8, 42, 0)
        calls(c.lgd.EadCalculator(100.0, 100.0, 0.5).leq_from_observed_ead, 150.0)
        calls(c.lgd.WorkoutLgd.builder().collateral_pieces, [])


def _volatility(calls: _Calls) -> None:
    from finstack_quant.models.volatility import SabrParameters, SabrSmile, SviParams

    svi = SviParams(0.04, 0.1, 0.0, 0.0, 0.1)
    calls(svi.durrleman_g, 0.0)
    calls(svi.total_variance, 0.0)
    smile = SabrSmile(SabrParameters(0.2, 1.0, 0.3, -0.2), 100.0, 1.0, "lognormal")
    calls(smile.implied_vol, 100.0)
    for method in _TABLES:
        calls(getattr(smile, method), [90.0, 100.0, 110.0])


def _calibration(calls: _Calls) -> None:
    from finstack_quant import calibration as c

    step = c.CalibrationStep(
        "USD-OIS", c.DiscountCurveParams(currency="USD", base_date="2026-09-30"), quote_set="deposits"
    )
    quote = c.RateQuote.deposit("USD-DEP-3M", "USD-SOFR-OIS", "3M", 0.04)
    plan = c.CalibrationPlan([step], quote_sets={"deposits": [quote.id]})
    envelope = c.CalibrationEnvelope(plan, market_data=[quote])
    calls(envelope.bump_quotes_bp, "deposits", 2.5)
    calls(envelope.without_quote, quote.id)
    calls(c.calibrate(envelope).step_report, "USD-OIS")
    import json

    from tests.test_valuation_metric_series import DATA

    from finstack_quant.core.market_data import DiscountCurve, MarketContext, VolSurface
    from finstack_quant.valuations.instruments import BermudanSwaption

    trade = BermudanSwaption.from_json(
        json.dumps(json.loads((DATA / "calibration_wasm_parity.json").read_text())["restored_lmm"])
    )
    from finstack_quant.core.dates import DayCount, DayCountContext, VolatilityClock

    day = "2025-01-02"
    surface = VolSurface(
        "USD-SWPNVOL",
        [0.001, 15.0],
        [0.001, 0.2],
        [[0.2, 0.2], [0.2, 0.2]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
        expiry_clock=VolatilityClock(day, DayCount.ACT_365F, DayCountContext()),
    )
    market = MarketContext().insert(DiscountCurve.flat("D", day, 0.03, "act_365f")).insert(surface)
    calls(c.calibrate_bermudan_lmm_base_vol, trade, market, day)
    calls(c.calibrate_bermudan_lmm_base_vol_with_config, trade, market, day, 0.0, "linear_two_factor_v1")


def _covenants(calls: _Calls) -> None:
    from decimal import Decimal

    import pandas as pd
    from tests import test_covenants_wasm_parity as c

    from finstack_quant.covenants import (
        ComparisonRounding,
        CovenantConsequence,
        CovenantEngine,
        CovenantWaiver,
        CovenantWindow,
        CureRecord,
        ThresholdSchedule,
    )

    cov = c.leverage()
    spec = c.leverage_spec()
    rate_inc = CovenantConsequence.rate_increase(Decimal("100"))
    calls(cov.with_springing_condition, c.SpringingCondition("revolver_utilization", "minimum", 0.35))
    calls(cov.with_consequence, rate_inc)
    calls(cov.with_consequences, [rate_inc])
    calls(cov.with_indeterminate_policy, "indeterminate")
    calls(cov.with_comparison_rounding, ComparisonRounding(2, "midpoint_away_from_zero"))
    calls(spec.with_denominator_metric, "adjusted_ebitda")
    calls(spec.with_threshold_schedule, ThresholdSchedule([("2025-01-01", 4.5)]))

    eng = CovenantEngine()
    calls(eng.add_spec, spec)
    calls(eng.add_window, CovenantWindow("2026-01-01", "2026-12-31", [spec]))
    calls(eng.add_waiver, CovenantWaiver("max_leverage", "2026-01-01", "2026-06-30", None, "Waived"))
    df = pd.DataFrame({
        "date": ["2025-03-31"],
        "is_actual": [True],
        "debt_to_ebitda": [5.0],
        "ebitda": [100.0],
    })
    calls(eng.evaluate_series, df, "maintenance", date_col="date", is_actual_col="is_actual")
    eng.evaluate_and_track({"debt_to_ebitda": 5.0, "ebitda": 100.0}, "2025-03-31", "maintenance")
    episode_id = eng.breach_history[0].episode_id
    calls(eng.record_cure, episode_id, CureRecord("2025-04-15", "documented_cure", "Waiver cure"))


def _features(calls: _Calls) -> None:
    import pandas as pd

    from finstack_quant.features import PanelTransformSpec, transform_panel

    spec = PanelTransformSpec(
        [10.0, 20.0], [{"name": "rank", "family": "cross_sectional", "op": "rank"}], time_key=["1", "1"]
    )
    calls(transform_panel(spec).to_pandas, pd.Index([10, 11]))


def _paths(calls: _Calls) -> None:
    from tests.models.test_dataframes import _gbm_spec
    from tests.models.test_pricing_capture import CALL, GRID

    from finstack_quant.models.monte_carlo import EuropeanPricer, simulate_paths

    if calls.module.endswith("capture"):
        paths = (
            EuropeanPricer(4, 71, False, False)
            .price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD")
            .capture.paths
        )
        calls(paths.path, 0)
        calls(paths.terminal_values, paths.factors[0]["name"])
        calls(paths.statistics, [0.5])
    else:
        calls(simulate_paths(_gbm_spec(7)).terminal_values, "spot")


def _correlation(calls: _Calls) -> None:
    from finstack_quant.models import correlation as c

    calls(c.LatentFactorSpec.single_factor(0.2).build().generate_correlated_factors, [0.5])
    calls(c.LatentFactorSpec.single_factor(0.2).build().systematic_variance, [0.5])
    calls(c.LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [1.0, 1.0]).generate_correlated_factors, [0.5, -0.25])
    calls(c.CorrelatedBernoulli(0.5, 0.5, 0.0).sample, 0.2)
    recovery = c.RecoverySpec.logistic_normal(0.5, 1.0, 1.0).build()
    calls(recovery.conditional_lgd, 0.0)
    calls(recovery.sample_recovery, 0.0, 1.0)


def _factor(calls: _Calls) -> None:
    import json

    from tests import test_credit_factor_model_bindings as credit
    from tests.test_portfolio_sensitivity_wire import SENSITIVITY_WIRE

    from finstack_quant.models.factor import FactorCovarianceMatrix, SensitivityMatrix
    from finstack_quant.models.factor.risk import TailScenarioBreakdown

    if calls.module.endswith(".factor"):
        cov = FactorCovarianceMatrix(["F1", "F2"], [[0.04, 0.01], [0.01, 0.09]])
        calls(cov.covariance, "F1", "F2")
        calls(cov.correlation, "F1", "F2")
        matrix = SensitivityMatrix.from_json(json.dumps(SENSITIVITY_WIRE))
        calls(matrix.position_deltas, 0)
        calls(matrix.factor_deltas, 0)
    elif calls.module.endswith(".credit"):
        model, observed = credit._simple_decompose_model_and_spreads()
        start = credit.decompose_levels(model, observed, 0.01, "2024-02-29")
        end = credit.decompose_levels(model, observed, 0.01, "2024-03-31")
        calls(start.level_values, 0)
        calls(credit.decompose_period(start, end).level_deltas, 0)
        calibrated = credit._calibrate()
        calls(credit.FactorCovarianceForecast(calibrated).idiosyncratic_vol, calibrated.issuer_ids()[0], 1.0)
    else:
        loss = TailScenarioBreakdown.from_json(
            json.dumps({"scenario_index": 3, "weight": 1.0, "portfolio_pnl": -12.0, "position_pnls": [-10.0, -2.0]})
        )
        for method in _TABLES:
            calls(getattr(loss, method), ["A", "B"])


def _scenarios(calls: _Calls) -> None:
    from tests import test_scenarios_engine_parity as s

    calls.restore(s.apply_scenario(s._up_25(), s._market(), s.AS_OF).report)
    result = calls(
        s.compute_horizon_return,
        s._deposit_json(),
        s._market(),
        s.AS_OF,
        s._up_25(),
        {
            "method": "parallel",
            "execution_policy": "parallel",
            "full_cross_attribution": False,
            "residual_abs": 1,
            "residual_fraction": 0.001,
        },
    )
    calls(result.factor_contribution, "rates_curves")
    hold = s.ScenarioSpec(
        "hold",
        [
            s.OperationSpec.time_roll_forward(
                "1M",
                True,
                "weekends_only_modified_following",
                {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
            )
        ],
    )
    shift = s.OperationSpec.curve_parallel_bp("discount", "USD-OIS", 1000.0)
    from finstack_quant.scenarios import horizon_breakeven

    calls(
        horizon_breakeven,
        s._deposit_json(),
        s._market(),
        s.AS_OF,
        hold,
        shift,
        {
            "method": "parallel",
            "execution_policy": "parallel",
            "full_cross_attribution": False,
            "residual_abs": 1,
            "residual_fraction": 0.001,
        },
    )


def _valuations(calls: _Calls) -> None:
    from tests.test_valuation_metric_series import DATA
    from tests.test_valuations_composite_sc_market import _fixed_spec

    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    from finstack_quant.valuations import (
        ValuationResult,
        calculate_schedule_im,
        calculate_simm,
        calculate_simm_with_model,
    )
    from finstack_quant.valuations.instruments import InterestRateSwap
    from finstack_quant.valuations.market import ConventionRegistry

    if calls.module.endswith(".market"):
        registry = ConventionRegistry()
        calls(registry.require_inflation_swap, "USD-CPI")
        calls(registry.require_ir_future, "CME:SR3")
        calls(registry.require_xccy, "EUR/USD-XCCY")
        calls(registry.require_swaption_on, "USD", "2025-01-15")
        calls(registry.require_inflation_swap_on, "USD-CPI", "2025-01-15")
        calls(registry.require_ir_future_on, "CME:SR3", "2025-01-15")
        calls(registry.require_xccy_on, "EUR/USD-XCCY", "2025-01-15")
    elif calls.module.endswith(".composite"):
        market = MarketContext()
        basket = _fixed_spec().initialize(market, "2025-01-01").instrument
        calls(basket.execution_trades_table)
        calls(basket.rebalance, market, "2025-01-01")
    else:
        result = ValuationResult.from_json((DATA / "instrument_bond_result.json").read_text())
        calls(result.get_metric, "dv01")
        calls(result.metric_series, "bucketed_dv01")
        calls(result.metric_series_table, "bucketed_dv01")
        date = "2023-12-20"
        market = MarketContext().insert(DiscountCurve.flat("USD-OIS", date, 0.04, "act_365f"))
        market.insert(ForwardCurve.flat("USD-SOFR-3M", date, 0.045, "act_360"))
        calls(calculate_simm, [InterestRateSwap.example()], market, date)
        calls(
            calculate_simm_with_model,
            [InterestRateSwap.example()],
            market,
            date,
            version="v2_6",
            mpor_days=10,
            currency="USD",
            model="discounting",
        )
        calls(calculate_schedule_im, [InterestRateSwap.example()], market, date, currency="USD")


_FIXTURES = {
    "analytics": _analytics,
    "attribution": _attribution,
    "valuations.instruments": _instruments,
    **dict.fromkeys(
        (
            "core.market_data",
            "core.rating_scales",
            "core.types",
            "core.money",
            "core.dates",
            "core.table",
            "core.config",
        ),
        _core,
    ),
    **dict.fromkeys(("core.cashflow", "cashflows.builder", "cashflows.aggregation"), _cashflows),
    "portfolio": _portfolio,
    "margin": _margin,
    "statements": _statements,
    "statements_analytics": _statement_analytics,
    **dict.fromkeys(
        (
            "models.credit",
            "models.credit.pd",
            "models.credit.lgd",
            "models.credit.liability_management",
            "models.credit.migration",
        ),
        _credit,
    ),
    "models.volatility": _volatility,
    "calibration": _calibration,
    "features": _features,
    "covenants": _covenants,
    "scenarios": _scenarios,
    "models.capture": _paths,
    "models.monte_carlo": _paths,
    "models.correlation": _correlation,
    **dict.fromkeys(("models.factor", "models.factor.credit", "models.factor.risk"), _factor),
    **dict.fromkeys(("valuations", "valuations.composite", "valuations.market"), _valuations),
}
