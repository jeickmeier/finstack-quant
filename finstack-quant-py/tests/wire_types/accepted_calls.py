"""Calls the bindings accept, in each form the stubs name for a parameter.

Each function makes the calls for one parameter that takes a typed object or its dict, or a date in more than
one form. The module is type-checked and then every function is run by ``tests/test_wire_types.py``, so a
parameter annotated narrower than its binding fails there.
"""

from __future__ import annotations

import contextlib
import datetime
import json
from typing import TYPE_CHECKING, assert_type

import pandas as pd

from finstack_quant import econ
from finstack_quant.calibration import CdsQuote, calibrate_bermudan_lmm_base_vol
from finstack_quant.cashflows.builder import (
    CashFlowMeta,
    DefaultModelSpec,
    PrepaymentModelSpec,
    RecoveryModelSpec,
)
from finstack_quant.core.cashflow import CashFlowAccrual
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, DayCountContext, Tenor
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models import asian_option_price
from finstack_quant.portfolio import Portfolio, Position, attribute_portfolio_pnl
from finstack_quant.reporting import tables
from finstack_quant.statements import FinancialModelSpec, ModelBuilder
from finstack_quant.statements_analytics import (
    CompanyMetrics,
    CorporateDcfRequest,
    CreditPolicy,
    DcfInputs,
    DcfProjection,
    PeerSet,
    ScenarioSet,
    ScoringDimension,
    StatementValuationCut,
    TerminalFcffBasis,
    TerminalValueSpec,
    ThreeStatementPolicy,
    compute_multiple,
    evaluate_dcf,
    evaluate_scenario_set,
    render_check_report_text,
    run_checks,
    run_credit_underwriting_checks,
    run_three_statement_checks,
    score_relative_value,
)
from finstack_quant.valuations.composite import CompositeLegSpec
from finstack_quant.valuations.instruments import (
    AssetBackedFacility,
    BermudanSwaption,
    Bond,
    CmsSwap,
    CommodityAsianOption,
    CommodityForward,
    CommoditySpotOption,
    CommoditySwap,
    CommoditySwaption,
    Equity,
    FxSwap,
    Ndf,
    PriceExtras,
    Repo,
    StructuredCredit,
    validate_instrument_json,
)

if TYPE_CHECKING:
    from finstack_quant._wire.econ import VarSpec
    from finstack_quant._wire.models import AsianPriceParams


def call_econ_with_named_panels() -> None:
    """Check Python's matrix forms at each nesting level, including an estimated shock source."""
    model: VarSpec = {"names": ["y"], "lags": 1, "intercept": False, "horizon": 2}
    panel = pd.DataFrame({"y": [1.0, 1.0, 0.0, 0.0, 1.0]})
    analysis = econ.var_analysis({"model": model, "x": panel, "diagnostic_lags": 2})
    shocks = econ.shocks({"spec": model, "source": {"estimated": {"values": panel}}, "method": "cholesky"})
    bayesian = econ.bvar({
        "model": model,
        "x": panel,
        "scales": [1.0],
        "own_lag": [0.0],
        "tightness": [1.0],
        "decay": 1.0,
        "seed": 1,
        "draws": 32,
    })
    assert shocks["spec"]["names"] == ["y"]
    assert tables.forecast_grid(analysis).columns.tolist() == ["y"]
    assert tables.forecast_grid(bayesian).columns.tolist() == ["y"]


def call_econ_with_a_typed_quantile_fit() -> None:
    """The same native result supports reporting, direct predictions and nested wire inputs."""
    fit = econ.quantile([], [0, 1, 3, 5, 100], {"names": [], "intercept": True, "quantiles": [0.25, 0.75]})
    assert_type(fit, econ.QuantileFit)
    assert fit.to_pandas()["term"].tolist() == ["intercept", "intercept"]
    assert tables.predictions(fit, pd.DataFrame(index=["base"])).columns.tolist() == [0.25, 0.75]
    assert econ.report({"model": {"kind": "quantile", "fit": fit, "response": "Days"}}).model == "quantile"


def call_econ_sample_and_resampling_indices() -> None:
    """The dated sample is a record, while a model bank's samples contain integer indices."""
    sample = econ.sample({
        "names": ["sales"],
        "units": ["USD"],
        "peers": ["A"],
        "data_cutoff": 30,
        "as_of": 30,
        "lag": 1,
        "lead": 1,
        "rows": [
            {
                "id": "r1",
                "entity": "A",
                "period": 1,
                "period_end": 15,
                "available": 16,
                "revision": 1,
                "values": [10.0],
            },
            {
                "id": "r2",
                "entity": "A",
                "period": 2,
                "period_end": 30,
                "available": 32,
                "revision": 1,
                "values": [12.0],
            },
        ],
    })
    assert assert_type(sample["exclusions"][0]["id"], str) == "r2"

    spec = json.loads(econ.schema.get("counterfactual_spec.schema.json"))["examples"][0]
    spec["bank"] = {
        "rows": [0, 1],
        "target": [1.0, 1.0],
        "loading_columns": [0],
        "covariance": [[1.0, 0.0], [0.0, 1.0]],
        "ridge": 0.0,
        "bandwidth": 1,
        "models": [
            {
                "name": "base",
                "dates": [1, 2],
                "instruments": ["rate"],
                "units": ["pp"],
                "outcomes": ["gap"],
                "prior": 1.0,
                "draws": [{"weight": 1.0, "responses": [[1.0], [1.0]]}],
            }
        ],
        "seed": 1,
        "samples": 1,
    }
    bank = econ.counterfactual(spec).get("bank")
    assert bank is not None
    # One model with one support point can only select the first of each.
    assert assert_type(bank["samples"], list[list[int]]) == [[0, 0]]


def call_asian_with_explicit_fixing_rows() -> None:
    params: AsianPriceParams = {
        "strike": 100.0,
        "option_type": "call",
        "averaging": "arithmetic",
        "volatility": 0.0,
        "payment_time": 1.5,
        "payment_df": 0.875,
        "observed_fixings": [90.0],
        "projected_fixings": [{"time": 1.0, "forward": 126.0}],
    }
    assert asian_option_price(params) == 7.0
    assert asian_option_price(json.dumps(params)) == 7.0


def call_a_native_instrument_outside_the_old_union() -> None:
    instrument = Equity.example()
    assert Position("equity", instrument, 1.0).instrument_id == instrument.id
    envelope = CompositeLegSpec("equity", instrument, 1.0).instrument_dict()
    assert Position("equity", envelope, 1.0).instrument_id == instrument.id


def call_bond_builder_with_typed_accrual_in_a_schedule() -> None:
    accrual = CashFlowAccrual("2025-01-01", "2025-04-01", DayCount.ACT_360, DayCountContext())
    builder = Bond.builder()
    assert (
        builder.cashflow_spec({
            "custom": {
                "schedule": {
                    "flows": [
                        {
                            "date": "2025-04-01",
                            "amount": Money(25, "USD"),
                            "kind": "fixed",
                            "accrual_factor": 0.25,
                            "accrual": accrual,
                        }
                    ],
                    "meta": CashFlowMeta(representation="contractual"),
                    "opening": None,
                },
                "conventions": {
                    "frequency": {"count": 3, "unit": "months"},
                    "day_count": DayCount.ACT_360,
                    "business_day_convention": "following",
                    "calendar_id": "weekends_only",
                    "stub": "none",
                    "grid": "natural",
                    "payment_lag_days": 0,
                    "adjust_accrual_dates": False,
                },
            }
        })
        is builder
    )


def call_portfolio_builder_with_typed_currency_and_date() -> None:
    portfolio = Portfolio.builder("wire-types", Currency("USD"), datetime.date(2025, 1, 1)).build()
    assert portfolio.id == "wire-types"


def call_with_a_dictionary_metric_patch() -> None:
    PriceExtras(metric_pricing_overrides={"theta_period": None})
    PriceExtras(metric_pricing_overrides={"theta_period": {"count": 1, "unit": "weeks"}})
    validate_instrument_json(Bond.example().to_json(), metric_pricing_overrides={"theta_period": None})


def _dcf_model() -> FinancialModelSpec:
    builder = ModelBuilder("dcf")
    builder.periods("2025..2026").source_snapshot("dcf-test-forecast")
    builder.value_money("ufcf", [("2025", Money(100.0, "USD")), ("2026", Money(110.0, "USD"))])
    builder.with_meta("currency", "USD")
    return builder.build()


def _statement_model() -> FinancialModelSpec:
    builder = ModelBuilder("statements")
    builder.periods("2024Q1..Q2", None)
    nodes = {
        "revenue": (1.0, 2.0),
        "total_debt": (100.0, 100.0),
        "ebitda": (50.0, 50.0),
        "interest_expense": (5.0, 5.0),
        "cash": (10.0, 12.0),
        "retained_earnings": (5.0, 7.0),
        "net_income": (2.0, 2.0),
        "assets": (20.0, 22.0),
        "liabilities": (10.0, 10.0),
        "equity": (10.0, 12.0),
    }
    for node, (first, second) in nodes.items():
        builder.value(node, [("2024Q1", first), ("2024Q2", second)])
    return builder.build()


def call_run_checks_with_a_spec_dict() -> None:
    report = run_checks(
        _statement_model(),
        "full_snapshot",
        {
            "name": "suite",
            "builtin_checks": [],
            "formula_checks": [
                {
                    "id": "pos",
                    "name": "positive",
                    "category": "internal_consistency",
                    "severity": "error",
                    "mode": "predicate",
                    "scope": "all_periods",
                    "formula": "revenue > 0",
                    "message_template": "bad {period}",
                }
            ],
        },
    )
    assert report.passed


def call_render_check_report_with_a_report_and_its_dict() -> None:
    report = run_checks(
        _statement_model(), "full_snapshot", {"name": "suite", "builtin_checks": [], "formula_checks": []}
    )
    assert render_check_report_text(report).startswith("══")
    as_text = render_check_report_text({
        "outcome": "pass",
        "results": [
            {
                "check_id": "pos",
                "check_name": "positive",
                "category": "internal_consistency",
                "outcome": "pass",
                "evaluated": 2,
                "findings": [],
            }
        ],
        "summary": {
            "total_checks": 1,
            "passed": 1,
            "failed": 0,
            "incomplete": 0,
            "unevaluated": 0,
            "errors": 0,
            "warnings": 0,
            "infos": 0,
        },
    })
    assert as_text.startswith("══")


def call_credit_checks_with_a_policy_and_its_dict() -> None:
    policy = CreditPolicy(leverage_warn=(4.0, 6.0))
    typed = run_credit_underwriting_checks(_statement_model(), "full_snapshot", policy)
    from_dict = run_credit_underwriting_checks(_statement_model(), "full_snapshot", {"leverage_warn": [4.0, 6.0]})
    assert typed.to_json() == from_dict.to_json()
    assert run_credit_underwriting_checks(_statement_model(), "full_snapshot").to_json()


def call_three_statement_checks_with_a_policy_and_its_dict() -> None:
    policy = ThreeStatementPolicy(opening_cash={"date": "2025-01-01", "value": 80.0})
    typed = run_three_statement_checks(_statement_model(), "full_snapshot", policy)
    from_dict = run_three_statement_checks(
        _statement_model(),
        "full_snapshot",
        {"opening_cash": {"date": "2025-01-01", "value": 80.0}},
    )
    assert typed.to_json() == from_dict.to_json()
    assert run_three_statement_checks(_statement_model(), "full_snapshot").to_json()


def call_compute_multiple_with_typed_metrics() -> None:
    assert compute_multiple(CompanyMetrics("S", {"enterprise_value": 8500.0, "ebitda": 1000.0}), "ev_ebitda") == 8.5
    incomplete = CompanyMetrics("S", {"enterprise_value": 8500.0, "ebitda": None})
    assert compute_multiple(incomplete, "ev_ebitda") is None


def call_score_relative_value_with_objects_and_dicts() -> None:
    peers = [CompanyMetrics(f"P{i}", {"pe": float(10 * i)}) for i in (1, 2, 3)]
    typed = score_relative_value(
        PeerSet(CompanyMetrics("SUBJ", {"pe": 30.0}), peers, "ltm"),
        [ScoringDimension("pe", "custom:pe", weight=1.0, direction="higher_is_rich")],
    )
    from_dicts = score_relative_value(
        {
            "subject": {"id": "SUBJ", "custom": {"pe": 30.0}},
            "peers": [
                {"id": "P1", "custom": {"pe": 10.0}},
                {"id": "P2", "custom": {"pe": 20.0}},
                {"id": "P3", "custom": {"pe": 30.0}},
            ],
            "period_basis": "ltm",
        },
        [{"label": "pe", "y_extractor": {"custom": "pe"}, "weight": 1.0, "direction": "higher_is_rich"}],
    )
    assert typed.composite_score == from_dicts.composite_score


def call_evaluate_dcf_with_each_date_form() -> None:
    inputs = DcfInputs(wacc=0.10, terminal_value=TerminalValueSpec.gordon_growth(0.02), net_debt_override=0.0)
    projection = DcfProjection(terminal_date="2026-12-31", normalized_annual_fcff=TerminalFcffBasis.trailing_additive())
    for as_of in ("2025-01-01", datetime.date(2025, 1, 1), datetime.datetime(2025, 1, 1, 12, 0)):
        request = CorporateDcfRequest(
            cut=StatementValuationCut(as_of, as_of, "USD"),
            inputs=inputs,
            projection=projection,
        )
        evaluate_dcf(_dcf_model(), request)


def call_evaluate_scenario_set_with_each_date_form() -> None:
    builder = ModelBuilder("scenarios")
    builder.periods("2025Q1..Q2", None)
    builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    model = builder.build()
    for as_of in ("2025-01-01", datetime.date(2025, 1, 1)):
        results = evaluate_scenario_set(model, ScenarioSet({"base": {}}), MarketContext(), as_of, "full_snapshot")
        assert results.names == ["base"]


def call_fx_swap_from_trade_date_with_wire_and_host_values() -> None:
    wire = FxSwap.from_trade_date({
        "id": "EURUSD-SWAP-6M",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "trade_date": "2025-01-15",
        "far_tenor": {"count": 6, "unit": "months"},
        "notional": {"amount": "1000000", "currency": "EUR"},
        "near_rate": 1.10,
        "far_rate": 1.105,
        "domestic_discount_curve_id": "USD-OIS",
        "foreign_discount_curve_id": "EUR-OIS",
        "base_calendar_id": "target2",
        "quote_calendar_id": "usny",
        "settlement_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    })
    host = FxSwap.from_trade_date({
        "id": "EURUSD-SWAP-6M",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "trade_date": datetime.date(2025, 1, 15),
        "far_tenor": Tenor.parse("6M"),
        "notional": Money(1_000_000, "EUR"),
        "near_rate": 1.10,
        "far_rate": 1.105,
        "domestic_discount_curve_id": "USD-OIS",
        "foreign_discount_curve_id": "EUR-OIS",
        "base_calendar_id": "target2",
        "quote_calendar_id": "usny",
        "settlement_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    })
    assert (wire.near_date, wire.far_date) == (datetime.date(2025, 1, 17), datetime.date(2025, 7, 17))
    assert (wire.near_rate, wire.far_rate) == (1.10, 1.105)
    assert host.to_json() == wire.to_json()


def call_ndf_from_trade_date() -> None:
    ndf = Ndf.from_trade_date({
        "id": "USDCNY-NDF-3M",
        "base_currency": "CNY",
        "settlement_currency": "USD",
        "trade_date": "2025-01-15",
        "tenor": {"count": 3, "unit": "months"},
        "notional": {"amount": "10000000", "currency": "CNY"},
        "contract_rate": 7.25,
        "quote_convention": "base_per_settlement",
        "domestic_discount_curve_id": "USD-OIS",
        "base_calendar_id": "weekends_only",
        "settlement_calendar_id": "usny",
        "settlement_days": 2,
        "fixing_offset_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    })
    assert (ndf.fixing_date, ndf.maturity) == (datetime.date(2025, 4, 15), datetime.date(2025, 4, 17))
    assert ndf.contract_rate == 7.25


def call_cms_swap_from_schedule() -> None:
    swap = CmsSwap.from_schedule({
        "id": "CMS10Y-USD-5Y",
        "start_date": "2025-03-20",
        "maturity": "2030-03-20",
        "cms_frequency": {"count": 3, "unit": "months"},
        "cms_tenor": {"count": 10, "unit": "years"},
        "cms_spread_bp": "0",
        "funding_leg": {"type": "fixed", "rate": "0.03", "day_count": "30_360"},
        "notional": {"amount": "10000000", "currency": "USD"},
        "day_count": "act_360",
        "index_id": "USD-SOFR-OIS",
        "side": "pay",
        "discount_curve_id": "USD-OIS",
        "forward_curve_id": "USD-SOFR-OIS",
        "vol_surface_id": "USD-SWPNVOL",
    })
    assert len(swap.payment_dates) == len(swap.fixing_dates) == 20


def call_repo_convention_constructors() -> None:
    overnight = Repo.overnight({
        "id": "REPO-ON",
        "cash_amount": Money(10_000_000, "USD"),
        "collateral": {
            "collateral_type": "general",
            "instrument_id": "UST-10Y",
            "quantity": 10000.0,
            "market_value_id": "UST_10Y_PRICE",
        },
        "repo_rate": 0.0525,
        "start_date": "2024-01-06",
        "haircut": 0.02,
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "usny",
        "discount_curve_id": "USD-OIS",
    })
    term = Repo.term({
        "id": "REPO-GC-7D",
        "cash_amount": Money(10_000_000, "USD"),
        "collateral": {
            "collateral_type": "general",
            "instrument_id": "UST-10Y",
            "quantity": 10000.0,
            "market_value_id": "UST_10Y_PRICE",
        },
        "repo_rate": 0.0525,
        "start_date": datetime.date(2024, 1, 2),
        "maturity": "2024-01-09",
        "haircut": 0.02,
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "usny",
        "discount_curve_id": "USD-OIS",
    })
    # A Saturday start rolls to Monday; the overnight maturity is the next business day.
    assert (overnight.start_date, overnight.maturity) == (datetime.date(2024, 1, 8), datetime.date(2024, 1, 9))
    assert term.to_json() == Repo.example().to_json()


def call_commodity_underlying_setters_with_wire_and_host_values() -> None:
    forward = CommodityForward.builder()
    assert forward.underlying({
        "commodity_type": "Energy",
        "underlying_ticker": "CL",
        "unit": "BBL",
        "currency": Currency("USD"),
    })
    CommoditySwap.builder().underlying({
        "commodity_type": "Energy",
        "underlying_ticker": "NG",
        "unit": "MMBTU",
        "currency": "USD",
    })
    CommodityAsianOption.builder().underlying({
        "commodity_type": "Energy",
        "underlying_ticker": "CL",
        "unit": "BBL",
        "currency": "USD",
    })
    CommoditySpotOption.builder().underlying({
        "commodity_type": "Metal",
        "underlying_ticker": "GC",
        "unit": "OZ",
        "currency": "USD",
    })
    CommoditySwaption.builder().underlying({
        "commodity_type": "Energy",
        "underlying_ticker": "NG",
        "unit": "MMBTU",
        "currency": "USD",
    })


def call_bond_settlement_convention_with_all_some_and_no_keys() -> None:
    Bond.builder().settlement_convention({"settlement_days": 2, "ex_coupon_days": 0, "ex_coupon_calendar_id": None})
    Bond.builder().settlement_convention({"settlement_days": 1, "settlement_calendar_id": "ficc_gsd"})
    Bond.builder().settlement_convention({})


def call_credit_model_setters_with_wire_values_and_host_values() -> None:
    deal = StructuredCredit.builder()
    assert (
        deal.credit_model({
            "prepayment_spec": PrepaymentModelSpec.constant_cpr(0.12),
            "default_spec": DefaultModelSpec.constant_cdr(0.03),
            "recovery_spec": RecoveryModelSpec.constant(rate=0.4, lag_months=12),
            "card": None,
        })
        is deal
    )
    facility = AssetBackedFacility.builder()
    assert (
        facility.credit_model({
            "prepayment_spec": {"curve": "constant", "cpr": 0.12},
            "default_spec": {"curve": "constant", "cdr": 0.03},
            "recovery_spec": {"curve": "constant", "rate": 0.4, "lag_months": 12},
        })
        is facility
    )


def call_attribute_portfolio_pnl_with_a_config_and_its_dict() -> None:
    spec = '{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'
    with_object = attribute_portfolio_pnl(
        Portfolio.from_json(spec),
        MarketContext(),
        MarketContext(),
        "2025-01-01",
        "2025-01-02",
        "parallel",
        FinstackConfig(rounding_mode="bankers"),
    )
    with_dict = attribute_portfolio_pnl(
        Portfolio.from_json(spec),
        MarketContext(),
        MarketContext(),
        "2025-01-01",
        "2025-01-02",
        "parallel",
        {
            "rounding": {
                "mode": "bankers",
                "ingest_scale": {"overrides": {}},
                "output_scale": {"overrides": {"JPY": 0}},
            },
        },
    )
    assert with_object.total_pnl.amount == with_dict.total_pnl.amount == 0


def call_bermudan_calibration_with_each_date_form() -> None:
    swaption = (
        BermudanSwaption
        .example()
        .to_builder()
        .instrument_pricing_overrides({
            "model_config": {
                "lmm_bermudan": {
                    "displacement": 0.0,
                    "loading_profile": "linear_two_factor_v1",
                    "train_groups": 64,
                    "price_groups": 64,
                    "seed": "42",
                    "antithetic": True,
                    "min_steps_between_events": 2,
                    "basis_degree": 2,
                    "oos_lsmc": True,
                }
            }
        })
        .build()
    )
    for as_of in ("2025-01-01", datetime.date(2025, 1, 1)):
        # The empty market has no curve, which is found out only after `as_of` has been read.
        with contextlib.suppress(KeyError):
            calibrate_bermudan_lmm_base_vol(swaption, MarketContext(), as_of)


def call_cds_upfront_with_a_typed_quote_parameters_object() -> None:
    quote = CdsQuote.upfront({
        "id": "ACME-5Y",
        "entity": "ACME",
        "convention": {"currency": Currency("USD"), "doc_clause": "isda_na"},
        "pillar": {"tenor": {"count": 5, "unit": "years"}},
        "coupon_bp": 100.0,
        "upfront_fraction": -0.01,
        "upfront_basis": "actual_cash",
        "recovery_rate": 0.4,
    })
    assert quote.type == "cds_upfront"
