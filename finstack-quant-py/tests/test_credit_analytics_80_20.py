"""End-to-end Python binding tests for the 80/20 credit-analyst upgrades."""

from __future__ import annotations

from datetime import date
import json
from typing import TYPE_CHECKING

import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.covenants import CovenantEngine
from finstack_quant.statements import (
    Adjustment,
    EcfSweepSpec,
    Evaluator,
    FinancialModelSpec,
    ForecastSpec,
    ModelBuilder,
    MonteCarloConfig,
    NormalizationConfig,
    PaymentClassSpec,
    Registry,
    WaterfallSpec,
    normalize,
)
from finstack_quant.statements_analytics import (
    CreditScoringModel,
    GoalSeekSpec,
    LboRequest,
    ParameterSpec,
    RecoveryWaterfallReport,
    ScenarioSet,
    SensitivityConfig,
    StatementCovenantSpec,
    add_leveraged_tax_schedule,
    add_working_capital_schedule,
    assess_statement_covenants,
    capital_structure_summary,
    compute_covenant_cushions,
    covenant_bridge,
    credit_assessment,
    evaluate_lbo,
    evaluate_scenario_set,
    goal_seek,
    recovery_waterfall,
    run_sensitivity,
    score_statement,
)
from finstack_quant.valuations.instruments import RevolvingCredit, TermLoan
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import projection_curve

if TYPE_CHECKING:
    from finstack_quant._wire.statements_analytics import CovenantCushionBinding

QUARTERS = ["2025Q1", "2025Q2", "2025Q3", "2025Q4"]


def _market_with_sofr(as_of: date, rate: float = 0.05) -> MarketContext:
    market = MarketContext()
    market = market.insert(
        DiscountCurve(
            "USD-OIS",
            as_of,
            [(0.0, 1.0), (1.0, 0.95), (5.0, 0.78), (10.0, 0.60)],
            interp="log_linear",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    return market.insert(projection_curve("USD-SOFR-3M", as_of, [(1.0, rate), (5.0, rate), (10.0, rate)]))


def _floating_term_loan(instrument_id: str = "TLB") -> TermLoan:
    rcf_rate = json.loads(RevolvingCredit.example().to_json())["instrument"]["spec"]["rate"]
    doc = json.loads(TermLoan.example().to_json())
    spec = doc["instrument"]["spec"]
    spec["id"] = instrument_id
    spec["currency"] = "USD"
    spec["notional_limit"] = {"amount": "1000000", "currency": "USD"}
    spec["issue_date"] = "2024-12-15"
    spec["maturity"] = "2029-12-15"
    spec["rate"] = rcf_rate
    spec["rate"]["floating"]["reset_lag_days"] = 0
    spec["discount_curve_id"] = "USD-OIS"
    return TermLoan.from_json(json.dumps(doc))


def _revolver(instrument_id: str = "RCF") -> RevolvingCredit:
    doc = json.loads(RevolvingCredit.example().to_json())
    spec = doc["instrument"]["spec"]
    spec["id"] = instrument_id
    spec["commitment"] = {"amount": "500000", "currency": "USD"}
    spec["drawn"] = {"amount": "0", "currency": "USD"}
    spec["issue_date"] = "2024-12-15"
    spec["maturity"] = "2028-12-15"
    spec["discount_curve_id"] = "USD-OIS"
    spec["rate"]["floating"]["reset_lag_days"] = 0
    spec["draw_repay_spec"] = {"deterministic": []}
    return RevolvingCredit.from_json(json.dumps(doc))


def test_slice1_revolver_liquidity_step_down_ecf_and_credit_metrics() -> None:
    rcf = _revolver("RCF")
    tl = _floating_term_loan("TLB")
    ecf = EcfSweepSpec(
        cash_measure="ebitda",
        sweep_fraction=0.50,
        facilities={"named": ["TLB"]},
        deductions=[{"type": "paid_cash_interest"}],
        step_down={
            "metric": "leverage_metric",
            "tiers": [
                {"max_threshold": 3.0, "sweep_fraction": 0.25},
                {"max_threshold": 4.0, "sweep_fraction": 0.50},
            ],
        },
    )
    assert ecf.step_down is not None
    assert len(ecf.step_down["tiers"]) == 2
    ecf.validate()

    ws = WaterfallSpec(
        priority_of_payments=[
            "fees",
            "interest",
            "amortization",
            "sweep",
            "equity",
        ],
        ecf_sweep=ecf,
        available_cash_node="cash_avail",
        minimum_cash_node="min_cash",
        distribution_gate={
            "condition": "leverage_metric <= 4.0",
        },
        revolver_liquidity={
            "facility_ids": ["RCF"],
            "auto_draw": True,
            "auto_repay": True,
        },
        payment_classes=[
            PaymentClassSpec("1L", 0, ["RCF", "TLB"]),
        ],
    )
    assert ws.minimum_cash_node == "min_cash"
    assert ws.distribution_gate is not None
    assert ws.revolver_liquidity is not None

    b = ModelBuilder("lev-credit").currency("USD").source_snapshot("lev-forecast")
    b.periods("2025Q1..Q4", None)
    b.add_debt("RCF", rcf)
    b.add_debt("TLB", tl)
    b.waterfall(ws)
    b.value_money("revenue", [(q, Money(400_000.0, "USD")) for q in QUARTERS])
    b.value_money("cogs", [(q, Money(200_000.0, "USD")) for q in QUARTERS])
    b.value_money("accounts_receivable", [(q, Money(160_000.0, "USD")) for q in QUARTERS])
    b.value_money("inventory", [(q, Money(80_000.0, "USD")) for q in QUARTERS])
    b.value_money("accounts_payable", [(q, Money(60_000.0, "USD")) for q in QUARTERS])
    b.value_money("ebitda", [(q, Money(120_000.0, "USD")) for q in QUARTERS])
    b.value_money("min_cash", [(q, Money(50_000.0, "USD")) for q in QUARTERS])
    b.value_money(
        "cash_avail",
        [
            ("2025Q1", Money(100_000.0, "USD")),
            ("2025Q2", Money(10_000.0, "USD")),
            ("2025Q3", Money(200_000.0, "USD")),
            ("2025Q4", Money(200_000.0, "USD")),
        ],
    )
    b.value_scalar("leverage_metric", [("2025Q1", 3.5), ("2025Q2", 3.5), ("2025Q3", 2.5), ("2025Q4", 2.5)])
    b.compute("rcf_undrawn", "cs.undrawn_capacity.RCF")
    b.compute("rcf_draw", "cs.revolver_draw.RCF")

    registry = Registry.with_builtins()
    assert registry.has("fin.net_debt_to_ebitda")
    assert registry.has("fin.dso")
    assert registry.has("fin.cash_conversion_cycle")
    b.add_metric_from_registry("fin.dso", registry)

    model = b.build()
    market = _market_with_sofr(date(2024, 12, 14))
    res = Evaluator().evaluate_with_market(model, market, "2024-12-14", "2024-12-14")

    # Forecast deficit in 2025Q2 triggers automatic revolver draw to restore min_cash.
    assert res.get("rcf_draw", "2025Q2") > 0.0
    assert res.get("rcf_undrawn", "2025Q2") < 500_000.0
    # fin.dso uses ttm(revenue) => complete LTM window at 2025Q4 (1,600,000).
    assert res.get("fin.dso", "2025Q4") == pytest.approx(36.5)


def test_slice2_shared_addback_basket_cap_and_quality_diagnostics() -> None:
    b = ModelBuilder("ebitda-norm")
    b.periods("2025Q1..Q1", None)
    b.value("ebitda", [("2025Q1", 100.0)])
    results = Evaluator().evaluate(b.build())

    cfg = NormalizationConfig("ebitda", "adj_ebitda")
    cfg.add_adjustment(Adjustment.fixed("syn_a", "Procurement synergies", {"2025Q1": 20.0}).with_category("synergies"))
    cfg.add_adjustment(Adjustment.fixed("syn_b", "Headcount synergies", {"2025Q1": 20.0}).with_category("synergies"))
    cfg.add_basket_cap({
        "id": "synergy_cap",
        "name": "25% Reported EBITDA Synergy Basket",
        "selector": {"type": "categories", "categories": ["synergies"]},
        "cap": {"type": "reference", "base_node": "ebitda", "fraction": 0.25},
    })
    assert len(cfg.basket_caps) == 1

    norm = normalize(results, cfg)[0]
    # 25% of reported EBITDA (100) => max add-backs = 25.0, Adjusted EBITDA = 125.0 (20% of adjusted).
    assert norm.final_value == pytest.approx(125.0)
    assert norm.total_raw_adjustments == pytest.approx(40.0)
    assert norm.total_applied_adjustments == pytest.approx(25.0)
    assert norm.total_cap_haircut == pytest.approx(15.0)
    assert norm.addbacks_share_of_adjusted == pytest.approx(0.20)
    assert len(norm.baskets) == 1
    assert norm.baskets[0]["is_capped"] is True


def test_slice3_monte_carlo_distressed_tail_breach() -> None:
    b = ModelBuilder("mc-breach")
    b.periods("2025Q1..Q2", "2025Q1")
    b.value("ebitda", [("2025Q1", 10.0)])
    b.forecast("ebitda", ForecastSpec.normal(0.0, 20.0, seed=42))
    b.value("debt", [("2025Q1", 50.0), ("2025Q2", 50.0)])
    b.compute("leverage", "ratio(debt, ebitda)")
    model = b.build()

    cfg = MonteCarloConfig(
        n_paths=100,
        seed=42,
        metrics=["ebitda", "leverage"],
        percentiles=[0.05, 0.50, 0.95],
        include_path_data=True,
        undefined_base_as_tail=True,
    )
    assert cfg.undefined_base_as_tail is True
    mc = Evaluator().evaluate_monte_carlo(model, cfg)

    strict = mc.evaluate_breach({
        "metric": "leverage",
        "direction": "above",
        "threshold": 5.0,
        "count_undefined_base_as_breach": True,
    })
    lenient = mc.evaluate_breach({
        "metric": "leverage",
        "direction": "above",
        "threshold": 5.0,
        "count_undefined_base_as_breach": False,
    })
    assert strict.n_paths == 100
    # An offline NumPy PCG64 replay of the v1 SHA-256 stream keys with
    # Box-Muller shocks gave 36 nonpositive and 14 positive sub-10 EBITDA outcomes.
    assert strict.undefined_base_paths == 36
    assert strict.breached_paths == 50
    assert lenient.breached_paths == 14
    assert strict.overall_probability == pytest.approx(0.50)
    assert lenient.overall_probability == pytest.approx(0.14)
    assert "2025Q2" in strict.by_period

    floor_breach = mc.evaluate_breach({
        "metric": "ebitda",
        "direction": "below",
        "threshold": 0.0,
    })
    assert floor_breach.overall_probability > 0.0


def test_slice4_capital_structure_upgrades_and_recovery_waterfall() -> None:
    usd = Currency("USD")
    b = ModelBuilder("cap-rec").currency("USD")
    b.periods("2025Q1..Q4", None)
    b.value_money("ebitda", [(q, Money(25_000.0, "USD")) for q in QUARTERS])
    b.value_money("capex", [(q, Money(5_000.0, "USD")) for q in QUARTERS])
    b.value_money("cash", [(q, Money(20_000.0, "USD")) for q in QUARTERS])
    b.value_money("leases", [(q, Money(50_000.0, "USD")) for q in QUARTERS])
    b.add_debt(
        "SENIOR",
        make_fixed_bond(
            "SENIOR", Money(300_000.0, usd), 0.06, date(2024, 1, 1), date(2028, 12, 31), "short_front", "USD-OIS"
        ),
    )
    b.add_debt(
        "SUB",
        make_fixed_bond(
            "SUB", Money(200_000.0, usd), 0.10, date(2024, 1, 1), date(2030, 12, 31), "short_front", "USD-OIS"
        ),
    )
    doc = json.loads(b.build().to_json())
    doc["capital_structure"]["waterfall"] = {
        "available_cash_node": "cash",
        "priority_of_payments": ["fees", "interest", "amortization"],
        "payment_classes": [
            {"id": "1L", "rank": 0, "instrument_ids": ["SENIOR"]},
            {"id": "2L", "rank": 1, "instrument_ids": ["SUB"]},
        ],
    }
    model = FinancialModelSpec.from_json(json.dumps(doc))
    results = Evaluator().evaluate(model)

    summary = capital_structure_summary(
        results,
        model,
        {
            "period": "2025Q4",
            "ebitda_node": "ebitda",
            "cash_node": "cash",
            "capex_node": "capex",
            "other_claims": [
                {
                    "id": "LEASE",
                    "kind": "finance_lease",
                    "balance_node": "leases",
                    "rank": 0,
                    "payment_class": "1L",
                }
            ],
        },
    )
    assert summary.total_debt.amount == pytest.approx(550_000.0)
    assert summary.total_liquidity is not None
    assert summary.total_liquidity.amount == pytest.approx(20_000.0)
    assert summary.total_cash_coverage is not None
    assert summary.ebitda_less_capex_coverage is not None
    assert summary.weighted_average_maturity_years is not None
    assert summary.weighted_average_cost_of_debt is not None
    assert summary.rate_mix["fixed_and_hedged_share"] == pytest.approx(0.9090909090909091)
    assert len(summary.to_pandas().columns) == 23

    report = recovery_waterfall(
        results,
        model,
        {
            "summary_config": {
                "period": "2025Q4",
                "ebitda_node": "ebitda",
                "cash_node": "cash",
            },
            "cases": [
                {"name": "downside", "valuation": {"kind": "ebitda_multiple", "multiple": 4.0}},
                {
                    "name": "base",
                    "valuation": {"kind": "enterprise_value", "amount": {"amount": "600000", "currency": "USD"}},
                },
            ],
            "admin_cost_fraction": 0.05,
            "market_prices_pct": {"SENIOR": 100.0, "SUB": 50.0},
        },
    )
    assert isinstance(report, RecoveryWaterfallReport)
    assert len(report.cases) == 2
    downside = report.cases[0]
    # Net distributable = 4.0 * 100,000 * 0.95 + 20,000 = 400,000 => SENIOR (300k) 100%, SUB (200k) 50% fulcrum.
    assert downside["fulcrum_tranche_ids"] == ["SUB"]
    assert report.to_pandas().shape[0] == 4
    assert report.to_pyarrow().num_rows == 4

    # The operating company owes the senior bond, secured by a plant. The holding
    # company, which has the cash, owes the subordinated bond.
    amount = lambda value: {"amount": str(value), "currency": "USD"}  # noqa: E731
    by_entity = recovery_waterfall(
        results=results,
        model=model,
        spec={
            "summary_config": {"period": "2025Q4", "ebitda_node": "ebitda", "cash_node": "cash"},
            "group": {
                "entities": [{"id": "HoldCo"}, {"id": "OpCo", "owner": "HoldCo"}],
                "pools": [{"id": "plant", "entity": "OpCo"}],
                "claims": {
                    "SENIOR": {
                        "liens": [{"pool": "plant", "rank": 1}],
                        "obligors": [{"entity": "OpCo", "rank": 1}],
                    },
                    "SUB": {"obligors": [{"entity": "HoldCo", "rank": 1}]},
                },
                "cash_entity": "HoldCo",
            },
            "cases": [
                {
                    "name": "downside",
                    "valuation": {
                        "kind": "group_values",
                        "entities": {"HoldCo": amount(50_000), "OpCo": amount(90_000)},
                        "pools": {"plant": amount(100_000)},
                    },
                }
            ],
        },
    )
    group_case = by_entity.cases[0]
    # Plant 100,000 and the other 90,000 for the senior bond; 50,000 and the cash
    # of 20,000 for the subordinated bond.
    assert [row["recovered"] for row in group_case["tranches"]] == [amount(190_000), amount(70_000)]
    assert group_case["residual_equity_value"] == amount(0)
    assert group_case["entity_recovery"]["entities"][0]["id"] == "HoldCo"
    assert [entity["id"] for entity in group_case["structure"]["entities"]] == ["HoldCo", "OpCo"]


def test_slice5_market_sensitivity_scenarios_horizon_goal_seek_and_covenant_cushions() -> None:
    as_of = date(2024, 12, 14)
    market = _market_with_sofr(as_of, rate=0.05)

    b = ModelBuilder("sens-credit").currency("USD").source_snapshot("credit-forecast")
    b.periods("2025Q1..Q4", None)
    b.add_debt("TLB", _floating_term_loan("TLB"))
    b.value_money("revenue", [(q, Money(100_000.0, "USD")) for q in QUARTERS])
    b.compute("interest", "cs.interest_expense.TLB")
    b.compute("ebitda", "revenue * 0.5")
    b.compute("coverage", "ebitda / interest")
    model = b.build()

    p_path = ParameterSpec.forecast_path("revenue", "multiplicative_pct", [-10.0, 10.0])
    p_rate = ParameterSpec.curve_parallel_bp("USD-SOFR-3M", "forward", [0.0, 200.0])
    assert p_path.parameter_key == "revenue@forecast"
    assert p_rate.parameter_key == "curve:forward:USD-SOFR-3M"
    assert p_path.period is None
    assert p_rate.period is None

    sens_cfg = SensitivityConfig("diagonal", [p_path, p_rate], ["interest", "coverage"])
    sens = run_sensitivity(model, sens_cfg, market, as_of, as_of)
    assert len(sens.scenarios) == 4
    rate_0 = sens.get_value(2, "interest", "2025Q2")
    rate_200 = sens.get_value(3, "interest", "2025Q2")
    assert rate_0 is not None
    assert rate_200 is not None
    assert rate_200 > rate_0

    scen = ScenarioSet(
        {"base": {}, "rate_shock": {}},
        parents={"rate_shock": "base"},
        market_shocks={
            "rate_shock": [
                {"curve_id": "USD-SOFR-3M", "curve_kind": "forward", "shift_bp": 200.0},
            ]
        },
    )
    scen_res = evaluate_scenario_set(model, scen, market, as_of, as_of)
    base_int = scen_res.get("base").get("interest", "2025Q2")
    shock_int = scen_res.get("rate_shock").get("interest", "2025Q2")
    assert shock_int > base_int

    # Horizon-extreme goal seek: solve uniform forecast-path revenue multiplier to hit min coverage == 2.5x.
    gs = goal_seek(
        model,
        GoalSeekSpec(
            driver={"kind": "forecast_path", "node": "revenue", "mode": "multiplicative_pct"},
            target={"kind": "horizon_extreme", "node": "coverage", "extreme": "min", "periods": QUARTERS},
            target_value=2.5,
            target_tolerance=1e-4,
            driver_tolerance=1e-6,
            max_iterations=80,
            search={"kind": "bracket", "lower": -50.0, "upper": 50.0},
            as_of="2024-12-14",
            observed_through="2024-12-14",
            update_model=False,
        ),
        market,
    )
    assert abs(gs.achieved_value - 2.5) <= 1e-4

    # Covenant cushions: debt = 400, ebitda = 100 => leverage = 4.0x against 5.0x max => 20% EBITDA cushion.
    cb = ModelBuilder("cov-cushion").source_snapshot("approved")
    cb.periods("2025Q1..Q2", None)
    cb.value_money("debt", [("2025Q1", Money(400.0, "USD")), ("2025Q2", Money(600.0, "USD"))])
    cb.value_money("ebitda", [("2025Q1", Money(100.0, "USD")), ("2025Q2", Money(100.0, "USD"))])
    cb.compute("leverage", "debt / ebitda")
    c_model = cb.build()
    c_res = Evaluator().evaluate_with_market(c_model, MarketContext(), "2024-12-31", "2024-12-31")
    engine = CovenantEngine.from_json(
        json.dumps({
            "specs": [
                {
                    "covenant": {
                        "covenant_type": {"kind": "max_debt_to_ebitda", "threshold": 5.0},
                        "test_frequency": {"count": 3, "unit": "months"},
                        "consequences": [],
                        "is_active": True,
                        "scope": "maintenance",
                        "label": "max_lev",
                        "cure_period_days": None,
                    },
                    "metric_id": "leverage",
                    "denominator_metric_id": "ebitda",
                }
            ],
            "windows": [],
        })
    )
    assessment = assess_statement_covenants(
        engine,
        c_model,
        c_res,
        StatementCovenantSpec(
            scope="maintenance",
            covenant_ids=["max_lev"],
            periods=["2025Q1", "2025Q2"],
            observed_through="2024-12-31",
            bindings={
                "leverage": {"node": "leverage", "unit": {"kind": "ratio"}},
                "ebitda": {"node": "ebitda", "unit": {"kind": "money", "currency": "USD"}},
            },
        ),
    )
    cushions = compute_covenant_cushions(
        assessment,
        c_res,
        [{"covenant_id": "max_lev", "numerator_node": "debt", "denominator_node": "ebitda"}],
    )
    assert len(cushions) == 2
    assert cushions[0].ebitda_cushion_fraction == pytest.approx(0.20)
    assert cushions[0].equity_cure_required == Money(0.0, "USD")
    assert cushions[0].debt_paydown_required == Money(0.0, "USD")
    assert cushions[1].passed is False
    assert cushions[1].ebitda_cushion_fraction == pytest.approx(-0.20)
    assert cushions[1].denominator_cushion_amount == Money(-20.0, "USD")
    assert cushions[1].equity_cure_required == Money(20.0, "USD")
    assert cushions[1].debt_paydown_required == Money(100.0, "USD")

    # Leverage goes from 4.0x to 6.0x on debt alone, through the 5.0x maximum.
    binding: CovenantCushionBinding = {
        "covenant_id": "max_lev",
        "numerator_node": "debt",
        "denominator_node": "ebitda",
    }
    bridge = covenant_bridge(
        before=(assessment, c_res, "2025Q1"),
        after=(assessment, c_res, "2025Q2"),
        binding=binding,
    )
    assert [bridge[key] for key in ("numerator_effect", "denominator_effect", "interaction")] == [2.0, 0.0, 0.0]
    assert (bridge["change"], bridge["before"]["headroom"], bridge["after"]["headroom"]) == (2.0, 1.0, -1.0)
    assert (bridge["before"]["outcome"], bridge["after"]["outcome"]) == ("passed", "breached")
    assert bridge["after"]["numerator"] == {"amount": "600", "currency": "USD"}
    with pytest.raises(ValueError, match="no assessment in 2025Q3"):
        covenant_bridge((assessment, c_res, "2025Q1"), (assessment, c_res, "2025Q3"), binding)
    with pytest.raises(ValueError, match="numerator_node"):
        covenant_bridge((assessment, c_res, "2025Q1"), (assessment, c_res, "2025Q2"), {"covenant_id": "max_lev"})
    with pytest.raises(TypeError):
        covenant_bridge(assessment, (assessment, c_res, "2025Q2"), binding)  # type: ignore[arg-type]


def test_slice6_ltm_scoring_lbo_irr_credit_assessment_and_templates() -> None:
    # 1. Quarterly LTM distress scoring
    sb = ModelBuilder("ltm-score").currency("USD")
    sb.periods("2025Q1..Q4", None)
    for node, val in [
        ("total_assets", 1000.0),
        ("total_debt", 600.0),
        ("current_assets", 400.0),
        ("current_liabilities", 250.0),
    ]:
        sb.value_money(node, [(q, Money(val, "USD")) for q in QUARTERS])
    sb.value_money("net_income", [(q, Money(15.0, "USD")) for q in QUARTERS])
    s_res = Evaluator().evaluate(sb.build())
    score = score_statement(
        s_res,
        "2025Q4",
        CreditScoringModel.zmijewski(),
    )
    assert score.model_probability is not None
    assert score.model_probability > 0.0

    # 2. LBO with interim dividend recap => sized_irr & funded_irr > exit-only IRR
    lb = ModelBuilder("lbo-recap").currency("USD").source_snapshot("lbo-forecast")
    lb.periods("2025..2028", "2025")
    lb.value_money(
        "ebitda",
        [
            ("2025", Money(100.0, "USD")),
            ("2026", Money(110.0, "USD")),
            ("2027", Money(115.0, "USD")),
            ("2028", Money(120.0, "USD")),
        ],
    )
    lb.value_money("total_debt", [("2025", Money(500.0, "USD")), ("2028", Money(450.0, "USD"))])
    lb.value_money("cash", [("2025", Money(0.0, "USD")), ("2028", Money(50.0, "USD"))])
    lb.value_money("dividends", [("2026", Money(50.0, "USD"))])
    lb.availability_dates("ebitda", [("2025", "2025-12-31")])
    lb.availability_dates("total_debt", [("2025", "2025-12-31")])
    lb.availability_dates("cash", [("2025", "2025-12-31")])
    lbo_model = lb.build()
    req = LboRequest.from_json(
        json.dumps({
            "cut": {"as_of": "2025-12-31", "observed_through": "2025-12-31", "currency": "USD"},
            "entry": {"basis": "as_observed", "node": "ebitda", "period": "2025", "multiple": "8"},
            "funding": {
                "date": "2025-12-31",
                "acquisition": {"kind": "cash_free_debt_free"},
                "debt": [
                    {
                        "name": "Senior",
                        "cash_proceeds": {"amount": "500", "currency": "USD"},
                        "opening_face": {"amount": "500", "currency": "USD"},
                    }
                ],
                "transaction_fees": {"amount": "0", "currency": "USD"},
                "closing_credits": {"amount": "0", "currency": "USD"},
                "sponsor_commitment": {"amount": "300", "currency": "USD"},
            },
            "exit_valuation_date": "2028-12-31",
            "exit": {"basis": "as_observed", "node": "ebitda", "period": "2028", "multiple": "9"},
            "interim_distributions_node": "dividends",
        })
    )
    lbo_res = evaluate_lbo(lbo_model, req)
    assert lbo_res.exit.sized_moic == pytest.approx(2.433333333333333)
    # Independent ACT/365F XIRR on USD -300, +50, +680 at days 0, 365 and 1096.
    assert lbo_res.exit.sized_irr == pytest.approx(0.371191564098073, abs=1e-10)
    assert lbo_res.exit.funded_irr == pytest.approx(0.371191564098073, abs=1e-10)

    # 3. EUR credit_assessment over standard taxonomy items with exact ISO currency code text
    cb = ModelBuilder("eur-credit").currency("EUR")
    cb.periods("2025Q1..Q4", None)
    cb.value_money("ebitda", [(q, Money(25_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("total_debt", [(q, Money(400_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("cash", [(q, Money(100_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("interest_expense", [(q, Money(5_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("cash_interest", [(q, Money(4_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("capex", [(q, Money(5_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("free_cash_flow", [(q, Money(10_000.0, "EUR")) for q in QUARTERS])
    cb.value_money("total_liquidity", [(q, Money(150_000.0, "EUR")) for q in QUARTERS])
    c_res = Evaluator().evaluate(cb.build())
    ca = credit_assessment(c_res, "2025Q4")
    assert ca.currency == "EUR"
    assert ca.leverage_ratio == pytest.approx(4.0)
    assert ca.net_leverage == pytest.approx(3.0)
    assert ca.cash_interest_coverage == pytest.approx(6.25)
    assert ca.ebitda_less_capex_coverage == pytest.approx(5.0)
    assert ca.fcf_to_debt == pytest.approx(0.10)
    assert ca.total_liquidity == pytest.approx(150_000.0)
    text = ca.to_text()
    assert "EUR" in text
    assert "$" not in text

    # 4. Working-capital and leveraged cash-tax schedule templates
    tb = ModelBuilder("templates-demo")
    tb.periods("2025..2026", None)
    tb.value("revenue", [("2025", 365.0), ("2026", 730.0)])
    tb.value("cogs", [("2025", 182.5), ("2026", 365.0)])
    tb.value("dso", [("2025", 40.0), ("2026", 40.0)])
    tb.value("dio", [("2025", 20.0), ("2026", 20.0)])
    tb.value("dpo", [("2025", 30.0), ("2026", 30.0)])
    tb.value("ebit", [("2025", 100.0), ("2026", 200.0)])
    tb.value("ebitda", [("2025", 100.0), ("2026", 200.0)])
    tb.value("interest_expense", [("2025", 50.0), ("2026", 40.0)])

    wc_nodes = add_working_capital_schedule(tb)
    tax_nodes = add_leveraged_tax_schedule(
        tb,
        {
            "ebit_node": "ebit",
            "interest_expense_node": "interest_expense",
            "ati_node": "ebitda",
            "interest_limit_fraction": 0.30,
            "nol_utilization_cap_fraction": 0.80,
            "statutory_tax_rate": 0.25,
            "opening_nol": 50.0,
        },
    )
    t_res = Evaluator().evaluate(tb.build())

    # 2025: AR = 40, Inv = 10, AP = 15 => NWC = 35, delta NWC = 35
    assert t_res.get(wc_nodes.ar_node, "2025") == pytest.approx(40.0)
    assert t_res.get(wc_nodes.nwc_node, "2025") == pytest.approx(35.0)
    assert t_res.get(wc_nodes.change_in_nwc_node, "2025") == pytest.approx(35.0)
    # 2025 §163(j): cap = 30% of 100 = 30 => disallowed = 20, deductible = 30, EBT = 70;
    # §172 NOL: min(50, 80% * 70 = 56) = 50 utilized => taxable = 20 => cash_taxes = 5.0
    assert t_res.get(tax_nodes.disallowed_interest_end, "2025") == pytest.approx(20.0)
    assert t_res.get(tax_nodes.nol_utilized, "2025") == pytest.approx(50.0)
    assert t_res.get(tax_nodes.cash_taxes, "2025") == pytest.approx(5.0)
    # 2026 §163(j): cap = 60, interest = 40 => 20 excess cap utilizes all 20 disallowed carryforward!
    assert t_res.get(tax_nodes.disallowed_interest_utilized, "2026") == pytest.approx(20.0)
    assert t_res.get(tax_nodes.disallowed_interest_end, "2026") == pytest.approx(0.0)
