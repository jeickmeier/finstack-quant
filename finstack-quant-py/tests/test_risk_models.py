"""Independent post-sweep allocations, workout recoveries and monthly pool probabilities."""

from __future__ import annotations

import json
from pathlib import Path
import struct
from typing import TYPE_CHECKING

import pytest

from finstack_quant.cashflows.builder import annual_to_monthly, monthly_to_annual
from finstack_quant.core.market_data import MarketContext
from finstack_quant.models.credit import lgd
from finstack_quant.portfolio import PortfolioError, allocate_weights
from finstack_quant.valuations.instruments import StructuredCredit

if TYPE_CHECKING:
    from finstack_quant._wire.portfolio import WeightAllocationSpecDict


def _book(variance: float, covariance: float, sweeps: int = 1000) -> WeightAllocationSpecDict:
    return {
        "scheme": "risk_budget",
        "total_capital": "900",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a", "risk_budget": "0.125"}, {"id": "b", "risk_budget": "0.875"}],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "column_ids": ["a", "b"],
            "values": [[variance, covariance], [covariance, variance]],
            "horizon": "annual",
            "source": "sample",
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
        },
        "risk_budget_controls": {"tolerance": 1e-12, "max_sweeps": sweeps},
    }


@pytest.mark.parametrize(
    ("variance", "covariance", "volatility"),
    [
        (1.0, -0.25, 0.6666666666666666),
        (1e-300, -2.5e-301, 6.666666666666667e-151),
        (1e300, -2.5e299, 6.666666666666667e149),
    ],
)
def test_risk_budget_after_sweeps(variance: float, covariance: float, volatility: float) -> None:
    # With correlation -1/4 the unique positive weights (1/3, 2/3) have
    # variance 4/9 of either sleeve's and fractional risk shares (1/8, 7/8).
    result = allocate_weights(_book(variance, covariance))
    diag = result.diagnostics["risk_budget"]
    assert isinstance(diag, dict)
    assert diag["active_count"] == 2
    assert 0 < diag["sweeps"] <= 1000
    assert 0.0 <= diag["max_relative_error"] <= 1e-12
    assert diag["portfolio_volatility"] == pytest.approx(volatility, rel=1e-12, abs=0)
    a, b = result.allocations
    assert (a["id"], b["id"]) == ("a", "b")
    assert a["weight"] == pytest.approx(0.3333333333333333, rel=0, abs=1e-12)
    assert b["weight"] == pytest.approx(0.6666666666666666, rel=0, abs=1e-12)
    assert a["risk_contribution"] == pytest.approx(0.125, rel=1e-12, abs=0)
    assert b["risk_contribution"] == pytest.approx(0.875, rel=1e-12, abs=0)
    assert (a["capital"], b["capital"]) == ("300", "600")


def test_risk_budget_invalid_and_unconverged() -> None:
    with pytest.raises(PortfolioError, match="strictly positive definite"):
        allocate_weights(_book(1.0, 1.0))
    with pytest.raises(RuntimeError, match="did not converge"):
        allocate_weights(_book(1.0, -0.25, sweeps=1))


def _workout(years: float, rate: float) -> lgd.WorkoutLgd:
    return (
        lgd.WorkoutLgd
        .builder()
        .collateral(lgd.CollateralPiece(1, "real_estate", 80.0, 0.30))
        .workout_years(years)
        .discount_rate(rate)
        .costs(lgd.WorkoutCosts(0.05, 0.03))
        .build()
    )


@pytest.mark.parametrize(
    ("years", "rate", "net", "loss", "recovery"),
    [
        (2.0, 0.05, 43.53741496598639, 0.564625850340136, 0.43537414965986393),
        (1e17, 1e-17, 17.658213176229232, 0.8234178682377077, 0.17658213176229232),
    ],
)
def test_workout_discount(years: float, rate: float, net: float, loss: float, recovery: float) -> None:
    # USD 56 proceeds less USD 8 costs, EAD 100. Offline 500-digit Decimal
    # annual discounting of USD 48 using the exact binary64 rate and horizon.
    result = _workout(years, rate).evaluate(100.0)
    assert result.net_recovery == pytest.approx(net, abs=0, rel=2e-15)
    assert abs(result.lgd - loss) < 1e-15
    assert abs(result.recovery_rate - recovery) < 1e-15


def test_workout_discount_range_and_validation() -> None:
    # A 100% annual rate over 1,074 years gives the minimum subnormal DF.
    assert _workout(1074.0, 1.0).evaluate(100.0).net_recovery == 2.37e-322
    with pytest.raises(RuntimeError, match=r"discounted workout proceeds underflowed"):
        _workout(1200.0, 1.0).evaluate(100.0)
    with pytest.raises(ValueError, match="must be positive"):
        _workout(2.0, 0.05).evaluate(0.0)


# Independent 500-digit Decimal survival powers of the exact binary64 inputs.
# The annual and monthly columns are each used as original inputs.
@pytest.mark.parametrize(
    ("rate", "monthly", "annual"),
    [
        (0.06, 0.005143012831822946, 0.5240796851857467),
        (1.2e-19, 1.0000000000000001e-20, 1.44e-18),
        (1e-300, 8.333333333333334e-302, 1.2e-299),
        (0.9999999999999999, 0.9531779038476037, 1.0),
    ],
)
def test_mortality_conversions(rate: float, monthly: float, annual: float) -> None:
    assert annual_to_monthly(rate) == pytest.approx(monthly, rel=8.88e-16, abs=0)
    assert monthly_to_annual(rate) == pytest.approx(annual, rel=8.88e-16, abs=0)


def test_mortality_boundaries() -> None:
    assert annual_to_monthly(3.5e-323) == 5e-324
    assert monthly_to_annual(5e-324) == 6e-323
    with pytest.raises(RuntimeError, match="positive mortality cannot be resolved"):
        annual_to_monthly(5e-324)
    for convert in (annual_to_monthly, monthly_to_annual):
        assert struct.pack(">d", convert(-0.0)) == bytes(8)
        assert convert(1.0) == 1.0
        with pytest.raises(ValueError, match="must be a decimal"):
            convert(float("nan"))


def _pool(hazard: float, loading: float) -> tuple[StructuredCredit, MarketContext]:
    raw = Path(__file__).parents[2] / "finstack-quant/valuations/tests/fixtures/production_structured_credit.json"
    fixture = json.loads(raw.read_text())
    spec = fixture["instrument"]["instrument"]["spec"]
    maturity = "2024-02-01"
    spec.update(
        loss_recognition="at_liquidation",
        loss_allocation="par_preserving",
        frequency={"unit": "months", "count": 1},
        first_payment_date=maturity,
        maturity=maturity,
        prepayment_spec={"curve": "constant", "cpr": 0.2},
        default_spec={"curve": "constant", "cdr": 0},
        recovery_spec={"curve": "constant", "rate": 0, "lag_months": 0},
        stochastic_prepay_spec={
            "model": "factor_correlated",
            "base_spec": {"curve": "constant", "cpr": 0.2},
            "log_loading": loading,
        },
        stochastic_default_spec={
            "model": "lognormal_intensity",
            "base_hazard": hazard,
            "log_loading": loading,
            "mean_reversion": 0,
        },
        stochastic_seed=16584765242662799853,
    )
    spec["pool"]["assets"][0].update(maturity=maturity, rate=0)
    spec["tranches"]["tranches"][0].update(maturity=maturity, coupon={"fixed": {"rate": "0"}})
    deal = StructuredCredit.from_json(json.dumps(fixture["instrument"]))
    return deal, MarketContext.from_json(json.dumps(fixture["market"]))


# Independent Random123 Philox4x32-10, FNV seed 16584765242662799853 for
# CLO-EXAMPLE on 2024-01-01, streams 0 and 1, cosine Box-Muller and mirrors.
# Offline 115-digit Decimal survival roots of shocked 20% CPR and exponential
# survival for the compensated Cox intensity over one month. Tolerances allow
# binary64 rounding of the normal draw, log intensity and rate conversions.
_SHOCKS = [
    (-2.2321768135672984, 0.005630438227650324, 2.6941652248414838e-20),
    (2.2321768135672984, 0.07558200872444679, 2.8906942153751063e-21),
    (-0.07872973195410768, 0.01763758608414787, 9.1792909122166e-21),
    (0.07872973195410768, 0.019248318193823142, 8.484324012815729e-21),
]


@pytest.mark.parametrize(
    ("hazard", "loading", "expected"),
    [
        (0.12, 0.0, [(0.018423470126248325, 0.009950166250831945)] * 4),
        (1.2e-19, 0.0, [(0.018423470126248325, 1.0000000000000001e-20)] * 4),
        (1.2e-19, 0.5, [(smm, mdr) for _, smm, mdr in _SHOCKS]),
    ],
)
def test_monthly_cox_and_smm(hazard: float, loading: float, expected: list[tuple[float, float]]) -> None:
    deal, market = _pool(hazard, loading)
    result = deal.price_stochastic(
        market, "2024-01-01", num_paths=2, antithetic=True, capture={"paths": {"mode": "all", "events": True}}
    )
    assert result.capture is not None
    assert result.capture.error is None
    paths = result.capture.paths
    assert paths is not None
    assert paths.is_complete()
    assert paths.num_paths_total == 4
    for i, (smm, mdr) in enumerate(expected):
        path = paths.path(i)
        assert path is not None
        for kind, target in [("systematic_z", _SHOCKS[i][0]), ("smm", smm), ("mdr", mdr)]:
            (event,) = [event for event in path["events"] if event["kind"] == kind]
            assert event["value"] == pytest.approx(target, rel=1e-14, abs=0)
            if kind == "mdr" and hazard == 1.2e-19 and loading == 0.0:
                assert abs(event["value"] - 1e-20) < 2e-36


def test_cox_rejects_negative_hazard() -> None:
    with pytest.raises(ValueError, match=r"non.?negative"):
        _pool(-0.01, 0.5)
