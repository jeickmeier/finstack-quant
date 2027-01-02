"""SCENARIOS-015 horizon normalization using exact Money, without constructing a report.

The fixtures use exact holding fractions and 80-digit bc -l calculations
performed independently. A 10% gain over 366 days has annual equivalent
exp(log(1.1) * 365 / 366) - 1. The 36,500-day interval has 25 leap days
and stops 25 days before 2100. The positive 1e-28 remainder therefore gives
exp(log(1e-28) / 100) - 1. The absolute allowance of 1e-15 covers only the
rounding of binary64 elementary functions. Exact and excess loss are distinct.
"""

from decimal import Decimal
import json
from pathlib import Path

import pytest

from finstack_quant.core.money import Money
from finstack_quant.scenarios import normalize_horizon_return

CASES = json.loads((Path(__file__).parent / "fixtures" / "horizon_returns.json").read_text())


@pytest.mark.parametrize("case", CASES, ids=[case["name"] for case in CASES])
def test_normalize_horizon_return(case: dict) -> None:
    opening = Money.from_decimal(Decimal(case["opening"]), "USD")
    pnl = Money.from_decimal(Decimal(case["pnl"]), "USD")
    result = normalize_horizon_return(opening, pnl, case["start"], case["end"])
    assert result["total_return"] == case["total"]
    if case["annual"] in (None, -1.0):
        assert result["annualized_return"] == case["annual"]
    else:
        assert result["annualized_return"] == pytest.approx(case["annual"], abs=1e-15, rel=0)


def test_normalization_rejects_currency_date_and_representation_errors() -> None:
    with pytest.raises(ValueError, match="Currency mismatch"):
        normalize_horizon_return(Money(0, "USD"), Money(5, "EUR"), "2025-01-01", "2026-01-01")
    with pytest.raises(ValueError, match="precedes"):
        normalize_horizon_return(Money(100, "USD"), Money(5, "USD"), "2026-01-01", "2025-01-01")
    # Positive growth of 1e-28 over one year cannot be displayed as a complete loss.
    near = Money.from_decimal(Decimal("-0.9999999999999999999999999999"), "USD")
    with pytest.raises(RuntimeError, match="annualized"):
        normalize_horizon_return(Money(1, "USD"), near, "2025-01-01", "2026-01-01")
    # Tenfold ending capital in one day implies 10^365 annual growth, beyond binary64.
    with pytest.raises(RuntimeError, match="annualized"):
        normalize_horizon_return(Money(1, "USD"), Money(9, "USD"), "2025-01-01", "2025-01-02")
