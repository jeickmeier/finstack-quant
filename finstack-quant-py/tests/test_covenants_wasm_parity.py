"""Typed covenants surface: Python results against the cross-host fixtures.

``finstack-quant-wasm/tests/facade/covenants_parity.test.mjs`` computes every
case below through the WASM facade and pins the values in
``finstack-quant-wasm/tests/facade/parity/covenants_parity.json``. The same
inputs go through the Python bindings here and must give the same JSON.
Floats compare to 1e-12 relative, the native-vs-wasm32 allowance of
INVARIANTS.md §2.1.
"""

from __future__ import annotations

from collections.abc import Callable
from decimal import Decimal
import json
import math
from pathlib import Path
import re
from typing import Any

import pandas as pd
import pytest

from finstack_quant import covenants
from finstack_quant.core.dates import Tenor
from finstack_quant.covenants import (
    ConsequenceConflictPolicy,
    Covenant,
    CovenantConsequence,
    CovenantEngine,
    CovenantForecastConfig,
    CovenantSpec,
    CovenantTemplate,
    CovenantType,
    CovenantWaiver,
    SpringingCondition,
    ThresholdSchedule,
)

GOLDEN: dict[str, Any] = json.loads(
    (Path(__file__).parents[2] / "finstack-quant-wasm/tests/facade/parity/covenants_parity.json").read_text()
)

SERIES = pd.DataFrame(
    {"debt_to_ebitda": [4.8, 4.0, 4.4], "ebitda": [100.0, 110.0, 105.0]},
    index=["2026-06-30", "2026-03-31", "2026-09-30"],
)
QUARTERLY = Tenor.parse("3M")
CONFLICT_POLICY = ConsequenceConflictPolicy(
    rate_increase="cumulative",
    cash_sweep="max_fraction",
    cash_trap="max_fraction",
    accelerate_maturity="earliest_date",
)
DET_CONFIG = CovenantForecastConfig.deterministic("maintenance")
ANALYTIC_CONFIG = CovenantForecastConfig.analytic("maintenance", 0.2, "2025-12-31", 0.2)
MC_CONFIG = CovenantForecastConfig.monte_carlo("maintenance", 0.2, "2025-12-31", 2000, 7, True, 0.2)


def _terms(label: str, scope: str = "maintenance", cure_period_days: int | None = None) -> dict[str, Any]:
    return {
        "label": label,
        "scope": scope,
        "test_frequency": {"count": 3, "unit": "months"},
        "is_active": True,
        "cure_period_days": cure_period_days,
        "consequences": [],
    }


def _lbo_template() -> CovenantTemplate:
    return CovenantTemplate.lbo_standard(
        debt_to_ebitda={
            "terms": _terms("max_debt_ebitda"),
            "metric_id": "debt_to_ebitda",
            "denominator_metric_id": "ebitda",
            "threshold": 5.0,
        },
        interest_coverage={
            "terms": _terms("min_interest_coverage"),
            "metric_id": "interest_coverage",
            "denominator_metric_id": "interest_expense",
            "threshold": 1.5,
        },
        fixed_charge_coverage={
            "terms": _terms("min_fcc"),
            "metric_id": "fixed_charge_coverage",
            "denominator_metric_id": "fixed_charges",
            "threshold": 1.2,
        },
        max_capex={"terms": _terms("max_capex"), "metric_id": "capex", "threshold": Decimal("10000000")},
        conflict_policy=CONFLICT_POLICY,
    )


def _cov_lite_template() -> CovenantTemplate:
    return CovenantTemplate.cov_lite(
        total_leverage={
            "terms": _terms("max_total_leverage", "incurrence"),
            "metric_id": "total_leverage",
            "denominator_metric_id": "ebitda",
            "threshold": 7.0,
        },
        senior_leverage={
            "terms": _terms("max_senior_leverage", "incurrence"),
            "metric_id": "senior_leverage",
            "denominator_metric_id": "ebitda",
            "threshold": 4.5,
        },
        negative_restriction={"terms": _terms("negative", "incurrence"), "description": "No additional senior debt"},
        conflict_policy=CONFLICT_POLICY,
    )


def _real_estate_template() -> CovenantTemplate:
    return CovenantTemplate.real_estate(
        min_dscr={
            "terms": _terms("min_dscr"),
            "metric_id": "dscr",
            "denominator_metric_id": "debt_service",
            "threshold": 1.25,
        },
        min_debt_yield={
            "terms": _terms("min_debt_yield"),
            "metric_id": "debt_yield",
            "denominator_metric_id": "debt",
            "threshold": 0.08,
        },
        max_ltv={
            "terms": _terms("max_ltv"),
            "metric_id": "ltv",
            "denominator_metric_id": "property_value",
            "threshold": 0.65,
        },
        conflict_policy=CONFLICT_POLICY,
    )


def _project_finance_template() -> CovenantTemplate:
    return CovenantTemplate.project_finance(
        dscr_tiers={
            "metric_id": "dscr",
            "denominator_metric_id": "debt_service",
            "default_dscr": 1.15,
            "default_terms": _terms("min_dscr_default"),
            "lockup_dscr": 1.3,
            "lockup_terms": _terms("min_dscr_lockup"),
        },
        min_liquidity={"terms": _terms("min_liquidity"), "metric_id": "liquidity", "threshold": Decimal("5000000")},
        max_net_leverage={
            "terms": _terms("max_net_debt_ebitda"),
            "metric_id": "net_debt_to_ebitda",
            "denominator_metric_id": "ebitda",
            "threshold": 4.0,
        },
        conflict_policy=CONFLICT_POLICY,
    )


def wire(value: Any) -> Any:
    """The JSON a WASM caller sees for a Python binding value."""
    if hasattr(value, "to_json"):
        return json.loads(value.to_json())
    if isinstance(value, dict):
        return {key: wire(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [wire(item) for item in value]
    return value


DECIMAL = re.compile(r"-?\d+(\.\d+)?")


def assert_same(actual: Any, expected: Any, path: str = "$") -> None:
    """Structural equality with a 1e-12 relative allowance on floats."""
    if isinstance(expected, dict):
        assert isinstance(actual, dict), path
        assert sorted(actual) == sorted(expected), f"{path}: {sorted(actual)} != {sorted(expected)}"
        for key in expected:
            assert_same(actual[key], expected[key], f"{path}.{key}")
    elif isinstance(expected, list):
        assert isinstance(actual, list), path
        assert len(actual) == len(expected), path
        for index, (left, right) in enumerate(zip(actual, expected, strict=True)):
            assert_same(left, right, f"{path}[{index}]")
    elif isinstance(expected, str) and isinstance(actual, str) and DECIMAL.fullmatch(expected):
        # Exact-decimal text of an f64 result (``Money.amount``): same allowance as a float.
        assert DECIMAL.fullmatch(actual), path
        assert math.isclose(float(actual), float(expected), rel_tol=1e-12, abs_tol=1e-12), (
            f"{path}: {actual} != {expected}"
        )
    elif isinstance(expected, bool) or expected is None or isinstance(expected, str):
        assert actual == expected, f"{path}: {actual!r} != {expected!r}"
    else:
        assert isinstance(actual, (int, float)), path
        assert not isinstance(actual, bool), path
        assert math.isclose(actual, expected, rel_tol=1e-12, abs_tol=1e-12), f"{path}: {actual} != {expected}"


def leverage(cure_period_days: int | None = None, *, scope: str = "maintenance") -> Covenant:
    return Covenant(CovenantType.max_debt_to_ebitda(4.5), "max_leverage", scope, QUARTERLY, True, cure_period_days)


def leverage_spec(cure_period_days: int | None = None) -> CovenantSpec:
    return CovenantSpec.with_metric(leverage(cure_period_days), "debt_to_ebitda").with_denominator_metric("ebitda")


def _covenant_types() -> Any:
    return wire([
        CovenantType.max_debt_to_ebitda(4.5),
        CovenantType.min_interest_coverage(2.0),
        CovenantType.min_fixed_charge_coverage(1.2),
        CovenantType.max_total_leverage(6.0),
        CovenantType.max_senior_leverage(4.0),
        CovenantType.min_asset_coverage(1.5),
        CovenantType.negative("no additional senior debt"),
        CovenantType.affirmative("deliver audited financials within 90 days"),
        CovenantType.custom("net_working_capital", "minimum", Decimal("25")),
        CovenantType.custom("capex_to_sales", "maximum", 0.08),
        CovenantType.basket("restricted_payments", Decimal("5000000")),
        CovenantType.min_dscr(1.25),
        CovenantType.max_net_debt_to_ebitda(3.5),
        CovenantType.max_capex(Decimal("10000000")),
        CovenantType.min_liquidity(Decimal("2500000")),
        CovenantType.max_ltv(0.65),
        CovenantType.min_debt_yield(0.08),
    ])


def _consequences() -> Any:
    return wire([
        CovenantConsequence.default(),
        CovenantConsequence.rate_increase(Decimal("200")),
        CovenantConsequence.cash_sweep(Decimal("0.5")),
        CovenantConsequence.block_distributions(),
        CovenantConsequence.require_collateral("first lien on receivables"),
        CovenantConsequence.accelerate_maturity("2027-12-31"),
        CovenantConsequence.draw_stop(),
        CovenantConsequence.cash_trap(trap_fraction=Decimal("0.5"), reserve_id="dsra"),
    ])


def _covenant_modifiers() -> Any:
    base = leverage()
    return wire([
        base,
        leverage(30),
        leverage(None),
        base.with_consequence(CovenantConsequence.rate_increase(Decimal("200"))),
        leverage(scope="incurrence"),
        base.with_springing_condition(SpringingCondition("revolver_utilization", "minimum", 0.35)),
    ])


def _spec_modifiers() -> Any:
    net_leverage = CovenantSpec.with_metric(
        Covenant(CovenantType.max_net_debt_to_ebitda(3.5), "max_net_leverage", "maintenance", QUARTERLY, True, None),
        "net_debt",
    ).with_denominator_metric("ebitda")
    qualitative = CovenantSpec.qualitative(
        Covenant(CovenantType.negative("no new liens"), "neg_liens", "maintenance", QUARTERLY, True, None)
    )
    schedule = ThresholdSchedule([("2026-01-01", 4.5), ("2026-07-01", 4.0)])
    return {
        "qualitative": wire(qualitative),
        "with_metric": wire([leverage_spec(), net_leverage]),
        "with_denominator_metric": wire(net_leverage.with_denominator_metric("adjusted_ebitda")),
        "with_threshold_schedule": wire(leverage_spec().with_threshold_schedule(schedule)),
        "threshold_for": [
            schedule.threshold_for(date) for date in ("2025-12-31", "2026-01-01", "2026-06-30", "2026-07-01")
        ],
    }


def _engine_evaluate() -> Any:
    engine = CovenantEngine.from_template(_cov_lite_template())
    return {
        "pass": wire(
            engine.evaluate(
                {"total_leverage": 5.0, "senior_leverage": 3.0, "ebitda": 100.0}, "2026-03-31", "incurrence"
            )
        ),
        "breach": wire(
            engine.evaluate(
                {"total_leverage": 7.5, "senior_leverage": 3.0, "ebitda": 100.0}, "2026-03-31", "incurrence"
            )
        ),
        "specs": wire(engine.specs),
        "waivers": wire(engine.waivers),
        "breach_history": wire(engine.breach_history),
    }


def _engine_track() -> Any:
    engine = CovenantEngine()
    engine.add_spec(leverage_spec(30))
    engine.validate()
    breached = wire(engine.evaluate_and_track({"debt_to_ebitda": 5.0, "ebitda": 100.0}, "2026-03-31", "maintenance"))
    history = wire(engine.breach_history)
    tracking_log = wire(engine.tracking_log)
    engine.add_waiver(
        CovenantWaiver("max_leverage", "2026-06-01", amended_threshold=5.5, description="amendment no. 1")
    )
    amended = wire(engine.evaluate({"debt_to_ebitda": 5.0, "ebitda": 100.0}, "2026-06-30", "maintenance"))
    restored = CovenantEngine.from_json(engine.to_json())
    return {
        "breached": breached,
        "history": history,
        "tracking_log": tracking_log,
        "amended": amended,
        "waivers": wire(restored.waivers),
        "engine": wire(restored),
    }


def _engine_evaluate_series() -> Any:
    """Group the long frame back into the ``{as_of, reports}`` rows Rust (and WASM) return."""
    engine = CovenantEngine([leverage_spec()])
    frame = engine.evaluate_series(SERIES, "maintenance")
    rows: list[dict[str, Any]] = []
    for record in frame.to_records():
        if not rows or rows[-1]["as_of"] != record["as_of"]:
            rows.append({"as_of": record["as_of"], "reports": {}})
        rows[-1]["reports"][record["covenant"]] = {
            key: record[key]
            for key in (
                "covenant_type",
                "outcome",
                "actual_value",
                "threshold",
                "threshold_source",
                "headroom",
                "headroom_raw",
                "details",
            )
        }
    return rows


def _forecast() -> Any:
    engine = CovenantEngine([leverage_spec()])
    return {
        "deterministic": wire(covenants.forecast_covenant(leverage_spec(), SERIES, DET_CONFIG)),
        "stochastic": wire(covenants.forecast_covenant(leverage_spec(), SERIES, ANALYTIC_CONFIG)),
        "monte_carlo": wire(covenants.forecast_covenant(leverage_spec(), SERIES, MC_CONFIG)),
        "breaches": wire(covenants.forecast_breaches(engine, SERIES, DET_CONFIG)),
        "breaches_stochastic": wire(covenants.forecast_breaches(engine, SERIES, ANALYTIC_CONFIG)),
        "with_scope": wire(CovenantForecastConfig.analytic("incurrence", 0.2, "2025-12-31", 0.05)),
    }


CASES: dict[str, Callable[[], Any]] = {
    "covenant_types": _covenant_types,
    "consequences": _consequences,
    "covenant_modifiers": _covenant_modifiers,
    "spec_modifiers": _spec_modifiers,
    "templates": lambda: wire([
        covenants.covenant_template(_lbo_template()),
        covenants.covenant_template(_cov_lite_template()),
        covenants.covenant_template(_real_estate_template()),
        covenants.covenant_template(_project_finance_template()),
    ]),
    "engine_evaluate": _engine_evaluate,
    "engine_track_waive_and_round_trip": _engine_track,
    "engine_evaluate_series": _engine_evaluate_series,
    "forecast": _forecast,
}


def test_python_cases_cover_the_fixture_file() -> None:
    assert sorted(CASES) == sorted(GOLDEN)


@pytest.mark.parametrize("name", sorted(set(CASES) - {"engine_evaluate_series"}))
def test_python_matches_the_wasm_fixture(name: str) -> None:
    assert_same(CASES[name](), GOLDEN[name])


def test_evaluate_series_frame_holds_the_rust_reports() -> None:
    """Python flattens Rust ``evaluate_series`` rows; the flattened fields must match WASM's."""
    expected = [
        {
            "as_of": row["as_of"],
            "reports": {
                key: {
                    field: report.get(field)
                    for field in (
                        "covenant_type",
                        "outcome",
                        "actual_value",
                        "threshold",
                        "threshold_source",
                        "headroom",
                        "headroom_raw",
                        "details",
                    )
                }
                for key, report in row["reports"].items()
            },
        }
        for row in GOLDEN["engine_evaluate_series"]
    ]
    assert_same(_engine_evaluate_series(), expected)


def test_series_validation_is_rust_owned() -> None:
    spec = leverage_spec()
    with pytest.raises(ValueError, match="metric series must contain at least one dated row"):
        covenants.forecast_covenant(spec, SERIES.iloc[0:0], DET_CONFIG)
    with pytest.raises(ValueError, match="metric series contains duplicate date 2026-06-30"):
        covenants.forecast_covenant(spec, pd.concat([SERIES.iloc[[0]], SERIES.iloc[[0]]]), DET_CONFIG)
    missing = covenants.forecast_covenant(spec, SERIES[["ebitda"]], DET_CONFIG)
    assert missing.outcomes == ["incomplete"] * 3


def test_forecast_config_json_rejects_missing_and_unknown_fields() -> None:
    with pytest.raises(ValueError, match="missing field"):
        CovenantForecastConfig.from_json("{}")
    with pytest.raises(ValueError, match="unknown field"):
        CovenantForecastConfig.from_json('{"paths": 10}')
    with pytest.raises(ValueError, match="reference_date"):
        CovenantForecastConfig.from_json(
            '{"scope":"maintenance","mode":{"kind":"analytic","volatility":0.2},"breach_probability_cutoff":0.05}'
        )


def test_headroom_raw_retains_metric_units() -> None:
    engine = CovenantEngine([leverage_spec()])
    report = engine.evaluate({"debt_to_ebitda": 5.0, "ebitda": 100.0}, "2026-03-31", "maintenance")["max_leverage"]
    assert report.headroom_raw == -0.5
    assert report.headroom == pytest.approx(-0.1111111111111111, abs=1e-15)


def test_forecast_probabilities_match_independent_lognormal_reference() -> None:
    # Closed-form lognormal upper-tail values for h=4.5, sigma=0.2, ref=2025-12-31,
    # ACT/365.25 (90, 181, 273 days) with b=(4.0, 4.8, 4.4), computed externally via erfc.
    expected = [0.108224268666277, 0.650993781376768, 0.414328666868808]
    forecasts = _forecast()
    analytic = forecasts["stochastic"]["breach_probability"]
    mc = forecasts["monte_carlo"]["breach_probability"]
    mc_se = forecasts["monte_carlo"]["breach_probability_stderr"]
    assert analytic == pytest.approx(expected, abs=1e-12)
    for p_mc, se, p_ref in zip(mc, mc_se, expected, strict=True):
        assert se > 0.0
        assert abs(p_mc - p_ref) <= 4.0 * se
