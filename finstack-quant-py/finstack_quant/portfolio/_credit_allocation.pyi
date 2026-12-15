"""Typed credit allocation review for the portfolio namespace."""

from __future__ import annotations

from finstack_quant._wire.portfolio import CreditAllocation, CreditAllocationSpec

def credit_allocation(spec: CreditAllocationSpec) -> CreditAllocation:
    """Choose one credit purchase or trim against the expected profit of making no trade.

    The opening book must comply with the mandate. Each opportunity is evaluated
    separately against cash while all other funded balances stay fixed. Expected
    loss is deducted once from holding-period return. Stress loss constrains size.

    Parameters
    ----------
    spec : CreditAllocationSpec
        Portfolio dictionary with one ISO date (YYYY-MM-DD), base currency, horizon
        in months, capital, cash return, limits and dated positions. Use the same
        date on every position and give each facility a distinct ID. Zero funded
        principal identifies a candidate. Express cash, funding, minimum tickets,
        commitment limits and portfolio loss limits in base currency. Returns and
        loss rates are decimal fractions over the horizon. Supply trade costs per
        unit traded, commitment ratios of at least one, concentration and turnover
        caps as fractions of capital and duration in years.

    Returns
    -------
    CreditAllocation
        Dictionary containing the selected facility, before and after exposures,
        binding limits and alternatives. The action is ``buy``, ``trim``, ``hold``
        or ``pass``. The absolute trade amount and incremental profit versus no
        trade are in base currency. Funded and committed returns are ``None``
        wherever the corresponding denominator is zero.

    Raises
    ------
    TypeError
        The input is not a dictionary or contains an unsupported Python object.
    ValueError
        Required fields are missing, a field has the wrong type or a number is nonfinite.
    PortfolioError
        A position is stale or the portfolio inputs violate a mandate requirement.
    RuntimeError
        A portfolio sum overflows during the calculation.

    Sources
    -------
    docs/REFERENCES.md#credit-allocation-review

    Examples
    --------
    >>> from finstack_quant.portfolio import credit_allocation
    >>> loan = {
    ...     "parent": "P",
    ...     "sector": "tech",
    ...     "rating": "BB",
    ...     "as_of": "2026-12-14",
    ...     "minimum_ticket": 0,
    ...     "commitment_ratio": 1,
    ...     "duration": 2,
    ...     "return_before_loss": 0.08,
    ...     "expected_loss": 0.01,
    ...     "stress_loss": 0.1,
    ...     "trade_cost": 0.001,
    ... }
    >>> result = credit_allocation({
    ...     "as_of": "2026-12-14",
    ...     "base_currency": "USD",
    ...     "horizon_months": 12,
    ...     "capital": 100_000_000,
    ...     "cash_return": 0.02,
    ...     "limits": {
    ...         "cash_floor": 0,
    ...         "parent_cap": 0.1,
    ...         "sector_cap": 1,
    ...         "rating_cap": 1,
    ...         "turnover_cap": 1,
    ...         "loss_limit": 1_000_000,
    ...         "stress_limit": 950_000,
    ...         "committed_limit": 100_000_000,
    ...         "duration_limit": 10,
    ...     },
    ...     "positions": [
    ...         {**loan, "id": "A", "funded": 8_000_000, "min_funded": 8_000_000, "max_funded": 8_000_000},
    ...         {**loan, "id": "B", "funded": 0, "min_funded": 0, "max_funded": 5_000_000},
    ...     ],
    ... })
    >>> result["action"], result["position_id"], round(result["amount"])
    ('buy', 'B', 1500000)
    """
    ...
