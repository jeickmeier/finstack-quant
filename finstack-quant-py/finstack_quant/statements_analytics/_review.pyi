"""Python declarations for the borrower review functions in review.rs."""

from __future__ import annotations

from typing import Any

from finstack_quant.core.table import ArrowTable

from finstack_quant._wire.statements_analytics import (
    CreditDownside,
    CreditDownsideSpec,
    CreditWatchlistSpec,
    FinancialReview,
    FinancialReviewSpec,
    WatchlistRow,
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
        breach and funding gaps, or None if unobserved. ``first_constraint``
        gives the earliest date with every constraint reached on it, or the
        date of a missing leverage test that leaves the order unknown. A
        maturity gap is always a cash shortfall too, so both are listed. Missing or nonpositive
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

def credit_watchlist(spec: CreditWatchlistSpec | dict[str, Any]) -> list[WatchlistRow]:
    """Rank borrowers for follow-up at one review date.

    Breaches come first, then missing evidence, headroom below the minimum,
    stale filings, escalated flags and clear borrowers. Within a category the
    smallest headroom comes first, borrowers without a numeric test come last
    and the issuer breaks ties. The rank is an order, not a score. Waived,
    inactive and untriggered tests do not count.

    Parameters
    ----------
    spec : CreditWatchlistSpec | dict[str, Any]
        Dictionary with the ISO ``as_of`` date, ``maximum_filing_age`` in days
        from the end of the latest filed quarter, ``minimum_headroom`` as a
        decimal share of the threshold, ``flags`` to escalate, matched exactly,
        and ``borrowers``. Each borrower has the ``review`` returned by
        :func:`financial_review` and optional ``covenants`` returned by
        :func:`assess_statement_covenants`, both at ``as_of``. A borrower
        without covenant tests is unresolved.

    Returns
    -------
    list[WatchlistRow]
        One dictionary per borrower in rank order, with its category, tightest
        test, filing age in days and every reason. ``headroom`` is None without
        a numeric test.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unsupported Python objects.
    ValueError
        A limit is negative or nonfinite, an issuer is repeated, evidence uses
        another date or a filing was published after ``as_of``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import credit_watchlist, financial_review
    >>> review = financial_review({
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
    >>> rows = credit_watchlist({
    ...     "as_of": "2025-05-01",
    ...     "maximum_filing_age": 30,
    ...     "minimum_headroom": 0.1,
    ...     "flags": [],
    ...     "borrowers": [{"review": review}],
    ... })
    >>> rows[0]["status"], [reason["detail"] for reason in rows[0]["reasons"]]
    ('unresolved', ['covenant_tests', 'filing_age'])
    """
    ...

def financial_review_table(review: FinancialReview) -> ArrowTable:
    """Tabulate a financial review: one row per quarter, in date order.

    Wraps Rust ``FinancialReview::to_table``.

    Parameters
    ----------
    review : FinancialReview
        Dictionary returned by :func:`financial_review`.

    Returns
    -------
    ArrowTable
        Columns ``period``, ``source``, ``revision`` and ``available`` (ISO
        date) of the selected filing; ``revenue``, ``free_cash_flow`` and
        ``operating_cash_flow`` as filed; ``reported_ebitda``,
        ``adjusted_ebitda`` and ``contractual_ebitda``; the decimal ratios
        ``ebitda_margin``, ``cogs_share``, ``net_margin``, ``debt_share``,
        ``cash_share``, ``cash_conversion`` and ``accruals``; the gaps
        ``balance_gap``, ``cash_gap`` and ``free_cash_flow_gap``; the peer
        EBITDA margin quartiles ``peer_count``, ``peer_q1_margin``,
        ``peer_median_margin`` and ``peer_q3_margin`` (null without admitted
        peers); and ``flags`` (warning flags joined by ``"; "``). Amounts are
        major units of the review currency; unavailable measures are null.

    Raises
    ------
    ValueError
        If ``review`` does not match the ``FinancialReview`` schema.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import financial_review, financial_review_table
    >>> review = financial_review({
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
    ...     "plans": [
    ...         {
    ...             "period": "2025Q1",
    ...             "available": "2025-01-10",
    ...             "source": "FY25 budget",
    ...             "kind": "budget",
    ...             "revenue": 900,
    ...             "free_cash_flow": 100,
    ...         }
    ...     ],
    ... })
    >>> table = financial_review_table(review).to_pandas()
    >>> table[["period", "free_cash_flow", "cash_conversion"]].values.tolist()
    [['2025Q1', 120.0, 0.6]]
    """
    ...

def financial_review_variance_table(review: FinancialReview) -> ArrowTable:
    """Tabulate each quarter against its prior quarter, year-ago quarter and plans.

    Wraps Rust ``FinancialReview::to_variance_table``. One row per quarter and
    comparison, in date order and then ``prior``, ``year_ago``, ``budget``,
    ``forecast``; a comparison the quarter does not have is left out.

    Parameters
    ----------
    review : FinancialReview
        Dictionary returned by :func:`financial_review`.

    Returns
    -------
    ArrowTable
        Columns ``period`` (the reviewed quarter), ``comparison``,
        ``compared_period``, ``source`` and ``available`` (ISO date) of the
        filing or plan compared against; ``revenue_change``,
        ``ebitda_change`` and ``free_cash_flow_change`` (actual less
        comparison, major units); ``revenue_growth`` and ``ebitda_growth``
        (decimal); and the sales bridge ``sales_price``, ``sales_volume``,
        ``sales_mix``, ``sales_interaction``, ``sales_unexplained`` and
        ``sales_change`` (null without product sales on both sides).

    Raises
    ------
    ValueError
        If ``review`` does not match the ``FinancialReview`` schema.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import financial_review, financial_review_variance_table
    >>> review = financial_review({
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
    ...     "plans": [
    ...         {
    ...             "period": "2025Q1",
    ...             "available": "2025-01-10",
    ...             "source": "FY25 budget",
    ...             "kind": "budget",
    ...             "revenue": 900,
    ...             "free_cash_flow": 100,
    ...         }
    ...     ],
    ... })
    >>> table = financial_review_variance_table(review).to_pandas()
    >>> table[["comparison", "source", "revenue_change", "free_cash_flow_change"]].values.tolist()
    [['budget', 'FY25 budget', 100.0, 20.0]]
    """
    ...

def financial_review_flags_table(review: FinancialReview) -> ArrowTable:
    """Tabulate a review's warning flags: one row per quarter and flag.

    Wraps Rust ``FinancialReview::to_flags_table``. Rows are in date order and
    then in the order the review raised the flags; a quarter without flags
    has no row.

    Parameters
    ----------
    review : FinancialReview
        Dictionary returned by :func:`financial_review`.

    Returns
    -------
    ArrowTable
        Columns ``period`` (the reviewed quarter) and ``flag`` (one piece of
        evidence for review, such as ``missing:total_assets`` for an
        unavailable denominator or ``unreconciled:cash`` for a break).

    Raises
    ------
    ValueError
        If ``review`` does not match the ``FinancialReview`` schema.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import financial_review, financial_review_flags_table
    >>> review = financial_review({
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
    ...         }
    ...     ],
    ... })
    >>> flags = financial_review_flags_table(review).to_pandas()
    >>> "missing:total_assets" in flags["flag"].tolist()
    True
    >>> set(flags["period"])
    {'2025Q1'}
    """
    ...

def credit_downside_table(downside: CreditDownside) -> ArrowTable:
    """Tabulate a credit downside: one row per path and dated period.

    Wraps Rust ``CreditDownside::to_table``. Rows are in ``base``,
    ``downside``, ``severe`` order and then date order.

    Parameters
    ----------
    downside : CreditDownside
        Dictionary returned by :func:`credit_downside`.

    Returns
    -------
    ArrowTable
        Columns ``path``, ``run_id``, ``date`` (ISO), the path's ``pd``
        (one-year decimal), ``expected_loss``, ``estate`` and ``recovery``
        (total distributed to the held facilities from the estate, null
        without one), the period inputs ``debt``, ``ebitda``,
        ``cash_available``, ``cash_due``, ``principal_due`` and
        ``refinancing``, and the tests ``leverage`` (turns), ``breach``,
        ``ebitda_boundary``, ``ebitda_headroom``, ``refinancing_need``,
        ``maturity_gap``, ``cash_shortfall`` and ``cash_headroom`` (signed:
        available cash plus refinancing less uses and principal; negative is the
        shortfall). Amounts are major units of
        the input currency; unavailable measures are null.

    Raises
    ------
    ValueError
        If ``downside`` does not match the ``CreditDownside`` schema.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import credit_downside, credit_downside_table
    >>> def scenario(run_id, ebitda):
    ...     period = {"date": "2026-03-31", "debt": 400, "ebitda": ebitda, "cash_available": 35}
    ...     period |= {"cash_due": 10, "principal_due": 30, "refinancing": 5}
    ...     return {"run_id": run_id, "pd": 0.02, "estate": 60, "periods": [period]}
    >>> facility = {
    ...     "facility_id": "RCF",
    ...     "tranche_id": "R1",
    ...     "rank": 0,
    ...     "drawn": 80,
    ...     "undrawn": 20,
    ...     "ccf": 0.5,
    ...     "lgd": 0.4,
    ... }
    >>> result = credit_downside({
    ...     "obligor_id": "A",
    ...     "as_of": "2025-12-31",
    ...     "currency": "USD",
    ...     "leverage_limit": 5,
    ...     "facilities": [facility],
    ...     "base": scenario("base", 100),
    ...     "downside": scenario("down", 85),
    ...     "severe": scenario("severe", 60),
    ... })
    >>> table = credit_downside_table(result).to_pandas()
    >>> table[["path", "breach", "ebitda_boundary"]].values.tolist()
    [['base', False, 80.0], ['downside', False, 80.0], ['severe', True, 80.0]]
    """
    ...
