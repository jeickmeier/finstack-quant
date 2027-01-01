"""Tests for the capital-structure Python bindings.

Covers the spec wrappers (EcfSweepSpec, PikToggleSpec, WaterfallSpec) and the
ModelBuilder extensions that attach debt instruments + waterfall configuration
to a FinancialModelSpec.
"""

from __future__ import annotations

from datetime import date
import json

import pytest

from finstack_quant import statements
from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import StubKind
from finstack_quant.core.money import Money
from finstack_quant.core.types import Rate
from finstack_quant.valuations.instruments import InterestRateSwap, TermLoan
from tests._bond_factory import make_fixed_bond

SWEEP_PRIORITIES = ["fees", "interest", "amortization", "sweep", "equity"]


def _debt_envelope_json(instrument_id: str) -> dict:
    return json.loads(
        make_fixed_bond(
            instrument_id,
            Money(25_000_000.0, Currency("USD")),
            Rate(0.05),
            date(2025, 1, 15),
            date(2030, 1, 15),
            StubKind.SHORT_FRONT,
            "USD-OIS",
        ).to_json()
    )


class TestEcfSweepSpec:
    def test_construct_with_minimum_args(self) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible")
        assert ecf.cash_measure == "ebitda"
        assert ecf.sweep_fraction == 0.5
        assert ecf.deductions == []
        assert ecf.credits == []
        assert ecf.facilities == "all_eligible"

    def test_construct_with_all_args(self) -> None:
        ecf = statements.EcfSweepSpec(
            cash_measure="ebitda",
            deductions=[
                {"type": "input", "expression": "taxes"},
                {"type": "input", "expression": "capex"},
                {"type": "input", "expression": "wc"},
                {"type": "paid_cash_interest"},
                {"type": "paid_fees"},
                {"type": "paid_scheduled_principal"},
            ],
            credits=[{"type": "input", "expression": "asset_sale_proceeds"}],
            sweep_fraction=0.75,
            facilities={"named": ["TL-A"]},
        )
        assert ecf.facilities == {"named": ["TL-A"]}
        assert ecf.deductions[3] == {"type": "paid_cash_interest"}
        assert ecf.credits == [{"type": "input", "expression": "asset_sale_proceeds"}]

    def test_rejects_unknown_fields(self) -> None:
        with pytest.raises(ValueError, match="ebitda_node"):
            statements.EcfSweepSpec(ebitda_node="ebitda", sweep_fraction=0.5, facilities="all_eligible")

    def test_json_roundtrip(self) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities={"named": ["X"]})
        restored = statements.EcfSweepSpec.from_json(ecf.to_json())
        assert restored.to_json() == ecf.to_json()

    def test_price_is_optional_and_keyword_named(self) -> None:
        assert (
            statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible").price is None
        )
        ecf = statements.EcfSweepSpec(
            cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible", price="call_schedule"
        )
        assert ecf.price == "call_schedule"
        assert statements.EcfSweepSpec.from_json(ecf.to_json()).price == "call_schedule"
        with pytest.raises(ValueError, match="at_par"):
            statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible", price="par")


class TestPikToggleSpec:
    def test_defaults_min_coupon_periods_to_zero(self) -> None:
        pik = statements.PikToggleSpec(
            liquidity_metric="cash", threshold=1e6, elections=[{"instrument_id": "TL", "pik_fraction": "1"}]
        )
        assert pik.elections == [
            {"instrument_id": "TL", "pik_fraction": "1", "notice_days": 0, "min_coupon_periods": 0}
        ]

    def test_json_roundtrip(self) -> None:
        pik = statements.PikToggleSpec(
            liquidity_metric="cash",
            threshold=1e6,
            elections=[
                {"instrument_id": "A", "pik_fraction": "0.4", "min_coupon_periods": 3},
                {"instrument_id": "B", "pik_fraction": "1"},
            ],
        )
        restored = statements.PikToggleSpec.from_json(pik.to_json())
        assert restored.to_json() == pik.to_json()


class TestPaymentClassSpec:
    def test_construct_and_roundtrip(self) -> None:
        cls = statements.PaymentClassSpec("1L", 0, ["TL-A", "TL-B"])
        assert cls.id == "1L"
        assert cls.rank == 0
        assert cls.instrument_ids == ["TL-A", "TL-B"]
        restored = statements.PaymentClassSpec.from_json(cls.to_json())
        assert restored.to_json() == cls.to_json()


class TestWaterfallSpec:
    def test_default_priority_order(self) -> None:
        ws = statements.WaterfallSpec()
        assert ws.priority_of_payments == [
            "fees",
            "interest",
            "amortization",
            "equity",
        ]
        assert not ws.has_ecf_sweep
        assert not ws.has_pik_toggle
        assert ws.available_cash_node == "cash"
        assert ws.payment_classes == []
        assert ws.mandatory_prepayment is None
        assert ws.voluntary_prepayment is None

    def test_custom_priority(self) -> None:
        priorities = ["fees", "amortization", "interest", "equity"]
        ws = statements.WaterfallSpec(priority_of_payments=priorities)
        ws.validate()
        assert ws.priority_of_payments == priorities

    def test_rejects_unknown_priority_token(self) -> None:
        with pytest.raises(ValueError, match="nonexistent"):
            statements.WaterfallSpec(priority_of_payments=["nonexistent"])

    def test_with_ecf_and_pik(self) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible")
        pik = statements.PikToggleSpec(
            liquidity_metric="cash", threshold=1e6, elections=[{"instrument_id": "TL", "pik_fraction": "1"}]
        )
        ws = statements.WaterfallSpec(priority_of_payments=SWEEP_PRIORITIES, ecf_sweep=ecf, pik_toggle=pik)
        ws.validate()
        assert ws.has_ecf_sweep
        assert ws.has_pik_toggle

    def test_validate_accepts_standard_priority(self) -> None:
        statements.WaterfallSpec(available_cash_node="cash").validate()

    @pytest.mark.parametrize("percentage", [0.0, 0.5])
    def test_validate_requires_explicit_sweep_priority(self, percentage: float) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=percentage, facilities="all_eligible")
        ws = statements.WaterfallSpec(ecf_sweep=ecf, available_cash_node="cash")
        with pytest.raises(ValueError, match="requires the `Sweep` priority"):
            ws.validate()

    def test_validate_requires_sizing_for_sweep_priority(self) -> None:
        ws = statements.WaterfallSpec(priority_of_payments=SWEEP_PRIORITIES)
        with pytest.raises(ValueError, match="requires `ecf_sweep`"):
            ws.validate()

    def test_validate_rejects_sweep_after_equity(self) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities="all_eligible")
        ws = statements.WaterfallSpec(
            priority_of_payments=["fees", "interest", "amortization", "equity", "sweep"],
            ecf_sweep=ecf,
            available_cash_node="cash",
        )
        # A sweep after equity means equity is not last, which the
        # "Equity must be the last entry" rule rejects.
        with pytest.raises(ValueError, match=r"Equity.*must be the last entry"):
            ws.validate()

    def test_json_roundtrip(self) -> None:
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.25, facilities="all_eligible")
        ws = statements.WaterfallSpec(
            priority_of_payments=SWEEP_PRIORITIES,
            available_cash_node="free_cash_flow",
            ecf_sweep=ecf,
        )
        restored = statements.WaterfallSpec.from_json(ws.to_json())
        assert restored.to_json() == ws.to_json()


class TestModelBuilderCapitalStructure:
    @pytest.fixture
    def usd(self) -> Currency:
        return Currency("USD")

    def test_bond_with_default_waterfall_appears_in_model_json(self, usd: Currency) -> None:
        b = statements.ModelBuilder("deal")
        b.add_debt(
            "BOND-001",
            make_fixed_bond(
                "BOND-001",
                Money(10_000_000.0, usd),
                0.05,
                date(2025, 1, 15),
                date(2030, 1, 15),
                "short_front",
                "USD-OIS",
            ),
        )
        b.periods("2025Q1..Q4", None)
        b.value("cash", [("2025Q1", 1.0)])
        b.waterfall(statements.WaterfallSpec())
        model = b.build()
        js = model.to_json()
        assert '"capital_structure"' in js
        assert '"waterfall"' in js
        assert '"BOND-001"' in js

    def test_canonical_swap_appears_in_model_json(self, usd: Currency) -> None:
        swap = InterestRateSwap.from_conventions({
            "id": "SWAP-001",
            "notional": Money(5_000_000.0, usd),
            "side": "pay",
            "fixed_rate": 0.04,
            "start_date": date(2025, 1, 15),
            "maturity": date(2030, 1, 15),
            "index_id": "USD-SOFR-3M",
            "discount_curve_id": "USD-OIS",
            "forward_curve_id": "USD-SOFR-3M",
        })
        b = statements.ModelBuilder("deal")
        b.add_debt("SWAP-001", swap)
        b.periods("2025Q1..Q4", None)
        b.value("x", [("2025Q1", 1.0)])
        model = b.build()
        assert '"SWAP-001"' in model.to_json()
        # The model holds the canonical instrument unchanged.
        attached = model.capital_structure["debt_instruments"][0]["spec"]
        assert attached == json.loads(swap.to_json())["instrument"]

    def test_statements_has_no_bond_or_swap_construction_helpers(self) -> None:
        for helper in ["add_bond", "add_bond_with_convention", "add_swap", "add_swap_with_conventions"]:
            assert not hasattr(statements.ModelBuilder, helper)

    def test_add_debt_passes_through_canonical_envelope(self) -> None:
        b = statements.ModelBuilder("deal")
        b.add_debt("TL-A", _debt_envelope_json("TL-A"))
        b.periods("2025Q1..Q1", None)
        b.value("x", [("2025Q1", 1.0)])
        model = b.build()
        assert '"TL-A"' in model.to_json()
        with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
            statements.ModelBuilder("deal").add_debt("TL-A", json.dumps(_debt_envelope_json("TL-A")))

    def test_reporting_currency_and_fx_policy(self) -> None:
        b = statements.ModelBuilder("deal")
        assert b.currency("EUR") is b
        b.reporting_currency("USD")
        b.fx_policy("period_end")
        b.periods("2025Q1..Q1", None)
        b.value("x", [("2025Q1", 1.0)])
        b.add_debt("T", _debt_envelope_json("T"))
        js = b.build().to_json()
        assert json.loads(js)["meta"]["currency"] == "EUR"
        assert '"reporting_currency":"USD"' in js
        assert '"fx_policy":"period_end"' in js

    def test_fx_policy_rejects_unknown_variant(self) -> None:
        b = statements.ModelBuilder("deal")
        with pytest.raises(ValueError, match="invalid fx_policy"):
            b.fx_policy("bogus_policy")

    def test_waterfall_attaches_to_model(self) -> None:
        loan = TermLoan.example()
        ecf = statements.EcfSweepSpec(cash_measure="ebitda", sweep_fraction=0.5, facilities={"named": [loan.id]})
        first_lien = statements.PaymentClassSpec("1L", 0, [loan.id])
        ws = statements.WaterfallSpec(
            priority_of_payments=SWEEP_PRIORITIES,
            ecf_sweep=ecf,
            available_cash_node="cash",
            payment_classes=[first_lien],
        )
        b = statements.ModelBuilder("deal")
        b.add_debt(loan.id, loan)
        b.waterfall(ws)
        b.periods("2025Q1..Q1", None)
        b.value("x", [("2025Q1", 1.0)])
        js = b.build().to_json()
        assert '"waterfall"' in js
        assert '"ecf_sweep"' in js

    def test_capital_structure_methods_work_before_periods(self, usd: Currency) -> None:
        """Capital-structure methods must be state-agnostic (both NeedPeriods and Ready)."""
        b = statements.ModelBuilder("deal")
        # Attach capital structure BEFORE periods
        b.add_debt(
            "B1",
            make_fixed_bond(
                "B1", Money(1_000_000.0, usd), 0.05, date(2025, 1, 15), date(2030, 1, 15), "short_front", "USD-OIS"
            ),
        )
        b.reporting_currency(usd)
        # Then transition through periods and node addition
        b.periods("2025Q1..Q1", None)
        b.value("x", [("2025Q1", 1.0)])
        model = b.build()
        assert '"B1"' in model.to_json()


class TestModelBuilderForecasts:
    def test_forecast_spec_json_roundtrip(self) -> None:
        spec = statements.ForecastSpec.growth(0.05)
        restored = statements.ForecastSpec.from_json(spec.to_json())
        assert restored.to_json() == spec.to_json()

    def test_value_scalar_and_forecast_build_model(self) -> None:
        b = statements.ModelBuilder("forecast")
        b.periods("2025Q1..Q4", "2025Q2")
        b.value_scalar("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
        b.forecast("revenue", statements.ForecastSpec.growth(0.05))
        model = b.build()
        js = model.to_json()
        assert '"node_type":"mixed"' in js
        assert '"forecast"' in js

    def test_value_money_builds_monetary_node(self) -> None:
        usd = Currency("USD")
        b = statements.ModelBuilder("money")
        b.periods("2025Q1..Q1", None)
        b.value_money("revenue", [("2025Q1", Money(100.0, usd))])
        js = b.build().to_json()
        assert '"value_type":{"type":"monetary","currency":"USD"}' in js

    def test_mixed_builder_returns_ready_builder(self) -> None:
        b = statements.ModelBuilder("mixed")
        b.periods("2025Q1..Q4", "2025Q1")
        mixed = b.mixed("revenue")
        mixed.values([("2025Q1", 100.0)])
        mixed.forecast(statements.ForecastSpec.forward_fill())
        mixed.formula("lag(revenue, 1)")
        b = mixed.build()
        model = b.build()
        assert model.has_node("revenue")

    def test_where_meta_and_builtin_metrics(self) -> None:
        b = statements.ModelBuilder("metrics")
        b.periods("2025Q1..Q1", None)
        b.value("revenue", [("2025Q1", 100.0)])
        b.value("cogs", [("2025Q1", 40.0)])
        b.compute("bonus", "revenue * 0.01")
        b.where_clause("bonus", "revenue > 50")
        b.with_meta("source", {"system": "unit-test"})
        registry = statements.Registry.with_builtins()
        b.taxonomy(statements.Taxonomy.load("corporate"))
        b.add_metric_from_registry("fin.gross_margin", registry)
        model = b.build()
        # The taxonomy derives the subtotal the metric reads.
        assert model.has_node("gross_profit")
        assert model.has_node("fin.gross_margin")
        # A named metric makes its inputs mandatory; the error lists them all.
        b = statements.ModelBuilder.from_spec(model)
        b.add_metric_from_registry("fin.debt_to_ebitda", registry)
        with pytest.raises(ValueError, match=r"'fin\.debt_to_ebitda' is missing 'total_debt', 'ebitda'"):
            b.build()
        # The whole catalogue is offered; the metrics this model cannot
        # compute are left out.
        b = statements.ModelBuilder.from_spec(model)
        b.taxonomy(statements.Taxonomy.load("corporate"))
        b.add_available_metrics(registry)
        offered = b.build()
        assert offered.has_node("fin.cogs_as_pct_revenue")
        assert not offered.has_node("fin.debt_to_ebitda")
        assert '"where_text":"revenue > 50"' in model.to_json()

    def test_metric_registry_add_metric_from_registry(self) -> None:
        registry = statements.Registry.with_builtins()
        # The earnings subtotals are taxonomy items, not metrics.
        assert not registry.has("fin.gross_profit")
        assert registry.has("fin.gross_margin")
        b = statements.ModelBuilder("metric")
        b.periods("2025Q1..Q1", None)
        b.value("revenue", [("2025Q1", 100.0)])
        b.value("cogs", [("2025Q1", 40.0)])
        b.taxonomy(statements.Taxonomy.load("corporate"))
        b.add_metric_from_registry("fin.gross_margin", registry)
        model = b.build()
        assert model.has_node("gross_profit")
        assert model.has_node("fin.gross_margin")

    def test_taxonomy_lists_standard_items_and_round_trips(self) -> None:
        assert statements.Taxonomy.builtin_ids() == ["corporate"]
        taxonomy = statements.Taxonomy.load("corporate")
        assert taxonomy.id == "corporate"
        items = {item["id"]: item for item in taxonomy.items}
        assert len(items) == 48
        assert items["ebitda"]["derivation"] == "ebit + depreciation_amortization"
        assert items["cash"]["kind"] == "stock"
        assert "net sales" in items["revenue"]["aliases"]
        assert statements.Taxonomy.from_json(taxonomy.to_json()).to_json() == taxonomy.to_json()
        with pytest.raises(KeyError, match="corporate"):
            statements.Taxonomy.load("banking")
        document = json.loads(taxonomy.to_json())
        document["items"][0]["derivation"] = "not_an_item + 1"
        with pytest.raises(ValueError, match="not an item"):
            statements.Taxonomy.from_json(json.dumps(document))

    def test_financial_model_from_json_runs_semantic_validation(self) -> None:
        with pytest.raises(ValueError, match="Model must have at least one period"):
            statements.FinancialModelSpec.from_json(
                '{"schema_version":1,"id":"bad","periods":{"calendar": "gregorian", "periods": []},"nodes":{}}'
            )


def test_pik_elections_are_required_and_checked() -> None:
    with pytest.raises(TypeError):
        statements.PikToggleSpec("cash", 1.0)
    with pytest.raises(ValueError, match="elections"):
        statements.PikToggleSpec(liquidity_metric="cash", threshold=1.0)
    with pytest.raises(ValueError, match="target_instrument_ids"):
        statements.PikToggleSpec(liquidity_metric="cash", threshold=1.0, target_instrument_ids=["TL"])
    for payload in [
        '{"liquidity_metric":"cash","threshold":1.0}',
        '{"liquidity_metric":"cash","threshold":1.0,"elections":null}',
    ]:
        with pytest.raises(ValueError, match=r"field|sequence"):
            statements.PikToggleSpec.from_json(payload)
    with pytest.raises(ValueError, match="elections"):
        statements.PikToggleSpec(liquidity_metric="cash", threshold=1.0, elections=[]).validate()
    with pytest.raises(ValueError, match="pik_fraction"):
        statements.PikToggleSpec(
            liquidity_metric="cash",
            threshold=1.0,
            elections=[{"instrument_id": "TL", "pik_fraction": "1.5"}],
        ).validate()
    with pytest.raises(ValueError, match="finite"):
        statements.PikToggleSpec(
            liquidity_metric="cash", threshold=float("nan"), elections=[{"instrument_id": "TL", "pik_fraction": "1"}]
        ).validate()
    explicit = statements.PikToggleSpec(
        liquidity_metric="cash", threshold=1.0, elections=[{"instrument_id": "TL", "pik_fraction": "1"}]
    )
    explicit.validate()
    assert explicit.elections[0]["instrument_id"] == "TL"


def _called_loan() -> TermLoan:
    """A 20m zero-coupon loan callable at 101 for the whole of 2025."""
    return (
        TermLoan
        .builder()
        .id("TL")
        .currency("USD")
        .notional_limit(Money(20_000_000.0, "USD"))
        .issue_date(date(2025, 1, 1))
        .maturity(date(2030, 1, 1))
        .rate(0.0)
        .frequency("1Y")
        .quote_compounding("periodic(1)")
        .day_count("30_360")
        .yield_basis("act_365f")
        .business_day_convention("unadjusted")
        .stub("none")
        .amortization("none")
        .coupon_type("cash")
        .settlement_days(0)
        .discount_curve_id("USD-OIS")
        .call_schedule({"calls": [{"date": "2025-01-01", "price_pct_of_par": 101.0}]})
        .build()
    )


def _prepaying_model(price: str | None) -> statements.FinancialModelSpec:
    prepayment: dict[str, object] = {"amount": "request", "facilities": "all_eligible"}
    if price is not None:
        prepayment["price"] = price
    builder = statements.ModelBuilder("prepaying").periods("2025Q1..Q1", None)
    builder.value("cash", [("2025Q1", 10_100_000.0)])
    builder.value("request", [("2025Q1", 20_000_000.0)])
    builder.add_debt("TL", _called_loan())
    builder.waterfall(
        statements.WaterfallSpec(
            priority_of_payments=["fees", "interest", "amortization", "voluntary_prepayment", "equity"],
            available_cash_node="cash",
            voluntary_prepayment=prepayment,
        )
    )
    return builder.build()


def test_called_loan_prepayment_pays_the_elected_price() -> None:
    # At 101, 10.10m repays 10.00m and pays 0.10m of premium.
    flows = statements.Evaluator().evaluate(_prepaying_model("call_schedule")).cs_cashflows
    assert flows.get_component("voluntary_prepayment", "TL", "2025Q1") == 10_000_000.0
    assert flows.get_component("prepayment_premium", "TL", "2025Q1") == 100_000.0
    assert "Prepayment premium" in [text.get_text() for text in flows.plot().get_legend().get_texts()]

    at_par = statements.Evaluator().evaluate(_prepaying_model("at_par")).cs_cashflows
    assert at_par.get_component("voluntary_prepayment", "TL", "2025Q1") == 10_100_000.0
    assert at_par.get_component("prepayment_premium", "TL", "2025Q1") == 0.0
    assert "Prepayment premium" not in [text.get_text() for text in at_par.plot().get_legend().get_texts()]


def test_called_loan_prepayment_needs_a_price() -> None:
    with pytest.raises(ValueError, match="call schedule"):
        statements.Evaluator().evaluate(_prepaying_model(None))


def test_upfront_fee_amortizes_outside_interest() -> None:
    # The Rust statement tests derive these amounts: a 2% fee on 10m at 8% for
    # three years, a quarter of the loan repaid at the end of the second quarter.
    loan = (
        TermLoan
        .builder()
        .id("TL")
        .currency("USD")
        .notional_limit(Money(10_000_000.0, "USD"))
        .issue_date(date(2025, 1, 1))
        .maturity(date(2028, 1, 1))
        .rate(0.08)
        .frequency("1Y")
        .quote_compounding("periodic(1)")
        .day_count("30_360")
        .yield_basis("act_365f")
        .business_day_convention("unadjusted")
        .stub("none")
        .amortization("none")
        .coupon_type("cash")
        .settlement_days(0)
        .discount_curve_id("USD-OIS")
        .upfront_fee({"amount": Money(200_000.0, "USD")})
        .oid_eir({"integral_fees": ["upfront_and_origination"]})
        .build()
    )
    builder = statements.ModelBuilder("fee").periods("2025Q1..Q2", None)
    # The first quarter's cash pays the fee itself.
    builder.value("cash", [("2025Q1", 200_000.0), ("2025Q2", 2_500_000.0)])
    builder.add_debt("TL", loan)
    builder.waterfall(
        statements.WaterfallSpec(
            priority_of_payments=["fees", "interest", "amortization", "voluntary_prepayment", "equity"],
            available_cash_node="cash",
            voluntary_prepayment={"amount": "cash", "facilities": "all_eligible"},
        )
    )
    builder.compute("book_interest", "cs.interest_expense.TL + cs.oid_amortization.TL + cs.oid_write_off.TL")
    result = statements.Evaluator().evaluate(builder.build())

    flows = result.cs_cashflows
    expected = {
        "oid_amortization": [15_074.91, 15_242.41],
        "oid_write_off": [0.0, 42_420.67],
        "unamortized_oid": [184_925.09, 127_262.01],
        "interest_expense": [0.0, 0.0],
    }
    for component, amounts in expected.items():
        actual = [flows.get_component(component, "TL", period) for period in ("2025Q1", "2025Q2")]
        assert actual == pytest.approx(amounts, abs=0.01), component
    assert result.get("book_interest", "2025Q2") == pytest.approx(57_663.08, abs=0.01)


def _quarterly_loan() -> TermLoan:
    # 10m at 6% on 30/360: 150,000 a quarter, and 12,500 for each 50 bp.
    return (
        TermLoan
        .builder()
        .id("TL")
        .currency("USD")
        .notional_limit(Money(10_000_000.0, "USD"))
        .issue_date(date(2025, 1, 1))
        .maturity(date(2030, 1, 1))
        .rate(0.06)
        .frequency("3M")
        .quote_compounding("periodic(4)")
        .day_count("30_360")
        .yield_basis("act_365f")
        .business_day_convention("unadjusted")
        .stub("none")
        .amortization("none")
        .coupon_type("cash")
        .settlement_days(0)
        .discount_curve_id("USD-OIS")
        .build()
    )


def test_pricing_grid_and_default_interest_reprice_a_loan() -> None:
    quarters = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    builder = statements.ModelBuilder("pricing").periods("2025Q1..Q4", None)
    builder.value("leverage", list(zip(quarters, [4.5, 4.0, 4.0, 4.0], strict=True)))
    builder.value("cash", list(zip(quarters, [0.0, 100_000.0, 500_000.0, 500_000.0], strict=True)))
    builder.add_debt("TL", _quarterly_loan())
    builder.pricing_grid(
        grid={
            "facilities": "all_eligible",
            "metric": "leverage",
            "tiers": [
                {"max_threshold": 4.0, "margin_delta_bp": "0"},
                {"margin_delta_bp": "50"},
            ],
        }
    )
    builder.default_rate(default_rate={"facilities": {"named": ["TL"]}, "margin_step_bp": "200"})
    builder.waterfall(
        statements.WaterfallSpec(
            priority_of_payments=["fees", "interest", "amortization", "equity"],
            available_cash_node="cash",
        )
    )
    flows = statements.Evaluator().evaluate(builder.build()).cs_cashflows

    # 6.0%, 6.5% on the grid, then 8.0% while 50,000 is in arrears.
    due = [flows.get_component("scheduled_cash_interest_due", "TL", period) for period in quarters]
    assert due == pytest.approx([0.0, 150_000.0, 162_500.0, 200_000.0], abs=0.01)
    assert flows.pricing_changes["2025Q1"] == [
        {
            "instrument_id": "TL",
            "source": "pricing_grid",
            "effective_date": "2025-04-01",
            "margin_delta_bp": "50",
            "commitment_fee_delta_bp": "0",
        }
    ]
    sources = [(row["source"], row["margin_delta_bp"]) for row in flows.pricing_changes["2025Q2"]]
    assert sources == [("pricing_grid", "0"), ("default_interest", "200")]


def test_pricing_grid_without_an_open_last_tier_is_rejected() -> None:
    builder = statements.ModelBuilder("pricing").periods("2025Q1..Q2", None)
    builder.value("leverage", [("2025Q1", 4.0), ("2025Q2", 4.0)])
    builder.add_debt("TL", _quarterly_loan())
    builder.pricing_grid({
        "facilities": "all_eligible",
        "metric": "leverage",
        "tiers": [{"max_threshold": 4.0, "margin_delta_bp": "0"}],
    })
    with pytest.raises(ValueError, match="last tier"):
        builder.build()


def _refinancing_model(leverage: float) -> statements.ModelBuilder:
    # A 9.8m loan matures on 1 Oct 2025; its replacement pays a 2% fee.
    quarters = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]
    builder = statements.ModelBuilder("refinancing").periods("2025Q1..Q4", None)
    builder.value("leverage", [(period, leverage) for period in quarters])
    builder.value("cash", [(period, 1_000_000.0) for period in quarters])
    for name, amount, issue, maturity, fee in (
        ("OLD", 9_800_000, date(2025, 1, 1), date(2025, 10, 1), 0.0),
        ("NEW", 12_000_000, date(2025, 10, 1), date(2030, 10, 1), 0.02),
    ):
        loan = (
            TermLoan
            .builder()
            .id(name)
            .currency("USD")
            .notional_limit(Money(amount, "USD"))
            .issue_date(issue)
            .maturity(maturity)
            .rate(0.06)
            .frequency("3M")
            .quote_compounding("periodic(4)")
            .day_count("30_360")
            .yield_basis("act_365f")
            .business_day_convention("unadjusted")
            .stub("none")
            .amortization("none")
            .coupon_type("cash")
            .settlement_days(0)
            .discount_curve_id("USD-OIS")
            .upfront_fee({"fraction_of_commitment": fee})
            .build()
        )
        builder.add_debt(name, loan)
    builder.waterfall(
        statements.WaterfallSpec(
            priority_of_payments=["fees", "interest", "amortization", "equity"],
            available_cash_node="cash",
        )
    )
    return builder


@pytest.mark.parametrize(
    ("leverage", "status", "new_debt", "arrears"),
    [(5.0, "issued", 10_000_000.0, 0.0), (5.1, "gate_failed", 0.0, 8_947_000.0)],
)
def test_refinancing_depends_on_the_previous_close(
    leverage: float, status: str, new_debt: float, arrears: float
) -> None:
    builder = _refinancing_model(leverage)
    builder.refinancing(
        refinancing={
            "retires": "OLD",
            "replacement": "NEW",
            "gate": {"metric": "leverage", "limit": {"at_most": 5.0}},
        }
    )
    flows = statements.Evaluator().evaluate(builder.build()).cs_cashflows
    (outcome,) = flows.refinancings["2025Q4"]
    assert (outcome["status"], outcome["gate_value"], outcome["date"]) == (status, leverage, "2025-10-01")
    assert flows.get_component("debt_balance", "NEW", "2025Q4") == pytest.approx(new_debt, abs=0.01)
    assert flows.get_component("principal_arrears", "OLD", "2025Q4") == pytest.approx(arrears, abs=0.01)


def test_refinancing_names_an_unknown_replacement() -> None:
    builder = _refinancing_model(4.0)
    builder.refinancing({"retires": "OLD", "replacement": "OTHER"})
    with pytest.raises(ValueError, match="'OTHER'"):
        builder.build()
