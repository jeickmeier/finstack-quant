"""Python declarations for the borrower review functions in review.rs."""

from __future__ import annotations

from finstack_quant._wire.statements_analytics import (
    CreditDownside,
    CreditDownsideSpec,
    FinancialReview,
    FinancialReviewSpec,
)

def financial_review(spec: FinancialReviewSpec) -> FinancialReview:
    """Review quarterly results using only disclosures available by the decision date.

    Parameters
    ----------
    spec : FinancialReviewSpec
        Dictionary identifying the issuer, reporting currency and inclusive as_of
        cutoff. Each observation names a quarter such as 2025Q1, its period end,
        the date the data became available and a source identifier. Use ISO dates
        (YYYY-MM-DD) and major units of a single currency. The revision defaults
        to zero. Supply fiscal settings for fiscal labels such as FY2025Q1.
        Omit those settings for Gregorian quarters.

    Returns
    -------
    FinancialReview
        Dictionary of quarterly results in date order and complete annual totals.
        Each quarter retains its selected disclosure, including signed adjustments.
        Margins and cash conversion are decimal fractions (0.2 means 20%).
        Missing measures and unusable denominators give None. Trailing twelve-month
        figures are None without four consecutive quarters.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unsupported Python objects.
    ValueError
        A field, date or observation is invalid or required information is missing.
    RuntimeError
        A calculated result cannot be represented.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import financial_review
    >>> result = financial_review({
    ...     "issuer": "Acme",
    ...     "currency": "USD",
    ...     "as_of": "2025-05-01",
    ...     "observations": [
    ...         {
    ...             "period": "2025Q1",
    ...             "period_end": "2025-03-31",
    ...             "available": "2025-04-30",
    ...             "source": "10Q-p5",
    ...             "revenue": 1000,
    ...             "ebitda": 200,
    ...             "free_cash_flow": 120,
    ...         }
    ...     ],
    ... })
    >>> quarter = result["quarters"][0]
    >>> quarter["ebitda_margin"], quarter["cash_conversion"], quarter["ttm"] is None
    (0.2, 0.6, True)
    """
    ...

def credit_downside(spec: CreditDownsideSpec) -> CreditDownside:
    """Compare a borrower's base, downside and severe financing scenarios.

    Parameters
    ----------
    spec : CreditDownsideSpec
        Dictionary with the obligor, ISO as_of date, currency, facilities and
        inclusive debt-to-EBITDA limit as a positive multiple. Supply disjoint
        tranches with unique IDs, lowest rank paid first. Use distinct run IDs for
        the three scenarios and matching, increasing ISO dates (YYYY-MM-DD) after
        as_of. Use contractual trailing EBITDA and major units of one currency.
        One-year physical default probability (pd), loss given default (lgd) and
        credit conversion factor (ccf) are decimal fractions in [0, 1].

    Returns
    -------
    CreditDownside
        Dictionary of funded and committed balances, exposure at default and
        scenario results in the input currency. Each scenario reports its first
        breach and funding gaps, or None if unobserved. Missing or nonpositive
        EBITDA leaves the leverage test unavailable. Undiscounted one-year expected
        loss is None without a PD or a material LGD. Recovery uses the separate
        net estate assumption and is None if that assumption is missing.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unsupported Python objects.
    ValueError
        A required field is missing or an exposure, scenario date, probability or
        leverage limit is invalid.
    RuntimeError
        A scenario calculation cannot be represented.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import credit_downside
    >>> def scenario(run_id, ebitda):
    ...     return {
    ...         "run_id": run_id,
    ...         "pd": 0.02,
    ...         "estate": 60,
    ...         "periods": [
    ...             {
    ...                 "date": "2026-03-31",
    ...                 "debt": 400,
    ...                 "ebitda": ebitda,
    ...                 "cash_available": 35,
    ...                 "cash_due": 10,
    ...                 "principal_due": 30,
    ...                 "refinancing": 5,
    ...             }
    ...         ],
    ...     }
    >>> result = credit_downside({
    ...     "obligor_id": "A",
    ...     "as_of": "2025-12-31",
    ...     "currency": "USD",
    ...     "leverage_limit": 5,
    ...     "facilities": [
    ...         {
    ...             "facility_id": "RCF",
    ...             "tranche_id": "R1",
    ...             "rank": 0,
    ...             "drawn": 80,
    ...             "undrawn": 20,
    ...             "ccf": 0.5,
    ...             "lgd": 0.4,
    ...         }
    ...     ],
    ...     "base": scenario("base", 100),
    ...     "downside": scenario("down", 85),
    ...     "severe": scenario("severe", 60),
    ... })
    >>> result["ead"], result["base"]["periods"][0]["ebitda_boundary"]
    (90.0, 80.0)
    """
    ...
