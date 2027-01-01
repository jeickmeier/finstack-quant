"""Calls the bindings reject; the stubs must reject them too.

Each function makes one call that raises. ``tests/test_wire_types.py`` checks that the type checker reports
every function and that every function raises, so a parameter annotated wider than its binding fails there.
"""

from __future__ import annotations

from finstack_quant.analytics import BetaResult
from finstack_quant.calibration import CdsQuote
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.models import asian_option_price
from finstack_quant.portfolio import Portfolio, attribute_portfolio_pnl
from finstack_quant.statements import ModelBuilder
from finstack_quant.statements_analytics import (
    ScenarioSet,
    compute_multiple,
    evaluate_scenario_set,
    render_check_report_text,
)
from finstack_quant.valuations.instruments import (
    AssetBackedFacility,
    Bond,
    CommodityForward,
    Deposit,
    FxSwap,
    MetricPricingOverrides,
    PriceExtras,
    Repo,
    StructuredCredit,
    price_instrument,
    validate_instrument_json,
)


def call_asian_with_retired_count() -> None:
    asian_option_price(
        {
            "spot": 100.0,
            "strike": 100.0,
            "rate": 0.05,
            "dividend_yield": 0.0,
            "time_to_expiry": 1.0,
            "volatility": 0.2,
            "option_type": "call",
        },
        12,
        "arithmetic",
    )


def call_asian_without_a_projected_forward() -> None:
    asian_option_price({
        "strike": 100.0,
        "option_type": "put",
        "averaging": "geometric",
        "volatility": 0.2,
        "payment_time": 1.5,
        "payment_df": 0.95,
        "observed_fixings": [],
        "projected_fixings": [{"time": 1.0}],
    })


def call_a_return_only_class_directly() -> None:
    BetaResult()


def call_a_factory_only_class_directly() -> None:
    Deposit()


def call_price_extras_with_stored_metric_overrides() -> None:
    PriceExtras(metric_pricing_overrides=MetricPricingOverrides())


def call_price_with_stored_metric_overrides_as_a_patch() -> None:
    price_instrument(
        Bond.example(), MarketContext(), "2025-01-01", extras={"metric_pricing_overrides": MetricPricingOverrides()}
    )


def call_validate_with_stored_metric_overrides_as_a_patch() -> None:
    validate_instrument_json(Bond.example().to_json(), metric_pricing_overrides=MetricPricingOverrides())


def call_with_a_number_for_a_date() -> None:
    builder = ModelBuilder("scenarios")
    builder.periods("2025Q1..Q2", None)
    builder.value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
    evaluate_scenario_set(builder.build(), ScenarioSet({"base": {}}), MarketContext(), 20250101, "full_snapshot")


def call_with_a_report_that_lacks_its_keys() -> None:
    render_check_report_text({"outcome": "pass"})


def call_compute_multiple_with_a_flat_dict() -> None:
    compute_multiple({"enterprise_value": 8500.0, "ebitda": 1000.0}, "ev_ebitda")


def call_with_a_misspelt_fx_swap_key() -> None:
    FxSwap.from_trade_date({
        "id": "EURUSD-SWAP-6M",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "trade_date": "2025-01-15",
        "far_tenorr": {"count": 6, "unit": "months"},
        "notional": {"amount": "1000000", "currency": "EUR"},
        "domestic_discount_curve_id": "USD-OIS",
        "foreign_discount_curve_id": "EUR-OIS",
        "base_calendar_id": "target2",
        "quote_calendar_id": "usny",
        "settlement_days": 2,
        "business_day_convention": "modified_following",
        "preserve_business_eom": False,
    })


def call_with_a_repo_collateral_that_lacks_its_type() -> None:
    Repo.term({
        "id": "REPO-GC-7D",
        "cash_amount": Money(10_000_000, "USD"),
        "collateral": {"instrument_id": "UST-10Y", "quantity": 10000.0, "market_value_id": "UST_10Y_PRICE"},
        "repo_rate": 0.0525,
        "start_date": "2024-01-02",
        "maturity": "2024-01-09",
        "haircut": 0.02,
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "usny",
        "discount_curve_id": "USD-OIS",
    })


def call_with_a_misspelt_commodity_underlying_key() -> None:
    CommodityForward.builder().underlying({
        "commodity_type": "Energy",
        "underlying_tickr": "CL",
        "unit": "BBL",
        "currency": "USD",
    })


def call_with_a_settlement_convention_key_that_does_not_exist() -> None:
    Bond.builder().settlement_convention({"settlement_days": 2, "ex_coupon_lag": 0})


def call_with_a_misspelt_deal_credit_model_key() -> None:
    StructuredCredit.builder().credit_model({"prepayment_spce": {"curve": "constant", "cpr": 0.12}})


def call_with_a_facility_credit_model_key_that_does_not_exist() -> None:
    AssetBackedFacility.builder().credit_model({
        "recovery_spec": {"curve": "constant", "rate": 0.4, "lag_months": 12},
        "loss_severity": 0.6,
    })


def call_with_a_config_that_lacks_its_rounding_policy() -> None:
    attribute_portfolio_pnl(
        Portfolio.from_json('{"id":"empty","base_currency":"USD","as_of":"2025-01-01","entities":{},"positions":[]}'),
        MarketContext(),
        MarketContext(),
        "2025-01-01",
        "2025-01-02",
        "parallel",
        {"extensions": {}},
    )


def call_cds_upfront_with_an_unknown_field() -> None:
    CdsQuote.upfront({
        "id": "ACME-5Y",
        "entity": "ACME",
        "convention": {"currency": "USD", "doc_clause": "isda_na"},
        "pillar": {"tenor": {"count": 5, "unit": "years"}},
        "coupon_bp": 100.0,
        "upfront_fraction": -0.01,
        "upfront_basis": "actual_cash",
        "recovery_rate": 0.4,
        "unrecognized": True,
    })
