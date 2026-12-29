"""Check deterministic growth and elementary math through the public Statements DSL."""

import pytest

from finstack_quant import statements as s, statements_analytics as sa
from finstack_quant.core.money import Money

_Q1 = "2025Q1"


def _model(formula: str) -> s.FinancialModelSpec:
    builder = s.ModelBuilder("rates")
    builder.periods("2025Q1..2025Q1")
    builder.value_scalar("seed", [(_Q1, 10.0)])
    builder.value_scalar("tiny", [(_Q1, 5e-324)])
    builder.value_money("usd", [(_Q1, Money(100.0, "USD"))])
    builder.compute("gone", "lag(seed, 1)")
    builder.compute("result", formula)
    return builder.build()


# Statements tests/functions/nan_handling_tests.rs uses 120-digit powers of
# exact binary64 inputs. Core tests/data/elementary.rs supplies exact controls.
@pytest.mark.parametrize(
    ("formula", "expected"),
    [
        ("annualize_rate(0.00000000000000001, 252, 1)", 2.5200000000000035e-15),
        ("annualize_rate(0 - 0.00000000000000001, 252, 1)", -2.519999999999997e-15),
        ("annualize_rate(0.02, 2.5, 1)", 0.05075249378719059),
        ("annualize_rate(0 - 0.0001, 2.5, 1)", -0.00024998125031250394),
        ("annualize_rate(0.02, 4, 1)", 0.08243216),
        ("annualize_rate(0.02, 4, 0)", 0.08),
        ("annualize_rate(0 - 1, 4, 1)", -1.0),
        ("annualize_rate(0 - 1.5, 4, 0)", -6.0),
        # sqrt(1 - u) - 1 lies strictly below -u/2 for u = 2^-1074.
        ("annualize_rate(0 - tiny, 0.5, 1)", -5e-324),
        ("annualize(seed, 4)", 40.0),
        ("ln(2)", 0.6931471805599453),
        ("log10(seed)", 1.0),
        ("exp(0.6931471805599453)", 2.0),
        ("pow(2, 0.5)", 1.4142135623730951),
        ("pow(2, 0 - 1074)", 5e-324),
    ],
)
def test_dsl_numeric_cells(formula: str, expected: float) -> None:
    result = s.Evaluator().evaluate(_model(formula))
    assert result.get_cell("result", _Q1) == {"status": "value", "source": "formula", "value": expected}


@pytest.mark.parametrize(
    "formula",
    [
        "annualize_rate(gone, 0, 2)",
        "annualize_rate(seed, gone, 1)",
        "annualize_rate(seed, 4, gone)",
        "ln(gone)",
        "pow(gone, 2)",
    ],
)
def test_unavailable_inputs_precede_domain_validation(formula: str) -> None:
    result = s.Evaluator().evaluate(_model(formula))
    assert result.get_cell("result", _Q1) == {"status": "unavailable", "reason": "missing_input", "source": "formula"}


@pytest.mark.parametrize(
    ("formula", "cause"),
    [
        ("annualize_rate(0 - 1.5, 4, 1)", "below -100%"),
        ("annualize_rate(seed, 0, 2)", "periods_per_year must be positive and finite"),
        ("annualize_rate(seed, 0 - 4, 0)", "periods_per_year must be positive and finite"),
        ("annualize_rate(seed, 4, 2)", "method must be 0 (simple) or 1 (compound)"),
        ("annualize_rate(1, 1024, 1)", "annualized return calculation is not representable"),
        ("annualize_rate(tiny, 0.5, 1)", "annualized return lost its positive-growth or nonzero identity"),
        ("ln(0 - 5)", "ln() is undefined"),
        ("log10(0)", "log10() is undefined"),
        ("exp(1000)", "exp() is undefined or overflows"),
        ("pow(0 - 8, 0.5)", "pow() is undefined or overflows"),
    ],
)
def test_dsl_numeric_diagnostics(formula: str, cause: str) -> None:
    model = _model(formula)
    with pytest.raises(ValueError, match=r"Evaluation error: \[node result\].*in period 2025Q1") as error:
        s.Evaluator().evaluate(model)
    assert cause in str(error.value)


@pytest.mark.parametrize("args", ["usd, 4, 1", "seed, usd, 1", "seed, 4, usd"])
def test_rate_requires_three_scalar_operands(args: str) -> None:
    with pytest.raises(
        ValueError, match=r"node 'result'.*Dimensional mismatch in annualize_rate: operands must be scalar"
    ):
        _model(f"annualize_rate({args})")


def test_growth_rate_across_two_years() -> None:
    # Statements finance_temporal_regressions.rs, extreme endpoint ratio and terminal loss.
    builder = s.ModelBuilder("levels")
    builder.periods("2023..2025")
    builder.value_scalar("levels", [("2023", 1e-200), ("2025", 1e200)])
    builder.value_scalar("terminal", [("2023", 100.0), ("2024", 121.0), ("2025", 0.0)])
    builder.compute("growth", "growth_rate(levels, 2)")
    builder.compute("loss", "growth_rate(terminal, 2)")
    result = s.Evaluator().evaluate(builder.build())
    assert result.get("growth", "2025") == pytest.approx(1e200, rel=1e-12, abs=0)
    assert result.get("loss", "2025") == -1.0


def test_ifrs9_and_cecl_midpoint_discount() -> None:
    # Statements Analytics analysis_ecl.rs, 120-digit Decimal one-year BBB
    # control with a 5% effective annual discount rate and mid-year loss.
    loan = sa.Exposure(id="one-year", currency="USD", ead=1_000_000.0, lgd=0.45, eir=0.05, remaining_maturity_years=1.0)
    schedule = [(0.0, 0.0), (1.0, 0.02), (2.0, 0.04), (5.0, 0.10)]
    config = sa.EclConfig(bucket_width_years=1.0, lgd_type="point_in_time")
    ifrs = sa.compute_ecl(loan, schedule, "stage1", config)
    (scenario,) = ifrs.scenario_breakdown
    assert scenario.result is not None
    (bucket,) = scenario.result.buckets
    assert (bucket.t_start, bucket.t_end) == (0.0, 1.0)
    assert abs(bucket.discount_factor - 0.9759000729485332) < 3e-16
    assert abs(bucket.ecl - 8783.100656536799) < 1e-10
    assert ifrs.ecl is not None
    assert abs(ifrs.ecl - 8783.100656536799) < 1e-10
    base = sa.EclScenario(id="base", weight="1.0", pd_schedule=schedule)
    for discount, expected in ((True, 8783.100656536799), (False, 9000.0)):
        cecl = sa.CeclConfig(
            bucket_width_years=1.0,
            forecast_horizon_years=2.0,
            reversion_method="immediate",
            historical_annual_pd=0.02,
            impaired_dpd_threshold=90,
            impaired_qualitative_triggers_enabled=True,
            impaired_time_to_recovery_years=1.0,
            discount_expected_losses=discount,
            methodology="pd_lgd_ead",
        )
        result = sa.compute_cecl(loan, [base], cecl)
        assert result.horizon == 1.0
        assert abs(result.ecl - expected) < 1e-10
    invalid = sa.Exposure(
        id="one-year", currency="USD", ead=1_000_000.0, lgd=0.45, eir=-0.01, remaining_maturity_years=1.0
    )
    with pytest.raises(ValueError, match="Exposure 'one-year': EIR must be finite and non-negative"):
        sa.compute_ecl(invalid, schedule, "stage1", config)
    with pytest.raises(ValueError, match="Exposure 'one-year': EIR must be finite and non-negative"):
        sa.compute_cecl(invalid, [base])
