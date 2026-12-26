"""Cross-boundary regression cases for checked Campisi fixed-income attribution."""

from datetime import date
from decimal import Decimal
import json
import pickle

import pytest

from finstack_quant.core.money import Money
from finstack_quant.portfolio import (
    FiAttributionConfig,
    FiAttributionResult,
    FiPositionSnapshot,
    FiQuote,
    FiQuoteLeg,
    FiReportingBasis,
    PortfolioError,
    campisi_attribution,
    campisi_carino_link,
)


def _config(
    sectors: list[str],
    start: str = "2025-01-01",
    end: str = "2025-03-15",
) -> FiAttributionConfig:
    return FiAttributionConfig(
        date.fromisoformat(start),
        date.fromisoformat(end),
        "USD",
        FiReportingBasis("portfolio", "benchmark", "reinvested", "dirty settlement", "USD native", "net of fees"),
        sectors,
    )


def _position(
    id: str,
    sector: str,
    weight: str,
    total_return: float,
    coupon: Decimal = Decimal(0),
) -> FiPositionSnapshot:
    return FiPositionSnapshot(
        id, sector, Decimal(weight), total_return, Money(80, "USD"), Money.from_decimal(coupon, "USD")
    )


def _leg(basis: str, duration: float, opening: float, closing: float) -> FiQuoteLeg:
    return FiQuoteLeg(basis, duration, FiQuote(basis, opening), FiQuote(basis, closing))


def test_dated_coupon_and_qualified_shocks() -> None:
    position = _position("BOND", "Core", "1", 0.02, Decimal(5)).with_quote_legs(
        treasury=_leg("UST 5Y par", 5.0, 0.03, 0.031),
        spread=_leg("USD-OIS settlement Z", 4.0, -0.0015, 0.001),
    )
    benchmark = _position("CASH", "Core", "1", 0.0)
    result = campisi_attribution(portfolio=[position], benchmark=[benchmark], config=_config(["Core"]))
    breakdown = result.portfolio_components
    assert breakdown == pytest.approx({
        "carry": 0.0125,
        "treasury": -0.005,
        "spread": -0.01,
        "residual": 0.0225,
        "total": 0.02,
    })
    assert result.reconciliation_check(tolerance=1e-13).is_reconciled
    assert FiAttributionResult.from_json(result.to_json()).to_json() == result.to_json()


def test_one_sided_report_stores_comparator_without_invented_observation() -> None:
    portfolio = [_position("C1", "Core", "0.75", 0.03), _position("P1", "Portfolio", "0.25", 0.098)]
    benchmark = [_position("C2", "Core", "0.75", 0.014), _position("B1", "Benchmark", "0.25", 0.01)]
    result = campisi_attribution(portfolio, benchmark, _config(["Benchmark", "Core", "Portfolio"]))
    assert result.active_return == pytest.approx(0.034)
    assert [row["sector"] for row in result.sectors] == ["Benchmark", "Core", "Portfolio"]
    bonus = result.sectors[-1]
    assert bonus["benchmark_comparator"] == pytest.approx(0.013)
    assert bonus["benchmark_return"] is None
    assert bonus["allocation"] == 0.0
    missing = result.sectors[0]
    assert missing["portfolio_return"] is None
    assert missing["residual"] == 0.0
    columns = result.to_arrow().to_dict()
    assert columns["portfolio_return"][0] is None
    assert columns["benchmark_return"][-1] is None
    assert columns["benchmark_comparator"][-1] == pytest.approx(0.013)
    assert list(result.to_pandas().columns) == [
        "sector",
        "portfolio_weight",
        "benchmark_weight",
        "portfolio_return",
        "benchmark_return",
        "benchmark_comparator",
        "allocation",
        "active_carry",
        "active_treasury",
        "active_spread",
        "residual",
        "total_active",
    ]


@pytest.mark.parametrize("invalid", ["0.99999999999999999999999", "1.00000000000000000000001"])
def test_signed_weights_sum_exactly_at_decimal_precision(invalid: str) -> None:
    benchmark = [_position("CORE", "Core", "1", 0.01)]
    with pytest.raises(PortfolioError, match="weights must sum to one"):
        campisi_attribution([_position("BAD", "Core", invalid, 0.02)], benchmark, _config(["Core"]))


def test_net_weight_must_clear_the_relative_bound() -> None:
    """A sector netting within 1e-6 of its gross weight is rejected, as the grid does."""

    def report(short: str, rest: str) -> FiAttributionResult:
        portfolio = [
            _position("LONG", "Pair", "0.5", 0.03),
            _position("SHORT", "Pair", short, 0.01),
            _position("CASH", "Core", rest, 0.0),
        ]
        benchmark = [_position("CASH", "Core", "1", 0.0)]
        return campisi_attribution(portfolio, benchmark, _config(["Pair", "Core"]))

    for short, rest in [("-0.499999999999", "0.999999999999"), ("-0.5", "1")]:
        with pytest.raises(PortfolioError, match="zero, or numerically near zero"):
            report(short, rest)
    assert report("-0.4", "0.9").sectors[0]["portfolio_weight"] == pytest.approx(0.1)


def test_live_quote_bases_must_match_and_spread_can_cross_zero() -> None:
    bond = _position("BOND", "Core", "1", 0.01)
    benchmark = [_position("CASH", "Core", "1", 0.0)]
    bad = FiQuoteLeg("Z-settlement", 3.0, FiQuote("Z-settlement", 0.0), FiQuote("OAS", 0.001))
    with pytest.raises(PortfolioError, match="quote and sensitivity bases must match"):
        campisi_attribution([bond.with_quote_legs(spread=bad)], benchmark, _config(["Core"]))
    results = [
        campisi_attribution(
            [bond.with_quote_legs(spread=_leg("Z", 3.0, spread, closing))], benchmark, _config(["Core"])
        )
        for spread, closing in [(-0.002, -0.001), (0.0, 0.001), (0.015, 0.016)]
    ]
    assert all(result.portfolio_components["spread"] == pytest.approx(-0.003) for result in results)


def test_actual_calendar_windows_and_typed_carino_link() -> None:
    holding = _position("BOND", "Core", "1", 0.02, Decimal(5))
    benchmark = _position("CASH", "Core", "1", 0.0)
    first = campisi_attribution([holding], [benchmark], _config(["Core"], "2025-01-01", "2025-02-01"))
    second = campisi_attribution([holding], [benchmark], _config(["Core"], "2025-02-01", "2025-03-01"))
    # Coupon 5 on dirty 80, ACT/365F. Two 2% periods with zero benchmark
    # return give a 1.01 Carino multiplier on each period's effects.
    assert first.total_active_carry == pytest.approx(0.005308219178082192, abs=1e-14)
    assert second.total_active_carry == pytest.approx(0.004794520547945206, abs=1e-14)
    result = campisi_carino_link(periods=[first, second])
    assert result.portfolio_return_compounded == pytest.approx(0.0404, abs=1e-14)
    assert result.linked_active_carry == pytest.approx(0.01020376712328767, abs=1e-14)
    assert result.linked_residual == pytest.approx(0.030196232876712328, abs=1e-14)


@pytest.mark.parametrize("field", ["active_return", "total_active_carry", "total_residual"])
def test_restored_result_reconciles_to_native_source(field: str) -> None:
    bond = _position("BOND", "Core", "1", 0.02, Decimal(5))
    result = campisi_attribution([bond], [bond], _config(["Core"]))
    document = json.loads(result.to_json())
    document[field] += 0.001
    with pytest.raises(ValueError, match="source observations"):
        FiAttributionResult.from_json(json.dumps(document))


@pytest.mark.parametrize("tolerance", [float("nan"), float("inf"), -0.01])
def test_reconciliation_requires_valid_absolute_tolerance(tolerance: float) -> None:
    position = _position("BOND", "Core", "1", 0.02)
    result = campisi_attribution([position], [position], _config(["Core"]))
    with pytest.raises(PortfolioError, match="finite and nonnegative"):
        result.reconciliation_check(tolerance)


def test_authored_fi_values_preserve_types_and_exact_amounts_when_pickled() -> None:
    """Preserve wire units and exact Decimal amounts in authored inputs."""
    basis = FiReportingBasis("P", "B", "reinvested", "dirty", "USD", "net")
    config = FiAttributionConfig("2025-01-01", "2025-03-15", "USD", basis, ["Core"])
    opening = FiQuote("UST 5Y par", 0.03)
    leg = FiQuoteLeg("UST 5Y par", 5.0, opening, FiQuote("UST 5Y par", 0.031))
    original = _position(
        "BOND", "Core", "0.99999999999999999999999", 0.02, Decimal("5.00000000000000001")
    ).with_quote_legs(treasury=leg)
    restored = pickle.loads(pickle.dumps(original))  # noqa: S301
    assert type(restored) is FiPositionSnapshot
    wire = json.loads(restored.to_json())
    assert wire["weight"] == "0.99999999999999999999999"
    assert wire["annual_coupon"] == {"amount": "5.00000000000000001", "currency": "USD"}
    assert wire["treasury"]["opening"] == {"basis": "UST 5Y par", "rate": 0.03}
    assert wire["spread"] is None

    for item in (original, config, basis, leg, opening):
        restored_item = pickle.loads(pickle.dumps(item))  # noqa: S301
        assert type(restored_item) is type(item)
        assert restored_item.to_json() == item.to_json()

    assert opening.basis == "UST 5Y par"
    assert opening.rate == pytest.approx(0.03)
    assert leg.sensitivity_basis == "UST 5Y par"
    assert leg.duration == pytest.approx(5.0)
    assert leg.opening.to_json() == opening.to_json()
    assert leg.closing.rate == pytest.approx(0.031)
    assert (
        basis.portfolio_series_id,
        basis.benchmark_series_id,
        basis.return_policy,
        basis.valuation,
        basis.fx,
        basis.fees,
    ) == ("P", "B", "reinvested", "dirty", "USD", "net")
    assert config.start == date(2025, 1, 1)
    assert config.end == date(2025, 3, 15)
    assert config.currency == "USD"
    assert config.basis.to_json() == basis.to_json()
    assert config.sectors == ["Core"]
    assert original.id == "BOND"
    assert original.sector == "Core"
    assert original.weight == Decimal("0.99999999999999999999999")
    assert original.total_return == pytest.approx(0.02)
    assert original.opening_market_value == Money(80, "USD")
    assert original.annual_coupon == Money.from_decimal(Decimal("5.00000000000000001"), "USD")
    assert original.treasury is not None
    assert original.treasury.to_json() == leg.to_json()
    assert original.spread is None

    with pytest.raises(ValueError, match="unknown field"):
        FiQuote.from_json('{"basis":"UST 5Y par","rate":0.03,"duration":5}')
